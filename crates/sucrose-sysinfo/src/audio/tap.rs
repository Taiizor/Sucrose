//! The tap of the Mac's sound (06-CONTEXT D-09): a Core Audio process tap, the private aggregate device that reads it,
//! and the listeners that tell when both are to be built again. Every call of Core Audio of a capture is made on the one
//! thread whose body is [`run`]; each is named in the [`Watch`] while it runs, because some of them can take 30 s or
//! never return.
//!
//! The samples go into the [`Sink`] and nowhere else: none is stored, written or logged. Nothing of the Mac is changed:
//! no default device, no rate, no volume, and the programs that are tapped are heard as before.

use std::{
    ffi::{CStr, c_void},
    mem,
    ptr::{self, NonNull},
    slice,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_core_audio::{
    AudioDeviceCreateIOProcIDWithBlock, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart,
    AudioDeviceStop, AudioHardwareCreateAggregateDevice, AudioHardwareCreateProcessTap,
    AudioHardwareDestroyAggregateDevice, AudioHardwareDestroyProcessTap, AudioObjectAddPropertyListenerBlock,
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress,
    AudioObjectPropertySelector, AudioObjectRemovePropertyListenerBlock, AudioObjectSetPropertyData, CATapDescription,
    CATapMuteBehavior, kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceNameKey,
    kAudioAggregateDeviceTapAutoStartKey, kAudioAggregateDeviceTapListKey, kAudioAggregateDeviceUIDKey,
    kAudioDevicePropertyDeviceIsAlive, kAudioDevicePropertyNominalSampleRate,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyProcessObjectList,
    kAudioHardwarePropertyServiceRestarted, kAudioHardwarePropertySleepingIsAllowed,
    kAudioHardwarePropertyTranslatePIDToProcessObject, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject, kAudioProcessPropertyIsRunningOutput,
    kAudioProcessPropertyPID, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey, kAudioTapPropertyFormat,
};
use objc2_core_audio_types::{
    AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp, kAudioFormatFlagIsFloat, kAudioFormatLinearPCM,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_foundation::{NSArray, NSNumber, NSString, NSUUID};

use super::{
    ProcessSound,
    rebuild::{Kind, Link, Order, Report, Sink, TapEvent, Watch},
};
use crate::SysInfoError;

/// What the UID of every aggregate device of a tap begins with; a fresh UUID follows.
pub const DEVICE_UID_PREFIX: &str = "dev.sucrose.Sucrose.tap.";

type IoBlock = dyn Fn(
    NonNull<AudioTimeStamp>,
    NonNull<AudioBufferList>,
    NonNull<AudioTimeStamp>,
    NonNull<AudioBufferList>,
    NonNull<AudioTimeStamp>,
);

type ListenerBlock = dyn Fn(u32, NonNull<AudioObjectPropertyAddress>);

/// Whose sound a tap hears.
pub(super) enum Scope {
    /// Every program of the Mac, Sucrose's own among them: nothing is left out, as the loopback capture of Windows.
    Everything,
    /// The process objects of Core Audio given here.
    Processes(Vec<AudioObjectID>),
}

struct Listener {
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    block: RcBlock<ListenerBlock>,
}

/// A tap that runs. Dropping it stops the device and destroys the IO proc, the aggregate device and the tap, in that
/// order; a part that was never made is skipped, so a half-built one is dropped the same way.
pub(super) struct Tap {
    watch: Arc<Watch>,
    /// 0 while there is none, as for `device`.
    tap: AudioObjectID,
    device: AudioObjectID,
    procedure: AudioDeviceIOProcID,
    started: bool,
    block: Option<RcBlock<IoBlock>>,
    /// The queue the listeners were added with, which their removal names again.
    listening: Option<DispatchRetained<DispatchQueue>>,
    listeners: Vec<Listener>,
    /// The default output at the build; 0 when Core Audio did not say.
    output: AudioObjectID,
    /// The devices whose rate was read at the build, and the rate.
    rates: Vec<(AudioObjectID, f64)>,
    rate: f64,
    channels: u32,
}

fn system() -> AudioObjectID {
    kAudioObjectSystemObject.unsigned_abs()
}

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn check(call: &'static str, status: i32) -> Result<(), SysInfoError> {
    if status == 0 {
        Ok(())
    } else {
        Err(SysInfoError::Os {
            call,
            message: format!("OSStatus {status}"),
        })
    }
}

/// Reads a property of one fixed size into `value`; the status of Core Audio when it is not 0.
///
/// # Safety
///
/// `T` must be the type the property has, and every value of those bytes that Core Audio writes must be a `T`.
unsafe fn read<T: Copy>(object: AudioObjectID, selector: AudioObjectPropertySelector, value: &mut T) -> i32 {
    let address = address(selector);
    let Ok(mut size) = u32::try_from(size_of::<T>()) else {
        return -1;
    };
    // SAFETY: `value` has room for the `size` bytes the call is told of, the caller says what may be written there, the
    // address and `size` live for the call, and no property read here takes a qualifier.
    unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(value).cast::<c_void>(),
        )
    }
}

/// Lets the Mac go to sleep by itself while this process reads its tap: Core Audio otherwise takes a power assertion
/// (`PreventUserIdleSystemSleep`) for a process whose device runs, and a tap runs in silence too. So a theme that shows the
/// sound would keep the Mac awake day and night, which only the Stay Awake switch may do (DESK-11). The property counts
/// for this process alone, the service, which plays no sound itself: its own assertion for Stay Awake, and those of the
/// renderers and of other programs that play, stay. The status of Core Audio.
fn let_the_mac_sleep() -> i32 {
    let address = address(kAudioHardwarePropertySleepingIsAllowed);
    let mut allowed: u32 = 1;
    // SAFETY: the property is a `UInt32`, whose size is given; the address and the value live for the call, and the
    // property takes no qualifier.
    unsafe {
        AudioObjectSetPropertyData(
            system(),
            NonNull::from(&address),
            0,
            ptr::null(),
            size_of::<u32>() as u32,
            NonNull::from(&mut allowed).cast::<c_void>(),
        )
    }
}

/// Room in a list for the programs that connect to Core Audio between the call that sizes it and the one that reads it, as
/// the reader of the playing programs in sucrose-platform has it: a list that no longer fits is cut or refused.
const NEWCOMERS: usize = 16;

/// The object ids a list property of the system object holds; empty when it cannot be read.
fn objects(selector: AudioObjectPropertySelector) -> Vec<AudioObjectID> {
    let address = address(selector);
    let mut size: u32 = 0;
    // SAFETY: the address and `size` are locals that live for the call; the property takes no qualifier.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            system(),
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    let mut list: Vec<AudioObjectID> = vec![0; size as usize / size_of::<AudioObjectID>() + NEWCOMERS];
    let mut size = u32::try_from(mem::size_of_val(list.as_slice())).unwrap_or(u32::MAX);
    // SAFETY: `list` has room for the `size` bytes the call is told of and takes any bytes as object ids; the address
    // and `size` live for the call, and the property takes no qualifier.
    let status = unsafe {
        AudioObjectGetPropertyData(
            system(),
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(list.as_mut_slice()).cast::<c_void>(),
        )
    };
    if status != 0 {
        return Vec::new();
    }
    // The call says how much of the room it used.
    list.truncate(size as usize / size_of::<AudioObjectID>());
    list
}

/// The process object of Core Audio of a process; `None` for a process that has none, one that never used sound.
fn process_object(process: u32) -> Option<AudioObjectID> {
    let pid = libc::pid_t::try_from(process).ok()?;
    let address = address(kAudioHardwarePropertyTranslatePIDToProcessObject);
    let mut object: AudioObjectID = 0;
    let mut size = u32::try_from(size_of::<AudioObjectID>()).ok()?;
    // SAFETY: the qualifier is the `pid_t` the property takes, with its size; `object` has room for the `size` bytes
    // the call is told of; every local lives for the call.
    let status = unsafe {
        AudioObjectGetPropertyData(
            system(),
            NonNull::from(&address),
            u32::try_from(size_of::<libc::pid_t>()).ok()?,
            (&raw const pid).cast::<c_void>(),
            NonNull::from(&mut size),
            NonNull::from(&mut object).cast::<c_void>(),
        )
    };
    (status == 0 && object != 0).then_some(object)
}

/// The processes whose output runs now.
fn playing() -> Vec<u32> {
    objects(kAudioHardwarePropertyProcessObjectList)
        .into_iter()
        .filter_map(|object| {
            let mut running: u32 = 0;
            // SAFETY: the property is a `UInt32`, a number.
            let status = unsafe { read(object, kAudioProcessPropertyIsRunningOutput, &mut running) };
            if status != 0 || running == 0 {
                return None;
            }
            let mut process: libc::pid_t = 0;
            // SAFETY: the property is a `pid_t`, a number.
            let status = unsafe { read(object, kAudioProcessPropertyPID, &mut process) };
            (status == 0).then(|| u32::try_from(process).ok()).flatten()
        })
        .collect()
}

/// The description of a private, unmuted tap.
fn describe_tap(scope: &Scope) -> objc2::rc::Retained<CATapDescription> {
    let processes: &[AudioObjectID] = match scope {
        Scope::Everything => &[],
        Scope::Processes(processes) => processes,
    };
    let numbers: Vec<_> = processes.iter().map(|object| NSNumber::new_u32(*object)).collect();
    let numbers = NSArray::from_retained_slice(&numbers);
    let allocated = CATapDescription::alloc();
    // SAFETY: both initializers take an array of numbers, the ids of process objects, and the setters below take what
    // their types say; the description is used on this thread only.
    unsafe {
        let description = match scope {
            Scope::Everything => CATapDescription::initStereoGlobalTapButExcludeProcesses(allocated, &numbers),
            Scope::Processes(_) => CATapDescription::initStereoMixdownOfProcesses(allocated, &numbers),
        };
        description.setName(&NSString::from_str("Sucrose"));
        description.setPrivate(true);
        description.setMuteBehavior(CATapMuteBehavior::Unmuted);
        description
    }
}

/// The dictionary of a private aggregate device made of the tap `tap` alone. `kAudioAggregateDeviceTapAutoStartKey` is
/// 0: with any other value the start of the device waits for the first sound of a tapped program.
fn aggregate(uid: &str, tap: &str) -> CFRetained<CFDictionary<CFString, CFType>> {
    let key = |name: &CStr| CFString::from_str(&name.to_string_lossy());
    let on = CFNumber::new_i32(1);
    let off = CFNumber::new_i32(0);
    let tap = CFString::from_str(tap);
    let values: [&CFType; 2] = [&tap, &on];
    let sub_tap = CFDictionary::from_slices(
        &[&*key(kAudioSubTapUIDKey), &*key(kAudioSubTapDriftCompensationKey)],
        &values,
    );
    let taps = CFArray::from_objects(&[&*sub_tap]);
    let name = CFString::from_str("Sucrose Audio");
    let uid = CFString::from_str(uid);
    let values: [&CFType; 5] = [&name, &uid, &on, &off, &taps];
    CFDictionary::from_slices(
        &[
            &*key(kAudioAggregateDeviceNameKey),
            &*key(kAudioAggregateDeviceUIDKey),
            &*key(kAudioAggregateDeviceIsPrivateKey),
            &*key(kAudioAggregateDeviceTapAutoStartKey),
            &*key(kAudioAggregateDeviceTapListKey),
        ],
        &values,
    )
}

/// What the IO block does with one buffer list: the first buffer goes into the sink. It runs on a real-time thread, so
/// it allocates nothing, takes no lock, logs nothing and cannot panic.
///
/// # Safety
///
/// `input` is a buffer list of 32-bit float samples that is valid for this call.
unsafe fn take(sink: &Sink, input: NonNull<AudioBufferList>) {
    // SAFETY: the caller guarantees a valid list, which holds at least the one buffer of the struct.
    let list = unsafe { input.as_ref() };
    let [buffer] = &list.mBuffers;
    if list.mNumberBuffers == 0 {
        return;
    }
    let channels = buffer.mNumberChannels.max(1) as usize;
    let samples = buffer.mDataByteSize as usize / size_of::<f32>();
    match NonNull::new(buffer.mData.cast::<f32>()) {
        Some(data) if data.is_aligned() => {
            // SAFETY: Core Audio says that the buffer holds `mDataByteSize` bytes, which are `samples` floats.
            sink.push(unsafe { slice::from_raw_parts(data.as_ptr(), samples) }, channels);
        }
        // No data: the time passed all the same.
        _ => sink.push_silence(samples / channels),
    }
}

impl Tap {
    /// Builds a tap of `scope` that feeds `sink` and starts it. With `reports` its listeners are added too.
    pub(super) fn open(
        scope: &Scope,
        sink: &Arc<Sink>,
        watch: &Arc<Watch>,
        reports: Option<&mpsc::Sender<Report>>,
    ) -> Result<Self, SysInfoError> {
        let mut this = Self {
            watch: Arc::clone(watch),
            tap: 0,
            device: 0,
            procedure: None,
            started: false,
            block: None,
            listening: None,
            listeners: Vec::new(),
            output: 0,
            rates: Vec::new(),
            rate: 0.0,
            channels: 0,
        };

        let mut output: AudioObjectID = 0;
        let asked = this
            .watch
            .during("kAudioHardwarePropertyDefaultOutputDevice", Kind::Long, || {
                // SAFETY: the property is an `AudioObjectID`, a number.
                unsafe { read(system(), kAudioHardwarePropertyDefaultOutputDevice, &mut output) }
            });
        if asked == 0 && output == 0 {
            return Err(SysInfoError::Os {
                call: "kAudioHardwarePropertyDefaultOutputDevice",
                message: "this Mac has no output device".to_owned(),
            });
        }
        this.output = output;

        let description = describe_tap(scope);
        let mut tap: AudioObjectID = 0;
        this.call("AudioHardwareCreateProcessTap", Kind::Long, || {
            // SAFETY: the description is live and `tap` is a local the call writes the new id to.
            unsafe { AudioHardwareCreateProcessTap(Some(&description), &raw mut tap) }
        })?;
        this.tap = tap;

        // SAFETY: a description of integers and a float, for which all zero bytes are a value.
        let mut format: AudioStreamBasicDescription = unsafe { mem::zeroed() };
        this.call("kAudioTapPropertyFormat", Kind::Long, || {
            // SAFETY: the property is an `AudioStreamBasicDescription`.
            unsafe { read(tap, kAudioTapPropertyFormat, &mut format) }
        })?;
        if format.mFormatID != kAudioFormatLinearPCM
            || format.mFormatFlags & kAudioFormatFlagIsFloat == 0
            || format.mBitsPerChannel != 32
        {
            return Err(SysInfoError::Os {
                call: "kAudioTapPropertyFormat",
                message: format!(
                    "the tap does not give 32-bit float samples (format {}, flags {}, {} bits)",
                    format.mFormatID, format.mFormatFlags, format.mBitsPerChannel
                ),
            });
        }
        this.channels = format.mChannelsPerFrame;

        // SAFETY: the description is live; its UUID is the one the tap was made with.
        let tapped = unsafe { description.UUID() }.UUIDString().to_string();
        let uid = format!("{DEVICE_UID_PREFIX}{}", NSUUID::new().UUIDString());
        let dictionary = aggregate(&uid, &tapped);
        let mut device: AudioObjectID = 0;
        this.call("AudioHardwareCreateAggregateDevice", Kind::Long, || {
            // SAFETY: the dictionary holds the keys and value types of an aggregate device, and `device` is a local the
            // call writes the new id to.
            unsafe { AudioHardwareCreateAggregateDevice(dictionary.as_opaque(), NonNull::from(&mut device)) }
        })?;
        this.device = device;

        // The rate the device runs at, which the samples have; the tap's own one only when the device does not say.
        let rate = this.nominal_rate(device).unwrap_or(format.mSampleRate);
        this.rate = rate;
        sink.set_rate(rate.round() as u32);

        let queue = DispatchQueue::new("dev.sucrose.tap", DispatchQueueAttr::SERIAL);
        let kept = Arc::clone(sink);
        let block: RcBlock<IoBlock> = RcBlock::new(
            move |_now: NonNull<AudioTimeStamp>,
                  input: NonNull<AudioBufferList>,
                  _input_time: NonNull<AudioTimeStamp>,
                  _output: NonNull<AudioBufferList>,
                  _output_time: NonNull<AudioTimeStamp>| {
                // SAFETY: Core Audio hands the block the input list of this cycle, in the float format checked above.
                unsafe { take(&kept, input) }
            },
        );
        let mut procedure: AudioDeviceIOProcID = None;
        this.call("AudioDeviceCreateIOProcIDWithBlock", Kind::Long, || {
            // SAFETY: `procedure` is a local the call writes to; the queue and the block are live, and the tap keeps the
            // block until the IO proc is destroyed.
            unsafe {
                AudioDeviceCreateIOProcIDWithBlock(
                    NonNull::from(&mut procedure),
                    device,
                    Some(&queue),
                    RcBlock::as_ptr(&block),
                )
            }
        })?;
        this.procedure = procedure;
        this.block = Some(block);

        this.call("AudioDeviceStart", Kind::Long, || {
            // SAFETY: `procedure` is the IO proc made above for this device.
            unsafe { AudioDeviceStart(device, procedure) }
        })?;
        this.started = true;

        if let Some(reports) = reports {
            this.listen_for_changes(reports);
        }
        Ok(this)
    }

    /// The default output, a restarted Core Audio, and the life and rate of the aggregate device and of the default
    /// output (a Bluetooth headset that opens its microphone changes its rate). A listener that cannot be added is left
    /// out: the zeros of a tap that went dead still ask for a new one. Only a restarted Core Audio is taken at its word;
    /// every other call has [`Tap::changed`] look.
    fn listen_for_changes(&mut self, reports: &mpsc::Sender<Report>) {
        self.listening = Some(DispatchQueue::new(
            "dev.sucrose.tap.listeners",
            DispatchQueueAttr::SERIAL,
        ));
        self.listen(
            system(),
            kAudioHardwarePropertyDefaultOutputDevice,
            reports,
            Report::MayHaveChanged,
        );
        self.listen(
            system(),
            kAudioHardwarePropertyServiceRestarted,
            reports,
            Report::Event(TapEvent::ServiceRestarted),
        );
        for device in [self.device, self.output] {
            if device == 0 {
                continue;
            }
            self.listen(
                device,
                kAudioDevicePropertyDeviceIsAlive,
                reports,
                Report::MayHaveChanged,
            );
            if let Ok(rate) = self.nominal_rate(device) {
                self.rates.push((device, rate));
                self.listen(
                    device,
                    kAudioDevicePropertyNominalSampleRate,
                    reports,
                    Report::MayHaveChanged,
                );
            }
        }
    }

    fn listen(
        &mut self,
        object: AudioObjectID,
        selector: AudioObjectPropertySelector,
        reports: &mpsc::Sender<Report>,
        report: Report,
    ) {
        let Some(queue) = &self.listening else {
            return;
        };
        let reports = reports.clone();
        let block: RcBlock<ListenerBlock> = RcBlock::new(move |_: u32, _: NonNull<AudioObjectPropertyAddress>| {
            // Nobody listens any more once the capture has ended.
            let _ = reports.send(report.clone());
        });
        let address = address(selector);
        let added = self.call("AudioObjectAddPropertyListenerBlock", Kind::Short, || {
            // SAFETY: the address, the queue and the block are live; the tap keeps the block until it has removed it.
            unsafe {
                AudioObjectAddPropertyListenerBlock(
                    object,
                    NonNull::from(&address),
                    Some(queue),
                    RcBlock::as_ptr(&block),
                )
            }
        });
        match added {
            Ok(()) => self.listeners.push(Listener {
                object,
                selector,
                block,
            }),
            Err(error) => tracing::debug!(%error, selector, "a change of the sound of the Mac is not listened for"),
        }
    }

    /// One call of the build, named while it runs; nothing more is built once the capture has ended.
    fn call(&self, name: &'static str, kind: Kind, call: impl FnOnce() -> i32) -> Result<(), SysInfoError> {
        if self.watch.closed() {
            return Err(SysInfoError::Os {
                call: name,
                message: "the capture has ended".to_owned(),
            });
        }
        check(name, self.watch.during(name, kind, call))
    }

    fn nominal_rate(&self, device: AudioObjectID) -> Result<f64, SysInfoError> {
        let mut rate = 0.0_f64;
        self.call("kAudioDevicePropertyNominalSampleRate", Kind::Short, || {
            // SAFETY: the property is a `Float64`, a number.
            unsafe { read(device, kAudioDevicePropertyNominalSampleRate, &mut rate) }
        })?;
        if rate >= 1.0 {
            Ok(rate)
        } else {
            Err(SysInfoError::Os {
                call: "kAudioDevicePropertyNominalSampleRate",
                message: "the device has no rate".to_owned(),
            })
        }
    }

    /// What is another than at the build, read anew. A default output or a rate that cannot be read is no change, a device
    /// whose life cannot be read is gone.
    fn changed(&self) -> Option<TapEvent> {
        let mut output: AudioObjectID = 0;
        let asked = self
            .watch
            .during("kAudioHardwarePropertyDefaultOutputDevice", Kind::Short, || {
                // SAFETY: the property is an `AudioObjectID`, a number.
                unsafe { read(system(), kAudioHardwarePropertyDefaultOutputDevice, &mut output) }
            });
        if asked == 0 && output != self.output {
            return Some(TapEvent::DefaultOutput);
        }
        if [self.device, self.output]
            .into_iter()
            .any(|device| device != 0 && !self.alive(device))
        {
            return Some(TapEvent::DeviceDied);
        }
        self.rate_changed().then_some(TapEvent::RateChanged)
    }

    fn alive(&self, device: AudioObjectID) -> bool {
        let mut alive: u32 = 0;
        let status = self.watch.during("kAudioDevicePropertyDeviceIsAlive", Kind::Short, || {
            // SAFETY: the property is a `UInt32`, a number.
            unsafe { read(device, kAudioDevicePropertyDeviceIsAlive, &mut alive) }
        });
        status == 0 && alive != 0
    }

    /// Whether a device of the tap runs at another rate than at the build.
    fn rate_changed(&self) -> bool {
        self.rates
            .iter()
            .any(|&(device, rate)| self.nominal_rate(device).is_ok_and(|now| (now - rate).abs() > 0.5))
    }

    /// One call of the teardown, made also when the capture has ended; whether it worked. It waits like the build while
    /// macOS's question stands, so it has the same limit.
    fn undo(&self, name: &'static str, call: impl FnOnce() -> i32) -> bool {
        let done = check(name, self.watch.during(name, Kind::Long, call));
        if let Err(error) = &done {
            tracing::debug!(%error, "a part of the tap of the Mac's sound was not taken down");
        }
        done.is_ok()
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            for listener in mem::take(&mut self.listeners) {
                let address = address(listener.selector);
                let removed = self.listening.as_ref().is_some_and(|queue| {
                    self.undo("AudioObjectRemovePropertyListenerBlock", || {
                        // SAFETY: the object, address, queue and block are those the listener was added with.
                        unsafe {
                            AudioObjectRemovePropertyListenerBlock(
                                listener.object,
                                NonNull::from(&address),
                                Some(queue),
                                RcBlock::as_ptr(&listener.block),
                            )
                        }
                    })
                });
                // A device that is gone refuses the removal; a block that may still be called stays.
                if !removed {
                    mem::forget(listener.block);
                }
            }
            // The block of the IO proc stays when a stop or a destroy fails: Core Audio may still call it.
            let mut keep = false;
            let (device, procedure) = (self.device, self.procedure);
            if procedure.is_some() {
                if self.started {
                    keep |= !self.undo("AudioDeviceStop", || {
                        // SAFETY: the IO proc was made for this device and is not destroyed yet.
                        unsafe { AudioDeviceStop(device, procedure) }
                    });
                }
                keep |= !self.undo("AudioDeviceDestroyIOProcID", || {
                    // SAFETY: as above; the procedure is not used after this.
                    unsafe { AudioDeviceDestroyIOProcID(device, procedure) }
                });
            }
            if device != 0 {
                self.undo("AudioHardwareDestroyAggregateDevice", || {
                    // SAFETY: the aggregate device this tap made, destroyed once.
                    unsafe { AudioHardwareDestroyAggregateDevice(device) }
                });
            }
            let tap = self.tap;
            if tap != 0 {
                self.undo("AudioHardwareDestroyProcessTap", || {
                    // SAFETY: the tap this value made, destroyed once.
                    unsafe { AudioHardwareDestroyProcessTap(tap) }
                });
            }
            if let Some(block) = self.block.take()
                && keep
            {
                mem::forget(block);
            }
        });
    }
}

/// The body of the Core Audio thread of a capture: it carries out the orders of the supervisor until their channel
/// closes, and then takes its tap down.
pub(super) fn run(link: Link) {
    let Link {
        orders,
        reports,
        sink,
        watch,
    } = link;
    // The first call of Core Audio, so a hang of it is named like any other.
    watch.during(
        "kAudioHardwarePropertyRunLoop",
        Kind::Long,
        sucrose_platform::core_audio_on_own_thread,
    );
    let mut tap: Option<Tap> = None;
    let mut warned = false;
    let mut kept_awake = false;
    // The supervisor is gone when a report cannot be sent, and the next look at the orders ends this thread.
    let tell = |event: TapEvent| {
        let _ = reports.send(Report::Event(event));
    };
    while let Ok(order) = orders.recv() {
        if watch.closed() {
            break;
        }
        autoreleasepool(|_| match order {
            Order::Build => {
                // The tap that stands goes first: two of them would feed one sink.
                tap = None;
                // Before the device starts, and again for each one: a restarted Core Audio may not know it any more.
                let status = watch.during("kAudioHardwarePropertySleepingIsAllowed", Kind::Long, let_the_mac_sleep);
                if status != 0 && !kept_awake {
                    kept_awake = true;
                    tracing::warn!(
                        status,
                        "the Mac does not go to sleep by itself while a wallpaper shows its sound"
                    );
                }
                match Tap::open(&Scope::Everything, &sink, &watch, Some(&reports)) {
                    Ok(built) => {
                        tracing::info!(
                            rate = built.rate,
                            channels = built.channels,
                            "the sound of the Mac is tapped"
                        );
                        warned = false;
                        tap = Some(built);
                        tell(TapEvent::Built);
                    }
                    Err(error) => {
                        if !warned && !watch.closed() {
                            warned = true;
                            tracing::warn!(%error, "the sound of the Mac cannot be captured, it is tried again");
                        }
                        tell(TapEvent::Failed);
                    }
                }
            }
            Order::TearDown => tap = None,
            Order::Playing => tell(TapEvent::Zeros {
                playing: watch.during("kAudioHardwarePropertyProcessObjectList", Kind::Short, playing),
            }),
            Order::Check => {
                if let Some(event) = tap.as_ref().and_then(Tap::changed) {
                    tell(event);
                }
            }
        });
    }
    drop(tap);
}

/// See [`super::process_sound`].
pub(super) fn process_sound(processes: &[u32], window: Duration) -> Result<ProcessSound, SysInfoError> {
    autoreleasepool(|_| {
        sucrose_platform::core_audio_on_own_thread();
        let objects: Vec<AudioObjectID> = processes
            .iter()
            .filter_map(|process| process_object(*process))
            .collect();
        if objects.is_empty() {
            thread::sleep(window);
            return Ok(ProcessSound {
                processes: 0,
                peak: 0.0,
            });
        }
        let count = objects.len();
        let sink = Arc::new(Sink::new(48_000));
        let watch = Arc::default();
        let tap = Tap::open(&Scope::Processes(objects), &sink, &watch, None)?;
        thread::sleep(window);
        drop(tap);
        Ok(ProcessSound {
            processes: count,
            peak: sink.peak(),
        })
    })
}

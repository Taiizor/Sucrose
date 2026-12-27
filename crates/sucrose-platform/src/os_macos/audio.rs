//! Which processes of the Mac have sound (06-CONTEXT D-09): the process objects Core Audio keeps since macOS 14.2, each
//! with its process id, its bundle id and whether its output runs. Flags and numbers only: no sound is read, and macOS
//! asks for no permission (06-54 d_sound_list). A bundle id is compared in [`crate::audio`] and is never logged.
//!
//! While macOS's question about the sound of the Mac stands, no Core Audio call of any process returns for about 30 s
//! (06-54 d_tap_unasked), so every call here runs inside one [`BoundedRead`]: the sound scan is joined on the service's
//! main loop when its rule is switched off and at Quit, and a call that hangs may hold it for [`LIMIT`] once, not longer.

use std::{
    collections::BTreeSet,
    ffi::c_void,
    io, mem,
    ptr::{self, NonNull},
    sync::{LazyLock, Once},
    time::Duration,
};

use objc2::rc::autoreleasepool;
use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress,
    AudioObjectPropertySelector, AudioObjectSetPropertyData, kAudioHardwarePropertyProcessObjectList,
    kAudioHardwarePropertyRunLoop, kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
    kAudioObjectSystemObject, kAudioProcessPropertyBundleID, kAudioProcessPropertyIsRunningOutput,
    kAudioProcessPropertyPID,
};
use objc2_core_foundation::{CFRetained, CFString};

use super::responsible::responsible_pid;
use crate::{
    PlatformError,
    audio::{self, BoundedRead, MacSound},
};

/// How long one reading of Core Audio may take. On the idle hosted Macs the first call of a process took 25 to 586 ms, the
/// longest on macos-26-intel (06-54, run 51989344290).
const LIMIT: Duration = Duration::from_secs(2);

/// What one process object says.
struct Object {
    process: u32,
    bundle: String,
    running: bool,
}

/// Room in the list for the programs that connect to Core Audio between the call that sizes it and the one that reads it.
const NEWCOMERS: usize = 16;

/// The one reader of Core Audio in this process: at most one thread is ever inside it.
static READS: LazyLock<BoundedRead<Result<Vec<Object>, PlatformError>>> = LazyLock::new(BoundedRead::new);

/// See [`crate::core_audio_on_own_thread`]. Core Audio attaches its notification handlers to the run loop of the main
/// thread; when `kAudioHardwarePropertyRunLoop` is set to null it makes a thread of its own for them (Apple's
/// AudioHardwareDeprecated.h). PortAudio (`PaMacCore_Initialize`) and RtAudio (`RtApiCore`) set the same before their
/// first call; RtAudio's reason is that properties are otherwise not read and updated correctly.
pub(crate) fn core_audio_on_own_thread() {
    static ASKED: Once = Once::new();
    ASKED.call_once(|| {
        let address = address(kAudioHardwarePropertyRunLoop);
        let mut run_loop: *const c_void = ptr::null();
        // SAFETY: the property is a `CFRunLoopRef`, a pointer that may be null; the address and the value live for the
        // call, and the property takes no qualifier.
        let status = unsafe {
            AudioObjectSetPropertyData(
                kAudioObjectSystemObject.unsigned_abs(),
                NonNull::from(&address),
                0,
                ptr::null(),
                size_of::<*const c_void>() as u32,
                NonNull::from(&mut run_loop).cast::<c_void>(),
            )
        };
        if status != 0 {
            tracing::debug!(status, "Core Audio keeps its notifications on the main thread");
        }
    });
}

/// Every process object, read within [`LIMIT`].
fn objects() -> Result<Vec<Object>, PlatformError> {
    READS
        .read(LIMIT, || autoreleasepool(|_| read_objects()))
        .unwrap_or_else(|| {
            Err(PlatformError::Failed {
                context: "reading the processes with sound",
                message: "Core Audio does not answer".to_owned(),
            })
        })
}

/// Every process object Core Audio knows now. One that goes while it is read is left out.
fn read_objects() -> Result<Vec<Object>, PlatformError> {
    core_audio_on_own_thread();
    let system = kAudioObjectSystemObject.unsigned_abs();
    let address = address(kAudioHardwarePropertyProcessObjectList);
    let mut size: u32 = 0;
    // SAFETY: the address and `size` are locals that live for the call; the property takes no qualifier.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            system,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
        )
    };
    check("sizing the list of processes with sound", status)?;
    let mut list: Vec<AudioObjectID> = vec![0; size as usize / size_of::<AudioObjectID>() + NEWCOMERS];
    let mut size = u32::try_from(mem::size_of_val(list.as_slice())).unwrap_or(u32::MAX);
    // SAFETY: `list` has room for the `size` bytes the call is told of and takes any bytes as object ids; the address
    // and `size` live for the call, and the property takes no qualifier.
    let status = unsafe {
        AudioObjectGetPropertyData(
            system,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(list.as_mut_slice()).cast::<c_void>(),
        )
    };
    check("listing the processes with sound", status)?;
    // The call says how much of the room it used.
    list.truncate(size as usize / size_of::<AudioObjectID>());
    Ok(list.into_iter().filter_map(read_object).collect())
}

/// One process object; `None` when it does not give its process or its state any more.
fn read_object(object: AudioObjectID) -> Option<Object> {
    // SAFETY: the property is a `pid_t`, a number.
    let process = unsafe { value::<libc::pid_t>(object, kAudioProcessPropertyPID, 0) }?;
    // SAFETY: the property is a `UInt32`, a number.
    let running = unsafe { value::<u32>(object, kAudioProcessPropertyIsRunningOutput, 0) }? != 0;
    Some(Object {
        process: u32::try_from(process).ok()?,
        bundle: bundle_id(object),
        running,
    })
}

/// The bundle id of a process object; empty for a process without one.
fn bundle_id(object: AudioObjectID) -> String {
    // SAFETY: the property is a `CFStringRef`, a pointer that may be null.
    let text = unsafe { value::<*const CFString>(object, kAudioProcessPropertyBundleID, ptr::null()) };
    let Some(text) = text.and_then(|text| NonNull::new(text.cast_mut())) else {
        return String::new();
    };
    // SAFETY: a string Core Audio returns as a property value is the caller's to release (AudioHardware.h), and this
    // is the one owner.
    unsafe { CFRetained::from_raw(text) }.to_string()
}

/// A property of one fixed size; `None` when the object does not give it.
///
/// # Safety
///
/// `T` must be the type the property has, and every value of those bytes that Core Audio writes must be a `T`.
unsafe fn value<T: Copy>(object: AudioObjectID, selector: AudioObjectPropertySelector, start: T) -> Option<T> {
    let address = address(selector);
    let mut value = start;
    let mut size = u32::try_from(size_of::<T>()).ok()?;
    // SAFETY: `value` has room for the `size` bytes the call is told of, the caller says what may be written there,
    // the address and `size` live for the call, and no property read here takes a qualifier.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    (status == 0 && size as usize == size_of::<T>()).then_some(value)
}

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn check(context: &'static str, status: i32) -> Result<(), PlatformError> {
    if status == 0 {
        Ok(())
    } else {
        Err(PlatformError::Os { context, code: status })
    }
}

/// What the process table says about a process; an error for one that has ended or belongs to another user.
fn process_info(pid: u32) -> io::Result<libc::proc_bsdinfo> {
    let pid = libc::pid_t::try_from(pid).map_err(io::Error::other)?;
    // SAFETY: proc_bsdinfo holds integers and character arrays only, for which all zero bytes are a valid value.
    let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
    let size = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()).map_err(io::Error::other)?;
    // SAFETY: the buffer is `info`, exactly `size` bytes that the call may write and that live for the whole call.
    let written = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    if written == size {
        Ok(info)
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The parent of a process; `None` for one that went or belongs to another user.
fn parent_of(pid: u32) -> Option<u32> {
    process_info(pid).ok().map(|info| info.pbi_ppid)
}

/// Whether a process has ended, also while its parent has not looked after it yet. The process of another user has not:
/// that one is refused with another error (XNU's proc_info.c).
fn ended(pid: u32) -> bool {
    process_info(pid).is_err_and(|error| error.raw_os_error() == Some(libc::ESRCH))
}

/// The (process, parent) pairs of the processes that tell them. Every descendant of the service belongs to its user, so
/// none of them is left out.
fn processes() -> Vec<(u32, u32)> {
    // SAFETY: a null buffer of size 0 asks for the number of processes.
    let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
    let Ok(count) = usize::try_from(count) else {
        return Vec::new();
    };
    // Room for the processes that start between the two calls.
    let mut pids: Vec<libc::pid_t> = vec![0; count + 64];
    let bytes = libc::c_int::try_from(mem::size_of_val(pids.as_slice())).unwrap_or(libc::c_int::MAX);
    // SAFETY: `pids` has room for the `bytes` bytes the call is told of and lives for the call. It answers with the
    // number of processes written.
    let listed = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(usize::try_from(listed).unwrap_or(0));
    pids.into_iter()
        .filter_map(|pid| u32::try_from(pid).ok())
        .filter_map(|pid| Some((pid, parent_of(pid)?)))
        .collect()
}

/// See [`crate::sounds`].
pub(crate) fn sounds() -> Result<Vec<MacSound>, PlatformError> {
    Ok(objects()?
        .into_iter()
        .map(|object| MacSound {
            process: object.process,
            parent: parent_of(object.process).unwrap_or(0),
            responsible: responsible_pid(object.process),
            bundle: object.bundle,
            running: object.running,
        })
        .collect())
}

/// Whether a program other than the service `own` and what belongs to it has sound now.
pub(super) fn other_audio_playing(own: u32) -> Result<bool, PlatformError> {
    audio::heard_twice(|| heard(own))
}

/// One reading for [`other_audio_playing`].
fn heard(own: u32) -> Result<bool, PlatformError> {
    let mut sounds = sounds()?;
    // While nothing runs there is nothing to ask the process table about.
    if !sounds.iter().any(|sound| sound.running) {
        return Ok(false);
    }
    let tree = audio::descendants(own, &processes());
    // Core Audio may list a process for a moment after its end, when nothing tells any more whose it was.
    sounds.retain(|sound| !ended(sound.process));
    Ok(audio::sounds_for_another(&sounds, &tree, responsible_pid(own)))
}

/// See [`crate::own_sound_processes`].
pub(crate) fn own_sound_processes(root: u32) -> Vec<u32> {
    let tree = audio::descendants(root, &processes());
    let mut own: BTreeSet<u32> = tree.iter().copied().collect();
    if let Ok(sounds) = sounds() {
        let holder = responsible_pid(root);
        own.extend(
            sounds
                .iter()
                .filter(|sound| sound.process != 0 && audio::is_own(sound, &tree, holder))
                .map(|sound| sound.process),
        );
    }
    own.into_iter().collect()
}

//! The tap of the Mac's sound against a known tone (06-CONTEXT D-09). Every test needs the permission row for the sound
//! of the Mac, so all are ignored and run in the audio step of rust.yml behind the step that writes it. `afplay` plays the
//! tone; no sample is kept, only peaks and band numbers are printed.
#![cfg(target_os = "macos")]
#![allow(unsafe_code, clippy::print_stdout)]
#![warn(clippy::undocumented_unsafe_blocks)]

#[path = "pmset.rs"]
mod pmset;

use std::{
    ffi::c_void,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    mem,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::{self, NonNull},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID, AudioObjectPropertyAddress,
    AudioObjectPropertyScope, AudioObjectPropertySelector, AudioObjectSetPropertyData,
    kAudioDevicePropertyDeviceCanBeDefaultDevice, kAudioDevicePropertyDeviceUID,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyDevices, kAudioHardwarePropertySleepingIsAllowed,
    kAudioHardwarePropertyTapList, kAudioHardwarePropertyTranslateUIDToDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject,
};
use objc2_core_foundation::{CFRetained, CFString};
use sucrose_sysinfo::{AudioCapture, DEVICE_UID_PREFIX, ProcessSound, process_sound};

/// The tone and its height: what 06-PROBE.md d_tap_hears heard about 200 thousandths of.
const TONE: f64 = 440.0;
const HEIGHT: f64 = 0.2;
/// A band value above this is sound, not rounding.
const HEARD: f64 = 0.003;
const RATE: u32 = 48_000;
/// Set in the test program that is started a second time to be killed.
const CHILD: &str = "SUCROSE_TAP_CHILD";
const CHILD_SAYS: &str = "macos audio child uid=";

/// A folder of this test program, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sucrose-tap-{}-{name}", std::process::id()));
        fs::create_dir_all(&path).expect("a scratch folder");
        Self(path)
    }

    /// A 16-bit stereo WAV of `seconds` seconds with a sine of [`TONE`] as high as `height`; 0 gives zeros alone.
    fn wav(&self, name: &str, seconds: u32, height: f64) -> PathBuf {
        let frames = RATE * seconds;
        let data = frames * 4;
        let mut bytes = Vec::with_capacity(data as usize + 44);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(data + 36).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        for value in [16, 0x0002_0001, RATE, RATE * 4, 0x0010_0004_u32] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for frame in 0..frames {
            let angle = f64::from(frame) * TONE * std::f64::consts::TAU / f64::from(RATE);
            let sample = ((angle.sin() * height * 32_767.0) as i16).to_le_bytes();
            bytes.extend_from_slice(&sample);
            bytes.extend_from_slice(&sample);
        }
        let path = self.0.join(name);
        fs::write(&path, bytes).expect("a WAV file");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A program this test started, killed when dropped.
struct Started(Child);

impl Started {
    fn afplay(file: &Path) -> Self {
        Self(
            Command::new("/usr/bin/afplay")
                .arg(file)
                .spawn()
                .expect("afplay starts"),
        )
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Looks every 100 ms until `done` holds or `limit` has passed; whether it held.
fn wait_for(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

/// The mono bands the capture gives now.
fn bands(capture: &AudioCapture) -> Vec<f64> {
    capture.snapshot()["Data"]
        .as_array()
        .expect("128 bands")
        .iter()
        .map(|band| band.as_f64().expect("a number"))
        .collect()
}

/// The highest band and its number.
fn highest(capture: &AudioCapture) -> (usize, f64) {
    highest_of(&bands(capture))
}

fn highest_of(bands: &[f64]) -> (usize, f64) {
    bands
        .iter()
        .copied()
        .enumerate()
        .fold((0, 0.0), |high, band| if band.1 > high.1 { band } else { high })
}

/// The band of the legacy visualizer that holds [`TONE`]: 128 bands from 20 Hz to 16 kHz on a logarithmic scale.
fn tone_band() -> usize {
    ((TONE / 20.0).ln() / (16_000.0_f64 / 20.0).ln() * 128.0) as usize
}

fn band_hertz(band: usize) -> f64 {
    20.0 * 800.0_f64.powf((band as f64 + 0.5) / 128.0)
}

/// Starts a capture and waits until its device stands, so that a tone played afterwards meets a tap. What the capture logs
/// (each tap that is built, the call and the status of one that is not, a call that hangs) goes to stderr.
fn capture() -> AudioCapture {
    // Only the first capture of the program sets it.
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();
    let capture = AudioCapture::start().expect("the capture starts");
    assert_eq!(capture.format(), "Core Audio tap");
    assert!(
        wait_for(seconds(15), || !own_devices().is_empty()),
        "no tap was built within 15 s, see the log lines above for the call that failed or hangs"
    );
    // The device is listed before it is started.
    thread::sleep(seconds(1));
    capture
}

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

fn system() -> AudioObjectID {
    kAudioObjectSystemObject.unsigned_abs()
}

/// A number property of an object in a scope; 0 when it has none.
fn number(object: AudioObjectID, selector: AudioObjectPropertySelector, scope: AudioObjectPropertyScope) -> u32 {
    let address = AudioObjectPropertyAddress {
        mScope: scope,
        ..address(selector)
    };
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: every property read here is a `UInt32` or an `AudioObjectID`, which is one; `value` has room for the `size`
    // bytes the call is told of, every local lives for the call, and none takes a qualifier.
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
    if status == 0 { value } else { 0 }
}

/// Sets a number property of the system object; the status of Core Audio.
fn set_number(selector: AudioObjectPropertySelector, mut value: u32) -> i32 {
    let address = address(selector);
    // SAFETY: every property set here is a `UInt32` or an `AudioObjectID`, which is one, and its size is given; the
    // address and the value live for the call, and none takes a qualifier.
    unsafe {
        AudioObjectSetPropertyData(
            system(),
            NonNull::from(&address),
            0,
            ptr::null(),
            size_of::<u32>() as u32,
            NonNull::from(&mut value).cast::<c_void>(),
        )
    }
}

/// The object ids of a list property of the system object.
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
    assert_eq!(status, 0, "the size of the list {selector:#x}");
    let mut list: Vec<AudioObjectID> = vec![0; size as usize / size_of::<AudioObjectID>()];
    if list.is_empty() {
        return list;
    }
    let mut size = u32::try_from(mem::size_of_val(list.as_slice())).expect("a small list");
    // SAFETY: `list` has room for the `size` bytes the call is told of and takes any bytes as object ids.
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
    assert_eq!(status, 0, "the list {selector:#x}");
    list.truncate(size as usize / size_of::<AudioObjectID>());
    list
}

/// The UID of a device; `None` for one that went meanwhile.
fn device_uid(device: AudioObjectID) -> Option<String> {
    let address = address(kAudioDevicePropertyDeviceUID);
    let mut text: *const CFString = ptr::null();
    let mut size = u32::try_from(size_of::<*const CFString>()).ok()?;
    // SAFETY: the property is a `CFStringRef`, for which `text` has room.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&address),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut text).cast::<c_void>(),
        )
    };
    let text = NonNull::new(text.cast_mut()).filter(|_| status == 0)?;
    // SAFETY: a string Core Audio returns as a property value is the caller's to release, and this is the one owner.
    Some(unsafe { CFRetained::from_raw(text) }.to_string())
}

/// The UIDs of the devices of a tap of Sucrose that this process sees: its own private ones.
fn own_devices() -> Vec<String> {
    objects(kAudioHardwarePropertyDevices)
        .into_iter()
        .filter_map(device_uid)
        .filter(|uid| uid.starts_with(DEVICE_UID_PREFIX))
        .collect()
}

/// The device Core Audio knows under `uid`; 0 for none.
fn device_of(uid: &str) -> AudioObjectID {
    let address = address(kAudioHardwarePropertyTranslateUIDToDevice);
    let uid = CFString::from_str(uid);
    let qualifier: *const CFString = &raw const *uid;
    let mut device: AudioObjectID = 0;
    let mut size = u32::try_from(size_of::<AudioObjectID>()).expect("four bytes");
    // SAFETY: the qualifier is the `CFStringRef` the property takes, alive for the call, with its size; `device` has room
    // for the `size` bytes the call is told of.
    let status = unsafe {
        AudioObjectGetPropertyData(
            system(),
            NonNull::from(&address),
            u32::try_from(size_of::<*const CFString>()).expect("a pointer"),
            (&raw const qualifier).cast::<c_void>(),
            NonNull::from(&mut size),
            NonNull::from(&mut device).cast::<c_void>(),
        )
    };
    assert_eq!(status, 0, "kAudioHardwarePropertyTranslateUIDToDevice");
    device
}

#[test]
#[ignore = "needs the permission row of the audio step of rust.yml"]
fn a_tone_moves_the_bands_and_silence_rests_them() {
    let scratch = Scratch::new("tone");
    let tone = scratch.wav("tone.wav", 5, HEIGHT);
    let capture = capture();

    let mut player = Started::afplay(&tone);
    let heard = wait_for(seconds(5), || highest(&capture).1 > HEARD);
    assert!(
        heard,
        "the tone moved no band within 5 s (is the permission row there?)"
    );
    // The best of two seconds: a tap of macOS 26 can go deaf within them (06-PROBE.md d_tap_hears), and its bands then
    // fall below half within a second. The line says when.
    let since = Instant::now();
    let (mut band, mut peak, mut all) = (0, 0.0, Vec::new());
    let mut deaf_after = None;
    while since.elapsed() < seconds(2) {
        let now = bands(&capture);
        let (number, value) = highest_of(&now);
        if value > peak {
            (band, peak, all) = (number, value, now);
        }
        if value > peak / 2.0 {
            deaf_after = None;
        } else if deaf_after.is_none() {
            deaf_after = Some(since.elapsed().as_millis());
        }
        thread::sleep(Duration::from_millis(100));
    }
    println!(
        "macos audio: tap heard peak={peak:.3} band={:.0} deaf_after={}",
        band_hertz(band),
        deaf_after.map_or("none".to_owned(), |after| format!("{after} ms"))
    );
    assert!(
        band.abs_diff(tone_band()) <= 1,
        "the highest band is {band} ({:.0} Hz), the tone is in band {}",
        band_hertz(band),
        tone_band()
    );
    assert!(
        all.iter()
            .enumerate()
            .all(|(other, value)| other.abs_diff(tone_band()) <= 3 || *value < peak / 2.0),
        "bands far from the tone are as high as its own: {all:?}"
    );

    let status = player.0.wait().expect("afplay ends");
    assert!(status.success(), "afplay: {status}");
    thread::sleep(seconds(3));
    let rest = highest(&capture).1;
    println!("macos audio: tap rests highest={rest:.4} after the tone");
    assert!(rest < peak / 10.0, "3 s after the tone a band is still at {rest}");
}

#[test]
#[ignore = "needs the permission row of the audio step of rust.yml"]
fn a_tap_of_one_program_hears_only_that_one() {
    let scratch = Scratch::new("one");
    let tone = Started::afplay(&scratch.wav("tone.wav", 40, HEIGHT));
    let silent = Started::afplay(&scratch.wav("zeros.wav", 40, 0.0));
    let listen = |program: &Started| -> ProcessSound {
        process_sound(&[program.0.id()], seconds(2)).expect("the tap of one program")
    };

    let mut loud = ProcessSound {
        processes: 0,
        peak: 0.0,
    };
    wait_for(seconds(10), || {
        loud = listen(&tone);
        loud.peak > 0.003
    });
    let mut quiet = ProcessSound {
        processes: 0,
        peak: 0.0,
    };
    wait_for(seconds(10), || {
        quiet = listen(&silent);
        quiet.processes == 1
    });
    let again = listen(&tone);
    println!(
        "macos audio: one program tone={:.3} silent={:.3} processes={}/{}",
        again.peak, quiet.peak, again.processes, quiet.processes
    );

    assert_eq!(loud.processes, 1, "afplay with the tone has no process object");
    assert!(loud.peak > 0.003, "the tone of one program is not heard: {}", loud.peak);
    assert!(again.peak > 0.003, "the tone went away: {}", again.peak);
    assert_eq!(quiet.processes, 1, "afplay with the zeros has no process object");
    assert_eq!(quiet.peak, 0.0, "the other program's tone is in the tap");
}

/// What the second test program does: capture, say which device it made, and wait to be killed.
fn be_killed() {
    let capture = capture();
    let uid = own_devices().pop().expect("its own device");
    println!("{CHILD_SAYS}{uid}");
    std::io::stdout().flush().expect("stdout");
    thread::sleep(seconds(60));
    drop(capture);
}

#[test]
#[ignore = "needs the permission row of the audio step of rust.yml"]
fn a_dropped_or_killed_capture_leaves_no_device_behind() {
    if std::env::var_os(CHILD).is_some() {
        return be_killed();
    }
    // Another program may have a tap that everybody sees.
    let others = objects(kAudioHardwarePropertyTapList).len();
    let capture = capture();
    assert!(
        wait_for(seconds(5), || own_devices().len() == 1),
        "not exactly one device: {:?}",
        own_devices()
    );
    assert_eq!(
        objects(kAudioHardwarePropertyTapList).len(),
        others + 1,
        "exactly one tap more than the {others} before"
    );
    let dropped = Instant::now();
    drop(capture);
    let took = dropped.elapsed();
    assert!(took < Duration::from_millis(300), "the drop took {took:?}");
    assert!(
        wait_for(seconds(3), || own_devices().is_empty()
            && objects(kAudioHardwarePropertyTapList).len() == others),
        "after the drop: devices {:?}, taps {} and not {others}",
        own_devices(),
        objects(kAudioHardwarePropertyTapList).len()
    );

    let mut child = Started(
        Command::new(std::env::current_exe().expect("this program"))
            .args([
                "--exact",
                "a_dropped_or_killed_capture_leaves_no_device_behind",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .stdout(Stdio::piped())
            .spawn()
            .expect("the test program starts again"),
    );
    let output = child.0.stdout.take().expect("piped");
    let (said, uid) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            // The harness writes the name of the test on the same line.
            if let Some((_, uid)) = line.split_once(CHILD_SAYS) {
                let _ = said.send(uid.trim().to_owned());
            }
        }
    });
    let uid = uid
        .recv_timeout(seconds(30))
        .expect("the second program says its device");
    assert!(uid.starts_with(DEVICE_UID_PREFIX), "{uid}");
    // Its device and tap are private: Apple's headers say that only the process that made them sees them. Where that holds
    // the search after the kill finds nothing whatever is left, and the proof is the next capture, which hears.
    let seen = device_of(&uid) != 0;
    println!("macos audio: the device of another program is seen from outside={seen} before the kill");
    child.0.kill().expect("kill -9");
    child.0.wait().expect("it ends");

    assert!(
        wait_for(seconds(3), || device_of(&uid) == 0),
        "after the kill its device is still there: {}",
        device_of(&uid)
    );
    let scratch = Scratch::new("killed");
    let capture = self::capture();
    let _player = Started::afplay(&scratch.wav("tone.wav", 10, HEIGHT));
    let heard = wait_for(seconds(5), || highest(&capture).1 > HEARD);
    println!(
        "macos audio: after a kill the next capture heard={heard} peak={:.3}",
        highest(&capture).1
    );
    assert!(heard, "the next capture hears nothing");
}

/// The types of the assertions that keep this Mac awake for the process `process`: the ones `coreaudiod` holds for it, and
/// its own. Nothing of another program is kept or printed.
fn kept_awake_for(process: u32) -> (Vec<String>, Vec<String>) {
    let output = Command::new("/usr/bin/pmset")
        .args(["-g", "assertions"])
        .output()
        .expect("pmset runs");
    assert!(output.status.success(), "pmset: {}", output.status);
    let all = pmset::assertions(&String::from_utf8_lossy(&output.stdout));
    let kinds = |of: &dyn Fn(&pmset::Assertion) -> bool| {
        all.iter()
            .filter(|assertion| of(assertion))
            .map(|assertion| assertion.kind.clone())
            .collect::<Vec<_>>()
    };
    (
        kinds(&|assertion| assertion.program == "coreaudiod" && assertion.made_for == Some(process)),
        kinds(&|assertion| assertion.holder == process),
    )
}

/// Whether the Mac may go to sleep is the Stay Awake switch's to say (DESK-11), not the tap's. The same process first reads
/// a tap the way Core Audio treats it by default, which shows what the capture has to avoid.
#[test]
#[ignore = "needs the permission row of the audio step of rust.yml"]
fn a_running_capture_does_not_keep_the_mac_awake() {
    let own = std::process::id();
    let scratch = Scratch::new("awake");
    let player = Started::afplay(&scratch.wav("tone.wav", 40, HEIGHT));
    let playing = player.0.id();
    assert!(
        wait_for(seconds(10), || {
            process_sound(&[playing], Duration::from_millis(500)).is_ok_and(|sound| sound.processes == 1)
        }),
        "afplay has no process object"
    );

    // An earlier capture of this program has set it already.
    let status = set_number(kAudioHardwarePropertySleepingIsAllowed, 0);
    assert_eq!(status, 0, "kAudioHardwarePropertySleepingIsAllowed");
    let listening = thread::spawn(move || process_sound(&[playing], seconds(4)));
    thread::sleep(seconds(2));
    let (without, _) = kept_awake_for(own);
    let (player_holds, _) = kept_awake_for(playing);
    listening
        .join()
        .expect("the listener ends")
        .expect("the tap of one program");
    // Core Audio may hold it a moment longer than the device ran.
    let gone = Instant::now();
    wait_for(seconds(15), || kept_awake_for(own).0.is_empty());
    let gone = gone.elapsed().as_millis();

    let capture = capture();
    let (captured, by_itself) = kept_awake_for(own);
    // The switch keeps its say while the tap runs.
    let platform = sucrose_platform::current();
    platform.set_thread_awake(true).expect("the assertion is taken");
    let (_, held) = kept_awake_for(own);
    platform.set_thread_awake(false).expect("the assertion is released");
    let (later, released) = kept_awake_for(own);
    drop(capture);
    println!(
        "macos audio: kept awake for the tap by default={without:?} (gone after {gone} ms) for the capture={captured:?} later={later:?} for \
         afplay={player_holds:?}; Stay Awake on={held:?} off={released:?}; proven={}",
        if without.is_empty() {
            "no, this image holds none by default either"
        } else {
            "yes"
        }
    );

    assert!(
        captured.is_empty() && later.is_empty() && by_itself.is_empty(),
        "the capture keeps the Mac awake: {captured:?} {later:?} {by_itself:?}"
    );
    assert_eq!(held, ["PreventUserIdleDisplaySleep"], "Stay Awake holds its own");
    assert!(released.is_empty(), "and lets go of it: {released:?}");
}

/// Puts the default output back, on every way out of the test.
struct Restore(AudioObjectID);

impl Drop for Restore {
    fn drop(&mut self) {
        println!(
            "macos audio: default output put back: {}",
            set_number(kAudioHardwarePropertyDefaultOutputDevice, self.0) == 0
        );
    }
}

/// The default output is set through Core Audio itself: no image has a program for it (06-PROBE.md d_tap_device).
#[test]
#[ignore = "needs the permission row of the audio step of rust.yml"]
fn the_tap_comes_back_after_the_default_output_changed() {
    let default = || {
        number(
            system(),
            kAudioHardwarePropertyDefaultOutputDevice,
            kAudioObjectPropertyScopeGlobal,
        )
    };
    let current = default();
    let other = objects(kAudioHardwarePropertyDevices).into_iter().find(|device| {
        *device != current
            && number(
                *device,
                kAudioDevicePropertyDeviceCanBeDefaultDevice,
                kAudioObjectPropertyScopeOutput,
            ) == 1
            && device_uid(*device).is_some_and(|uid| !uid.starts_with(DEVICE_UID_PREFIX))
    });
    let Some(other) = other else {
        println!("macos audio: default output: one device only");
        return;
    };
    let scratch = Scratch::new("default");
    let tone = scratch.wav("tone.wav", 40, HEIGHT);
    let capture = capture();
    let _player = Started::afplay(&tone);
    assert!(
        wait_for(seconds(5), || highest(&capture).1 > HEARD),
        "no tone before the change"
    );
    let before = own_devices();

    let _restore = Restore(current);
    let changed = Instant::now();
    let status = set_number(kAudioHardwarePropertyDefaultOutputDevice, other);
    assert_eq!(status, 0, "the default output cannot be set to device {other}");
    assert!(
        wait_for(seconds(2), || default() == other),
        "the default output stayed {}, not {other}",
        default()
    );
    // A new device of a tap has a new UID, which shows that the tap was built again and did not only go on.
    let rebuilt = wait_for(seconds(5), || {
        let now = own_devices();
        now.len() == 1 && now != before
    });
    let after = changed.elapsed();
    assert!(
        rebuilt,
        "the tap was not built again within 5 s of another default output"
    );
    // Long enough for the bands of the old tap to have fallen if the new one heard nothing; then the best of a few
    // seconds, because a tap of macOS 26 can go deaf and be replaced meanwhile.
    thread::sleep(seconds(3));
    let mut peak = 0.0;
    wait_for(seconds(6), || {
        peak = highest(&capture).1.max(peak);
        peak > 0.05
    });
    println!(
        "macos audio: default output changed from {current} to {other}, built again after {} ms, peak={peak:.3}",
        after.as_millis()
    );
    assert!(peak > 0.05, "the new tap does not hear the tone: {peak}");
}

/// The processor time this process has used.
fn processor_time() -> Duration {
    // SAFETY: rusage holds numbers only, for which all zero bytes are a value.
    let mut usage: libc::rusage = unsafe { mem::zeroed() };
    // SAFETY: `usage` is a local the call fills.
    let status = unsafe { libc::getrusage(libc::RUSAGE_SELF, &raw mut usage) };
    assert_eq!(status, 0, "getrusage");
    [usage.ru_utime, usage.ru_stime]
        .iter()
        .map(|time| {
            Duration::from_secs(time.tv_sec.unsigned_abs()) + Duration::from_micros(time.tv_usec.unsigned_abs().into())
        })
        .sum()
}

/// The memory footprint of this process in MiB.
fn memory() -> f64 {
    // SAFETY: rusage_info_v2 holds numbers only, for which all zero bytes are a value.
    let mut info: libc::rusage_info_v2 = unsafe { mem::zeroed() };
    let pid = libc::pid_t::try_from(std::process::id()).expect("a pid");
    // SAFETY: the flavor names the struct the buffer is.
    let status = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, (&raw mut info).cast()) };
    assert_eq!(status, 0, "proc_pid_rusage");
    info.ri_phys_footprint as f64 / (1024.0 * 1024.0)
}

/// Processor use in percent of one core and the memory at the end, over 20 s, and at how many of 20 looks, one a second,
/// a band was up.
fn measure(capture: &AudioCapture) -> (f64, f64, usize) {
    let (time, at) = (processor_time(), Instant::now());
    let heard = (0..20)
        .filter(|_| {
            thread::sleep(seconds(1));
            highest(capture).1 > HEARD
        })
        .count();
    let used = (processor_time() - time).as_secs_f64() / at.elapsed().as_secs_f64();
    (used * 100.0, memory(), heard)
}

#[test]
#[ignore = "needs the permission row of the audio step of rust.yml"]
fn what_the_tap_costs() {
    let scratch = Scratch::new("costs");
    // Longer than the 5 s it may take to be heard and the 20 s that are measured.
    let tone = scratch.wav("tone.wav", 30, HEIGHT);
    let capture = capture();
    let mut player = Started::afplay(&tone);
    assert!(
        wait_for(seconds(5), || highest(&capture).1 > HEARD),
        "no tone to measure with"
    );
    let (cpu, resident, heard) = measure(&capture);
    player.0.wait().expect("afplay ends");
    thread::sleep(seconds(3));
    let (silent_cpu, silent_resident, _) = measure(&capture);
    println!(
        "macos audio measurement tap cpu={cpu:.1} memory={resident:.1} silent_cpu={silent_cpu:.1} silent_memory={silent_resident:.1} heard={heard}/20"
    );
    drop(capture);
}

//! What the macOS platform layer reads and asks for, checked against the OS itself on a real macOS (a GitHub runner in
//! CI). Nothing here needs the process main thread, so the default harness runs it. Each test writes what it measured
//! to stderr ([`report`]).
#![cfg(target_os = "macos")]
#![allow(clippy::print_stdout)]

use std::{
    fmt::Arguments,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

use image::{
    Delay, Frame, Rgba, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
};
use sucrose_core::language::Language;
use sucrose_platform::{PlatformError, SettingsPane, monotonic_ns};

/// A scratch folder of this test process under the system temp folder, removed when it drops.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sucrose-platform-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).expect("the scratch folder");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes what a test measured straight to the handle of stderr: the harness swallows what a passing test prints with
/// `println!`, and the log of the CI run has to show these values.
fn report(what: Arguments<'_>) {
    writeln!(std::io::stderr(), "macos_reads: {what}").expect("stderr is writable");
}

/// Set for the child process of the clock test.
const CLOCK_CHILD: &str = "SUCROSE_TEST_CLOCK_CHILD";

/// What the child writes before its reading.
const CLOCK_READING: &str = "child clock ";

/// The reason the platform layer gives its power assertion.
const ASSERTION_NAME: &str = "Sucrose: a wallpaper is playing";

/// The lines `pmset -g assertions` prints for this process's assertions of the platform layer's name. A runner has
/// assertions of other processes, and a framework loaded into this one (Quick Look, Metal) may take one of its own while
/// another test runs, so both the pid and the name have to match.
fn own_assertions() -> Vec<String> {
    let output = Command::new("/usr/bin/pmset")
        .args(["-g", "assertions"])
        .output()
        .expect("pmset runs");
    assert!(output.status.success(), "pmset failed: {}", output.status);
    let own = format!("pid {}(", std::process::id());
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(&own) && line.contains(ASSERTION_NAME))
        .map(str::to_owned)
        .collect()
}

#[test]
fn an_assertion_is_listed_while_it_is_held_and_gone_after() {
    let platform = sucrose_platform::current();
    assert!(platform.capabilities().keep_awake);
    let held = |lines: &[String]| lines.len() == 1 && lines[0].contains("PreventUserIdleDisplaySleep");
    // The assertion belongs to the thread that took it, so each half runs on a thread of its own, joined before the
    // next read: a join returns after the thread's own values are dropped.
    thread::spawn(move || {
        let platform = sucrose_platform::current();
        assert_eq!(own_assertions(), Vec::<String>::new(), "nothing is held at the start");
        platform.set_thread_awake(true).expect("the assertion is taken");
        let lines = own_assertions();
        report(format_args!("held: {lines:?}"));
        assert!(held(&lines), "{lines:?}");
        platform.set_thread_awake(true).expect("asking twice is accepted");
        let lines = own_assertions();
        report(format_args!("held after asking twice: {lines:?}"));
        assert!(held(&lines), "asking twice keeps one: {lines:?}");
        platform.set_thread_awake(false).expect("the assertion is released");
        let lines = own_assertions();
        report(format_args!("released: {lines:?}"));
        assert!(lines.is_empty(), "{lines:?}");
    })
    .join()
    .expect("the thread that takes and releases ends well");

    thread::spawn(move || {
        let platform = sucrose_platform::current();
        platform.set_thread_awake(true).expect("the assertion is taken");
        let lines = own_assertions();
        report(format_args!("held by a thread that ends: {lines:?}"));
        assert!(held(&lines), "{lines:?}");
    })
    .join()
    .expect("the thread that ends while it holds ends well");
    let lines = own_assertions();
    report(format_args!("after that thread ended: {lines:?}"));
    assert!(lines.is_empty(), "the thread's end releases: {lines:?}");
}

#[test]
fn the_metal_devices_are_listed_and_the_default_is_one_of_them() {
    let platform = sucrose_platform::current();
    let adapters = platform.gpu_adapters();
    report(format_args!("Metal devices {adapters:?}"));
    assert!(!adapters.is_empty(), "Metal lists no device");
    for adapter in &adapters {
        assert!(!adapter.name.is_empty(), "{adapter:?}");
        assert_eq!(adapter.luid.len(), "0x00000000_0x00000000".len(), "{adapter:?}");
    }
    let default = platform.default_gpu_adapter().expect("Metal has a default device");
    report(format_args!("default device {default:?}"));
    assert!(
        adapters.iter().any(|adapter| adapter.luid == default.luid),
        "{default:?} is not listed"
    );
}

#[test]
fn the_language_the_device_and_the_folders_of_this_mac_are_read() {
    let platform = sucrose_platform::current();
    let language = platform.os_ui_language();
    report(format_args!("preferred language {language:?}"));
    let language = language.expect("macOS has a preferred language");
    assert!(
        Language::from_os_locale(&language).is_some(),
        "{language} is none of the app's languages"
    );

    let device = sucrose_platform::device_names();
    report(format_args!("device {device:?}"));
    assert!(device.model.is_some_and(|model| !model.is_empty()), "hw.model is empty");
    assert_eq!(device.manufacturer.as_deref(), Some("Apple Inc."));

    assert!(platform.capabilities().known_folders);
    let folders = platform.known_folders();
    report(format_args!("known folders {:?}", folders.entries));
    assert!(folders.case_insensitive);
    // The home folder's five, /Applications, /System and /Library.
    assert_eq!(folders.entries.len(), 8, "{:?}", folders.entries);
    assert!(
        folders.entries.iter().all(|(folder, _)| folder.is_absolute()),
        "{:?}",
        folders.entries
    );
}

/// The renderers compare their readings with the service's: the clock of one process goes on in another.
#[test]
fn the_shared_clock_never_goes_back() {
    if std::env::var_os(CLOCK_CHILD).is_some() {
        println!("macos_reads: {CLOCK_READING}{}", monotonic_ns());
        return;
    }
    let before = monotonic_ns();
    let output = Command::new(std::env::current_exe().expect("the own path"))
        .args(["--exact", "the_shared_clock_never_goes_back", "--nocapture"])
        .env(CLOCK_CHILD, "1")
        .output()
        .expect("the child starts");
    let after = monotonic_ns();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{output:?}");
    let (_, reading) = text.split_once(CLOCK_READING).expect("the child prints its reading");
    let digits: String = reading.chars().take_while(char::is_ascii_digit).collect();
    let child: u64 = digits.parse().expect("a number of nanoseconds");
    report(format_args!("clock before {before}, child {child}, after {after}"));
    assert!(before > 0);
    assert!(before <= child && child <= after, "{before} {child} {after}");
}

/// Every address here is refused before macOS is asked, so nothing opens.
#[test]
fn an_address_that_is_not_https_is_refused() {
    let platform = sucrose_platform::current();
    for address in [
        "http://example.org",
        "file:///System/Applications/Calculator.app",
        SettingsPane::LoginItems.url(),
        "https://",
        "",
    ] {
        let answer = platform.open_url(address);
        report(format_args!("open_url({address:?}) = {answer:?}"));
        assert!(
            matches!(answer, Err(PlatformError::Failed { .. })),
            "{address:?}: {answer:?}"
        );
    }
}

/// The second target of a settings pane is a folder of this macOS. Nothing is opened here.
#[test]
fn system_settings_is_where_the_fallback_looks() {
    let [_, application] = SettingsPane::LoginItems.targets();
    let path = application
        .strip_prefix("file://")
        .expect("a file address")
        .replace("%20", " ");
    let found = Path::new(&path).is_dir();
    report(format_args!("{path} is a folder: {found}"));
    assert!(found, "{path}");
}

/// The top half red, the bottom half blue: the thumbnail shows the channel order and which row comes first.
#[test]
fn a_gif_gets_a_thumbnail_and_a_missing_file_an_error() {
    let scratch = Scratch::new("thumbnail");
    let path = scratch.0.join("sample.gif");
    let picture = RgbaImage::from_fn(96, 64, |_, y| {
        if y < 32 {
            Rgba([220, 20, 20, 255])
        } else {
            Rgba([20, 20, 220, 255])
        }
    });
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
        encoder.set_repeat(Repeat::Infinite).expect("repeat");
        encoder
            .encode_frame(Frame::from_parts(picture, 0, 0, Delay::from_numer_denom_ms(100, 1)))
            .expect("frame");
    }
    fs::write(&path, bytes).expect("the gif");

    let platform = sucrose_platform::current();
    assert!(platform.capabilities().shell_thumbnail);
    let thumbnail = platform
        .shell_thumbnail(&path, 1024)
        .expect("Quick Look gives a thumbnail of a GIF");
    let (width, height) = (thumbnail.width as usize, thumbnail.height as usize);
    let pixel = |x: usize, y: usize| {
        let at = (y * width + x) * 4;
        thumbnail.rgba[at..at + 4].to_vec()
    };
    assert!(
        width > 0 && height > 0 && width <= 1024 && height <= 1024,
        "{width}x{height}"
    );
    assert_eq!(thumbnail.rgba.len(), width * height * 4);
    let (top, bottom) = (pixel(width / 2, height / 4), pixel(width / 2, height * 3 / 4));
    report(format_args!(
        "GIF thumbnail {width}x{height}, top {top:?}, bottom {bottom:?}"
    ));
    assert!(
        top[0] > 150 && top[2] < 100 && top[3] == 255,
        "the top is not red: {top:?}"
    );
    assert!(
        bottom[2] > 150 && bottom[0] < 100 && bottom[3] == 255,
        "the bottom is not blue: {bottom:?}"
    );

    let missing = platform.shell_thumbnail(&scratch.0.join("missing.gif"), 1024);
    report(format_args!("thumbnail of a missing file: {missing:?}"));
    assert!(matches!(missing, Err(PlatformError::Os { .. })), "{missing:?}");
}

/// Reported only: an AVI may have no thumbnail on a Mac. rust.yml writes the tone video before the tests.
#[test]
fn the_tone_video_thumbnail_is_reported() {
    let video = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tone-video/Library/tone-video/tone.avi");
    let answer = if video.is_file() {
        match sucrose_platform::current().shell_thumbnail(&video, 1024) {
            Ok(thumbnail) => format!("{}x{}", thumbnail.width, thumbnail.height),
            Err(error) => format!("none ({error})"),
        }
    } else {
        "no fixture".to_owned()
    };
    report(format_args!("tone video thumbnail {answer}"));
}

/// A hosted Mac has one GPU: no choice, and nothing to write.
#[test]
fn the_runner_has_no_gpu_choice() {
    let platform = sucrose_platform::current();
    let choice = platform.capabilities().gpu_preference;
    let reason = platform.gpu_preference_reason();
    report(format_args!("gpu_preference {choice}, reason {reason:?}"));
    assert!(!choice);
    assert_eq!(reason, "one GPU");
}

/// A program this test started, ended when it drops.
struct Ended(Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Writes a WAV file of a 440 Hz tone at a gain of 0.05: 16 bit mono at 44.1 kHz.
fn write_tone(path: &Path, seconds: u32) {
    const RATE: u32 = 44_100;
    let samples = RATE * seconds;
    let data = samples * 2;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes()); // bytes a second
    wav.extend_from_slice(&2_u16.to_le_bytes()); // bytes a sample
    wav.extend_from_slice(&16_u16.to_le_bytes()); // bits a sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for n in 0..samples {
        let angle = std::f64::consts::TAU * 440.0 * f64::from(n) / f64::from(RATE);
        #[allow(clippy::cast_possible_truncation, reason = "a twentieth of full scale fits")]
        let sample = (angle.sin() * 0.05 * f64::from(i16::MAX)) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    fs::write(path, wav).expect("the tone file is written");
}

/// Whether macOS names a default output device.
fn has_an_output_device() -> bool {
    let output = Command::new("/usr/sbin/system_profiler")
        .arg("SPAudioDataType")
        .output()
        .expect("system_profiler runs");
    String::from_utf8_lossy(&output.stdout).contains("Default Output Device: Yes")
}

#[test]
fn the_sounding_processes_of_this_mac_are_read_without_a_permission() {
    // A read is far inside this on an image with a device; the player needs a moment to open its output.
    const OPENS: Duration = Duration::from_secs(10);
    const PLAYERS: u32 = 3;

    let scratch = Scratch::new("tone");
    let tone = scratch.0.join("tone.wav");
    write_tone(&tone, 30);
    let mut started = 0;
    // On a hosted Mac a player sometimes starts and opens no output (run 53119116036): another one is tried. A reader that
    // misses a player that does play misses all of them.
    let (player, found, count, took) = loop {
        started += 1;
        let mut player = Ended(
            Command::new("/usr/bin/afplay")
                .arg(&tone)
                .spawn()
                .expect("afplay starts"),
        );
        let pid = player.0.id();
        let end = Instant::now() + OPENS;
        let listed = loop {
            let asked = Instant::now();
            let sounds = sucrose_platform::sounds();
            let took = asked.elapsed();
            if let Ok(sounds) = &sounds
                && let Some(found) = sounds.iter().find(|sound| sound.process == pid && sound.running)
            {
                break Ok((found.clone(), sounds.len(), took));
            }
            if Instant::now() >= end {
                break Err(sounds.map(|sounds| (sounds.len(), sounds.iter().filter(|sound| sound.running).count())));
            }
            thread::sleep(Duration::from_millis(100));
        };
        match listed {
            Ok((found, count, took)) => break (player, found, count, took),
            Err(listed) => {
                assert!(has_an_output_device(), "no output device on this image");
                let ended = player.0.try_wait();
                report(format_args!(
                    "afplay {started} of {PLAYERS} (pid {pid}, ended: {ended:?}) has no running output after 10 s; processes \
                     and running: {listed:?}"
                ));
                assert!(
                    started < PLAYERS,
                    "no afplay of {PLAYERS} is read with a running output"
                );
            }
        }
    };
    let pid = player.0.id();
    // The one line 06-62 looks for, without the prefix of `report`.
    writeln!(
        std::io::stderr(),
        "macos audio: processes={count} read in {} ms",
        took.as_millis()
    )
    .expect("stderr is writable");
    let own = std::process::id();
    let own_sound = sucrose_platform::own_sound_processes(own);
    report(format_args!(
        "afplay pid={pid} parent={} responsible={:?}, this process {own}, its own sound processes {own_sound:?}",
        found.parent, found.responsible
    ));
    assert_eq!(found.parent, own, "the parent of the player is read");
    assert!(own_sound.contains(&pid), "a player this process started is its own");

    drop(player);
    // macOS drops the process at its end; 3 s leaves a loaded runner room.
    let ended = Instant::now();
    loop {
        let sounds = sucrose_platform::sounds().expect("the processes are read");
        if !sounds.iter().any(|sound| sound.process == pid && sound.running) {
            break;
        }
        assert!(
            ended.elapsed() < Duration::from_secs(3),
            "afplay (pid {pid}) is still listed with running output {:?} after its end",
            ended.elapsed()
        );
        thread::sleep(Duration::from_millis(100));
    }
    report(format_args!("gone {} ms after its end", ended.elapsed().as_millis()));
}

//! The Round A tracer (06-08): the real service plays a Video theme on the desktop of a macOS runner, end to end.
//!
//! The service starts on a scratch data folder, a Portal connection uses a Video theme made from the tone fixture, and the
//! renderer attaches a desktop surface and draws the video there with libmpv. Proven by the service and renderer logs,
//! the window server's list and, when asked for, one screenshot; then the renderer is killed and has to come back.
//!
//! It plays a real wallpaper, so it is ignored, and rust.yml runs it on the macOS legs:
//! `cargo test --workspace --test macos_tracer -- --ignored --test-threads=1 --nocapture`. It needs
//! `cargo xtask fetch-engines --engine libmpv` and the tone fixture
//! (`cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force`).
//! With `SUCROSE_TRACER_SCREENSHOT` set to a path, this test process takes a screenshot of the main display there and,
//! after the measurement, a second one as `desktop-later.png` beside it, half a loop of the video later.

#![cfg(target_os = "macos")]
// What it measured is printed for the CI log (`--nocapture`).
#![allow(clippy::print_stdout)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use common::{
    PortalClient, TestService, kill_process, process_alive, renderer_logs, service_log, tone_video_file, use_theme,
    wait_for_renderer_log, wait_for_service_log, wait_until_gone, write_video_theme,
};
use serde_json::json;
use sucrose_engine_mpv::loader::LIBRARY_NAMES;
use sucrose_ipc::portal::UseOutcome;
use sucrose_platform::macos::{surface_level, window_server_windows};

/// The scratch folder of the service, under `<target tmp>/portal/`; rust.yml keeps its logs.
const NAME: &str = "macos-tracer";

/// The Video theme written into the scratch library.
const THEME: &str = "tracer-video";

/// The bound of every wait for a log line; a run that works goes on as soon as the line is there. Wide, because a hosted
/// runner draws with the software OpenGL renderer and loads the libmpv dylibs for the first time.
const WAIT_SECONDS: u64 = 60;

/// How long `screencapture` may take before it is stopped.
const SCREENSHOT_LIMIT: Duration = Duration::from_secs(20);

/// The length of one loop of the tone video, in seconds.
const VIDEO_LOOP_SECONDS: f64 = 5.0;

/// How many times the renderer's memory and processor use are read, one second apart.
const SAMPLES: usize = 10;

/// Prints every log of the service and its renderers when the test fails, so that one CI run explains itself. It is
/// declared before the service, so it runs after the service was stopped.
struct LogsOnFailure(PathBuf);

impl Drop for LogsOnFailure {
    fn drop(&mut self) {
        if !thread::panicking() {
            return;
        }
        let Ok(entries) = fs::read_dir(&self.0) else {
            println!("macos tracer: no log folder at {}", self.0.display());
            return;
        };
        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            let text = fs::read_to_string(&path).unwrap_or_else(|error| format!("cannot read it: {error}"));
            println!("----- {} -----\n{text}", path.display());
        }
    }
}

/// Waits until `read` answers, up to [`WAIT_SECONDS`].
fn wait_for<T>(what: &str, mut read: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(WAIT_SECONDS);
    loop {
        if let Some(found) = read() {
            return found;
        }
        assert!(Instant::now() < deadline, "no {what} within {WAIT_SECONDS} s");
        thread::sleep(Duration::from_millis(100));
    }
}

/// The number after `pid=` on a log line.
fn pid_of(line: &str) -> Option<u32> {
    line.split("pid=").nth(1)?.split_whitespace().next()?.parse().ok()
}

/// The process id of the renderer that connected last.
fn connected_renderer(log: &str) -> Option<u32> {
    pid_of(log.lines().rfind(|line| line.contains("renderer connected"))?)
}

/// The width and height of `frame_points` on the attach line, in CoreGraphics points.
fn frame_size(line: &str) -> Option<(f64, f64)> {
    let frame = line.split("frame_points=PointRect {").nth(1)?.split('}').next()?;
    let value = |name: &str| -> Option<f64> {
        frame
            .split(',')
            .find_map(|part| part.trim().strip_prefix(name)?.strip_prefix(':'))?
            .trim()
            .parse()
            .ok()
    };
    Some((value("w")?, value("h")?))
}

/// Why the window server does not list the surface of the renderer `pid` as expected, after up to 5 s; `None` when it
/// does: a window on screen at the desktop surface's level, `size` points large.
fn surface_problem(pid: u32, size: (f64, f64)) -> Option<String> {
    let level = surface_level();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let windows = window_server_windows(pid);
        let listed = windows.iter().any(|window| {
            let [_, _, width, height] = window.bounds;
            window.onscreen && window.layer == level && (width - size.0).abs() <= 1.0 && (height - size.1).abs() <= 1.0
        });
        if listed || Instant::now() >= deadline {
            println!("macos tracer: surface level {level}, windows of renderer {pid}: {windows:?}");
            return (!listed).then(|| {
                format!(
                    "no window on screen at level {level} of {} x {} points among {windows:?}",
                    size.0, size.1
                )
            });
        }
        thread::sleep(Duration::from_millis(250));
    }
}

/// Takes one screenshot of the main display into `path` under a watchdog; why it could not, or `None`.
fn screenshot_problem(path: &Path) -> Option<String> {
    if let Some(folder) = path.parent()
        && let Err(error) = fs::create_dir_all(folder)
    {
        return Some(format!("cannot create {}: {error}", folder.display()));
    }
    let mut child = match Command::new("/usr/sbin/screencapture")
        .args(["-x", "-D", "1"])
        .arg(path)
        .stdin(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => return Some(format!("screencapture did not start: {error}")),
    };
    let deadline = Instant::now() + SCREENSHOT_LIMIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(100)),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Some(format!(
                    "screencapture did not end within {SCREENSHOT_LIMIT:?}: {other:?}"
                ));
            }
        }
    };
    let bytes = fs::metadata(path).map_or(0, |metadata| metadata.len());
    println!(
        "macos tracer: screencapture {status}, {bytes} bytes at {}",
        path.display()
    );
    (!status.success() || bytes == 0).then(|| format!("screencapture ended with {status} and {bytes} bytes"))
}

/// Takes a second screenshot beside `first`, which was started at `first_taken`, when the video is half a loop away from
/// what it showed then, so that the two show different counter values; why it could not or why the files are the same,
/// or `None`.
fn later_screenshot_problem(first: &Path, first_taken: Instant) -> Option<String> {
    let into_loop = first_taken.elapsed().as_secs_f64() % VIDEO_LOOP_SECONDS;
    let wait = (1.5 * VIDEO_LOOP_SECONDS - into_loop) % VIDEO_LOOP_SECONDS;
    thread::sleep(Duration::from_secs_f64(wait));
    let later = first.with_file_name("desktop-later.png");
    println!(
        "macos tracer: second screenshot {:.1} s after the first",
        first_taken.elapsed().as_secs_f64()
    );
    if let Some(problem) = screenshot_problem(&later) {
        return Some(problem);
    }
    let same = matches!((fs::read(first), fs::read(&later)), (Ok(a), Ok(b)) if a == b);
    same.then(|| "the two screenshots are byte-identical: the picture did not advance".to_owned())
}

/// The resident memory in KiB and the processor share in percent of the process `pid`, as `ps` reports them.
fn usage(pid: u32) -> Option<(u64, f64)> {
    let output = Command::new("ps")
        .args(["-o", "rss=,%cpu=", "-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let mut fields = text.split_whitespace();
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

/// Reads the renderer's use [`SAMPLES`] times and prints them and their averages; why not all were read, or `None`.
fn measurement_problem(pid: u32) -> Option<String> {
    let mut samples = Vec::new();
    for _ in 0..SAMPLES {
        thread::sleep(Duration::from_secs(1));
        if let Some((rss, cpu)) = usage(pid) {
            println!("macos tracer sample rss_kib={rss} cpu={cpu}");
            samples.push((rss as f64, cpu));
        }
    }
    let count = samples.len();
    if count > 0 {
        let (rss, cpu) = samples
            .iter()
            .fold((0.0, 0.0), |sum, sample| (sum.0 + sample.0, sum.1 + sample.1));
        println!(
            "macos tracer measurement renderer_rss_mib_avg={:.1} cpu_avg={:.1} samples={count}",
            rss / count as f64 / 1024.0,
            cpu / count as f64
        );
    }
    (count < SAMPLES).then(|| format!("ps answered {count} of {SAMPLES} times for renderer {pid}"))
}

#[test]
#[ignore = "plays a video on the runner's desktop; rust.yml runs it on the macOS legs"]
fn a_video_theme_plays_on_the_macos_desktop() {
    let tone = tone_video_file().unwrap_or_else(|| {
        panic!(
            "no tone video: run cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures \
             --select tone-video --force"
        )
    });
    // Where the renderer, this same executable, looks first.
    let library = Path::new(env!("CARGO_BIN_EXE_sucrose"))
        .with_file_name("mpv")
        .join(LIBRARY_NAMES[0]);
    assert!(
        library.is_file(),
        "no libmpv at {}: run cargo xtask fetch-engines --engine libmpv",
        library.display()
    );

    let _logs = LogsOnFailure(
        PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("portal")
            .join(NAME)
            .join("Log"),
    );
    let service = TestService::start_logging(NAME, &json!({}), "info,sucrose=debug");
    write_video_theme(&service, THEME, &tone);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let used = Instant::now();
    assert_eq!(use_theme(&mut portal, THEME), UseOutcome::Applied);

    wait_for_renderer_log(&service, "desktop surface attached", WAIT_SECONDS);
    wait_for_renderer_log(&service, "engine started engine=\"Mpv\"", WAIT_SECONDS);
    wait_for_renderer_log(&service, "mpv rendered first frame", WAIT_SECONDS);
    wait_for_service_log(&service, "a renderer shows its first frame", WAIT_SECONDS);
    println!(
        "macos tracer: first frame reported {:.1} s after Use",
        used.elapsed().as_secs_f64()
    );
    let logs = renderer_logs(&service);
    for needle in ["desktop surface attached", "mpv rendered first frame"] {
        for line in logs.lines().filter(|line| line.contains(needle)) {
            println!("macos tracer: {line}");
        }
    }

    let log = service_log(&service);
    let pid = connected_renderer(&log).expect("the service log names the renderer's pid");
    let size = logs
        .lines()
        .rfind(|line| line.contains("desktop surface attached"))
        .and_then(frame_size)
        .expect("the attach line names the frame in points");
    // These checks do not stop the test, so that one run shows every one of them that fails.
    let mut problems = Vec::new();
    if log.contains("a renderer ended") {
        problems.push("a renderer ended before this test stopped one".to_owned());
    }
    problems.extend(surface_problem(pid, size));
    let screenshot = std::env::var_os("SUCROSE_TRACER_SCREENSHOT")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let first_taken = Instant::now();
    match &screenshot {
        Some(path) => problems.extend(screenshot_problem(path)),
        None => println!("macos tracer: no screenshot asked for"),
    }
    problems.extend(measurement_problem(pid));
    if let Some(path) = &screenshot {
        problems.extend(later_screenshot_problem(path, first_taken));
    }

    let count = |text: &str, needle: &str| text.matches(needle).count();
    let before = service_log(&service);
    let frames = count(&renderer_logs(&service), "mpv rendered first frame");
    kill_process(pid);
    let restarted = wait_for("new renderer after the kill", || {
        let log = service_log(&service);
        let back = count(&log, "a renderer ended") > count(&before, "a renderer ended")
            && count(&log, "renderer restarted") > count(&before, "renderer restarted");
        connected_renderer(&log).filter(|new| back && *new != pid)
    });
    wait_for("first frame of the new renderer", || {
        (count(&renderer_logs(&service), "mpv rendered first frame") > frames).then_some(())
    });
    println!("macos tracer: renderer {pid} was killed, renderer {restarted} shows a first frame");

    let log = service_log(&service);
    let renderers: Vec<u32> = log
        .lines()
        .filter(|line| line.contains("renderer spawned"))
        .filter_map(pid_of)
        .collect();
    assert!(
        renderers.contains(&restarted),
        "{renderers:?} lack renderer {restarted}"
    );
    drop(portal);
    drop(service);
    for renderer in renderers {
        if wait_until_gone(renderer, 10.0).is_none() {
            if process_alive(renderer) {
                kill_process(renderer);
            }
            problems.push(format!(
                "renderer {renderer} still ran 10 s after the service was stopped"
            ));
        }
    }

    assert!(problems.is_empty(), "{problems:#?}");
    println!("macos tracer: all checks passed");
}

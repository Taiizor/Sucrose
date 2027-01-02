//! What the macOS tests of this package share (06-08, 06-13, 06-25): the waits and readers of the logs, one screenshot
//! of a display, the driver of `macos_fixture`, the helper that makes a second display, another application's fullscreen
//! windows and the lock notifications, and [`AppUnderTest`], the installed `Sucrose.app` on a CI runner's own home
//! folder. From 06-37 also what the engine tests share, whatever the engine: themes of flat colour blocks and the check of
//! a picture against them, a loopback web server, a WebM recorded by CEF itself, a page read through the developer port
//! and the processes a renderer started. From 06-48 also what the service tests of `portal.rs`, `engines.rs` and
//! `themes.rs` need on macOS: a second display, the software renderer libVLC draws with and a program folder that lacks
//! an engine.

// What the helpers see is printed for the CI log. Every test target of the package that includes `common` compiles them,
// not only the two macOS tests that call them.
#![allow(clippy::print_stdout)]

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{self, Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use sucrose_ipc::{
    connect,
    portal::{Launch, LaunchReply, PORTAL_PROTOCOL_VERSION, PortalEvent, PortalRequest, UseOutcome},
    protocol::ToService,
    service_endpoint_for,
};
use sucrose_platform::{
    MonitorInfo, RectPx,
    autostart::{BUNDLED_AGENT_LABEL, LAUNCH_AGENT_LABEL},
};

pub use super::readings::{STEP_MS, STEPS};
use super::readings::{
    launch_services_entries, may_be_ended_for_the_desktop, no_portal_is_connected, nothing_started,
    programs_of_the_space_shown, run_each, step_of,
};

/// The bound of every wait for a log line; a run that works goes on as soon as the line is there. Wide, because a hosted
/// runner draws with the software OpenGL renderer and loads the libmpv dylibs for the first time.
pub const WAIT_SECONDS: u64 = 60;

/// How long `screencapture` may take before it is stopped.
const SCREENSHOT_LIMIT: Duration = Duration::from_secs(20);

/// How long the fixture may take to answer a command. Longer than the 10 s it waits twice for a new display (and the 12 s
/// for fullscreen), so that its own `error` answer is what a failing test shows.
const ANSWER_LIMIT: Duration = Duration::from_secs(30);

/// How long the fixture may take to end after its stdin ended.
const FIXTURE_END_LIMIT: Duration = Duration::from_secs(30);

/// The variable rust.yml sets on an image that can make a virtual display (06-PROBE `b_virtual_display`).
const VIRTUAL_DISPLAY: &str = "SUCROSE_TEST_VIRTUAL_DISPLAY";

/// The folder for screenshots, an absolute path.
const EVIDENCE: &str = "SUCROSE_DESKTOP_EVIDENCE";

/// Prints what stands on the screen and every log of the service and its renderers when the test fails, so that one CI run
/// explains itself. It has to be dropped after the service was stopped: declared before it as a local, or after it as a
/// field.
pub struct LogsOnFailure {
    /// The `Log` folder of the service's data folder.
    pub folder: PathBuf,
    /// The test binary's name in its own lines.
    pub who: &'static str,
}

impl Drop for LogsOnFailure {
    fn drop(&mut self) {
        if !thread::panicking() {
            return;
        }
        // A window of somebody else can take the mouse, and a question of macOS everything.
        println!(
            "{}: at the failure the pointer is at {:?}, {}",
            self.who,
            sucrose_platform::cursor_position(),
            sucrose_platform::macos::foreground_description()
        );
        let stage = self.folder.parent().and_then(Path::file_name);
        if let (Some(evidence), Some(stage)) = (env::var_os(EVIDENCE).filter(|value| !value.is_empty()), stage) {
            let path = PathBuf::from(evidence).join(format!("failed-{}.png", stage.to_string_lossy()));
            if let Some(problem) = screenshot_problem(self.who, 1, &path) {
                println!("{}: no picture of the failure: {problem}", self.who);
            }
        }
        let Ok(entries) = fs::read_dir(&self.folder) else {
            println!("{}: no log folder at {}", self.who, self.folder.display());
            return;
        };
        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            let text = fs::read_to_string(&path).unwrap_or_else(|error| format!("cannot read it: {error}"));
            println!("----- {} -----\n{text}", path.display());
        }
    }
}

/// Waits until `read` answers, up to [`WAIT_SECONDS`].
pub fn wait_for<T>(what: &str, mut read: impl FnMut() -> Option<T>) -> T {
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
pub fn pid_of(line: &str) -> Option<u32> {
    line.split("pid=").nth(1)?.split_whitespace().next()?.parse().ok()
}

/// The process id of the renderer that connected last.
pub fn connected_renderer(log: &str) -> Option<u32> {
    pid_of(log.lines().rfind(|line| line.contains("renderer connected"))?)
}

/// The width and height of `frame_points` on the attach line, in CoreGraphics points.
pub fn frame_size(line: &str) -> Option<(f64, f64)> {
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

/// Takes one screenshot of the display `display` (1 is the main one, as `screencapture -D` counts) into `path` under a
/// watchdog; why it could not, or `None`. `who` starts the line it prints.
pub fn screenshot_problem(who: &str, display: u32, path: &Path) -> Option<String> {
    if let Some(folder) = path.parent()
        && let Err(error) = fs::create_dir_all(folder)
    {
        return Some(format!("cannot create {}: {error}", folder.display()));
    }
    // A picture from before must not stand for this one.
    let _ = fs::remove_file(path);
    let mut child = match Command::new("/usr/sbin/screencapture")
        .args(["-x", "-D", &display.to_string()])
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
    println!("{who}: screencapture {status}, {bytes} bytes at {}", path.display());
    (!status.success() || bytes == 0).then(|| format!("screencapture ended with {status} and {bytes} bytes"))
}

/// The pixels of `path` within the shares `[left, top, right, bottom]` of the picture.
pub fn region(path: &Path, [left, top, right, bottom]: [f64; 4]) -> Result<Vec<[u8; 3]>, String> {
    let picture = image::open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .to_rgb8();
    let (width, height) = picture.dimensions();
    let at = |share: f64, size: u32| (share * f64::from(size)) as u32;
    let mut pixels = Vec::new();
    for y in at(top, height)..at(bottom, height) {
        for x in at(left, width)..at(right, width) {
            pixels.push(picture.get_pixel(x, y).0);
        }
    }
    Ok(pixels)
}

/// Whether two colours differ by more than `by` in a channel.
pub fn differs(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > by)
}

/// The share of the pixels of `area` that differ between the captures `a` and `b`.
pub fn changed_share(a: &Path, b: &Path, area: [f64; 4]) -> Result<f64, String> {
    let (first, second) = (region(a, area)?, region(b, area)?);
    if first.len() != second.len() || first.is_empty() {
        return Err(format!("{} and {} pixels to compare", first.len(), second.len()));
    }
    let changed = first.iter().zip(&second).filter(|(a, b)| differs(**a, **b, 8)).count();
    Ok(changed as f64 / first.len() as f64)
}

/// The middle 60 % of the width and height of a display, where neither the menu bar nor the Dock is.
pub const MIDDLE: [f64; 4] = [0.2, 0.2, 0.8, 0.8];

/// The share of changed pixels in the [`MIDDLE`] of two captures.
pub fn picture_change(a: &Path, b: &Path) -> Result<f64, String> {
    changed_share(a, b, MIDDLE)
}

/// Whether the image can make a virtual display.
pub fn virtual_displays() -> bool {
    env::var_os(VIRTUAL_DISPLAY).is_some_and(|value| value == "1")
}

/// The folder the screenshots go to, made if needed: `SUCROSE_DESKTOP_EVIDENCE`. `None` when it is unset or empty,
/// said in one line. A relative path fails the test: cargo runs an integration test in its package's folder, so it would
/// land in `apps/sucrose/target`, which no step collects.
pub fn evidence_dir() -> Option<PathBuf> {
    let Some(value) = env::var_os(EVIDENCE).filter(|value| !value.is_empty()) else {
        println!("macos desktop: no screenshots, {EVIDENCE} is not set");
        return None;
    };
    let folder = PathBuf::from(value);
    assert!(
        folder.is_absolute(),
        "{EVIDENCE} has to be an absolute path, cargo runs this test in {:?}: {}",
        env::current_dir(),
        folder.display()
    );
    fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("cannot create {}: {error}", folder.display()));
    Some(folder)
}

/// One screen as `display list` of the fixture reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixtureDisplay {
    /// The `CGDirectDisplayID`; the monitor id of the platform is `CGDisplay<id>`.
    pub id: u32,
    /// x, y, width and height in CoreGraphics points.
    pub bounds: [f64; 4],
    /// The backing scale.
    pub scale: f64,
}

/// The example the test build made. Cargo puts a test binary some folders below the profile folder (how many depends
/// on the toolchain) and the examples in the profile folder's `examples`, so the folders above this binary are tried.
pub fn fixture_program() -> PathBuf {
    let own = env::current_exe().expect("the own path");
    let name = format!("examples/macos_fixture{}", env::consts::EXE_SUFFIX);
    let tried: Vec<PathBuf> = own.ancestors().skip(1).map(|folder| folder.join(&name)).collect();
    tried.iter().find(|path| path.is_file()).cloned().unwrap_or_else(|| {
        panic!(
            "no macos_fixture above {}, tried {tried:?}; cargo test --workspace --no-run builds it",
            own.display()
        )
    })
}

/// The `macos_fixture` example (`crates/sucrose-platform/examples/macos_fixture.rs`), driven over its stdin. It runs its
/// own AppKit loop, so what it reports about the displays is current. Its virtual display and its window go with it.
pub struct Fixture {
    child: Child,
    commands: Option<ChildStdin>,
    answers: mpsc::Receiver<String>,
    notes: Arc<Mutex<Vec<String>>>,
}

impl Fixture {
    /// Starts the helper the test build made.
    pub fn start() -> Self {
        let program = fixture_program();
        let mut child = Command::new(&program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("cannot start {}: {error}", program.display()));
        let commands = child.stdin.take();
        let (sender, answers) = mpsc::channel();
        let out = child.stdout.take().expect("stdout is piped");
        thread::spawn(move || {
            for line in lines(out) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let notes = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&notes);
        let err = child.stderr.take().expect("stderr is piped");
        thread::spawn(move || {
            for line in lines(err) {
                println!("macos desktop fixture: {line}");
                kept.lock().unwrap_or_else(PoisonError::into_inner).push(line);
            }
        });
        Self {
            child,
            commands,
            answers,
            notes,
        }
    }

    /// [`Fixture::send`] of a command that is neither printed nor repeated in a panic: one that names a key, which no
    /// log of a run carries.
    pub fn send_unprinted(&mut self, command: &str) -> String {
        let commands = self.commands.as_mut().expect("the fixture is running");
        writeln!(commands, "{command}")
            .and_then(|()| commands.flush())
            .unwrap_or_else(|error| panic!("cannot send a command to the fixture: {error}"));
        self.answers.recv_timeout(ANSWER_LIMIT).unwrap_or_else(|error| {
            panic!(
                "no answer to a command within {ANSWER_LIMIT:?} ({error}); the fixture said {:?}",
                self.notes()
            )
        })
    }

    /// Sends `command` and returns the answer.
    pub fn send(&mut self, command: &str) -> String {
        let commands = self.commands.as_mut().expect("the fixture is running");
        writeln!(commands, "{command}")
            .and_then(|()| commands.flush())
            .unwrap_or_else(|error| panic!("cannot send '{command}' to the fixture: {error}"));
        let answer = self.answers.recv_timeout(ANSWER_LIMIT).unwrap_or_else(|error| {
            panic!(
                "no answer to '{command}' within {ANSWER_LIMIT:?} ({error}); the fixture said {:?}",
                self.notes()
            )
        });
        println!("macos desktop: fixture: {command} -> {answer}");
        answer
    }

    /// Sends `command` and returns what follows `wanted` in the answer; panics on any other answer.
    pub fn expect(&mut self, command: &str, wanted: &str) -> String {
        let answer = self.send(command);
        answer
            .strip_prefix(wanted)
            .unwrap_or_else(|| panic!("'{command}' was answered with '{answer}', not '{wanted}...'"))
            .trim()
            .to_owned()
    }

    /// Adds a display of `width` x `height` points at `scale` and returns its `CGDirectDisplayID`.
    pub fn add_display(&mut self, width: u32, height: u32, scale: u32) -> u32 {
        let id = self.expect(&format!("display add {width} {height} {scale}"), "display added ");
        id.parse().unwrap_or_else(|error| panic!("display id '{id}': {error}"))
    }

    /// The screens now, in AppKit's order.
    pub fn displays(&mut self) -> Vec<FixtureDisplay> {
        self.expect("display list", "displays ")
            .split_whitespace()
            .map(|entry| display(entry).unwrap_or_else(|| panic!("unreadable display '{entry}'")))
            .collect()
    }

    /// What the helper wrote to stderr so far.
    pub fn notes(&self) -> Vec<String> {
        self.notes.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // The end of its stdin ends the helper, and with it its display and window.
        drop(self.commands.take());
        let deadline = Instant::now() + FIXTURE_END_LIMIT;
        while Instant::now() < deadline {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    println!("macos desktop: the fixture ended with {status}");
                    return;
                }
                Ok(None) => thread::sleep(Duration::from_millis(100)),
                Err(error) => {
                    println!("macos desktop: cannot wait for the fixture: {error}");
                    break;
                }
            }
        }
        println!("macos desktop: the fixture did not end, ending it");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `1` in the steps of rust.yml whose tests read the screen: [`desktop_in_front`] looks and acts there only.
const DESKTOP_CHECK: &str = "SUCROSE_DESKTOP_CHECK";

/// How long a new window may take to be on screen, on the desktop and after what should bring the desktop back.
const WINDOW_LIMIT: Duration = Duration::from_secs(5);
const DESKTOP_BACK_LIMIT: Duration = Duration::from_secs(20);

/// Looks whether the screen shows the desktop before the test `before` plays on it, and brings the desktop back where it
/// does not. macos-26-intel went black 81 to 85 minutes after its login in run 51847276534 and 62 to 64 minutes after it
/// in run 51877372415: the display was on and the session not locked, no window that came later was on screen, and the
/// only one above the wallpaper was the Dock's, as on a full-screen Space without a window. The fixture's own window, which
/// that image left halfway into full screen, is the likely source and no longer shown there
/// ([`native_fullscreen_sticks`](super::readings::native_fullscreen_sticks)), but that is not proven: every time is a
/// warning of the job with what the Dock and the window server say about it. The test goes on either way, also when the
/// fixture or a tool of macOS does not answer.
pub fn desktop_in_front(before: &str) {
    let set = |name: &str, value: &str| env::var(name).is_ok_and(|read| read == value);
    if !set(DESKTOP_CHECK, "1") || !set("CI", "true") {
        return;
    }
    // A fixture that does not answer costs up to a minute, and every later test of this program would pay it again.
    static NOT_CHECKED: AtomicBool = AtomicBool::new(false);
    if NOT_CHECKED.load(Ordering::SeqCst) {
        return;
    }
    run_each(
        &[before],
        |before| bring_the_desktop_back(before),
        |before, said| {
            NOT_CHECKED.store(true, Ordering::SeqCst);
            desktop_warning(&format!(
                "the desktop was not checked before {before}, nor is it before the later tests of this program: {said}"
            ));
        },
    );
}

/// What [`desktop_in_front`] does. It panics when the fixture or a tool does not answer.
fn bring_the_desktop_back(before: &str) {
    // What did not help once costs a minute, and every later test of this program would pay it again.
    static GIVEN_UP: AtomicBool = AtomicBool::new(false);
    let mut fixture = Fixture::start();
    if shows_a_new_window(&mut fixture, WINDOW_LIMIT) {
        return;
    }
    if GIVEN_UP.load(Ordering::SeqCst) {
        desktop_warning(&format!("the screen still shows no desktop before {before}"));
        return;
    }
    let windows = fixture.send("windows");
    let script =
        "/usr/bin/defaults export com.apple.spaces - | /usr/bin/plutil -extract SpacesDisplayConfiguration json -o - -";
    let (_, spaces) = run_tool("/bin/sh", &["-c", script]);
    let owners = programs_of_the_space_shown(&spaces);
    let whose = if owners.is_empty() {
        "no program".to_owned()
    } else {
        format!("{owners:?}")
    };
    desktop_warning(&format!(
        "the screen showed no desktop before {before}: a new window was not on screen; the Dock names {whose} for the Space \
         shown; on screen: {windows}"
    ));
    explain_missing_desktop(&spaces);

    let running = process_table();
    let mut ended = Vec::new();
    for (name, pid) in &owners {
        if may_be_ended_for_the_desktop(name, *pid, process::id(), &running) {
            send_signal(*pid, "-9");
            ended.push(format!("{name} [{pid}]"));
        }
    }
    if !ended.is_empty() && shows_a_new_window(&mut fixture, DESKTOP_BACK_LIMIT) {
        desktop_warning(&format!("the end of {} brought the desktop back", ended.join(", ")));
        return;
    }
    let (asked, said) = run_tool("/usr/bin/killall", &["Dock"]);
    println!("macos desktop: killall Dock succeeded={asked} {said}");
    if shows_a_new_window(&mut fixture, DESKTOP_BACK_LIMIT) {
        desktop_warning("a new Dock brought the desktop back");
    } else {
        GIVEN_UP.store(true, Ordering::SeqCst);
        desktop_warning("neither the end of the Space's programs nor a new Dock brought the desktop back");
    }
}

/// Whether a borderless window `fixture` shows is on screen within `limit`. It is closed again.
fn shows_a_new_window(fixture: &mut Fixture, limit: Duration) -> bool {
    let answer = fixture.send("window borderless 0");
    let Some(pid) = answer
        .strip_prefix("window shown pid=")
        .and_then(|pid| pid.trim().parse().ok())
    else {
        println!("macos desktop: no window to look for, so the desktop was not checked");
        return true;
    };
    let deadline = Instant::now() + limit;
    let shown = loop {
        let on_screen = sucrose_platform::macos::window_server_windows(pid)
            .iter()
            .any(|window| window.onscreen && window.layer == 0);
        if on_screen || Instant::now() >= deadline {
            break on_screen;
        }
        thread::sleep(Duration::from_millis(200));
    };
    fixture.send("window close");
    shown
}

/// A warning of the CI job, on a line of its own: the test harness leaves the line with the test's name open.
fn desktop_warning(text: &str) {
    println!("\n::warning title=macOS desktop::{text}");
}

/// Prints what may tell where the Space came from: how the Dock keeps the Spaces, the programs of macOS that started last
/// and what the programs that manage the screen logged in the last ten minutes.
fn explain_missing_desktop(spaces: &str) {
    let spaces: String = spaces.chars().take(6000).collect();
    println!("macos desktop: the Spaces: {spaces}");
    // The time a program has run first, "[[days-]hours:]minutes:seconds": the shorter text is the shorter time.
    let (_, listed) = run_tool("/bin/ps", &["-axww", "-o", "etime=,lstart=,pid=,ppid=,comm="]);
    let mut started: Vec<&str> = listed
        .lines()
        .map(str::trim_start)
        .filter(|line| {
            [" /System/", " /usr/", " /Applications/"]
                .iter()
                .any(|part| line.contains(part))
        })
        .collect();
    started.sort_by_key(|line| {
        let ran = line.split_whitespace().next().unwrap_or_default();
        (ran.len(), ran)
    });
    started.truncate(40);
    println!(
        "macos desktop: the programs of macOS that started last (run for, started, process, parent):\n{}",
        started.join("\n")
    );
    let about = "(process == \"Dock\" OR process == \"WindowManager\" OR process == \"loginwindow\") AND \
                 (eventMessage CONTAINS[c] \"space\" OR eventMessage CONTAINS[c] \"fullscreen\" OR \
                 eventMessage CONTAINS[c] \"full screen\")";
    let args = [
        "show",
        "--last",
        "10m",
        "--info",
        "--style",
        "compact",
        "--predicate",
        about,
    ];
    let (_, logged) = run_tool("/usr/bin/log", &args);
    let lines: Vec<String> = logged.lines().map(|line| line.chars().take(300).collect()).collect();
    println!(
        "macos desktop: the system log about Spaces and full screen:\n{}",
        lines[lines.len().saturating_sub(80)..].join("\n")
    );
}

/// The app the tests open, a copy of what `cargo xtask app-bundle` made.
pub const APP: &str = "/Applications/Sucrose.app";

/// Where the programs of [`APP`] are.
const APP_PROGRAMS: &str = "/Applications/Sucrose.app/Contents/MacOS/";

/// The tool that tells LaunchServices about an app.
pub const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/\
                          Support/lsregister";

/// rust.yml sets this beside the `CI=true` of GitHub; without both, [`AppUnderTest`] touches nothing.
const APP_TEST: &str = "SUCROSE_APP_TEST";

/// The video theme written into the library of the app under test.
pub const APP_THEME: &str = "tone-video";

/// How long a request of the app test waits for the service's answer. Wide: a change of Finder or of the login items
/// takes seconds on a runner.
const SESSION_LIMIT: Duration = Duration::from_secs(60);

/// Waits until `read` answers, up to `seconds`; the error says what was waited for and what was seen last.
pub fn wait_seen<T>(what: &str, seconds: u64, mut read: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match read() {
            Ok(found) => return Ok(found),
            Err(seen) if Instant::now() >= deadline => {
                return Err(format!("no {what} within {seconds} s; last seen: {seen}"));
            }
            Err(_) => thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// Another program that plays a sound file, macOS's `afplay`, ended when dropped.
pub struct Tone(Child);

impl Tone {
    /// `afplay` playing `wav`, once macOS says that its output runs (`sucrose_platform::sounds`, which asks for no
    /// permission). On a hosted Mac a player sometimes starts and opens no output (run 53119116036, twice). Such a one is
    /// shown and another is started, so that a proof that fails afterwards speaks of Sucrose. It panics when three in a row
    /// stay mute.
    pub fn heard(wav: &Path) -> Self {
        const PLAYERS: u32 = 3;
        const OPENS: Duration = Duration::from_secs(10);
        for player in 1..=PLAYERS {
            let tone = Self(Command::new("/usr/bin/afplay").arg(wav).spawn().expect("afplay starts"));
            let started = Instant::now();
            while started.elapsed() < OPENS {
                let runs = sucrose_platform::sounds()
                    .is_ok_and(|sounds| sounds.iter().any(|sound| sound.process == tone.pid() && sound.running));
                if runs {
                    return tone;
                }
                thread::sleep(Duration::from_millis(50));
            }
            let (_, threads) = run_tool("/usr/bin/sample", &[&tone.pid().to_string(), "1"]);
            let threads: Vec<&str> = threads.lines().take(60).collect();
            println!(
                "macos audio: player {player} of {PLAYERS} opened no output within {} s: {}",
                OPENS.as_secs(),
                threads.join("\n")
            );
        }
        panic!("{PLAYERS} players of macOS in a row opened no output: this Mac plays nothing");
    }

    pub fn pid(&self) -> u32 {
        self.0.id()
    }
}

impl Drop for Tone {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// How long a tool of macOS may take before it is ended; `find` over a home folder is the slow one.
const TOOL_LIMIT: Duration = Duration::from_secs(120);

/// How the answer of [`run_tool`] starts when the tool was ended at [`TOOL_LIMIT`].
pub const TIMED_OUT: &str = "timed out";

/// What `pipe` holds once it closes, read on a thread of its own: a tool that fills a pipe nobody reads never ends.
fn drain(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (sender, read) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe
            && let Err(error) = pipe.read_to_end(&mut bytes)
        {
            println!("macos app: cannot read what a tool wrote: {error}");
        }
        let _ = sender.send(bytes);
    });
    read
}

/// Runs a tool of macOS and answers whether it succeeded and what it wrote, standard error after standard output. One
/// that does not end within [`TOOL_LIMIT`], a consent dialog in its way for one, is ended, and the answer says so.
pub fn run_tool(program: &str, args: &[&str]) -> (bool, String) {
    let spawned = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => return (false, format!("{program} did not start: {error}")),
    };
    let (out, err) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let deadline = Instant::now() + TOOL_LIMIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    // Bounded too: a program the tool started could hold the pipe open.
    let text: String = [out, err]
        .iter()
        .filter_map(|read| read.recv_timeout(Duration::from_secs(5)).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .collect();
    match status {
        Some(status) => (status.success(), text.trim().to_owned()),
        None => (
            false,
            format!(
                "{TIMED_OUT}: {program} did not end within {TOOL_LIMIT:?}\n{}",
                text.trim()
            ),
        ),
    }
}

/// Which program of the bundle a process is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    /// `sucrose`, the service.
    Service,
    /// `sucrose --render <slot>`.
    Renderer,
    /// `sucrose-portal`.
    Portal,
    /// `sucrose --login`, the short helper launchd runs.
    Login,
}

/// The program a command line of `ps` is, when it is one of the bundle. launchd names the program of the login item
/// inside the app by its bare name.
fn program_of(command: &str) -> Option<Program> {
    let program = command
        .strip_prefix(APP_PROGRAMS)
        .or_else(|| command.starts_with("sucrose --").then_some(command))?;
    if program.starts_with("sucrose-portal") {
        Some(Program::Portal)
    } else if program.contains(" --render") {
        Some(Program::Renderer)
    } else if program.contains(" --login") {
        Some(Program::Login)
    } else {
        Some(Program::Service)
    }
}

/// Every running process of the bundle as (id, which program, command line). A process that has ended and waits for its
/// parent (state Z) is not running.
pub fn bundle_processes() -> Vec<(u32, Program, String)> {
    let (_, listed) = run_tool("/bin/ps", &["-axww", "-o", "pid=,stat=,command="]);
    listed
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (state, command) = rest.trim_start().split_once(char::is_whitespace)?;
            if state.starts_with('Z') {
                return None;
            }
            let command = command.trim();
            Some((pid.parse().ok()?, program_of(command)?, command.to_owned()))
        })
        .collect()
}

/// What LaunchServices knows of the process `pid`, or of every process of [`APP`] it holds when there is none.
pub fn launch_services(pid: Option<u32>) -> Vec<String> {
    let (_, listed) = run_tool("/usr/bin/lsappinfo", &["list"]);
    let wanted = pid.map_or_else(|| format!("bundle path=\"{APP}\""), |pid| format!("pid = {pid} "));
    let mut entries = launch_services_entries(&listed);
    entries.retain(|entry| entry.contains(&wanted));
    entries
}

/// How long LaunchServices may take to notice that every process of the app has ended.
const LET_GO: u64 = 15;

/// How long an opened app may take to show a first sign, a process or a line in its log, before it is opened again.
/// Opened on macos-latest its service logs after 0.1 s.
const FIRST_SIGN: u64 = 15;

/// The crash reports macOS has written for a program of Sucrose or of WebKit, by their file names.
pub fn crash_reports() -> BTreeSet<String> {
    let home = PathBuf::from(env::var_os("HOME").expect("a home folder"));
    let Ok(entries) = fs::read_dir(home.join("Library/Logs/DiagnosticReports")) else {
        return BTreeSet::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.to_ascii_lowercase().contains("sucrose") || name.starts_with("com.apple.WebKit"))
        .collect()
}

/// Sends `signal` (`-9`, `-TERM`) to the process `pid` of this test run.
pub fn send_signal(pid: u32, signal: &str) {
    let (sent, said) = run_tool("/bin/kill", &[signal, &pid.to_string()]);
    if !sent {
        println!("macos app: kill {signal} {pid}: {said}");
    }
}

/// The first 160 characters of an event, its name and the start of what it holds.
fn short(event: &PortalEvent) -> String {
    format!("{event:?}").chars().take(160).collect()
}

/// One exchange on a connection of its own: the hello of a Portal, `request`, and every event until `done` holds for
/// one. The connection closes when this returns, so the service sees this Portal leave.
fn exchange(
    endpoint: &str,
    request: Option<PortalRequest>,
    done: impl Fn(&PortalEvent) -> bool,
    seen: &Mutex<Vec<String>>,
) -> Result<Vec<PortalEvent>, String> {
    let note = |event: &PortalEvent| seen.lock().unwrap_or_else(PoisonError::into_inner).push(short(event));
    let deadline = Instant::now() + Duration::from_secs(10);
    let (mut connection, welcome) = loop {
        let mut connection = connect(endpoint).map_err(|error| format!("cannot connect: {error}"))?;
        connection
            .send(&ToService::PortalHello {
                portal_protocol_version: PORTAL_PROTOCOL_VERSION,
                pid: process::id(),
                page: None,
            })
            .map_err(|error| format!("cannot say hello: {error}"))?;
        let first: PortalEvent = connection
            .recv()
            .map_err(|error| format!("no answer to hello: {error}"))?;
        note(&first);
        match first {
            PortalEvent::Welcome { .. } => break (connection, first),
            // The service has not seen the Portal before this one leave yet.
            PortalEvent::AlreadyOpen { .. } if Instant::now() < deadline => thread::sleep(Duration::from_millis(200)),
            other => return Err(format!("the hello was answered with {}", short(&other))),
        }
    };
    let Some(request) = request else {
        return Ok(vec![welcome]);
    };
    connection
        .send(&request)
        .map_err(|error| format!("cannot send the request: {error}"))?;
    let mut events = Vec::new();
    loop {
        let event: PortalEvent = connection
            .recv()
            .map_err(|error| format!("the connection ended: {error}"))?;
        note(&event);
        let last = done(&event);
        events.push(event);
        if last {
            return Ok(events);
        }
    }
}

/// The installed `Sucrose.app` on the runner's real home folder: no `SUCROSE_DATA_DIR`, opened the way a person opens
/// it. It refuses to be made anywhere but on a CI runner that asked for it (`CI=true` and `SUCROSE_APP_TEST=1`), so it
/// can never touch a person's Mac by accident. Dropping it ends every process of the bundle, keeps the logs beside the
/// screenshots and removes the data folder and the start entry.
pub struct AppUnderTest {
    /// The test's name, in its lines and in the folder of its logs.
    pub test: &'static str,
    /// The runner's home folder.
    pub home: PathBuf,
    /// `~/Library/Application Support/Sucrose`.
    pub data: PathBuf,
    /// Where screenshots and logs go, from `SUCROSE_DESKTOP_EVIDENCE`.
    pub evidence: Option<PathBuf>,
    /// The proofs that did not hold. They are collected, so that one run shows every one.
    failures: Vec<String>,
}

/// Refuses to run anywhere but on a CI runner that asked for it (`CI=true` and `SUCROSE_APP_TEST=1`).
pub fn refuse_outside_ci() {
    assert!(
        env::var("CI").is_ok_and(|value| value == "true") && env::var(APP_TEST).is_ok_and(|value| value == "1"),
        "refused: this test changes the Mac's own Sucrose, Finder, desktop picture and login items; it runs only with \
         CI=true and {APP_TEST}=1, which rust.yml sets on its runners"
    );
}

impl AppUnderTest {
    /// Seeds the data folder so that the app talks to nobody (no update check, no Discord, the data question answered
    /// with no), with the tray shown, every performance rule at Resume and the tone video theme in the library.
    /// Screenshots and logs go to `evidence`, the [`evidence_dir`] of the run.
    pub fn new(test: &'static str, evidence: Option<PathBuf>) -> Self {
        refuse_outside_ci();
        assert!(
            env::var_os("SUCROSE_DATA_DIR").is_none(),
            "the app test works on the real data folder, without SUCROSE_DATA_DIR"
        );
        assert!(
            Path::new(APP_PROGRAMS).join("sucrose").is_file(),
            "no {APP}: build it with cargo xtask app-bundle and copy it there"
        );
        desktop_in_front(test);
        let home = PathBuf::from(env::var_os("HOME").expect("HOME is set"));
        let data = home.join("Library").join("Application Support").join("Sucrose");
        let app = Self {
            test,
            evidence,
            home,
            data,
            failures: Vec::new(),
        };
        app.end_all();
        app.remove_what_it_made();

        let setting = app.data.join("Setting");
        fs::create_dir_all(&setting).expect("the Setting folder can be made");
        let settings = json!({
            "General": {
                "AppVisible": true,
                "ConsentAnswered": true,
                "TelemetryData": false,
                "ExceptionData": false,
            },
            "Hook": { "DiscordConnect": false },
            "Update": { "Auto": false },
            "Backgroundog": super::rules_resume_except(&[]),
        });
        fs::write(
            setting.join("Sucrose.json"),
            serde_json::to_vec_pretty(&settings).expect("the settings encode"),
        )
        .expect("the settings can be written");
        app.seed_theme();
        let (registered, said) = run_tool(LSREGISTER, &["-f", APP]);
        println!("macos app: lsregister registered={registered} {said}");
        app
    }

    /// The tone video theme with its animated preview as the thumbnail, so that a desktop picture made from it has to be
    /// converted into the Cache.
    fn seed_theme(&self) {
        let video = super::tone_video_file().unwrap_or_else(|| {
            panic!(
                "no tone video: run cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures \
                 --select tone-video --force"
            )
        });
        let theme = self.data.join("Library").join(APP_THEME);
        super::copy_tree(video.parent().expect("the theme folder"), &theme);
        let info = theme.join("SucroseInfo.json");
        let mut read: Value =
            serde_json::from_slice(&fs::read(&info).expect("the theme info")).expect("the theme info is JSON");
        read["Thumbnail"] = json!("Preview.gif");
        fs::write(&info, serde_json::to_vec_pretty(&read).expect("the theme info encodes"))
            .expect("the theme info can be written");
    }

    /// Opens the app as Finder does. Right after a kill LaunchServices can still hold the process that is gone and
    /// answer with error -600, so a refused open is tried again for a few seconds.
    pub fn open(&self) {
        let opened = wait_seen("open of the app", 10, || {
            let (opened, said) = run_tool("/usr/bin/open", &[APP]);
            println!("macos app: open {APP} succeeded={opened} {said}");
            if opened {
                Ok(())
            } else {
                thread::sleep(Duration::from_millis(800));
                Err(said)
            }
        });
        if let Err(problem) = opened {
            panic!("open failed: {problem}");
        }
    }

    /// Opens the app where none of its processes runs and returns the id of its service. macOS can call an opening a
    /// success and start nothing: in run 51847276534 no process, no log and no crash report came in 60 s, 2 s after the
    /// failed test before had killed the app. Then what macOS says about it is printed and the app is opened a second time,
    /// once. An app that came and ended is not opened again ([`nothing_started`]), so a start that fails fails the test.
    pub fn open_and_wait(&self) -> u32 {
        let (logged, reports) = (self.service_log().len(), crash_reports());
        self.open();
        let sign = wait_seen("sign of the opened app", FIRST_SIGN, || {
            let running = bundle_processes().len();
            if nothing_started(running, logged, &self.service_log(), [&reports, &crash_reports()]) {
                Err("no process, no line in its log and no crash report".to_owned())
            } else {
                Ok(())
            }
        });
        if let Err(problem) = sign {
            println!("macos app: {problem}; the app is opened a second time");
            self.explain_opening();
            self.open();
        }
        self.wait_service()
    }

    /// Prints what tells why an opening of the app started nothing: what LaunchServices holds of it, what the parts of
    /// macOS that start an app logged about it, and a picture, for a question or a message on the screen.
    fn explain_opening(&self) {
        println!("macos app: LaunchServices holds {:#?}", launch_services(None));
        let parts = [
            "open",
            "launchservicesd",
            "lsd",
            "runningboardd",
            "launchd",
            "CoreServicesUIAgent",
            "syspolicyd",
            "amfid",
        ]
        .map(|process| format!("process == \"{process}\""));
        let about = format!("eventMessage CONTAINS[c] \"sucrose\" AND ({})", parts.join(" OR "));
        let args = ["show", "--last", "1m", "--style", "compact", "--predicate", &about];
        let (_, logged) = run_tool("/usr/bin/log", &args);
        let lines: Vec<&str> = logged.lines().collect();
        println!(
            "macos app: the system log of the opening:\n{}",
            lines[lines.len().saturating_sub(80)..].join("\n")
        );
        self.screenshot(&format!("{}-not-opened.png", self.test));
    }

    /// The ids of the running processes of `program`.
    pub fn pids(&self, program: Program) -> Vec<u32> {
        bundle_processes()
            .into_iter()
            .filter(|(_, running, _)| *running == program)
            .map(|(pid, ..)| pid)
            .collect()
    }

    /// Waits for one service and returns its id.
    pub fn wait_service(&self) -> u32 {
        wait_seen("one service", WAIT_SECONDS, || match self.pids(Program::Service)[..] {
            [pid] => Ok(pid),
            _ => Err(format!("processes {:?}", bundle_processes())),
        })
        .unwrap_or_else(|problem| panic!("{problem}"))
    }

    /// Waits until a Portal shows a window, and says which of "window shown", "process ended with", "no Portal
    /// process" and "no window on screen" it saw. The id of the Portal with a window.
    pub fn portal_window(&self, seconds: u64) -> Option<u32> {
        let found = wait_seen("Portal window", seconds, || {
            let portals = self.pids(Program::Portal);
            for pid in &portals {
                let shown = sucrose_platform::macos::window_server_windows(*pid)
                    .into_iter()
                    .find(|window| {
                        window.layer == 0 && window.onscreen && window.bounds[2] > 300.0 && window.bounds[3] > 200.0
                    });
                if let Some(window) = shown {
                    return Ok((*pid, window.bounds));
                }
            }
            if portals.is_empty() {
                let log = self.service_log();
                let ended: Vec<&str> = log
                    .lines()
                    .filter(|line| line.contains("a program the service started has ended"))
                    .collect();
                Err(ended.last().map_or_else(
                    || "no Portal process".to_owned(),
                    |line| format!("process ended with: {line}"),
                ))
            } else {
                Err(format!("Portal {portals:?} runs with no window on screen"))
            }
        });
        match found {
            Ok((pid, bounds)) => {
                println!("macos app: portal: window shown pid={pid} bounds={bounds:?}");
                Some(pid)
            }
            Err(problem) => {
                println!("macos app: portal: {problem}");
                None
            }
        }
    }

    /// Ends every Portal at once and waits until it is gone. Before a test connects as the Portal, and before the
    /// service is ended: a Portal that loses its service starts another one.
    pub fn end_portal(&self) {
        for pid in self.pids(Program::Portal) {
            send_signal(pid, "-9");
        }
        wait_seen("end of the Portal", 15, || match &self.pids(Program::Portal)[..] {
            [] => Ok(()),
            running => Err(format!("{running:?}")),
        })
        .unwrap_or_else(|problem| panic!("{problem}"));
    }

    /// Waits until no process of the bundle runs, so that the next open starts the app and nothing races it. Then
    /// LaunchServices gets [`LET_GO`] to notice: while it holds a process that is gone, it can hand the next opening to that
    /// one. How long it took is printed, and what it still holds after that; the processes alone decide the answer.
    pub fn wait_all_gone(&self, seconds: u64) -> Result<(), String> {
        wait_seen("end of every Sucrose process", seconds, || {
            let running = bundle_processes();
            if running.is_empty() {
                Ok(())
            } else {
                Err(format!("{running:?}"))
            }
        })?;
        let since = Instant::now();
        let held = wait_seen("end of the app in LaunchServices", LET_GO, || {
            let held = launch_services(None);
            if held.is_empty() { Ok(()) } else { Err(held.concat()) }
        });
        match held {
            Ok(()) => println!(
                "macos app: LaunchServices holds no process of the app after {} ms",
                since.elapsed().as_millis()
            ),
            Err(problem) => println!("macos app: {problem}"),
        }
        Ok(())
    }

    /// Ends every process of the bundle, the Portal first. Never panics: it also runs while a failed test unwinds.
    pub fn end_all(&self) {
        for pid in self.pids(Program::Portal) {
            send_signal(pid, "-9");
        }
        if let Err(problem) = wait_seen("end of the Portal", 15, || match &self.pids(Program::Portal)[..] {
            [] => Ok(()),
            running => Err(format!("{running:?}")),
        }) {
            println!("macos app: {problem}");
        }
        for _ in 0..3 {
            for (pid, ..) in bundle_processes() {
                send_signal(pid, "-9");
            }
            if self.wait_all_gone(5).is_ok() {
                return;
            }
        }
        println!("macos app: processes left: {:?}", bundle_processes());
    }

    /// The setup's close request: Sucrose closes its renderers, its Portal and itself. Waits until all are gone.
    pub fn close(&self) {
        let endpoint = service_endpoint_for(None).expect("the endpoint of the user").name;
        let (sender, answer) = mpsc::channel();
        thread::spawn(move || {
            let reply = connect(&endpoint).and_then(|mut connection| {
                connection.send(&ToService::Launch(Launch::CloseForUpdate))?;
                connection.recv::<LaunchReply>()
            });
            let _ = sender.send(reply.map_err(|error| error.to_string()));
        });
        let reply = answer.recv_timeout(SESSION_LIMIT);
        println!("macos app: close request answered {reply:?}");
        assert!(
            matches!(reply, Ok(Ok(LaunchReply::Closing))),
            "the close request: {reply:?}"
        );
        self.wait_all_gone(30)
            .unwrap_or_else(|problem| panic!("after the close request: {problem}"));
    }

    /// Connects as the Portal, sends `request` (none: only the hello) and returns the events up to the first one `done`
    /// holds for. The app's own Portal has to be ended first. The connection is closed again before this returns.
    pub fn session(
        &self,
        what: &str,
        request: Option<PortalRequest>,
        done: impl Fn(&PortalEvent) -> bool + Send + 'static,
    ) -> Result<Vec<PortalEvent>, String> {
        let endpoint = service_endpoint_for(None).map_err(|error| error.to_string())?.name;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let noted = Arc::clone(&seen);
        let (sender, answer) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(exchange(&endpoint, request, done, &noted));
        });
        answer
            .recv_timeout(SESSION_LIMIT)
            .unwrap_or_else(|_| Err(format!("no answer within {SESSION_LIMIT:?}")))
            .map_err(|problem| {
                let seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
                format!("{what}: {problem}; events seen: {seen:#?}")
            })
    }

    /// Waits until the service has seen every Portal leave, [`AppUnderTest::session`]'s own connection among them. One it
    /// still counts gets what is meant for the next one: a second open of the app then shows no Portal. Says so when it
    /// does not come; the proof that follows fails by itself.
    pub fn wait_portal_left(&self) {
        let left = wait_seen("end of every Portal's connection in the Service log", 10, || {
            let log = self.service_log();
            if no_portal_is_connected(&log) {
                Ok(())
            } else {
                Err(log.lines().last().unwrap_or_default().to_owned())
            }
        });
        if let Err(problem) = left {
            println!("macos app: {problem}");
        }
    }

    /// The files of `Log` whose name starts with `prefix`, joined in name order.
    pub fn log(&self, prefix: &str) -> String {
        let Ok(entries) = fs::read_dir(self.data.join("Log")) else {
            return String::new();
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
            .map(|entry| entry.path())
            .collect();
        files.sort();
        files.iter().filter_map(|file| fs::read_to_string(file).ok()).collect()
    }

    /// The Service log: the service's lines and those of the login start.
    pub fn service_log(&self) -> String {
        self.log("Service.")
    }

    /// Waits until the Service log holds `needle`.
    pub fn wait_service_log(&self, needle: &str, seconds: u64) -> Result<(), String> {
        wait_seen(&format!("'{needle}' in the Service log"), seconds, || {
            let log = self.service_log();
            if log.contains(needle) {
                Ok(())
            } else {
                Err(log.lines().last().unwrap_or("an empty log").to_owned())
            }
        })
    }

    /// Takes a screenshot of the main display as `name` in the evidence folder.
    pub fn screenshot(&self, name: &str) {
        let Some(folder) = &self.evidence else {
            println!("macos app: no screenshot {name}, no evidence folder");
            return;
        };
        if let Some(problem) = screenshot_problem("macos app", 1, &folder.join(name)) {
            println!("macos app: screenshot {name}: {problem}");
        }
    }

    /// Records a proof that did not hold, and says it at once.
    pub fn fail(&mut self, problem: impl Into<String>) {
        let problem = problem.into();
        println!("macos app: FAILED {}: {problem}", self.test);
        self.failures.push(problem);
    }

    /// [`AppUnderTest::fail`] with `problem` unless `holds`.
    pub fn check(&mut self, holds: bool, problem: impl FnOnce() -> String) {
        if !holds {
            self.fail(problem());
        }
    }

    /// The end of a test: every proof held, and the line the CI record looks for is printed.
    pub fn passed(&self) {
        assert!(
            self.failures.is_empty(),
            "{}: {} proofs did not hold: {:#?}",
            self.test,
            self.failures.len(),
            self.failures
        );
        println!("macos app: {} passed", self.test);
    }

    /// The path of Sucrose's LaunchAgent file in the user's folder.
    pub fn agent_file(&self) -> PathBuf {
        self.home
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{LAUNCH_AGENT_LABEL}.plist"))
    }

    fn remove_what_it_made(&self) {
        for label in [BUNDLED_AGENT_LABEL, LAUNCH_AGENT_LABEL] {
            let job = format!("gui/{}/{label}", sucrose_platform::current_uid());
            let (booted_out, said) = run_tool("/bin/launchctl", &["bootout", &job]);
            println!("macos app: launchctl bootout {label} succeeded={booted_out} {said}");
        }
        for path in [self.agent_file(), self.data.clone()] {
            let removed = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
            if let Err(error) = removed
                && error.kind() != std::io::ErrorKind::NotFound
            {
                println!("macos app: cannot remove {}: {error}", path.display());
            }
        }
    }
}

impl Drop for AppUnderTest {
    fn drop(&mut self) {
        if thread::panicking() || !self.failures.is_empty() {
            println!("macos app: processes at the end: {:?}", bundle_processes());
            for prefix in ["Service.", "Renderer-", "Portal."] {
                let log = self.log(prefix);
                let lines: Vec<&str> = log.lines().collect();
                let tail = lines[lines.len().saturating_sub(150)..].join("\n");
                println!("----- {}: the last lines of {prefix}* -----\n{tail}", self.test);
            }
        }
        self.end_all();
        if let Some(evidence) = &self.evidence
            && self.data.join("Log").is_dir()
        {
            // `cp`, not a copy that panics: this also runs while a failed test unwinds.
            let folder = evidence.join(self.test);
            let logs = self.data.join("Log");
            let copied = fs::create_dir_all(&folder).is_ok()
                && run_tool("/bin/cp", &["-R", &logs.to_string_lossy(), &folder.to_string_lossy()]).0;
            println!("macos app: logs kept={copied} in {}", folder.display());
        }
        self.remove_what_it_made();
    }
}

/// The lines of `source` until it ends or fails.
fn lines(source: impl Read) -> impl Iterator<Item = String> {
    BufReader::new(source).lines().map_while(Result::ok)
}

/// `id:x,y,w,h,scale`.
fn display(entry: &str) -> Option<FixtureDisplay> {
    let (id, numbers) = entry.split_once(':')?;
    let numbers: Vec<f64> = numbers.split(',').map(str::parse).collect::<Result<_, _>>().ok()?;
    let [x, y, w, h, scale] = <[f64; 5]>::try_from(numbers).ok()?;
    Some(FixtureDisplay {
        id: id.parse().ok()?,
        bounds: [x, y, w, h],
        scale,
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// The engine tests (06-37; macos_engines.rs): engine-neutral helpers that later plans use for the other engines.
// ---------------------------------------------------------------------------------------------------------------------

/// The flat colours of the needle pictures: top left, top right, bottom left and bottom right.
pub const QUADRANTS: [[u8; 3]; 4] = [[200, 50, 50], [50, 80, 190], [210, 180, 40], [150, 60, 170]];
/// The centre block of a needle page before what it waits for has arrived.
pub const WAITING: [u8; 3] = [128, 128, 128];
/// The centre block once everything it waits for has arrived.
pub const ARRIVED: [u8; 3] = [40, 180, 60];
/// The centre block when something it must refuse was granted.
pub const WRONG: [u8; 3] = [220, 0, 0];
/// How far each channel of a read colour may be from the wanted one, in sRGB.
pub const TOLERANCE: u8 = 24;

/// One point of a picture: where it is, as fractions of the display from its top left corner, and its colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub x: f64,
    pub y: f64,
    pub rgb: [u8; 3],
}

/// One point in each quadrant of a needle picture that fills a display, clear of the menu bar and the Dock, and the
/// centre block when `centre` says what colour it has.
pub fn quadrant_blocks(centre: Option<[u8; 3]>) -> Vec<Block> {
    let mut blocks: Vec<Block> = [(0.2, 0.25), (0.8, 0.25), (0.2, 0.7), (0.8, 0.7)]
        .into_iter()
        .zip(QUADRANTS)
        .map(|((x, y), rgb)| Block { x, y, rgb })
        .collect();
    if let Some(rgb) = centre {
        blocks.push(Block { x: 0.5, y: 0.5, rgb });
    }
    blocks
}

/// The picture at `path` in sRGB: `screencapture` writes the display's own colour space, whose numbers are not the
/// page's. The picture itself when `sips` cannot convert it, which is said.
fn in_srgb(path: &Path) -> PathBuf {
    let out = path.with_extension("srgb.png");
    let (converted, said) = run_tool(
        "/usr/bin/sips",
        &[
            "--matchTo",
            "/System/Library/ColorSync/Profiles/sRGB Profile.icc",
            &path.to_string_lossy(),
            "--out",
            &out.to_string_lossy(),
        ],
    );
    if converted && out.is_file() {
        out
    } else {
        println!("macos engines: sips could not convert {}: {said}", path.display());
        path.to_path_buf()
    }
}

/// Why the picture at `path`, which shows `display`, does not have the colours of `blocks` within `tolerance` in each
/// channel, or `None`. Prints what it read.
pub fn blocks_problem(path: &Path, display: &FixtureDisplay, blocks: &[Block], tolerance: u8) -> Option<String> {
    let wrong = match wrong_blocks(path, display, blocks, tolerance) {
        Ok(wrong) => wrong,
        Err(problem) => return Some(problem),
    };
    (!wrong.is_empty()).then(|| {
        format!(
            "CGDisplay{}: {} of {} colours differ: {wrong:?}",
            display.id,
            wrong.len(),
            blocks.len()
        )
    })
}

/// A point of a picture that has another colour than it should.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WrongBlock {
    /// The point and the colour it should have.
    pub block: Block,
    /// The colour it has, `None` outside the picture.
    pub found: Option<[u8; 3]>,
}

/// The points of `blocks` whose colour the picture at `path`, which shows `display`, does not have within `tolerance` in
/// each channel. Prints what it read; an error when the picture cannot be read.
pub fn wrong_blocks(
    path: &Path,
    display: &FixtureDisplay,
    blocks: &[Block],
    tolerance: u8,
) -> Result<Vec<WrongBlock>, String> {
    let id = display.id;
    let shot = image::open(in_srgb(path))
        .map_err(|error| format!("the picture of CGDisplay{id} cannot be read: {error}"))?
        .to_rgb8();
    let (width, height) = shot.dimensions();
    let mut wrong = Vec::new();
    let read: Vec<String> = blocks
        .iter()
        .map(|block| {
            let at = |fraction: f64, size: u32| (fraction * f64::from(size)) as u32;
            let pixel = shot.get_pixel_checked(at(block.x, width), at(block.y, height));
            let found = pixel.map(|pixel| pixel.0);
            let right = found.is_some_and(|found| {
                found
                    .iter()
                    .zip(block.rgb)
                    .all(|(got, want)| got.abs_diff(want) <= tolerance)
            });
            if !right {
                wrong.push(WrongBlock { block: *block, found });
            }
            let mark = if right { "" } else { " WRONG" };
            format!("({:.2},{:.2}) {found:?} wants {:?}{mark}", block.x, block.y, block.rgb)
        })
        .collect();
    println!(
        "macos engines: picture of CGDisplay{id}, {width}x{height} pixels, {} wrong of {}: {read:?}",
        wrong.len(),
        read.len()
    );
    Ok(wrong)
}

/// The step the capture `picture` of `display` shows, as its index in [`STEPS`], `None` when no one step fills it: five
/// points clear of the menu bar and the Dock, all of the same colour as [`step_of`] tells them apart. Prints what it read.
pub fn step_seen(picture: &Path, display: &FixtureDisplay) -> Option<usize> {
    const POINTS: [(f64, f64); 5] = [(0.25, 0.3), (0.75, 0.3), (0.5, 0.5), (0.25, 0.7), (0.75, 0.7)];
    let shot = match image::open(in_srgb(picture)) {
        Ok(shot) => shot.to_rgb8(),
        Err(error) => {
            println!(
                "macos engines: the picture of CGDisplay{} cannot be read: {error}",
                display.id
            );
            return None;
        }
    };
    let (width, height) = shot.dimensions();
    let at = |fraction: f64, size: u32| (fraction * f64::from(size)) as u32;
    let found: Vec<[u8; 3]> = POINTS
        .iter()
        .filter_map(|&(x, y)| shot.get_pixel_checked(at(x, width), at(y, height)).map(|pixel| pixel.0))
        .collect();
    let step = step_of(&found).filter(|_| found.len() == POINTS.len());
    println!("macos engines: CGDisplay{} shows step {step:?}: {found:?}", display.id);
    step
}

/// A Gif theme of the [`STEPS`], each shown as `frames` equal frames. More frames give the renderer more work without
/// changing what a person sees.
pub fn write_steps_gif_theme(library: &Path, name: &str, frames: u32) {
    use image::codecs::gif::{GifEncoder, Repeat};
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder.set_repeat(Repeat::Infinite).expect("a repeating GIF");
        let delay = image::Delay::from_numer_denom_ms(STEP_MS, frames);
        for [red, green, blue] in STEPS {
            let picture =
                image::RgbaImage::from_pixel(NEEDLE_WIDTH, NEEDLE_HEIGHT, image::Rgba([red, green, blue, 255]));
            for _ in 0..frames {
                encoder
                    .encode_frame(image::Frame::from_parts(picture.clone(), 0, 0, delay))
                    .expect("a GIF frame");
            }
        }
    }
    let folder = needle_theme(library, name, 0, "steps.gif");
    write_file(&folder.join("steps.gif"), &bytes);
}

/// Writes `SucroseInfo.json` of a theme into `<library>/<name>`, made if needed, and returns the folder.
pub fn needle_theme(library: &Path, name: &str, kind: u8, source: &str) -> PathBuf {
    let folder = library.join(name);
    fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("cannot create {}: {error}", folder.display()));
    let info = json!({
        "AppVersion": "26.6.19.0",
        "Version": "1.0.0.0",
        "Title": format!("Sucrose fixture: {name}"),
        "Thumbnail": "thumbnail.jpg",
        "Preview": "preview.gif",
        "Description": "A fixture theme of flat colour blocks for engine runs.",
        "Author": "Sucrose",
        "Contact": "https://example.com/needle",
        "Type": kind,
        "Source": source,
        "Tags": ["fixture"],
        "Arguments": null,
    });
    write_file(
        &folder.join("SucroseInfo.json"),
        &serde_json::to_vec_pretty(&info).expect("the theme info encodes"),
    );
    folder
}

fn write_file(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));
}

fn css(rgb: [u8; 3]) -> String {
    format!("rgb({},{},{})", rgb[0], rgb[1], rgb[2])
}

/// A page whose window is filled by the four quadrants, with the centre block over 40 % to 60 % of it, and `script`.
pub fn needle_page(title: &str, script: &str) -> String {
    let [top_left, top_right, bottom_left, bottom_right] = QUADRANTS.map(css);
    let waiting = css(WAITING);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title><style>\
         html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#000}}\
         div{{position:fixed;width:50%;height:50%}}\
         #c{{left:40%;top:40%;width:20%;height:20%;background:{waiting}}}\
         </style></head><body>\
         <div style=\"left:0;top:0;background:{top_left}\"></div>\
         <div style=\"left:50%;top:0;background:{top_right}\"></div>\
         <div style=\"left:0;top:50%;background:{bottom_left}\"></div>\
         <div style=\"left:50%;top:50%;background:{bottom_right}\"></div>\
         <div id=\"c\"></div><script>{script}</script></body></html>"
    )
}

/// A Web theme whose centre turns [`ARRIVED`] only when its property call arrived with the value of its
/// `SucroseProperties.json` and its `LoopMode` call with a looping wallpaper (`Engine.WallpaperLoop` true).
/// `window.needle` holds what arrived.
pub fn write_needle_web_theme(library: &Path, name: &str) {
    let folder = needle_theme(library, name, 2, "index.html");
    let script = format!(
        "var needle={{property:false,loop:false}};\
         function check(){{if(needle.property&&needle.loop){{document.getElementById('c').style.background='{}';}}}}\
         function SucrosePropertyListener(key,control){{if(key==='needle'&&control.value==='Sucrose'){{needle.property=true;check();}}}}\
         function SucroseLoopMode(value){{if(value==='True'){{needle.loop=true;check();}}}}",
        css(ARRIVED)
    );
    write_file(&folder.join("index.html"), needle_page(name, &script).as_bytes());
    let properties = json!({
        "PropertyListener": "SucrosePropertyListener('{0}', {1});",
        "PropertyList": { "needle": { "type": "textbox", "text": "Needle", "value": "Sucrose" } },
    });
    write_file(
        &folder.join("SucroseProperties.json"),
        &serde_json::to_vec_pretty(&properties).expect("the properties encode"),
    );
    let compatible = json!({ "LoopMode": "SucroseLoopMode('{0}');" });
    write_file(
        &folder.join("SucroseCompatible.json"),
        &serde_json::to_vec_pretty(&compatible).expect("the compatible calls encode"),
    );
}

/// The size of the needle images and clips; the display crops them to its shape, the quadrants stay where they are.
pub const NEEDLE_WIDTH: u32 = 640;
pub const NEEDLE_HEIGHT: u32 = 360;

/// Frame `number` of the needle images, RGBA: the four quadrants and, in the top left corner, a small square that changes
/// from frame to frame, so that the images are animations.
fn needle_frame(number: u8) -> image::RgbaImage {
    image::RgbaImage::from_fn(NEEDLE_WIDTH, NEEDLE_HEIGHT, |x, y| {
        let quadrant = usize::from(x >= NEEDLE_WIDTH / 2) + 2 * usize::from(y >= NEEDLE_HEIGHT / 2);
        let [red, green, blue] = if x < 8 && y < 8 {
            [number.wrapping_mul(64), 0, 0]
        } else {
            QUADRANTS[quadrant]
        };
        image::Rgba([red, green, blue, 255])
    })
}

/// The needle GIF: two frames of 100 ms that repeat.
pub fn needle_gif() -> Vec<u8> {
    use image::codecs::gif::{GifEncoder, Repeat};
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder.set_repeat(Repeat::Infinite).expect("a repeating GIF");
        let delay = image::Delay::from_numer_denom_ms(100, 1);
        for number in 0..2 {
            encoder
                .encode_frame(image::Frame::from_parts(needle_frame(number), 0, 0, delay))
                .expect("a GIF frame");
        }
    }
    bytes
}

/// A Gif theme of [`needle_gif`].
pub fn write_needle_gif_theme(library: &Path, name: &str) {
    let folder = needle_theme(library, name, 0, "needle.gif");
    write_file(&folder.join("needle.gif"), &needle_gif());
}

/// The needle picture sequence: an animated PNG of two frames of 100 ms that repeat, with stored (uncompressed) deflate
/// blocks, which need no compressor. The built-in GIF renderer plays it; CEF's GIF page does not.
pub fn needle_apng() -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0_u32, |mut crc, byte| {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(crc & 1));
            }
            crc
        })
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend(u32::try_from(data.len()).expect("a small chunk").to_be_bytes());
        let start = out.len();
        out.extend(kind);
        out.extend(data);
        let crc = crc32(&out[start..]);
        out.extend(crc.to_be_bytes());
    }
    /// The zlib stream of the frame's rows, each behind filter type 0, in stored blocks.
    fn stored(frame: &image::RgbaImage) -> Vec<u8> {
        let row = frame.width() as usize * 4;
        let mut raw = Vec::new();
        for line in frame.as_raw().chunks(row) {
            raw.push(0);
            raw.extend_from_slice(line);
        }
        let mut out = vec![0x78, 0x01];
        let blocks = raw.len().div_ceil(0xFFFF);
        for (index, block) in raw.chunks(0xFFFF).enumerate() {
            out.push(u8::from(index + 1 == blocks));
            let length = u16::try_from(block.len()).expect("a stored block");
            out.extend(length.to_le_bytes());
            out.extend((!length).to_le_bytes());
            out.extend_from_slice(block);
        }
        let (mut low, mut high) = (1_u32, 0_u32);
        for byte in &raw {
            low = (low + u32::from(*byte)) % 65_521;
            high = (high + low) % 65_521;
        }
        out.extend(((high << 16) | low).to_be_bytes());
        out
    }
    /// The frame control of the full picture: sequence number, size, no offset, 100 ms, no disposal, source blend.
    fn control(sequence: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for value in [sequence, NEEDLE_WIDTH, NEEDLE_HEIGHT, 0, 0] {
            out.extend(value.to_be_bytes());
        }
        out.extend(100_u16.to_be_bytes());
        out.extend(1000_u16.to_be_bytes());
        out.extend([0, 0]);
        out
    }
    let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
    let mut header = Vec::new();
    header.extend(NEEDLE_WIDTH.to_be_bytes());
    header.extend(NEEDLE_HEIGHT.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]);
    chunk(&mut out, b"fcTL", &control(0));
    chunk(&mut out, b"IDAT", &stored(&needle_frame(0)));
    chunk(&mut out, b"fcTL", &control(1));
    let mut second = 2_u32.to_be_bytes().to_vec();
    second.extend(stored(&needle_frame(1)));
    chunk(&mut out, b"fdAT", &second);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A Gif theme of [`needle_apng`].
pub fn write_needle_picture_sequence(library: &Path, name: &str) {
    let folder = needle_theme(library, name, 0, "needle.png");
    write_file(&folder.join("needle.png"), &needle_apng());
}

/// A Video theme of the WebM at `webm`, under its own name: CEF's build has no H.264.
pub fn write_needle_video_theme(library: &Path, name: &str, webm: &Path) {
    let folder = needle_theme(library, name, 3, "clip.webm");
    fs::copy(webm, folder.join("clip.webm")).unwrap_or_else(|error| panic!("cannot copy {}: {error}", webm.display()));
}

/// The pages, files and posts of a [`WebServer`].
#[derive(Default)]
struct Site {
    files: HashMap<String, (String, Arc<Vec<u8>>)>,
    posts: Vec<(String, Vec<u8>)>,
}

/// The script of the capture page of the engine and app tests (06-70, 06-72) and of its frames. `ask` gives the kinds of the tracks a request got, each with its
/// state, or the name of its error, and never a label or an id of a device.
pub const ASK_SCRIPT: &str = r#"
async function ask(view, constraints) {
  const media = view.navigator.mediaDevices;
  if (!media) { return 'no mediaDevices'; }
  try {
    const late = new Promise((_, failed) => setTimeout(() => failed(new Error('no answer')), 15000));
    const stream = await Promise.race([media.getUserMedia(constraints), late]);
    const tracks = stream.getTracks();
    const got = tracks.map((track) => track.kind + '-' + track.readyState).sort().join('+');
    tracks.forEach((track) => track.stop());
    return got;
  } catch (error) {
    return error.message === 'no answer' ? 'no answer' : error.name;
  }
}
"#;

/// The page of the capture tests, a Url theme: it counts on, asks for the devices one request after another and posts each
/// answer. Its query says what it does: `first` asks for nothing beyond the microphone and the camera, `visible` waits
/// until the page is shown (WebKit keeps the request of a covered page waiting) and `screen` asks for the screen too.
/// `OTHER` is the address of a frame of another origin, `ARRIVED` the colour of a page that runs.
pub const CAPTURE_SCRIPT: &str = r#"
function post(name, answer) { fetch('/post/' + name, { method: 'POST', body: answer }); }
let count = 0;
setInterval(() => post('count', String(++count)), 500);
function framed(address, allow) {
  return new Promise((done) => {
    const frame = document.createElement('iframe');
    if (allow) { frame.setAttribute('allow', allow); }
    const late = setTimeout(() => done('no answer'), 20000);
    addEventListener('message', function heard(event) {
      if (event.source !== frame.contentWindow) { return; }
      removeEventListener('message', heard);
      clearTimeout(late);
      done(String(event.data));
    });
    frame.src = address;
    document.body.appendChild(frame);
  });
}
function emptyFrame() {
  const frame = document.createElement('iframe');
  document.body.appendChild(frame);
  return frame.contentWindow;
}
async function askScreen(view) {
  try {
    const late = new Promise((_, failed) => setTimeout(() => failed(new Error('no answer')), 15000));
    const stream = await Promise.race([view.navigator.mediaDevices.getDisplayMedia({ video: true }), late]);
    stream.getTracks().forEach((track) => track.stop());
    return 'granted';
  } catch (error) {
    return error.message === 'no answer' ? 'no answer' : error.name;
  }
}
async function run() {
  const query = new URLSearchParams(location.search);
  while (query.has('visible') && document.visibilityState !== 'visible') {
    await new Promise((done) => setTimeout(done, 200));
  }
  const microphone = await ask(window, { audio: true });
  post('microphone', microphone);
  const camera = await ask(window, { video: true });
  post('camera', camera);
  const has = { audio: microphone === 'audio-live', video: camera === 'video-live' };
  if (!query.has('first') && (has.audio || has.video)) {
    post('both', await ask(window, has));
    const kinds = [has.audio ? { audio: true } : { video: true }, has.video ? { video: true } : { audio: true }];
    post('two', (await Promise.all(kinds.map((kind) => ask(window, kind)))).join(' '));
    const frame = '/frame?' + (has.audio ? 'audio&' : '') + (has.video ? 'video' : '');
    post('same', await framed(frame, null));
    post('other', await framed('OTHER' + frame, null));
    post('allowed', await framed('OTHER' + frame, 'microphone; camera'));
  }
  if (query.has('screen')) {
    const empty = emptyFrame();
    const devices = empty.navigator.mediaDevices;
    post('screen', [await askScreen(window), devices ? 'devices' : 'none', await askScreen(empty)].join(' '));
  }
  post('done', 'done');
}
document.getElementById('c').style.background = 'ARRIVED';
run();
"#;

/// Whether what WKWebView's page posts as `screen` says that the screen is closed: refused in the page, and in the empty
/// document of a new frame, which has media devices, refused by Sucrose's script or without the function (a TypeError).
/// WebKit's own function would answer a page without a click with an InvalidAccessError.
pub fn screen_closed(answer: &str) -> bool {
    [
        "NotAllowedError devices NotAllowedError",
        "NotAllowedError devices TypeError",
    ]
    .contains(&answer)
}

/// A loopback web server of the test process: it serves what [`WebServer::put`] gave it and keeps what a page posts to it.
/// Its pages and their posts share one origin, so no rule of Chromium about local networks applies to them. It serves
/// until the process ends.
pub struct WebServer {
    port: u16,
    site: Arc<Mutex<Site>>,
}

impl WebServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("the own address").port();
        let site = Arc::new(Mutex::new(Site::default()));
        let shared = Arc::clone(&site);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let site = Arc::clone(&shared);
                thread::spawn(move || {
                    if let Err(error) = serve(stream, &site) {
                        println!("macos engines: web server: {error}");
                    }
                });
            }
        });
        Self { port, site }
    }

    /// The address of `path`, which starts with `/`.
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    pub fn put(&self, path: &str, content_type: &str, bytes: Vec<u8>) {
        let mut site = self.site.lock().unwrap_or_else(PoisonError::into_inner);
        site.files
            .insert(path.to_owned(), (content_type.to_owned(), Arc::new(bytes)));
    }

    /// The body of the last post to `/post/<name>`, or `None` while there is none.
    pub fn latest_post(&self, name: &str) -> Option<Vec<u8>> {
        let site = self.site.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = format!("/post/{name}");
        site.posts.iter().rev().find_map(|(target, body)| {
            let path = target.split_once('?').map_or(target.as_str(), |(path, _)| path);
            (path == wanted).then(|| body.clone())
        })
    }

    /// The query and the body of the first post to `/post/<name>`, or `None` while there is none.
    pub fn posted(&self, name: &str) -> Option<(String, Vec<u8>)> {
        let site = self.site.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = format!("/post/{name}");
        site.posts.iter().find_map(|(target, body)| {
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            (path == wanted).then(|| (query.to_owned(), body.clone()))
        })
    }
}

/// The head of an HTTP message: its first line, its headers by lower case name, and what of the body came with them.
type Head = (String, HashMap<String, String>, Vec<u8>);

/// The head of an HTTP message read from `stream`.
fn read_head(stream: &mut TcpStream) -> Result<Head, String> {
    let mut bytes = Vec::new();
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
        let mut chunk = [0_u8; 4096];
        let read = stream.read(&mut chunk).map_err(|error| format!("read: {error}"))?;
        if read == 0 {
            return Err("the connection ended before the headers".to_owned());
        }
        bytes.extend_from_slice(&chunk[..read]);
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or_default().to_owned();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    Ok((first, headers, bytes[end + 4..].to_vec()))
}

/// The rest of a body of the length the `headers` name, after what came with them.
fn read_body(stream: &mut TcpStream, headers: &HashMap<String, String>, mut body: Vec<u8>) -> Result<Vec<u8>, String> {
    let length: usize = headers
        .get("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    while body.len() < length {
        let mut chunk = vec![0_u8; (length - body.len()).min(65_536)];
        let read = stream.read(&mut chunk).map_err(|error| format!("read: {error}"))?;
        if read == 0 {
            return Err("the connection ended before the body".to_owned());
        }
        body.extend_from_slice(&chunk[..read]);
    }
    Ok(body)
}

/// Answers the one request of `stream`. A media element asks for a part of a file, which is answered with that part.
fn serve(mut stream: TcpStream, site: &Mutex<Site>) -> Result<(), String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|error| error.to_string())?;
    // Chromium opens a connection ahead of a request it may never send.
    let Ok((first, headers, rest)) = read_head(&mut stream) else {
        return Ok(());
    };
    let mut words = first.split_whitespace();
    let (method, target) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let body = read_body(&mut stream, &headers, rest)?;
    let (status, content_type, content, extra) = if method == "POST" {
        let mut site = site.lock().unwrap_or_else(PoisonError::into_inner);
        site.posts.push((target.to_owned(), body));
        ("200 OK", "text/plain".to_owned(), Arc::new(Vec::new()), String::new())
    } else {
        let path = target.split_once('?').map_or(target, |(path, _)| path);
        let found = site
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .files
            .get(path)
            .cloned();
        match found {
            Some((content_type, content)) => {
                let range = headers
                    .get("range")
                    .and_then(|range| range.strip_prefix("bytes="))
                    .and_then(|range| range.split_once('-'))
                    .and_then(|(from, to)| {
                        let from: usize = from.parse().ok()?;
                        let last = content.len().checked_sub(1)?;
                        let to = to.parse::<usize>().ok().map_or(last, |to| to.min(last));
                        (from <= to).then_some((from, to))
                    });
                match range {
                    Some((from, to)) => (
                        "206 Partial Content",
                        content_type,
                        Arc::new(content[from..=to].to_vec()),
                        format!("Content-Range: bytes {from}-{to}/{}\r\n", content.len()),
                    ),
                    None => ("200 OK", content_type, content, String::new()),
                }
            }
            None => (
                "404 Not Found",
                "text/plain".to_owned(),
                Arc::new(Vec::new()),
                String::new(),
            ),
        }
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n{extra}\r\n",
        content.len()
    );
    let sent = stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(&content))
        .and_then(|()| stream.flush());
    // A media element drops a connection it needs no more.
    if let Err(error) = sent {
        println!("macos engines: web server: {target} not sent whole: {error}");
    }
    Ok(())
}

/// An EBML element at `at`: its id, where its data starts and how long it is (`None` when the length is unknown, as in a
/// live stream).
fn element(bytes: &[u8], at: usize) -> Option<(u32, usize, Option<usize>)> {
    let vint = |at: usize, limit: usize| -> Option<(usize, u64)> {
        let first = *bytes.get(at)?;
        let length = first.leading_zeros() as usize + 1;
        if length > limit {
            return None;
        }
        let value = bytes
            .get(at..at + length)?
            .iter()
            .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte));
        Some((length, value))
    };
    let (id_length, id) = vint(at, 4)?;
    let (size_length, size) = vint(at + id_length, 8)?;
    let mask = (1_u64 << (7 * size_length)) - 1;
    let size = size & mask;
    let size = (size != mask).then(|| usize::try_from(size).ok()).flatten();
    Some((u32::try_from(id).ok()?, at + id_length + size_length, size))
}

/// `webm` with a `Duration` of `ms` in its `Info` element. A recording that `MediaRecorder` wrote as a live stream carries
/// none, so a player says it lasts for ever until it has reached the end once. A recording that has one already (a
/// Chromium that finishes its file writes it) comes back unchanged.
pub fn with_duration(webm: &[u8], ms: f64) -> Result<Vec<u8>, String> {
    const HEADER: u32 = 0x1A45_DFA3;
    const SEGMENT: u32 = 0x1853_8067;
    const INFO: u32 = 0x1549_A966;
    const TIMECODE_SCALE: u32 = 0x002A_D7B1;
    const DURATION: u32 = 0x4489;
    let Some((HEADER, data, Some(size))) = element(webm, 0) else {
        return Err("no EBML header".to_owned());
    };
    let Some((SEGMENT, mut at, segment_size)) = element(webm, data + size) else {
        return Err("no Segment after the header".to_owned());
    };
    loop {
        let start = at;
        let (id, data, size) = element(webm, at).ok_or("no Info in the Segment")?;
        let size = size.ok_or("an element of unknown length before Info")?;
        let end = data
            .checked_add(size)
            .filter(|end| *end <= webm.len())
            .ok_or("a cut element")?;
        if id != INFO {
            at = end;
            continue;
        }
        let mut payload = Vec::new();
        let mut scale = 1_000_000_u64;
        let mut child = data;
        while child < end {
            let (id, data, size) = element(webm, child).ok_or("a broken Info")?;
            let next = size.and_then(|size| data.checked_add(size)).filter(|next| *next <= end);
            let next = next.ok_or("a broken element in Info")?;
            if id == TIMECODE_SCALE {
                scale = webm[data..next]
                    .iter()
                    .fold(0, |value, byte| (value << 8) | u64::from(*byte));
            }
            if id == DURATION {
                return Ok(webm.to_vec());
            }
            payload.extend_from_slice(&webm[child..next]);
            child = next;
        }
        // Adding bytes would also mean writing the Segment's length and every position in it anew.
        if segment_size.is_some() {
            return Err("a finished file without a length, which no recorder writes".to_owned());
        }
        if scale == 0 {
            return Err("a TimecodeScale of 0".to_owned());
        }
        payload.extend([0x44, 0x89, 0x88]);
        payload.extend((ms * 1_000_000.0 / scale as f64).to_be_bytes());
        let mut out = webm[..start].to_vec();
        out.extend(INFO.to_be_bytes());
        // The size as 8 bytes, the longest form, so that any length fits.
        let length = u64::try_from(payload.len()).map_err(|error| error.to_string())?;
        out.extend((length | (1 << 56)).to_be_bytes());
        out.extend(payload);
        out.extend_from_slice(&webm[end..]);
        return Ok(out);
    }
}

/// The developer port of a scratch service's renderers: free now, with the two after it for the renderers of two more
/// slots.
pub fn free_developer_port() -> u16 {
    for _ in 0..50 {
        let Ok(first) = TcpListener::bind("127.0.0.1:0") else {
            continue;
        };
        let Ok(port) = first.local_addr().map(|address| address.port()) else {
            continue;
        };
        let others = (1..3).all(|offset| {
            port.checked_add(offset)
                .is_some_and(|port| TcpListener::bind(("127.0.0.1", port)).is_ok())
        });
        if others {
            return port;
        }
    }
    panic!("no three free loopback ports in a row");
}

/// The targets behind the developer port `port`, as `/json` lists them.
pub fn page_targets(port: u16) -> Result<Vec<Value>, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|error| format!("port {port}: {error}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|error| error.to_string())?;
    write!(
        stream,
        "GET /json HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .map_err(|error| error.to_string())?;
    let (first, headers, rest) = read_head(&mut stream)?;
    if !first.contains(" 200 ") {
        return Err(format!("/json answered {first}"));
    }
    let body = read_body(&mut stream, &headers, rest)?;
    serde_json::from_slice(&body).map_err(|error| format!("/json: {error}"))
}

/// What `expression` gives in the first page whose address starts with `prefix` behind the developer port `port`: a
/// promise is awaited, and the call counts as a gesture of the user.
pub fn page_value_at(port: u16, prefix: &str, expression: &str) -> Result<Value, String> {
    evaluate(port, prefix, expression, true)
}

/// [`page_value`] without a gesture of the user, for a test that reads whether a page plays by itself: a gesture would let
/// it play from then on.
pub fn page_value_without_gesture(port: u16, expression: &str) -> Result<Value, String> {
    evaluate(port, "https://sucrose.wallpaper.engine/", expression, false)
}

fn evaluate(port: u16, prefix: &str, expression: &str, gesture: bool) -> Result<Value, String> {
    let targets = page_targets(port)?;
    let socket = targets
        .iter()
        .find(|target| target["url"].as_str().is_some_and(|url| url.starts_with(prefix)))
        .and_then(|target| target["webSocketDebuggerUrl"].as_str())
        .ok_or_else(|| {
            let urls: Vec<&str> = targets.iter().filter_map(|target| target["url"].as_str()).collect();
            format!("no page of {prefix} among {urls:?}")
        })?;
    let path = socket
        .strip_prefix("ws://")
        .and_then(|rest| rest.find('/').map(|at| &rest[at..]))
        .ok_or_else(|| format!("unreadable socket address {socket}"))?;
    let request = json!({
        "id": 1,
        "method": "Runtime.evaluate",
        "params": { "expression": expression, "returnByValue": true, "awaitPromise": true, "userGesture": gesture },
    });
    let answer = websocket_call(port, path, &request)?;
    if let Some(problem) = answer.get("error") {
        return Err(format!("the developer port refused the call: {problem}"));
    }
    if let Some(problem) = answer["result"].get("exceptionDetails") {
        return Err(format!("the page threw: {problem}"));
    }
    Ok(answer["result"]["result"]["value"].clone())
}

/// What `expression` gives in the wallpaper page (the one of Sucrose's own origin) behind the developer port `port`.
pub fn page_value(port: u16, expression: &str) -> Result<Value, String> {
    page_value_at(port, "https://sucrose.wallpaper.engine/", expression)
}

/// Sends `request` over a WebSocket to `path` of the developer port and returns the answer with the same id. No `Origin`
/// is sent, which Chromium would refuse.
fn websocket_call(port: u16, path: &str, request: &Value) -> Result<Value, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).map_err(|error| format!("port {port}: {error}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(45)))
        .map_err(|error| error.to_string())?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
    .map_err(|error| error.to_string())?;
    let (first, _, mut buffer) = read_head(&mut stream)?;
    if !first.contains(" 101 ") {
        return Err(format!("the socket was not opened: {first}"));
    }

    // One masked text frame.
    let payload = serde_json::to_vec(request).map_err(|error| error.to_string())?;
    let mask = [0x12_u8, 0x34, 0x56, 0x78];
    let mut frame = vec![0x81_u8];
    match payload.len() {
        length @ 0..=125 => frame.push(0x80 | length as u8),
        length @ 126..=0xFFFF => {
            frame.push(0x80 | 126);
            frame.extend((length as u16).to_be_bytes());
        }
        length => {
            frame.push(0x80 | 127);
            frame.extend((length as u64).to_be_bytes());
        }
    }
    frame.extend(mask);
    frame.extend(payload.iter().enumerate().map(|(at, byte)| byte ^ mask[at % 4]));
    stream.write_all(&frame).map_err(|error| error.to_string())?;

    // The server's frames are not masked; a long answer comes in parts.
    let mut message = Vec::new();
    loop {
        let mut take = |count: usize| -> Result<Vec<u8>, String> {
            while buffer.len() < count {
                let mut chunk = [0_u8; 65_536];
                let read = stream.read(&mut chunk).map_err(|error| format!("read: {error}"))?;
                if read == 0 {
                    return Err("the socket ended without an answer".to_owned());
                }
                buffer.extend_from_slice(&chunk[..read]);
            }
            Ok(buffer.drain(..count).collect())
        };
        let head = take(2)?;
        let (finished, opcode) = (head[0] & 0x80 != 0, head[0] & 0x0F);
        let number = |bytes: Vec<u8>| bytes.iter().fold(0_u64, |value, byte| (value << 8) | u64::from(*byte));
        let length = match head[1] & 0x7F {
            126 => number(take(2)?),
            127 => number(take(8)?),
            short => u64::from(short),
        };
        let data = take(usize::try_from(length).map_err(|error| error.to_string())?)?;
        match opcode {
            0 | 1 => message.extend(data),
            8 => return Err("the socket was closed without an answer".to_owned()),
            _ => continue,
        }
        if finished {
            let answer: Value = serde_json::from_slice(&message).map_err(|error| format!("the answer: {error}"))?;
            if answer["id"] == request["id"] {
                return Ok(answer);
            }
            message.clear();
        }
    }
}

/// Every process as (id, parent, the path of its program). Never empty: a test that looks for a program would read that as
/// "it does not run".
pub fn process_table() -> Vec<(u32, u32, String)> {
    let (_, listed) = run_tool("/bin/ps", &["-axww", "-o", "pid=,ppid=,comm="]);
    let table: Vec<(u32, u32, String)> = listed
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
            let (parent, program) = rest.trim_start().split_once(char::is_whitespace)?;
            Some((pid.parse().ok()?, parent.parse().ok()?, program.trim().to_owned()))
        })
        .collect();
    assert!(!table.is_empty(), "ps lists no process: {listed}");
    table
}

/// How long a renderer may take to end after its service stopped.
const RENDERER_END_LIMIT: f64 = 10.0;

/// The part of the log of one slot that its last renderer wrote: a slot keeps its log when its renderer is started again.
pub fn last_run(log: &str) -> &str {
    log.rfind("assignment received").map_or(log, |at| &log[at..])
}

/// What is wrong with how the last renderer of `log`, the log of one slot, ran and ended, or `None`. A browser that CEF was
/// shut down over ("did not close in time") has no line that it closed, and a renderer that crashed at its end no last
/// line. WKWebView's host loads a page again whose content process crashed, so only its log line shows such a crash.
pub fn end_problem(log: &str) -> Option<&'static str> {
    let run = last_run(log);
    let cef = run
        .lines()
        .any(|line| line.contains("engine started") && line.contains("engine=\"Cef\""));
    if cef && !run.contains("the CEF browser closed") {
        Some("CEF was shut down with its browser open")
    } else if run.contains("the web content process of the page ended") {
        Some("the web content process of the page ended and was started again")
    } else if !run.contains("the renderer stopped") {
        Some("the renderer did not come to its end")
    } else {
        None
    }
}

/// How many renderers crashed or were killed, by the service log `log`. The service starts a new one at once, so a crash
/// shows nowhere else.
pub fn crashes(log: &str) -> usize {
    log.lines()
        .filter(|line| line.contains("a renderer ended") && line.contains("class=Crashed("))
        .count()
}

/// Kills `service` and requires every renderer it started to end by itself and in order ([`end_problem`]). `killed` is
/// how many renderers the test killed: one more that ended so crashed.
pub fn stop_service(service: super::TestService, killed: usize) {
    let log = super::service_log(&service);
    let crashed = crashes(&log);
    assert_eq!(crashed, killed, "renderers that crashed or were killed: {log}");
    let spawned: Vec<u32> = log
        .lines()
        .filter(|line| line.contains("renderer spawned"))
        .filter_map(pid_of)
        .collect();
    let data = service.dir.clone();
    drop(service);
    for renderer in &spawned {
        if super::wait_until_gone(*renderer, RENDERER_END_LIMIT).is_none() && super::process_alive(*renderer) {
            super::kill_process(*renderer);
            panic!("renderer {renderer} still ran {RENDERER_END_LIMIT} s after its service stopped");
        }
    }
    let logs = super::renderer_logs_in(&data);
    assert!(
        spawned.is_empty() || !logs.is_empty(),
        "renderers {spawned:?} left no log in {}",
        data.display()
    );
    for (slot, log) in logs {
        if let Some(problem) = end_problem(&log) {
            panic!("slot {slot}: {problem}: {}", last_run(&log));
        }
    }
}

/// The file name of a program's path.
pub fn program_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The running processes of the programs `names` whose chain of parents reaches `renderer`, or whose responsible process
/// (asked of `fixture`) is `renderer`: CEF's helpers are children of their renderer, WebKit's processes are started by
/// launchd. Asked while the renderer lives.
pub fn helpers_of(fixture: &mut Fixture, renderer: u32, names: &[&str]) -> Vec<u32> {
    let table = process_table();
    let parents: HashMap<u32, u32> = table.iter().map(|(pid, parent, _)| (*pid, *parent)).collect();
    let descends = |mut pid: u32| {
        for _ in 0..64 {
            match parents.get(&pid) {
                Some(&parent) if parent == renderer => return true,
                Some(&parent) if parent > 1 => pid = parent,
                _ => return false,
            }
        }
        false
    };
    table
        .iter()
        .filter(|(_, _, program)| names.contains(&program_name(program)))
        .filter(|(pid, ..)| {
            descends(*pid) || fixture.send(&format!("responsible {pid}")) == format!("responsible {renderer}")
        })
        .map(|(pid, ..)| *pid)
        .collect()
}

/// The WebM of the needle quadrants, about 3 s long, that CEF itself records: written once a run into
/// `target/macos-video/vp9.webm`, with its length in it, and checked by CEF's own video element. CEF's official build has
/// no H.264.
pub fn webm_fixture() -> PathBuf {
    static FIXTURE: OnceLock<PathBuf> = OnceLock::new();
    FIXTURE
        .get_or_init(|| record_webm("macos-engines-webm", recorder_page(), "vp9.webm"))
        .clone()
}

/// The WebM twin of `steps.mp4`, for CEF: the [`STEPS`] once, 8 s, recorded by CEF itself as [`webm_fixture`] is, written
/// once a run into `target/macos-video/steps.webm`.
pub fn steps_webm() -> PathBuf {
    static FIXTURE: OnceLock<PathBuf> = OnceLock::new();
    FIXTURE
        .get_or_init(|| record_webm("macos-engines-steps-webm", step_recorder_page(), "steps.webm"))
        .clone()
}

/// `steps.mp4` of `MakeVideo.swift`: the [`STEPS`] over and over as an H.264 video of `STEPS_SECONDS` (readings.rs).
pub fn steps_video() -> PathBuf {
    made_video("steps.mp4")
}

/// `steps-3fps.mp4`: `steps.mp4` with `FEW_FRAMES_FPS` frames a second, for mpv (readings.rs says why).
pub fn steps_few_frames_video() -> PathBuf {
    made_video("steps-3fps.mp4")
}

/// `steps-once.mp4`: the [`STEPS`] once (`STEPS_ONCE_SECONDS`), for the test that lets a video play to its end.
pub fn steps_once_video() -> PathBuf {
    made_video("steps-once.mp4")
}

/// `steps-long.mp4`: the [`STEPS`] for `STEPS_LONG_SECONDS`, longer than a follower takes to log its second drift
/// summary, so that no end of the file lies in what is measured: libVLC stands at an end for up to 3 s (run
/// 51815984029), each of two players for its own length.
pub fn steps_long_video() -> PathBuf {
    made_video("steps-long.mp4")
}

/// The video `name` of `MakeVideo.swift` in `target/macos-video`.
fn made_video(name: &str) -> PathBuf {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/macos-video")
        .join(name);
    assert!(
        file.is_file(),
        "no step video at {}: run swiftc -swift-version 5 -O xtask/data/macos-fixtures/MakeVideo.swift -o <program>, \
         then <program> target/macos-video",
        file.display()
    );
    file
}

/// The page that records the quadrants for 3 s (see [`recording_page`]).
pub fn recorder_page() -> String {
    let draw = "const w = canvas.width / 2, h = canvas.height / 2;\n  \
         colours.forEach((colour, at) => { context.fillStyle = colour; \
         context.fillRect((at % 2) * w, Math.floor(at / 2) * h, w, h); });";
    recording_page(&QUADRANTS, draw, 3000)
}

/// How long the recorder page may take to post: up to 90 s for the first start of CEF on a runner (`PLAY_LIMIT` of
/// macos_engines.rs), then its longest recording, the [`STEPS`] once, and the one playback that measures its length.
const RECORDER_LIMIT: u64 = 90 + 2 * STEPS.len() as u64 * STEP_MS as u64 / 1000;

/// The page that records the [`STEPS`] once.
fn step_recorder_page() -> String {
    let draw = format!(
        "const step = started ? Math.floor((performance.now() - started) / {STEP_MS}) % colours.length : 0;\n  \
         context.fillStyle = colours[step]; context.fillRect(0, 0, canvas.width, canvas.height);"
    );
    recording_page(&STEPS, &draw, STEP_MS * STEPS.len() as u32)
}

/// The page that records: `draw` paints a frame on a canvas with `colours`, the page records `record_ms`, plays the
/// recording to its end once to learn its length, posts both, and then loads the finished file and posts what its video
/// element says.
fn recording_page(colours: &[[u8; 3]], draw: &str, record_ms: u32) -> String {
    let colours: Vec<String> = colours.iter().map(|rgb| format!("'{}'", css(*rgb))).collect();
    let script = r#"
const colours = [COLOURS], canvas = document.getElementById('canvas'), context = canvas.getContext('2d');
let frame = 0, started = 0;
function draw() {
  DRAW
  context.fillStyle = frame++ % 2 ? '#000' : '#222';
  context.fillRect(0, 0, 8, 8);
}
draw();
setInterval(draw, 33);
const post = (name, query, body) => fetch('/post/' + name + '?' + query, { method: 'POST', body });
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
function video(url) {
  const element = document.createElement('video');
  element.muted = true;
  element.preload = 'auto';
  element.src = url;
  return element;
}
(async () => {
  try {
    const recorder = new MediaRecorder(canvas.captureStream(30), { mimeType: 'video/webm;codecs=vp9' });
    const parts = [];
    recorder.ondataavailable = (event) => parts.push(event.data);
    const stopped = new Promise((done) => { recorder.onstop = done; });
    recorder.start();
    started = performance.now();
    await sleep(RECORD_MS);
    recorder.stop();
    await stopped;
    const blob = new Blob(parts, { type: 'video/webm' });
    const first = video(URL.createObjectURL(blob));
    await new Promise((done, failed) => {
      first.onended = done;
      first.onerror = () => failed(new Error('the recording does not play: ' + (first.error && first.error.message)));
      first.play().catch(failed);
    });
    await post('webm', 'ms=' + Math.round(first.duration * 1000), blob);
    while (!(await fetch('/clip.webm', { cache: 'no-store' })).ok) { await sleep(200); }
    const finished = video('/clip.webm?finished');
    await new Promise((done, failed) => {
      finished.onloadedmetadata = done;
      finished.onerror = () => failed(new Error('the finished file does not load: ' + (finished.error && finished.error.message)));
    });
    await post('duration', 's=' + finished.duration, '');
  } catch (error) {
    await post('error', '', String(error));
  }
})();
"#
    .replace("COLOURS", &colours.join(","))
    .replace("DRAW", draw)
    .replace("RECORD_MS", &record_ms.to_string());
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>needle recorder</title>\
         <style>html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#000}}\
         canvas{{display:block;width:100%;height:100%}}</style></head><body>\
         <canvas id=\"canvas\" width=\"{NEEDLE_WIDTH}\" height=\"{NEEDLE_HEIGHT}\"></canvas>\
         <script>{script}</script></body></html>"
    )
}

/// What the recorder page posted as `name` to `server`, waited for; its own error ends the wait.
fn recorded(server: &WebServer, name: &str, logs: impl Fn() -> String) -> (String, Vec<u8>) {
    wait_seen(&format!("the recorder's {name}"), RECORDER_LIMIT, || {
        if let Some((_, error)) = server.posted("error") {
            return Ok(Err(String::from_utf8_lossy(&error).into_owned()));
        }
        server.posted(name).map(Ok).ok_or_else(&logs)
    })
    .unwrap_or_else(|problem| panic!("{problem}"))
    .unwrap_or_else(|error| panic!("the recorder page failed: {error}"))
}

/// Takes the recording of [`recorder_page`] as it comes from `server`, writes it with its length to `out`, serves the
/// finished file as `/clip.webm` and checks what the page's video element says of it. `logs` explains a wait that ran out.
pub fn take_recording(server: &WebServer, out: &Path, logs: impl Fn() -> String) {
    let (query, webm) = recorded(server, "webm", &logs);
    let measured: f64 = query
        .strip_prefix("ms=")
        .and_then(|ms| ms.parse().ok())
        .filter(|ms: &f64| ms.is_finite() && *ms > 1000.0)
        .unwrap_or_else(|| panic!("the recorder measured no length: {query}"));
    assert!(
        webm.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        "the recording has no EBML header: {} bytes",
        webm.len()
    );
    let recorded_bytes = webm.len();
    let webm = with_duration(&webm, measured).unwrap_or_else(|error| panic!("the recording: {error}"));
    let added = webm.len() != recorded_bytes;
    let folder = out.parent().expect("the fixture lies in a folder");
    fs::create_dir_all(folder).unwrap_or_else(|error| panic!("cannot create {}: {error}", folder.display()));
    write_file(out, &webm);
    let bytes = webm.len();
    server.put("/clip.webm", "video/webm", webm);
    let (query, _) = recorded(server, "duration", &logs);
    let seconds: f64 = query
        .strip_prefix("s=")
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(f64::NAN);
    assert!(
        (seconds * 1000.0 - measured).abs() <= 100.0,
        "the finished file says it lasts {seconds} s, the recording lasted {measured} ms"
    );
    println!(
        "macos engines: webm fixture: {bytes} bytes, {measured} ms measured, {seconds} s in the file, length added={added}"
    );
}

/// Records a WebM fixture with a Url theme on CEF: `page` records, on a service named `name`, into
/// `target/macos-video/<file>`.
fn record_webm(name: &str, page: String, file: &str) -> PathBuf {
    let out = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/macos-video")
        .join(file);
    let server = WebServer::start();
    server.put("/record", "text/html", page.into_bytes());
    let _logs = LogsOnFailure {
        folder: PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("portal")
            .join(name)
            .join("Log"),
        who: "macos engines",
    };
    let service = super::TestService::start_logging(
        name,
        &json!({
            "Engine": { "Url": "CefSharpLive" },
            "Backgroundog": super::rules_resume_except(&[]),
        }),
        "info,sucrose=debug,sucrose_engine_cef=debug",
    );
    needle_theme(
        &service.dir.join("Library"),
        "needle-recorder",
        1,
        &server.url("/record"),
    );
    let (mut portal, _) = super::PortalClient::hello(&service, None);
    assert_eq!(super::use_theme(&mut portal, "needle-recorder"), UseOutcome::Applied);
    take_recording(&server, &out, || super::renderer_logs(&service));
    drop(portal);
    stop_service(service, 0);
    out
}

/// The programs of WebKit's processes.
pub const WEBKIT_PROGRAMS: [&str; 3] = [
    "com.apple.WebKit.WebContent",
    "com.apple.WebKit.GPU",
    "com.apple.WebKit.Networking",
];

/// How long the displays have to stay as they are to count as at rest: on a runner the main one takes another size about
/// 3 s after a virtual one came or went.
pub const DISPLAY_REST: Duration = Duration::from_secs(5);

/// The displays, the main one first: `screencapture -D` counts it as 1.
pub fn ordered(fixture: &mut Fixture) -> Vec<FixtureDisplay> {
    let mut displays = fixture.displays();
    displays.sort_by_key(|display| display.bounds[0] != 0.0 || display.bounds[1] != 0.0);
    displays
}

pub fn main_display(fixture: &mut Fixture) -> FixtureDisplay {
    ordered(fixture)[0]
}

/// Waits until there are `count` displays and they are at rest.
pub fn displays_rest(fixture: &mut Fixture, count: usize) -> Result<Vec<FixtureDisplay>, String> {
    let mut last = ordered(fixture);
    let mut since = Instant::now();
    wait_seen("displays at rest", 30, || {
        thread::sleep(Duration::from_millis(800));
        let now = ordered(fixture);
        if now != last {
            last = now;
            since = Instant::now();
        }
        if last.len() == count && since.elapsed() >= DISPLAY_REST {
            Ok(last.clone())
        } else {
            Err(format!("{last:?}"))
        }
    })
}

/// Adds a display of 1920 x 1080 points at `scale` and waits until the displays are at rest: a renderer started before that
/// would be given one size and moved to another. Returns the id of the new one.
pub fn add_display(fixture: &mut Fixture, scale: u32) -> u32 {
    let count = fixture.displays().len() + 1;
    let added = fixture.add_display(1920, 1080, scale);
    let displays = displays_rest(fixture, count).unwrap_or_else(|problem| panic!("{problem}"));
    println!("macos engines: displays with CGDisplay{added}: {displays:?}");
    added
}

/// Takes the added display away and waits until the displays are at rest again, so that the next test finds them so.
pub fn remove_display(fixture: &mut Fixture) {
    let count = fixture.displays().len().saturating_sub(1);
    fixture.expect("display remove", "display removed");
    if let Err(problem) = displays_rest(fixture, count) {
        println!("macos engines: after the display was removed: {problem}");
    }
}

/// The library of test code that lets libVLC draw on a hosted Mac (`xtask/data/macos-probe/RoundCSoftGl.c`): when the
/// accelerated pixel format is refused, it asks for Apple's software renderer. mpv's request, the one for a 3.2 core
/// context, stays refused, because mpv asks for that renderer itself. Built with `clang` into a folder of this process,
/// removed on drop, and inserted with `DYLD_INSERT_LIBRARIES` into a program the test starts itself.
pub struct SoftGl {
    folder: PathBuf,
}

impl SoftGl {
    pub fn build(name: &str) -> Self {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-soft-gl-{}", process::id()));
        fs::create_dir_all(&folder).expect("the scratch folder can be created");
        let library = Self { folder };
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/data/macos-probe/RoundCSoftGl.c");
        let (built, said) = run_tool(
            "/usr/bin/clang",
            &[
                "-dynamiclib",
                "-framework",
                "OpenGL",
                "-o",
                &library.path().to_string_lossy(),
                &source.to_string_lossy(),
            ],
        );
        assert!(built, "clang cannot build {}: {said}", source.display());
        library
    }

    pub fn path(&self) -> PathBuf {
        self.folder.join("soft-gl.dylib")
    }

    /// The variable that inserts the library.
    pub fn variable(&self) -> (String, PathBuf) {
        ("DYLD_INSERT_LIBRARIES".to_owned(), self.path())
    }
}

impl Drop for SoftGl {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.folder) {
            println!("macos engines: cannot remove {}: {error}", self.folder.display());
        }
    }
}

/// Which renderer drew, by the standard error in `file`: [`SoftGl`] says when it asked for the software one.
pub fn drawn_by(file: &Path) -> &'static str {
    let said = fs::read(file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
    let said = String::from_utf8_lossy(&said);
    let asked = said.lines().filter(|line| line.contains("soft-gl:")).count();
    println!("macos engines: the inserted library asked for the software renderer {asked} times");
    if asked > 0 {
        "Apple's software renderer, asked for by the library this test inserts"
    } else {
        "this Mac's accelerated renderer"
    }
}

/// The WebKit processes that run, by their process id: launchd starts them, so they are children of nobody that could be
/// asked.
pub fn webkit_processes() -> BTreeMap<u32, String> {
    process_table()
        .into_iter()
        .filter_map(|(pid, _, program)| {
            let name = program_name(&program);
            WEBKIT_PROGRAMS.contains(&name).then(|| (pid, name.to_owned()))
        })
        .collect()
}

/// The WebKit processes that run now and did not in `before`: those of the renderers started since.
pub fn new_webkit_processes(before: &BTreeMap<u32, String>) -> BTreeMap<u32, String> {
    let mut now = webkit_processes();
    now.retain(|pid, _| !before.contains_key(pid));
    now
}

/// Requires a WebContent process among `processes`: without one, what is said about them would say nothing.
pub fn require_web_content(processes: &BTreeMap<u32, String>) {
    assert!(
        processes.values().any(|name| name == WEBKIT_PROGRAMS[0]),
        "no WebContent process of the renderer was found: {processes:?}"
    );
}

/// A copy of the program folder below the test's scratch folder, removed on drop.
pub struct ProgramCopy(pub PathBuf);

impl ProgramCopy {
    /// [`ProgramCopy::new`] with CEF's framework renamed away: a service of this copy has no CEF.
    pub fn without_cef(name: &str) -> Self {
        let copy = Self::new(name);
        let framework = copy.frameworks().join("Chromium Embedded Framework.framework");
        fs::rename(&framework, copy.frameworks().join("renamed.framework")).expect("the framework can be renamed");
        copy
    }

    /// The program of the copy.
    pub fn program(&self) -> PathBuf {
        self.0.join("sucrose")
    }

    /// Copies the built program with the libmpv, CEF and libVLC folders beside it, cloning the files where the disk can.
    pub fn new(name: &str) -> Self {
        let built = Path::new(env!("CARGO_BIN_EXE_sucrose"));
        let folder =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("macos-engines-{name}-program-{}", process::id()));
        fs::create_dir_all(&folder).expect("the scratch folder can be created");
        let copy = Self(folder);
        for name in ["sucrose", "mpv", "cef", "vlc"] {
            let from = built.with_file_name(name);
            let (copied, said) = run_tool("/bin/cp", &["-Rc", &from.to_string_lossy(), &copy.0.to_string_lossy()]);
            assert!(copied, "cannot copy {}: {said}", from.display());
        }
        copy
    }

    /// The `Frameworks` folder of the copy's CEF bundle.
    pub fn frameworks(&self) -> PathBuf {
        self.0
            .join("cef")
            .join("Sucrose CEF.app")
            .join("Contents")
            .join("Frameworks")
    }
}

impl Drop for ProgramCopy {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            println!("macos engines: cannot remove {}: {error}", self.0.display());
        }
    }
}

/// Waits up to `seconds` until captures of the main display have shown `count` different steps.
pub fn sees_steps(display: &FixtureDisplay, count: usize, seconds: u64, path: &Path) {
    let since = Instant::now();
    let mut seen = Vec::new();
    wait_seen(&format!("{count} different steps"), seconds, || {
        if let Some(problem) = screenshot_problem("macos engines", 1, path) {
            return Err(problem);
        }
        if let Some(step) = step_seen(path, display)
            && !seen.contains(&step)
        {
            seen.push(step);
        }
        (seen.len() >= count)
            .then_some(())
            .ok_or_else(|| format!("steps {seen:?}"))
    })
    .unwrap_or_else(|problem| panic!("{problem}"));
    println!(
        "macos engines: steps {seen:?} seen within {} ms",
        since.elapsed().as_millis()
    );
}

/// The step the main display shows now; a picture without one, black among them, fails.
pub fn step_now(display: &FixtureDisplay, path: &Path, what: &str) -> usize {
    if let Some(problem) = screenshot_problem("macos engines", 1, path) {
        panic!("{problem}");
    }
    step_seen(path, display).unwrap_or_else(|| panic!("{what}: no step on the screen, see {}", path.display()))
}

/// [`super::TestService::start`] with [`SoftGl`] inserted into the service, whose renderers inherit it, and with the
/// service's standard error kept in its `Log` folder, where the library says when it asked for the software renderer.
pub fn start_with_soft_gl(name: &str, overrides: &Value) -> (SoftGl, super::TestService) {
    let library = SoftGl::build(name);
    let stderr = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("portal")
        .join(name)
        .join("Log")
        .join("stderr.txt");
    let extras = super::Extras {
        envs: vec![library.variable()],
        stderr: Some(stderr),
    };
    let program = Path::new(env!("CARGO_BIN_EXE_sucrose"));
    let service = super::TestService::start_program_with(program, name, overrides, "info", extras);
    (library, service)
}

/// The second display of a two-display service test: a virtual one where only one is there, taken away again when
/// dropped. While it is kept, [`super::monitors`] answers with the displays a new service listed.
pub struct SecondDisplay {
    fixture: Fixture,
    added: bool,
}

/// Makes sure two displays are there, or `None` where only one is and `SUCROSE_TEST_VIRTUAL_DISPLAY` does not allow a
/// virtual one.
pub fn second_display() -> Option<SecondDisplay> {
    let mut fixture = Fixture::start();
    let added = fixture.displays().len() < 2;
    if added {
        if !virtual_displays() {
            return None;
        }
        add_display(&mut fixture, 1);
    }
    // Made before the list is read, so that a failure there still takes the display away.
    let second = SecondDisplay { fixture, added };
    super::report_monitors(Some(monitors_of_a_service()));
    Some(second)
}

impl Drop for SecondDisplay {
    fn drop(&mut self) {
        super::report_monitors(None);
        // The fixture's end takes its display away too. A failed test leaves it at that: a second panic here would end the
        // whole test program.
        if self.added && !thread::panicking() {
            remove_display(&mut self.fixture);
        }
    }
}

/// The displays as a service that starts now lists them: its AppKit loop hears of a display that came, and this process
/// runs none.
fn monitors_of_a_service() -> Vec<MonitorInfo> {
    let service = super::TestService::start("two-displays-probe", &json!({}));
    let (_portal, welcome) = super::PortalClient::hello(&service, None);
    let PortalEvent::Welcome { runtime, .. } = welcome else {
        panic!("the first event is the Welcome: {welcome:?}");
    };
    let monitors: Vec<MonitorInfo> = runtime
        .displays
        .into_iter()
        .filter(|display| display.connected)
        .map(|display| {
            let [left, top, right, bottom] = display.rect;
            let rect = RectPx {
                left,
                top,
                right,
                bottom,
            };
            MonitorInfo {
                device_path: (display.monitor_id != display.device_name).then_some(display.monitor_id),
                id: display.device_name,
                edid: None,
                friendly: None,
                rect,
                work: rect,
                dpi: 96,
                primary: display.primary,
            }
        })
        .collect();
    println!("macos engines: the service lists the displays {monitors:?}");
    assert!(monitors.len() >= 2, "a service lists two displays: {monitors:?}");
    monitors
}

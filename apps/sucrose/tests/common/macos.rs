//! What the macOS tests of this package share (06-08, 06-13, 06-25): the waits and readers of the logs, one screenshot
//! of a display, the driver of `macos_fixture`, the helper that makes a second display, another application's fullscreen
//! windows and the lock notifications, and [`AppUnderTest`], the installed `Sucrose.app` on a CI runner's own home
//! folder.

// What the helpers see is printed for the CI log. Every test target of the package that includes `common` compiles them,
// not only the two macOS tests that call them.
#![allow(clippy::print_stdout)]

use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{self, Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use sucrose_ipc::{
    connect,
    portal::{Launch, LaunchReply, PORTAL_PROTOCOL_VERSION, PortalEvent, PortalRequest},
    protocol::ToService,
    service_endpoint_for,
};
use sucrose_platform::autostart::{BUNDLED_AGENT_LABEL, LAUNCH_AGENT_LABEL};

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

/// Prints every log of the service and its renderers when the test fails, so that one CI run explains itself. It has to
/// be dropped after the service was stopped: declared before it as a local, or after it as a field.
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
fn fixture_program() -> PathBuf {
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

    /// Waits until no process of the bundle runs, so that the next open starts the app and nothing races it.
    pub fn wait_all_gone(&self, seconds: u64) -> Result<(), String> {
        wait_seen("end of every Sucrose process", seconds, || {
            let running = bundle_processes();
            if running.is_empty() {
                Ok(())
            } else {
                Err(format!("{running:?}"))
            }
        })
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

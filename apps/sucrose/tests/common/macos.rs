//! What the macOS tests of this package share (06-08, 06-13): the waits and readers of the logs, one screenshot of a
//! display, and the driver of `macos_fixture`, the helper that makes a second display, another application's fullscreen
//! windows and the lock notifications.

// What the helpers see is printed for the CI log. Every test target of the package that includes `common` compiles them,
// not only the two macOS tests that call them.
#![allow(clippy::print_stdout)]

use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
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

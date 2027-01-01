//! Starts the real `sucrose` binary on a prepared scratch folder and talks to it as a Portal would.
//!
//! The scratch folder lives under the target directory, never in the user's data: its settings select nothing and hide
//! the tray, so the service plays no wallpaper and shows no icon.
//!
//! The tests run on Windows and macOS ([`service_runs`]). One that needs something macOS does not have yet says so with
//! [`needs`] and returns there, saying why. An engine whose files are missing on macOS fails the test instead.

// Every test file of this package includes this module and uses a part of it.
#![allow(dead_code)]

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    fmt, fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex, PoisonError,
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use sucrose_core::settings::EngineType;
use sucrose_ipc::{
    Connection,
    blob::{Outcome, Reassembler},
    connect,
    portal::{
        EngineReportView, EngineState, LaunchReply, PORTAL_PROTOCOL_VERSION, PortalEvent, PortalPage, PortalRequest,
        PropertiesView, UseOutcome,
    },
    protocol::ToService,
    service_endpoint_for,
};
use sucrose_platform::MonitorInfo;

/// The waits, screenshots and fixture driver of the macOS tests.
#[cfg(target_os = "macos")]
pub mod macos;
/// How the macOS engine tests judge what they read from pictures and logs.
pub mod readings;

/// How long the service gets to open its endpoint. Wide: a hosted macOS runner, an Intel one above all, starts several
/// services at once and loads AppKit for each.
const START_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a test waits for the service to end once nothing needs it.
///
/// The exit itself has no designed delay: the exit rule (D-13) runs on the event that ends the Portal's connection, and with nothing
/// playing the shutdown has no renderer to wait for, so this bound only absorbs a loaded machine. The earlier 3 s bound failed on CI's
/// Windows i686 leg (run 50091136604) and under a parallel local build (04-05). Measured in quick 261217-quu with a CPU load on every
/// logical processor, the service ended 0.007 s to 0.121 s (median 0.018 s) after "the portal disconnected" in its log. A passing run
/// returns as soon as the process has ended (`exits_within` polls every 50 ms), so the bound costs time only when the service fails
/// to exit.
///
/// 10 s is also shorter than the 20 s after which a closing service gives up on a startup request that hangs
/// (`STARTUP_EXIT_WAIT_MS` in service.rs) and exits anyway, so such a hang fails the test. Only macOS waits longer, because a
/// hosted runner runs several services at once; there the service log is what shows that hang ("the startup request did not end
/// in time").
pub const EXIT_TIMEOUT: Duration = Duration::from_secs(if cfg!(target_os = "macos") { 30 } else { 10 });

/// A wait in seconds as it was set on a Windows machine, and the wider one of a hosted Mac: three or four cores that draw
/// in software, several services of one test after the other, and engines that are read from disk on their first start.
pub const fn os_secs(windows: u64, macos: u64) -> u64 {
    if cfg!(target_os = "macos") { macos } else { windows }
}

/// How long a test waits for the next event of the service.
pub const EVENT_TIMEOUT: Duration = Duration::from_secs(20);

/// How long a test waits for the answer to a request while it skips the other events. A test whose answer takes real work
/// (a create, an import, an engine start) has a longer limit of its own.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

/// Whether these tests can run the whole service on this OS: Windows and macOS. The Linux loop is a stub. A test that
/// cannot run says so and returns instead of failing there.
#[allow(clippy::print_stderr)]
pub fn service_runs(test: &str) -> bool {
    if !sucrose_platform::current().capabilities().desktop_wallpaper {
        eprintln!("{test}: skipped, this OS has no desktop wallpaper support yet");
        return false;
    }
    cfg!(any(windows, target_os = "macos"))
}

/// What the OS web view (the engine `WebViewLive`) calls itself in a renderer's log: WebView2 on Windows, WKWebView on
/// macOS (06-CONTEXT D-21).
pub const OS_WEB_VIEW_ENGINE: &str = if cfg!(target_os = "macos") {
    "WebKit"
} else {
    "WebView2"
};

/// The line of a renderer's log that says its OS web view closed: WebView2 says so itself, a WKWebView goes with its
/// renderer's own last line.
pub const OS_WEB_VIEW_CLOSED: &str = if cfg!(target_os = "macos") {
    "the renderer stopped"
} else {
    "webview2 closed"
};

/// What the sound of a service's processes (its renderers and their web engine processes) reads over a window, without
/// changing anything (sound is measured, never judged by ear).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeAudio {
    /// The most audio sessions one reading found; on macOS the processes of the service that Core Audio knows.
    pub sessions: usize,
    /// The lowest session volume of any reading, 1.0 when no session was read; always 1.0 on macOS, which has none.
    pub min_level: f32,
    /// The highest peak of any session stream in any reading; on macOS of the processes' own mix.
    pub max_peak: f32,
    /// Whether any reading found a muted session; never on macOS.
    pub muted: bool,
}

/// Reads the audio sessions of the process tree of `service` every 100 ms for `window`.
#[cfg(not(target_os = "macos"))]
pub fn read_tree_audio(service: &TestService, window: Duration) -> TreeAudio {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut system = System::new().expect("the process list can be read");
    let mut audio = TreeAudio {
        sessions: 0,
        min_level: 1.0,
        max_peak: 0.0,
        muted: false,
    };
    let until = Instant::now() + window;
    loop {
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        let pairs: Vec<(u32, u32)> = system
            .processes()
            .values()
            .map(|process| (process.pid().as_u32(), process.parent().map_or(0, Pid::as_u32)))
            .collect();
        let tree = sucrose_platform::audio::descendants(service.pid(), &pairs);
        let sessions = sucrose_platform::audio_session_levels(&tree).expect("the audio sessions can be read");
        audio.sessions = audio.sessions.max(sessions.len());
        for session in &sessions {
            audio.min_level = audio.min_level.min(session.level);
            audio.max_peak = audio.max_peak.max(session.peak);
            audio.muted |= session.muted;
        }
        if Instant::now() >= until {
            return audio;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Listens for `window` to the processes the silent rule counts as the own sound of `service`
/// (`sucrose_platform::own_sound_processes`: its process tree and WebKit's processes), through a tap of those alone. macOS
/// has no volume per process, so there is no level and no mute to read. Without the permission row for the sound of the
/// Mac the tap reads zeros.
///
/// A helper process of an engine can end between the list and the tap of it, and a busy Core Audio refuses a tap now and
/// then, so a tap that cannot be built is tried three times, each with a new list.
#[cfg(target_os = "macos")]
pub fn read_tree_audio(service: &TestService, window: Duration) -> TreeAudio {
    let mut tries = 0;
    let sound = loop {
        tries += 1;
        let processes = sucrose_platform::own_sound_processes(service.pid());
        match sucrose_sysinfo::process_sound(&processes, window) {
            Ok(sound) => break sound,
            Err(error) => {
                say(format_args!("the tap of the service's processes, try {tries}: {error}"));
                assert!(tries < 3, "the tap of the service's processes cannot be built: {error}");
                thread::sleep(Duration::from_millis(300));
            }
        }
    };
    TreeAudio {
        sessions: sound.processes,
        min_level: 1.0,
        max_peak: sound.peak,
        muted: false,
    }
}

/// The peak a quiet tone has to reach before a reading of it counts (the fixtures play at a gain of about 0.02).
pub const TONE_PEAK: f32 = 0.003;

/// Waits up to 30 s (90 s on macOS, where an engine's first start reads it from disk and draws in software) for the tone
/// to be heard from the processes of `service`, then reads two seconds of it.
pub fn read_tone(service: &TestService) -> TreeAudio {
    let deadline = Instant::now() + Duration::from_secs(os_secs(30, 90));
    while read_tree_audio(service, Duration::from_millis(500)).max_peak < TONE_PEAK {
        assert!(
            Instant::now() < deadline,
            "the tone is never heard in the process tree of the service"
        );
    }
    read_tree_audio(service, Duration::from_secs(2))
}

/// Gives a lower volume that a renderer has logged the time to reach the sound, before a test reads the peak it asserts.
/// The line is written when the level is handed to the page, not when the page has applied it. Windows gets half a second.
/// A hosted Mac, whose engines draw in software, is listened to until the peak is at `most` or below, for 15 s at most: one
/// buffer of the old level would be the peak of the whole reading that follows.
pub fn wait_for_quieter(service: &TestService, most: f32) {
    if !cfg!(target_os = "macos") {
        thread::sleep(Duration::from_millis(500));
        return;
    }
    let begun = Instant::now();
    let mut heard = Vec::new();
    while begun.elapsed() < Duration::from_secs(15) {
        let at = begun.elapsed().as_secs_f32();
        let peak = read_tree_audio(service, Duration::from_millis(500)).max_peak;
        // Silence is an answer only where silence is asked for.
        if peak <= most && (peak > 0.0 || most == 0.0) {
            return;
        }
        heard.push(format!("{at:.1} s {peak:.4} ({})", outputs_running(service)));
    }
    say(format_args!(
        "macos audio: never at {most:.4} or below and heard, peaks (own processes whose output runs): {}",
        heard.join(", ")
    ));
}

/// How many of the processes that play for `service` have a running output, of those Core Audio lists. It tells a page that
/// stopped playing (none runs) from one that plays zeros.
#[cfg(target_os = "macos")]
fn outputs_running(service: &TestService) -> String {
    let own = sucrose_platform::own_sound_processes(service.pid());
    match sucrose_platform::sounds() {
        Ok(mut sounds) => {
            sounds.retain(|sound| own.contains(&sound.process));
            let running = sounds.iter().filter(|sound| sound.running).count();
            format!("{running} of {}", sounds.len())
        }
        Err(error) => error.to_string(),
    }
}

/// Only a Mac is asked.
#[cfg(not(target_os = "macos"))]
fn outputs_running(_service: &TestService) -> String {
    String::new()
}

/// What a service test needs that not every OS of [`service_runs`] has. Windows has all of it.
#[derive(Debug, Clone, Copy)]
pub enum Need {
    /// Something no other OS gets, with what it is.
    Windows(&'static str),
    /// The CEF web engine, which macOS has once `cargo xtask fetch-engines` placed it.
    Cef,
    /// The OS web view: WebView2, and WKWebView on macOS, which is part of the system.
    OsWebView,
    /// The libVLC video engine, which macOS has once `cargo xtask fetch-engines` placed it (06-CONTEXT D-54).
    Vlc,
    /// libmpv beside the program, which macOS has once `cargo xtask fetch-engines` placed it.
    Libmpv,
}

/// Whether this OS has `need`. On macOS a test that cannot run there says why and returns. An engine whose files are missing there fails the test instead, so that
/// no engine test is skipped unnoticed.
pub fn needs(test: &str, need: Need) -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    let program = Path::new(env!("CARGO_BIN_EXE_sucrose"));
    let folder = program.parent().expect("the program is in a folder");
    // Each engine by the loader's own search from the program's folder, which the service asks too.
    let placed = |found: bool, name: &str, fetch: &str| {
        assert!(
            found,
            "{test}: {name} is not beside the program in {}: run `{fetch}`",
            folder.display()
        );
        true
    };
    match need {
        Need::Libmpv => {
            let found = sucrose_engine_mpv::loader::locate(folder, None).is_some();
            placed(found, "libmpv", "cargo xtask fetch-engines --engine libmpv")
        }
        Need::Cef => {
            let found = sucrose_engine_cef::loader::locate(folder, &sucrose_engine_cef::loader::present).is_some();
            placed(found, "CEF", "cargo xtask fetch-engines --engine cef")
        }
        Need::Vlc => {
            let found = sucrose_engine_vlc::loader::locate(folder, None).is_some();
            placed(found, "libVLC", "cargo xtask fetch-engines --engine libvlc")
        }
        Need::OsWebView => true,
        Need::Windows(reason) => {
            say(format_args!("{test}: skipped on macOS, Windows only: {reason}"));
            false
        }
    }
}

/// Says on stderr that a test returned early and why, so a skipped run is visible in the output.
pub fn skipped(test: &str, why: &str) {
    say(format_args!("{test}: skipped, {why}"));
}

/// One line on stderr. On macOS it goes to the handle itself: the test harness keeps what a passing test prints with
/// `eprintln!` to itself, the Test step of CI runs without `--nocapture`, and a skip has to show in its log.
#[allow(clippy::print_stderr)]
fn say(line: std::fmt::Arguments<'_>) {
    if cfg!(target_os = "macos") {
        // A closed stderr loses the line and nothing else.
        let _ = writeln!(std::io::stderr(), "{line}");
    } else {
        eprintln!("{line}");
    }
}

/// A running service on its own data folder; killed when dropped. The folder stays, for a look at its logs after a failure,
/// until the next start on the same name. When its test fails it prints the end of its log.
pub struct TestService {
    /// The data folder the service runs on.
    pub dir: PathBuf,
    child: Child,
    /// The program that was started, kept for a restart.
    program: PathBuf,
    /// The `SUCROSE_LOG` filter the service was started with, kept for a restart; `None` keeps the default (info).
    log_filter: Option<String>,
    /// What else it was started with, kept for a restart.
    extras: Extras,
}

/// What a test starts a service with besides its settings and its log filter; its renderers inherit both.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// Variables of the service's environment.
    pub envs: Vec<(String, PathBuf)>,
    /// The file standard error is appended to instead of being dropped.
    pub stderr: Option<PathBuf>,
}

impl TestService {
    /// Prepares `<target tmp>/portal/<name>` with a `Setting/Sucrose.json` (nothing selected, tray hidden, an empty
    /// library, one theme on every monitor) merged with `overrides` section by section, starts the service on it and
    /// waits for its endpoint. Per display would play on one monitor only (D-03), and these tests exercise the
    /// renderer of every connected monitor.
    pub fn start(name: &str, overrides: &Value) -> Self {
        Self::start_filtered(name, overrides, None)
    }

    /// [`TestService::start`] with the log filter `filter` (the `SUCROSE_LOG` syntax), for a test that reads a line the
    /// default level does not write.
    pub fn start_logging(name: &str, overrides: &Value, filter: &str) -> Self {
        Self::start_filtered(name, overrides, Some(filter.to_owned()))
    }

    /// [`TestService::start`] on the data folder `dir` instead of one under the target tmp folder (the measurement drivers of
    /// Round C keep theirs under `target/measure-drivers`).
    pub fn start_at(dir: PathBuf, overrides: &Value) -> Self {
        Self::start_in(
            Path::new(env!("CARGO_BIN_EXE_sucrose")),
            dir,
            overrides,
            None,
            Extras::default(),
        )
    }

    /// [`TestService::start_logging`] with another `program` than the built one: a copy of the program folder that a test
    /// changed.
    pub fn start_program(program: &Path, name: &str, overrides: &Value, filter: &str) -> Self {
        Self::start_program_with(program, name, overrides, filter, Extras::default())
    }

    /// [`TestService::start_program`] with `extras`.
    pub fn start_program_with(program: &Path, name: &str, overrides: &Value, filter: &str, extras: Extras) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("portal").join(name);
        Self::start_in(program, dir, overrides, Some(filter.to_owned()), extras)
    }

    fn start_filtered(name: &str, overrides: &Value, log_filter: Option<String>) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("portal").join(name);
        Self::start_in(
            Path::new(env!("CARGO_BIN_EXE_sucrose")),
            dir,
            overrides,
            log_filter,
            Extras::default(),
        )
    }

    fn start_in(program: &Path, dir: PathBuf, overrides: &Value, log_filter: Option<String>, extras: Extras) -> Self {
        #[cfg(target_os = "macos")]
        macos::desktop_in_front(&dir.file_name().unwrap_or_default().to_string_lossy());
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("the scratch folder of an earlier run can be removed");
        }
        let library = dir.join("Library");
        fs::create_dir_all(&library).expect("the scratch library can be created");
        fs::create_dir_all(dir.join("Setting")).expect("the scratch settings folder can be created");
        let settings = merged(
            json!({
                "Library": { "Location": library.to_string_lossy(), "Selected": "" },
                "General": { "AppVisible": false },
                "Engine": { "DisplayScreenType": "SameDuplicate" },
                // Hook::default() has Discord on, and the maintainer's own Discord runs on the machines that run these
                // tests: no scratch service may look for a Discord pipe (SVC-02). An override may turn it on, only on purpose.
                "Hook": { "DiscordConnect": false },
                // Update::default() has Auto on: no scratch service may check for updates by itself (SVC-03). An override may
                // turn it on, only on purpose.
                "Update": { "Auto": false },
            }),
            overrides,
        );
        fs::write(
            dir.join("Setting").join("Sucrose.json"),
            serde_json::to_vec_pretty(&settings).expect("the settings encode"),
        )
        .expect("the scratch settings can be written");

        Self::spawn_on(program.to_path_buf(), dir, log_filter, extras)
    }

    /// Starts the service on `<target tmp>/portal/<name>` with the settings of this machine's classic (C#) install, read
    /// only, written by [`write_migrated_settings`]: the update check, the data question (answered, both switches off) and
    /// Discord are off unless `overrides` turn one on on purpose. The service plays the Video theme they select, a real
    /// wallpaper on the desktop: only an ignored test that says so may use it.
    pub fn start_migrated(name: &str, overrides: &Value) -> Self {
        let legacy_root = sucrose_core::paths::legacy_data_dir().expect("this OS reports a config directory");
        Self::start_migrated_from(name, &legacy_root, overrides)
    }

    /// Starts the service on the classic settings of `legacy_root` as [`write_migrated_settings`] writes them. A test passes a
    /// fake classic folder; [`TestService::start_migrated`] passes the C# folder of this machine.
    pub fn start_migrated_from(name: &str, legacy_root: &Path, overrides: &Value) -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("portal").join(name);
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("the scratch folder of an earlier run can be removed");
        }
        fs::create_dir_all(&dir).expect("the scratch folder can be created");
        write_migrated_settings(&dir, legacy_root, overrides);
        let program = PathBuf::from(env!("CARGO_BIN_EXE_sucrose"));
        Self::spawn_on(program, dir, None, Extras::default())
    }

    /// The process id of the service, the root of the process tree a measurement reads (its renderers and their web
    /// engine processes).
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Stops this service and starts a new one on the same data folder, as a restart of Sucrose would.
    pub fn restart(self) -> Self {
        let program = self.program.clone();
        let dir = self.dir.clone();
        let log_filter = self.log_filter.clone();
        let extras = self.extras.clone();
        // Dropping kills the process and waits for it, so its endpoint is gone before the next one opens.
        drop(self);
        Self::spawn_on(program, dir, log_filter, extras)
    }

    fn spawn_on(program: PathBuf, dir: PathBuf, log_filter: Option<String>, extras: Extras) -> Self {
        // `--no-portal`: the start rule opens a Portal otherwise, and no test may open a window.
        let mut command = Command::new(&program);
        command.arg("--no-portal").env("SUCROSE_DATA_DIR", &dir);
        if let Some(filter) = &log_filter {
            command.env("SUCROSE_LOG", filter);
        }
        command.envs(extras.envs.iter().map(|(name, value)| (name, value)));
        let stderr = extras.stderr.as_deref().map_or_else(Stdio::null, |path| {
            let folder = path.parent().expect("the file lies in a folder");
            fs::create_dir_all(folder).expect("the folder of the standard error can be created");
            let file = fs::File::options().create(true).append(true).open(path);
            Stdio::from(file.expect("the file of the standard error can be opened"))
        });
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .expect("the sucrose binary starts");
        let mut service = Self {
            dir,
            child,
            program,
            log_filter,
            extras,
        };
        service.wait_for_endpoint();
        service
    }

    /// Whether the service process ends within `timeout`.
    pub fn exits_within(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.child.try_wait().expect("the child can be polled").is_some() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// The saved settings file as the service wrote it.
    pub fn settings_file(&self) -> Value {
        let bytes = fs::read(self.dir.join("Setting").join("Sucrose.json")).expect("the settings file can be read");
        serde_json::from_slice(&bytes).expect("the settings file is JSON")
    }

    fn wait_for_endpoint(&mut self) {
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            if let Ok(connection) = self.connect() {
                drop(connection);
                return;
            }
            let ended = self.child.try_wait().expect("the child can be polled");
            assert!(
                ended.is_none(),
                "the service exited before it opened its endpoint: {ended:?}"
            );
            assert!(
                Instant::now() < deadline,
                "the service did not open its endpoint within {START_TIMEOUT:?}"
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// A new connection to this service's endpoint.
    pub fn connect(&self) -> Result<Connection, sucrose_ipc::IpcError> {
        let endpoint = service_endpoint_for(Some(self.dir.as_os_str()))?;
        connect(&endpoint.name)
    }
}

impl Drop for TestService {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Every failure of a test ends here, the start that ran out of time and the answer that was not the expected one too.
        if thread::panicking() {
            print_log_end(self);
        }
    }
}

/// How many lines of its log a scratch service shows when its test fails.
const LOG_LINES_SHOWN: usize = 40;

/// Prints the end of the log of `service`, so that one failed run explains itself on any OS. On macOS rust.yml also keeps the
/// whole `Log` folder.
#[allow(clippy::print_stderr)]
fn print_log_end(service: &TestService) {
    let log = service_log(service);
    let lines: Vec<&str> = log.lines().collect();
    let shown = &lines[lines.len().saturating_sub(LOG_LINES_SHOWN)..];
    // Made first and written at once: with `--nocapture` the pieces of two tests would mix.
    let text = format!(
        "the last {} of {} lines of the service log in {}:\n{}\n",
        shown.len(),
        lines.len(),
        service.dir.display(),
        shown.join("\n")
    );
    eprint!("{text}");
}

/// Copies the fixture library of sucrose-core (every kind of theme, damaged ones included) into the scratch library of
/// `service`. Its video theme is not playable, so no test may Use it: a renderer must not flash on the desktop.
pub fn copy_fixture_library(service: &TestService) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("crates")
        .join("sucrose-core")
        .join("tests")
        .join("fixtures")
        .join("library");
    copy_tree(&from, &service.dir.join("Library"));
}

/// Copies the fixture Web theme `name` of `apps/sucrose/tests/fixtures/web-themes` into the scratch library of `service`.
pub fn copy_web_fixture(service: &TestService, name: &str) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("web-themes")
        .join(name);
    copy_tree(&from, &service.dir.join("Library").join(name));
}

/// Writes a GIF theme `name` into the scratch library of `service`: a `SucroseInfo.json` of Type 0 and the animation
/// fixture of sucrose-engine-gif as its Source.
pub fn write_gif_theme(service: &TestService, name: &str) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("crates")
        .join("sucrose-engine-gif")
        .join("tests")
        .join("fixtures")
        .join("anim.gif");
    let dir = service.dir.join("Library").join(name);
    fs::create_dir_all(&dir).expect("the theme folder can be created");
    fs::copy(&from, dir.join("animation.gif")).expect("the animation fixture can be copied");
    let info = json!({
        "AppVersion": "26.6.19.0",
        "Version": "1.0.0.0",
        "Title": format!("Sucrose fixture: {name}"),
        "Thumbnail": "thumbnail.jpg",
        "Preview": "preview.gif",
        "Description": "A fixture GIF theme for engine runs.",
        "Author": "Sucrose",
        "Contact": "https://example.com/gif",
        "Type": 0,
        "Source": "animation.gif",
        "Tags": ["fixture"],
        "Arguments": null,
    });
    fs::write(
        dir.join("SucroseInfo.json"),
        serde_json::to_vec_pretty(&info).expect("the theme info encodes"),
    )
    .expect("the theme info can be written");
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("the destination folder can be created");
    for entry in fs::read_dir(from).expect("the fixture folder can be read") {
        let entry = entry.expect("the fixture entry can be read");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("the fixture type is known").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("the fixture file can be copied");
        }
    }
}

/// Writes the classic settings of `legacy_root` as the service's own first start would migrate them into the data folder
/// `dir` (`migrate` plus `keep_legacy_library`), with the update check, the data question (answered, statistics and
/// reports off) and Discord off, so a scratch service never checks for updates, posts anything or looks for the maintainer's
/// Discord by itself (SVC-03, SVC-02, D-42). An override may turn a key back on, only on purpose.
///
/// The file is written before the start because the service decides the update check and the telemetry module from the
/// settings it opens at start, before any client connects. The service then logs `outcome=Loaded`, not `Migrated`, so a
/// test about the migration itself cannot use it (the unit tests of the service and of privacy cover that). It reads
/// `legacy_root` and never writes there.
pub fn write_migrated_settings(dir: &Path, legacy_root: &Path, overrides: &Value) {
    let mut migrated = sucrose_config::migrate::migrate(&legacy_root.join("Setting"), legacy_root);
    sucrose_config::migrate::keep_legacy_library(&mut migrated, legacy_root, dir);
    let bytes = migrated.to_bytes().expect("the migrated settings encode");
    let base: Value = serde_json::from_slice(&bytes).expect("the encoded settings are JSON");
    let quiet = json!({
        "General": { "ConsentAnswered": true, "TelemetryData": false, "ExceptionData": false },
        "Hook": { "DiscordConnect": false },
        "Update": { "Auto": false },
    });
    let settings = merged(merged(base, &quiet), overrides);
    fs::create_dir_all(dir.join("Setting")).expect("the scratch settings folder can be created");
    fs::write(
        dir.join("Setting").join("Sucrose.json"),
        serde_json::to_vec_pretty(&settings).expect("the settings encode"),
    )
    .expect("the scratch settings can be written");
}

/// `base` with every section of `overrides` merged in key by key.
fn merged(mut base: Value, overrides: &Value) -> Value {
    if let (Some(base), Some(overrides)) = (base.as_object_mut(), overrides.as_object()) {
        for (section, value) in overrides {
            match (base.get_mut(section).and_then(Value::as_object_mut), value.as_object()) {
                (Some(target), Some(keys)) => target.extend(keys.iter().map(|(k, v)| (k.clone(), v.clone()))),
                _ => {
                    base.insert(section.clone(), value.clone());
                }
            }
        }
    }
    base
}

/// How many of the events a Portal client got last are kept for a test that fails, and how much of the text of each.
const EVENTS_KEPT: usize = 10;
const EVENT_TEXT: usize = 200;

/// What a Portal client was sent, for a test that fails.
#[derive(Default)]
struct Seen {
    /// The last [`EVENTS_KEPT`] events with the seconds since the connection, without the Memory reports: one comes every
    /// second and would push out the others.
    last: VecDeque<(f64, String)>,
    memory_reports: usize,
}

impl Seen {
    fn note(&mut self, after: Duration, event: &PortalEvent) {
        if matches!(event, PortalEvent::Memory(_)) {
            self.memory_reports += 1;
            return;
        }
        if self.last.len() == EVENTS_KEPT {
            self.last.pop_front();
        }
        let text = format!("{event:?}").chars().take(EVENT_TEXT).collect();
        self.last.push_back((after.as_secs_f64(), text));
    }
}

impl fmt::Display for Seen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} Memory report(s), and last of the others:", self.memory_reports)?;
        for (after, text) in &self.last {
            write!(f, "\n  {after:.1} s: {text}")?;
        }
        Ok(())
    }
}

/// A Portal as the service sees it: one connection, its events read on a thread of its own. When its test fails it prints
/// the events it got last.
pub struct PortalClient {
    connection: Connection,
    /// Each event with the moment it arrived.
    events: Receiver<(Instant, PortalEvent)>,
    connected: Instant,
    seen: RefCell<Seen>,
}

impl PortalClient {
    /// Connects, says `PortalHello` as process `pid` and returns the client with the first event of the service.
    pub fn hello_as(service: &TestService, pid: u32, page: Option<PortalPage>) -> (Self, PortalEvent) {
        let client = Self::connect_with(
            service,
            &ToService::PortalHello {
                portal_protocol_version: PORTAL_PROTOCOL_VERSION,
                pid,
                page,
            },
        );
        let first = client.next_event().expect("the service answers a PortalHello");
        (client, first)
    }

    /// [`PortalClient::hello_as`] with this process's own pid.
    pub fn hello(service: &TestService, page: Option<PortalPage>) -> (Self, PortalEvent) {
        Self::hello_as(service, std::process::id(), page)
    }

    /// Says `PortalHello` as process `pid` on a connection that is already open (for a service this test did not
    /// start) and returns the client with the first event of the service.
    pub fn hello_on(mut connection: Connection, pid: u32) -> (Self, PortalEvent) {
        connection
            .send(&ToService::PortalHello {
                portal_protocol_version: PORTAL_PROTOCOL_VERSION,
                pid,
                page: None,
            })
            .expect("the PortalHello is sent");
        let client = Self::listen(connection);
        let first = client.next_event().expect("the service answers a PortalHello");
        (client, first)
    }

    /// Connects and sends `first` as the first message, whatever it is.
    pub fn connect_with(service: &TestService, first: &ToService) -> Self {
        let mut connection = service.connect().expect("the service accepts a connection");
        connection.send(first).expect("the first message is sent");
        Self::listen(connection)
    }

    /// Connects and sends a frame whose payload is no message at all.
    pub fn connect_with_garbage(service: &TestService) -> Self {
        let mut connection = service.connect().expect("the service accepts a connection");
        connection.send(&vec![0xFF_u8; 64]).expect("the garbage frame is sent");
        Self::listen(connection)
    }

    fn listen(connection: Connection) -> Self {
        let connected = Instant::now();
        let mut reader = connection.try_clone().expect("the connection can be cloned");
        let (sender, events) = mpsc::channel();
        thread::spawn(move || {
            while let Ok(event) = reader.recv::<PortalEvent>() {
                if sender.send((Instant::now(), event)).is_err() {
                    break;
                }
            }
        });
        Self {
            connection,
            events,
            connected,
            seen: RefCell::default(),
        }
    }

    /// The next event, or `None` when none arrives within [`EVENT_TIMEOUT`], however many are skipped meanwhile, or the
    /// connection ended. The engine report and the cycling view the service sends after the Welcome and the Memory report it
    /// sends about once a second while a Portal is connected are skipped, so a test sees the events its own requests lead to;
    /// [`PortalClient::wait_for`] sees every event.
    ///
    /// On macOS the startup state is skipped too. There the service puts its start entry right and reads it at every start,
    /// and tells the Portal that is registered when the answer comes, which is the client of a test that says hello right
    /// after the start. No other OS reads the entry unasked, so there a Startup nobody asked for still reaches the test.
    /// So is [`PortalEvent::Permissions`]: on macOS the service tells every Portal what is not allowed after its Welcome
    /// and at each change, and no other OS sends it.
    pub fn next_event(&self) -> Option<PortalEvent> {
        let deadline = Instant::now() + EVENT_TIMEOUT;
        loop {
            match self.next_event_before(deadline)? {
                PortalEvent::Engines(_) | PortalEvent::Memory(_) | PortalEvent::Cycling(_) => {}
                PortalEvent::Startup(_) | PortalEvent::Permissions(_) if cfg!(target_os = "macos") => {}
                event => return Some(event),
            }
        }
    }

    /// The next event of any kind, or `None` when none arrives until `deadline` or the connection ended. A loop over it has
    /// one limit for the whole wait: a Portal gets a Memory report every second, so a loop that only bounds each read never
    /// ends while the service lives.
    pub fn next_event_before(&self, deadline: Instant) -> Option<PortalEvent> {
        let (at, event) = self
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()?;
        self.seen.borrow_mut().note(at - self.connected, &event);
        Some(event)
    }

    /// Hands every event of the service, of any kind, to `pick` until it returns something, and returns that. Fails with
    /// `what` it waited for when that takes longer than `limit` in all or the connection ends; the events it got last follow
    /// when the client is dropped.
    #[track_caller]
    pub fn wait_for<T>(&self, what: &str, limit: Duration, mut pick: impl FnMut(PortalEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + limit;
        while let Some(event) = self.next_event_before(deadline) {
            if let Some(found) = pick(event) {
                return found;
            }
        }
        if Instant::now() < deadline {
            panic!("no {what}: the service ended the connection");
        }
        panic!("no {what} within {limit:?}");
    }

    /// Sends one request to the service.
    pub fn request(&mut self, request: &PortalRequest) {
        self.connection.send(request).expect("the request is sent");
    }

    /// The connection, to send raw bytes or messages on.
    pub fn connection(&mut self) -> &mut Connection {
        &mut self.connection
    }
}

impl Drop for PortalClient {
    /// A test that fails says what the service sent this Portal, also what the test had not read yet; one that passes prints
    /// nothing.
    #[allow(clippy::print_stderr)]
    fn drop(&mut self) {
        if !thread::panicking() {
            return;
        }
        let seen = self.seen.get_mut();
        for (at, event) in self.events.try_iter() {
            seen.note(at - self.connected, &event);
        }
        let text = format!("the service sent this Portal {seen}\n");
        eprint!("{text}");
    }
}

/// The service's answer to the launcher on `connection`. Fails when none comes within [`ANSWER_TIMEOUT`]: a read of the
/// connection itself has no limit.
#[track_caller]
pub fn launch_reply(connection: &Connection) -> LaunchReply {
    let mut reader = connection.try_clone().expect("the connection can be cloned");
    let (sender, answer) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(reader.recv::<LaunchReply>());
    });
    match answer.recv_timeout(ANSWER_TIMEOUT) {
        Ok(reply) => reply.expect("the service answers a launcher"),
        Err(_) => panic!("no answer to the launcher within {ANSWER_TIMEOUT:?}"),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Helpers of the desktop tests that play a wallpaper (Round E: apps/sucrose/tests/engines.rs). portal.rs takes the ones
// that read events from here and keeps its own readers of the logs.
// ---------------------------------------------------------------------------------------------------------------------

/// Reads events until the engine report arrives, skipping the others (Memory and the like).
#[track_caller]
pub fn wait_for_engines(portal: &PortalClient) -> EngineReportView {
    portal.wait_for("engine report", ANSWER_TIMEOUT, |event| match event {
        PortalEvent::Engines(report) => Some(report),
        _ => None,
    })
}

/// Whether the engine report lists `engine` as ready to play.
pub fn engine_ready(report: &EngineReportView, engine: EngineType) -> bool {
    report
        .engines
        .iter()
        .any(|entry| entry.engine == engine && matches!(entry.state, EngineState::Ready { .. }))
}

/// Reads events until the properties document of `folder` has arrived (its view, then its chunks), skipping the others.
#[track_caller]
pub fn open_properties(portal: &PortalClient, folder: &str) -> (PropertiesView, String) {
    let mut view: Option<PropertiesView> = None;
    let mut reader = Reassembler::new();
    let what = format!("properties document of {folder:?}");
    portal.wait_for(&what, ANSWER_TIMEOUT, |event| match event {
        PortalEvent::Properties(found) if found.folder == folder => {
            view = Some(found);
            None
        }
        PortalEvent::PropertiesFailed { folder, reason } => panic!("{folder} did not open: {reason:?}"),
        PortalEvent::PropertiesBlob { id, seq, total, bytes } => {
            let view = view.as_ref().expect("the view comes before its chunks");
            assert_eq!(id, view.blob_id);
            match reader.push(id, seq, total, &bytes) {
                Outcome::Done(_, document) => {
                    let text = String::from_utf8(document).expect("the document is UTF-8");
                    Some((view.clone(), text))
                }
                Outcome::Pending => None,
                other => panic!("the document chunks were refused: {other:?}"),
            }
        }
        _ => None,
    })
}

/// Waits until the file `copy` holds `needle`, up to `seconds`, and returns its text.
pub fn wait_for_copy(copy: &Path, needle: &str, seconds: u64) -> String {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Ok(text) = fs::read_to_string(copy)
            && text.contains(needle)
        {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "{} never held {needle} (it exists: {})",
            copy.display(),
            copy.exists()
        );
        thread::sleep(Duration::from_millis(100));
    }
}

/// Sends a Use and returns the service's answer to it, skipping the other events (Runtime and the like).
#[track_caller]
pub fn use_theme(portal: &mut PortalClient, folder: &str) -> UseOutcome {
    portal.request(&PortalRequest::Use {
        folder: folder.to_owned(),
    });
    let what = format!("UseResult for {folder:?}");
    portal.wait_for(&what, ANSWER_TIMEOUT, |event| match event {
        PortalEvent::UseResult {
            folder: answered,
            outcome,
        } => {
            assert_eq!(answered, folder, "the answer names the folder it is for");
            Some(outcome)
        }
        _ => None,
    })
}

/// The slot of a renderer log file (`Renderer-<slot>.<date>.log`); `CefRenderer-` and `Service.` files are not renderer logs.
fn slot_of(file_name: &str) -> Option<u32> {
    let (slot, _) = file_name.strip_prefix("Renderer-")?.split_once('.')?;
    slot.parse().ok()
}

/// The renderer logs of `service` (`<data>/Log/Renderer-<slot>.<date>.log`) by slot, the files of one slot joined in
/// date order; empty while there are none yet.
pub fn renderer_logs_by_slot(service: &TestService) -> BTreeMap<u32, String> {
    renderer_logs_in(&service.dir)
}

/// [`renderer_logs_by_slot`] of the data folder `data`, also of a service that is gone.
pub fn renderer_logs_in(data: &Path) -> BTreeMap<u32, String> {
    let Ok(entries) = fs::read_dir(data.join("Log")) else {
        return BTreeMap::new();
    };
    let mut files: Vec<(String, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            slot_of(&name)?;
            Some((name, fs::read_to_string(entry.path()).ok()?))
        })
        .collect();
    files.sort();
    let mut by_slot = BTreeMap::new();
    for (name, text) in files {
        let Some(slot) = slot_of(&name) else { continue };
        let log: &mut String = by_slot.entry(slot).or_default();
        log.push_str(&text);
        if !text.ends_with('\n') {
            log.push('\n');
        }
    }
    by_slot
}

/// The text of the renderer logs of `service` joined over all slots.
pub fn renderer_logs(service: &TestService) -> String {
    renderer_logs_by_slot(service).into_values().collect()
}

/// The engine-start lines of one slot's log, in log order.
pub fn starts(log: &str) -> Vec<&str> {
    log.lines().filter(|line| line.contains("engine started")).collect()
}

/// The displays a test on macOS was told of by a service (see [`monitors`]).
static REPORTED_MONITORS: Mutex<Option<Vec<MonitorInfo>>> = Mutex::new(None);

/// The connected displays. A test on macOS that added one hands the list a service reported to [`report_monitors`]: this
/// process runs no AppKit loop, so what it lists itself may be older than the new display.
pub fn monitors() -> Vec<MonitorInfo> {
    let reported = REPORTED_MONITORS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    reported.unwrap_or_else(|| sucrose_platform::current().monitors())
}

/// Makes [`monitors`] answer `reported`, or ask the platform again for `None`.
pub fn report_monitors(reported: Option<Vec<MonitorInfo>>) {
    *REPORTED_MONITORS.lock().unwrap_or_else(PoisonError::into_inner) = reported;
}

/// How many renderer slots a Use starts: one per connected monitor. Never less than one.
pub fn monitor_slots() -> usize {
    monitors().len().max(1)
}

/// Waits until the renderer of every monitor slot logged at least `count` engine starts and returns the logs by slot.
pub fn wait_for_engine_starts_on_every_slot(service: &TestService, count: usize) -> BTreeMap<u32, String> {
    let slots = monitor_slots();
    // Wide: a hosted runner draws in software and loads an engine for the first time.
    let deadline = Instant::now() + Duration::from_secs(os_secs(60, 90));
    loop {
        let by_slot = renderer_logs_by_slot(service);
        if by_slot.values().filter(|log| starts(log).len() >= count).count() >= slots {
            return by_slot;
        }
        assert!(
            Instant::now() < deadline,
            "{slots} slot(s) had to log {count} start(s) each, seen {:?}: {by_slot:?}",
            by_slot
                .iter()
                .map(|(slot, log)| (*slot, starts(log).len()))
                .collect::<Vec<_>>()
        );
        thread::sleep(Duration::from_millis(250));
    }
}

/// What a test hands [`start_for_libvlc`]'s caller to keep while its service runs.
#[cfg(target_os = "macos")]
pub type LibVlcDraws = macos::SoftGl;
/// What a test hands [`start_for_libvlc`]'s caller to keep while its service runs: nothing but on macOS.
#[cfg(not(target_os = "macos"))]
pub type LibVlcDraws = ();

/// [`TestService::start`] for a test in which libVLC draws. A hosted Mac has no accelerated OpenGL, which libVLC asks
/// for, so there the service and its renderers get the software renderer of the tests ([`macos::SoftGl`]).
pub fn start_for_libvlc(name: &str, overrides: &Value) -> (LibVlcDraws, TestService) {
    #[cfg(target_os = "macos")]
    {
        macos::start_with_soft_gl(name, overrides)
    }
    #[cfg(not(target_os = "macos"))]
    {
        ((), TestService::start(name, overrides))
    }
}

/// Waits until the renderer logs hold `needle`, up to `seconds`.
pub fn wait_for_renderer_log(service: &TestService, needle: &str, seconds: u64) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !renderer_logs(service).contains(needle) {
        assert!(
            Instant::now() < deadline,
            "the renderer logs never held {needle}: {}",
            renderer_logs(service)
        );
        thread::sleep(Duration::from_millis(100));
    }
}

/// Writes a Video theme `name` into the scratch library of `service`: a `SucroseInfo.json` of Type 3 and the video at
/// `from` (a real clip, copied) as its Source.
pub fn write_video_theme(service: &TestService, name: &str, from: &Path) {
    let dir = service.dir.join("Library").join(name);
    fs::create_dir_all(&dir).expect("the theme folder can be created");
    fs::copy(from, dir.join("clip.mp4")).expect("the clip can be copied");
    let info = json!({
        "AppVersion": "26.6.19.0",
        "Version": "1.0.0.0",
        "Title": format!("Sucrose fixture: {name}"),
        "Thumbnail": "thumbnail.jpg",
        "Preview": "preview.gif",
        "Description": "A fixture Video theme for engine runs.",
        "Author": "Sucrose",
        "Contact": "https://example.com/video",
        "Type": 3,
        "Source": "clip.mp4",
        "Tags": ["fixture"],
        "Arguments": null,
    });
    fs::write(
        dir.join("SucroseInfo.json"),
        serde_json::to_vec_pretty(&info).expect("the theme info encodes"),
    )
    .expect("the theme info can be written");
}

/// Writes a WAV file of `seconds` of a 440 Hz tone at a gain of 0.05 (16 bit, mono, 44.1 kHz): the sound of another
/// program for a test that plays it.
pub fn write_tone_wav(path: &Path, seconds: u32) {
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

/// The test app of the Application tests (`cargo build -p sucrose-platform --example app_wallpaper`): the debug build, else the
/// release build of the workspace's `target` folder.
pub fn app_wallpaper_exe() -> Option<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target = root.ancestors().nth(2)?.join("target");
    ["debug", "release"]
        .iter()
        .map(|profile| target.join(profile).join("examples").join("app_wallpaper.exe"))
        .find(|path| path.is_file())
}

/// Writes an Application theme `name` into the scratch library of `service`: a copy of the test app as its Source and
/// `arguments` (the words the test app reads as its modes) as the theme's Arguments.
pub fn write_app_theme(service: &TestService, name: &str, exe: &Path, arguments: Option<&str>) {
    let dir = service.dir.join("Library").join(name);
    fs::create_dir_all(&dir).expect("the theme folder can be created");
    fs::copy(exe, dir.join("app_wallpaper.exe")).expect("the test app can be copied");
    let info = json!({
        "AppVersion": "26.6.19.0",
        "Version": "1.0.0.0",
        "Title": format!("Sucrose fixture: {name}"),
        "Thumbnail": "thumbnail.jpg",
        "Preview": "preview.gif",
        "Description": "A fixture Application theme for engine runs.",
        "Author": "Sucrose",
        "Contact": "https://example.com/application",
        "Type": 5,
        "Source": "app_wallpaper.exe",
        "Tags": ["fixture"],
        "Arguments": arguments,
    });
    fs::write(
        dir.join("SucroseInfo.json"),
        serde_json::to_vec_pretty(&info).expect("the theme info encodes"),
    )
    .expect("the theme info can be written");
}

/// The log the test app writes next to its executable, in the theme folder `name`.
pub fn app_log_path(service: &TestService, name: &str) -> PathBuf {
    service.dir.join("Library").join(name).join("app-wallpaper.log")
}

/// The process ids of every running `app_wallpaper.exe`, from the process list of the machine.
pub fn app_processes() -> Vec<u32> {
    let output = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq app_wallpaper.exe", "/NH", "/FO", "CSV"])
        .output()
        .expect("tasklist runs");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.starts_with("\"app_wallpaper.exe\""))
        .filter_map(|line| line.split(',').nth(1)?.trim_matches('"').parse().ok())
        .collect()
}

/// Whether the process `pid` runs.
pub fn process_alive(pid: u32) -> bool {
    if cfg!(target_os = "macos") {
        let output = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "pid="])
            .output()
            .expect("ps runs");
        return !output.stdout.trim_ascii().is_empty();
    }
    let output = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .expect("tasklist runs");
    String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
}

/// Ends the process `pid` at once (a renderer of these tests; the Sucrose service never kills one this way).
pub fn kill_process(pid: u32) {
    if cfg!(target_os = "macos") {
        let status = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
            .expect("kill runs");
        assert!(status.success(), "kill ended process {pid}");
        return;
    }
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("taskkill runs");
    assert!(status.success(), "taskkill ended process {pid}");
}

/// Waits until the process `pid` is gone, up to `seconds`; the time it took, or `None` when it still runs.
pub fn wait_until_gone(pid: u32, seconds: f64) -> Option<Duration> {
    let started = Instant::now();
    while started.elapsed().as_secs_f64() < seconds {
        if !process_alive(pid) {
            return Some(started.elapsed());
        }
        thread::sleep(Duration::from_millis(50));
    }
    (!process_alive(pid)).then(|| started.elapsed())
}

/// The text of the service logs of `service` (`<data>/Log/Service.<date>.log`) joined in date order.
pub fn service_log(service: &TestService) -> String {
    let Ok(entries) = fs::read_dir(service.dir.join("Log")) else {
        return String::new();
    };
    let mut files: Vec<(String, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("Service.").then_some(())?;
            Some((name, fs::read_to_string(entry.path()).ok()?))
        })
        .collect();
    files.sort();
    files.into_iter().map(|(_, text)| text).collect()
}

/// The part of the Service log `log` the last service start wrote: from its `the service is starting` line on. A test
/// whose service was restarted reads only the service it is about this way. The whole log when it holds no such line.
pub fn last_start(log: &str) -> &str {
    let Some(at) = log.rfind("the service is starting") else {
        return log;
    };
    let line = log[..at].rfind('\n').map_or(0, |newline| newline + 1);
    &log[line..]
}

/// Waits until the service log holds `needle`, up to `seconds`, and returns the log.
pub fn wait_for_service_log(service: &TestService, needle: &str, seconds: u64) -> String {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let log = service_log(service);
        if log.contains(needle) {
            return log;
        }
        assert!(Instant::now() < deadline, "the service log never held {needle}: {log}");
        thread::sleep(Duration::from_millis(100));
    }
}

/// One `application window embedded` line of a renderer log, read into its fields.
#[derive(Debug, Clone)]
pub struct Embedded {
    /// The renderer slot whose log holds the line.
    pub slot: u32,
    /// The monitor the renderer was assigned (`assignment received ... monitor=`), last one of its log.
    pub monitor: String,
    /// Whether it is the `embedded again` line of a window the program made anew.
    pub again: bool,
    /// The window class.
    pub class: String,
    /// The window handle.
    pub hwnd: u64,
    /// The process id of the program that owns the window.
    pub app_pid: u32,
    /// The process id of the renderer that embedded it.
    pub renderer_pid: u32,
    /// The rectangle the window was told to fill (the surface on the virtual screen).
    pub rect: [i32; 4],
    /// The whole log line.
    pub line: String,
}

/// The word after `name=` on `line`, up to the next space.
fn field_text<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split(&format!("{name}=")).nth(1)?.split_whitespace().next()
}

/// Reads the four numbers of `rect=[l, t, r, b]` on `line`.
fn field_rect(line: &str) -> Option<[i32; 4]> {
    let inner = line.split("rect=[").nth(1)?.split(']').next()?;
    let numbers: Vec<i32> = inner.split(',').filter_map(|part| part.trim().parse().ok()).collect();
    <[i32; 4]>::try_from(numbers).ok()
}

/// Every `application window embedded` line of every renderer log, slot by slot in log order.
pub fn embedded_windows(service: &TestService) -> Vec<Embedded> {
    let mut found = Vec::new();
    for (slot, log) in renderer_logs_by_slot(service) {
        let monitor = log
            .lines()
            .rfind(|line| line.contains("assignment received"))
            .and_then(|line| line.split("monitor=").nth(1))
            .and_then(|rest| rest.split(" rect=").next())
            .unwrap_or_default()
            .to_owned();
        for line in log.lines().filter(|line| line.contains("application window embedded")) {
            let parsed = (|| {
                Some(Embedded {
                    slot,
                    monitor: monitor.clone(),
                    again: line.contains("embedded again"),
                    class: field_text(line, "class")?.to_owned(),
                    hwnd: u64::from_str_radix(field_text(line, "hwnd")?.trim_start_matches("0x"), 16).ok()?,
                    app_pid: field_text(line, " pid")?.parse().ok()?,
                    renderer_pid: field_text(line, "renderer_pid")?.parse().ok()?,
                    rect: field_rect(line)?,
                    line: line.to_owned(),
                })
            })();
            if let Some(parsed) = parsed {
                found.push(parsed);
            }
        }
    }
    found
}

/// Waits until at least `count` `application window embedded` lines are in the renderer logs, up to `seconds`, and returns
/// every one of them.
pub fn wait_for_embedded(service: &TestService, count: usize, seconds: u64) -> Vec<Embedded> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let found = embedded_windows(service);
        if found.len() >= count {
            return found;
        }
        assert!(
            Instant::now() < deadline,
            "{count} embedded window(s) had to be logged, seen {}: {}",
            found.len(),
            renderer_logs(service)
        );
        thread::sleep(Duration::from_millis(250));
    }
}

/// Waits until the window `hwnd` fills `want` on the virtual screen (its position is queued for the program's own thread),
/// up to `seconds`; the rectangle it has at the end.
pub fn wait_for_window_rect(hwnd: u64, want: [i32; 4], seconds: f64) -> Option<[i32; 4]> {
    let started = Instant::now();
    loop {
        let rect = sucrose_platform::AppProcess::screen_rect(hwnd);
        if rect == Some(want) || started.elapsed().as_secs_f64() >= seconds {
            return rect;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// The rectangle of the monitor `device` (`\\.\DISPLAY1`) as the platform reports it.
pub fn monitor_rect(device: &str) -> Option<[i32; 4]> {
    sucrose_platform::current()
        .monitors()
        .into_iter()
        .find(|monitor| monitor.id.eq_ignore_ascii_case(device))
        .map(|monitor| {
            [
                monitor.rect.left,
                monitor.rect.top,
                monitor.rect.right,
                monitor.rect.bottom,
            ]
        })
}

/// The box around every connected monitor (the Span rectangle).
pub fn monitors_union() -> [i32; 4] {
    sucrose_platform::current()
        .monitors()
        .iter()
        .fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |union, monitor| {
            [
                union[0].min(monitor.rect.left),
                union[1].min(monitor.rect.top),
                union[2].max(monitor.rect.right),
                union[3].max(monitor.rect.bottom),
            ]
        })
}

/// The AVI of the `tone-video` fixture (a counter and a quiet 440 Hz tone, 5 s): `SUCROSE_TEST_TONE_VIDEO` when set, else the
/// one `cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force` wrote.
pub fn tone_video_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_TONE_VIDEO").map(PathBuf::from) {
        return Some(path).filter(|path| path.is_file());
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = root
        .ancestors()
        .nth(2)?
        .join("target")
        .join("tone-video")
        .join("Library")
        .join("tone-video")
        .join("tone.avi");
    file.is_file().then_some(file)
}

/// The H.264 tone video Media Foundation plays (`ffmpeg ... -c:v libx264 ... target/tone-h264/tone.mp4`, scratch and never
/// committed): `SUCROSE_TEST_H264_VIDEO` when set, else `target/tone-h264/tone.mp4`.
pub fn h264_video_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_H264_VIDEO").map(PathBuf::from) {
        return Some(path).filter(|path| path.is_file());
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let file = root
        .ancestors()
        .nth(2)?
        .join("target")
        .join("tone-h264")
        .join("tone.mp4");
    file.is_file().then_some(file)
}

/// The number after `name=` on `line` (a tracing field), when there is one.
pub fn field_number(line: &str, name: &str) -> Option<f64> {
    line.split(&format!("{name}="))
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// The instant of a log line, from its leading timestamp (`2026-11-29T19:09:47.198356Z`), in seconds since the start of
/// its day (UTC).
pub fn log_instant(line: &str) -> Option<f64> {
    let time = line.split_whitespace().next()?.split('T').nth(1)?.strip_suffix('Z')?;
    let mut parts = time.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

/// Seconds from `from` to `to`, two [`log_instant`]s of one run that may straddle midnight.
pub fn log_span(from: f64, to: f64) -> f64 {
    let span = to - from;
    if span < -43_200.0 { span + 86_400.0 } else { span }
}

/// Every rule of the Backgroundog section at Resume except the ones in `except`, the base of the scratch settings of a test
/// that checks one rule: a migrated file carries the maintainer's rules, and a rule that must not be disturbed is Resume.
pub fn rules_resume_except(except: &[(&str, Value)]) -> Value {
    let mut section = json!({
        "PerformanceCounter": true,
        "PausePerformanceType": "Light",
        "FullScreenPerformance": "Resume",
        "BatterySaverPerformance": "Resume",
        "ScreenSaverPerformance": "Resume",
        "ProcessorPerformance": "Resume",
        "VirtualPerformance": "Resume",
        "NetworkPerformance": "Resume",
        "GraphicPerformance": "Resume",
        "BatteryPerformance": "Resume",
        "RemotePerformance": "Resume",
        "FocusPerformance": "Resume",
        "SessionPerformance": "Resume",
        "ConsolePerformance": "Resume",
        "MemoryPerformance": "Resume",
        "SleepPerformance": "Resume",
        "LockPerformance": "Resume",
    });
    for (key, value) in except {
        section[*key] = value.clone();
    }
    section
}

#[test]
fn a_field_number_is_read_from_a_log_line() {
    let line = "INFO sucrose_engine_vlc::player: heavy pause position=2.5 other=1";
    assert_eq!(field_number(line, "position"), Some(2.5));
    assert_eq!(field_number(line, "frame"), None);
    assert_eq!(
        field_number("heavy pause engine=\"Vlc\" frame=0.43", "frame"),
        Some(0.43)
    );
}

#[test]
fn a_log_instant_is_read_from_a_line_and_a_span_crosses_midnight() {
    let line = "2026-11-29T19:09:47.198356Z  INFO sucrose_engine_vlc::player: heavy resume position=16.9";
    let instant = log_instant(line).expect("the timestamp");
    assert!(
        (instant - (19.0 * 3600.0 + 9.0 * 60.0 + 47.198_356)).abs() < 1e-6,
        "{instant}"
    );
    assert_eq!(log_instant("no timestamp here"), None);
    assert!((log_span(86_399.5, 0.5) - 1.0).abs() < 1e-9);
    assert!((log_span(10.0, 12.5) - 2.5).abs() < 1e-9);
}

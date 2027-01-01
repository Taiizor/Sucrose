//! Every engine of Round C end to end on a macOS runner, CEF first (06-37), then WKWebView (06-41), libVLC, mpv, the
//! built-in player and the built-in GIF renderer (06-46): the real service and its renderers play theme types on the
//! runner's desktop, and each proof is a picture whose flat colours are checked, with a page state that must have arrived
//! or a picture that must have moved. Later plans add their engines as [`Engine`] values and tests; the helpers here and
//! in `common/macos.rs` do not know which engine plays.
//!
//! WKWebView has no developer port (06-CONTEXT D-22), so its tests learn what a page did from what the page draws, from
//! what it posts to the test's own server and from the renderer's log.
//!
//! libVLC draws only with accelerated OpenGL, which GitHub's hosted Macs do not have (06-PROBE.md, `c_vlc_draws`). Its
//! tests insert the library of test code [`SoftGl`] into the service, whose renderers inherit it, and say which renderer
//! drew. No product code knows of it.
//!
//! The tests play real wallpapers, so they are ignored, and rust.yml runs them on the macOS legs in "macOS engine tests
//! (Round C)": `cargo test --workspace --test macos_engines -- --ignored --test-threads=1 --nocapture --skip the_app_`.
//! The ones that need the installed `Sucrose.app` are named `the_app_…` and run by exact name in the app step. They need
//! the engines beside the program (`cargo xtask fetch-engines`), the tone fixtures, `clang` and the `macos_fixture`
//! example, which `cargo test --workspace --no-run` builds. `SUCROSE_TEST_VIRTUAL_DISPLAY` is 1 on the images that make
//! a second display, `SUCROSE_ENGINE_TESTS=short` leaves the two-display variants out, and `SUCROSE_DESKTOP_EVIDENCE` is the folder of the
//! pictures. The test process reads these, the app never does.
//!
//! The mouse tests post events with the fixture, which does so on a CI runner only. `SUCROSE_TEST_MOUSE` is `closed` on an
//! image whose probe run heard no such events (06-PROBE.md, `d_mouse_free`).
//!
//! The keyboard and focus tests, whose names begin with `perm_`, need the permission rows that the step "macOS input and
//! capture tests (Round D)" writes before them, so the Round C step leaves them out. The focus tests also open a window of
//! the Finder and refuse to run outside CI. `SUCROSE_TEST_KEYS` is `closed` on an image
//! whose probe run found that a process started after the grant hears no key (06-PROBE.md, `d_keys_newproc`). What they
//! type is fixed, and they print none of it.
//!
//! The CI step counts the tests by name, so every test ends with one of four lines: `macos engines: <test> passed`,
//! `… not tested on this leg (short set)`, `… left out on this image` (a mouse test where the mouse is `closed`, a test
//! that needs the keys where they are) or, for a YouTube test only, `… real Mac only: youtube error <n>`.

#![cfg(target_os = "macos")]
// What they saw is printed for the CI log (`--nocapture`).
#![allow(clippy::print_stdout)]

mod common;

use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    net::ToSocketAddrs as _,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::{self, Child, Command, Stdio},
    sync::{Once, OnceLock, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use common::{
    ANSWER_TIMEOUT, Extras, PortalClient, TestService, copy_web_fixture, engine_ready, field_number, kill_process,
    log_instant, log_span,
    macos::{
        APP, ARRIVED, AppUnderTest, Block, Fixture, FixtureDisplay, LogsOnFailure, MIDDLE, Program, ProgramCopy,
        QUADRANTS, STEP_MS, STEPS, SoftGl, TOLERANCE, WEBKIT_PROGRAMS, WRONG, WebServer, add_display, blocks_problem,
        changed_share, connected_renderer, crash_reports, crashes, desktop_in_front, differs, displays_rest, drawn_by,
        end_problem, evidence_dir, free_developer_port, helpers_of, last_run, main_display, needle_apng, needle_gif,
        needle_page, needle_theme, new_webkit_processes, ordered, page_value, page_value_at, picture_change, pid_of,
        process_table, program_name, quadrant_blocks, region, remove_display, require_web_content, run_tool,
        screenshot_problem, sees_steps, send_signal, step_now, step_seen, steps_few_frames_video, steps_video,
        steps_webm, stop_service, virtual_displays, wait_seen, webkit_processes, webm_fixture, with_duration,
        write_needle_gif_theme, write_needle_video_theme, write_needle_web_theme, write_steps_gif_theme, wrong_blocks,
    },
    process_alive,
    readings::{
        DriftSeek, LOOKS_APART, clock_steps, clocks_in_step, first_picture_line, first_pictures, kept_its_time,
        looks_begin, names_a_portal_that_left, next_look, queued_sync_problem, run_each, same_steps,
        says_pause_changed, sync_problem, went_by,
    },
    renderer_logs_by_slot, rules_resume_except, service_log, tone_video_file, use_theme, wait_for_engines,
    wait_for_service_log, wait_until_gone, write_video_theme,
};
use serde_json::{Value, json};
use sucrose_core::{
    settings::{EngineType, PauseKind, Stretch},
    theme::WallpaperType,
};
use sucrose_engine_web::args::legacy_defaults_cef;
use sucrose_ipc::{
    connect,
    portal::{
        EngineReportView, EngineState, FallbackCauseView, FallbackView, Launch, LaunchReply, PortalEvent, PortalPage,
        PortalRequest, SettingChange, UseOutcome, UseRefusal,
    },
    protocol::ToService,
    service_endpoint_for,
};
use sucrose_platform::macos::{WindowEntry, surface_level, window_server_windows};

/// An engine as the settings name it and as its renderer logs it.
struct Engine {
    setting: &'static str,
    engine_type: EngineType,
    log_name: &'static str,
    /// The word of its pictures and of its measurement line.
    short: &'static str,
    /// Whether its renderer answers on a developer port.
    developer_port: bool,
    /// The settings keys of the wallpaper types it is set for.
    types: &'static [&'static str],
    /// Whether it loads a page, which its renderer logs; another engine's first picture is told to the service only.
    page: bool,
    /// How far each channel of a colour in its picture may be from the wanted one.
    tolerance: u8,
    /// Whether it draws on a hosted Mac only with [`SoftGl`].
    soft_gl: bool,
}

const WEB_TYPES: &[&str] = &["Web", "Url", "Video", "Gif", "YouTube"];

/// How far a channel may be off in a picture of libVLC or mpv: their videos are encoded as luma and colour differences
/// and converted back by a matrix and range of the player's own choice, and libVLC with the software renderer showed pure
/// red as (236, 6, 6) and pure blue as (2, 2, 232) (06-PROBE.md run 51661443686), 23 off. The needle colours differ from
/// each other and from black by 100 or more in a channel, so 40 still tells them apart.
const VIDEO_TOLERANCE: u8 = 40;

const CEF: Engine = Engine {
    setting: "CefSharpLive",
    engine_type: EngineType::CefSharpLive,
    log_name: "Cef",
    short: "cef",
    developer_port: true,
    types: WEB_TYPES,
    page: true,
    tolerance: TOLERANCE,
    soft_gl: false,
};

/// The OS web view, which on macOS is WKWebView (06-CONTEXT D-21).
const WEBKIT: Engine = Engine {
    setting: "WebViewLive",
    engine_type: EngineType::WebViewLive,
    log_name: "WebKit",
    short: "wkwebview",
    developer_port: false,
    types: WEB_TYPES,
    page: true,
    tolerance: TOLERANCE,
    soft_gl: false,
};

const VLC: Engine = Engine {
    setting: "VlcPlayerLive",
    engine_type: EngineType::VlcPlayerLive,
    log_name: "Vlc",
    short: "libvlc",
    developer_port: false,
    types: &["Video", "Gif"],
    page: false,
    tolerance: VIDEO_TOLERANCE,
    soft_gl: true,
};

const MPV: Engine = Engine {
    setting: "MpvPlayerLive",
    engine_type: EngineType::MpvPlayerLive,
    log_name: "Mpv",
    short: "mpv",
    developer_port: false,
    types: &["Video", "Gif"],
    page: false,
    tolerance: VIDEO_TOLERANCE,
    soft_gl: false,
};

/// macOS's own player, AVFoundation.
const BUILT_IN_PLAYER: Engine = Engine {
    setting: "NebulaLive",
    engine_type: EngineType::NebulaLive,
    log_name: "AVFoundation",
    short: "built-in-player",
    developer_port: false,
    types: &["Video"],
    page: false,
    tolerance: TOLERANCE,
    soft_gl: false,
};

/// The built-in GIF renderer under the name the Portal writes.
const BUILT_IN_GIF: Engine = Engine {
    setting: "XavierLive",
    engine_type: EngineType::XavierLive,
    log_name: "BuiltInGif",
    short: "built-in-gif",
    developer_port: false,
    types: &["Gif"],
    page: false,
    tolerance: TOLERANCE,
    soft_gl: false,
};

/// The same renderer under its other legacy name; the report has one entry for it, that of the first.
const BUILT_IN_GIF_VEXANA: Engine = Engine {
    setting: "VexanaLive",
    short: "built-in-gif-vexana",
    ..BUILT_IN_GIF
};

/// The host name the app step of rust.yml points at the runner. App Transport Security blocks http to a domain name, and
/// from macOS 14 to an IP address too. A program without an `Info.plist`, as that of a build folder, is not under it, so
/// `127.0.0.1` does for the other tests; a run has yet to confirm that (NSURLErrorDomain -1022 in a log would deny it).
const HTTP_HOST: &str = "needle.sucrose.test";

/// The program of CEF's helper app.
const CEF_HELPER: &str = "Sucrose Helper";

/// The programs that show macOS's questions: the keychain's, an authorization's and, among others, the one about the
/// devices of the local network.
const QUESTION_OWNERS: [&str; 3] = ["SecurityAgent", "CoreAuthUI", "UserNotificationCenter"];

const LOG_FILTER: &str = "info,sucrose=debug,sucrose_engine_cef=debug";

/// How long memory and processor use of a video engine are watched.
const PLAYER_MEASURE: Duration = Duration::from_secs(10);

/// How long a new renderer may take to start its engine and load its page. Wide: the first CEF start of a runner reads a
/// 300 MB framework.
const PLAY_LIMIT: u64 = 90;
/// How long a page may take to reach a state the test waits for.
const PAGE_LIMIT: u64 = 60;
/// How long a picture may take to show.
const PICTURE_LIMIT: u64 = 30;
/// How long the helpers of a killed renderer may take to end.
const HELPER_END_LIMIT: u64 = 10;
/// How far around a window its shadow may change the colours behind it, in points.
const SHADOW: f64 = 80.0;

fn passed(test: &str) {
    println!("macos engines: {test} passed");
}

/// Whether this leg runs the two-display variants. A short leg says so for the CI step, and the test returns.
fn full_set(test: &str) -> bool {
    if env::var("SUCROSE_ENGINE_TESTS").is_ok_and(|value| value == "short") {
        println!("macos engines: {test} not tested on this leg (short set)");
        return false;
    }
    assert!(
        virtual_displays(),
        "{test} needs a virtual display: SUCROSE_TEST_VIRTUAL_DISPLAY=1 on an image that makes one"
    );
    true
}

/// Waits until `read` answers, up to `seconds`; the panic says what was seen last.
fn wait_until<T>(what: &str, seconds: u64, read: impl FnMut() -> Result<T, String>) -> T {
    wait_seen(what, seconds, read).unwrap_or_else(|problem| panic!("{problem}"))
}

/// Waits until `expression` is true in the wallpaper page behind `port`.
fn page_until(port: u16, expression: &str) {
    wait_until(&format!("{expression} in the page"), PAGE_LIMIT, || {
        match page_value(port, expression)? {
            Value::Bool(true) => Ok(()),
            other => Err(format!("{other}")),
        }
    });
}

/// Where the pictures of `test` go: the evidence folder of the run, else `fallback`.
fn shot_folder(fallback: &Path) -> PathBuf {
    evidence_dir().unwrap_or_else(|| fallback.join("shots"))
}

/// Prints once how the side bundle beside the program is laid out and signed: it starts here for the first time.
fn side_bundle_facts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let program = Path::new(env!("CARGO_BIN_EXE_sucrose"));
        bundle_facts(
            &program
                .with_file_name("cef")
                .join("Sucrose CEF.app")
                .join("Contents")
                .join("Frameworks"),
        );
    });
}

/// How the framework and the helper app of the `Frameworks` folder are laid out and signed.
fn bundle_facts(frameworks: &Path) {
    let framework = frameworks.join("Chromium Embedded Framework.framework");
    let helper = frameworks.join("Sucrose Helper.app");
    let (_, listed) = run_tool("/bin/ls", &["-l", &framework.to_string_lossy()]);
    println!("macos engines: {}:\n{listed}", framework.display());
    for code in [&framework, &helper] {
        let (signed, said) = run_tool("/usr/bin/codesign", &["-dvv", &code.to_string_lossy()]);
        println!("macos engines: codesign -dv {}: signed={signed} {said}", code.display());
    }
}

/// A connected renderer: its process id and its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Renderer {
    pid: u32,
    slot: u32,
}

/// A scratch service and the Portal connection to it, set to play with one engine. The fields drop in this order: the
/// connection, the service (which kills it), then the logs, printed when the test failed.
struct Stage {
    portal: PortalClient,
    service: TestService,
    logs: LogsOnFailure,
    report: EngineReportView,
    /// The developer port of the renderer of slot 0.
    port: u16,
    /// How many renderers the test killed.
    killed: usize,
    /// For an engine that needs it: the inserted library and the file of the service's standard error. Dropped last.
    soft_gl: Option<(SoftGl, PathBuf)>,
}

impl Stage {
    /// A service on `macos-engines-<name>` whose every type plays with `engine`, with the sections of `extra` over that.
    fn start(name: &str, engine: &Engine, extra: &Value) -> Self {
        Self::launch(Path::new(env!("CARGO_BIN_EXE_sucrose")), name, engine, extra)
    }

    /// [`Stage::start`] with another program, a copy a test changed.
    fn launch(program: &Path, name: &str, engine: &Engine, extra: &Value) -> Self {
        Self::launch_logging(program, name, engine, extra, LOG_FILTER)
    }

    /// [`Stage::launch`] with the log filter `filter`.
    fn launch_logging(program: &Path, name: &str, engine: &Engine, extra: &Value, filter: &str) -> Self {
        earlier_questions();
        side_bundle_facts();
        let name = format!("macos-engines-{name}");
        let port = free_developer_port();
        let setting = engine.setting;
        let mut settings = json!({
            "Engine": { "DeveloperPort": port },
            "Backgroundog": rules_resume_except(&[]),
        });
        for kind in engine.types {
            settings["Engine"][kind] = json!(setting);
        }
        for (section, value) in extra.as_object().into_iter().flatten() {
            match (settings[section].as_object_mut(), value.as_object()) {
                (Some(target), Some(keys)) => target.extend(keys.iter().map(|(k, v)| (k.clone(), v.clone()))),
                _ => settings[section] = value.clone(),
            }
        }
        let logs = LogsOnFailure {
            folder: PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join("portal")
                .join(&name)
                .join("Log"),
            who: "macos engines",
        };
        let soft_gl = engine
            .soft_gl
            .then(|| (SoftGl::build(&name), logs.folder.join("stderr.txt")));
        let extras = soft_gl
            .as_ref()
            .map_or_else(Extras::default, |(library, stderr)| Extras {
                envs: vec![library.variable()],
                stderr: Some(stderr.clone()),
            });
        let service = TestService::start_program_with(program, &name, &settings, filter, extras);
        let (portal, _) = PortalClient::hello(&service, None);
        let report = wait_for_engines(&portal);
        Self {
            portal,
            service,
            logs,
            report,
            port,
            killed: 0,
            soft_gl,
        }
    }

    /// The ending of a line about a picture or its cost: which renderer drew, for an engine with [`SoftGl`], else nothing.
    fn drawn(&self) -> String {
        self.soft_gl.as_ref().map_or_else(String::new, |(_, stderr)| {
            format!(" (libVLC drawn by {})", drawn_by(stderr))
        })
    }

    fn library(&self) -> PathBuf {
        self.service.dir.join("Library")
    }

    /// Waits until `expression` is true in the page of `slot`, where `engine` has a developer port. Without one the
    /// picture that follows has to say it.
    fn page_state(&self, engine: &Engine, slot: u32, expression: &str) {
        if engine.developer_port {
            page_until(self.port_of(slot), expression);
        }
    }

    fn apply(&mut self, folder: &str) {
        assert_eq!(use_theme(&mut self.portal, folder), UseOutcome::Applied, "{folder}");
    }

    fn slot_log(&self, slot: u32) -> String {
        renderer_logs_by_slot(&self.service).remove(&slot).unwrap_or_default()
    }

    /// The last renderer that connected for each slot.
    fn renderers(&self) -> Vec<Renderer> {
        let mut renderers: Vec<Renderer> = Vec::new();
        for line in service_log(&self.service)
            .lines()
            .filter(|line| line.contains("renderer connected"))
        {
            let (Some(pid), Some(slot)) = (pid_of(line), field_number(line, "slot")) else {
                continue;
            };
            let slot = slot as u32;
            renderers.retain(|renderer| renderer.slot != slot);
            renderers.push(Renderer { pid, slot });
        }
        renderers
    }

    /// Waits until `count` renderers started `engine` and loaded their page, or, for an engine without one, showed their
    /// first picture to the service.
    fn playing(&self, count: usize, engine: &Engine) -> Vec<Renderer> {
        let started = format!("engine=\"{}\"", engine.log_name);
        let renderers = wait_until(
            &format!("a wallpaper of {} on {count} renderer(s)", engine.log_name),
            PLAY_LIMIT,
            || {
                let playing: Vec<Renderer> = self
                    .renderers()
                    .into_iter()
                    .filter(|renderer| {
                        let log = self.slot_log(renderer.slot);
                        let run = last_run(&log);
                        let shows = if engine.page {
                            run.contains("page loaded")
                        } else {
                            let first = format!("a renderer shows its first frame slot={}", renderer.slot);
                            service_log(&self.service).lines().any(|line| line.ends_with(&first))
                        };
                        run.lines()
                            .any(|line| line.contains("engine started") && line.contains(&started))
                            && shows
                    })
                    .collect();
                if playing.len() >= count {
                    Ok(playing)
                } else {
                    Err(format!("{playing:?} play; service log: {}", service_log(&self.service)))
                }
            },
        );
        println!("macos engines: playing: {renderers:?}");
        renderers
    }

    /// Waits until the renderer that runs for `slot` now started `engine`, and returns it.
    fn runs(&self, slot: u32, engine: &Engine) -> Renderer {
        let started = format!("engine=\"{}\"", engine.log_name);
        wait_until(
            &format!("{} on the renderer of slot {slot}", engine.log_name),
            PLAY_LIMIT,
            || {
                let log = self.slot_log(slot);
                let run = last_run(&log);
                let renderer = self.renderers().into_iter().find(|renderer| renderer.slot == slot);
                match renderer {
                    Some(renderer)
                        if run
                            .lines()
                            .any(|line| line.contains("engine started") && line.contains(&started)) =>
                    {
                        Ok(renderer)
                    }
                    _ => Err(format!("{run}; service log: {}", service_log(&self.service))),
                }
            },
        )
    }

    /// Asks for the engine report until its fallbacks are as `wanted` says, and returns them.
    fn fallbacks(&mut self, what: &str, wanted: impl Fn(&[FallbackView]) -> bool) -> Vec<FallbackView> {
        let portal = &mut self.portal;
        wait_until(what, PAGE_LIMIT, || {
            // A report that came before the question may be older than what is asked about.
            while portal
                .next_event_before(Instant::now() + Duration::from_millis(200))
                .is_some()
            {}
            portal.request(&PortalRequest::DetectEngines);
            let fallbacks = portal.wait_for("an engine report", ANSWER_TIMEOUT, |event| match event {
                PortalEvent::Engines(report) => Some(report.fallbacks),
                _ => None,
            });
            if wanted(&fallbacks) {
                Ok(fallbacks)
            } else {
                thread::sleep(Duration::from_millis(500));
                Err(format!("{fallbacks:?}"))
            }
        })
    }

    /// The monitor (`CGDisplay<id>`) the renderer of `slot` was assigned.
    fn monitor_of(&self, slot: u32) -> String {
        let log = self.slot_log(slot);
        log.lines()
            .rfind(|line| line.contains("assignment received"))
            .and_then(|line| line.split("monitor=").nth(1)?.split_whitespace().next())
            .unwrap_or_else(|| panic!("slot {slot} has no assignment: {log}"))
            .to_owned()
    }

    /// The developer port of the renderer of `slot`.
    fn port_of(&self, slot: u32) -> u16 {
        self.port + u16::try_from(slot).expect("a small slot")
    }

    /// Stops the service and checks how its renderers end ([`stop_service`]).
    fn stop(self) {
        let Self {
            portal,
            service,
            logs: _logs,
            killed,
            ..
        } = self;
        drop(portal);
        stop_service(service, killed);
    }
}

/// The window of the desktop surface of `renderer` on `display`.
fn surface_of(renderer: u32, display: &FixtureDisplay) -> Option<WindowEntry> {
    window_server_windows(renderer).into_iter().find(|window| {
        window.onscreen
            && window.layer == surface_level()
            && window
                .bounds
                .iter()
                .zip(display.bounds)
                .all(|(got, want)| (got - want).abs() <= 1.0)
    })
}

/// The on-screen windows of other programs above the wallpaper's level that cover a point of `blocks` on `display`, as
/// (program, window).
fn windows_over(renderer: u32, display: &FixtureDisplay, blocks: &[Block]) -> Vec<(String, WindowEntry)> {
    let [left, top, width, height] = display.bounds;
    let mut over = Vec::new();
    for (pid, _, program) in process_table() {
        if pid == renderer {
            continue;
        }
        for window in window_server_windows(pid) {
            let [x, y, w, h] = window.bounds;
            let covers = blocks.iter().any(|block| {
                let (px, py) = (left + block.x * width, top + block.y * height);
                px >= x && px < x + w && py >= y && py < y + h
            });
            if window.onscreen && window.layer > surface_level() && covers {
                over.push((program_name(&program).to_owned(), window));
            }
        }
    }
    over
}

/// Whether the point of `block` on a display with the bounds `display` lies behind a window with the bounds `window` or in
/// its shadow.
fn behind(block: &Block, display: [f64; 4], window: [f64; 4]) -> bool {
    let (x, y) = (display[0] + block.x * display[2], display[1] + block.y * display[3]);
    (window[0] - SHADOW..window[0] + window[2] + SHADOW).contains(&x)
        && (window[1] - SHADOW..window[1] + window[3] + SHADOW).contains(&y)
}

/// [`shows_within`] with the tolerance of a picture that is drawn as it was made.
fn shows(fixture: &mut Fixture, renderer: u32, display: &FixtureDisplay, number: u32, blocks: &[Block], path: &Path) {
    shows_within(fixture, renderer, display, number, blocks, path, TOLERANCE);
}

/// Waits until `display` (number `number` of `screencapture`) shows `blocks`, within `tolerance` in each channel, on the
/// wallpaper of `renderer`, and keeps the picture in `path`. The screenshot is what a person sees. A runner may show a
/// question of macOS over the wallpaper: when every point with another colour lies behind one or in its shadow, the window server's copy of the wallpaper window
/// counts instead, and that is said. `fixture` tells the size the display has by then.
fn shows_within(
    fixture: &mut Fixture,
    renderer: u32,
    display: &FixtureDisplay,
    number: u32,
    blocks: &[Block],
    path: &Path,
    tolerance: u8,
) {
    let deadline = Instant::now() + Duration::from_secs(PICTURE_LIMIT);
    let wrong = loop {
        let wrong = match screenshot_problem("macos engines", number, path) {
            Some(problem) => Err(problem),
            None => wrong_blocks(path, display, blocks, tolerance),
        };
        match wrong {
            Ok(wrong) if wrong.is_empty() => return,
            wrong if Instant::now() >= deadline => break wrong,
            _ => thread::sleep(Duration::from_secs(1)),
        }
    };
    let questions = question_windows();
    let displays = fixture.displays();
    let display = displays.iter().find(|now| now.id == display.id).unwrap_or(display);
    let over = windows_over(renderer, display, blocks);
    println!("macos engines: windows over the wallpaper: {over:?}, questions of macOS: {questions:?}");
    let asked = wrong.as_ref().is_ok_and(|wrong| {
        wrong.iter().all(|wrong| {
            questions
                .iter()
                .any(|(_, window)| behind(&wrong.block, display.bounds, window.bounds))
        })
    });
    let copy = path.with_extension("window.png");
    let copy_problem = match copy_of_surface(renderer, display, &copy) {
        Ok(()) => blocks_problem(&copy, display, blocks, tolerance),
        Err(problem) => Some(problem),
    };
    match copy_problem {
        None if asked => println!(
            "macos engines: a question of macOS covers the wallpaper; the window server's own copy of it shows the picture"
        ),
        copy_problem => panic!("the screen: {wrong:?}; the wallpaper window: {copy_problem:?}"),
    }
}

/// Writes the window server's own copy of the wallpaper window of `renderer` on `display` to `path`: nothing that lies
/// over the wallpaper is in it.
fn copy_of_surface(renderer: u32, display: &FixtureDisplay, path: &Path) -> Result<(), String> {
    let _ = fs::remove_file(path);
    let window = surface_of(renderer, display).ok_or_else(|| {
        format!(
            "no surface window of renderer {renderer} on CGDisplay{}: {:?}",
            display.id,
            window_server_windows(renderer)
        )
    })?;
    let (taken, said) = run_tool(
        "/usr/sbin/screencapture",
        &["-x", "-o", &format!("-l{}", window.number), &path.to_string_lossy()],
    );
    println!("macos engines: copy of window {}: taken={taken} {said}", window.number);
    if taken {
        Ok(())
    } else {
        Err(format!("no copy of window {}: {said}", window.number))
    }
}

/// The on-screen windows of the programs that show macOS's questions.
fn question_windows() -> Vec<(String, WindowEntry)> {
    process_table()
        .into_iter()
        .filter(|(_, _, program)| QUESTION_OWNERS.contains(&program_name(program)))
        .flat_map(|(pid, _, program)| {
            let name = program_name(&program).to_owned();
            window_server_windows(pid)
                .into_iter()
                .filter(|window| window.onscreen)
                .map(move |window| (name.clone(), window))
        })
        .collect()
}

/// The numbers of the question windows that were open before this process started an engine for the first time: an earlier
/// step left them. Read once for all tests, not once for each: an engine raises its question at its first start, which may
/// be in the test before the one that looks for it.
fn earlier_questions() -> &'static [u32] {
    static EARLIER: OnceLock<Vec<u32>> = OnceLock::new();
    EARLIER.get_or_init(|| {
        let open = question_windows();
        println!("macos engines: questions of macOS from before the first engine: {open:?}");
        open.iter().map(|(_, window)| window.number).collect()
    })
}

/// The questions macOS shows since the first engine of this process started, with a picture of each in `folder`. Looked for
/// before and after [`network_facts`], which takes a while. The window server has to list the windows of `renderer`, or
/// an empty answer would say nothing.
fn questions_raised(renderer: u32, folder: &Path) -> Vec<(String, WindowEntry)> {
    assert!(
        !window_server_windows(renderer).is_empty(),
        "the window server lists no window of renderer {renderer}"
    );
    let mut raised: Vec<(String, WindowEntry)> = Vec::new();
    let mut look = || {
        let new: Vec<(String, WindowEntry)> = question_windows()
            .into_iter()
            .filter(|(_, window)| !earlier_questions().contains(&window.number))
            .filter(|(_, window)| raised.iter().all(|(_, seen)| seen.number != window.number))
            .collect();
        keep_questions(&new, folder);
        raised.extend(new);
    };
    look();
    network_facts();
    look();
    raised
}

/// Keeps a picture of each question window in `folder`, so that the text of a question is in the record.
fn keep_questions(questions: &[(String, WindowEntry)], folder: &Path) {
    for (program, window) in questions {
        let path = folder.join(format!("question-{program}-{}.png", window.number));
        let _ = fs::create_dir_all(folder);
        let (taken, said) = run_tool(
            "/usr/sbin/screencapture",
            &["-x", "-o", &format!("-l{}", window.number), &path.to_string_lossy()],
        );
        println!("macos engines: question of {program} {window:?} kept={taken} {said}");
    }
}

/// What the system says of the local network and of name resolution, for a run that is read later.
fn network_facts() {
    let (_, lines) = run_tool(
        "/usr/bin/log",
        &[
            "show",
            "--last",
            "15m",
            "--info",
            "--debug",
            "--style",
            "compact",
            "--predicate",
            "eventMessage CONTAINS[c] \"local network\" OR eventMessage CONTAINS \"LocalNetwork:\"",
        ],
    );
    let lines: Vec<&str> = lines.lines().collect();
    println!(
        "macos engines: log show, the last {} of {} local network lines:\n{}",
        lines.len().min(40),
        lines.len(),
        lines[lines.len().saturating_sub(40)..].join("\n")
    );
    let (_, dns) = run_tool("/usr/sbin/scutil", &["--dns"]);
    println!("macos engines: scutil --dns:\n{dns}");
}

/// What `lsappinfo` lists for the processes `pids`, and those of them that have a Dock icon.
fn dock_entries(pids: &[u32]) -> Vec<String> {
    let (_, listed) = run_tool("/usr/bin/lsappinfo", &["list"]);
    assert!(listed.contains("pid = "), "lsappinfo lists no application: {listed}");
    let of_them: Vec<&str> = listed
        .lines()
        .filter(|line| pids.iter().any(|pid| line.contains(&format!("pid = {pid} "))))
        .collect();
    println!("macos engines: lsappinfo of {pids:?}: {of_them:?}");
    of_them
        .into_iter()
        .filter(|line| line.contains("type=\"Foreground\""))
        .map(str::to_owned)
        .collect()
}

/// The processor time the processes `pids` have used, in seconds, and their resident memory, in MB.
fn usage(pids: &[u32]) -> (f64, f64) {
    let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let (_, listed) = run_tool("/bin/ps", &["-o", "rss=,time=", "-p", &list]);
    let mut cpu = 0.0;
    let mut memory = 0.0;
    for line in listed.lines() {
        let mut words = line.split_whitespace();
        let (Some(rss), Some(time)) = (words.next(), words.next()) else {
            continue;
        };
        memory += rss.parse::<f64>().unwrap_or(0.0) / 1024.0;
        cpu += time
            .split(':')
            .fold(0.0, |seconds, part| seconds * 60.0 + part.parse::<f64>().unwrap_or(0.0));
    }
    (cpu, memory)
}

/// Prints the mean memory and processor use of `pids`, the processes of `engine`, over 30 s.
fn measure(engine: &Engine, pids: &[u32]) {
    let (before, _) = usage(pids);
    let started = Instant::now();
    let mut memory = Vec::new();
    while started.elapsed() < Duration::from_secs(30) {
        thread::sleep(Duration::from_secs(5));
        memory.push(usage(pids).1);
    }
    let (after, _) = usage(pids);
    let cpu = (after - before) / started.elapsed().as_secs_f64() * 100.0;
    let memory = memory.iter().sum::<f64>() / memory.len() as f64;
    println!(
        "macos engines measurement {} rss {memory:.0} MB cpu {cpu:.1} % ({} processes, mean of 30 s)",
        engine.short,
        pids.len()
    );
}

/// The processes `engine` runs for `renderer`, the renderer itself left out: CEF's helpers, or the WebKit processes that
/// were not there in `before`.
fn engine_processes(engine: &Engine, fixture: &mut Fixture, renderer: u32, before: &BTreeMap<u32, String>) -> Vec<u32> {
    if engine.developer_port {
        let helpers = helpers_of(fixture, renderer, &[CEF_HELPER]);
        assert!(!helpers.is_empty(), "no helper of CEF: {:?}", process_table());
        return helpers;
    }
    let processes = new_webkit_processes(before);
    require_web_content(&processes);
    let responsible = helpers_of(fixture, renderer, &WEBKIT_PROGRAMS);
    println!(
        "macos engines: WebKit processes {processes:?}, of which macOS holds renderer {renderer} responsible for \
         {responsible:?}"
    );
    processes.into_keys().collect()
}

/// The engine's entry in the report.
fn engine_state<'a>(report: &'a EngineReportView, engine: &Engine) -> Option<&'a EngineState> {
    report
        .engines
        .iter()
        .find(|entry| entry.engine == engine.engine_type)
        .map(|entry| &entry.state)
}

/// The body of `<engine>_is_reported_ready_and_plays_a_web_theme`: the report, then a Web theme whose centre turns
/// [`ARRIVED`] only when its property call and its `LoopMode` call arrived, then the engine's processes are measured.
fn reported_ready_and_plays_a_web_theme(engine: &Engine, name: &str, stage_name: &str) {
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let before = webkit_processes();
    let mut stage = Stage::start(stage_name, engine, &json!({}));
    let state = engine_state(&stage.report, engine).cloned();
    println!("macos engines: {name}: {} is reported {state:?}", engine.log_name);
    assert!(engine_ready(&stage.report, engine.engine_type), "{:?}", stage.report);
    if !engine.developer_port {
        // WKWebView is part of macOS: its version is the system's.
        let (asked, system) = run_tool("/usr/bin/sw_vers", &["-productVersion"]);
        println!("macos engines: {name}: macOS {}", system.trim());
        assert!(asked, "sw_vers: {system}");
        assert_eq!(
            state,
            Some(EngineState::Ready {
                version: Some(system.trim().to_owned())
            })
        );
    }
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderer = stage.playing(1, engine)[0];
    stage.page_state(engine, renderer.slot, "needle.property && needle.loop");
    let folder = shot_folder(&stage.service.dir);
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join(format!("{}-web.png", engine.short)),
    );
    // macOS has no volume per process: the page applies the level, and the log does not call that a lack.
    let log = stage.slot_log(renderer.slot);
    assert!(!log.contains("volume of web pages is not available"), "{log}");
    let mut processes = engine_processes(engine, &mut fixture, renderer.pid, &before);
    processes.push(renderer.pid);
    measure(engine, &processes);
    stage.stop();
    passed(name);
}

#[test]
#[ignore = "plays a Web theme with CEF on the runner's desktop; rust.yml runs it on the macOS legs"]
fn cef_is_reported_ready_and_plays_a_web_theme() {
    reported_ready_and_plays_a_web_theme(&CEF, "cef_is_reported_ready_and_plays_a_web_theme", "web");
}

#[test]
#[ignore = "plays a Web theme with WKWebView on the runner's desktop; rust.yml runs it on the macOS legs"]
fn wkwebview_is_reported_ready_and_plays_a_web_theme() {
    reported_ready_and_plays_a_web_theme(
        &WEBKIT,
        "wkwebview_is_reported_ready_and_plays_a_web_theme",
        "wkwebview-web",
    );
}

/// A Url theme: a page the test serves on the loopback interface, which tells the server that it is shown.
fn shows_a_url_theme(engine: &Engine, name: &str, stage_name: &str, fixture: &mut Fixture, display: &FixtureDisplay) {
    let server = WebServer::start();
    server.put("/url", "text/html", url_page());
    let mut stage = Stage::start(stage_name, engine, &json!({}));
    needle_theme(&stage.library(), "needle-url", 1, &server.url("/url"));
    stage.apply("needle-url");
    let renderer = stage.playing(1, engine)[0];
    let (query, _) = wait_until("the page's word that it is shown", PAGE_LIMIT, || {
        server.posted("url-shown").ok_or_else(|| stage.slot_log(renderer.slot))
    });
    println!("macos engines: {name}: the Url page said {query}");
    let folder = shot_folder(&stage.service.dir);
    shows(
        fixture,
        renderer.pid,
        display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join(format!("{}-url.png", engine.short)),
    );
    println!("macos engines: {name}: the Url theme shows");
    stage.stop();
}

/// The needle page of a Url theme: its centre turns [`ARRIVED`] by its own script, which posts that it is shown.
fn url_page() -> Vec<u8> {
    let script = format!(
        "document.getElementById('c').style.background='rgb({},{},{})';\
         fetch('/post/url-shown?width='+innerWidth,{{method:'POST'}});",
        ARRIVED[0], ARRIVED[1], ARRIVED[2]
    );
    needle_page("needle url", &script).into_bytes()
}

/// The block at the top centre of [`moving_gif`], in shares of a display that crops the picture to its shape.
const MOVING: (f64, f64) = (0.5, 0.07);

/// A Gif theme of the quadrants with a block at the top centre that is [`ARRIVED`] in one frame and [`WRONG`] in the
/// other. The square of the needle GIF lies in a corner that a 4:3 display crops away, and without a developer port the
/// screen is where a test sees that the picture moves.
fn write_moving_gif_theme(library: &Path, name: &str) {
    write_blinking_gif_theme(library, name, 1, 1300);
}

/// The GIF of [`write_moving_gif_theme`] with `frames` frames of `ms` each for both colours. libVLC does not show the
/// last frames of a pass (about the 300 ms it buffers), so of two long frames it shows the first only; many short ones
/// show both colours on every engine.
fn write_blinking_gif_theme(library: &Path, name: &str, frames: usize, ms: u32) {
    let pictures = [ARRIVED, WRONG].map(|block| {
        image::RgbaImage::from_fn(640, 360, |x, y| {
            let quadrant = usize::from(x >= 320) + 2 * usize::from(y >= 180);
            let [red, green, blue] = if (270..370).contains(&x) && y < 60 {
                block
            } else {
                QUADRANTS[quadrant]
            };
            image::Rgba([red, green, blue, 255])
        })
    });
    let order = pictures.iter().flat_map(|picture| std::iter::repeat_n(picture, frames));
    write_gif_theme_of(library, name, order, ms);
}

/// A Gif theme of `frames` that repeat, each shown for `ms`.
fn write_gif_theme_of<'a>(library: &Path, name: &str, frames: impl Iterator<Item = &'a image::RgbaImage>, ms: u32) {
    use image::codecs::gif::{GifEncoder, Repeat};
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder.set_repeat(Repeat::Infinite).expect("a repeating GIF");
        let delay = image::Delay::from_numer_denom_ms(ms, 1);
        for picture in frames {
            encoder
                .encode_frame(image::Frame::from_parts(picture.clone(), 0, 0, delay))
                .expect("a GIF frame");
        }
    }
    let folder = needle_theme(library, name, 0, "moving.gif");
    fs::write(folder.join("moving.gif"), bytes).expect("the GIF can be written");
}

/// Waits until captures of `display` have shown the block of [`moving_gif`] in both of its colours.
fn sees_it_move(display: &FixtureDisplay, tolerance: u8, path: &Path) {
    let mut seen = [0_u32; 2];
    let mut captures = 0_u32;
    let since = Instant::now();
    wait_until("both colours of the moving block", PICTURE_LIMIT, || {
        if let Some(problem) = screenshot_problem("macos engines", 1, path) {
            return Err(problem);
        }
        captures += 1;
        for (seen, rgb) in seen.iter_mut().zip([ARRIVED, WRONG]) {
            let block = Block {
                x: MOVING.0,
                y: MOVING.1,
                rgb,
            };
            *seen += u32::from(wrong_blocks(path, display, &[block], tolerance)?.is_empty());
        }
        if seen.iter().all(|seen| *seen > 0) {
            Ok(())
        } else {
            Err(format!("seen {seen:?} times in {captures} captures"))
        }
    });
    println!(
        "macos engines: the moving block was seen in its colours {seen:?} times in {captures} captures, {} ms",
        since.elapsed().as_millis()
    );
}

/// How much of the [`MIDDLE`] of the capture `path` is one colour (within 40 in each channel, which takes the gradient
/// behind YouTube's messages as one), and how much is not.
fn one_colour_and_other(path: &Path) -> Result<(f64, f64), String> {
    let pixels = region(path, MIDDLE)?;
    let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
    for pixel in &pixels {
        *counts.entry(pixel.map(|channel| channel & !7)).or_default() += 1;
    }
    let Some((common, _)) = counts.into_iter().max_by_key(|(_, count)| *count) else {
        return Err(format!("no pixel in {}", path.display()));
    };
    let of_it = pixels.iter().filter(|pixel| !differs(**pixel, common, 40)).count();
    let share = of_it as f64 / pixels.len() as f64;
    Ok((share, 1.0 - share))
}

/// The longest horizontal run of nearly white pixels (every channel at least 240) between 30 % and 70 % of the height of
/// the capture `path`: the width of the white button in a message of YouTube.
fn longest_white_run(path: &Path) -> Result<u32, String> {
    let picture = image::open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .to_rgb8();
    let (width, height) = picture.dimensions();
    let at = |share: f64| (share * f64::from(height)) as u32;
    let mut longest = 0;
    for y in at(0.3)..at(0.7) {
        let mut run = 0;
        for x in 0..width {
            let white = picture.get_pixel(x, y).0.iter().all(|channel| *channel >= 240);
            run = if white { run + 1 } else { 0 };
            longest = longest.max(run);
        }
    }
    Ok(longest)
}

/// What a wallpaper on the main display looked like at one moment.
struct Look {
    /// What a person sees.
    screen: PathBuf,
    /// The window server's own copy of the wallpaper window, or why there is none.
    copy: Result<PathBuf, String>,
    /// Whether a question of macOS lay over the screen.
    asked: bool,
}

impl Look {
    /// Looks at the wallpaper of `renderer` on the main display `display`, with the screenshot in `path`.
    fn take(renderer: u32, display: &FixtureDisplay, path: &Path) -> Self {
        let asked = !question_windows().is_empty();
        if let Some(problem) = screenshot_problem("macos engines", 1, path) {
            panic!("{problem}");
        }
        let copy = path.with_extension("window.png");
        Self {
            screen: path.to_path_buf(),
            copy: copy_of_surface(renderer, display, &copy).map(|()| copy),
            // One may have come up while the pictures were taken.
            asked: asked || !question_windows().is_empty(),
        }
    }

    /// The picture that shows the wallpaper: the screen, or the copy when a question `covered` it.
    fn picture(&self, covered: bool) -> &Path {
        match &self.copy {
            _ if !covered => &self.screen,
            Ok(copy) => copy,
            Err(problem) => panic!("a question of macOS covers the wallpaper, and {problem}"),
        }
    }
}

/// The H.264 tone video of `MakeVideo.swift` (6 s: the left half red, the right half blue, a white bar that moves in the
/// bottom tenth, and a tone).
fn h264_tone() -> PathBuf {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/macos-video/tone.mp4");
    assert!(
        file.is_file(),
        "no tone video at {}: run swiftc -swift-version 5 -O xtask/data/macos-fixtures/MakeVideo.swift -o <program>, \
         then <program> target/macos-video",
        file.display()
    );
    file
}

/// The points of the tone video and their colours.
fn tone_blocks() -> Vec<Block> {
    [
        (0.2, 0.25, [255, 0, 0]),
        (0.8, 0.25, [0, 0, 255]),
        (0.2, 0.7, [255, 0, 0]),
        (0.8, 0.7, [0, 0, 255]),
    ]
    .into_iter()
    .map(|(x, y, rgb)| Block { x, y, rgb })
    .collect()
}

/// Waits until captures show the white bar of the tone video somewhere else than before: the video plays. The strip is in
/// the bottom tenth of the picture and above the Dock.
fn sees_the_bar_move(path: &Path) {
    const STRIP: [f64; 4] = [0.0, 0.903, 1.0, 0.917];
    let first = path.with_extension("first.png");
    wait_until("the first picture of the bar", PICTURE_LIMIT, || {
        screenshot_problem("macos engines", 1, &first).map_or(Ok(()), Err)
    });
    wait_until("the bar of the video elsewhere", PICTURE_LIMIT, || {
        if let Some(problem) = screenshot_problem("macos engines", 1, path) {
            return Err(problem);
        }
        let changed = changed_share(&first, path, STRIP)?;
        if changed > 0.01 {
            println!("macos engines: the bar moved: {changed:.3} of the strip changed");
            Ok(())
        } else {
            Err(format!("{changed:.4} of the strip changed"))
        }
    });
}

#[test]
#[ignore = "plays a Web, a Gif, a Url and a Video theme with WKWebView; rust.yml runs it on the macOS legs"]
fn wkwebview_plays_every_type_it_supports() {
    const NAME: &str = "wkwebview_plays_every_type_it_supports";
    let video = h264_tone();
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);

    // Web: the theme's property and compatible calls turn the centre.
    let mut stage = Stage::start("wkwebview-types-web", &WEBKIT, &json!({}));
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderer = stage.playing(1, &WEBKIT)[0];
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &shot_folder(&stage.service.dir).join("wkwebview-types-web.png"),
    );
    println!("macos engines: {NAME}: the Web theme shows");
    stage.stop();

    // Gif: the generated page decodes it and draws it on a canvas.
    let mut stage = Stage::start("wkwebview-gif", &WEBKIT, &json!({}));
    let folder = shot_folder(&stage.service.dir);
    write_moving_gif_theme(&stage.library(), "needle-gif");
    stage.apply("needle-gif");
    let renderer = stage.playing(1, &WEBKIT)[0];
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(None),
        &folder.join("wkwebview-gif.png"),
    );
    sees_it_move(&display, TOLERANCE, &folder.join("wkwebview-gif-moving.png"));
    println!("macos engines: {NAME}: the Gif theme shows and moves");
    stage.stop();

    // Url: the page tells the test's server that it is shown.
    shows_a_url_theme(&WEBKIT, NAME, "wkwebview-url", &mut fixture, &display);

    // Video: H.264 in the generated page, which the media element reads in ranges through Sucrose's scheme.
    let mut stage = Stage::start("wkwebview-video", &WEBKIT, &json!({}));
    let folder = shot_folder(&stage.service.dir);
    write_video_theme(&stage.service, "needle-h264", &video);
    stage.apply("needle-h264");
    let renderer = stage.playing(1, &WEBKIT)[0];
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &tone_blocks(),
        &folder.join("wkwebview-video.png"),
    );
    let ranged = wait_until("a ranged request of the video", PAGE_LIMIT, || {
        let log = stage.slot_log(renderer.slot);
        let ranged: Vec<String> = log
            .lines()
            .filter(|line| line.contains("origin request served") && line.contains("clip.mp4") && line.contains("206"))
            .map(str::to_owned)
            .collect();
        if ranged.is_empty() { Err(log) } else { Ok(ranged) }
    });
    println!(
        "macos engines: {NAME}: {} requests of the video answered with 206, the first: {}",
        ranged.len(),
        ranged[0]
    );
    sees_the_bar_move(&folder.join("wkwebview-video-moving.png"));
    println!("macos engines: {NAME}: the Video theme shows and moves");
    stage.stop();
    passed(NAME);
}

#[test]
#[ignore = "plays a Gif, a Video and a Url theme with CEF on the runner's desktop; rust.yml runs it on the macOS legs"]
fn cef_plays_every_type_it_supports() {
    const NAME: &str = "cef_plays_every_type_it_supports";
    // The recording starts CEF too.
    earlier_questions();
    let webm = webm_fixture();
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);

    // Gif: CEF's generated page draws it on a canvas.
    let mut stage = Stage::start("gif", &CEF, &json!({}));
    let folder = shot_folder(&stage.service.dir);
    write_needle_gif_theme(&stage.library(), "needle-gif");
    stage.apply("needle-gif");
    let renderer = stage.playing(1, &CEF)[0];
    page_until(
        stage.port_of(renderer.slot),
        "document.getElementById('player').width === 640 && document.getElementById('player').height === 360",
    );
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(None),
        &folder.join("cef-gif.png"),
    );
    // The square in its corner has another colour in each of the two frames.
    page_until(
        stage.port_of(renderer.slot),
        "new Promise((done) => { const c = document.getElementById('player').getContext('2d'), seen = new Set(), end = performance.now() + 5000; (function look() { seen.add(c.getImageData(2, 2, 1, 1).data[0]); if (seen.size > 1) { done(true); } else if (performance.now() > end) { done([...seen]); } else { setTimeout(look, 30); } })(); })",
    );
    println!("macos engines: {NAME}: the Gif theme shows and moves");
    stage.stop();

    // Video: the WebM CEF recorded, in CEF's generated page.
    let mut stage = Stage::start("video", &CEF, &json!({}));
    write_needle_video_theme(&stage.library(), "needle-video", &webm);
    stage.apply("needle-video");
    let renderer = stage.playing(1, &CEF)[0];
    let port = stage.port_of(renderer.slot);
    page_until(
        port,
        "(() => { const v = document.getElementById('video'); return !v.paused && v.videoWidth === 640 && v.currentTime > 1; })()",
    );
    println!(
        "macos engines: {NAME}: the video element: {:?}",
        page_value(
            port,
            "(() => { const v = document.getElementById('video'); return [v.duration, v.currentTime, v.loop]; })()"
        )
    );
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(None),
        &folder.join("cef-video.png"),
    );
    println!("macos engines: {NAME}: the Video theme shows");
    stage.stop();

    shows_a_url_theme(&CEF, NAME, "url", &mut fixture, &display);
    passed(NAME);
}

/// What YouTube shows in its player instead of the video when it reports no error number, or null: the text of its error
/// panel, or its question whether a person watches. The page hides both (YouTubeContent.html), so what is hidden counts
/// too, but not the text of scripts, which holds messages nobody was shown. The player's frame is read through the page:
/// Sucrose's switches keep it in the page's process, so the developer port does not list it.
const YOUTUBE_REFUSAL: &str = r#"(() => {
  const inside = document.querySelector('iframe').contentDocument;
  const panel = inside.querySelector('.ytp-error');
  if (panel && panel.textContent.trim()) { return panel.textContent.trim(); }
  const said = [...inside.body.querySelectorAll('*:not(script):not(style)')]
    .flatMap((element) => [...element.childNodes])
    .filter((node) => node.nodeType === Node.TEXT_NODE)
    .map((node) => node.data)
    .join(' ');
  return (said.match(/Sign in to confirm[^.]*/) || [null])[0];
})()"#;

/// The states of the YouTube page: ready, then playing with a growing time, or an error of YouTube itself.
#[test]
#[ignore = "plays the public YouTube fixture video on the runner's desktop; rust.yml runs it on the macOS legs"]
fn cef_plays_a_youtube_theme() {
    const NAME: &str = "cef_plays_a_youtube_theme";
    let mut fixture = Fixture::start();
    let mut stage = Stage::start("youtube", &CEF, &json!({}));
    copy_web_fixture(&stage.service, "youtube");
    stage.apply("youtube");
    let renderer = stage.playing(1, &CEF)[0];
    let port = stage.port_of(renderer.slot);

    // The page and the player have to load, also where YouTube then refuses to play.
    wait_until("a ready YouTube player", PAGE_LIMIT, || {
        match page_value(port, "typeof ready !== 'undefined' && ready === true")? {
            Value::Bool(true) => Ok(()),
            _ => Err(format!(
                "{:?}",
                page_value(port, "[document.title, typeof YT, typeof player, navigator.onLine]")
            )),
        }
    });
    let listening = page_value(
        port,
        "window.needleError = null; player.addEventListener('onError', (event) => { window.needleError = event.data; });\
         player.loadVideoById(videoId); true",
    );
    assert_eq!(listening, Ok(Value::Bool(true)));

    let deadline = Instant::now() + Duration::from_secs(PAGE_LIMIT);
    let mut playing_at = None;
    let mut refused = false;
    loop {
        thread::sleep(Duration::from_secs(2));
        let state = page_value(
            port,
            "[player.getPlayerState(), player.getCurrentTime(), window.needleError]",
        );
        // A player that plays refuses nothing, whatever its frame still holds.
        let plays = state.as_ref().is_ok_and(|state| state[0].as_i64() == Some(1));
        let refusal = if plays {
            Ok(Value::Null)
        } else {
            page_value(port, YOUTUBE_REFUSAL)
        };
        println!("macos engines: {NAME}: player [state, time, error] {state:?}, refusal {refusal:?}");
        let error = state.as_ref().ok().and_then(|state| state[2].as_i64());
        let refusal = refusal.ok().and_then(|text| text.as_str().map(str::to_owned));
        // One without a number has to be there at two looks in a row.
        let stays = refused && refusal.is_some();
        refused = refusal.is_some();
        if error.is_some() || stays {
            // 2 and 5 are about what the page asked of the player, 153 about the Referer Sucrose fills in: faults of
            // Sucrose, which no other network would cure.
            assert!(
                !matches!(error, Some(2 | 5 | 153)),
                "YouTube refused Sucrose's page: error {error:?}"
            );
            if let Some(text) = &refusal {
                println!("macos engines: {NAME}: the player says: {}", text.replace('\n', " "));
            }
            let _ = screenshot_problem(
                "macos engines",
                1,
                &shot_folder(&stage.service.dir).join("cef-youtube.png"),
            );
            println!(
                "macos engines: {NAME} real Mac only: youtube error {}",
                error.unwrap_or(0)
            );
            stage.stop();
            return;
        }
        let time = state
            .as_ref()
            .ok()
            .filter(|state| state[0].as_i64() == Some(1))
            .and_then(|state| state[1].as_f64());
        match (playing_at, time) {
            (Some(first), Some(time)) if time > first + 1.0 => break,
            (None, Some(time)) => playing_at = Some(time),
            _ => {}
        }
        assert!(
            Instant::now() < deadline,
            "YouTube neither played nor said why within {PAGE_LIMIT} s: {state:?}"
        );
    }
    let shot = shot_folder(&stage.service.dir).join("cef-youtube.png");
    if let Some(problem) = screenshot_problem("macos engines", 1, &shot) {
        println!("macos engines: {NAME}: {problem}");
    }
    println!(
        "macos engines: {NAME}: surface {:?}",
        surface_of(renderer.pid, &main_display(&mut fixture))
    );
    stage.stop();
    passed(NAME);
}

/// WKWebView has no developer port, so the player is read from the screen, or from the window server's copy of the
/// wallpaper while a question of macOS lies over it: a playing video goes on changing the picture. Where YouTube refuses to
/// play, its message is hidden like its controls (`player_frame_script`), as in CEF, and the picture stays black: a message
/// that is seen means that the script did not reach YouTube's frame. Which refusal it was, and whether the player came at
/// all, cannot be told from a black picture: the error is 0.
#[test]
#[ignore = "plays the public YouTube fixture video on the runner's desktop; rust.yml runs it on the macOS legs"]
fn wkwebview_plays_a_youtube_theme() {
    const NAME: &str = "wkwebview_plays_a_youtube_theme";
    /// The least share of changed pixels of a playing video; a loading circle is smaller.
    const PLAYING: f64 = 0.02;
    /// The share of changed pixels below which a picture stands still.
    const STILL: f64 = 0.0005;
    /// How many looks in a row have to differ from the one before: loading alone changes the picture twice, from black to
    /// the empty player and from that to a message.
    const PLAYING_LOOKS: u32 = 4;
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let mut stage = Stage::start("wkwebview-youtube", &WEBKIT, &json!({}));
    let folder = shot_folder(&stage.service.dir);
    copy_web_fixture(&stage.service, "youtube");
    stage.apply("youtube");
    // The page, Sucrose's own one, has to load, also where YouTube then refuses to play.
    let renderer = stage.playing(1, &WEBKIT)[0];
    let log = stage.slot_log(renderer.slot);
    assert!(
        last_run(&log)
            .lines()
            .any(|line| line.contains("page loaded") && line.contains("url=\"https://sucrose.wallpaper.engine/")),
        "the YouTube page was not loaded under its https address: {log}"
    );

    let captures = [
        folder.join("youtube-wkwebview-a.png"),
        folder.join("youtube-wkwebview-b.png"),
    ];
    let started = Instant::now();
    let mut last = Look::take(renderer.pid, &display, &captures[0]);
    let (mut at, mut in_a_row) = (0, 0);
    let changed = loop {
        thread::sleep(Duration::from_secs(5));
        at = 1 - at;
        let next = Look::take(renderer.pid, &display, &captures[at]);
        // Two pictures of one kind, or the question itself would count as a change.
        let covered = last.asked || next.asked;
        let changed =
            picture_change(last.picture(covered), next.picture(covered)).unwrap_or_else(|problem| panic!("{problem}"));
        println!(
            "macos engines: {NAME}: {changed:.4} of the middle changed in 5 s, a question of macOS over it: {covered}"
        );
        last = next;
        in_a_row = if changed >= PLAYING { in_a_row + 1 } else { 0 };
        if in_a_row == PLAYING_LOOKS {
            println!(
                "macos engines: {NAME}: surface {:?}",
                surface_of(renderer.pid, &display)
            );
            stage.stop();
            passed(NAME);
            return;
        }
        // A picture that still changes gets the same time again: a slow image loads for long and may just have begun to
        // play.
        let waited = started.elapsed().as_secs();
        if waited >= 2 * PAGE_LIMIT || waited >= PAGE_LIMIT && changed < STILL {
            break changed;
        }
    };
    let picture = last.picture(last.asked);
    fs::copy(picture, folder.join("youtube-wkwebview.png")).expect("the picture can be kept");
    let (one, other) = one_colour_and_other(picture).unwrap_or_else(|problem| panic!("{problem}"));
    let button = longest_white_run(picture).unwrap_or_else(|problem| panic!("{problem}"));
    println!(
        "macos engines: {NAME}: the last picture: {one:.3} of one colour, {other:.3} not, {changed:.4} changed, a white \
         run of {button} pixels, a question of macOS over it: {}",
        last.asked
    );
    assert!(
        changed < STILL,
        "a picture that is neither a playing video nor a refusal: {}",
        stage.slot_log(renderer.slot)
    );
    // In the pictures of 06-31 the button "Sign in" of the bot check has a run of 98 to 99 points, and "Watch video on
    // YouTube" of error 153, a fault of the address Sucrose loads its page as, one of 182 to 183.
    assert!(
        other < 0.001,
        "something of YouTube is still seen, so its message is not hidden (a white run of {} points), see \
         youtube-wkwebview.png: {}",
        f64::from(button) / display.scale,
        stage.slot_log(renderer.slot)
    );
    println!("macos engines: {NAME}: nothing of YouTube is seen where it refuses to play");
    println!("macos engines: {NAME} real Mac only: youtube error 0");
    stage.stop();
}

#[test]
#[ignore = "plays a Web theme set to CEF from a copy of the program without CEF; rust.yml runs it on the macOS legs"]
fn a_missing_cef_falls_back_to_wkwebview_for_this_run() {
    const NAME: &str = "a_missing_cef_falls_back_to_wkwebview_for_this_run";
    let copy = ProgramCopy::without_cef("fallback");
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let mut stage = Stage::launch(&copy.program(), "wkwebview-fallback", &CEF, &json!({}));
    let cef = engine_state(&stage.report, &CEF).cloned();
    println!("macos engines: {NAME}: CEF is reported {cef:?}");
    assert!(matches!(cef, Some(EngineState::Missing { .. })), "{cef:?}");
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderer = stage.playing(1, &WEBKIT)[0];
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &shot_folder(&stage.service.dir).join("wkwebview-fallback.png"),
    );
    // The setting stays: WKWebView plays for this run only.
    let stored = stage.service.settings_file()["Engine"]["Web"].clone();
    assert_eq!(stored, CEF.setting, "the stored engine");
    // And the Portal is told.
    stage.portal.request(&PortalRequest::DetectEngines);
    let told = stage
        .portal
        .wait_for("a report with the fallback", ANSWER_TIMEOUT, |event| match event {
            PortalEvent::Engines(report) => report
                .fallbacks
                .iter()
                .find(|fallback| fallback.kind == WallpaperType::Web)
                .copied(),
            _ => None,
        });
    println!("macos engines: {NAME}: the Portal was told {told:?}");
    assert_eq!(
        (told.configured, told.playing),
        (EngineType::CefSharpLive, EngineType::WebViewLive)
    );
    stage.stop();
    passed(NAME);
}

/// The points of `display` (bounds) and their colours when the needle page fills `union`: the quadrants and the arrived
/// centre of the one picture. Points near an edge of a colour are left out.
fn span_blocks(display: [f64; 4], union: [f64; 4]) -> Vec<Block> {
    let mut blocks = Vec::new();
    for x in [0.1, 0.25, 0.5, 0.75, 0.9] {
        for y in [0.2, 0.35, 0.5, 0.65, 0.75] {
            let u = (display[0] + x * display[2] - union[0]) / union[2];
            let v = (display[1] + y * display[3] - union[1]) / union[3];
            let near = |value: f64, edge: f64| (value - edge).abs() < 0.03;
            let centre = |value: f64| (0.4..0.6).contains(&value);
            let at_centre_edge = (near(u, 0.4) || near(u, 0.6)) && (0.37..0.63).contains(&v)
                || (near(v, 0.4) || near(v, 0.6)) && (0.37..0.63).contains(&u);
            let in_centre = centre(u) && centre(v);
            if at_centre_edge || !in_centre && (near(u, 0.5) || near(v, 0.5)) {
                continue;
            }
            let quadrant = usize::from(u >= 0.5) + 2 * usize::from(v >= 0.5);
            let rgb = if in_centre { ARRIVED } else { QUADRANTS[quadrant] };
            blocks.push(Block { x, y, rgb });
        }
    }
    blocks
}

/// x, y, width and height of all `displays` together.
fn union_bounds(displays: &[FixtureDisplay]) -> [f64; 4] {
    let edge = |pick: fn(f64, f64) -> f64, of: fn(&[f64; 4]) -> f64| {
        displays
            .iter()
            .map(|display| of(&display.bounds))
            .reduce(pick)
            .unwrap_or_default()
    };
    let left = edge(f64::min, |[x, ..]| *x);
    let top = edge(f64::min, |[_, y, ..]| *y);
    let right = edge(f64::max, |[x, _, width, _]| x + width);
    let bottom = edge(f64::max, |[_, y, _, height]| y + height);
    [left, top, right - left, bottom - top]
}

#[test]
#[ignore = "plays one page over two displays, one of them a virtual 2x one; rust.yml runs it on the macOS legs"]
fn cef_draws_sharp_on_a_2x_display_and_its_part_of_a_span() {
    const NAME: &str = "cef_draws_sharp_on_a_2x_display_and_its_part_of_a_span";
    if !full_set(NAME) {
        return;
    }
    let mut fixture = Fixture::start();
    let added = add_display(&mut fixture, 2);
    let mut stage = Stage::start(
        "span",
        &CEF,
        &json!({ "Engine": { "DisplayScreenType": "SpanAcross" } }),
    );
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderers = stage.playing(2, &CEF);
    let displays = ordered(&mut fixture);
    let union = union_bounds(&displays);
    println!("macos engines: {NAME}: displays {displays:?}, union {union:?}");
    assert_eq!(displays.len(), 2, "{displays:?}");
    assert!(
        displays
            .iter()
            .any(|display| display.id == added && display.scale == 2.0)
    );
    let folder = shot_folder(&stage.service.dir);
    for (number, display) in (1..).zip(&displays) {
        let monitor = format!("CGDisplay{}", display.id);
        let renderer = renderers
            .iter()
            .copied()
            .find(|renderer| stage.monitor_of(renderer.slot) == monitor)
            .unwrap_or_else(|| panic!("no renderer for {monitor} among {renderers:?}"));
        let port = stage.port_of(renderer.slot);
        page_until(port, "needle.property && needle.loop");
        // The page is as large as both displays together and draws at the scale of its window's display.
        let drawn = wait_until(&format!("the size of the page of {monitor}"), PAGE_LIMIT, || {
            let drawn = page_value(port, "[devicePixelRatio, innerWidth, innerHeight]")?;
            let near = |at: usize, want: f64| drawn[at].as_f64().is_some_and(|got| (got - want).abs() <= 1.0);
            if drawn[0].as_f64() == Some(display.scale) && near(1, union[2]) && near(2, union[3]) {
                Ok(drawn)
            } else {
                Err(format!(
                    "{drawn} on a {}x display of the union {union:?}",
                    display.scale
                ))
            }
        });
        println!("macos engines: {NAME}: {monitor}: [devicePixelRatio, width, height] {drawn}");
        let blocks = span_blocks(display.bounds, union);
        assert!(
            blocks.len() >= 6,
            "too few points to tell the part of {monitor}: {blocks:?}"
        );
        let shot = folder.join(format!("cef-span-{number}.png"));
        shows(&mut fixture, renderer.pid, display, number, &blocks, &shot);
        let size = image::image_dimensions(&shot).expect("the screenshot's size");
        println!(
            "macos engines: {NAME}: {monitor}: screenshot {size:?} pixels of {:?} points at {}x",
            display.bounds, display.scale
        );
    }
    assert_ne!(
        span_blocks(displays[0].bounds, union),
        span_blocks(displays[1].bounds, union),
        "the two parts of the picture do not differ"
    );
    stage.stop();
    remove_display(&mut fixture);
    passed(NAME);
}

/// WKWebView has no developer port, so the page is that of a Url theme, which posts the scale it draws at and its size.
#[test]
#[ignore = "plays one page over two displays, one of them a virtual 2x one; rust.yml runs it on the macOS legs"]
fn wkwebview_draws_sharp_on_a_2x_display_and_its_part_of_a_span() {
    const NAME: &str = "wkwebview_draws_sharp_on_a_2x_display_and_its_part_of_a_span";
    if !full_set(NAME) {
        return;
    }
    let mut fixture = Fixture::start();
    let added = add_display(&mut fixture, 2);
    let server = WebServer::start();
    let script = format!(
        "document.getElementById('c').style.background='rgb({},{},{})';\
         function tell(){{fetch('/post/drawn-'+devicePixelRatio+'-'+innerWidth+'x'+innerHeight,{{method:'POST'}});}}\
         tell();setInterval(tell,1000);",
        ARRIVED[0], ARRIVED[1], ARRIVED[2]
    );
    server.put("/span", "text/html", needle_page("needle span", &script).into_bytes());
    let mut stage = Stage::start(
        "wkwebview-span",
        &WEBKIT,
        &json!({ "Engine": { "DisplayScreenType": "SpanAcross" } }),
    );
    needle_theme(&stage.library(), "needle-span", 1, &server.url("/span"));
    stage.apply("needle-span");
    let renderers = stage.playing(2, &WEBKIT);
    let displays = ordered(&mut fixture);
    let union = union_bounds(&displays);
    println!("macos engines: {NAME}: displays {displays:?}, union {union:?}");
    assert_eq!(displays.len(), 2, "{displays:?}");
    assert!(
        displays
            .iter()
            .any(|display| display.id == added && display.scale == 2.0)
    );
    let folder = shot_folder(&stage.service.dir);
    for (number, display) in (1..).zip(&displays) {
        let monitor = format!("CGDisplay{}", display.id);
        let renderer = renderers
            .iter()
            .copied()
            .find(|renderer| stage.monitor_of(renderer.slot) == monitor)
            .unwrap_or_else(|| panic!("no renderer for {monitor} among {renderers:?}"));
        // The page is as large as both displays together and draws at the scale of its window's display.
        let drawn = format!("drawn-{}-{}x{}", display.scale, union[2], union[3]);
        wait_until(&format!("the post {drawn} of {monitor}"), PAGE_LIMIT, || {
            server
                .posted(&drawn)
                .map(|_| ())
                .ok_or_else(|| stage.slot_log(renderer.slot))
        });
        println!("macos engines: {NAME}: {monitor}: the page posted {drawn}");
        let blocks = span_blocks(display.bounds, union);
        assert!(
            blocks.len() >= 6,
            "too few points to tell the part of {monitor}: {blocks:?}"
        );
        let shot = folder.join(format!("wkwebview-span-{number}.png"));
        shows(&mut fixture, renderer.pid, display, number, &blocks, &shot);
        let size = image::image_dimensions(&shot).expect("the screenshot's size");
        println!(
            "macos engines: {NAME}: {monitor}: screenshot {size:?} pixels of {:?} points at {}x",
            display.bounds, display.scale
        );
    }
    assert_ne!(
        span_blocks(displays[0].bounds, union),
        span_blocks(displays[1].bounds, union),
        "the two parts of the picture do not differ"
    );
    stage.stop();
    remove_display(&mut fixture);
    passed(NAME);
}

/// The body of `<engine>_runs_on_two_displays_with_one_persistent_profile`.
fn runs_on_two_displays_with_one_persistent_profile(engine: &Engine, name: &str, stage_name: &str) {
    if !full_set(name) {
        return;
    }
    let mut fixture = Fixture::start();
    add_display(&mut fixture, 1);
    let mut stage = Stage::start(stage_name, engine, &json!({}));
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderers = stage.playing(2, engine);
    let displays = ordered(&mut fixture);
    let folder = shot_folder(&stage.service.dir);
    for (number, display) in (1..).zip(&displays) {
        let monitor = format!("CGDisplay{}", display.id);
        let renderer = renderers
            .iter()
            .copied()
            .find(|renderer| stage.monitor_of(renderer.slot) == monitor)
            .unwrap_or_else(|| panic!("no renderer for {monitor} among {renderers:?}"));
        stage.page_state(engine, renderer.slot, "needle.property && needle.loop");
        shows(
            &mut fixture,
            renderer.pid,
            display,
            number,
            &quadrant_blocks(Some(ARRIVED)),
            &folder.join(format!("{}-profiles-{number}.png", engine.short)),
        );
    }
    let profiles: Vec<String> = renderers
        .iter()
        .map(|renderer| {
            let log = stage.slot_log(renderer.slot);
            let line = log
                .lines()
                .rfind(|line| line.contains("web profile") && line.contains("kind="))
                .unwrap_or_else(|| panic!("slot {} logs no profile: {log}", renderer.slot));
            line.to_owned()
        })
        .collect();
    println!("macos engines: {name}: {profiles:#?}");
    for kind in ["kind=Persistent", "kind=Ephemeral"] {
        assert_eq!(
            profiles.iter().filter(|line| line.contains(kind)).count(),
            1,
            "one renderer with {kind}: {profiles:?}"
        );
    }
    stage.stop();
    remove_display(&mut fixture);
    passed(name);
}

#[test]
#[ignore = "plays two CEF wallpapers on two displays, one of them virtual; rust.yml runs it on the macOS legs"]
fn cef_runs_on_two_displays_with_one_persistent_profile() {
    runs_on_two_displays_with_one_persistent_profile(
        &CEF,
        "cef_runs_on_two_displays_with_one_persistent_profile",
        "profiles",
    );
}

#[test]
#[ignore = "plays two WKWebView wallpapers on two displays, one of them virtual; rust.yml runs it on the macOS legs"]
fn wkwebview_runs_on_two_displays_with_one_persistent_profile() {
    runs_on_two_displays_with_one_persistent_profile(
        &WEBKIT,
        "wkwebview_runs_on_two_displays_with_one_persistent_profile",
        "wkwebview-profiles",
    );
}

#[test]
#[ignore = "plays a Web theme with WKWebView and kills its renderer; rust.yml runs it on the macOS legs"]
fn a_killed_wkwebview_renderer_leaves_no_process() {
    const NAME: &str = "a_killed_wkwebview_renderer_leaves_no_process";
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let before = webkit_processes();
    let mut stage = Stage::start("wkwebview-killed", &WEBKIT, &json!({}));
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderer = stage.playing(1, &WEBKIT)[0];
    let folder = shot_folder(&stage.service.dir);
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join("wkwebview-killed.png"),
    );
    let processes = engine_processes(&WEBKIT, &mut fixture, renderer.pid, &before);
    send_signal(renderer.pid, "-9");
    let killed = Instant::now();
    let left = loop {
        let alive: Vec<u32> = processes.iter().copied().filter(|pid| process_alive(*pid)).collect();
        if alive.is_empty() || killed.elapsed() > Duration::from_secs(HELPER_END_LIMIT) {
            break alive;
        }
        thread::sleep(Duration::from_millis(100));
    };
    println!(
        "macos engines: {NAME}: {} of {} WebKit processes left after {:.2} s",
        left.len(),
        processes.len(),
        killed.elapsed().as_secs_f64()
    );
    for &pid in &left {
        kill_process(pid);
    }
    assert!(
        left.is_empty(),
        "WebKit processes {left:?} outlived their renderer by {HELPER_END_LIMIT} s"
    );
    // The service starts another renderer; its page has to load before the service is stopped.
    wait_until("the page of the new renderer", PLAY_LIMIT, || {
        let log = stage.slot_log(renderer.slot);
        // Its own run has to be there: until then the last run is still the killed renderer's.
        if log.matches("assignment received").count() >= 2 && last_run(&log).contains("page loaded") {
            Ok(())
        } else {
            Err(format!("service log: {}", service_log(&stage.service)))
        }
    });
    stage.killed = 1;
    stage.stop();
    passed(NAME);
}

#[test]
#[ignore = "plays a Web theme with CEF and kills its renderer; rust.yml runs it on the macOS legs"]
fn a_killed_cef_renderer_leaves_no_helper() {
    const NAME: &str = "a_killed_cef_renderer_leaves_no_helper";
    let mut fixture = Fixture::start();
    let mut stage = Stage::start("killed", &CEF, &json!({}));
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderer = stage.playing(1, &CEF)[0];
    page_until(stage.port_of(renderer.slot), "needle.property && needle.loop");
    let helpers = helpers_of(&mut fixture, renderer.pid, &[CEF_HELPER]);
    assert!(!helpers.is_empty(), "no helper of CEF: {:?}", process_table());
    println!(
        "macos engines: {NAME}: helpers {helpers:?} of renderer {}",
        renderer.pid
    );
    send_signal(renderer.pid, "-9");
    let killed = Instant::now();
    let left = loop {
        let alive: Vec<u32> = helpers.iter().copied().filter(|pid| process_alive(*pid)).collect();
        if alive.is_empty() || killed.elapsed() > Duration::from_secs(HELPER_END_LIMIT) {
            break alive;
        }
        thread::sleep(Duration::from_millis(100));
    };
    println!(
        "macos engines: {NAME}: {} of {} helpers left after {:.2} s",
        left.len(),
        helpers.len(),
        killed.elapsed().as_secs_f64()
    );
    for &helper in &left {
        kill_process(helper);
    }
    assert!(
        left.is_empty(),
        "helpers {left:?} outlived their renderer by {HELPER_END_LIMIT} s"
    );

    // The service starts another renderer, and SIGTERM has to end that one as a signal too: Chromium's own handler would
    // make it a clean exit, after which the service starts none.
    let next = |before: u32| {
        let renderer = wait_until(&format!("a renderer after {before}"), PLAY_LIMIT, || {
            stage
                .renderers()
                .into_iter()
                .find(|renderer| renderer.pid != before)
                .ok_or_else(|| format!("service log: {}", service_log(&stage.service)))
        });
        wait_until("the page of the new renderer", PLAY_LIMIT, || {
            match page_value(stage.port_of(renderer.slot), "needle.property && needle.loop")? {
                Value::Bool(true) => Ok(()),
                other => Err(format!("{other}")),
            }
        });
        renderer
    };
    let second = next(renderer.pid);
    send_signal(second.pid, "-TERM");
    let third = next(second.pid);
    let log = service_log(&stage.service);
    let ended: Vec<&str> = log.lines().filter(|line| line.contains("a renderer ended")).collect();
    println!(
        "macos engines: {NAME}: renderer {} after SIGTERM to {}: {ended:#?}",
        third.pid, second.pid
    );
    stage.killed = 2;
    stage.stop();
    passed(NAME);
}

/// A page that asks for the screen when `askAll()` is called, says what the answer was and turns its centre [`ARRIVED`]
/// only when it was refused. The screen needs the gesture of the call.
fn asking_page() -> String {
    let script = r#"
async function askAll() {
  const media = navigator.mediaDevices;
  const asks = {
    screen: () => media.getDisplayMedia({ video: true }),
  };
  const answers = {};
  for (const name in asks) {
    try {
      const late = new Promise((_, failed) => setTimeout(() => failed(new Error('no answer')), 10000));
      const stream = await Promise.race([asks[name](), late]);
      stream.getTracks().forEach((track) => track.stop());
      answers[name] = 'granted';
    } catch (error) {
      answers[name] = error.name + ': ' + error.message;
    }
  }
  const refused = Object.values(answers).every((answer) => answer !== 'granted' && !answer.includes('no answer'));
  document.getElementById('c').style.background = refused ? 'ARRIVED' : 'WRONG';
  return answers;
}
"#
    .replace("ARRIVED", &format!("rgb({},{},{})", ARRIVED[0], ARRIVED[1], ARRIVED[2]))
    .replace("WRONG", &format!("rgb({},{},{})", WRONG[0], WRONG[1], WRONG[2]));
    needle_page("needle asks", &script)
}

#[test]
#[ignore = "plays a Web theme that asks for the screen and shows dialogs; rust.yml runs it on the macOS legs"]
fn cef_asks_the_person_nothing() {
    const NAME: &str = "cef_asks_the_person_nothing";
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let mut stage = Stage::start("asks", &CEF, &json!({}));
    let folder = shot_folder(&stage.service.dir);
    let library = stage.library();
    let theme = needle_theme(&library, "needle-asks", 2, "index.html");
    fs::write(theme.join("index.html"), asking_page()).expect("the page can be written");
    stage.apply("needle-asks");
    let renderer = stage.playing(1, &CEF)[0];
    let port = stage.port_of(renderer.slot);
    page_until(port, "typeof askAll === 'function'");
    let answers = page_value(port, "askAll()").unwrap_or_else(|problem| panic!("{problem}"));
    println!("macos engines: {NAME}: the page got {answers}");
    // A runner has a screen, so this answer and the line of the log prove that Sucrose's handler refuses. The microphone
    // and the camera are the page's to ask for (06-CONTEXT D-65 (1)); the `perm_…_capture_…` tests ask for them.
    let screen = answers["screen"].as_str().unwrap_or_default();
    assert!(
        screen.starts_with("NotAllowedError"),
        "the screen was not refused by a handler: {screen}"
    );
    let refusals = wait_until("the refusal of Sucrose's handler in the log", 10, || {
        let log = stage.slot_log(renderer.slot);
        let refusals: Vec<String> = log
            .lines()
            .filter(|line| line.contains("which is refused"))
            .map(str::to_owned)
            .collect();
        if refusals.is_empty() { Err(log) } else { Ok(refusals) }
    });
    println!("macos engines: {NAME}: refused by Sucrose's handler: {refusals:#?}");
    // A dialog that is shown answers nobody here: the read of the page would run into its time limit.
    let dialogs = page_value(
        port,
        "[alert('needle') === undefined, confirm('needle'), prompt('needle', 'text')]",
    );
    println!("macos engines: {NAME}: alert, confirm and prompt gave the page {dialogs:?}");
    assert_eq!(dialogs, Ok(json!([true, false, null])), "a dialog of the page");
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join("cef-asks.png"),
    );
    let log = stage.slot_log(renderer.slot);
    assert!(
        log.contains("Chromium does not ask why a page failed to load"),
        "Chromium's own lookup of a failed page stays on: {log}"
    );
    let helpers = helpers_of(&mut fixture, renderer.pid, &[CEF_HELPER]);
    assert!(!helpers.is_empty(), "no helper of CEF: {:?}", process_table());
    let docked = dock_entries(&helpers);
    let questions = questions_raised(renderer.pid, &folder);
    assert!(docked.is_empty(), "a helper has a Dock icon: {docked:?}");
    assert!(questions.is_empty(), "macOS asks the person something: {questions:?}");
    stage.stop();
    passed(NAME);
}

/// With a damaged CEF in `program`'s folder: the report says it is not usable, a Web theme is refused with a reason or
/// plays with another engine, a Video theme set to CEF plays with mpv, and the service goes on.
fn damaged(program: &Path, name: &str, tone: &Path) {
    let mut stage = Stage::launch(program, name, &CEF, &json!({}));
    let state = engine_state(&stage.report, &CEF).cloned();
    println!("macos engines: {name}: CEF is reported {state:?}");
    assert!(
        matches!(
            state,
            Some(EngineState::Missing { .. } | EngineState::NotLoadable { .. })
        ),
        "{name}: a damaged CEF is reported usable: {state:?}"
    );
    write_needle_web_theme(&stage.library(), "needle-web");
    write_video_theme(&stage.service, "tone-video", tone);
    let web = use_theme(&mut stage.portal, "needle-web");
    println!("macos engines: {name}: Use of a Web theme: {web:?}");
    match &web {
        UseOutcome::Applied => {}
        // The Portal words the refusal: no installed engine plays the type, or the sentence of a failure.
        UseOutcome::Refused(UseRefusal::NoEngine) => {}
        UseOutcome::Failed { reason } => assert!(!reason.is_empty(), "no reason"),
        other => panic!("{name}: a Web theme was answered {other:?}"),
    }
    stage.apply("tone-video");
    let started = wait_until("the video on another engine", PLAY_LIMIT, || {
        // The Web theme before it may have started another engine in the same slot.
        let log = stage.slot_log(0);
        last_run(&log)
            .lines()
            .find(|line| line.contains("engine started") && line.contains("engine=\"Mpv\""))
            .map(str::to_owned)
            .ok_or_else(|| format!("renderer log: {log}; service log: {}", service_log(&stage.service)))
    });
    println!("macos engines: {name}: a Video theme set to CEF: {started}");
    let log = stage.slot_log(0);
    assert!(
        !log.contains("engine=\"Cef\""),
        "CEF played although it is damaged: {log}"
    );
    println!("macos engines: {name}: fallbacks {:?}", stage.report.fallbacks);
    assert!(
        !stage.service.exits_within(Duration::from_secs(1)),
        "the service ended: {}",
        service_log(&stage.service)
    );
    stage.stop();
}

#[test]
#[ignore = "plays wallpapers from a damaged copy of the program folder; rust.yml runs it on the macOS legs"]
fn a_damaged_cef_is_reported_and_not_a_crash() {
    const NAME: &str = "a_damaged_cef_is_reported_and_not_a_crash";
    let tone = tone_video_file().unwrap_or_else(|| {
        panic!(
            "no tone video: run cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select \
             tone-video --force"
        )
    });
    let copy = ProgramCopy::new("damaged");
    let program = copy.program();
    let frameworks = copy.frameworks();

    let framework = frameworks.join("Chromium Embedded Framework.framework");
    let renamed = frameworks.join("renamed.framework");
    fs::rename(&framework, &renamed).expect("the framework can be renamed");
    damaged(&program, "damaged-framework", &tone);
    fs::rename(&renamed, &framework).expect("the framework can be renamed back");

    let helper = frameworks
        .join("Sucrose Helper.app")
        .join("Contents")
        .join("MacOS")
        .join(CEF_HELPER);
    let mode = fs::metadata(&helper).expect("the helper").permissions().mode();
    fs::set_permissions(&helper, fs::Permissions::from_mode(mode & !0o111)).expect("the mode can be set");
    damaged(&program, "damaged-helper", &tone);
    passed(NAME);
}

/// How long the first renderer a service started took from its start to its first picture, in milliseconds, by the
/// service log.
fn first_picture_after_ms(log: &str) -> f64 {
    let at = |needle: &str| {
        log.lines()
            .find(|line| line.contains(needle))
            .and_then(log_instant)
            .unwrap_or_else(|| panic!("no '{needle}' in the service log: {log}"))
    };
    log_span(at("renderer spawned"), at("a renderer shows its first frame")) * 1000.0
}

/// Prints the mean memory and processor use of the renderer `pid` of `stage`, which is the whole of a video or GIF
/// engine here, over [`PLAYER_MEASURE`].
fn measure_player(stage: &Stage, engine: &Engine, pid: u32) {
    let (before, _) = usage(&[pid]);
    let started = Instant::now();
    let mut memory = Vec::new();
    while started.elapsed() < PLAYER_MEASURE {
        thread::sleep(Duration::from_secs(2));
        memory.push(usage(&[pid]).1);
    }
    let (after, _) = usage(&[pid]);
    let cpu = (after - before) / started.elapsed().as_secs_f64() * 100.0;
    let memory = memory.iter().sum::<f64>() / memory.len() as f64;
    println!(
        "macos engines measurement {} rss {memory:.0} MB cpu {cpu:.1} % (1 process, mean of {} s){}",
        engine.short,
        PLAYER_MEASURE.as_secs(),
        stage.drawn()
    );
}

/// The report has `engine` as ready.
fn require_ready(name: &str, stage: &Stage, engine: &Engine) {
    let state = engine_state(&stage.report, engine).cloned();
    println!("macos engines: {name}: {} is reported {state:?}", engine.log_name);
    assert!(matches!(state, Some(EngineState::Ready { .. })), "{state:?}");
}

/// Sees the H.264 tone video of the theme just used on the main display, and its bar move.
fn shows_the_tone_video(
    fixture: &mut Fixture,
    display: &FixtureDisplay,
    renderer: u32,
    engine: &Engine,
    folder: &Path,
    name: &str,
) {
    shows_within(
        fixture,
        renderer,
        display,
        1,
        &tone_blocks(),
        &folder.join(format!("{name}.png")),
        engine.tolerance,
    );
    sees_the_bar_move(&folder.join(format!("{name}-moving.png")));
}

/// A Gif and a Video theme on `engine`, each on a service of its own: the report, the Video theme first, then the GIF.
/// Returns the line's ending: which renderer drew, for an engine with [`SoftGl`]. The time of libVLC's start is a warm
/// one: the player and the app step of the leg started it before. The first one is printed by `macos_player` of
/// sucrose-engine-vlc ("the first open of libVLC").
fn plays_gif_and_video(engine: &Engine, name: &str) -> String {
    let video = h264_tone();
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);

    let mut stage = Stage::start(&format!("{}-video", engine.short), engine, &json!({}));
    require_ready(name, &stage, engine);
    let folder = shot_folder(&stage.service.dir);
    write_video_theme(&stage.service, "needle-h264", &video);
    stage.apply("needle-h264");
    let renderer = stage.playing(1, engine)[0];
    if engine.soft_gl {
        println!(
            "macos engines measurement {} first start {:.0} ms (warm, to the first picture of a new service){}",
            engine.short,
            first_picture_after_ms(&service_log(&stage.service)),
            stage.drawn()
        );
    }
    measure_player(&stage, engine, renderer.pid);
    shows_the_tone_video(
        &mut fixture,
        &display,
        renderer.pid,
        engine,
        &folder,
        &format!("{}-video", engine.short),
    );
    let drawn = stage.drawn();
    println!("macos engines: {name}: the Video theme shows and moves{drawn}");
    stage.stop();

    let mut stage = Stage::start(&format!("{}-gif", engine.short), engine, &json!({}));
    let folder = shot_folder(&stage.service.dir);
    write_blinking_gif_theme(&stage.library(), "needle-gif", 10, 100);
    stage.apply("needle-gif");
    let renderer = stage.playing(1, engine)[0];
    shows_within(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(None),
        &folder.join(format!("{}-gif.png", engine.short)),
        engine.tolerance,
    );
    sees_it_move(
        &display,
        engine.tolerance,
        &folder.join(format!("{}-gif-moving.png", engine.short)),
    );
    println!("macos engines: {name}: the Gif theme shows and moves");
    stage.stop();
    drawn
}

#[test]
#[ignore = "plays a Gif and a Video theme with libVLC on the runner's desktop; rust.yml runs it on the macOS legs"]
fn libvlc_is_reported_ready_and_plays_gif_and_video() {
    const NAME: &str = "libvlc_is_reported_ready_and_plays_gif_and_video";
    let drawn = plays_gif_and_video(&VLC, NAME);
    println!("macos engines: {NAME} passed{drawn}");
}

#[test]
#[ignore = "plays a Gif and a Video theme with mpv on the runner's desktop; rust.yml runs it on the macOS legs"]
fn mpv_plays_gif_and_video() {
    const NAME: &str = "mpv_plays_gif_and_video";
    plays_gif_and_video(&MPV, NAME);
    passed(NAME);
}

#[test]
#[ignore = "plays H.264 and WebM videos with the built-in player set; rust.yml runs it on the macOS legs"]
fn the_built_in_player_plays_a_video_and_hands_a_webm_to_mpv() {
    const NAME: &str = "the_built_in_player_plays_a_video_and_hands_a_webm_to_mpv";
    // The recording starts CEF.
    earlier_questions();
    let webm = webm_fixture();
    let video = h264_tone();
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let mut stage = Stage::start("built-in-player", &BUILT_IN_PLAYER, &json!({}));
    require_ready(NAME, &stage, &BUILT_IN_PLAYER);
    let folder = shot_folder(&stage.service.dir);
    write_video_theme(&stage.service, "needle-h264", &video);
    write_needle_video_theme(&stage.library(), "needle-webm", &webm);

    stage.apply("needle-h264");
    let renderer = stage.playing(1, &BUILT_IN_PLAYER)[0];
    measure_player(&stage, &BUILT_IN_PLAYER, renderer.pid);
    shows_the_tone_video(
        &mut fixture,
        &display,
        renderer.pid,
        &BUILT_IN_PLAYER,
        &folder,
        "built-in-player-video",
    );
    let none = stage.fallbacks("a report without a fallback", |fallbacks| fallbacks.is_empty());
    println!("macos engines: {NAME}: H.264 plays with AVFoundation, fallbacks {none:?}");

    // A WebM: mpv for this run, the setting stays, and the Portal is told that the codec is why.
    stage.apply("needle-webm");
    let renderer = stage.runs(renderer.slot, &MPV);
    shows_within(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(None),
        &folder.join("built-in-player-webm-on-mpv.png"),
        MPV.tolerance,
    );
    let stored = stage.service.settings_file()["Engine"]["Video"].clone();
    assert_eq!(stored, BUILT_IN_PLAYER.setting, "the stored engine");
    let told = stage.fallbacks("the fallback of the WebM", |fallbacks| {
        fallbacks.iter().any(|fallback| fallback.kind == WallpaperType::Video)
    });
    println!("macos engines: {NAME}: the Portal was told {told:?}");
    let told = told
        .iter()
        .find(|fallback| fallback.kind == WallpaperType::Video)
        .expect("waited for");
    assert_eq!(
        (told.configured, told.playing, told.cause),
        (
            EngineType::NebulaLive,
            EngineType::MpvPlayerLive,
            FallbackCauseView::Codec
        )
    );
    let log = service_log(&stage.service);
    let why: Vec<&str> = log.lines().filter(|line| line.contains("engine fallback")).collect();
    println!("macos engines: {NAME}: {why:#?}");

    // The next H.264 theme plays with the built-in player again, and no fallback is left.
    stage.apply("needle-h264");
    let renderer = stage.runs(renderer.slot, &BUILT_IN_PLAYER);
    shows_the_tone_video(
        &mut fixture,
        &display,
        renderer.pid,
        &BUILT_IN_PLAYER,
        &folder,
        "built-in-player-video-again",
    );
    stage.fallbacks("a report without a fallback", |fallbacks| fallbacks.is_empty());
    stage.stop();
    passed(NAME);
}

#[test]
#[ignore = "plays a Gif theme with the built-in renderer under both legacy names; rust.yml runs it on the macOS legs"]
fn the_built_in_gif_renderer_plays_under_both_legacy_names() {
    const NAME: &str = "the_built_in_gif_renderer_plays_under_both_legacy_names";
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    for (at, engine) in [BUILT_IN_GIF, BUILT_IN_GIF_VEXANA].iter().enumerate() {
        let mut stage = Stage::start(engine.short, engine, &json!({}));
        require_ready(NAME, &stage, engine);
        let folder = shot_folder(&stage.service.dir);
        write_blinking_gif_theme(&stage.library(), "needle-gif", 10, 100);
        stage.apply("needle-gif");
        let renderer = stage.playing(1, engine)[0];
        if at == 0 {
            measure_player(&stage, engine, renderer.pid);
        }
        shows(
            &mut fixture,
            renderer.pid,
            &display,
            1,
            &quadrant_blocks(None),
            &folder.join(format!("{}.png", engine.short)),
        );
        sees_it_move(
            &display,
            engine.tolerance,
            &folder.join(format!("{}-moving.png", engine.short)),
        );
        let stored = stage.service.settings_file()["Engine"]["Gif"].clone();
        assert_eq!(stored, engine.setting, "the stored engine");
        println!(
            "macos engines: {NAME}: a Gif theme set to {} shows and moves",
            engine.setting
        );
        stage.stop();
    }
    passed(NAME);
}

/// With a damaged libVLC in `program`'s folder: the report does not call it ready, a Video theme set to it plays with mpv
/// for this run, the Portal is told, and no renderer starts libVLC or crashes.
fn damaged_vlc(program: &Path, name: &str, video: &Path) {
    // mpv plays here and libVLC never starts, so the library that is inserted for libVLC stays out.
    let as_it_is = Engine { soft_gl: false, ..VLC };
    let mut stage = Stage::launch(program, name, &as_it_is, &json!({}));
    let state = engine_state(&stage.report, &VLC).cloned();
    println!("macos engines: {name}: libVLC is reported {state:?}");
    assert!(
        matches!(
            state,
            Some(EngineState::Missing { .. } | EngineState::NotLoadable { .. })
        ),
        "{name}: a damaged libVLC is reported usable: {state:?}"
    );
    write_video_theme(&stage.service, "needle-h264", video);
    stage.apply("needle-h264");
    let renderer = stage.runs(0, &MPV);
    let told = stage.fallbacks("the fallback of libVLC", |fallbacks| {
        fallbacks.iter().any(|fallback| {
            (fallback.kind, fallback.configured, fallback.playing, fallback.cause)
                == (
                    WallpaperType::Video,
                    EngineType::VlcPlayerLive,
                    EngineType::MpvPlayerLive,
                    FallbackCauseView::Unavailable,
                )
        })
    });
    let log = service_log(&stage.service);
    let why: Vec<&str> = log.lines().filter(|line| line.contains("engine fallback")).collect();
    println!("macos engines: {name}: renderer {renderer:?} plays with mpv, told {told:?}, {why:#?}");
    assert!(!why.is_empty(), "no line says why: {log}");
    let renderer_log = stage.slot_log(0);
    assert!(
        !renderer_log.contains("engine=\"Vlc\""),
        "libVLC was started although it is damaged: {renderer_log}"
    );
    assert!(
        !stage.service.exits_within(Duration::from_secs(1)),
        "the service ended: {}",
        service_log(&stage.service)
    );
    stage.stop();
}

#[test]
#[ignore = "plays a video from a copy of the program folder with a damaged libVLC; rust.yml runs it on the macOS legs"]
fn a_damaged_libvlc_falls_back_and_says_why() {
    const NAME: &str = "a_damaged_libvlc_falls_back_and_says_why";
    let video = h264_tone();
    let copy = ProgramCopy::new("damaged-vlc");
    let program = copy.program();
    let vlc = copy.0.join("vlc");

    let core = vlc.join("libvlccore.dylib");
    let renamed = vlc.join("core.renamed");
    fs::rename(&core, &renamed).expect("the core library can be renamed");
    damaged_vlc(&program, "vlc-without-core", &video);
    fs::rename(&renamed, &core).expect("the core library can be renamed back");

    let plugins = vlc.join("plugins");
    let renamed = vlc.join("plugins.renamed");
    fs::rename(&plugins, &renamed).expect("the plugins can be renamed");
    fs::create_dir(&plugins).expect("an empty plugins folder can be made");
    damaged_vlc(&program, "vlc-without-plugins", &video);
    fs::remove_dir(&plugins).expect("the empty plugins folder can be removed");
    fs::rename(&renamed, &plugins).expect("the plugins can be renamed back");

    let library = vlc.join("libvlc.dylib");
    let mode = fs::metadata(&library).expect("the library").permissions().mode();
    fs::set_permissions(&library, fs::Permissions::from_mode(0o000)).expect("the mode can be set");
    assert!(
        fs::File::open(&library).is_err(),
        "the library can still be read, so this form proves nothing"
    );
    damaged_vlc(&program, "vlc-unreadable", &video);
    fs::set_permissions(&library, fs::Permissions::from_mode(mode)).expect("the mode can be set back");
    passed(NAME);
}

/// The points of `display` (bounds) and their colours when the tone video, 1280 x 720, is placed over `union` as
/// `stretch` says: red left of its middle and blue right of it. Points near the middle and near the moving bar at its
/// bottom are left out. The outer points tell a black bar at a side of the union.
fn tone_span_blocks(display: [f64; 4], union: [f64; 4], stretch: Stretch) -> Vec<Block> {
    let (width, height) = (union[2] / 1280.0, union[3] / 720.0);
    let (width, height) = match stretch {
        Stretch::Fill => (width, height),
        _ => (width.max(height), width.max(height)),
    };
    let (width, height) = (1280.0 * width, 720.0 * height);
    let (left, top) = ((union[2] - width) / 2.0, (union[3] - height) / 2.0);
    let mut blocks = Vec::new();
    for x in [0.03, 0.25, 0.5, 0.75, 0.97] {
        for y in [0.2, 0.35, 0.5, 0.65, 0.75] {
            let u = (display[0] + x * display[2] - union[0] - left) / width;
            let v = (display[1] + y * display[3] - union[1] - top) / height;
            if (u - 0.5).abs() < 0.03 || v > 0.85 {
                continue;
            }
            let rgb = if u < 0.5 { [255, 0, 0] } else { [0, 0, 255] };
            blocks.push(Block { x, y, rgb });
        }
    }
    blocks
}

/// Waits until a renderer of `engine` runs on each of the two displays, and returns each with its display and the number
/// `screencapture` counts it as.
fn on_both_displays(fixture: &mut Fixture, stage: &Stage, engine: &Engine) -> Vec<(u32, FixtureDisplay, Renderer)> {
    let renderers = stage.playing(2, engine);
    let displays = ordered(fixture);
    assert_eq!(displays.len(), 2, "{displays:?}");
    (1..)
        .zip(&displays)
        .map(|(number, display)| {
            let monitor = format!("CGDisplay{}", display.id);
            let renderer = renderers
                .iter()
                .copied()
                .find(|renderer| stage.monitor_of(renderer.slot) == monitor)
                .unwrap_or_else(|| panic!("no renderer for {monitor} among {renderers:?}"));
            (number, *display, renderer)
        })
        .collect()
}

/// One picture across both displays on `engine`, with the theme `write` makes: each display has to show its own part, as
/// `blocks` says from its bounds and the union's.
fn spans(
    fixture: &mut Fixture,
    engine: &Engine,
    stretch: Stretch,
    write: impl FnOnce(&Stage) -> &'static str,
    blocks: impl Fn([f64; 4], [f64; 4]) -> Vec<Block>,
) {
    let name = format!("{}-span-{}", engine.short, stretch.legacy_name());
    let mut stage = Stage::start(
        &name,
        engine,
        &json!({ "Engine": { "DisplayScreenType": "SpanAcross", "StretchType": stretch.legacy_name() } }),
    );
    let theme = write(&stage);
    stage.apply(theme);
    let shown = on_both_displays(fixture, &stage, engine);
    let union = union_bounds(&shown.iter().map(|(_, display, _)| *display).collect::<Vec<_>>());
    let folder = shot_folder(&stage.service.dir);
    for (number, display, renderer) in &shown {
        let blocks = blocks(display.bounds, union);
        assert!(
            blocks.len() >= 6,
            "too few points to tell the part of CGDisplay{}: {blocks:?}",
            display.id
        );
        let path = folder.join(format!("{name}-{number}.png"));
        shows_within(
            fixture,
            renderer.pid,
            display,
            *number,
            &blocks,
            &path,
            engine.tolerance,
        );
    }
    assert_ne!(
        blocks(shown[0].1.bounds, union),
        blocks(shown[1].1.bounds, union),
        "the two parts of the picture do not differ"
    );
    println!(
        "macos engines: {name}: each of the two displays shows its part of {union:?} with {}{}",
        stretch.legacy_name(),
        stage.drawn()
    );
    stage.stop();
}

/// The size of the striped pictures: the pixels of the virtual 2x display.
const STRIPES: (u32, u32) = (3840, 2160);

/// A Gif theme of `frames` equal pictures of upright black and white stripes, each one pixel wide. Drawn with one pixel of
/// the file on each pixel of the 2x display they stay black and white; drawn at one pixel per point and enlarged they
/// turn grey.
fn write_striped_gif_theme(library: &Path, name: &str, frames: usize) {
    let picture = image::RgbaImage::from_fn(STRIPES.0, STRIPES.1, |x, _| {
        let level = if x % 2 == 0 { 0 } else { 255 };
        image::Rgba([level, level, level, 255])
    });
    write_gif_theme_of(library, name, std::iter::repeat_n(&picture, frames), 250);
}

/// The share of neighbouring pixels that differ by more than 128, in the middle half of the width and fifth of the height
/// of the picture at `path`.
fn stripe_share(path: &Path) -> Result<f64, String> {
    let picture = image::open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .to_luma8();
    let (width, height) = picture.dimensions();
    let at = |share: f64, size: u32| (share * f64::from(size)) as u32;
    let (mut sharp, mut pairs) = (0_u64, 0_u64);
    for y in at(0.4, height)..at(0.6, height) {
        for x in at(0.25, width)..at(0.75, width) {
            let (here, next) = (picture.get_pixel(x, y).0[0], picture.get_pixel(x + 1, y).0[0]);
            sharp += u64::from(here.abs_diff(next) > 128);
            pairs += 1;
        }
    }
    if pairs == 0 {
        return Err(format!("no pixel in {}", path.display()));
    }
    Ok(sharp as f64 / pairs as f64)
}

/// The striped picture on `engine`: the 2x display has to show its stripes, which it can only with one pixel drawn for
/// each of its own, twice the points in each direction. Returns which renderer drew, as [`Stage::drawn`].
fn draws_every_pixel(fixture: &mut Fixture, engine: &Engine, frames: usize) -> String {
    let name = format!("{}-sharp", engine.short);
    let mut stage = Stage::start(&name, engine, &json!({ "Engine": { "StretchType": "Fill" } }));
    write_striped_gif_theme(&stage.library(), "needle-stripes", frames);
    stage.apply("needle-stripes");
    let shown = on_both_displays(fixture, &stage, engine);
    let (number, display, renderer) = *shown
        .iter()
        .find(|(_, display, _)| display.scale == 2.0)
        .unwrap_or_else(|| panic!("no 2x display among {shown:?}"));
    let folder = shot_folder(&stage.service.dir);
    let path = folder.join(format!("{name}.png"));
    let share = wait_until(
        &format!("the stripes of {} on the 2x display", engine.log_name),
        PICTURE_LIMIT,
        || {
            if let Some(problem) = screenshot_problem("macos engines", number, &path) {
                return Err(problem);
            }
            let share = stripe_share(&path)?;
            if share > 0.9 {
                Ok(share)
            } else {
                Err(format!(
                    "{share:.3} of the neighbouring pixels differ; renderer {} questions {:?}: {}",
                    renderer.pid,
                    question_windows(),
                    stage.slot_log(renderer.slot)
                ))
            }
        },
    );
    let size = image::image_dimensions(&path).expect("the screenshot's size");
    let drawn = stage.drawn();
    println!(
        "macos engines: {name}: screenshot {size:?} pixels of {:?} points at {}x, {share:.3} of the neighbouring pixels \
         differ{drawn}",
        display.bounds, display.scale
    );
    assert_eq!(size, STRIPES, "the screenshot of the 2x display");
    stage.stop();
    drawn
}

#[test]
#[ignore = "plays libVLC, the built-in player and the GIF renderer over two displays, one of them a virtual 2x one"]
fn the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span() {
    const NAME: &str = "the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span";
    if !full_set(NAME) {
        return;
    }
    let video = h264_tone();
    let mut fixture = Fixture::start();
    add_display(&mut fixture, 2);
    let tone = |stage: &Stage| {
        write_video_theme(&stage.service, "needle-h264", &video);
        "needle-h264"
    };

    // libVLC sizes its picture from the whole picture of a Span, or Fill and UniformToFill would leave black bars.
    for stretch in [Stretch::Fill, Stretch::UniformToFill] {
        spans(&mut fixture, &VLC, stretch, tone, |display, union| {
            tone_span_blocks(display, union, stretch)
        });
    }
    spans(
        &mut fixture,
        &BUILT_IN_PLAYER,
        Stretch::UniformToFill,
        tone,
        |display, union| tone_span_blocks(display, union, Stretch::UniformToFill),
    );
    spans(
        &mut fixture,
        &BUILT_IN_GIF,
        Stretch::Fill,
        |stage| {
            write_needle_span_gif_theme(&stage.library(), "needle-span");
            "needle-span"
        },
        span_blocks,
    );

    let drawn = draws_every_pixel(&mut fixture, &VLC, 4);
    draws_every_pixel(&mut fixture, &BUILT_IN_GIF, 1);

    // The built-in player's layer is placed at the scale of its display; its video layer is composed by macOS from the
    // video's own pixels.
    let mut stage = Stage::start("built-in-player-sharp", &BUILT_IN_PLAYER, &json!({}));
    write_video_theme(&stage.service, "needle-h264", &video);
    stage.apply("needle-h264");
    for (_, display, renderer) in on_both_displays(&mut fixture, &stage, &BUILT_IN_PLAYER) {
        let scale = format!("scale={:?}", display.scale);
        let line = wait_until(&format!("the fit of the video at {scale}"), PICTURE_LIMIT, || {
            let log = stage.slot_log(renderer.slot);
            log.lines()
                .rfind(|line| line.contains("avfoundation fit") && line.contains(&scale))
                .map(str::to_owned)
                .ok_or(log)
        });
        println!("macos engines: {NAME}: CGDisplay{}: {line}", display.id);
    }
    stage.stop();

    remove_display(&mut fixture);
    println!("macos engines: {NAME} passed{drawn}");
}

/// A Gif theme of one picture with the quadrants and the arrived centre, as [`span_blocks`] reads it.
fn write_needle_span_gif_theme(library: &Path, name: &str) {
    let picture = image::RgbaImage::from_fn(1280, 720, |x, y| {
        let quadrant = usize::from(x >= 640) + 2 * usize::from(y >= 360);
        let centre = (512..768).contains(&x) && (288..432).contains(&y);
        let [red, green, blue] = if centre { ARRIVED } else { QUADRANTS[quadrant] };
        image::Rgba([red, green, blue, 255])
    });
    write_gif_theme_of(library, name, std::iter::once(&picture), 100);
}

/// Opens `Sucrose.app` and ends the Portal it opens, so that the test can connect in its place.
fn open_and_end_the_portal(app: &AppUnderTest) {
    app.open_and_wait();
    // The service opens the Portal a moment after it looked for the engines. Without the wait for its window this test
    // would end none, and the Portal would then answer in its place or lie over the wallpaper.
    app.portal_window(45);
    app.end_portal();
    app.wait_service_log("engines detected", PAGE_LIMIT)
        .unwrap_or_else(|problem| panic!("{problem}"));
}

/// Uses the theme `folder` as the Portal does.
fn use_in_app(app: &AppUnderTest, folder: &str) {
    let events = app.session(
        "use a needle theme",
        Some(PortalRequest::Use {
            folder: folder.to_owned(),
        }),
        |event| matches!(event, PortalEvent::UseResult { .. }),
    );
    let applied = events.as_ref().is_ok_and(|events| {
        events.iter().any(|event| {
            matches!(
                event,
                PortalEvent::UseResult {
                    outcome: UseOutcome::Applied,
                    ..
                }
            )
        })
    });
    assert!(applied, "the theme was not applied: {events:?}");
}

/// Puts the sections of `sections` into the settings the app test seeded, before the app is opened.
fn add_app_settings(app: &AppUnderTest, sections: &Value) {
    let path = app.data.join("Setting").join("Sucrose.json");
    let mut settings: Value =
        serde_json::from_slice(&fs::read(&path).expect("the seeded settings")).expect("the settings are JSON");
    for (section, value) in sections.as_object().into_iter().flatten() {
        settings[section] = value.clone();
    }
    fs::write(
        &path,
        serde_json::to_vec_pretty(&settings).expect("the settings encode"),
    )
    .expect("the settings can be written");
}

/// Ends the app as the setup does and requires its renderer to have ended in order, with none crashed.
fn close_the_app(app: &mut AppUnderTest) {
    app.end_portal();
    app.close();
    let ended = end_problem(&app.log("Renderer-"));
    app.check(ended.is_none(), || format!("{ended:?}"));
    let crashed = crashes(&app.service_log());
    app.check(crashed == 0, || {
        format!("{crashed} renderers crashed and were started again")
    });
}

/// Asks the running service to open the Portal on `page`, as a launcher does, and asks again for up to 10 s while the
/// answer names a Portal that has left ([`names_a_portal_that_left`]): then none was opened.
fn open_portal_page(app: &AppUnderTest, page: PortalPage) {
    let endpoint = service_endpoint_for(None).expect("the endpoint of the user").name;
    wait_until("Portal for the page", 10, || {
        let (sender, answer) = mpsc::channel();
        let endpoint = endpoint.clone();
        thread::spawn(move || {
            let reply = connect(&endpoint).and_then(|mut connection| {
                connection.send(&ToService::Launch(Launch::OpenPortal { page: Some(page) }))?;
                connection.recv::<LaunchReply>()
            });
            let _ = sender.send(reply.map_err(|error| error.to_string()));
        });
        let reply = answer.recv_timeout(Duration::from_secs(30));
        println!("macos engines: the request for the Portal's {page:?} page was answered {reply:?}");
        let Ok(Ok(reply @ (LaunchReply::Opened | LaunchReply::PortalRunning { .. }))) = reply else {
            panic!("{reply:?}");
        };
        if names_a_portal_that_left(&reply, &app.pids(Program::Portal)) {
            Err(format!("{reply:?}, which is no running Portal"))
        } else {
            Ok(())
        }
    });
}

/// `Sucrose.app`'s renderer is the program inside the bundle, so App Transport Security reads the bundle's `Info.plist`.
/// The address has a domain name, to which it applies.
#[test]
#[ignore = "opens the installed Sucrose.app; rust.yml runs it by name in the app step, with CI=true and SUCROSE_APP_TEST=1"]
fn the_app_opens_an_http_address_in_wkwebview() {
    const NAME: &str = "the_app_opens_an_http_address_in_wkwebview";
    let resolved: Vec<_> = (HTTP_HOST, 80_u16)
        .to_socket_addrs()
        .map(Iterator::collect)
        .unwrap_or_default();
    println!("macos engines: {NAME}: {HTTP_HOST} is {resolved:?}");
    assert!(
        !resolved.is_empty() && resolved.iter().all(|address| address.ip().is_loopback()),
        "{HTTP_HOST} does not name this runner: the app step of rust.yml adds it to /etc/hosts: {resolved:?}"
    );
    let mut app = AppUnderTest::new(NAME, evidence_dir());
    let plist = Path::new(common::macos::APP).join("Contents").join("Info.plist");
    let (read, said) = run_tool(
        "/usr/bin/plutil",
        &[
            "-extract",
            "NSAppTransportSecurity.NSAllowsArbitraryLoadsInWebContent",
            "raw",
            &plist.to_string_lossy(),
        ],
    );
    println!(
        "macos engines: {NAME}: NSAllowsArbitraryLoadsInWebContent is {}",
        said.trim()
    );
    app.check(read && said.trim() == "true", || {
        format!("the app's Info.plist: {said}")
    });
    add_app_settings(&app, &json!({ "Engine": { "Url": WEBKIT.setting } }));
    let server = WebServer::start();
    server.put("/url", "text/html", url_page());
    let address = server.url("/url").replace("127.0.0.1", HTTP_HOST);
    needle_theme(&app.data.join("Library"), "needle-url", 1, &address);
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);

    open_and_end_the_portal(&app);
    use_in_app(&app, "needle-url");
    wait_until("a WKWebView page in Sucrose.app", PLAY_LIMIT, || {
        let log = app.log("Renderer-");
        if log.contains("engine=\"WebKit\"") && log.contains("page loaded") {
            Ok(())
        } else {
            Err(format!("renderer log: {log}"))
        }
    });
    let (query, _) = wait_until("the page's word that it is shown", PAGE_LIMIT, || {
        server.posted("url-shown").ok_or_else(|| app.log("Renderer-"))
    });
    println!("macos engines: {NAME}: the page at {HTTP_HOST} said {query}");
    let renderer = connected_renderer(&app.service_log()).expect("a connected renderer");
    let folder = app.evidence.clone().unwrap_or_else(|| app.data.join("shots"));
    shows(
        &mut fixture,
        renderer,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join("wkwebview-app-url.png"),
    );
    close_the_app(&mut app);
    app.passed();
    passed(NAME);
}

/// How far the Wallpaper page of the Portal is scrolled, in points, to show the engine rows, and the Web Engine Settings
/// group below them: its WKWebView row with the note and the disabled SmartScreen row under it. From the pictures of CI
/// run 51744907037, where 2080 had passed the WKWebView row, and 140 more for the two notes that stand under Interaction
/// Method on a runner since 06-69: the installed app has no Accessibility there, and the setting about a click on the
/// wallpaper has no value, which counts as `Always`.
const TO_ENGINE_ROWS: i32 = 1470;
const TO_WEB_ENGINE_GROUP: i32 = 1900;

/// The pictures the maintainer looks at (evidence V5): the Wallpaper page of the Portal of this Mac, in the light theme.
#[test]
#[ignore = "opens the installed Sucrose.app; rust.yml runs it by name in the app step, with CI=true and SUCROSE_APP_TEST=1"]
fn the_app_shows_the_engines_of_this_mac() {
    const NAME: &str = "the_app_shows_the_engines_of_this_mac";
    let mut app = AppUnderTest::new(NAME, evidence_dir());
    add_app_settings(
        &app,
        &json!({
            "Engine": { "Web": WEBKIT.setting, "Url": WEBKIT.setting, "YouTube": WEBKIT.setting },
            "Portal": { "ThemeMode": "Light" },
        }),
    );
    let mut fixture = Fixture::start();
    open_and_end_the_portal(&app);
    let log = app.service_log();
    let detected = log
        .lines()
        .find(|line| line.contains("engines detected"))
        .unwrap_or_default();
    println!("macos engines: {NAME}: {detected}");
    app.check(detected.contains("os_web_view=Installed"), || {
        "the service does not report WKWebView as ready".to_owned()
    });

    open_portal_page(&app, PortalPage::Wallpaper);
    let portal = app.portal_window(45).expect("the Portal shows its Wallpaper page");
    let window = window_server_windows(portal)
        .into_iter()
        .find(|window| window.layer == 0 && window.onscreen && window.bounds[2] > 300.0 && window.bounds[3] > 200.0)
        .expect("the Portal's window");
    // The window is there before the page has its settings and the engine report.
    thread::sleep(Duration::from_secs(5));
    let folder = app.evidence.clone().unwrap_or_else(|| app.data.join("shots"));
    let capture = |name: &str| {
        let path = folder.join(name);
        if let Some(problem) = screenshot_problem("macos engines", 1, &path) {
            panic!("{problem}");
        }
        path
    };
    // Right of the sidebar, in the lower half.
    let at = (
        (window.bounds[0] + window.bounds[2] * 0.65) as i32,
        (window.bounds[1] + window.bounds[3] * 0.6) as i32,
    );
    // Answers whether macOS lets the fixture post events; without that right it drops them and says nothing.
    let mut scroll = |points: i32| {
        let answer = fixture.expect(&format!("scroll {} {} {points}", at.0, at.1), "scrolled");
        println!("macos engines: {NAME}: scroll by {points}: {answer}");
        thread::sleep(Duration::from_secs(2));
        answer == "access=true"
    };
    let top = capture("portal-wallpaper-top.png");
    let mut granted = scroll(-TO_ENGINE_ROWS);
    let rows = capture("portal-wallpaper-1.png");
    granted &= scroll(TO_ENGINE_ROWS - TO_WEB_ENGINE_GROUP);
    let group = capture("portal-wallpaper-2.png");
    granted &= scroll(-5000);
    capture("portal-wallpaper-bottom.png");
    if !granted {
        println!(
            "macos engines: {NAME}: this image grants no posted events, so nothing has to scroll and the pictures may \
             show the top of the page only"
        );
    }
    for (from, to, what) in [
        (&top, &rows, "the engine rows"),
        (&rows, &group, "the Web Engine Settings"),
    ] {
        let changed = picture_change(from, to).unwrap_or_else(|problem| panic!("{problem}"));
        println!("macos engines: {NAME}: scrolling to {what} changed {changed:.3} of the middle");
        app.check(!granted || changed >= 0.02, || {
            format!("the scroll to {what} did not move the page: {changed:.4} changed")
        });
    }
    app.end_portal();
    app.close();
    app.passed();
    passed(NAME);
}

#[test]
#[ignore = "opens the installed Sucrose.app; rust.yml runs it by name in the app step, with CI=true and SUCROSE_APP_TEST=1"]
fn the_app_plays_a_web_theme_with_cef() {
    const NAME: &str = "the_app_plays_a_web_theme_with_cef";
    let mut app = AppUnderTest::new(NAME, evidence_dir());
    let frameworks = Path::new(common::macos::APP).join("Contents").join("Frameworks");
    bundle_facts(&frameworks);
    let (verified, said) = run_tool(
        "/usr/bin/codesign",
        &["--verify", "--deep", "--strict", "--verbose=2", common::macos::APP],
    );
    println!("macos engines: {NAME}: codesign --verify: {verified} {said}");
    app.check(verified, || format!("the app's signature does not verify: {said}"));
    write_needle_web_theme(&app.data.join("Library"), "needle-web");
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);

    earlier_questions();
    open_and_end_the_portal(&app);
    use_in_app(&app, "needle-web");
    wait_until("a CEF page in Sucrose.app", PLAY_LIMIT, || {
        let log = app.log("Renderer-");
        if log.contains("engine=\"Cef\"") && log.contains("page loaded") {
            Ok(())
        } else {
            Err(format!("renderer log: {log}"))
        }
    });
    let renderer = connected_renderer(&app.service_log()).expect("a connected renderer");
    let folder = app.evidence.clone().unwrap_or_else(|| app.data.join("shots"));
    shows(
        &mut fixture,
        renderer,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join("cef-app-web.png"),
    );
    let helpers = helpers_of(&mut fixture, renderer, &[CEF_HELPER]);
    app.check(!helpers.is_empty(), || {
        format!("no helper of CEF: {:?}", process_table())
    });
    for pid in helpers.iter().chain([&renderer]) {
        println!(
            "macos engines: {NAME}: process {pid}: {}",
            fixture.send(&format!("responsible {pid}"))
        );
    }
    let docked = dock_entries(&helpers);
    app.check(docked.is_empty(), || format!("a helper has a Dock icon: {docked:?}"));
    let questions = questions_raised(renderer, &folder);
    app.check(questions.is_empty(), || {
        format!("macOS asks the person something: {questions:?}")
    });

    app.end_portal();
    app.close();
    let gone = wait_seen("end of CEF's helpers", HELPER_END_LIMIT, || {
        let alive: Vec<u32> = helpers.iter().copied().filter(|pid| process_alive(*pid)).collect();
        if alive.is_empty() {
            Ok(())
        } else {
            Err(format!("{alive:?}"))
        }
    });
    app.check(gone.is_ok(), || format!("{gone:?}"));
    let ended = end_problem(&app.log("Renderer-"));
    app.check(ended.is_none(), || format!("{ended:?}"));
    let crashed = crashes(&app.service_log());
    app.check(crashed == 0, || {
        format!("{crashed} renderers crashed and were started again")
    });
    app.passed();
    passed(NAME);
}

/// Starts the program inside `Sucrose.app` itself, with the library of `soft_gl` inserted and its standard error in
/// `stderr`: `open` starts an app through LaunchServices, which does not hand it the variables of the test.
fn start_app_program(soft_gl: &SoftGl, stderr: &Path) -> Child {
    let program = Path::new(APP).join("Contents").join("MacOS").join("sucrose");
    let folder = stderr.parent().expect("the file lies in a folder");
    fs::create_dir_all(folder).expect("the folder of the standard error can be created");
    let (variable, library) = soft_gl.variable();
    Command::new(&program)
        .env(variable, library)
        .env("SUCROSE_LOG", LOG_FILTER)
        // cargo sets it for a test: the app must find its libraries in its own folders only.
        .env_remove("DYLD_FALLBACK_LIBRARY_PATH")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(stderr).expect("the file of the standard error can be created"))
        .spawn()
        .unwrap_or_else(|error| panic!("cannot start {}: {error}", program.display()))
}

/// Waits until a renderer's log of the app holds `needle`, and returns the line.
fn app_renderer_line(app: &AppUnderTest, needle: &str) -> String {
    wait_until(&format!("'{needle}' in a renderer log"), PLAY_LIMIT, || {
        let log = app.log("Renderer-");
        log.lines()
            .find(|line| line.contains(needle))
            .map(str::to_owned)
            .ok_or_else(|| format!("renderer log: {log}"))
    })
}

#[test]
#[ignore = "opens the installed Sucrose.app; rust.yml runs it by name in the app step, with CI=true and SUCROSE_APP_TEST=1"]
fn the_app_plays_with_libvlc_and_the_built_in_player() {
    const NAME: &str = "the_app_plays_with_libvlc_and_the_built_in_player";
    let video = h264_tone();
    let soft_gl = SoftGl::build("macos-engines-app");
    let mut app = AppUnderTest::new(NAME, evidence_dir());
    add_app_settings(&app, &json!({ "Engine": { "Video": VLC.setting } }));
    let theme = needle_theme(&app.data.join("Library"), "needle-h264", 3, "clip.mp4");
    fs::copy(&video, theme.join("clip.mp4")).expect("the video can be copied");
    let folder = app.evidence.clone().unwrap_or_else(|| app.data.join("shots"));
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);

    // libVLC out of the app's own Frameworks. The program is started directly, for the inserted library.
    let stderr = folder.join("libvlc-app-stderr.txt");
    let mut started = start_app_program(&soft_gl, &stderr);
    app.wait_service();
    app.portal_window(45);
    app.end_portal();
    app.wait_service_log("engines detected", PAGE_LIMIT)
        .unwrap_or_else(|problem| panic!("{problem}"));
    use_in_app(&app, "needle-h264");
    app_renderer_line(&app, "engine=\"Vlc\"");
    let loaded = app_renderer_line(&app, "loaded libVLC");
    println!("macos engines: {NAME}: {loaded}");
    app.check(loaded.contains("Frameworks/vlc/libvlc.dylib"), || {
        format!("libVLC was not loaded from the app's Frameworks: {loaded}")
    });
    let renderer = connected_renderer(&app.service_log()).expect("a connected renderer");
    shows_the_tone_video(&mut fixture, &display, renderer, &VLC, &folder, "libvlc-app");
    let drawn = drawn_by(&stderr);
    close_the_app(&mut app);
    let ended = started.wait();
    println!("macos engines: {NAME}: the service of the app ended: {ended:?}");

    // The built-in player, the app opened as a person opens it.
    add_app_settings(&app, &json!({ "Engine": { "Video": BUILT_IN_PLAYER.setting } }));
    open_and_end_the_portal(&app);
    use_in_app(&app, "needle-h264");
    app_renderer_line(&app, "engine=\"AVFoundation\"");
    app_renderer_line(&app, "avfoundation first frame");
    let renderer = connected_renderer(&app.service_log()).expect("a connected renderer");
    shows_the_tone_video(
        &mut fixture,
        &display,
        renderer,
        &BUILT_IN_PLAYER,
        &folder,
        "built-in-player-app",
    );
    close_the_app(&mut app);
    app.passed();
    println!("macos engines: {NAME} passed (libVLC drawn by {drawn})");
}

#[test]
#[ignore = "opens the installed Sucrose.app; rust.yml runs it by name in the app step, with CI=true and SUCROSE_APP_TEST=1"]
fn the_app_says_why_a_webm_plays_with_mpv() {
    const NAME: &str = "the_app_says_why_a_webm_plays_with_mpv";
    // Recorded by a scratch service of its own before the app is there.
    let webm = webm_fixture();
    let mut app = AppUnderTest::new(NAME, evidence_dir());
    add_app_settings(
        &app,
        &json!({
            "Engine": { "Video": BUILT_IN_PLAYER.setting },
            "Portal": { "ThemeMode": "Light" },
        }),
    );
    write_needle_video_theme(&app.data.join("Library"), "needle-webm", &webm);
    let folder = app.evidence.clone().unwrap_or_else(|| app.data.join("shots"));
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);

    open_and_end_the_portal(&app);
    use_in_app(&app, "needle-webm");
    app_renderer_line(&app, "engine=\"Mpv\"");
    let renderer = connected_renderer(&app.service_log()).expect("a connected renderer");
    shows_within(
        &mut fixture,
        renderer,
        &display,
        1,
        &quadrant_blocks(None),
        &folder.join("webm-app-on-mpv.png"),
        MPV.tolerance,
    );
    let events = app.session(
        "the fallback in the engine report",
        Some(PortalRequest::DetectEngines),
        |event| matches!(event, PortalEvent::Engines(report) if !report.fallbacks.is_empty()),
    );
    let told: Vec<FallbackView> = events
        .unwrap_or_else(|problem| panic!("{problem}"))
        .into_iter()
        .filter_map(|event| match event {
            PortalEvent::Engines(report) => Some(report.fallbacks),
            _ => None,
        })
        .flatten()
        .collect();
    println!("macos engines: {NAME}: the Portal is told {told:?}");
    app.check(
        told.iter().any(|fallback| {
            fallback.cause == FallbackCauseView::Codec && fallback.playing == EngineType::MpvPlayerLive
        }),
        || format!("no fallback for the codec: {told:?}"),
    );

    // A Portal that opens now raises the toast of the fallback that runs; it stays 12 s.
    open_portal_page(&app, PortalPage::Wallpaper);
    app.portal_window(45).expect("the Portal shows its Wallpaper page");
    thread::sleep(Duration::from_secs(4));
    if let Some(problem) = screenshot_problem("macos engines", 1, &folder.join("portal-codec-toast.png")) {
        panic!("{problem}");
    }
    app.end_portal();
    close_the_app(&mut app);
    app.passed();
    passed(NAME);
}

/// The six engines of macOS, in the order the tests of 06-47 take them.
const EVERY_ENGINE: [&Engine; 6] = [&MPV, &VLC, &BUILT_IN_PLAYER, &BUILT_IN_GIF, &CEF, &WEBKIT];

/// The name of `engine` in the measurement lines of 06-47.
fn measured_name(engine: &Engine) -> &'static str {
    match engine.engine_type {
        EngineType::NebulaLive => "avfoundation",
        EngineType::XavierLive => "gif",
        _ => engine.short,
    }
}

/// Runs `one` for each of the six engines, also after one that failed, each with a fixture of its own, whose end takes the
/// window and the display of a failed engine away. Fails at the end with every engine that did.
fn for_every_engine(test: &str, one: impl Fn(&mut Fixture, &Engine)) {
    let mut failed = Vec::new();
    run_each(
        &EVERY_ENGINE,
        |engine| one(&mut Fixture::start(), engine),
        |engine, said| {
            let name = measured_name(engine);
            println!("macos engines: {test}: {name} failed: {said}");
            failed.push(format!("{name}: {said}"));
            // A virtual display that went with its fixture must not count as one for the next engine.
            if let Err(problem) = displays_rest(&mut Fixture::start(), 1) {
                println!("macos engines: after {name} failed: {problem}");
            }
        },
    );
    assert!(
        failed.is_empty(),
        "{test}: {} of {} engines failed: {failed:#?}",
        failed.len(),
        EVERY_ENGINE.len()
    );
    passed(test);
}

/// How long the covering window of the cover test stays.
const COVERED: Duration = Duration::from_secs(20);

/// The line of the platform that says a process holds the activity of a playing wallpaper (D-087).
const ACTIVITY_BEGAN: &str = "the playing activity began";

/// Milliseconds since the Unix epoch: the clock a page reads with `Date.now()`.
fn unix_ms() -> u64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("a clock after 1970");
    u64::try_from(since.as_millis()).expect("a time that fits")
}

/// The page of the cover test: each frame fills it with the step the wall clock gives, it counts its frames and the runs
/// of a 50 ms timer by the second, and twice a second it posts the counts of the last 90 s with the changes of
/// `document.visibilityState`.
fn counting_page() -> Vec<u8> {
    let colours = STEPS
        .map(|[red, green, blue]| format!("'rgb({red},{green},{blue})'"))
        .join(",");
    let script = format!(
        "const colours=[{colours}],buckets={{}},states=[];\
         function count(kind){{const second=Math.floor(Date.now()/1000);\
         (buckets[second]||(buckets[second]={{f:0,t:0}}))[kind]++;}}\
         function draw(){{count('f');\
         document.body.style.background=colours[Math.floor(Date.now()/{STEP_MS})%8];requestAnimationFrame(draw);}}\
         requestAnimationFrame(draw);setInterval(()=>count('t'),50);\
         document.addEventListener('visibilitychange',()=>states.push([Date.now(),document.visibilityState]));\
         setInterval(()=>{{const now=Math.floor(Date.now()/1000);\
         for(const second of Object.keys(buckets)){{if(second<now-90){{delete buckets[second];}}}}\
         fetch('/post/counts',{{method:'POST',body:JSON.stringify({{buckets,states}})}});}},500);"
    );
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>needle counter</title>\
         <style>html,body{{margin:0;width:100%;height:100%;overflow:hidden}}</style></head>\
         <body><script>{script}</script></body></html>"
    )
    .into_bytes()
}

/// What the counting page posted last.
fn counts(server: &WebServer) -> Result<Value, String> {
    let body = server.latest_post("counts").ok_or("the page posted no counts")?;
    serde_json::from_slice(&body).map_err(|error| format!("the counts: {error}"))
}

/// The frames (`f`) or timer runs (`t`) the page counted in the whole seconds from `from` to before `to`.
fn counted(counts: &Value, kind: &str, from: u64, to: u64) -> u64 {
    (from..to)
        .filter_map(|second| counts["buckets"][second.to_string()][kind].as_u64())
        .sum()
}

/// Requires the covering window of the fixture to be all a person sees in the middle of the main display.
fn require_covered(path: &Path) {
    wait_until("the covering window over the display", PICTURE_LIMIT, || {
        if let Some(problem) = screenshot_problem("macos engines", 1, path) {
            return Err(problem);
        }
        let pixels = region(path, MIDDLE)?;
        let green = pixels
            .iter()
            .filter(|[red, green, blue]| *green > 180 && *red < 150 && *blue < 120)
            .count();
        let share = green as f64 / pixels.len().max(1) as f64;
        (share > 0.95)
            .then_some(())
            .ok_or_else(|| format!("only {share:.3} of the middle is the covering window"))
    });
}

/// Covers the main display with the fixture's window for [`COVERED`] and takes it away. Returns when it came and went,
/// by [`unix_ms`].
fn cover_for_a_while(fixture: &mut Fixture, path: &Path) -> (u64, u64) {
    let started = Instant::now();
    let came = unix_ms();
    fixture.expect("window borderless 0", "window shown");
    require_covered(path);
    thread::sleep(COVERED.saturating_sub(started.elapsed()));
    fixture.expect("window close", "window closed");
    (came, unix_ms())
}

/// The clock readings the master published, as the time of the line and the position in seconds.
fn clock_readings(log: &str) -> Vec<(f64, f64)> {
    log.lines()
        .filter(|line| line.contains("clock published"))
        .filter_map(|line| Some((log_instant(line)?, field_number(line, "position_s")?)))
        .collect()
}

/// The cover test of an engine with a clock: its video goes on as the clock does while nothing of it can be seen, and
/// shows and moves afterwards. The step video ends only after 64 s, so no end of the file falls into the time that is
/// measured. Returns the measurement line's words.
fn covered_video(engine: &Engine, fixture: &mut Fixture, display: &FixtureDisplay, stage: &mut Stage) -> String {
    let name = measured_name(engine);
    let theme = write_steps_theme(stage, engine, 1);
    stage.apply(theme);
    let renderer = stage.playing(1, engine)[0];
    let folder = shot_folder(&stage.service.dir);
    // The last reading before the cover is the first one counted. The others say how fast the video went uncovered.
    let first = wait_until("five clock readings", PICTURE_LIMIT, || {
        let readings = clock_readings(&stage.slot_log(renderer.slot));
        if readings.len() < 5 {
            return Err(stage.slot_log(renderer.slot));
        }
        let (video, wall) = went_by(&readings);
        println!("macos engines: {name}: uncovered the video went {video:.2} s in {wall:.2} s");
        Ok(readings.len() - 1)
    });
    cover_for_a_while(fixture, &folder.join(format!("{name}-covered.png")));
    let at_uncover = clock_readings(&stage.slot_log(renderer.slot)).len();
    let readings = wait_until("a clock reading after the uncover", PICTURE_LIMIT, || {
        let readings = clock_readings(&stage.slot_log(renderer.slot));
        (readings.len() > at_uncover)
            .then(|| readings[first..=at_uncover].to_vec())
            .ok_or_else(|| stage.slot_log(renderer.slot))
    });
    let (video, wall) = went_by(&readings);
    println!(
        "macos engines: {name}: {} clock readings over the cover, the video went {video:.2} s in {wall:.2} s{}",
        readings.len(),
        stage.drawn()
    );
    assert!(
        kept_its_time(video, wall),
        "{name}: the video went {video:.2} s in {wall:.2} s: {readings:?}"
    );
    thread::sleep(Duration::from_secs(2));
    let uncovered = folder.join(format!("{name}-uncovered.png"));
    sees_steps(display, 2, PICTURE_LIMIT, &uncovered);
    let log = stage.slot_log(renderer.slot);
    // The assertion above judges the clock. Whether the picture kept up with it is only printed: a software renderer can
    // be seconds behind its own clock.
    println!(
        "macos engines: {name}: after the uncover the picture shows step {:?} and the clock says {:?} s",
        step_seen(&uncovered, display),
        clock_readings(&log).last().map(|(_, position)| *position)
    );
    assert!(
        log.contains(ACTIVITY_BEGAN),
        "{name}: the renderer holds no activity: {log}"
    );
    // mpv's file has 3 frames a second, so a cover that only made each frame slower than 33 ms would not show here.
    let file = if engine.engine_type == EngineType::MpvPlayerLive {
        " (3 fps file)"
    } else {
        ""
    };
    format!("clock {video:.1} frames none timers none{file}{}", stage.drawn())
}

/// The cover test of the built-in GIF renderer, which has no clock and no page: its steps move afterwards.
fn covered_gif(fixture: &mut Fixture, display: &FixtureDisplay, stage: &mut Stage) -> String {
    write_steps_gif_theme(&stage.library(), "needle-steps", 1);
    stage.apply("needle-steps");
    let renderer = stage.playing(1, &BUILT_IN_GIF)[0];
    let folder = shot_folder(&stage.service.dir);
    thread::sleep(Duration::from_secs(3));
    cover_for_a_while(fixture, &folder.join("gif-covered.png"));
    thread::sleep(Duration::from_secs(2));
    let path = folder.join("gif-uncovered.png");
    let mut seen = Vec::new();
    wait_until("two steps after the uncover", PICTURE_LIMIT, || {
        if let Some(problem) = screenshot_problem("macos engines", 1, &path) {
            return Err(problem);
        }
        if let Some(step) = step_seen(&path, display)
            && !seen.contains(&step)
        {
            seen.push(step);
        }
        (seen.len() >= 2).then_some(()).ok_or_else(|| format!("steps {seen:?}"))
    });
    let log = stage.slot_log(renderer.slot);
    assert!(
        log.contains(ACTIVITY_BEGAN),
        "gif: the renderer holds no activity: {log}"
    );
    "clock none frames none timers none".to_owned()
}

/// The cover test of a web engine: the page draws and counts before the cover, and within 2 s after it shows the step the
/// wall clock gives again. What it counted while covered is printed, not required: it rests or it plays on, as the
/// engine does.
fn covered_page(engine: &Engine, fixture: &mut Fixture, display: &FixtureDisplay, stage: &mut Stage) -> String {
    let name = measured_name(engine);
    let server = WebServer::start();
    server.put("/counter", "text/html", counting_page());
    needle_theme(&stage.library(), "needle-counter", 1, &server.url("/counter"));
    stage.apply("needle-counter");
    let renderer = stage.playing(1, engine)[0];
    let folder = shot_folder(&stage.service.dir);
    thread::sleep(Duration::from_secs(3));
    // Nothing covers it yet: a page that rested now would rest a wallpaper a person sees (06-CONTEXT D-57 (9)).
    let second = unix_ms() / 1000;
    let uncovered = wait_until("frames of the uncovered page", PICTURE_LIMIT, || {
        let counts = counts(&server)?;
        let frames = counted(&counts, "f", second, second + 3);
        (unix_ms() / 1000 >= second + 3 && frames > 0)
            .then_some(frames)
            .ok_or_else(|| format!("{frames} frames; {}", stage.slot_log(renderer.slot)))
    });
    let (came, went) = cover_for_a_while(fixture, &folder.join(format!("{name}-covered.png")));
    thread::sleep(Duration::from_secs(2));
    let path = folder.join(format!("{name}-uncovered.png"));
    // Twice, half a round of the steps apart, so that an old picture that stayed cannot pass by its step alone.
    let first = Instant::now();
    let looks = [0, 4].map(|steps_later| {
        thread::sleep(Duration::from_millis(steps_later * u64::from(STEP_MS)).saturating_sub(first.elapsed()));
        let before = unix_ms();
        if let Some(problem) = screenshot_problem("macos engines", 1, &path) {
            panic!("{problem}");
        }
        let allowed = clock_steps(before, unix_ms());
        let seen = step_seen(&path, display);
        assert!(
            seen.is_some_and(|seen| allowed.contains(&seen)),
            "{name}: {} ms after the uncover the page shows step {seen:?}, the clock gives {allowed:?}",
            before.saturating_sub(went)
        );
        seen
    });
    assert_ne!(looks[0], looks[1], "{name}: the picture stood still after the uncover");
    // Frames again in the two whole seconds after the one the window went in.
    let counts = wait_until("counts after the uncover", PICTURE_LIMIT, || {
        let counts = counts(&server)?;
        let back = counted(&counts, "f", went / 1000 + 1, went / 1000 + 3);
        (unix_ms() / 1000 >= went / 1000 + 3 && back > 0)
            .then_some(counts.clone())
            .ok_or_else(|| format!("{back} frames in the 2 s after the uncover: {counts}"))
    });
    // The whole seconds well inside the cover: the window takes about a second to come.
    let (from, to) = (came / 1000 + 3, went / 1000);
    let frames = counted(&counts, "f", from, to);
    let timers = counted(&counts, "t", from, to);
    println!(
        "macos engines: {name}: uncovered {uncovered} frames in 3 s; covered for {} whole seconds {frames} frames and \
         {timers} runs of a 50 ms timer; visibility changes {}",
        to.saturating_sub(from),
        counts["states"]
    );
    let log = stage.slot_log(renderer.slot);
    assert!(
        log.contains(ACTIVITY_BEGAN),
        "{name}: the renderer holds no activity: {log}"
    );
    format!("clock none frames {frames} timers {timers}")
}

/// The cover test of one engine.
fn comes_back_from_the_cover(test: &str, fixture: &mut Fixture, engine: &Engine) {
    let name = measured_name(engine);
    let display = main_display(fixture);
    let mut stage = Stage::start(&format!("{name}-covered"), engine, &json!({}));
    require_ready(test, &stage, engine);
    let words = if engine.page {
        covered_page(engine, fixture, &display, &mut stage)
    } else if engine.engine_type == EngineType::XavierLive {
        covered_gif(fixture, &display, &mut stage)
    } else {
        covered_video(engine, fixture, &display, &mut stage)
    };
    let service = service_log(&stage.service);
    assert!(
        service.contains(ACTIVITY_BEGAN),
        "{name}: the service holds no activity: {service}"
    );
    println!("macos engines measurement covered {name} {words}");
    stage.stop();
}

/// What covering does to a wallpaper, engine by engine (D-087): no rule acts, another application's window covers the
/// whole display for 20 s, and the wallpaper has kept its time and moves again.
#[test]
#[ignore = "plays a theme with each engine and covers it with a window; rust.yml runs it on the macOS legs"]
fn a_covered_wallpaper_keeps_its_time_and_comes_back() {
    const NAME: &str = "a_covered_wallpaper_keeps_its_time_and_comes_back";
    // CEF is one of the engines.
    earlier_questions();
    for_every_engine(NAME, |fixture, engine| comes_back_from_the_cover(NAME, fixture, engine));
}

/// The step theme `engine` plays, written into the library of `stage`, and its folder: the step video, its copy with few
/// frames for mpv, its WebM twin for CEF, whose build has no H.264, and its GIF twin for the built-in renderer, with
/// `gif_frames` frames to a step.
/// [`steps_webm`] starts a service of its own, so [`record_steps_for`] comes before the start of `stage`.
fn write_steps_theme(stage: &Stage, engine: &Engine, gif_frames: u32) -> &'static str {
    const THEME: &str = "needle-steps";
    match engine.engine_type {
        EngineType::XavierLive => write_steps_gif_theme(&stage.library(), THEME, gif_frames),
        EngineType::CefSharpLive => write_needle_video_theme(&stage.library(), THEME, &steps_webm()),
        EngineType::MpvPlayerLive => write_video_theme(&stage.service, THEME, &steps_few_frames_video()),
        _ => write_video_theme(&stage.service, THEME, &steps_video()),
    }
    THEME
}

/// Records the WebM twin of the steps when `engine` plays it. Only CEF does, so a recording that fails fails CEF alone.
fn record_steps_for(engine: &Engine) {
    if engine.engine_type == EngineType::CefSharpLive {
        steps_webm();
    }
}

/// The processes of `engine` for `renderer` as they are now, the renderer itself among them: with CEF's helpers, or with
/// the WebKit processes that were not there in `before`.
fn processes_now(engine: &Engine, fixture: &mut Fixture, renderer: u32, before: &BTreeMap<u32, String>) -> Vec<u32> {
    let mut pids = match engine.engine_type {
        EngineType::CefSharpLive => helpers_of(fixture, renderer, &[CEF_HELPER]),
        EngineType::WebViewLive => new_webkit_processes(before).into_keys().collect(),
        _ => Vec::new(),
    };
    pids.push(renderer);
    pids
}

/// How long memory and processor use of one state of a pause are watched.
const STATE_MEASURE: Duration = Duration::from_secs(5);

/// Resident memory, in MB, and processor use, in percent of one core, of `pids` over [`STATE_MEASURE`].
fn cost(pids: &[u32]) -> (f64, f64) {
    let (before, _) = usage(pids);
    let started = Instant::now();
    thread::sleep(STATE_MEASURE);
    let (after, memory) = usage(pids);
    // A process that ended meanwhile takes its time with it.
    let cpu = ((after - before) / started.elapsed().as_secs_f64() * 100.0).max(0.0);
    (memory, cpu)
}

/// The lines of the renderer's log that say a pause state changed or a Heavy step was carried out.
fn pause_lines(log: &str) -> usize {
    log.lines()
        .filter(|line| line.contains("pause changed") || line.contains("heavy pause"))
        .count()
}

/// A wallpaper of one engine under the Lock rule, paused and resumed with the lock notifications the fixture posts.
struct Paused<'a> {
    fixture: &'a mut Fixture,
    display: FixtureDisplay,
    stage: Stage,
    slot: u32,
    folder: PathBuf,
    name: &'static str,
}

impl Paused<'_> {
    /// How many lines of the renderer's log are `wanted`.
    fn lines(&self, wanted: impl Fn(&str) -> bool) -> usize {
        self.stage
            .slot_log(self.slot)
            .lines()
            .filter(|line| wanted(line))
            .count()
    }

    /// Waits for one more line that is `wanted` than the `before` there were, and returns the newest.
    fn wait_line(&self, what: &str, wanted: impl Fn(&str) -> bool, before: usize) -> String {
        wait_until(what, PICTURE_LIMIT, || {
            let log = self.stage.slot_log(self.slot);
            let lines: Vec<&str> = log.lines().filter(|line| wanted(line)).collect();
            match lines.last() {
                Some(newest) if lines.len() > before => Ok((*newest).to_owned()),
                _ => Err(log),
            }
        })
    }

    fn path(&self, what: &str) -> PathBuf {
        self.folder.join(format!("{}-pause-{what}.png", self.name))
    }

    /// Locks and waits for the pause; with `heavy` also for its second step, which has to be carried out: a renderer that
    /// finds no picture to hold stays at Light and says so instead.
    fn pause(&mut self, heavy: Option<&Engine>) {
        let paused = |line: &str| says_pause_changed(line, true);
        let changed = self.lines(paused);
        let held = heavy.map(|engine| {
            let done = format!("heavy pause engine=\"{}\"", engine.log_name);
            let wanted = {
                let done = done.clone();
                move |line: &str| line.contains(&done) || line.contains("heavy pause keeps the picture")
            };
            let before = self.lines(&wanted);
            (done, wanted, before)
        });
        self.fixture.expect("post lock", "posted ");
        self.wait_line("the pause in the renderer's log", paused, changed);
        if let Some((done, wanted, before)) = held {
            let line = self.wait_line("the Heavy step in the renderer's log", wanted, before);
            println!("macos engines: {}: {line}", self.name);
            assert!(line.contains(&done), "{}: no Heavy pause: {line}", self.name);
        }
    }

    /// The picture stands still on one step for the length of a measurement and beyond, and is not black; returns the
    /// cost of that time.
    fn stands_still(
        &mut self,
        what: &str,
        engine: &Engine,
        renderer: u32,
        before: &BTreeMap<u32, String>,
    ) -> (f64, f64) {
        thread::sleep(Duration::from_secs(3));
        let held = step_now(&self.display, &self.path(what), what);
        let pids = processes_now(engine, self.fixture, renderer, before);
        let measured = cost(&pids);
        // The steps come round after 8 s, so a picture that moves can show the same one again at one of these two looks, but
        // not at both.
        for (again, wait) in [("later", Duration::ZERO), ("last", LOOKS_APART)] {
            thread::sleep(wait);
            let step = step_now(&self.display, &self.path(&format!("{what}-{again}")), what);
            assert_eq!(step, held, "{}: the picture moved in the {what} pause", self.name);
        }
        measured
    }

    /// Unlocks, and sees the picture move again.
    fn resume(&mut self) {
        let resumed = |line: &str| says_pause_changed(line, false);
        let changed = self.lines(resumed);
        self.fixture.expect("post unlock", "posted ");
        self.wait_line("the resume in the renderer's log", resumed, changed);
        // Three steps: the held one and two that only a picture that moves can show.
        sees_steps(&self.display, 3, MOVES_WITHIN, &self.path("resumed"));
    }
}

/// How long the picture may take after a resume to show two new steps, in seconds: it moves again within 10 s, and the two
/// steps take 2 s of their own.
const MOVES_WITHIN: u64 = 10 + 2;

/// Below this share of one core, in percent, what a process uses is the noise of its own threads: there a paused engine
/// only has to be as quiet.
const CPU_NOISE: f64 = 2.0;

/// Playing, Light, Heavy and Heavy again of one engine (D-044), with what each state costs.
fn rests_in_both_pauses(fixture: &mut Fixture, engine: &Engine) {
    let name = measured_name(engine);
    let display = main_display(fixture);
    record_steps_for(engine);
    let before = webkit_processes();
    let mut stage = Stage::start(
        &format!("{name}-pause"),
        engine,
        &json!({ "Backgroundog": { "LockPerformance": "Pause" } }),
    );
    // The GIF's frames of 40 ms give its renderer work that a pause takes away.
    let theme = write_steps_theme(&stage, engine, 25);
    stage.apply(theme);
    let renderer = stage.playing(1, engine)[0];
    let folder = shot_folder(&stage.service.dir);
    let mut paused = Paused {
        fixture,
        display,
        slot: renderer.slot,
        stage,
        folder,
        name,
    };

    thread::sleep(Duration::from_secs(3));
    sees_steps(&display, 3, PICTURE_LIMIT, &paused.path("playing"));
    let pids = processes_now(engine, paused.fixture, renderer.pid, &before);
    assert!(
        !engine.page || pids.len() > 1,
        "{name}: no process of the engine beside the renderer: {:?}",
        process_table()
    );
    let playing = cost(&pids);

    paused.pause(None);
    let light = paused.stands_still("light", engine, renderer.pid, &before);
    paused.resume();

    paused
        .stage
        .portal
        .request(&PortalRequest::Change(SettingChange::PausePerformanceType(
            PauseKind::Heavy,
        )));
    wait_until("the Heavy pause type in the renderer", PICTURE_LIMIT, || {
        let log = paused.stage.slot_log(renderer.slot);
        log.contains("pause level changed level=Heavy").then_some(()).ok_or(log)
    });
    thread::sleep(Duration::from_secs(3));
    paused.pause(Some(engine));
    let heavy = paused.stands_still("heavy", engine, renderer.pid, &before);
    // A second notification while it is paused changes nothing.
    let held = step_now(&display, &paused.path("heavy-before-second"), "heavy");
    let said = pause_lines(&paused.stage.slot_log(renderer.slot));
    paused.fixture.expect("post lock", "posted ");
    thread::sleep(Duration::from_secs(3));
    assert_eq!(
        step_now(&display, &paused.path("heavy-after-second"), "heavy"),
        held,
        "{name}: a second lock notification changed the picture"
    );
    assert_eq!(
        pause_lines(&paused.stage.slot_log(renderer.slot)),
        said,
        "{name}: a second lock notification reached the renderer: {}",
        paused.stage.slot_log(renderer.slot)
    );
    paused.resume();

    // And a second Heavy pause holds the picture like the first.
    thread::sleep(Duration::from_secs(3));
    paused.pause(Some(engine));
    paused.stands_still("heavy-again", engine, renderer.pid, &before);
    paused.resume();
    thread::sleep(Duration::from_secs(3));
    let pids = processes_now(engine, paused.fixture, renderer.pid, &before);
    let resumed = cost(&pids);

    let log = paused.stage.slot_log(renderer.slot);
    let gone: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("the held frame goes anyway"))
        .collect();
    for line in log
        .lines()
        .filter(|line| line.contains("held frame released"))
        .chain(gone.iter().copied())
    {
        println!("macos engines: {name}: {line}");
    }
    // A page that draws nothing under the held picture keeps it to its limit after both resumes; a slow one does so once.
    assert!(
        !engine.page || gone.len() < 2,
        "{name}: the page never drew under the held picture: {gone:?}"
    );

    let state = |(memory, cpu): (f64, f64)| format!("{memory:.0}/{cpu:.1}%");
    println!(
        "macos engines measurement pause {name} playing {} light {} heavy {} resumed {}{}",
        state(playing),
        state(light),
        state(heavy),
        state(resumed),
        paused.stage.drawn()
    );
    let quiet = playing.1.max(CPU_NOISE);
    // libVLC draws a paused picture again every 80 ms (VOUT_REDISPLAY_DELAY of its video_output.c). Where a hosted Mac
    // draws it in software, that alone can cost as much as playing, so there Light's number is only printed above.
    assert!(
        (engine.soft_gl || light.1 < quiet) && heavy.1 < quiet,
        "{name}: paused {light:?} and {heavy:?} against playing {playing:?}"
    );
    paused.stage.stop();
}

/// Both pauses of each engine (D-044): Light stops the picture and the work, Heavy keeps the picture while the engine
/// lets go of what it can, and both resume with a moving picture.
#[test]
#[ignore = "pauses each engine with the lock notifications; rust.yml runs it on the macOS legs"]
fn every_engine_rests_and_resumes_in_both_pauses() {
    const NAME: &str = "every_engine_rests_and_resumes_in_both_pauses";
    earlier_questions();
    for_every_engine(NAME, rests_in_both_pauses);
}

/// One capture of the main display and one of the second, by one call of `screencapture`.
fn capture_both(paths: &[PathBuf; 2]) {
    for path in paths {
        let _ = fs::remove_file(path);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).expect("the folder of the pictures can be made");
        }
    }
    let (taken, said) = run_tool(
        "/usr/sbin/screencapture",
        &["-x", &paths[0].to_string_lossy(), &paths[1].to_string_lossy()],
    );
    assert!(
        taken && paths.iter().all(|path| path.is_file()),
        "no capture of both displays: {said}"
    );
}

/// How far into a run a follower may still seek for drift, in seconds.
const SETTLING: f64 = 10.0;

/// How long the renderer of a display that was taken away may take to end, in seconds: libVLC took up to 5.3 s on
/// macos-15-intel with two renderers closing (run 51815984029), after the service has waited for the displays to settle.
const DISPLAY_END_LIMIT: f64 = 20.0;

/// One theme of `engine` in Duplicate on the main display and a virtual one: both show the same step at the same moment,
/// and the display that is taken away ends its own renderer only.
fn shares_one_time_base(fixture: &mut Fixture, engine: &Engine) {
    let name = measured_name(engine);
    record_steps_for(engine);
    let added = add_display(fixture, 1);
    let mut stage = Stage::start(
        &format!("{name}-sync"),
        engine,
        &json!({ "Engine": { "DisplayScreenType": "SameDuplicate" } }),
    );
    let theme = write_steps_theme(&stage, engine, 1);
    stage.apply(theme);
    let started = Instant::now();
    // The time of day of the log lines.
    let time_of_day = || (unix_ms() % 86_400_000) as f64 / 1000.0;
    let started_at = time_of_day();
    let shown = on_both_displays(fixture, &stage, engine);
    let folder = shot_folder(&stage.service.dir);
    // The looks begin 8 s after the theme was applied, or later where a display drew its first picture late: in run
    // 52053885639 on macos-15-intel mpv's software renderer drew it 0.7 s before sample 0, which still showed it.
    let drawn = first_picture_line(engine.engine_type).map_or_else(Vec::new, |line| {
        wait_until(
            &format!("first picture of {name} on both displays ('{line}' in each renderer's log)"),
            PICTURE_LIMIT,
            || {
                let logs: Vec<String> = shown
                    .iter()
                    .map(|(_, _, renderer)| stage.slot_log(renderer.slot))
                    .collect();
                first_pictures(&logs, line, started_at).ok_or_else(|| logs.join("\n"))
            },
        )
    });
    thread::sleep(looks_begin(Duration::from_secs(8), &drawn).saturating_sub(started.elapsed()));

    let mut samples: Vec<[usize; 2]> = Vec::new();
    let mut taken: Vec<[f64; 2]> = Vec::new();
    let mut seeks: Vec<DriftSeek> = Vec::new();
    let first = Instant::now();
    let mut due = Duration::ZERO;
    for sample in 0..10 {
        thread::sleep(due.saturating_sub(first.elapsed()));
        let paths = [1, 2].map(|number| folder.join(format!("{name}-sync-{sample}-{number}.png")));
        let before = time_of_day();
        capture_both(&paths);
        taken.push([before, time_of_day()]);
        if sample == 0 {
            println!(
                "macos engines: {name}: first pictures {drawn:.2?} s and sample 0 {:.2} s after the theme was applied",
                log_span(started_at, before)
            );
        }
        samples.push([0, 1].map(|at| {
            step_seen(&paths[at], &shown[at].1)
                .unwrap_or_else(|| panic!("{name}: sample {sample} shows no step, see {}", paths[at].display()))
        }));
        due = next_look(due, first.elapsed());
    }
    let same = same_steps(&samples);
    println!("macos engines: {name}: the steps of both displays {samples:?}");

    // An engine with a clock has a follower, which says every 30 readings how far it was.
    let follows = matches!(
        engine.engine_type,
        EngineType::MpvPlayerLive | EngineType::VlcPlayerLive | EngineType::NebulaLive
    );
    let drift = if follows {
        let summary = wait_until("the follower's drift summary", 60, || {
            shown
                .iter()
                .find_map(|(_, _, renderer)| {
                    stage
                        .slot_log(renderer.slot)
                        .lines()
                        .rfind(|line| line.contains("follower drift summary"))
                        .map(str::to_owned)
                })
                .ok_or_else(|| {
                    let logs = shown.iter().map(|(_, _, renderer)| stage.slot_log(renderer.slot));
                    logs.collect::<Vec<_>>().join("\n")
                })
        });
        println!("macos engines: {name}: {summary}");
        for (display, (_, _, renderer)) in shown.iter().enumerate() {
            for line in stage.slot_log(renderer.slot).lines() {
                if !line.contains("drift beyond half a second") {
                    continue;
                }
                let since = log_instant(line).map_or(f64::INFINITY, |at| log_span(started_at, at));
                println!("macos engines: {name}: a seek for drift after {since:.1} s: {line}");
                let (Some(at), Some(to)) = (log_instant(line), field_number(line, "position")) else {
                    panic!("{name}: no time or no place in {line}");
                };
                seeks.push(DriftSeek { display, at, to });
                // Where the picture is drawn in software, mpv and libVLC may fall behind for good; what a person sees of it
                // is judged by the samples.
                assert!(
                    since <= SETTLING || engine.engine_type != EngineType::NebulaLive,
                    "{name}: a seek for drift {since:.1} s into the run: {line}"
                );
            }
        }
        // In frames of 1/30 s for mpv too: `frame_period` takes 3 frames a second for a bad reading.
        let frames =
            field_number(&summary, "mean_drift_frames").unwrap_or_else(|| panic!("{name}: no mean drift in {summary}"));
        assert!(
            clocks_in_step(frames),
            "{name}: the follower was {frames:.2} frames from its master on average: {summary}"
        );
        format!("{frames:.2}")
    } else {
        "none".to_owned()
    };
    println!(
        "macos engines measurement sync {name} same {same}/10 drift {drift}{}",
        stage.drawn()
    );
    // On a Mac with a GPU neither is true, and the pictures are judged in full.
    let slow_picture = engine.soft_gl
        || shown
            .iter()
            .any(|(_, _, renderer)| stage.slot_log(renderer.slot).contains("renderer=\"software\""));
    let problem = if engine.soft_gl {
        println!("macos engines: {name}: the captures were taken at {taken:.2?}, the seeks {seeks:.2?}");
        queued_sync_problem(&samples, &taken, &seeks)
    } else {
        sync_problem(&samples, slow_picture)
    };
    if let Some(problem) = problem {
        panic!("{name}: {problem}");
    }

    // The virtual display is taken away under the running theme.
    let on = |removed: bool| {
        shown
            .iter()
            .find(|(_, display, _)| (display.id == added) == removed)
            .map(|(_, display, renderer)| (*display, *renderer))
            .unwrap_or_else(|| panic!("{name}: no renderer on a display of each kind: {shown:?}"))
    };
    let (_, gone) = on(true);
    let (stays, kept) = on(false);
    let reports = crash_reports();
    fixture.expect("display remove", "display removed");
    let ended = wait_until_gone(gone.pid, DISPLAY_END_LIMIT);
    println!(
        "macos engines: {name}: the renderer {} of the removed display ended after {ended:?}",
        gone.pid
    );
    assert!(
        ended.is_some(),
        "{name}: the renderer of the removed display still runs after {DISPLAY_END_LIMIT} s"
    );
    sees_steps(&stays, 3, 15, &folder.join(format!("{name}-sync-kept.png")));
    if let Err(problem) = displays_rest(fixture, 1) {
        println!("macos engines: after the display was removed: {problem}");
    }
    assert!(
        process_alive(kept.pid),
        "{name}: the renderer of the display that stays ended"
    );
    let new: Vec<String> = crash_reports().difference(&reports).cloned().collect();
    assert!(new.is_empty(), "{name}: crash reports {new:?}");
    // Also requires that no renderer crashed and that both ended in order.
    stage.stop();
}

/// D-043 on macOS: each engine shows the same step of a theme on two displays at the same moment, read from one capture
/// of both, and the loss of one display ends one renderer.
#[test]
#[ignore = "plays the steps with each engine over two displays, one of them virtual; rust.yml runs it on the macOS legs"]
fn every_engine_shares_one_time_base_over_two_displays() {
    const NAME: &str = "every_engine_shares_one_time_base_over_two_displays";
    if !full_set(NAME) {
        return;
    }
    earlier_questions();
    for_every_engine(NAME, shares_one_time_base);
}

/// How long a posted event is given before the next one, so that the page hears them one by one.
const POSTED_GAP: Duration = Duration::from_millis(150);
/// How long the page may take to hear an event.
const HEARD_LIMIT: u64 = 20;
/// How long an event that must not arrive is waited for.
const QUIET: Duration = Duration::from_secs(2);
/// The box of the listening page: left, top, width and height in points of the page, which lies over the whole display.
const BOX: [f64; 4] = [300.0, 250.0, 300.0, 200.0];
/// A place in the box, and two places of the page outside it, where no icon of the desktop is.
const IN_BOX: (f64, f64) = (380.0, 350.0);
const BESIDE: (f64, f64) = (150.0, 350.0);
const BELOW: (f64, f64) = (150.0, 550.0);
/// The Mac key code of Escape.
const ESCAPE: u16 = 53;
/// An area of the listening page where moves are drawn and not posted, for the measurement: left, top, width and height.
/// It lies apart from every place the other checks move to.
const PLAYED: [f64; 4] = [700.0, 450.0, 201.0, 150.0];

/// Whether the mouse tests play on this image: rust.yml hands the matrix flag of the probe's answer in as
/// `SUCROSE_TEST_MOUSE`. A closed image says so for the CI step, and the test returns.
fn mouse_open(test: &str) -> bool {
    if env::var("SUCROSE_TEST_MOUSE").is_ok_and(|value| value == "closed") {
        println!("macos engines: {test} left out on this image");
        return false;
    }
    true
}

/// Has the fixture post one event (`input <what>`) at once. macOS has to let it: a run in which it keeps the events back
/// fails here by that name, and not as a page that hears nothing.
fn post_at_once(fixture: &mut Fixture, what: &str) {
    let answer = fixture.send(&format!("input {what}"));
    assert_eq!(
        answer, "input access=true",
        "macOS does not let the fixture post the event '{what}'"
    );
}

/// [`post_at_once`], and time for the event to arrive before the next one.
fn post(fixture: &mut Fixture, what: &str) {
    post_at_once(fixture, what);
    thread::sleep(POSTED_GAP);
}

/// The CoreGraphics point of the place `(x, y)` of a page that lies over `display`, as the fixture reads it.
fn on(display: &FixtureDisplay, (x, y): (f64, f64)) -> String {
    format!("{} {}", display.bounds[0] + x, display.bounds[1] + y)
}

/// The page of the mouse tests: a box, and a list of what the page hears, posted to the test's server after each event,
/// one post at a time so that the last one received is the newest. A move in [`PLAYED`] only moves a dot, as a page that is
/// played with redraws; it is not listed. With `by_scale` the list is posted under [`scale_post`] of the display the page
/// draws on, again every second, so that two pages of one address are told apart.
fn listening_page(by_scale: bool) -> Vec<u8> {
    let [left, top, width, height] = BOX;
    let [from_x, from_y, across, down] = PLAYED;
    let (to_x, to_y) = (from_x + across, from_y + down);
    let (name, again) = if by_scale {
        ("'heard-'+devicePixelRatio", "setInterval(tell,1000);")
    } else {
        ("'heard'", "")
    };
    let script = format!(
        "const heard=[],box=document.getElementById('box'),dot=document.getElementById('dot');let busy=false,again=false;\
        function tell(){{if(busy){{again=true;return;}}busy=true;\
        fetch('/post/'+{name},{{method:'POST',body:JSON.stringify(heard)}})\
        .finally(()=>{{busy=false;if(again){{again=false;tell();}}}});}}\
        for(const type of ['mousemove','mousedown','mouseup','click','dblclick','contextmenu','wheel']){{\
        addEventListener(type,e=>{{\
        if(type==='mousemove'&&e.clientX>={from_x}&&e.clientX<{to_x}&&e.clientY>={from_y}&&e.clientY<{to_y}){{\
        dot.style.transform='translate('+e.clientX+'px,'+e.clientY+'px)';return;}}\
        heard.push({{type,trusted:e.isTrusted,button:e.button,buttons:e.buttons,\
        detail:e.detail,x:e.clientX,y:e.clientY,deltaY:e.deltaY||0,hover:box.matches(':hover'),\
        late:Math.round(performance.now()-e.timeStamp)}});tell();}},\
        {{passive:true}});}}tell();{again}"
    );
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>needle mouse</title>\
         <style>html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#204060;user-select:none}}\
         #box{{position:absolute;left:{left}px;top:{top}px;width:{width}px;height:{height}px;background:#c0a000}}\
         #dot{{position:absolute;left:0;top:0;width:12px;height:12px;background:#e04040;pointer-events:none}}</style>\
         </head><body><div id=\"box\"></div><div id=\"dot\"></div><script>{script}</script></body></html>"
    )
    .into_bytes()
}

/// The name a listening page on a display of `scale` posts under, with `by_scale`.
fn scale_post(scale: f64) -> String {
    format!("heard-{scale}")
}

/// What the page that posts under `post` heard so far.
fn heard_of(server: &WebServer, post: &str) -> Result<Vec<Value>, String> {
    let body = server
        .latest_post(post)
        .ok_or_else(|| format!("the page posted nothing under {post}"))?;
    serde_json::from_slice(&body).map_err(|error| format!("what the page heard: {error}"))
}

/// What the page heard so far.
fn heard(server: &WebServer) -> Result<Vec<Value>, String> {
    heard_of(server, "heard")
}

fn heard_so_far(server: &WebServer) -> usize {
    heard(server).unwrap_or_else(|problem| panic!("{problem}")).len()
}

/// How far the place of `event` is from `(x, y)`, the larger of the two directions.
fn off(event: &Value, (x, y): (f64, f64)) -> f64 {
    let read = |key: &str| event[key].as_f64().unwrap_or(f64::MAX);
    (read("x") - x).abs().max((read("y") - y).abs())
}

/// Waits until the page heard, after its first `from` events, one of `kind` within 1 point of `place`, and returns it and
/// how far off it is.
fn hears(server: &WebServer, from: usize, kind: &str, place: (f64, f64)) -> (Value, f64) {
    hears_of(server, "heard", from, kind, place)
}

/// [`hears`] for the page that posts under `post`.
fn hears_of(server: &WebServer, post: &str, from: usize, kind: &str, place: (f64, f64)) -> (Value, f64) {
    wait_until(&format!("a {kind} at {place:?} in {post}"), HEARD_LIMIT, || {
        let heard = heard_of(server, post)?;
        let after = heard.get(from..).unwrap_or_default();
        after
            .iter()
            .find(|event| event["type"] == kind && off(event, place) <= 1.0)
            .map(|event| (event.clone(), off(event, place)))
            .ok_or_else(|| format!("the page heard {after:?}"))
    })
}

/// A scratch service that plays the listening page with `engine`, with the mouse as the only input, once the renderer
/// reads the mouse and the page is heard from.
fn listening(engine: &Engine, stage_name: &str, server: &WebServer, desktop_only: bool) -> (Stage, Renderer) {
    server.put("/mouse", "text/html", listening_page(false));
    let input = json!({ "Engine": { "InputType": "OnlyMouse", "InputDesktop": desktop_only } });
    let mut stage = Stage::start(stage_name, engine, &input);
    needle_theme(&stage.library(), "needle-mouse", 1, &server.url("/mouse"));
    stage.apply("needle-mouse");
    let renderer = stage.playing(1, engine)[0];
    wait_until(
        "a renderer that reads the mouse and a page that says so",
        PAGE_LIMIT,
        || {
            let log = stage.slot_log(renderer.slot);
            if !log.contains("raw input registered") {
                return Err(log);
            }
            heard(server).map(drop)
        },
    );
    (stage, renderer)
}

/// Prints what a page that is played with costs: the processor use and the resident memory of `pids`, the renderer and its
/// engine processes, over 5 s with a still pointer and over 5 s with a move every 16 ms in [`PLAYED`].
fn measure_input(engine: &Engine, fixture: &mut Fixture, display: &FixtureDisplay, pids: &[u32]) {
    let percent = |from: f64, to: f64, since: Instant| (to - from) / since.elapsed().as_secs_f64() * 100.0;
    let (before, _) = usage(pids);
    let since = Instant::now();
    thread::sleep(Duration::from_secs(5));
    let still = percent(before, usage(pids).0, since);

    let from = (PLAYED[0], PLAYED[1] + PLAYED[3] / 2.0);
    let (before, _) = usage(pids);
    let since = Instant::now();
    let moves = fixture.expect(
        &format!("input sweep {} 5", on(display, from)),
        "input access=true moves=",
    );
    let (after, memory) = usage(pids);
    let moving = percent(before, after, since);
    println!(
        "macos engines: input measurement engine={} still_cpu={still:.1} moving_cpu={moving:.1} rss={memory:.0} \
         moves={moves} processes={}",
        engine.short,
        pids.len()
    );
}

/// The body of `<engine>_feels_the_mouse_behind_the_desktop` (D-11 on macOS): the page is given the mouse's moves, clicks,
/// drag and wheel as real events, as the fixture posts them on the free desktop, and what it costs is measured. Nothing of
/// the Mac's permissions is asked for.
fn feels_the_mouse(engine: &Engine, name: &str, stage_name: &str) {
    if !mouse_open(name) {
        return;
    }
    desktop_in_front(name);
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let server = WebServer::start();
    let before = webkit_processes();
    let (stage, renderer) = listening(engine, stage_name, &server, false);
    let mut largest = 0.0_f64;
    let mut felt = |from: usize, kind: &str, place: (f64, f64)| {
        let (event, distance) = hears(&server, from, kind, place);
        largest = largest.max(distance);
        event
    };

    // Over the free desktop into the box and out.
    for (place, inside) in [(BESIDE, false), (IN_BOX, true), (BELOW, false)] {
        let from = heard_so_far(&server);
        post(&mut fixture, &format!("move {}", on(&display, place)));
        let moved = felt(from, "mousemove", place);
        assert_eq!(moved["hover"], inside, "{name}: :hover at {place:?}: {moved}");
        assert_eq!(moved["buttons"], 0, "{name}: a move without a button: {moved}");
    }

    // A click.
    post(&mut fixture, &format!("move {}", on(&display, IN_BOX)));
    let from = heard_so_far(&server);
    post(&mut fixture, &format!("press left {} 1", on(&display, IN_BOX)));
    post(&mut fixture, &format!("release left {}", on(&display, IN_BOX)));
    for kind in ["mousedown", "mouseup", "click"] {
        let event = felt(from, kind, IN_BOX);
        assert_eq!(
            (&event["button"], &event["detail"]),
            (&json!(0), &json!(1)),
            "{name}: {event}"
        );
    }

    // A double click, at once so that it lies within the double click time.
    let twice = (IN_BOX.0 + 100.0, IN_BOX.1);
    post(&mut fixture, &format!("move {}", on(&display, twice)));
    let from = heard_so_far(&server);
    for clicks in [1, 2] {
        post_at_once(&mut fixture, &format!("press left {} {clicks}", on(&display, twice)));
        post_at_once(&mut fixture, &format!("release left {}", on(&display, twice)));
    }
    let event = felt(from, "dblclick", twice);
    assert_eq!(event["detail"], 2, "{name}: {event}");

    // A drag of 200 points in ten steps.
    let begin = (320.0, 300.0);
    let step = |number: u32| (begin.0 + 20.0 * f64::from(number), begin.1);
    post(&mut fixture, &format!("move {}", on(&display, begin)));
    let from = heard_so_far(&server);
    post(&mut fixture, &format!("press left {} 1", on(&display, begin)));
    for number in 1..=10 {
        post(&mut fixture, &format!("drag left {}", on(&display, step(number))));
    }
    post(&mut fixture, &format!("release left {}", on(&display, step(10))));
    felt(from, "mouseup", step(10));
    thread::sleep(QUIET);
    let dragged = heard(&server)
        .unwrap_or_else(|problem| panic!("{problem}"))
        .split_off(from);
    let at = |kind: &str| dragged.iter().position(|event| event["type"] == kind);
    let (down, up) = (at("mousedown"), at("mouseup"));
    let (Some(down), Some(up)) = (down, up) else {
        panic!("{name}: a drag without its press or release: {dragged:?}");
    };
    assert_eq!(
        dragged.iter().filter(|event| event["type"] == "mouseup").count(),
        1,
        "{name}: {dragged:?}"
    );
    let moves: Vec<&Value> = dragged[down..up]
        .iter()
        .filter(|event| event["type"] == "mousemove")
        .collect();
    assert!(
        moves.iter().all(|event| event["buttons"] == 1),
        "{name}: a move of the drag without its button: {moves:?}"
    );
    for number in 1..=10 {
        let place = step(number);
        let nearest = moves.iter().map(|event| off(event, place)).fold(f64::MAX, f64::min);
        assert!(
            nearest <= 1.0,
            "{name}: no move at step {number} of the drag: {moves:?}"
        );
        largest = largest.max(nearest);
    }

    // The wheel, away from the user and back, in pixels and in lines.
    for (what, pixels) in [
        ("lines 3", None),
        ("lines -3", None),
        ("pixels 25", Some(25.0)),
        ("pixels -25", Some(25.0)),
    ] {
        let from = heard_so_far(&server);
        post(&mut fixture, &format!("wheel {what}"));
        wait_until(&format!("a wheel event of {what}"), HEARD_LIMIT, || {
            let heard = heard(&server)?;
            let after = heard.get(from..).unwrap_or_default();
            after
                .iter()
                .any(|event| event["type"] == "wheel")
                .then_some(())
                .ok_or_else(|| format!("the page heard {after:?}"))
        });
        thread::sleep(QUIET);
        let mut turned = heard(&server)
            .unwrap_or_else(|problem| panic!("{problem}"))
            .split_off(from);
        turned.retain(|event| event["type"] == "wheel");
        let sum: f64 = turned.iter().filter_map(|event| event["deltaY"].as_f64()).sum();
        println!(
            "macos engines: {name}: wheel {what}: deltaY {sum} in all, heard {} ms after its timeStamp",
            turned[0]["late"]
        );
        assert!(
            turned.iter().all(|event| off(event, step(10)) <= 1.0),
            "{name}: the wheel is not turned where the pointer is, {:?}: {turned:?}",
            step(10)
        );
        assert_eq!(
            sum < 0.0,
            !what.contains('-'),
            "{name}: deltaY is negative away from the user: wheel {what} gave {sum}"
        );
        match pixels {
            Some(pixels) => assert!((sum.abs() - pixels).abs() <= 1.0, "{name}: wheel {what} gave {sum}"),
            None => assert!(sum.abs() > 25.0, "{name}: wheel {what} gave {sum}"),
        }
    }

    // What it costs while the page is played with.
    let mut processes = engine_processes(engine, &mut fixture, renderer.pid, &before);
    processes.push(renderer.pid);
    measure_input(engine, &mut fixture, &display, &processes);

    // The right button last, and Escape so that the Finder's own menu closes.
    post(&mut fixture, &format!("move {}", on(&display, BELOW)));
    let from = heard_so_far(&server);
    post(&mut fixture, &format!("press right {} 1", on(&display, BELOW)));
    post(&mut fixture, &format!("release right {}", on(&display, BELOW)));
    let menu = hears(&server, from, "contextmenu", BELOW);
    thread::sleep(QUIET);
    let above: Vec<WindowEntry> = window_server_windows(renderer.pid)
        .into_iter()
        .filter(|window| window.onscreen && window.layer > surface_level())
        .collect();
    post(&mut fixture, &format!("key {ESCAPE} down 0"));
    post(&mut fixture, &format!("key {ESCAPE} up 0"));
    assert!(
        above.is_empty(),
        "{name}: a window of the renderer lies above the desktop: {above:?}"
    );
    largest = largest.max(menu.1);

    let all = heard(&server).unwrap_or_else(|problem| panic!("{problem}"));
    assert!(
        all.iter().all(|event| event["trusted"] == true),
        "{name}: an event that is not trusted: {all:?}"
    );
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for event in &all {
        *counts
            .entry(event["type"].as_str().unwrap_or_default().to_owned())
            .or_default() += 1;
    }
    println!("macos engines: {name}: heard {counts:?}, the largest distance {largest} points");
    stage.stop();
    passed(name);
}

#[test]
#[ignore = "moves the runner's pointer over a Url theme with CEF; rust.yml runs it on the macOS legs"]
fn cef_feels_the_mouse_behind_the_desktop() {
    feels_the_mouse(&CEF, "cef_feels_the_mouse_behind_the_desktop", "mouse");
}

#[test]
#[ignore = "moves the runner's pointer over a Url theme with WKWebView; rust.yml runs it on the macOS legs"]
fn wkwebview_feels_the_mouse_behind_the_desktop() {
    feels_the_mouse(
        &WEBKIT,
        "wkwebview_feels_the_mouse_behind_the_desktop",
        "mouse-wkwebview",
    );
}

#[test]
#[ignore = "clicks on the runner's desktop, a window, the Dock and the menu bar; rust.yml runs it on the macOS legs"]
fn a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option() {
    const NAME: &str = "a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option";
    /// What the renderer says of a press the gate kept from the page.
    const HELD_BACK: &str = "press not posted, another window takes it";
    if !mouse_open(NAME) {
        return;
    }
    desktop_in_front(NAME);
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let [_, _, width, height] = display.bounds;
    let server = WebServer::start();
    let (stage, renderer) = listening(&CEF, "mouse-desktop", &server, true);

    // Another program's window in front: neither moves nor presses arrive. The renderer keeps its answer to "is the
    // desktop in front" for a second.
    fixture.expect("window zoomed", "window shown");
    thread::sleep(QUIET);
    let from = heard_so_far(&server);
    let over_the_window = (width / 2.0, height / 2.0);
    post(&mut fixture, &format!("move {}", on(&display, IN_BOX)));
    post(&mut fixture, &format!("move {}", on(&display, over_the_window)));
    post(&mut fixture, &format!("press left {} 1", on(&display, over_the_window)));
    post(&mut fixture, &format!("release left {}", on(&display, over_the_window)));
    thread::sleep(QUIET);
    let arrived = heard(&server)
        .unwrap_or_else(|problem| panic!("{problem}"))
        .split_off(from);
    assert!(
        arrived.is_empty(),
        "{NAME}: the page heard what another window got: {arrived:?}"
    );
    println!("macos engines: {NAME}: nothing arrived while a window was in front");

    // The desktop in front again: a move and a press arrive.
    fixture.expect("window close", "window closed");
    post(&mut fixture, &format!("press left {} 1", on(&display, BESIDE)));
    post(&mut fixture, &format!("release left {}", on(&display, BESIDE)));
    thread::sleep(QUIET);
    let on_the_desktop = |fixture: &mut Fixture, place: (f64, f64)| {
        let from = heard_so_far(&server);
        post(fixture, &format!("move {}", on(&display, place)));
        hears(&server, from, "mousemove", place);
        post(fixture, &format!("press left {} 1", on(&display, place)));
        post(fixture, &format!("release left {}", on(&display, place)));
        hears(&server, from, "mousedown", place);
        hears(&server, from, "mouseup", place);
    };
    on_the_desktop(&mut fixture, IN_BOX);
    println!("macos engines: {NAME}: the desktop in front is heard");

    // The Dock and the menu bar keep their presses. The middle button opens nothing there.
    for (name, place) in [
        ("the Dock", (width / 2.0, height - 20.0)),
        ("the menu bar", (width * 0.6, 5.0)),
    ] {
        post(&mut fixture, &format!("move {}", on(&display, place)));
        thread::sleep(QUIET);
        let from = heard_so_far(&server);
        let lines = stage.slot_log(renderer.slot).matches(HELD_BACK).count();
        post(&mut fixture, &format!("press middle {} 1", on(&display, place)));
        post(&mut fixture, &format!("release middle {}", on(&display, place)));
        thread::sleep(QUIET);
        let arrived = heard(&server)
            .unwrap_or_else(|problem| panic!("{problem}"))
            .split_off(from);
        assert!(
            arrived
                .iter()
                .all(|event| event["type"] != "mousedown" && event["type"] != "mouseup"),
            "{NAME}: the page heard a press on {name}: {arrived:?}"
        );
        if stage.slot_log(renderer.slot).matches(HELD_BACK).count() > lines {
            println!("macos engines: {NAME}: the press on {name} was held back");
        } else {
            println!("macos engines: {NAME}: the press on {name} was not heard at all");
        }
    }
    // The desktop stayed in front, so it was not that which kept them out.
    on_the_desktop(&mut fixture, (IN_BOX.0, IN_BOX.1 + 40.0));
    stage.stop();
    passed(NAME);
}

/// The places of `display` a move is checked at, in points from its top-left corner: the centre, and 10 points in from two
/// opposite corners.
fn places(display: &FixtureDisplay) -> [(f64, f64); 3] {
    let [_, _, width, height] = display.bounds;
    [(width / 2.0, height / 2.0), (10.0, 10.0), (width - 10.0, height - 10.0)]
}

/// What the listening page on a display of `scale` heard so far.
fn heard_at(server: &WebServer, scale: f64) -> Vec<Value> {
    heard_of(server, &scale_post(scale)).unwrap_or_else(|problem| panic!("{problem}"))
}

/// Moves to each of the [`places`] of each display: the page of that display hears the move where it has that place, and
/// the page of the other display hears none of them. `page_at` turns a place of a display into the place of its page.
fn moves_find_their_place(
    fixture: &mut Fixture,
    server: &WebServer,
    displays: &[FixtureDisplay],
    what: &str,
    page_at: impl Fn(&FixtureDisplay, (f64, f64)) -> (f64, f64),
) {
    for display in displays {
        let other = displays
            .iter()
            .find(|other| other.id != display.id)
            .expect("two displays");
        let elsewhere = heard_at(server, other.scale).len();
        let mut largest = 0.0_f64;
        for place in places(display) {
            let from = heard_at(server, display.scale).len();
            post(fixture, &format!("move {}", on(display, place)));
            let wanted = page_at(display, place);
            let (moved, distance) = hears_of(server, &scale_post(display.scale), from, "mousemove", wanted);
            assert_eq!(moved["buttons"], 0, "{what}: a move without a button: {moved}");
            largest = largest.max(distance);
        }
        thread::sleep(QUIET);
        let heard_there = heard_at(server, other.scale).split_off(elsewhere);
        assert!(
            heard_there.is_empty(),
            "{what}: the page of the other display heard the moves of this one: {heard_there:?}"
        );
        println!(
            "{what}: at {}x the three places are felt, {largest} points off at most, and by no other page",
            display.scale
        );
    }
}

/// A press on the first display, a drag onto the second one and the release there (06-CONTEXT D-65 (9)), in a Span: the
/// first page hears no release until the pointer is over it again, then exactly one before that move, and no button from
/// there on. The second page hears neither the press nor the release.
fn a_release_elsewhere_comes_with_the_return(
    fixture: &mut Fixture,
    server: &WebServer,
    displays: &[FixtureDisplay],
    what: &str,
    page_at: impl Fn(&FixtureDisplay, (f64, f64)) -> (f64, f64),
) {
    let (first, second) = (&displays[0], &displays[1]);
    let (own, other) = (scale_post(first.scale), scale_post(second.scale));
    let count = |events: &[Value], kind: &str| events.iter().filter(|event| event["type"] == kind).count();

    let from = heard_at(server, first.scale).len();
    post(fixture, &format!("move {}", on(first, IN_BOX)));
    hears_of(server, &own, from, "mousemove", page_at(first, IN_BOX));
    let pressed = heard_at(server, first.scale).len();
    let there = heard_at(server, second.scale).len();
    post(fixture, &format!("press left {} 1", on(first, IN_BOX)));
    hears_of(server, &own, pressed, "mousedown", page_at(first, IN_BOX));

    let [_, _, width, height] = second.bounds;
    let far = (width / 2.0, height / 2.0);
    post(
        fixture,
        &format!("drag left {}", on(first, (first.bounds[2] - 10.0, IN_BOX.1))),
    );
    post(fixture, &format!("drag left {}", on(second, far)));
    post(fixture, &format!("release left {}", on(second, far)));
    hears_of(server, &other, there, "mousemove", page_at(second, far));
    thread::sleep(QUIET);
    let away = heard_at(server, first.scale).split_off(pressed);
    assert_eq!(
        count(&away, "mouseup"),
        0,
        "{what}: a release before the return: {away:?}"
    );

    let returned = heard_at(server, first.scale).len();
    post(fixture, &format!("move {}", on(first, BESIDE)));
    hears_of(server, &own, returned, "mousemove", page_at(first, BESIDE));
    post(fixture, &format!("move {}", on(first, IN_BOX)));
    thread::sleep(QUIET);
    let back = heard_at(server, first.scale).split_off(returned);
    assert_eq!(
        back[0]["type"], "mouseup",
        "{what}: the release comes before the move: {back:?}"
    );
    assert!(
        back.iter().all(|event| event["buttons"] == 0),
        "{what}: a button is left: {back:?}"
    );
    let all = heard_at(server, first.scale).split_off(pressed);
    assert_eq!(count(&all, "mouseup"), 1, "{what}: {all:?}");
    let other_heard = heard_at(server, second.scale).split_off(there);
    assert_eq!(
        (count(&other_heard, "mousedown"), count(&other_heard, "mouseup")),
        (0, 0),
        "{what}: {other_heard:?}"
    );
    println!("{what}: the release on the other display came with the return, once");
}

/// D-11 on two displays of different scales: each web engine puts the pointer where the person sees it on the 2x display
/// and in one display's part of a Span, and gives a page the release that ended on the other display (D-65 (9)).
#[test]
#[ignore = "moves the runner's pointer over two displays, one of them a virtual 2x one; rust.yml runs it on the macOS legs"]
fn the_mouse_finds_its_place_on_a_2x_display_and_in_a_span() {
    const NAME: &str = "the_mouse_finds_its_place_on_a_2x_display_and_in_a_span";
    if !mouse_open(NAME) || !full_set(NAME) {
        return;
    }
    desktop_in_front(NAME);
    let mut fixture = Fixture::start();
    add_display(&mut fixture, 2);
    let displays = ordered(&mut fixture);
    println!("macos engines: {NAME}: displays {displays:?}");
    assert_eq!(displays.len(), 2, "{displays:?}");
    assert!(
        displays[0].scale != displays[1].scale,
        "the pages are told apart by their scale: {displays:?}"
    );
    let union = union_bounds(&displays);
    for engine in [&CEF, &WEBKIT] {
        // In Duplicate each display has a page of its own over the whole of it.
        for (mode, spans) in [("SameDuplicate", false), ("SpanAcross", true)] {
            let what = format!("macos engines: {NAME}: {} {mode}", engine.short);
            let server = WebServer::start();
            server.put("/mouse", "text/html", listening_page(true));
            let mut stage = Stage::start(
                &format!("mouse-2x-{}-{mode}", engine.short),
                engine,
                &json!({ "Engine": { "InputType": "OnlyMouse", "InputDesktop": false, "DisplayScreenType": mode } }),
            );
            needle_theme(&stage.library(), "needle-mouse", 1, &server.url("/mouse"));
            stage.apply("needle-mouse");
            let renderers = stage.playing(2, engine);
            wait_until("two renderers that read the mouse and two pages", PAGE_LIMIT, || {
                for renderer in &renderers {
                    let log = stage.slot_log(renderer.slot);
                    if !log.contains("raw input registered") {
                        return Err(log);
                    }
                }
                for display in &displays {
                    heard_of(&server, &scale_post(display.scale))?;
                }
                Ok(())
            });
            // The page of a Span lies over the box around both displays.
            let page_at = |display: &FixtureDisplay, (x, y): (f64, f64)| {
                if spans {
                    (display.bounds[0] + x - union[0], display.bounds[1] + y - union[1])
                } else {
                    (x, y)
                }
            };
            moves_find_their_place(&mut fixture, &server, &displays, &what, page_at);
            if spans {
                a_release_elsewhere_comes_with_the_return(&mut fixture, &server, &displays, &what, page_at);
            }
            stage.stop();
        }
    }
    remove_display(&mut fixture);
    passed(NAME);
}

/// The word the keyboard tests type, and look for in every file Sucrose wrote.
const WORD: &str = "qzxjvk";
/// The Mac key codes of the letters of [`WORD`] on the U.S. layout (`kVK_ANSI_…`), and the Windows codes a page reads.
const WORD_KEYS: [(u16, u32); 6] = [(12, 81), (6, 90), (7, 88), (38, 74), (9, 86), (40, 75)];
/// Further Mac key codes the tests post.
const KEY_A: u16 = 0;
const KEY_H: u16 = 4;
const KEY_E: u16 = 14;
const DIGIT_1: u16 = 18;
const COMMAND: u16 = 55;
const SHIFT: u16 = 56;
const OPTION: u16 = 58;
const LEFT_ARROW: u16 = 123;
/// The event flags of the held modifiers, and those a real arrow key carries.
const SHIFT_FLAG: u64 = 1 << 17;
const OPTION_FLAG: u64 = 1 << 19;
const COMMAND_FLAG: u64 = 1 << 20;
const ARROW_FLAGS: u64 = (1 << 21) | (1 << 23);
/// The log filter of the keyboard tests: everything Sucrose can say, so that a line that names a key would show.
const KEYS_FILTER: &str = "info,sucrose=debug,sucrose_engine=debug,sucrose_engine_cef=debug,\
     sucrose_engine_web=debug,sucrose_engine_webkit=debug,sucrose_ipc=debug,sucrose_platform=debug";

/// Whether the tests that need the keys play on this image: rust.yml hands the matrix flag of the probe's answer in as
/// `SUCROSE_TEST_KEYS`. A closed image says so for the CI step, and the test returns.
fn keys_open(test: &str) -> bool {
    if env::var("SUCROSE_TEST_KEYS").is_ok_and(|value| value == "closed") {
        println!("macos engines: {test} left out on this image");
        return false;
    }
    true
}

/// Has the fixture post one event of the keyboard (`state` is `down`, `repeat` or `up`) with the event flags `flags`,
/// and prints nothing of it.
fn post_key_at_once(fixture: &mut Fixture, code: u16, state: &str, flags: u64) {
    let answer = fixture.send_unprinted(&format!("input key {code} {state} {flags}"));
    assert_eq!(answer, "input access=true", "macOS does not let the fixture post a key");
}

/// [`post_key_at_once`], and time for the event to arrive before the next one.
fn post_key(fixture: &mut Fixture, code: u16, state: &str, flags: u64) {
    post_key_at_once(fixture, code, state, flags);
    thread::sleep(POSTED_GAP);
}

/// A press and a release of one key.
fn tap_key(fixture: &mut Fixture, code: u16, flags: u64) {
    post_key(fixture, code, "down", flags);
    post_key(fixture, code, "up", flags);
}

/// Types [`WORD`].
fn type_word(fixture: &mut Fixture) {
    for (code, _) in WORD_KEYS {
        tap_key(fixture, code, 0);
    }
}

/// Everything the keyboard tests type: the word; a held key that repeats three times; Shift with 1; the left arrow;
/// Option with E, which is the dead accent, and then E; Command with A; Escape.
fn type_everything(fixture: &mut Fixture) {
    type_word(fixture);
    post_key(fixture, KEY_H, "down", 0);
    for _ in 0..3 {
        post_key(fixture, KEY_H, "repeat", 0);
    }
    post_key(fixture, KEY_H, "up", 0);
    post_key(fixture, SHIFT, "down", SHIFT_FLAG);
    tap_key(fixture, DIGIT_1, SHIFT_FLAG);
    post_key(fixture, SHIFT, "up", 0);
    tap_key(fixture, LEFT_ARROW, ARROW_FLAGS);
    post_key(fixture, OPTION, "down", OPTION_FLAG);
    tap_key(fixture, KEY_E, OPTION_FLAG);
    post_key(fixture, OPTION, "up", 0);
    tap_key(fixture, KEY_E, 0);
    post_key(fixture, COMMAND, "down", COMMAND_FLAG);
    tap_key(fixture, KEY_A, COMMAND_FLAG);
    post_key(fixture, COMMAND, "up", 0);
    tap_key(fixture, ESCAPE, 0);
}

/// One `keydown` or `keyup` as the typing page keeps it: `key`, `code`, `keyCode` and whether Shift, Option (`alt`) and
/// Command (`meta`) are held. No key is marked as a repeat, also not one of a held key.
fn key_heard(kind: &str, key: &str, code: &str, key_code: u32, [shift, alt, meta]: [bool; 3]) -> Value {
    json!({
        "type": kind, "key": key, "code": code, "keyCode": key_code,
        "shift": shift, "ctrl": false, "alt": alt, "meta": meta,
        "repeat": false, "trusted": true,
    })
}

/// What a page hears of [`type_everything`], the same on both engines. Nothing of the dead key: its `key`, and the E
/// under Option, are not there, only Option itself.
fn everything_heard() -> Vec<Value> {
    const NONE: [bool; 3] = [false, false, false];
    const SHIFTED: [bool; 3] = [true, false, false];
    const OPTIONED: [bool; 3] = [false, true, false];
    const COMMANDED: [bool; 3] = [false, false, true];
    fn pair(heard: &mut Vec<Value>, key: &str, code: &str, key_code: u32, held: [bool; 3]) {
        heard.push(key_heard("keydown", key, code, key_code, held));
        heard.push(key_heard("keyup", key, code, key_code, held));
    }
    let mut heard = Vec::new();
    for (letter, (_, key_code)) in WORD.chars().zip(WORD_KEYS) {
        let code = format!("Key{}", letter.to_ascii_uppercase());
        pair(&mut heard, &letter.to_string(), &code, key_code, NONE);
    }
    for _ in 0..4 {
        heard.push(key_heard("keydown", "h", "KeyH", 72, NONE));
    }
    heard.push(key_heard("keyup", "h", "KeyH", 72, NONE));
    heard.push(key_heard("keydown", "Shift", "ShiftLeft", 16, SHIFTED));
    pair(&mut heard, "!", "Digit1", 49, SHIFTED);
    heard.push(key_heard("keyup", "Shift", "ShiftLeft", 16, NONE));
    pair(&mut heard, "ArrowLeft", "ArrowLeft", 37, NONE);
    heard.push(key_heard("keydown", "Alt", "AltLeft", 18, OPTIONED));
    heard.push(key_heard("keyup", "Alt", "AltLeft", 18, NONE));
    pair(&mut heard, "e", "KeyE", 69, NONE);
    heard.push(key_heard("keydown", "Meta", "MetaLeft", 91, COMMANDED));
    pair(&mut heard, "a", "KeyA", 65, COMMANDED);
    heard.push(key_heard("keyup", "Meta", "MetaLeft", 91, NONE));
    pair(&mut heard, "Escape", "Escape", 27, NONE);
    heard
}

/// Where `heard` differs from `wanted`: the number of events, and for each the names of the fields, never their values.
fn differences(heard: &[Value], wanted: &[Value]) -> Vec<String> {
    let mut found = Vec::new();
    if heard.len() != wanted.len() {
        found.push(format!("{} events, not {}", heard.len(), wanted.len()));
    }
    for (number, (heard, wanted)) in heard.iter().zip(wanted).enumerate() {
        let fields: Vec<&str> = wanted
            .as_object()
            .into_iter()
            .flatten()
            .filter(|&(name, value)| heard[name.as_str()] != *value)
            .map(|(name, _)| name.as_str())
            .collect();
        if !fields.is_empty() {
            found.push(format!("event {number}: {}", fields.join(" ")));
        }
    }
    found
}

/// The page of the keyboard tests: a text field that holds the focus, and what the page hears of the keys, posted to the
/// test's server with the field's text, whether the document has the focus and how often the mouse moved, one post at a
/// time and again every half second.
fn typing_page() -> Vec<u8> {
    let script = "const keys=[],field=document.getElementById('field');let moves=0,busy=false,again=false;\
        function tell(){if(busy){again=true;return;}busy=true;\
        fetch('/post/typed',{method:'POST',body:JSON.stringify(\
        {keys,value:field.value,focus:document.hasFocus(),moves})})\
        .finally(()=>{busy=false;if(again){again=false;tell();}});}\
        for(const type of ['keydown','keyup']){addEventListener(type,e=>{\
        keys.push({type,key:e.key,code:e.code,keyCode:e.keyCode,shift:e.shiftKey,ctrl:e.ctrlKey,alt:e.altKey,\
        meta:e.metaKey,repeat:e.repeat,trusted:e.isTrusted});tell();},true);}\
        field.addEventListener('input',tell);\
        addEventListener('mousemove',()=>{moves++;tell();},{passive:true});\
        field.focus();\
        setInterval(()=>{if(document.activeElement!==field)field.focus();tell();},500);tell();";
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>needle keys</title>\
         <style>html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#204060}}\
         input{{position:absolute;left:300px;top:250px;width:300px;font-size:24px}}</style>\
         </head><body><input id=\"field\" autocomplete=\"off\" autocorrect=\"off\" autocapitalize=\"off\" \
         spellcheck=\"false\"><script>{script}</script></body></html>"
    )
    .into_bytes()
}

/// What the typing page posted last. The error says nothing of the text.
fn typed(server: &WebServer) -> Result<Value, String> {
    let body = server
        .latest_post("typed")
        .ok_or_else(|| "the page posted nothing yet".to_owned())?;
    serde_json::from_slice(&body).map_err(|_| "what the page posted is not JSON".to_owned())
}

/// The keys of what the typing page posted.
fn keys_of(page: &Value) -> Vec<Value> {
    page["keys"].as_array().cloned().unwrap_or_default()
}

/// A scratch service that plays the typing page with `engine` and the Interaction Method `input_type`, once the renderer
/// has registered its input and the page is heard from.
fn typing(engine: &Engine, stage_name: &str, server: &WebServer, input_type: &str) -> (Stage, Renderer) {
    server.put("/keys", "text/html", typing_page());
    let input = json!({ "Engine": { "InputType": input_type, "InputDesktop": false } });
    let program = Path::new(env!("CARGO_BIN_EXE_sucrose"));
    let mut stage = Stage::launch_logging(program, stage_name, engine, &input, KEYS_FILTER);
    needle_theme(&stage.library(), "needle-keys", 1, &server.url("/keys"));
    stage.apply("needle-keys");
    let renderer = stage.playing(1, engine)[0];
    wait_until(
        "a renderer that has registered its input and a page that says so",
        PAGE_LIMIT,
        || {
            let log = stage.slot_log(renderer.slot);
            if !log.contains("raw input registered") {
                return Err(log);
            }
            typed(server).map(drop)
        },
    );
    (stage, renderer)
}

/// The lines of the renderer's log that say what of the input is read, printed and returned.
fn input_lines(test: &str, stage: &Stage, renderer: Renderer) -> String {
    let lines: Vec<String> = stage
        .slot_log(renderer.slot)
        .lines()
        .filter(|line| line.contains("keys are not read") || line.contains("raw input registered"))
        .map(str::to_owned)
        .collect();
    let lines = lines.join("\n");
    println!("macos engines: {test}: the renderer says:\n{lines}");
    lines
}

/// Moves the pointer onto the wallpaper, and with the mouse in the Interaction Method waits until the page feels it.
fn over_the_wallpaper(fixture: &mut Fixture, display: &FixtureDisplay, server: &WebServer, felt: bool) {
    post(fixture, &format!("move {}", on(display, BESIDE)));
    post(fixture, &format!("move {}", on(display, IN_BOX)));
    if felt {
        wait_until("a move of the mouse in the typing page", HEARD_LIMIT, || {
            let page = typed(server)?;
            let moves = page["moves"].as_u64().unwrap_or(0);
            (moves > 0).then_some(()).ok_or_else(|| "no move".to_owned())
        });
    }
}

/// Gives the page a while to hear `count` keys, and then a while longer for what must not come, and returns what it
/// posted. A page that heard fewer is returned all the same, so that a run says which of them differ.
fn heard_keys(server: &WebServer, count: usize) -> Value {
    let _ = wait_seen(&format!("{count} keys in the page"), HEARD_LIMIT, || {
        let heard = keys_of(&typed(server)?).len();
        (heard >= count)
            .then_some(())
            .ok_or_else(|| format!("the page heard {heard} keys of {count}"))
    });
    thread::sleep(QUIET);
    typed(server).unwrap_or_else(|problem| panic!("{problem}"))
}

/// The application macOS counts as the front one, as `lsappinfo` names it.
fn front_application() -> String {
    let (_, front) = run_tool("/usr/bin/lsappinfo", &["front"]);
    let (_, facts) = run_tool("/usr/bin/lsappinfo", &["info", "-only", "name,pid", front.trim()]);
    facts.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The files of the data folder `data` that tell what Sucrose did (its logs, CEF's among them, its settings and its crash
/// reports) hold [`WORD`] nowhere. Returns how many were read.
fn holds_no_word(test: &str, data: &Path) -> usize {
    fn files(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                files(&path, found);
            } else {
                found.push(path);
            }
        }
    }
    let wide: Vec<u8> = WORD.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let holds = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
    let mut read = Vec::new();
    for folder in [
        data.join("Log"),
        data.join("Setting"),
        data.join("Cache").join("Report"),
    ] {
        files(&folder, &mut read);
    }
    let with_word: Vec<&PathBuf> = read
        .iter()
        .filter(|path| {
            let bytes = fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            holds(&bytes, WORD.as_bytes()) || holds(&bytes, &wide)
        })
        .collect();
    assert!(with_word.is_empty(), "{test}: the typed word is in {with_word:?}");
    let renderer_logs = read
        .iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("Renderer-"))
        })
        .count();
    assert!(
        renderer_logs > 0,
        "{test}: no log of a renderer among the files read: {read:?}"
    );
    read.len()
}

/// Prints what typing costs: the processor use of `pids`, the renderer and its engine processes, over 5 s without a key
/// and over 5 s with ten keys a second.
fn measure_keys(engine: &Engine, fixture: &mut Fixture, pids: &[u32]) {
    let percent = |from: f64, since: Instant| (usage(pids).0 - from) / since.elapsed().as_secs_f64() * 100.0;
    let (before, _) = usage(pids);
    let since = Instant::now();
    thread::sleep(Duration::from_secs(5));
    let idle = percent(before, since);

    let (before, _) = usage(pids);
    let since = Instant::now();
    for number in 0..50 {
        let next = since + Duration::from_millis(100) * (number + 1);
        post_key_at_once(fixture, KEY_H, "down", 0);
        post_key_at_once(fixture, KEY_H, "up", 0);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    let typing = percent(before, since);
    println!(
        "macos engines: keys measurement engine={} idle_cpu={idle:.1} typing_cpu={typing:.1}",
        engine.short
    );
}

/// The body of `perm_keys_reach_a_page_on_<engine>` (D-11 on macOS): with Input Monitoring granted, what is typed while
/// another application is in front and the pointer is over the wallpaper reaches the page's text field as real key
/// events, and nothing Sucrose writes holds it. With Keyboard Only the first key arrives too.
fn keys_reach_a_page(engine: &Engine, name: &str, stage_name: &str) {
    if !keys_open(name) {
        return;
    }
    desktop_in_front(name);
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let server = WebServer::start();
    let before = webkit_processes();
    let (stage, renderer) = typing(engine, stage_name, &server, "MouseKeyboard");
    let lines = input_lines(name, &stage, renderer);
    assert!(
        lines.contains("keyboard=true") && !lines.contains("keys are not read"),
        "{name}: the renderer does not read the keys"
    );
    over_the_wallpaper(&mut fixture, &display, &server, true);
    let front = front_application();

    type_everything(&mut fixture);

    let wanted = everything_heard();
    let page = heard_keys(&server, wanted.len());
    let heard = keys_of(&page);
    // Every problem of one run is collected, and none of them names what was typed.
    let mut problems = differences(&heard, &wanted);
    // The field: the word, and after it the held key's four, the mark of Shift with 1 and the letter that followed the
    // dead key, without its accent; nothing of Command with A. Where the arrow put the caret does not matter.
    let value = page["value"].as_str().unwrap_or_default();
    if !value.starts_with(WORD) {
        problems.push("the field does not begin with the word".to_owned());
    }
    let mut rest: Vec<char> = value.chars().skip(WORD.len()).collect();
    rest.sort_unstable();
    if rest != ['!', 'e', 'h', 'h', 'h', 'h'] {
        let count = rest.len();
        problems.push(format!(
            "after the word the field holds {count} characters, not the six that were typed"
        ));
    }
    if page["focus"] != true {
        problems.push("the document does not have the focus".to_owned());
    }
    // Measured, not asserted: whether the left arrow moved the caret, which put the later letter before the mark. CEF
    // is handed a key without AppKit's key bindings, so an editing key may not edit there.
    println!(
        "macos engines: {name}: the arrow moved the caret: {}",
        value.ends_with("e!")
    );
    let after = front_application();
    println!(
        "macos engines: {name}: heard {} keys; in front before: {front}; after: {after}",
        heard.len()
    );
    for pid in [renderer.pid, stage.service.pid()] {
        if after
            .split(|c: char| !c.is_ascii_digit())
            .any(|word| word == pid.to_string())
        {
            problems.push("Sucrose came to the front".to_owned());
        }
    }
    assert!(problems.is_empty(), "{name}: {problems:#?}");

    if engine.short == CEF.short {
        let mut processes = engine_processes(engine, &mut fixture, renderer.pid, &before);
        processes.push(renderer.pid);
        measure_keys(engine, &mut fixture, &processes);
    }
    let data = stage.service.dir.clone();
    stage.stop();
    let files = holds_no_word(name, &data);
    println!("macos engines: {name}: the word is in none of {files} files");

    // Keyboard Only: no mouse is read, and the first key arrives all the same.
    let server = WebServer::start();
    let (stage, renderer) = typing(engine, &format!("{stage_name}-only"), &server, "OnlyKeyboard");
    let lines = input_lines(name, &stage, renderer);
    assert!(
        lines.contains("mouse=false keyboard=true"),
        "{name}: Keyboard Only does not read the keys alone"
    );
    over_the_wallpaper(&mut fixture, &display, &server, false);
    tap_key(&mut fixture, WORD_KEYS[0].0, 0);
    let page = heard_keys(&server, 2);
    let differ = differences(&keys_of(&page), &wanted[..2]);
    assert!(
        differ.is_empty(),
        "{name}: Keyboard Only: what the page heard differs: {differ:?}"
    );
    println!("macos engines: {name}: Keyboard Only: the first key arrived");
    stage.stop();
    passed(name);
}

#[test]
#[ignore = "posts keys on the runner's desktop while Input Monitoring is refused; rust.yml runs it in the input step"]
fn perm_refused_keys_stay_out_of_every_page() {
    const NAME: &str = "perm_refused_keys_stay_out_of_every_page";
    desktop_in_front(NAME);
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    for (engine, stage_name) in [(&CEF, "keys-refused"), (&WEBKIT, "keys-refused-wkwebview")] {
        let server = WebServer::start();
        let (stage, renderer) = typing(engine, stage_name, &server, "MouseKeyboard");
        let lines = input_lines(NAME, &stage, renderer);
        assert!(
            lines
                .lines()
                .any(|line| line.contains("keys are not read") && line.contains("denied")),
            "{NAME}: {} does not say that keys are refused: {lines}",
            engine.short
        );
        assert!(
            lines.contains("keyboard=false"),
            "{NAME}: {}: the registration names a keyboard that is not read",
            engine.short
        );
        // The mouse goes on without the permission.
        over_the_wallpaper(&mut fixture, &display, &server, true);

        type_everything(&mut fixture);
        thread::sleep(QUIET);

        let page = typed(&server).unwrap_or_else(|problem| panic!("{problem}"));
        let keys = keys_of(&page).len();
        let length = page["value"].as_str().map_or(0, str::len);
        println!(
            "macos engines: {NAME}: engine={} moves={} keys={keys} characters={length}",
            engine.short, page["moves"]
        );
        assert_eq!(
            (keys, length),
            (0, 0),
            "{NAME}: {}: a key reached the page",
            engine.short
        );
        let folder = shot_folder(&stage.service.dir);
        let questions = questions_raised(renderer.pid, &folder);
        assert!(questions.is_empty(), "{NAME}: macOS asks the person: {questions:?}");
        stage.stop();
    }
    passed(NAME);
}

#[test]
#[ignore = "types into a Url theme with CEF on the runner's desktop; rust.yml runs it in the input step"]
fn perm_keys_reach_a_page_on_cef() {
    keys_reach_a_page(&CEF, "perm_keys_reach_a_page_on_cef", "keys");
}

#[test]
#[ignore = "types into a Url theme with WKWebView on the runner's desktop; rust.yml runs it in the input step"]
fn perm_keys_reach_a_page_on_wkwebview() {
    keys_reach_a_page(&WEBKIT, "perm_keys_reach_a_page_on_wkwebview", "keys-wkwebview");
}

/// The log filter of the focus tests: the platform's debug lines say what the Finder answered.
const FOCUS_FILTER: &str = "info,sucrose=debug,sucrose_engine_cef=debug,sucrose_platform=debug";

/// The Mac key code of W.
const KEY_W: u16 = 13;

/// The programs whose window over a whole display takes no press: the Dock keeps one (runner images), and the window
/// server and the window manager may.
const PASSED_THROUGH: [&str; 3] = ["Dock", "Window Server", "WindowManager"];

/// How far the drag on the desktop goes to the right, in points; half as far down.
const DRAG: f64 = 60.0;

/// One window of the fixture's `windows`, in points.
#[derive(Debug)]
struct ScreenWindow {
    owner: String,
    layer: i64,
    rect: [f64; 4],
}

/// Every window on screen, the front one first.
fn screen_windows(fixture: &mut Fixture) -> Vec<ScreenWindow> {
    let answer = fixture.send_unprinted("windows");
    let list = answer
        .strip_prefix("windows ")
        .unwrap_or_else(|| panic!("the fixture answered: {answer}"));
    list.split("; ")
        .filter_map(|window| {
            let (owner, rest) = window.split_once(" pid=")?;
            let mut words = rest.split(' ').skip(1);
            let layer = words.next()?.strip_prefix("layer=")?.parse().ok()?;
            let mut numbers = words.next()?.split(',').map(str::parse::<f64>);
            let mut rect = [0.0; 4];
            for value in &mut rect {
                *value = numbers.next()?.ok()?;
            }
            Some(ScreenWindow {
                owner: owner.to_owned(),
                layer,
                rect,
            })
        })
        .collect()
}

/// A point of `display` from which a drag meets no window of level 0 or above. The Finder puts the desktop's icons on
/// the right, so the left is looked at.
fn free_place(windows: &[ScreenWindow], display: &FixtureDisplay) -> Option<(f64, f64)> {
    let [left, top, width, height] = display.bounds;
    let whole = |[x, y, w, h]: [f64; 4]| x <= left && y <= top && x + w >= left + width && y + h >= top + height;
    let covered = |(px, py): (f64, f64)| {
        windows.iter().any(|window| {
            let [x, y, w, h] = window.rect;
            window.layer >= 0
                && !(whole(window.rect) && PASSED_THROUGH.contains(&window.owner.as_str()))
                && (x..x + w).contains(&px)
                && (y..y + h).contains(&py)
        })
    };
    // Below the menu bar and above the Dock.
    let mut y = top + 60.0;
    while y < top + height - 130.0 {
        let mut x = left + 20.0;
        while x < left + width * 0.7 {
            let corners = [(x, y), (x + DRAG, y), (x, y + DRAG / 2.0), (x + DRAG, y + DRAG / 2.0)];
            if !corners.into_iter().any(covered) {
                return Some((x, y));
            }
            x += 20.0;
        }
        y += 20.0;
    }
    None
}

fn yes_no(holds: bool) -> &'static str {
    if holds { "yes" } else { "no" }
}

/// What the two focus tests share (D-13): a window of the Finder in front, over a service that plays a Web theme and
/// silences it unless the desktop has the focus.
struct FocusScene {
    stage: Stage,
    fixture: Fixture,
    display: FixtureDisplay,
    /// The scratch folder whose window the Finder shows.
    folder: PathBuf,
    test: &'static str,
}

impl FocusScene {
    fn start(test: &'static str, name: &str) -> Self {
        assert!(
            env::var("CI").is_ok_and(|value| value == "true"),
            "refused: {test} opens a window of the Finder and posts input; it runs on a CI runner only"
        );
        desktop_in_front(test);
        let mut fixture = Fixture::start();
        let display = main_display(&mut fixture);
        let program = Path::new(env!("CARGO_BIN_EXE_sucrose"));
        // The Interaction Method stays as it comes, Mouse Only, so macOS is asked nothing.
        let extra = json!({ "Engine": { "VolumeDesktop": true } });
        let mut stage = Stage::launch_logging(program, name, &CEF, &extra, FOCUS_FILTER);
        write_needle_web_theme(&stage.library(), "needle-focus");
        stage.apply("needle-focus");
        stage.playing(1, &CEF);
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        fs::create_dir_all(&folder).expect("the scratch folder can be made");
        let mut scene = Self {
            stage,
            fixture,
            display,
            folder,
            test,
        };
        scene.open_the_folder();
        if scene.finder_windows() > 1 {
            // A window an earlier test left open would stay after this test closed its own.
            scene.tap(KEY_W, COMMAND_FLAG | OPTION_FLAG);
            wait_until("no window of the Finder", 15, || match scene.finder_windows() {
                0 => Ok(()),
                count => Err(format!("{count}")),
            });
            scene.open_the_folder();
        }
        scene
    }

    /// The windows of the Finder at level 0, the level of an ordinary window. The list gives no opacity, so a window too
    /// small to be a folder's is left out.
    fn finder_windows(&mut self) -> usize {
        screen_windows(&mut self.fixture)
            .iter()
            .filter(|window| window.owner == "Finder" && window.layer == 0)
            .filter(|window| window.rect[2] >= 100.0 && window.rect[3] >= 100.0)
            .count()
    }

    /// Brings the window of the scratch folder to the front, opening it where it is not open.
    fn open_the_folder(&mut self) {
        let (opened, said) = run_tool("/usr/bin/open", &[&self.folder.to_string_lossy()]);
        assert!(opened, "{}: /usr/bin/open failed: {said}", self.test);
        wait_until("a window of the Finder at level 0", 30, || {
            match self.finder_windows() {
                0 => Err("none".to_owned()),
                _ => Ok(()),
            }
        });
        thread::sleep(Duration::from_secs(2));
    }

    fn tap(&mut self, code: u16, flags: u64) {
        post_key_at_once(&mut self.fixture, code, "down", flags);
        thread::sleep(POSTED_GAP);
        post_key_at_once(&mut self.fixture, code, "up", flags);
    }

    /// Command with W, until no window of the Finder is listed.
    fn close_the_window(&mut self) {
        self.tap(KEY_W, COMMAND_FLAG);
        wait_until("the window of the Finder gone from the list", 15, || {
            match self.finder_windows() {
                0 => Ok(()),
                count => Err(format!("{count} windows of the Finder")),
            }
        });
    }

    /// A short drag on the free desktop. It is a drag and not a click, because a posted click does not give the desktop
    /// the Finder's focus on the runner images and a drag does (06-PROBE.md, `d_focus_desktop`).
    fn drag_on_the_desktop(&mut self) {
        let windows = screen_windows(&mut self.fixture);
        let (x, y) = free_place(&windows, &self.display)
            .unwrap_or_else(|| panic!("{}: no free place on the desktop: {windows:?}", self.test));
        let mut events = vec![format!("move {x} {y}"), format!("press left {x} {y} 1")];
        let along = |step: f64| format!("{} {}", x + DRAG * step, y + DRAG / 2.0 * step);
        events.extend([0.25, 0.5, 1.0].map(|step| format!("drag left {}", along(step))));
        events.push(format!("release left {}", along(1.0)));
        for event in events {
            let answer = self.fixture.send(&format!("input {event}"));
            assert_eq!(
                answer, "input access=true",
                "{}: macOS keeps the fixture's events back, so the row of kTCCServicePostEvent does not count for it",
                self.test
            );
            thread::sleep(POSTED_GAP);
        }
        if let Some(problem) = screenshot_problem(
            "macos engines",
            1,
            &shot_folder(&self.stage.service.dir).join(format!("{}.png", self.test)),
        ) {
            println!(
                "macos engines: {}: no picture of the desktop after the drag: {problem}",
                self.test
            );
        }
    }

    /// Whether the sound rule mutes the wallpapers now, as the service told them last.
    fn muted(&self) -> bool {
        service_log(&self.stage.service)
            .lines()
            .rev()
            .find(|line| line.contains("sound rules muted="))
            .is_some_and(|line| line.contains("muted=true") && line.contains("reason=desktop"))
    }

    fn wait_muted(&self, want: bool, seconds: u64) {
        wait_until(&format!("sound rules muted={want}"), seconds, || {
            if self.muted() == want {
                Ok(())
            } else {
                Err(service_log(&self.stage.service))
            }
        });
    }

    /// What the service logged of the Finder's answers: the word and how long the look took, in milliseconds.
    fn finder_said(&self) -> Vec<(String, u64)> {
        service_log(&self.stage.service)
            .lines()
            .filter_map(|line| {
                let (_, said) = line.split_once("the Finder says ")?;
                let mut words = said.split_whitespace();
                let word = words.next()?.to_owned();
                (words.next()? == "after").then_some(())?;
                Some((word, words.next()?.parse().ok()?))
            })
            .collect()
    }

    /// Waits until the last answer the service logged is `word` and the wallpapers are muted as `muted` says.
    fn wait_finder(&self, word: &str, muted: bool, seconds: u64) {
        wait_until(
            &format!("\"the Finder says {word}\" and muted={muted}"),
            seconds,
            || {
                let said = self.finder_said();
                if said.last().is_some_and(|(last, _)| last == word) && self.muted() == muted {
                    Ok(())
                } else {
                    Err(format!("{said:?}; {}", service_log(&self.stage.service)))
                }
            },
        );
    }
}

#[test]
#[ignore = "opens a window of the Finder on the runner's desktop while Accessibility is refused; rust.yml runs it in the input step"]
fn perm_refused_focus_is_the_close_guess() {
    const NAME: &str = "perm_refused_focus_is_the_close_guess";
    let mut scene = FocusScene::start(NAME, "focus-refused");
    wait_for_service_log(&scene.stage.service, "permission accessibility state=denied", 30);
    scene.wait_muted(true, 30);

    // The guess: the Finder in front with a window is not the desktop, wherever its focus is.
    scene.drag_on_the_desktop();
    let since = Instant::now();
    thread::sleep(Duration::from_secs(2));
    let (listed, muted) = loop {
        let seen = wait_until("muted as long as a window of the Finder is listed", 3, || {
            let (listed, muted) = (scene.finder_windows() > 0, scene.muted());
            if listed == muted {
                Ok((listed, muted))
            } else {
                Err(format!("listed={listed} muted={muted}"))
            }
        });
        if since.elapsed() >= Duration::from_secs(5) {
            break seen;
        }
        thread::sleep(Duration::from_millis(500));
    };
    println!(
        "macos engines: {NAME}: listed={} muted={}",
        yes_no(listed),
        yes_no(muted)
    );

    // In front again: a click at its old place would miss a window that macOS has moved aside (D-26).
    scene.open_the_folder();
    scene.wait_muted(true, 15);
    scene.close_the_window();
    scene.drag_on_the_desktop();
    scene.wait_muted(false, 15);
    let said = scene.finder_said();
    assert!(
        said.is_empty(),
        "{NAME}: the Finder was asked without Accessibility: {said:?}"
    );
    passed(NAME);
}

#[test]
#[ignore = "opens a window of the Finder on the runner's desktop with Accessibility; rust.yml runs it in the input step"]
fn perm_allowed_focus_tells_the_desktop_from_a_finder_window() {
    const NAME: &str = "perm_allowed_focus_tells_the_desktop_from_a_finder_window";
    let mut scene = FocusScene::start(NAME, "focus-allowed");
    wait_for_service_log(&scene.stage.service, "permission accessibility state=granted", 30);
    // Wide: a first answer that is slow costs a rest of ten seconds.
    scene.wait_finder("window", true, 60);

    scene.drag_on_the_desktop();
    scene.wait_finder("desktop", false, 30);
    let (listed, muted) = (scene.finder_windows() > 0, scene.muted());
    println!(
        "macos engines: {NAME}: listed={} muted={}",
        yes_no(listed),
        yes_no(muted)
    );
    assert!(
        listed,
        "{NAME}: the window of the Finder left the list, so the desktop was not told from it"
    );

    scene.open_the_folder();
    scene.wait_finder("window", true, 30);
    scene.close_the_window();
    let look_ms = scene.finder_said().into_iter().map(|(_, ms)| ms).max().unwrap_or(0);
    println!("macos engines: focus measurement look_ms={look_ms}");
    passed(NAME);
}

/// The script of the capture page and of its frames. `ask` gives the kinds of the tracks a request got, each with its
/// state, or the name of its error, and never a label or an id of a device.
const ASK_SCRIPT: &str = r#"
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
/// answer. Its query says how far it goes: `first` stops after the microphone and the camera, `visible` waits until the
/// page is shown (WebKit keeps the request of a covered page waiting) and `screen` asks for the screen too. `OTHER` is
/// the address of a frame of another origin.
const CAPTURE_SCRIPT: &str = r#"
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
  if (query.has('first')) { return; }
  const has = { audio: microphone === 'audio-live', video: camera === 'video-live' };
  if (has.audio || has.video) {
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
    post('screen', [await askScreen(window), devices ? 'devices' : 'none', typeof devices?.getDisplayMedia].join(' '));
  }
  post('done', 'done');
}
document.getElementById('c').style.background = 'ARRIVED';
run();
"#;

/// The page of a frame of the capture page: it asks for the devices its query names and tells the page around it.
fn frame_page() -> Vec<u8> {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>needle frame</title></head><body><script>{ASK_SCRIPT}\
         const query = new URLSearchParams(location.search);\
         ask(window, {{ audio: query.has('audio'), video: query.has('video') }})\
         .then((got) => parent.postMessage(got, '*'));</script></body></html>"
    )
    .into_bytes()
}

/// The switch of Chromium that makes a microphone and a camera up, so that an image without one still shows what Sucrose
/// does with a page's request. Only these tests hand it in, as a switch of the user's own.
const MADE_UP_DEVICE_SWITCH: &str = "use-fake-device-for-media-stream";

/// The settings that hand CEF [`MADE_UP_DEVICE_SWITCH`] beside the legacy default switches, which a dictionary of this
/// one key would drop, in the scratch data folder of the test. The switch stands alone: Chromium reads a value as the
/// configuration of its made-up cameras, and one it cannot read, such as `1`, leaves it with none.
fn made_up_devices() -> Value {
    let mut switches = legacy_defaults_cef();
    switches.insert(MADE_UP_DEVICE_SWITCH.to_owned(), String::new());
    json!({ "Engine": { "CefArguments": switches } })
}

/// A scratch service that plays the capture page of `server`, with the query `query`, as a Url theme with `engine`;
/// `other` serves its frames of another origin.
fn capture_stage(
    engine: &Engine,
    stage_name: &str,
    server: &WebServer,
    other: &WebServer,
    query: &str,
    extra: &Value,
) -> (Stage, Renderer) {
    let script = format!("{ASK_SCRIPT}{CAPTURE_SCRIPT}")
        .replace("'OTHER'", &format!("'{}'", other.url("")))
        .replace("ARRIVED", &format!("rgb({},{},{})", ARRIVED[0], ARRIVED[1], ARRIVED[2]));
    server.put(
        "/capture",
        "text/html",
        needle_page("needle capture", &script).into_bytes(),
    );
    server.put("/frame", "text/html", frame_page());
    other.put("/frame", "text/html", frame_page());
    let mut stage = Stage::start(stage_name, engine, extra);
    needle_theme(
        &stage.library(),
        "needle-capture",
        1,
        &server.url(&format!("/capture{query}")),
    );
    stage.apply("needle-capture");
    let renderer = stage.playing(1, engine)[0];
    (stage, renderer)
}

/// What the capture page posted under `name`, once it has.
fn answered(server: &WebServer, name: &str) -> String {
    wait_until(&format!("the answer `{name}` of the capture page"), PAGE_LIMIT, || {
        server
            .latest_post(name)
            .map(|body| String::from_utf8_lossy(&body).into_owned())
            .ok_or_else(|| "nothing posted yet".to_owned())
    })
}

/// Waits until the capture page has counted on: the wallpaper runs.
fn counts_on(server: &WebServer) {
    let count = || {
        server
            .latest_post("count")
            .and_then(|body| String::from_utf8(body).ok()?.parse::<u64>().ok())
            .ok_or_else(|| "no count yet".to_owned())
    };
    let before = wait_until("the count of the capture page", PAGE_LIMIT, count);
    wait_until("the capture page counting on", 20, || {
        let now = count()?;
        (now > before + 1)
            .then_some(())
            .ok_or_else(|| format!("{before} then {now}"))
    });
}

#[test]
#[ignore = "asks for the microphone and the camera while both are refused; rust.yml runs it in the input step"]
fn perm_refused_capture_leaves_the_wallpaper_running() {
    const NAME: &str = "perm_refused_capture_leaves_the_wallpaper_running";
    desktop_in_front(NAME);
    let short = env::var("SUCROSE_ENGINE_TESTS").is_ok_and(|value| value == "short");
    for (engine, stage_name, extra) in [
        (&CEF, "capture-refused", made_up_devices()),
        (&WEBKIT, "capture-refused-wkwebview", json!({})),
    ] {
        let webkit = engine.short == WEBKIT.short;
        if webkit && short {
            println!("macos engines: {NAME}: engine=wkwebview not asked on this leg (short set)");
            continue;
        }
        let (server, other) = (WebServer::start(), WebServer::start());
        let (stage, renderer) = capture_stage(engine, stage_name, &server, &other, "?first", &extra);
        for device in ["microphone", "camera"] {
            let answer = answered(&server, device);
            println!("macos engines: {NAME}: engine={} {device}={answer}", engine.short);
            // A program outside a bundle and without a grant gets no mediaDevices from WebKit at all.
            assert!(
                answer == "NotAllowedError" || (webkit && answer == "no mediaDevices"),
                "{NAME}: {}: {device} was not refused: {answer}",
                engine.short
            );
        }
        if !webkit {
            wait_until("the two refusals of Sucrose's handler in the log", 10, || {
                let log = stage.slot_log(renderer.slot);
                let refused = log.lines().filter(|line| line.contains("which is refused")).count();
                (refused >= 2).then_some(()).ok_or(log)
            });
        }
        counts_on(&server);
        let folder = shot_folder(&stage.service.dir);
        let questions = questions_raised(renderer.pid, &folder);
        assert!(questions.is_empty(), "{NAME}: macOS asks the person: {questions:?}");
        stage.stop();
    }
    passed(NAME);
}

/// What a request for the devices `audio` and `video` gets when it gets them, as the capture page says it.
fn live(audio: bool, video: bool) -> String {
    [(audio, "audio-live"), (video, "video-live")]
        .into_iter()
        .filter_map(|(asked, kind)| asked.then_some(kind))
        .collect::<Vec<_>>()
        .join("+")
}

/// Checks what the capture page posted after its first two requests, where the image has the devices `audio` and `video`:
/// both in one request, two requests at once, a frame of the same origin, and a frame of another origin without and with
/// the page's word.
fn further_requests_are_answered(test: &str, server: &WebServer, audio: bool, video: bool) {
    let all = live(audio, video);
    let two = format!("{} {}", live(audio, !audio), live(!video, video));
    for (name, wanted) in [
        ("both", all.as_str()),
        ("two", two.as_str()),
        ("same", all.as_str()),
        ("other", "NotAllowedError"),
        ("allowed", all.as_str()),
    ] {
        let answer = answered(server, name);
        println!("macos engines: {test}: {name}={answer}");
        assert_eq!(answer, wanted, "{test}: {name}");
    }
}

#[test]
#[ignore = "asks for the microphone, the camera and the screen with CEF; rust.yml runs it in the input step"]
fn perm_allowed_capture_reaches_a_page_on_cef() {
    const NAME: &str = "perm_allowed_capture_reaches_a_page_on_cef";
    desktop_in_front(NAME);
    // The image's own devices first: none of them is an image's, an error of another name is Sucrose's.
    let (server, other) = (WebServer::start(), WebServer::start());
    let (stage, _) = capture_stage(&CEF, "capture-real", &server, &other, "?first", &json!({}));
    for (device, wanted) in [("microphone", live(true, false)), ("camera", live(false, true))] {
        let answer = answered(&server, device);
        assert!(
            answer == wanted || answer == "NotFoundError",
            "{NAME}: the image's {device}: {answer}"
        );
        let found = if answer == wanted { "real" } else { "none" };
        println!("macos engines: {NAME}: engine=cef {device} device={found}");
    }
    stage.stop();

    let (server, other) = (WebServer::start(), WebServer::start());
    let (mut stage, renderer) = capture_stage(&CEF, "capture", &server, &other, "", &made_up_devices());
    for (device, wanted) in [("microphone", live(true, false)), ("camera", live(false, true))] {
        let answer = answered(&server, device);
        println!("macos engines: {NAME}: {device}={answer}");
        assert_eq!(answer, wanted, "{NAME}: the made-up {device}");
    }
    further_requests_are_answered(NAME, &server, true, true);
    answered(&server, "done");

    // The screen, although the developer port gives the page its gesture: in the page, and from the empty document of a
    // new frame, which is made before the call that asks so that the gesture reaches it.
    let port = stage.port_of(renderer.slot);
    let page = server.url("/capture");
    page_value_at(port, &page, "window.empty = emptyFrame(), true").unwrap_or_else(|problem| panic!("{problem}"));
    let screens = page_value_at(
        port,
        &page,
        "(async () => [await askScreen(window), await askScreen(window.empty)])()",
    )
    .unwrap_or_else(|problem| panic!("{problem}"));
    println!("macos engines: {NAME}: the screen in the page and in an empty frame: {screens}");
    assert_eq!(screens[0], "NotAllowedError", "{NAME}: the screen in the page");
    assert!(
        screens[1] == "NotAllowedError" || screens[1] == "InvalidStateError",
        "{NAME}: the screen in an empty frame: {screens}"
    );
    let refused = wait_until("the refusal of the screen in the log", 10, || {
        let log = stage.slot_log(renderer.slot);
        // The bits of the screen are 4 and 8.
        let refused: Vec<String> = log
            .lines()
            .filter(|line| line.contains("which is refused"))
            .filter(|line| field_number(line, "requested").is_some_and(|bits| bits >= 4.0))
            .map(str::to_owned)
            .collect();
        if refused.is_empty() { Err(log) } else { Ok(refused) }
    });
    println!("macos engines: {NAME}: refused by Sucrose's handler: {refused:#?}");

    // Sucrose's own page of a Gif theme asks for nothing by itself; asked through the developer port, it gets the devices
    // as every page does.
    write_moving_gif_theme(&stage.library(), "needle-gif");
    stage.apply("needle-gif");
    wait_until(
        "Sucrose's own page of the Gif theme",
        PAGE_LIMIT,
        || match page_value(port, "document.readyState")? {
            Value::String(state) if state == "complete" => Ok(()),
            other => Err(format!("{other}")),
        },
    );
    let got = page_value(
        port,
        &format!("(async () => {{ {ASK_SCRIPT} return ask(window, {{ audio: true, video: true }}); }})()"),
    )
    .unwrap_or_else(|problem| panic!("{problem}"));
    println!("macos engines: {NAME}: Sucrose's own Gif page: {got}");
    assert_eq!(got, Value::String(live(true, true)), "{NAME}: Sucrose's own Gif page");

    // A running CEF renderer shows no other page in place: a new one of the same slot plays the Gif theme.
    let renderer = stage
        .renderers()
        .into_iter()
        .find(|now| now.slot == renderer.slot)
        .expect("a renderer of the slot");
    let folder = shot_folder(&stage.service.dir);
    let questions = questions_raised(renderer.pid, &folder);
    assert!(questions.is_empty(), "{NAME}: macOS asks the person: {questions:?}");
    stage.stop();
    passed(NAME);
}

#[test]
#[ignore = "asks for the microphone, the camera and the screen with WKWebView; rust.yml runs it in the input step"]
fn perm_allowed_capture_reaches_a_page_on_wkwebview() {
    const NAME: &str = "perm_allowed_capture_reaches_a_page_on_wkwebview";
    desktop_in_front(NAME);
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let (server, other) = (WebServer::start(), WebServer::start());
    let (stage, renderer) = capture_stage(
        &WEBKIT,
        "capture-wkwebview",
        &server,
        &other,
        "?visible&screen",
        &json!({}),
    );
    let folder = shot_folder(&stage.service.dir);
    // WebKit keeps the request of a covered page waiting: the screen has to show the page.
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join("wkwebview-capture.png"),
    );
    let has = [("microphone", live(true, false)), ("camera", live(false, true))].map(|(device, wanted)| {
        let answer = answered(&server, device);
        let found = answer == wanted;
        // Another error than NotAllowedError is a device the image lacks.
        assert!(
            found || !["NotAllowedError", "no answer", "no mediaDevices"].contains(&answer.as_str()),
            "{NAME}: the image's {device}: {answer}"
        );
        let word = if found { "real" } else { "none" };
        println!("macos engines: {NAME}: engine=wkwebview {device} device={word} answer={answer}");
        found
    });
    let [audio, video] = has;
    if audio || video {
        further_requests_are_answered(NAME, &server, audio, video);
    }
    let screen = answered(&server, "screen");
    println!("macos engines: {NAME}: the screen in the page, then an empty frame: {screen}");
    assert_eq!(
        screen, "NotAllowedError devices undefined",
        "{NAME}: the screen is refused in the page and an empty frame has no such function"
    );
    let questions = questions_raised(renderer.pid, &folder);
    assert!(questions.is_empty(), "{NAME}: macOS asks the person: {questions:?}");
    stage.stop();
    if audio || video {
        passed(NAME);
    } else {
        println!("macos engines: {NAME} real Mac only: no device");
    }
}

#[test]
fn the_length_of_a_recording_is_written_into_its_info() {
    fn element(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.push(0x80 | u8::try_from(payload.len()).expect("a small element"));
        out.extend_from_slice(payload);
        out
    }
    let header = element(&[0x1A, 0x45, 0xDF, 0xA3], &element(&[0x42, 0x82], b"webm"));
    let scale = element(&[0x2A, 0xD7, 0xB1], &[0x0F, 0x42, 0x40]);
    let mut recording = header.clone();
    recording.extend([0x18, 0x53, 0x80, 0x67, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    recording.extend(element(&[0x15, 0x49, 0xA9, 0x66], &scale));
    let cluster = [0x1F, 0x43, 0xB6, 0x75, 0xFF, 1, 2, 3];
    recording.extend(cluster);

    let written = with_duration(&recording, 3000.0).expect("written");

    let mut info = scale.clone();
    info.extend([0x44, 0x89, 0x88]);
    info.extend(3000.0_f64.to_be_bytes());
    let mut expected = recording[..header.len() + 12].to_vec();
    expected.extend([0x15, 0x49, 0xA9, 0x66, 0x01, 0, 0, 0, 0, 0, 0]);
    expected.push(u8::try_from(info.len()).expect("small"));
    expected.extend(&info);
    expected.extend(cluster);
    assert_eq!(written, expected);
    // A recording that carries its length already is left as it is.
    assert_eq!(with_duration(&written, 1234.0).expect("kept"), written);
    assert!(with_duration(b"not a recording", 1.0).is_err());
}

#[test]
fn the_needle_images_hold_the_quadrants() {
    use image::{AnimationDecoder as _, codecs::gif::GifDecoder, codecs::png::PngDecoder};
    use std::io::Cursor;

    let gif = GifDecoder::new(Cursor::new(needle_gif())).expect("a GIF");
    let png = PngDecoder::new(Cursor::new(needle_apng())).expect("a PNG");
    assert!(png.is_apng().expect("readable"));
    let animations = [
        gif.into_frames().collect_frames().expect("GIF frames"),
        png.apng()
            .expect("an APNG")
            .into_frames()
            .collect_frames()
            .expect("APNG frames"),
    ];
    for frames in animations {
        assert_eq!(frames.len(), 2);
        for frame in &frames {
            let picture = frame.buffer();
            let at = |x: u32, y: u32| picture.get_pixel(x, y).0;
            for ((x, y), [red, green, blue]) in [(100, 90), (500, 90), (100, 270), (500, 270)]
                .into_iter()
                .zip(QUADRANTS)
            {
                assert_eq!(at(x, y), [red, green, blue, 255]);
            }
        }
        assert_ne!(frames[0].buffer(), frames[1].buffer(), "an animation");
    }
}

#[test]
fn the_end_of_a_renderer_is_read_from_its_last_run() {
    const START: &str = "INFO assignment received slot=0\nINFO engine started engine=\"Cef\"\n";
    const CLOSED: &str = "INFO the CEF browser closed elapsed_ms=40\n";
    const GAVE_UP: &str = "WARN the CEF browser did not close in time, CEF shuts down anyway\n";
    const LAST: &str = "INFO the renderer stopped\n";
    const RESTARTED: &str = "WARN the web content process of the page ended, the page is loaded again\n";
    let good = [START, CLOSED, LAST].concat();
    assert_eq!(end_problem(&good), None);
    for bad in [
        [START, GAVE_UP, LAST].concat(),
        [START, CLOSED].concat(),
        [&good, START].concat(),
        String::new(),
    ] {
        assert!(end_problem(&bad).is_some(), "{bad}");
    }
    let mpv = START.replace("Cef", "Mpv") + LAST;
    assert_eq!(end_problem(&mpv), None, "another engine has no such browser");
    // A page that crashed and was loaded again plays on: the pictures after it look right.
    let webkit = START.replace("Cef", "WebKit");
    assert_eq!(end_problem(&[&webkit, LAST].concat()), None);
    assert_eq!(
        end_problem(&[&webkit, RESTARTED, LAST].concat()),
        Some("the web content process of the page ended and was started again")
    );
    assert_eq!(
        last_run(&[&good, mpv.as_str()].concat()),
        mpv.trim_start_matches("INFO ")
    );

    let log = "INFO a renderer ended slot=0 class=Crashed(-1) decision=Restart(500ms)\n\
               INFO a renderer ended slot=0 class=Clean decision=Leave\n";
    assert_eq!(crashes(log), 1);
}

#[test]
fn change_and_one_colour_are_read_from_pictures() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("macos-engines-pictures-{}", process::id()));
    fs::create_dir_all(&folder).expect("the scratch folder can be created");
    let save = |name: &str, pixel: &dyn Fn(u32, u32) -> [u8; 3]| {
        let path = folder.join(name);
        image::RgbImage::from_fn(100, 100, |x, y| image::Rgb(pixel(x, y)))
            .save(&path)
            .expect("a picture");
        path
    };
    // A dark gradient with a bright patch, as a message of YouTube.
    let gradient = |x: u32, y: u32| [16 + (x / 4) as u8, 14, 18 + (y / 4) as u8];
    let message = save("message.png", &|x, y| {
        if x < 30 && y < 30 {
            [255, 255, 255]
        } else {
            gradient(x, y)
        }
    });
    let black = save("black.png", &|_, _| [0, 0, 0]);
    // A white button, below white that lies outside the middle of the height.
    let button = save("button.png", &|x, y| match (x, y) {
        (10..28, 40..44) | (_, 0..20) => [250, 245, 240],
        _ => gradient(x, y),
    });
    // The same message with a small part moved, and one that differs everywhere.
    let ticked = save("ticked.png", &|x, y| match (x, y) {
        (50, 50) => [255, 255, 255],
        _ if x < 30 && y < 30 => [255, 255, 255],
        _ => gradient(x, y),
    });

    let (one, other) = one_colour_and_other(&message).expect("readable");
    assert!(one >= 0.8 && other >= 0.001, "{one} {other}");
    let (one, other) = one_colour_and_other(&black).expect("readable");
    assert!(one > 0.999 && other < 0.001, "{one} {other}");
    assert_eq!(picture_change(&message, &message), Ok(0.0));
    let small = picture_change(&message, &ticked).expect("readable");
    assert!(small > 0.0 && small < 0.0005, "{small}");
    assert!(picture_change(&message, &black).expect("readable") > 0.9);
    assert_eq!(longest_white_run(&button), Ok(18));
    assert_eq!(longest_white_run(&black), Ok(0));
    fs::remove_dir_all(&folder).expect("the scratch folder can be removed");
}

#[test]
fn a_point_in_the_shadow_of_a_question_counts_as_behind_it() {
    // The question of macos-latest: it ends 16 points above the centre, and its shadow darkens the centre.
    let display = [0.0, 0.0, 1024.0, 768.0];
    let question = [382.0, 150.0, 260.0, 218.0];
    let hidden: Vec<bool> = quadrant_blocks(Some(ARRIVED))
        .iter()
        .map(|block| behind(block, display, question))
        .collect();
    assert_eq!(hidden, [false, false, false, false, true]);
    // The same question says nothing about a display beside it.
    let beside = [1024.0, 0.0, 1920.0, 1080.0];
    assert!(
        !quadrant_blocks(Some(ARRIVED))
            .iter()
            .any(|block| behind(block, beside, question))
    );
}

#[test]
fn the_parts_of_a_video_span_follow_the_union_and_the_stretch() {
    let union = [0.0, 0.0, 3840.0, 1080.0];
    for stretch in [Stretch::Fill, Stretch::UniformToFill] {
        let left = tone_span_blocks([0.0, 0.0, 1920.0, 1080.0], union, stretch);
        let right = tone_span_blocks([1920.0, 0.0, 1920.0, 1080.0], union, stretch);
        assert!(left.len() >= 6 && right.len() >= 6, "{left:?} {right:?}");
        assert!(left.iter().all(|block| block.rgb == [255, 0, 0]), "{left:?}");
        assert!(right.iter().all(|block| block.rgb == [0, 0, 255]), "{right:?}");
    }
    // A display at a side of the union has points at that side, where a black bar would lie.
    let right = tone_span_blocks([1920.0, 0.0, 1920.0, 1080.0], union, Stretch::Fill);
    assert!(right.iter().any(|block| block.x > 0.95), "{right:?}");
}

#[test]
fn the_parts_of_a_span_follow_the_union() {
    let union = [0.0, 0.0, 3840.0, 1080.0];
    let left = span_blocks([0.0, 0.0, 1920.0, 1080.0], union);
    let right = span_blocks([1920.0, 0.0, 1920.0, 1080.0], union);
    assert!(left.len() >= 6 && right.len() >= 6, "{left:?} {right:?}");
    // The top left corner of the left display shows the top left quadrant, that of the right one the top right.
    assert_eq!(left[0].rgb, QUADRANTS[0]);
    assert_eq!(right[0].rgb, QUADRANTS[1]);
    assert!(left.iter().chain(&right).any(|block| block.rgb == ARRIVED));
}

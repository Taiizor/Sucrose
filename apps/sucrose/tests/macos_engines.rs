//! Every engine of Round C end to end on a macOS runner, CEF first (06-37): the real service and its renderers play theme
//! types on the runner's desktop, and each proof is a picture whose flat colours are checked and a page state that must
//! have arrived. Later plans add their engines as [`Engine`] values and tests; the helpers here and in `common/macos.rs`
//! do not know which engine plays.
//!
//! The tests play real wallpapers, so they are ignored, and rust.yml runs them on the macOS legs in "macOS engine tests
//! (Round C)": `cargo test --workspace --test macos_engines -- --ignored --test-threads=1 --nocapture --skip the_app_`.
//! The ones that need the installed `Sucrose.app` are named `the_app_…` and run by exact name in the app step. They need
//! the engines beside the program (`cargo xtask fetch-engines`), the tone fixture and the `macos_fixture` example, which
//! `cargo test --workspace --no-run` builds. `SUCROSE_TEST_VIRTUAL_DISPLAY` is 1 on the images that make a second display,
//! `SUCROSE_ENGINE_TESTS=short` leaves the two-display variants out, and `SUCROSE_DESKTOP_EVIDENCE` is the folder of the
//! pictures. The test process reads these, the app never does.
//!
//! The CI step counts the tests by name, so every test ends with one of three lines: `macos engines: <test> passed`,
//! `… not tested on this leg (short set)` or, for a YouTube test only, `… real Mac only: youtube error <n>`.

#![cfg(target_os = "macos")]
// What they saw is printed for the CI log (`--nocapture`).
#![allow(clippy::print_stdout)]

mod common;

use std::{
    env, fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process,
    sync::{Once, OnceLock},
    thread,
    time::{Duration, Instant},
};

use common::{
    PortalClient, TestService, copy_web_fixture, engine_ready, field_number, kill_process,
    macos::{
        ARRIVED, AppUnderTest, Block, Fixture, FixtureDisplay, LogsOnFailure, QUADRANTS, WRONG, WebServer,
        blocks_problem, connected_renderer, crashes, end_problem, evidence_dir, free_developer_port, helpers_of,
        last_run, needle_apng, needle_gif, needle_page, needle_theme, page_value, pid_of, process_table, program_name,
        quadrant_blocks, run_tool, screenshot_problem, send_signal, stop_service, virtual_displays, wait_seen,
        webm_fixture, with_duration, write_needle_gif_theme, write_needle_video_theme, write_needle_web_theme,
        wrong_blocks,
    },
    process_alive, renderer_logs_by_slot, rules_resume_except, service_log, tone_video_file, use_theme,
    wait_for_engines, write_video_theme,
};
use serde_json::{Value, json};
use sucrose_core::settings::EngineType;
use sucrose_ipc::portal::{EngineReportView, EngineState, PortalEvent, PortalRequest, UseOutcome, UseRefusal};
use sucrose_platform::macos::{WindowEntry, surface_level, window_server_windows};

/// An engine as the settings name it and as its renderer logs it.
struct Engine {
    setting: &'static str,
    log_name: &'static str,
}

const CEF: Engine = Engine {
    setting: "CefSharpLive",
    log_name: "Cef",
};

/// The program of CEF's helper app.
const CEF_HELPER: &str = "Sucrose Helper";

/// The programs that show macOS's questions: the keychain's, an authorization's and, among others, the one about the
/// devices of the local network.
const QUESTION_OWNERS: [&str; 3] = ["SecurityAgent", "CoreAuthUI", "UserNotificationCenter"];

const LOG_FILTER: &str = "info,sucrose=debug,sucrose_engine_cef=debug";

/// How long a new renderer may take to start its engine and load its page. Wide: the first CEF start of a runner reads a
/// 300 MB framework.
const PLAY_LIMIT: u64 = 90;
/// How long a page may take to reach a state the test waits for.
const PAGE_LIMIT: u64 = 60;
/// How long a picture may take to show.
const PICTURE_LIMIT: u64 = 30;
/// How long the helpers of a killed renderer may take to end.
const HELPER_END_LIMIT: u64 = 10;
/// How long the displays have to stay as they are to count as at rest: on a runner the main one takes another size about
/// 3 s after a virtual one came or went.
const DISPLAY_REST: Duration = Duration::from_secs(5);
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

/// The displays, the main one first: `screencapture -D` counts it as 1.
fn ordered(fixture: &mut Fixture) -> Vec<FixtureDisplay> {
    let mut displays = fixture.displays();
    displays.sort_by_key(|display| display.bounds[0] != 0.0 || display.bounds[1] != 0.0);
    displays
}

fn main_display(fixture: &mut Fixture) -> FixtureDisplay {
    ordered(fixture)[0]
}

/// Waits until there are `count` displays and they are at rest.
fn displays_rest(fixture: &mut Fixture, count: usize) -> Result<Vec<FixtureDisplay>, String> {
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
fn add_display(fixture: &mut Fixture, scale: u32) -> u32 {
    let count = fixture.displays().len() + 1;
    let added = fixture.add_display(1920, 1080, scale);
    let displays = displays_rest(fixture, count).unwrap_or_else(|problem| panic!("{problem}"));
    println!("macos engines: displays with CGDisplay{added}: {displays:?}");
    added
}

/// Takes the added display away and waits until the displays are at rest again, so that the next test finds them so.
fn remove_display(fixture: &mut Fixture) {
    let count = fixture.displays().len().saturating_sub(1);
    fixture.expect("display remove", "display removed");
    if let Err(problem) = displays_rest(fixture, count) {
        println!("macos engines: after the display was removed: {problem}");
    }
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
}

impl Stage {
    /// A service on `macos-engines-<name>` whose every type plays with `engine`, with the sections of `extra` over that.
    fn start(name: &str, engine: &Engine, extra: &Value) -> Self {
        Self::launch(Path::new(env!("CARGO_BIN_EXE_sucrose")), name, engine, extra)
    }

    /// [`Stage::start`] with another program, a copy a test changed.
    fn launch(program: &Path, name: &str, engine: &Engine, extra: &Value) -> Self {
        earlier_questions();
        side_bundle_facts();
        let name = format!("macos-engines-{name}");
        let port = free_developer_port();
        let setting = engine.setting;
        let mut settings = json!({
            "Engine": {
                "Web": setting,
                "Url": setting,
                "Video": setting,
                "Gif": setting,
                "YouTube": setting,
                "DeveloperPort": port,
            },
            "Backgroundog": rules_resume_except(&[]),
        });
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
        let service = TestService::start_program(program, &name, &settings, LOG_FILTER);
        let (portal, _) = PortalClient::hello(&service, None);
        let report = wait_for_engines(&portal);
        Self {
            portal,
            service,
            logs,
            report,
            port,
            killed: 0,
        }
    }

    fn library(&self) -> PathBuf {
        self.service.dir.join("Library")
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

    /// Waits until `count` renderers started `engine` and loaded their page.
    fn playing(&self, count: usize, engine: &Engine) -> Vec<Renderer> {
        let started = format!("engine=\"{}\"", engine.log_name);
        let renderers = wait_until(
            &format!("a page of {} on {count} renderer(s)", engine.log_name),
            PLAY_LIMIT,
            || {
                let playing: Vec<Renderer> = self
                    .renderers()
                    .into_iter()
                    .filter(|renderer| {
                        let log = self.slot_log(renderer.slot);
                        let run = last_run(&log);
                        run.lines()
                            .any(|line| line.contains("engine started") && line.contains(&started))
                            && run.contains("page loaded")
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

/// Waits until `display` (number `number` of `screencapture`) shows `blocks` on the wallpaper of `renderer`, and keeps
/// the picture in `path`. The screenshot is what a person sees. A runner may show a question of macOS over the wallpaper:
/// when every point with another colour lies behind one or in its shadow, the window server's copy of the wallpaper window
/// counts instead, and that is said. `fixture` tells the size the display has by then.
fn shows(fixture: &mut Fixture, renderer: u32, display: &FixtureDisplay, number: u32, blocks: &[Block], path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(PICTURE_LIMIT);
    let wrong = loop {
        let wrong = match screenshot_problem("macos engines", number, path) {
            Some(problem) => Err(problem),
            None => wrong_blocks(path, display, blocks),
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
    let copy_problem = match surface_of(renderer, display) {
        Some(window) => {
            let _ = fs::remove_file(&copy);
            let (taken, said) = run_tool(
                "/usr/sbin/screencapture",
                &["-x", "-o", &format!("-l{}", window.number), &copy.to_string_lossy()],
            );
            println!("macos engines: copy of window {}: taken={taken} {said}", window.number);
            blocks_problem(&copy, display, blocks)
        }
        None => Some(format!(
            "no surface window of renderer {renderer} on CGDisplay{}: {:?}",
            display.id,
            window_server_windows(renderer)
        )),
    };
    match copy_problem {
        None if asked => println!(
            "macos engines: a question of macOS covers the wallpaper; the window server's own copy of it shows the picture"
        ),
        copy_problem => panic!("the screen: {wrong:?}; the wallpaper window: {copy_problem:?}"),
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

/// Prints the mean memory and processor use of `pids` over 30 s.
fn measure(pids: &[u32]) {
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
        "macos engines measurement cef rss {memory:.0} MB cpu {cpu:.1} % ({} processes, mean of 30 s)",
        pids.len()
    );
}

fn cef_state(report: &EngineReportView) -> Option<&EngineState> {
    report
        .engines
        .iter()
        .find(|entry| entry.engine == EngineType::CefSharpLive)
        .map(|entry| &entry.state)
}

#[test]
#[ignore = "plays a Web theme with CEF on the runner's desktop; rust.yml runs it on the macOS legs"]
fn cef_is_reported_ready_and_plays_a_web_theme() {
    const NAME: &str = "cef_is_reported_ready_and_plays_a_web_theme";
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let mut stage = Stage::start("web", &CEF, &json!({}));
    println!("macos engines: CEF is reported {:?}", cef_state(&stage.report));
    assert!(
        engine_ready(&stage.report, EngineType::CefSharpLive),
        "{:?}",
        stage.report
    );
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderer = stage.playing(1, &CEF)[0];
    page_until(stage.port_of(renderer.slot), "needle.property && needle.loop");
    let folder = shot_folder(&stage.service.dir);
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join("cef-web.png"),
    );
    let mut processes = helpers_of(&mut fixture, renderer.pid, &[CEF_HELPER]);
    assert!(!processes.is_empty(), "no helper of CEF: {:?}", process_table());
    processes.push(renderer.pid);
    measure(&processes);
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

    // Url: a page the test serves on the loopback interface.
    let server = WebServer::start();
    let script = format!(
        "document.getElementById('c').style.background='rgb({},{},{})';\
         fetch('/post/url-shown?width='+innerWidth,{{method:'POST'}});",
        ARRIVED[0], ARRIVED[1], ARRIVED[2]
    );
    server.put("/url", "text/html", needle_page("needle url", &script).into_bytes());
    let mut stage = Stage::start("url", &CEF, &json!({}));
    needle_theme(&stage.library(), "needle-url", 1, &server.url("/url"));
    stage.apply("needle-url");
    let renderer = stage.playing(1, &CEF)[0];
    let (query, _) = wait_until("the page's word that it is shown", PAGE_LIMIT, || {
        server.posted("url-shown").ok_or_else(|| stage.slot_log(renderer.slot))
    });
    println!("macos engines: {NAME}: the Url page said {query}");
    shows(
        &mut fixture,
        renderer.pid,
        &display,
        1,
        &quadrant_blocks(Some(ARRIVED)),
        &folder.join("cef-url.png"),
    );
    println!("macos engines: {NAME}: the Url theme shows");
    stage.stop();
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

#[test]
#[ignore = "plays two CEF wallpapers on two displays, one of them virtual; rust.yml runs it on the macOS legs"]
fn cef_runs_on_two_displays_with_one_persistent_profile() {
    const NAME: &str = "cef_runs_on_two_displays_with_one_persistent_profile";
    if !full_set(NAME) {
        return;
    }
    let mut fixture = Fixture::start();
    add_display(&mut fixture, 1);
    let mut stage = Stage::start("profiles", &CEF, &json!({}));
    write_needle_web_theme(&stage.library(), "needle-web");
    stage.apply("needle-web");
    let renderers = stage.playing(2, &CEF);
    let displays = ordered(&mut fixture);
    let folder = shot_folder(&stage.service.dir);
    for (number, display) in (1..).zip(&displays) {
        let monitor = format!("CGDisplay{}", display.id);
        let renderer = renderers
            .iter()
            .copied()
            .find(|renderer| stage.monitor_of(renderer.slot) == monitor)
            .unwrap_or_else(|| panic!("no renderer for {monitor} among {renderers:?}"));
        page_until(stage.port_of(renderer.slot), "needle.property && needle.loop");
        shows(
            &mut fixture,
            renderer.pid,
            display,
            number,
            &quadrant_blocks(Some(ARRIVED)),
            &folder.join(format!("cef-profiles-{number}.png")),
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
    println!("macos engines: {NAME}: {profiles:#?}");
    for kind in ["kind=Persistent", "kind=Ephemeral"] {
        assert_eq!(
            profiles.iter().filter(|line| line.contains(kind)).count(),
            1,
            "one renderer with {kind}: {profiles:?}"
        );
    }
    stage.stop();
    remove_display(&mut fixture);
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

/// A page that asks for the screen, the microphone and the camera when `askAll()` is called, says what each answer was
/// and turns its centre [`ARRIVED`] only when all three were refused. The screen comes first: it needs the gesture of the
/// call, which is over after a few seconds.
fn asking_page() -> String {
    let script = r#"
async function askAll() {
  const media = navigator.mediaDevices;
  const asks = {
    screen: () => media.getDisplayMedia({ video: true }),
    microphone: () => media.getUserMedia({ audio: true }),
    camera: () => media.getUserMedia({ video: true }),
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
#[ignore = "plays a Web theme that asks for the microphone, camera and screen; rust.yml runs it on the macOS legs"]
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
    for name in ["microphone", "camera", "screen"] {
        let answer = answers[name].as_str().unwrap_or("no answer");
        assert!(
            answer != "granted" && !answer.contains("no answer"),
            "{name} was not refused: {answer}"
        );
    }
    // A runner has no microphone and no camera, which Chromium answers without asking anybody ("NotFoundError"). A screen
    // it has, so that answer and the line of the log prove that Sucrose's handler refuses.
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

/// A copy of the program folder below the test's scratch folder, removed on drop.
struct ProgramCopy(PathBuf);

impl ProgramCopy {
    /// Copies the built program with the libmpv and CEF folders beside it, cloning the files where the disk can.
    fn new() -> Self {
        let built = Path::new(env!("CARGO_BIN_EXE_sucrose"));
        let folder =
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("macos-engines-damaged-program-{}", process::id()));
        fs::create_dir_all(&folder).expect("the scratch folder can be created");
        let copy = Self(folder);
        for name in ["sucrose", "mpv", "cef"] {
            let from = built.with_file_name(name);
            let (copied, said) = run_tool("/bin/cp", &["-Rc", &from.to_string_lossy(), &copy.0.to_string_lossy()]);
            assert!(copied, "cannot copy {}: {said}", from.display());
        }
        copy
    }
}

impl Drop for ProgramCopy {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            println!("macos engines: cannot remove {}: {error}", self.0.display());
        }
    }
}

/// With a damaged CEF in `program`'s folder: the report says it is not usable, a Web theme is refused with a reason or
/// plays with another engine, a Video theme set to CEF plays with mpv, and the service goes on.
fn damaged(program: &Path, name: &str, tone: &Path) {
    let mut stage = Stage::launch(program, name, &CEF, &json!({}));
    let state = cef_state(&stage.report).cloned();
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
    let copy = ProgramCopy::new();
    let program = copy.0.join("sucrose");
    let frameworks = copy
        .0
        .join("cef")
        .join("Sucrose CEF.app")
        .join("Contents")
        .join("Frameworks");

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
    app.open();
    app.wait_service();
    // The service opens the Portal a moment after it looked for the engines. Without the wait for its window this test
    // would end none, and the Portal would then answer in its place or lie over the wallpaper.
    app.portal_window(45);
    app.end_portal();
    app.wait_service_log("engines detected", PAGE_LIMIT)
        .unwrap_or_else(|problem| panic!("{problem}"));
    let events = app.session(
        "use the needle theme",
        Some(PortalRequest::Use {
            folder: "needle-web".to_owned(),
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
    assert_eq!(
        last_run(&[&good, mpv.as_str()].concat()),
        mpv.trim_start_matches("INFO ")
    );

    let log = "INFO a renderer ended slot=0 class=Crashed(-1) decision=Restart(500ms)\n\
               INFO a renderer ended slot=0 class=Clean decision=Leave\n";
    assert_eq!(crashes(log), 1);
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

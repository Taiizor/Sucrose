//! The desktop behaviour of Round B (06-13, 06-14) on a macOS runner, end to end: the real service plays the tone video
//! while displays come and go, one picture spans two of them, another application covers one, the screen is locked, the
//! screen saver starts and the service is killed. `macos_fixture` of `sucrose-platform` makes the second (virtual) display and the fullscreen windows and
//! posts the lock notifications.
//!
//! `the_screen_saver_pauses_the_wallpaper` leaves a runner's session locked, so rust.yml runs it alone and last.
//!
//! The tests play real wallpapers, so they are ignored, and rust.yml runs them on the macOS legs:
//! `cargo test --workspace --test macos_desktop -- --ignored --test-threads=1 --nocapture`. They need what the tracer
//! needs (libmpv beside the service, the tone fixture) and the fixture example, which `cargo test --workspace --no-run`
//! builds. `SUCROSE_TEST_VIRTUAL_DISPLAY`, `SUCROSE_TEST_VIRTUAL_DISPLAY_2X` and `SUCROSE_TEST_SCREEN_SAVER` set to 1
//! ask for the tests an image can run, and `SUCROSE_DESKTOP_EVIDENCE` (an absolute path) for screenshots.
//!
//! Every test starts its own service on a scratch folder whose name begins with `macos-desktop-`, so that rust.yml finds
//! the logs under `target/tmp/portal/`. A test that cannot run on an image says why instead of passing.

#![cfg(target_os = "macos")]
// What they saw is printed for the CI log (`--nocapture`).
#![allow(clippy::print_stdout)]

mod common;

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use common::{
    PortalClient, TestService, field_number, kill_process,
    macos::{
        Fixture, FixtureDisplay, LogsOnFailure, WAIT_SECONDS, evidence_dir, pid_of, run_tool, screenshot_problem,
        virtual_displays,
    },
    process_alive,
    readings::native_fullscreen_sticks,
    renderer_logs_by_slot, rules_resume_except, service_log, tone_video_file, use_theme, wait_until_gone,
    write_video_theme,
};
use serde_json::{Value, json};
use sucrose_core::settings::{FullScreenAction, RuleCondition};
use sucrose_engine_mpv::loader::LIBRARY_NAMES;
use sucrose_ipc::portal::{PortalRequest, SettingChange, UseOutcome};
use sucrose_platform::macos::{WindowEntry, surface_level, window_server_windows};

/// The Video theme written into every scratch library.
const THEME: &str = "desktop-video";

/// The line each renderer writes once it draws the video.
const FIRST_FRAME: &str = "mpv rendered first frame";

/// How long a new display may take to get its renderer and surface, and how long one that goes may take to lose them.
const DISPLAY_LIMIT: u64 = 15;

/// How long a rule may take to act after its cause began or ended.
const RULE_LIMIT: u64 = 15;

/// How long a renderer may take to end after its service stopped or was killed.
const END_LIMIT: f64 = 10.0;

/// Waits until `read` answers, up to `seconds`; the panic says what was seen last.
fn wait_until<T>(what: &str, seconds: u64, mut read: impl FnMut() -> Result<T, String>) -> T {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match read() {
            Ok(found) => return found,
            Err(seen) => assert!(
                Instant::now() < deadline,
                "no {what} within {seconds} s; last seen: {seen}"
            ),
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// The lines of `text` that hold every one of `needles`.
fn lines_with<'a>(text: &'a str, needles: &[&str]) -> Vec<&'a str> {
    text.lines()
        .filter(|line| needles.iter().all(|needle| line.contains(needle)))
        .collect()
}

/// A connected renderer: its process id and its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Renderer {
    pid: u32,
    slot: u32,
}

/// A service that plays the tone video on the runner's desktop. The fields drop in this order: the Portal connection,
/// the service (which kills it), then the logs, which are printed when the test failed.
struct Desktop {
    portal: PortalClient,
    service: TestService,
    logs: LogsOnFailure,
}

impl Desktop {
    /// Starts a service on `macos-desktop-<name>` with `overrides` and has it use a Video theme of the tone video.
    fn start(name: &str, overrides: &Value) -> Self {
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
        let name = format!("macos-desktop-{name}");
        let logs = LogsOnFailure {
            folder: PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
                .join("portal")
                .join(&name)
                .join("Log"),
            who: "macos desktop",
        };
        let service = TestService::start_logging(&name, overrides, "info,sucrose=debug");
        write_video_theme(&service, THEME, &tone);
        let (mut portal, _) = PortalClient::hello(&service, None);
        assert_eq!(use_theme(&mut portal, THEME), UseOutcome::Applied);
        Self { portal, service, logs }
    }

    fn log(&self) -> String {
        service_log(&self.service)
    }

    fn slot_log(&self, slot: u32) -> String {
        renderer_logs_by_slot(&self.service).remove(&slot).unwrap_or_default()
    }

    /// Every renderer that connected, in the order they did.
    fn connected(&self) -> Vec<Renderer> {
        lines_with(&self.log(), &["renderer connected"])
            .into_iter()
            .filter_map(|line| {
                Some(Renderer {
                    pid: pid_of(line)?,
                    slot: field_number(line, "slot")? as u32,
                })
            })
            .collect()
    }

    /// Waits until `count` renderers have connected and each drew a first frame.
    fn playing(&self, count: usize) -> Vec<Renderer> {
        let what = format!("first frame of {count} renderer(s)");
        let renderers = wait_until(&what, WAIT_SECONDS, || {
            let renderers = self.connected();
            let drawing = renderers
                .iter()
                .filter(|renderer| self.slot_log(renderer.slot).contains(FIRST_FRAME))
                .count();
            if drawing >= count {
                Ok(renderers)
            } else {
                Err(format!("{drawing} of {renderers:?} drew; service log: {}", self.log()))
            }
        });
        for renderer in &renderers {
            let log = self.slot_log(renderer.slot);
            for line in lines_with(&log, &["desktop surface attached"])
                .into_iter()
                .chain(lines_with(&log, &[FIRST_FRAME]))
            {
                println!("macos desktop: slot {}: {line}", renderer.slot);
            }
        }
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

    /// Waits until the renderer has a window on screen at the desktop surface's level with the bounds of its own
    /// display as they are at that moment.
    fn wait_surface(&self, renderer: Renderer, fixture: &mut Fixture, seconds: u64) {
        let monitor = self.monitor_of(renderer.slot);
        let what = format!("surface of renderer {} over {monitor}", renderer.pid);
        let (window, display) = wait_until(&what, seconds, || {
            let displays = fixture.displays();
            let display = displays
                .iter()
                .copied()
                .find(|display| format!("CGDisplay{}", display.id) == monitor)
                .ok_or_else(|| format!("no display {monitor} among {displays:?}"))?;
            let windows = window_server_windows(renderer.pid);
            surface_among(&windows, display)
                .map(|window| (window, display))
                .ok_or_else(|| format!("display {display:?}, windows {windows:?}"))
        });
        println!(
            "macos desktop: renderer {} on {monitor}: window {:?}, display {:?}",
            renderer.pid, window.bounds, display.bounds
        );
    }

    /// The service log lines `what` (`rule active`, `rule recovered`) of `condition`.
    fn rule_lines(&self, condition: RuleCondition, what: &str) -> Vec<String> {
        let wanted = format!("condition={condition:?}");
        lines_with(&self.log(), &[what, &wanted])
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// Waits for a `what` line (`rule active`, `rule recovered`) of `condition` after the `before` there were, and
    /// returns it.
    fn wait_rule(&self, what: &str, condition: RuleCondition, before: usize) -> String {
        let started = Instant::now();
        let line = wait_until(&format!("'{what}' for {condition:?}"), RULE_LIMIT, || {
            self.rule_lines(condition, what)
                .get(before)
                .cloned()
                .ok_or_else(|| format!("service log: {}", self.log()))
        });
        println!("macos desktop: after {:.1} s: {line}", started.elapsed().as_secs_f64());
        line
    }

    /// How often the renderer of `slot` logged that its pause state became `paused`.
    fn pauses(&self, slot: u32, paused: bool) -> usize {
        let wanted = format!("paused={paused}");
        lines_with(&self.slot_log(slot), &["pause changed", &wanted]).len()
    }

    fn wait_pause(&self, slot: u32, paused: bool, before: usize) {
        wait_until(
            &format!("pause changed paused={paused} of slot {slot}"),
            RULE_LIMIT,
            || {
                (self.pauses(slot, paused) > before)
                    .then_some(())
                    .ok_or_else(|| self.slot_log(slot))
            },
        );
    }

    /// Fails when a renderer ended although the test stopped none.
    fn no_renderer_ended(&self) {
        let log = self.log();
        assert!(!log.contains("a renderer ended"), "a renderer ended: {log}");
    }

    /// Stops the service and requires every renderer it started to end.
    fn stop(self) {
        let Self {
            logs: _logs,
            portal,
            service,
        } = self;
        let renderers = spawned(&service_log(&service));
        drop(portal);
        drop(service);
        all_end(&renderers);
    }
}

/// The process id of every renderer the service started.
fn spawned(log: &str) -> Vec<u32> {
    lines_with(log, &["renderer spawned"])
        .into_iter()
        .filter_map(pid_of)
        .collect()
}

/// Waits until every process of `renderers` is gone; one that is not after [`END_LIMIT`] is ended and fails the test. One
/// that takes long shows what it does first: after 8 s it ends itself (`end_at_the_latest` of the renderer), and what
/// kept it would not be known.
fn all_end(renderers: &[u32]) {
    let mut left = Vec::new();
    for &renderer in renderers {
        if wait_until_gone(renderer, 4.0).is_none() {
            let (_, calls) = run_tool("/usr/bin/sample", &[&renderer.to_string(), "1", "-mayDie"]);
            println!("macos desktop: renderer {renderer} still runs 4 s after the service stopped:");
            for line in calls
                .lines()
                .skip_while(|line| !line.starts_with("Call graph"))
                .take(400)
            {
                println!("  {line}");
            }
        }
        if wait_until_gone(renderer, END_LIMIT).is_none() {
            if process_alive(renderer) {
                kill_process(renderer);
            }
            left.push(renderer);
        }
    }
    assert!(
        left.is_empty(),
        "renderers {left:?} still ran {END_LIMIT} s after the service stopped"
    );
}

/// The on-screen window at the desktop surface's level that has the bounds of `display`.
fn surface_among(windows: &[WindowEntry], display: FixtureDisplay) -> Option<WindowEntry> {
    windows.iter().copied().find(|window| {
        window.onscreen
            && window.layer == surface_level()
            && window
                .bounds
                .iter()
                .zip(display.bounds)
                .all(|(got, want)| (got - want).abs() <= 1.0)
    })
}

fn passed(test: &str) {
    println!("macos desktop: {test} passed");
}

fn not_tested(test: &str, why: &str) {
    println!("macos desktop: {test}: not tested, {why}");
}

/// Whether the variable `name` is 1: rust.yml sets it from what the image can do (06-PROBE.md).
fn asked(name: &str) -> bool {
    env::var_os(name).is_some_and(|value| value == "1")
}

/// Every rule at Resume: nothing the runner does pauses or closes the wallpaper.
fn no_rules() -> Value {
    json!({ "Backgroundog": rules_resume_except(&[]) })
}

#[test]
#[ignore = "plays wallpapers on the runner's desktop and a virtual display; rust.yml runs it on the macOS legs"]
fn a_second_display_gets_its_own_renderer_and_loses_it() {
    const NAME: &str = "a_second_display_gets_its_own_renderer_and_loses_it";
    if !virtual_displays() {
        not_tested(
            NAME,
            "no virtual display on this image (SUCROSE_TEST_VIRTUAL_DISPLAY is not 1)",
        );
        return;
    }
    let evidence = evidence_dir();
    let mut fixture = Fixture::start();

    // Duplicate: every display gets a renderer of its own with the same video (D-27).
    let desktop = Desktop::start("two-displays", &no_rules());
    let first = desktop.playing(1)[0];
    desktop.wait_surface(first, &mut fixture, DISPLAY_LIMIT);
    fixture.add_display(1920, 1080, 1);
    let added = Instant::now();
    let second = wait_until("second renderer with its surface", DISPLAY_LIMIT, || {
        desktop
            .connected()
            .into_iter()
            .find(|renderer| {
                renderer.slot != first.slot && desktop.slot_log(renderer.slot).contains("desktop surface attached")
            })
            .ok_or_else(|| format!("service log: {}", desktop.log()))
    });
    desktop.wait_surface(
        second,
        &mut fixture,
        DISPLAY_LIMIT.saturating_sub(added.elapsed().as_secs()),
    );
    println!(
        "macos desktop: the second display had its renderer and surface {:.1} s after it was added",
        added.elapsed().as_secs_f64()
    );
    desktop.playing(2);
    // The new display can change the size of the main one, so the first surface is compared with its display now.
    desktop.wait_surface(first, &mut fixture, DISPLAY_LIMIT);
    assert!(process_alive(first.pid), "the first renderer ended: {}", desktop.log());
    let mut pictures = Vec::new();
    if let Some(folder) = &evidence {
        thread::sleep(Duration::from_secs(2));
        pictures.extend(screenshot_problem(
            "macos desktop",
            1,
            &folder.join("two-displays-1.png"),
        ));
        pictures.extend(screenshot_problem(
            "macos desktop",
            2,
            &folder.join("two-displays-2.png"),
        ));
    }

    fixture.expect("display remove", "display removed");
    let gone = wait_until_gone(second.pid, DISPLAY_LIMIT as f64)
        .unwrap_or_else(|| panic!("the second renderer still runs: {}", desktop.log()));
    println!(
        "macos desktop: the second renderer ended {:.1} s after its display went",
        gone.as_secs_f64()
    );
    assert!(process_alive(first.pid), "the first renderer ended: {}", desktop.log());
    assert_eq!(desktop.connected(), [first, second], "no renderer was started again");
    desktop.wait_surface(first, &mut fixture, DISPLAY_LIMIT);
    desktop.stop();

    // Per display with an assignment for the main display only: the new display gets no renderer.
    let desktop = Desktop::start(
        "per-display",
        &json!({
            "Backgroundog": rules_resume_except(&[]),
            "Engine": { "DisplayScreenType": "PerDisplay", "ScreenDevice": "" },
        }),
    );
    let only = desktop.playing(1)[0];
    let assignments = desktop.service.settings_file()["Engine"]["DisplayAssignments"].clone();
    assert_eq!(assignments.as_array().map(Vec::len), Some(1), "{assignments}");
    let applied = lines_with(&desktop.log(), &["placement applied"]).len();
    fixture.add_display(1920, 1080, 1);
    wait_until("placement after the display change", DISPLAY_LIMIT, || {
        (lines_with(&desktop.log(), &["placement applied"]).len() > applied)
            .then_some(())
            .ok_or_else(|| desktop.log())
    });
    thread::sleep(Duration::from_secs(3));
    assert_eq!(desktop.connected(), [only], "one renderer: {}", desktop.log());
    desktop.wait_surface(only, &mut fixture, DISPLAY_LIMIT);
    fixture.expect("display remove", "display removed");
    assert!(process_alive(only.pid), "the renderer ended: {}", desktop.log());
    desktop.no_renderer_ended();
    desktop.stop();
    println!("macos desktop: per display, one renderer for the one assigned display");

    assert!(pictures.is_empty(), "{pictures:#?}");
    passed(NAME);
}

#[test]
#[ignore = "plays wallpapers on the runner's desktop and a virtual Retina display; rust.yml runs it on the macOS legs"]
fn a_retina_display_gets_a_surface_at_its_backing_scale() {
    const NAME: &str = "a_retina_display_gets_a_surface_at_its_backing_scale";
    if !asked("SUCROSE_TEST_VIRTUAL_DISPLAY_2X") {
        not_tested(
            NAME,
            "no virtual 2x display on this image (SUCROSE_TEST_VIRTUAL_DISPLAY_2X is not 1)",
        );
        return;
    }
    let mut fixture = Fixture::start();
    let desktop = Desktop::start("retina", &no_rules());
    let first = desktop.playing(1)[0];
    let id = fixture.add_display(1920, 1080, 2);
    let second = *desktop
        .playing(2)
        .iter()
        .find(|renderer| renderer.slot != first.slot)
        .expect("a renderer in another slot");
    assert_eq!(desktop.monitor_of(second.slot), format!("CGDisplay{id}"));
    desktop.wait_surface(second, &mut fixture, DISPLAY_LIMIT);
    let display = fixture
        .displays()
        .into_iter()
        .find(|display| display.id == id)
        .expect("the added display is listed");
    let log = desktop.slot_log(second.slot);
    let attached = lines_with(&log, &["desktop surface attached"]);
    let line = attached.last().expect("the attach line");
    assert_eq!(field_number(line, "scale"), Some(2.0), "{line}");
    let frames = lines_with(&log, &[FIRST_FRAME]);
    let line = frames.last().expect("the first frame line");
    let [_, _, width, height] = display.bounds;
    for (name, points) in [("width", width), ("height", height)] {
        let pixels = field_number(line, name).unwrap_or_default();
        assert!(
            (pixels - 2.0 * points).abs() <= 2.0,
            "{name} {pixels} is not twice the {points} points: {line}"
        );
    }
    fixture.expect("display remove", "display removed");
    wait_until_gone(second.pid, DISPLAY_LIMIT as f64)
        .unwrap_or_else(|| panic!("the second renderer still runs: {}", desktop.log()));
    desktop.stop();
    passed(NAME);
}

#[test]
#[ignore = "plays wallpapers on the runner's desktop and kills the service; rust.yml runs it on the macOS legs"]
fn a_killed_service_leaves_no_renderer() {
    const NAME: &str = "a_killed_service_leaves_no_renderer";
    let mut fixture = virtual_displays().then(Fixture::start);
    let count = match &mut fixture {
        Some(fixture) => {
            fixture.add_display(1920, 1080, 1);
            2
        }
        None => {
            println!("macos desktop: {NAME}: one renderer only, this image has no virtual display");
            1
        }
    };
    let desktop = Desktop::start("killed", &no_rules());
    let renderers = desktop.playing(count);
    // Bound in this order, so that the logs are dropped after the service and print what it wrote last.
    let Desktop {
        logs: _logs,
        portal,
        service,
    } = desktop;

    // SIGKILL: the service says nothing to its renderers, and macOS has no job object that would end them. The end of
    // the service's connection does.
    let killed = Instant::now();
    kill_process(service.pid());
    let mut left = Vec::new();
    for renderer in &renderers {
        match wait_until_gone(renderer.pid, END_LIMIT) {
            Some(_) => println!(
                "macos desktop: renderer {} ended {:.1} s after the service was killed",
                renderer.pid,
                killed.elapsed().as_secs_f64()
            ),
            None => {
                if process_alive(renderer.pid) {
                    kill_process(renderer.pid);
                }
                left.push(renderer.pid);
            }
        }
    }
    assert!(
        left.is_empty(),
        "renderers {left:?} still ran {END_LIMIT} s after the service was killed"
    );
    drop(portal);

    // A new service on the same folder, over the socket and the lock the killed one left behind.
    let frames = |service: &TestService| {
        renderer_logs_by_slot(service)
            .values()
            .map(|log| lines_with(log, &[FIRST_FRAME]).len())
            .sum::<usize>()
    };
    let before = frames(&service);
    let service = service.restart();
    wait_until("first frame under the new service", WAIT_SECONDS, || {
        (frames(&service) >= before + count)
            .then_some(())
            .ok_or_else(|| service_log(&service))
    });
    println!("macos desktop: a new service on the same folder plays again");
    let renderers = spawned(&service_log(&service));
    drop(service);
    all_end(&renderers);
    passed(NAME);
}

/// The processor time of the process `pid` so far in seconds, from `ps` (`m:ss.cc`).
fn cpu_seconds(pid: u32) -> Option<f64> {
    let output = Command::new("ps")
        .args(["-o", "time=", "-p", &pid.to_string()])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    text.trim()
        .split(':')
        .try_fold(0.0, |total, part| Some(total * 60.0 + part.parse::<f64>().ok()?))
}

/// The processor time the service took over ten 1 s samples, in percent of one processor. Differences of the time it
/// has used, not the decaying average of `ps -o %cpu`, which would still hold what its start took.
fn service_cpu(service: &TestService) -> f64 {
    let pid = service.pid();
    let read = || cpu_seconds(pid).unwrap_or_else(|| panic!("ps does not know the service {pid}"));
    let (started, first) = (Instant::now(), read());
    let mut last = first;
    for _ in 0..10 {
        thread::sleep(Duration::from_secs(1));
        last = read();
        println!("macos desktop sample service_cpu_time_s={last:.2}");
    }
    (last - first) / started.elapsed().as_secs_f64() * 100.0
}

/// What the logs already say about the fullscreen rule, read before the window that makes it act is shown.
struct Before {
    active: usize,
    recovered: usize,
    paused: usize,
    resumed: usize,
}

impl Before {
    fn read(desktop: &Desktop, renderer: Renderer) -> Self {
        Self {
            active: desktop.rule_lines(RuleCondition::FullScreen, "rule active").len(),
            recovered: desktop.rule_lines(RuleCondition::FullScreen, "rule recovered").len(),
            paused: desktop.pauses(renderer.slot, true),
            resumed: desktop.pauses(renderer.slot, false),
        }
    }
}

/// The fullscreen rule acts on the covering window of another application shown after `before` was read, and lets go
/// when it closes: `covering` names the window in the lines.
fn covered_and_uncovered(
    desktop: &Desktop,
    fixture: &mut Fixture,
    renderer: Renderer,
    before: &Before,
    covering: &str,
) {
    const CONDITION: RuleCondition = RuleCondition::FullScreen;
    let line = desktop.wait_rule("rule active", CONDITION, before.active);
    assert!(line.contains("action=Pause"), "{covering}: {line}");
    desktop.wait_pause(renderer.slot, true, before.paused);
    fixture.expect("window close", "window closed");
    desktop.wait_rule("rule recovered", CONDITION, before.recovered);
    desktop.wait_pause(renderer.slot, false, before.resumed);
    println!("macos desktop: {covering}: paused and, after it closed, playing again");
}

#[test]
#[ignore = "plays a wallpaper on the runner's desktop and covers it with a window; rust.yml runs it on the macOS legs"]
fn a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it() {
    const NAME: &str = "a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it";
    let mut fixture = Fixture::start();
    let mut desktop = Desktop::start("fullscreen", &no_rules());
    let renderer = desktop.playing(1)[0];
    // What the service takes for a playing wallpaper, past its start.
    thread::sleep(Duration::from_secs(5));
    let idle = service_cpu(&desktop.service);
    desktop
        .portal
        .request(&PortalRequest::Change(SettingChange::PerformanceAction {
            condition: RuleCondition::FullScreen,
            action: FullScreenAction::Pause,
        }));
    thread::sleep(Duration::from_secs(3));
    let armed = service_cpu(&desktop.service);
    println!("macos desktop measurement service_cpu_idle={idle:.2} service_cpu_fullscreen_rule={armed:.2}");
    assert!(
        desktop.rule_lines(RuleCondition::FullScreen, "rule active").is_empty(),
        "nothing covers the display yet: {}",
        desktop.log()
    );

    let before = Before::read(&desktop, renderer);
    fixture.expect("window borderless 0", "window shown");
    covered_and_uncovered(
        &desktop,
        &mut fixture,
        renderer,
        &before,
        "a borderless fullscreen window",
    );

    let (_, version) = run_tool("/usr/bin/sw_vers", &["-productVersion"]);
    if native_fullscreen_sticks(env::consts::ARCH, &version) {
        println!("macos desktop: native fullscreen not reached on this image, its rule is not tested");
    } else {
        let noted = fixture.notes().len();
        let before = Before::read(&desktop, renderer);
        fixture.expect("window native", "window shown");
        // Its note is written before the answer, but it comes through another pipe.
        let entered = wait_until("the fixture's note about native fullscreen", 5, || {
            fixture.notes()[noted..]
                .iter()
                .find_map(|note| note.split("entered fullscreen: ").nth(1).map(str::to_owned))
                .ok_or_else(|| format!("{:?}", fixture.notes()))
        });
        assert_eq!(
            entered, "true",
            "macOS {version} did not take the window into native fullscreen"
        );
        covered_and_uncovered(&desktop, &mut fixture, renderer, &before, "a native fullscreen window");
    }
    desktop.no_renderer_ended();
    desktop.stop();
    passed(NAME);
}

#[test]
#[ignore = "plays wallpapers on two displays and covers one with a window; rust.yml runs it on the macOS legs"]
fn the_affected_monitor_scope_pauses_only_the_covered_display() {
    const NAME: &str = "the_affected_monitor_scope_pauses_only_the_covered_display";
    const CONDITION: RuleCondition = RuleCondition::FullScreen;
    if !virtual_displays() {
        not_tested(
            NAME,
            "no virtual display on this image (SUCROSE_TEST_VIRTUAL_DISPLAY is not 1)",
        );
        return;
    }
    let mut fixture = Fixture::start();
    let id = fixture.add_display(1920, 1080, 1);
    let desktop = Desktop::start(
        "affected-monitor",
        &json!({
            "Backgroundog": rules_resume_except(&[
                ("FullScreenPerformance", json!("Pause")),
                ("FullScreenScope", json!("AffectedMonitor")),
            ]),
        }),
    );
    let renderers = desktop.playing(2);
    let monitor = format!("CGDisplay{id}");
    let (covered, other): (Vec<Renderer>, Vec<Renderer>) = renderers
        .iter()
        .partition(|renderer| desktop.monitor_of(renderer.slot) == monitor);
    let (&[covered], &[other]) = (covered.as_slice(), other.as_slice()) else {
        panic!("one renderer for {monitor} and one for the other display: {renderers:?}");
    };
    let displays = fixture.displays();
    let index = displays
        .iter()
        .position(|display| display.id == id)
        .unwrap_or_else(|| panic!("no display {id} among {displays:?}"));

    fixture.expect(&format!("window borderless {index}"), "window shown");
    let line = desktop.wait_rule("rule active", CONDITION, 0);
    assert!(line.contains(&format!("\"{monitor}\"")), "{line}");
    let other_monitor = desktop.monitor_of(other.slot);
    assert!(!line.contains(&format!("\"{other_monitor}\"")), "{line}");
    desktop.wait_pause(covered.slot, true, 0);
    thread::sleep(Duration::from_secs(5));
    assert_eq!(
        desktop.pauses(other.slot, true),
        0,
        "the uncovered display paused: {}",
        desktop.slot_log(other.slot)
    );
    fixture.expect("window close", "window closed");
    desktop.wait_rule("rule recovered", CONDITION, 0);
    desktop.wait_pause(covered.slot, false, 0);
    assert_eq!(desktop.pauses(other.slot, true), 0, "{}", desktop.slot_log(other.slot));
    desktop.no_renderer_ended();
    desktop.stop();
    fixture.expect("display remove", "display removed");
    passed(NAME);
}

/// The bounding box of the displays' bounds, in points: what one picture over all of them covers.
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

/// Whether "Displays have separate Spaces" is off, as the preference behind it says (`spans-displays` is 1; unset, the
/// default, is separate Spaces).
fn spaces_span_displays() -> bool {
    Command::new("/usr/bin/defaults")
        .args(["read", "com.apple.spaces", "spans-displays"])
        .output()
        .is_ok_and(|output| output.stdout.trim_ascii() == b"1")
}

/// What follows `picture=` on the last attach line of `log`.
fn attached_picture(log: &str) -> String {
    let attached = lines_with(log, &["desktop surface attached"]);
    let line = attached.last().unwrap_or_else(|| panic!("no attach line: {log}"));
    line.split("picture=")
        .nth(1)
        .unwrap_or_else(|| panic!("the attach line names no picture: {line}"))
        .to_owned()
}

/// `view_points=` of the last attach line of `log`: x, y, width and height of the view inside its window, y upwards.
fn attached_view(log: &str) -> [f64; 4] {
    let attached = lines_with(log, &["desktop surface attached"]);
    let line = attached.last().unwrap_or_else(|| panic!("no attach line: {log}"));
    let view = line
        .split("view_points=PointRect {")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .unwrap_or_else(|| panic!("the attach line names no view: {line}"));
    ["x", "y", "w", "h"].map(|name| {
        view.split(',')
            .find_map(|part| part.trim().strip_prefix(name)?.strip_prefix(':'))
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_else(|| panic!("the attach line's view has no {name}: {line}"))
    })
}

/// The size of the tone video, whose frames are the counter frames of `media::counter_frame` in xtask.
const CLIP: [f64; 2] = [480.0, 270.0];

/// The middle row of the five blocks of the counter frames, in the video's pixels. In it a block (60 pixels wide, every
/// 80 pixels from 60 on) is white or nearly black, so without a colour, and what lies between two blocks is the coloured
/// background, in every frame.
const BLOCK_ROW: f64 = 135.0;

/// The points of `display`, from its top left corner, that show the block row when the counter video is one picture over
/// `union`, fitted as the service's default fits it (scaled until it covers the union, centred), each with whether a
/// block is there. One point every 10 pixels of the video, none of them near an edge of a block.
fn expected_blocks(display: [f64; 4], union: [f64; 4]) -> Vec<(f64, f64, bool)> {
    let scale = (union[2] / CLIP[0]).max(union[3] / CLIP[1]);
    let left = union[0] + (union[2] - CLIP[0] * scale) / 2.0;
    let top = union[1] + (union[3] - CLIP[1] * scale) / 2.0;
    let y = top + BLOCK_ROW * scale - display[1];
    (0..48_u32)
        .map(|step| f64::from(step * 10 + 5))
        .map(|video_x| {
            let block = (60.0..440.0).contains(&video_x) && (video_x - 60.0) % 80.0 < 60.0;
            (left + video_x * scale - display[0], y, block)
        })
        // Inside the display, below its menu bar and above its Dock.
        .filter(|(x, y, _)| (8.0..display[2] - 8.0).contains(x) && (60.0..display[3] - 120.0).contains(y))
        .collect()
}

/// How many points of a screenshot may differ from what the picture has there: something small may lie on the desktop.
/// A display that shows another part of the picture, or nothing, differs in more.
const STRAY_POINTS: usize = 2;

/// Why the screenshot at `path` of `display` does not show its part of the picture over `union`, or `None`. Prints what
/// it read.
fn part_problem(path: &Path, display: &FixtureDisplay, union: [f64; 4]) -> Option<String> {
    let id = display.id;
    let shot = match image::open(path) {
        Ok(shot) => shot.to_rgb8(),
        Err(error) => return Some(format!("the screenshot of CGDisplay{id} cannot be read: {error}")),
    };
    // `screencapture` writes the display's pixels, so a 2x display has two for each point.
    let per_point = f64::from(shot.width()) / display.bounds[2];
    let expected = expected_blocks(display.bounds, union);
    if !expected.iter().any(|(.., block)| *block) || !expected.iter().any(|(.., block)| !*block) {
        return Some(format!(
            "CGDisplay{id} shows no block and gap of the picture: {expected:?}"
        ));
    }
    let mut wrong = 0;
    let read: Vec<String> = expected
        .iter()
        .map(|&(x, y, block)| {
            let pixel = shot.get_pixel_checked((x * per_point) as u32, (y * per_point) as u32);
            let found = pixel.map(|pixel| {
                let [red, green, blue] = pixel.0;
                let chroma = red.max(green).max(blue) - red.min(green).min(blue);
                (chroma < 30, [red, green, blue])
            });
            let right = found.is_some_and(|(colorless, _)| colorless == block);
            wrong += usize::from(!right);
            let color = found.map(|(_, color)| color);
            let want = if block { "block" } else { "gap" };
            let mark = if right { "" } else { " WRONG" };
            format!("{x:.0},{y:.0} {want} {color:?}{mark}")
        })
        .collect();
    println!(
        "macos desktop: span picture of CGDisplay{id}: {wrong} wrong of {}: {read:?}",
        read.len()
    );
    (wrong > STRAY_POINTS).then(|| {
        format!(
            "CGDisplay{id} does not show its part of the picture, {wrong} of {} points differ",
            read.len()
        )
    })
}

/// Waits until the view of the renderer of `slot` was last placed as large as all displays together are at that moment:
/// the picture of a part, and the window itself while there is one display. It shows that a surface gained or lost its
/// picture while it ran.
fn wait_view(desktop: &Desktop, slot: u32, fixture: &mut Fixture) {
    let what = format!("view as large as all displays in slot {slot}");
    let line = wait_until(&what, DISPLAY_LIMIT, || {
        let [_, _, width, height] = union_bounds(&fixture.displays());
        let log = desktop.slot_log(slot);
        let near =
            |line: &str, name: &str, want: f64| field_number(line, name).is_some_and(|got| (got - want).abs() <= 1.0);
        lines_with(&log, &["the view of the desktop surface placed"])
            .last()
            .filter(|line| near(line, "view_width", width) && near(line, "view_height", height))
            .map(|line| (*line).to_owned())
            .ok_or_else(|| format!("displays {width} x {height}, log: {log}"))
    });
    println!("macos desktop: slot {slot}: {line}");
}

#[test]
#[ignore = "plays one picture over two displays on the runner's desktop; rust.yml runs it on the macOS legs"]
fn span_shows_one_picture_over_two_displays() {
    const NAME: &str = "span_shows_one_picture_over_two_displays";
    const CONDITION: RuleCondition = RuleCondition::FullScreen;
    if !virtual_displays() {
        not_tested(
            NAME,
            "no virtual display on this image (SUCROSE_TEST_VIRTUAL_DISPLAY is not 1)",
        );
        return;
    }
    let evidence = evidence_dir();
    let mut fixture = Fixture::start();
    let id = fixture.add_display(1920, 1080, 1);
    let desktop = Desktop::start(
        "span",
        &json!({
            "Backgroundog": rules_resume_except(&[
                ("FullScreenPerformance", json!("Pause")),
                ("FullScreenScope", json!("AffectedMonitor")),
            ]),
            "Engine": { "DisplayScreenType": "SpanAcross" },
        }),
    );
    // The service says it when a window is shown on one display only ("Displays have separate Spaces").
    let one_window = !desktop.log().contains("Span uses one renderer per monitor");
    let renderers = desktop.playing(if one_window { 1 } else { 2 });
    println!(
        "macos desktop: span mode one_window={one_window} renderers={}",
        renderers.len()
    );
    for line in lines_with(&desktop.log(), &["wallpaper placed"]) {
        println!("macos desktop: {line}");
    }
    if one_window {
        // No silent pass: one renderer is right only where the setting really is off (the hosted images have it on).
        assert!(
            spaces_span_displays(),
            "one window is taken to span, but displays have separate Spaces here: {}",
            desktop.log()
        );
        thread::sleep(Duration::from_secs(3));
        assert_eq!(desktop.connected().len(), 1, "one renderer: {}", desktop.log());
        desktop.stop();
        fixture.expect("display remove", "display removed");
        passed(NAME);
        return;
    }

    let displays = fixture.displays();
    let union = union_bounds(&displays);
    println!("macos desktop: span displays {displays:?}, union {union:?}");
    let monitor = format!("CGDisplay{id}");
    let (second, first): (Vec<Renderer>, Vec<Renderer>) = renderers
        .iter()
        .partition(|renderer| desktop.monitor_of(renderer.slot) == monitor);
    let (&[first], &[second]) = (first.as_slice(), second.as_slice()) else {
        panic!("one renderer for {monitor} and one for the other display: {renderers:?}");
    };

    // Both show the same picture, each through a window as large as its own display.
    let picture = attached_picture(&desktop.slot_log(first.slot));
    println!("macos desktop: span picture {picture}");
    assert!(picture.starts_with("Some("), "no picture: {picture}");
    assert_eq!(attached_picture(&desktop.slot_log(second.slot)), picture);
    for renderer in [first, second] {
        desktop.wait_surface(renderer, &mut fixture, DISPLAY_LIMIT);
        // The engine drew into a view as large as the union, at the backing scale of its window's display.
        let monitor = desktop.monitor_of(renderer.slot);
        let display = displays
            .iter()
            .find(|display| format!("CGDisplay{}", display.id) == monitor)
            .unwrap_or_else(|| panic!("no display {monitor} among {displays:?}"));
        let log = desktop.slot_log(renderer.slot);
        // The view is placed so that the window shows the part of the picture lying over its display: its origin is
        // measured from the window's bottom left corner, y upwards.
        let [x, y, width, height] = display.bounds;
        let wanted = [union[0] - x, (y + height) - (union[1] + union[3]), union[2], union[3]];
        let view = attached_view(&log);
        println!("macos desktop: span view of {monitor} {view:?}, wanted {wanted:?}, window {width} points wide");
        assert!(
            view.iter().zip(wanted).all(|(got, want)| (got - want).abs() <= 1.0),
            "the view of {monitor} is at {view:?}, its part of the picture is at {wanted:?}"
        );
        let frames = lines_with(&log, &[FIRST_FRAME]);
        let line = frames.last().expect("the first frame line");
        for (name, points) in [("width", union[2]), ("height", union[3])] {
            let pixels = field_number(line, name).unwrap_or_default();
            assert!(
                (pixels - display.scale * points).abs() <= 2.0,
                "{name} {pixels} of {monitor} is not {} times the union's {points} points: {line}",
                display.scale
            );
        }
    }
    let mut pictures = Vec::new();
    if let Some(folder) = &evidence {
        thread::sleep(Duration::from_secs(2));
        // `screencapture -D` counts the main display, the one at the origin, as 1.
        let mut ordered = displays.clone();
        ordered.sort_by_key(|display| display.bounds[0] != 0.0 || display.bounds[1] != 0.0);
        assert_eq!(ordered.len(), 2, "two displays: {displays:?}");
        assert_ne!(
            expected_blocks(ordered[0].bounds, union),
            expected_blocks(ordered[1].bounds, union),
            "the two parts of the picture do not differ"
        );
        for (number, display) in (1..).zip(&ordered) {
            let path = folder.join(format!("span-{number}.png"));
            let problem =
                screenshot_problem("macos desktop", number, &path).or_else(|| part_problem(&path, display, union));
            pictures.extend(problem);
        }
    } else {
        println!("macos desktop: the pictures of the two parts are not checked, no evidence folder");
    }

    // The fullscreen rule of the affected monitor acts on the part that is covered.
    let index = displays
        .iter()
        .position(|display| display.id == id)
        .unwrap_or_else(|| panic!("no display {id} among {displays:?}"));
    fixture.expect(&format!("window borderless {index}"), "window shown");
    let line = desktop.wait_rule("rule active", CONDITION, 0);
    assert!(line.contains(&format!("\"{monitor}\"")), "{line}");
    desktop.wait_pause(second.slot, true, 0);
    thread::sleep(Duration::from_secs(3));
    assert_eq!(
        desktop.pauses(first.slot, true),
        0,
        "the uncovered part paused: {}",
        desktop.slot_log(first.slot)
    );
    fixture.expect("window close", "window closed");
    desktop.wait_rule("rule recovered", CONDITION, 0);
    desktop.wait_pause(second.slot, false, 0);

    // The second display goes: the first renderer's view fills its window again, without a restart.
    fixture.expect("display remove", "display removed");
    wait_until_gone(second.pid, DISPLAY_LIMIT as f64)
        .unwrap_or_else(|| panic!("the second renderer still runs: {}", desktop.log()));
    wait_view(&desktop, first.slot, &mut fixture);
    desktop.wait_surface(first, &mut fixture, DISPLAY_LIMIT);
    assert_eq!(desktop.connected(), renderers, "no renderer was started again");

    // It comes back: the first renderer's view grows to the picture while it plays.
    let id = fixture.add_display(1920, 1080, 1);
    let third = wait_until("a renderer for the display that came back", WAIT_SECONDS, || {
        desktop
            .connected()
            .into_iter()
            .find(|renderer| {
                ![first.pid, second.pid].contains(&renderer.pid)
                    && desktop
                        .slot_log(renderer.slot)
                        .contains(&format!("monitor=CGDisplay{id} "))
            })
            .ok_or_else(|| format!("service log: {}", desktop.log()))
    });
    wait_view(&desktop, first.slot, &mut fixture);
    desktop.wait_surface(first, &mut fixture, DISPLAY_LIMIT);
    desktop.wait_surface(third, &mut fixture, DISPLAY_LIMIT);
    assert!(process_alive(first.pid), "the first renderer ended: {}", desktop.log());
    desktop.stop();
    fixture.expect("display remove", "display removed");

    assert!(pictures.is_empty(), "{pictures:#?}");
    passed(NAME);
}

#[test]
#[ignore = "plays a wallpaper on the runner's desktop and posts the lock notifications; rust.yml runs it on the macOS legs"]
fn a_posted_lock_pauses_and_the_unlock_resumes() {
    const NAME: &str = "a_posted_lock_pauses_and_the_unlock_resumes";
    const CONDITION: RuleCondition = RuleCondition::Lock;
    let mut fixture = Fixture::start();
    let desktop = Desktop::start(
        "lock",
        &json!({ "Backgroundog": rules_resume_except(&[("LockPerformance", json!("Pause"))]) }),
    );
    let renderer = desktop.playing(1)[0];

    // It proves the subscription, not that macOS sends the notification when the screen is locked.
    println!("macos desktop: the lock notification was posted by the test");
    fixture.expect("post lock", "posted ");
    let line = desktop.wait_rule("rule active", CONDITION, 0);
    assert!(line.contains("action=Pause"), "{line}");
    desktop.wait_pause(renderer.slot, true, 0);
    // The session never says locked here, so the look for a lost unlock has to leave this lock as it is.
    thread::sleep(Duration::from_secs(12));
    assert!(
        desktop.rule_lines(CONDITION, "rule recovered").is_empty(),
        "the posted lock ended by itself: {}",
        desktop.log()
    );
    fixture.expect("post unlock", "posted ");
    desktop.wait_rule("rule recovered", CONDITION, 0);
    desktop.wait_pause(renderer.slot, false, 0);
    desktop.no_renderer_ended();
    desktop.stop();
    passed(NAME);
}

#[test]
#[ignore = "plays a wallpaper on the runner's desktop with the Heavy pause type; rust.yml runs it on the macOS legs"]
fn a_heavy_pause_holds_the_picture_and_releases_it() {
    const NAME: &str = "a_heavy_pause_holds_the_picture_and_releases_it";
    const HELD: &str = "heavy pause engine=\"Mpv\"";
    const KEPT: &str = "heavy pause keeps the picture";
    let mut fixture = Fixture::start();
    let desktop = Desktop::start(
        "heavy",
        &json!({
            "Backgroundog": rules_resume_except(&[
                ("LockPerformance", json!("Pause")),
                ("PausePerformanceType", json!("Heavy")),
            ]),
        }),
    );
    let renderer = desktop.playing(1)[0];
    // Some frames on screen before the picture is copied.
    thread::sleep(Duration::from_secs(3));
    println!("macos desktop: the lock notification was posted by the test");
    fixture.expect("post lock", "posted ");
    let line = wait_until("held or kept picture of the Heavy pause", WAIT_SECONDS, || {
        let log = desktop.slot_log(renderer.slot);
        log.lines()
            .find(|line| line.contains(HELD) || line.contains(KEPT))
            .map(str::to_owned)
            .ok_or(log)
    });
    println!("macos desktop: {line}");
    let held = !line.contains(KEPT);
    if held {
        let share = field_number(&line, "frame");
        assert!(
            share.is_some_and(|share| share >= 0.01),
            "the held picture is black: {line}"
        );
        println!("macos desktop: the Heavy pause holds the picture, share {share:?}");
    } else {
        println!(
            "macos desktop: the Heavy pause keeps the picture on this image: {:?}",
            lines_with(&desktop.slot_log(renderer.slot), &["captured"])
        );
    }
    fixture.expect("post unlock", "posted ");
    desktop.wait_pause(renderer.slot, false, 0);
    if held {
        let released = wait_until("held frame released", WAIT_SECONDS, || {
            let log = desktop.slot_log(renderer.slot);
            log.lines()
                .find(|line| line.contains("held frame released"))
                .map(str::to_owned)
                .ok_or(log)
        });
        println!("macos desktop: {released}");
    }
    desktop.no_renderer_ended();
    desktop.stop();
    passed(NAME);
}

/// The process ids of the screen saver's program that run now.
fn screen_savers() -> Vec<u32> {
    let output = Command::new("pgrep")
        .args(["-x", "ScreenSaverEngine"])
        .output()
        .expect("pgrep runs");
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .filter_map(|pid| pid.parse().ok())
        .collect()
}

/// It starts the real screen saver, which leaves a runner's session locked: nothing that needs the desktop may run
/// after it in the same job.
#[test]
#[ignore = "starts the screen saver and leaves the session locked; rust.yml runs it alone and last on the macOS legs"]
fn the_screen_saver_pauses_the_wallpaper() {
    const NAME: &str = "the_screen_saver_pauses_the_wallpaper";
    const CONDITION: RuleCondition = RuleCondition::ScreenSaver;
    if !asked("SUCROSE_TEST_SCREEN_SAVER") {
        not_tested(
            NAME,
            "no screen saver on this image (SUCROSE_TEST_SCREEN_SAVER is not 1)",
        );
        return;
    }
    // Every other rule at Resume, the Lock rule too: macOS locks the session when its screen saver starts.
    let desktop = Desktop::start(
        "screen-saver",
        &json!({ "Backgroundog": rules_resume_except(&[("ScreenSaverPerformance", json!("Pause"))]) }),
    );
    let renderer = desktop.playing(1)[0];
    // The rule's first ticks make the observers of the screen saver.
    thread::sleep(Duration::from_secs(5));
    let status = Command::new("open")
        .args(["-a", "ScreenSaverEngine"])
        .status()
        .expect("open runs");
    assert!(status.success(), "open -a ScreenSaverEngine: {status}");
    let line = desktop.wait_rule("rule active", CONDITION, 0);
    assert!(line.contains("action=Pause"), "{line}");
    desktop.wait_pause(renderer.slot, true, 0);
    // Past one look of the service at the screen saver's process, which it has to have seen before its end counts.
    thread::sleep(Duration::from_secs(7));
    let engines = screen_savers();
    println!("macos desktop: ScreenSaverEngine processes {engines:?}");
    for engine in &engines {
        let status = Command::new("kill")
            .arg(engine.to_string())
            .status()
            .expect("kill runs");
        println!("macos desktop: kill {engine}: {status}");
    }
    let ended = Instant::now();
    while desktop.rule_lines(CONDITION, "rule recovered").is_empty() && ended.elapsed() < Duration::from_secs(30) {
        thread::sleep(Duration::from_millis(500));
    }
    // What happens at the end is printed, not required: `didstop` did not arrive on any image of the probe, and whether
    // the workspace lists the screen saver's process is not known.
    match desktop.rule_lines(CONDITION, "rule recovered").first() {
        Some(line) => println!(
            "macos desktop: after the screen saver was ended the rule recovered ({:.1} s): {line}",
            ended.elapsed().as_secs_f64()
        ),
        None => println!(
            "macos desktop: after the screen saver was ended the wallpaper stayed paused for 30 s; processes left {:?}",
            screen_savers()
        ),
    }
    for line in lines_with(&desktop.log(), &["screen saver"]) {
        println!("macos desktop: {line}");
    }
    desktop.no_renderer_ended();
    desktop.stop();
    passed(NAME);
}

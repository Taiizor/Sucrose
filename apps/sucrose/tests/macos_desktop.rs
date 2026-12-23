//! The desktop behaviour of Round B (06-13) on a macOS runner, end to end: the real service plays the tone video while
//! displays come and go, another application covers one, and it is killed. `macos_fixture` of `sucrose-platform` makes
//! the second (virtual) display and the fullscreen windows.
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
    thread,
    time::{Duration, Instant},
};

use common::{
    PortalClient, TestService, field_number, kill_process,
    macos::{
        Fixture, FixtureDisplay, LogsOnFailure, WAIT_SECONDS, evidence_dir, pid_of, screenshot_problem,
        virtual_displays,
    },
    process_alive, renderer_logs_by_slot, rules_resume_except, service_log, tone_video_file, use_theme,
    wait_until_gone, write_video_theme,
};
use serde_json::{Value, json};
use sucrose_engine_mpv::loader::LIBRARY_NAMES;
use sucrose_ipc::portal::UseOutcome;
use sucrose_platform::macos::{WindowEntry, surface_level, window_server_windows};

/// The Video theme written into every scratch library.
const THEME: &str = "desktop-video";

/// The line each renderer writes once it draws the video.
const FIRST_FRAME: &str = "mpv rendered first frame";

/// How long a new display may take to get its renderer and surface, and how long one that goes may take to lose them.
const DISPLAY_LIMIT: u64 = 15;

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

    /// Fails when a renderer ended although the test stopped none.
    fn no_renderer_ended(&self) {
        let log = self.log();
        assert!(!log.contains("a renderer ended"), "a renderer ended: {log}");
    }

    /// Stops the service and requires every renderer it started to end.
    fn stop(self) {
        let Self { portal, service, logs } = self;
        let renderers = spawned(&service_log(&service));
        drop(portal);
        drop(service);
        all_end(&renderers);
        drop(logs);
    }
}

/// The process id of every renderer the service started.
fn spawned(log: &str) -> Vec<u32> {
    lines_with(log, &["renderer spawned"])
        .into_iter()
        .filter_map(pid_of)
        .collect()
}

/// Waits until every process of `renderers` is gone; one that is not after [`END_LIMIT`] is ended and fails the test.
fn all_end(renderers: &[u32]) {
    let mut left = Vec::new();
    for &renderer in renderers {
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
    let Desktop { portal, service, logs } = desktop;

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
    drop(logs);
    passed(NAME);
}

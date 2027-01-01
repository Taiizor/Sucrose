//! Round E desktop tests (D-31 slices 7 and 8): each starts the real service binary on a scratch data folder and plays a
//! wallpaper on the desktop, so every one is ignored and runs on purpose. They start with libVLC (plan 04-74). Run more
//! than one with `-- --ignored --test-threads=1`.

mod common;

use common::{
    Need, PortalClient, TestService, app_log_path, app_processes, app_wallpaper_exe, embedded_windows, engine_ready,
    field_number, h264_video_file, kill_process, last_start, log_instant, log_span, monitor_rect, monitor_slots,
    monitors_union, needs, open_properties, os_secs, renderer_logs, renderer_logs_by_slot, rules_resume_except,
    service_log, service_runs, skipped, start_for_libvlc, starts, tone_video_file, use_theme, wait_for_copy,
    wait_for_embedded, wait_for_engine_starts_on_every_slot, wait_for_engines, wait_for_renderer_log,
    wait_for_service_log, wait_for_window_rect, wait_until_gone, write_app_theme, write_video_theme,
};
#[cfg(target_os = "macos")]
use common::{read_tone, read_tree_audio, wait_for_quieter};
use serde_json::json;
use sucrose_core::{
    settings::{EngineType, FullScreenAction, RuleCondition},
    theme::WallpaperType,
};
use sucrose_ipc::portal::{PortalRequest, SettingChange, UseOutcome};

/// The tone video, or a skip message when the fixture was not written.
fn tone_video_or_skip(test: &str) -> Option<std::path::PathBuf> {
    let video = tone_video_file();
    if video.is_none() {
        skipped(
            test,
            "no tone video: run cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force first",
        );
    }
    video
}

/// The test app, or a skip message when it was not built.
fn app_exe_or_skip(test: &str) -> Option<std::path::PathBuf> {
    let exe = app_wallpaper_exe();
    if exe.is_none() {
        skipped(
            test,
            "the test app is not built: run cargo build -p sucrose-platform --example app_wallpaper first",
        );
    }
    exe
}

/// The settings entry that puts `theme` on `monitor` in Per display.
fn assignment(monitor: &sucrose_platform::MonitorInfo, theme: &str) -> serde_json::Value {
    json!({ "MonitorId": monitor.stable_id(), "DeviceName": monitor.id, "Theme": theme })
}

/// A service that plays the Application theme `theme` (a copy of the test app run with `arguments`) on the first monitor
/// only, so that one program writes its log in the theme folder. The service is started again after the theme was written,
/// as a restart of Sucrose would, and the program starts at once. The first start selects a theme whose folder is not
/// written yet, so it logs `no wallpaper:`; it is restarted only after it logged that, so every run has the same setup.
/// Read the log of the service the test is about with [`last_start`].
fn single_app_service(name: &str, theme: &str, exe: &std::path::Path, arguments: Option<&str>) -> TestService {
    single_app_service_with(name, theme, exe, arguments, &json!({}))
}

/// [`single_app_service`] with more keys in the Engine section of the settings (`engine` is an object whose keys are added).
fn single_app_service_with(
    name: &str,
    theme: &str,
    exe: &std::path::Path,
    arguments: Option<&str>,
    engine: &serde_json::Value,
) -> TestService {
    single_app_service_ruled(name, theme, exe, arguments, engine, &rules_resume_except(&[]))
}

/// [`single_app_service_with`] with the Backgroundog section `rules` (see `rules_resume_except`).
fn single_app_service_ruled(
    name: &str,
    theme: &str,
    exe: &std::path::Path,
    arguments: Option<&str>,
    engine: &serde_json::Value,
    rules: &serde_json::Value,
) -> TestService {
    let mut monitors = sucrose_platform::current().monitors();
    monitors.sort_by(|a, b| a.id.cmp(&b.id));
    let first = monitors.first().expect("a monitor is connected").clone();
    let mut section = json!({
        "DisplayScreenType": "PerDisplay",
        "ScreenDevice": "",
        "DisplayAssignments": [assignment(&first, theme)],
    });
    if let Some(extra) = engine.as_object() {
        for (key, value) in extra {
            section[key] = value.clone();
        }
    }
    let service = TestService::start(
        name,
        &json!({
            "Library": { "Selected": theme },
            "Engine": section,
            "Backgroundog": rules,
        }),
    );
    wait_for_service_log(&service, "no wallpaper, the service waits in the tray", 10);
    write_app_theme(&service, theme, exe, arguments);
    service.restart()
}

/// The process id the test app logged on its first line in the theme folder `theme`.
fn first_app_pid(service: &TestService, theme: &str) -> u32 {
    let log = wait_for_copy(&app_log_path(service, theme), "started pid=", 10);
    log.lines()
        .find_map(|line| {
            line.strip_prefix("started pid=")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .expect("the program logs its process id")
}

/// Whether the window of `found` fills its monitor (or `want`) on the real desktop, as the window itself reports.
#[allow(clippy::print_stderr)]
fn assert_embedded_fills(test: &str, found: &common::Embedded, want: [i32; 4]) {
    assert_eq!(
        found.rect, want,
        "the renderer embeds the window in {want:?}: {}",
        found.line
    );
    let actual = wait_for_window_rect(found.hwnd, want, 3.0);
    eprintln!(
        "{test}: slot {} window {:#x} fills {actual:?} (wanted {want:?})",
        found.slot, found.hwnd
    );
    assert_eq!(actual, Some(want), "the window itself fills {want:?}: {}", found.line);
}

/// Whether the service reports libVLC ready and Video playable.
fn libvlc_ready(portal: &PortalClient) -> bool {
    let report = wait_for_engines(portal);
    report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::VlcPlayerLive)
}

/// The role a renderer ended on: the last `role role=` line of its log.
fn last_role(log: &str) -> Option<&str> {
    log.lines()
        .rev()
        .find(|line| line.contains("role role="))
        .and_then(|line| line.split("role role=").nth(1))
        .map(str::trim)
}

/// A Video theme plays on libVLC on every monitor in Duplicate, one renderer is the master and the others follow its clock
/// in step (D-030, DESK-02, Pattern 5): two `engine started engine="Vlc"` lines, a master and a follower, at least two
/// `follower drift summary` lines whose `max_drift_frames` stays below 10 after the first one, and no
/// `drift beyond half a second, seeking` after the first 5 s. It needs the second monitor (DISPLAY9) and plays on the desktop.
/// On macOS it prints the drift and the seeks and judges neither: a hosted Mac has no accelerated OpenGL, and two libVLC
/// that draw in software do not keep these numbers there (run 51815984029: two followers 0.42 s and 0.44 s behind, about 13
/// frames, and one seek at 0.51 s, 2 to 3 s after their start). RM-95 of 06-REAL-MAC.md asks a real Mac for them.
#[test]
#[ignore = "plays a video on two monitors from a scratch data folder; plan 74 runs it"]
#[allow(clippy::print_stderr)]
fn a_video_on_libvlc_plays_in_step_on_two_monitors() {
    const NAME: &str = "a_video_on_libvlc_plays_in_step_on_two_monitors";
    if !service_runs(NAME) || !needs(NAME, Need::Vlc) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _second = common::macos::second_display();
    if common::monitor_slots() < 2 {
        skipped(NAME, "only one monitor is attached (DISPLAY9 is needed)");
        return;
    }
    // On macOS a video of the same kind that does not come to its end in the minute measured: libVLC stands at the end of
    // a file for up to 3 s on a hosted Mac, each player for its own length.
    #[cfg(target_os = "macos")]
    let video = common::macos::steps_long_video();
    #[cfg(not(target_os = "macos"))]
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    let (_draws, service) = start_for_libvlc(
        "vlc-duplicate",
        &json!({
            "Engine": { "Video": "VlcPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    if !libvlc_ready(&portal) {
        skipped(
            NAME,
            "libVLC is not installed next to the executable (cargo xtask fetch-engines --engine libvlc)",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &started {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Vlc\""), "libVLC plays on slot {slot}: {log}");
    }
    assert!(started.len() >= 2, "two renderers play: {started:?}");

    // The follower logs a drift summary every 30 ticks: two of them take a little over a minute.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(100, 150));
    let follower_log = loop {
        let by_slot = renderer_logs_by_slot(&service);
        let follower = by_slot.values().find(|log| {
            last_role(log) == Some("Follower")
                && log
                    .lines()
                    .filter(|line| line.contains("follower drift summary"))
                    .count()
                    >= 2
        });
        if let Some(log) = follower {
            break log.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no follower logged two drift summaries: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    let by_slot = renderer_logs_by_slot(&service);
    let masters = by_slot.values().filter(|log| last_role(log) == Some("Master")).count();
    assert_eq!(masters, 1, "exactly one master: {by_slot:?}");

    let summaries: Vec<&str> = follower_log
        .lines()
        .filter(|line| line.contains("follower drift summary"))
        .collect();
    for summary in &summaries {
        eprintln!("{NAME}: {summary}");
    }
    // Printed only on macOS, where the hosted Macs draw libVLC in software (RM-95, see the comment of this test).
    let judged = !cfg!(target_os = "macos");
    for summary in summaries.iter().skip(1) {
        let max = field_number(summary, "max_drift_frames").expect("a summary has max_drift_frames");
        assert!(!judged || max < 10.0, "the follower stays within 10 frames: {summary}");
    }
    let first_start = follower_log
        .lines()
        .find(|line| line.contains("engine started"))
        .and_then(log_instant)
        .expect("the follower logs its start");
    for line in follower_log
        .lines()
        .filter(|line| line.contains("drift beyond half a second, seeking"))
    {
        let since = log_span(first_start, log_instant(line).expect("a timestamp"));
        eprintln!("{NAME}: a seek for drift {since:.1} s after the start: {line}");
        assert!(!judged || since <= 5.0, "no seek for drift after the first 5 s: {line}");
    }
}

/// A Heavy pause keeps the picture and releases libVLC (PERF-01, PLAY-05, D-044): with PausePerformanceType Heavy and a
/// memory rule that pauses (MemoryUsage 1), the renderer pauses like Light, the surface holds the picture (a share of lit
/// pixels above 0.01) and libVLC stops its player; `PerformanceAction` Memory Resume plays on from the saved position
/// (within 0.3 s); a second pause after the resume captures a picture again. It plays the `tone-video` fixture on the
/// desktop from a scratch data folder, so it runs on purpose.
///
/// On macOS it plays the 64 s step video, and the rule starts at Resume and is turned to Pause once libVLC has shown a
/// picture. libVLC reports no time while it is paused or fills its buffers, so an input that is paused before its first
/// picture never reports one, and a hosted Mac took up to 9 s to it, longer than the 5 polls of a rule armed from the start.
/// A pause 5 polls after the first picture would meet the end of the 5 s fixture, where libVLC can stand for up to 3 s (run
/// 51815984029).
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 74 runs it"]
#[allow(clippy::print_stderr)]
fn a_heavy_pause_keeps_the_picture_and_releases_libvlc() {
    const NAME: &str = "a_heavy_pause_keeps_the_picture_and_releases_libvlc";
    if !service_runs(NAME) || !needs(NAME, Need::Vlc) {
        return;
    }
    #[cfg(target_os = "macos")]
    let video = common::macos::steps_video();
    #[cfg(not(target_os = "macos"))]
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    // On macOS libVLC draws with the tests' software renderer, because a hosted Mac has no accelerated OpenGL.
    let (_draws, service) = start_for_libvlc(
        "heavy-pause-vlc",
        &json!({
            "Engine": { "Video": "VlcPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[
                ("MemoryPerformance", json!(if cfg!(target_os = "macos") { "Resume" } else { "Pause" })),
                ("MemoryUsage", json!(1)),
                ("PausePerformanceType", json!("Heavy")),
            ]),
        }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    if !libvlc_ready(&portal) {
        skipped(
            NAME,
            "libVLC is not installed next to the executable (cargo xtask fetch-engines --engine libvlc)",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Vlc\""), "libVLC plays on slot {slot}: {log}");
    }
    if cfg!(target_os = "macos") {
        wait_for_renderer_log(&service, "vlc first frame", 60);
        portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
            condition: RuleCondition::Memory,
            action: FullScreenAction::Pause,
        }));
    }

    // The rule acts after 5 polls; the Light step comes first, the held picture and the release after it.
    wait_for_renderer_log(&service, "heavy pause engine=\"Vlc\" frame=", os_secs(40, 60));
    let logs = renderer_logs(&service);
    let held = logs
        .lines()
        .find(|line| line.contains("heavy pause") && line.contains("engine=\"Vlc\"") && line.contains("frame="))
        .expect("the held-frame line");
    eprintln!("{NAME}: {held}");
    assert!(
        field_number(held, "frame").is_some_and(|fraction| fraction >= 0.01),
        "the held frame has a picture: {held}"
    );
    assert!(
        !logs.contains("no frame captured"),
        "libVLC must keep a held frame, not stay at Light: {logs}"
    );
    wait_for_renderer_log(&service, "heavy pause position=", os_secs(10, 30));
    let logs = renderer_logs(&service);
    let paused_line = logs
        .lines()
        .find(|line| line.contains("heavy pause position="))
        .expect("libVLC logs the position it stopped at");
    eprintln!("{NAME}: {paused_line}");
    let paused = field_number(paused_line, "position").expect("a position");

    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Resume,
    }));
    wait_for_renderer_log(&service, "heavy resume position=", os_secs(20, 30));
    wait_for_renderer_log(&service, "vlc plays past the held position", os_secs(20, 60));
    wait_for_renderer_log(&service, "held frame released", os_secs(20, 60));
    let logs = renderer_logs(&service);
    for line in logs.lines().filter(|line| {
        line.contains("held frame above")
            || line.contains("heavy resume")
            || line.contains("vlc plays past")
            || line.contains("held frame released")
    }) {
        eprintln!("{NAME}: {line}");
    }
    // libVLC creates its windows again on the resume and shows black and the start of the file until its seek lands
    // (debug libvlc-loop-and-resume-black): the held frame is above the window libVLC plays in from the hold on, and
    // goes only after libVLC reported a time past the saved position (its answer to the seek itself is that position).
    assert!(
        logs.contains("held frame above the engine engine=\"Vlc\""),
        "the held frame stands above libVLC: {logs}"
    );
    let lines: Vec<&str> = logs.lines().collect();
    let plays = lines
        .iter()
        .position(|line| line.contains("vlc plays past the held position"))
        .expect("the line of the first time past the position");
    let released = lines
        .iter()
        .position(|line| line.contains("held frame released"))
        .expect("the release line");
    assert!(
        released > plays,
        "the held frame goes after libVLC plays at the position: {logs}"
    );
    let at = field_number(lines[plays], "at").expect("the time libVLC reported");
    // libVLC reports its time in steps of a quarter of a second or more. A hosted Intel Mac, which draws in software, was
    // up to 0.61 s past the held position at its first report (run 51877372415), so macOS has a second.
    let furthest = if cfg!(target_os = "macos") { 1.0 } else { 0.6 };
    eprintln!("{NAME}: held at {paused}, first reported past it at {at}");
    assert!(
        (-0.05..=furthest).contains(&(at - paused)),
        "playback goes on from {paused}: the first time libVLC reported after the resume was {at}"
    );

    // A second pause after the resume captures a picture again.
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Pause,
    }));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(40, 60));
    let second = loop {
        let logs = renderer_logs(&service);
        let frames: Vec<&str> = logs
            .lines()
            .filter(|line| line.contains("heavy pause") && line.contains("engine=\"Vlc\"") && line.contains("frame="))
            .collect();
        if frames.len() >= 2 {
            break frames[1].to_owned();
        }
        assert!(std::time::Instant::now() < deadline, "no second held frame: {logs}");
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    eprintln!("{NAME}: {second}");
    assert!(
        field_number(&second, "frame").is_some_and(|fraction| fraction >= 0.01),
        "the second held frame has a picture: {second}"
    );
}

/// Loop Mode changed through the Portal while the tone video plays on libVLC, in the real renderer (PLAY-01, debug
/// libvlc-loop-and-resume-black): turned off during the pass, the repeat count of the input that plays is set and no new
/// media starts (no further `vlc first frame`), and the pass plays to its end; turned on after the end, the video plays
/// again from its start. On the maintainer's screen every one of these changes showed black before the fix (a new media,
/// whose audio switch made libVLC destroy its video output). The picture itself is read in tests/window.rs of
/// sucrose-engine-vlc; this follows the Portal's request through the service to the renderer's engine.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; debug libvlc-loop-and-resume-black runs it"]
#[allow(clippy::print_stderr)]
fn loop_mode_changes_on_a_libvlc_video_keep_the_input_that_plays() {
    const NAME: &str = "loop_mode_changes_on_a_libvlc_video_keep_the_input_that_plays";
    if !service_runs(NAME) || !needs(NAME, Need::Vlc) {
        return;
    }
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    let (_draws, service) = start_for_libvlc(
        "vlc-loop",
        &json!({
            "Engine": { "Video": "VlcPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    if !libvlc_ready(&portal) {
        skipped(
            NAME,
            "libVLC is not installed next to the executable (cargo xtask fetch-engines --engine libvlc)",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    let slots = wait_for_engine_starts_on_every_slot(&service, 1).len();
    let first_frames = |logs: &str| logs.lines().filter(|line| line.contains("vlc first frame")).count();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(20, 40));
    while first_frames(&renderer_logs(&service)) < slots {
        assert!(
            std::time::Instant::now() < deadline,
            "libVLC showed no picture on every slot"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let started = first_frames(&renderer_logs(&service));

    // About 1.5 s into the 5 s pass.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    portal.request(&PortalRequest::Change(SettingChange::WallpaperLoop(false)));
    wait_for_renderer_log(&service, "loop changed on the playing input", 10);
    // The pass plays out and ends; nothing builds a new media. On a hosted Mac libVLC stands at the end of a file for up
    // to 3 s before it is over (run 51815984029), on top of the 3.5 s the pass has left.
    std::thread::sleep(std::time::Duration::from_secs(os_secs(6, 10)));
    let logs = renderer_logs(&service);
    assert_eq!(
        first_frames(&logs),
        started,
        "no new media after Loop Mode was turned off during the pass: {logs}"
    );
    assert!(
        !logs.contains("loop turned on after the end"),
        "nothing replays the ended video"
    );

    portal.request(&PortalRequest::Change(SettingChange::WallpaperLoop(true)));
    wait_for_renderer_log(&service, "loop turned on after the end", 10);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while first_frames(&renderer_logs(&service)) < started + slots {
        assert!(
            std::time::Instant::now() < deadline,
            "the video did not play again on every slot"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let logs = renderer_logs(&service);
    for line in logs.lines().filter(|line| {
        line.contains("loop changed")
            || line.contains("loop turned on")
            || line.contains("vlc first frame")
            || line.contains("setting changed")
    }) {
        eprintln!("{NAME}: {line}");
    }
    assert!(!logs.contains("ERROR"), "no error: {logs}");
}

/// A brightness change in the editor reaches a running libVLC video (PROP-05, PROP-02, D-06, D-20): the tone video plays on
/// libVLC, the editor opens the theme as `VlcPlayer` (the built-in VLC set, `volume` right after `mute`), a change of
/// `brightness` is saved in `Properties/tone-videoVlcPlayer` (the service is the only writer) and the renderer logs
/// `property applied key=brightness`; a change of `volume` to 30 gives the audio sessions of the renderer the level 0.30
/// (`audio level applied`). macOS has no volume per process; there
/// `a_volume_change_is_heard_on_a_running_libvlc_video` hears what libVLC plays. It plays a real, quiet sound on the
/// desktop from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 75 runs it"]
#[allow(clippy::print_stderr)]
fn a_brightness_change_reaches_the_running_libvlc_video() {
    const NAME: &str = "a_brightness_change_reaches_the_running_libvlc_video";
    if !service_runs(NAME) || !needs(NAME, Need::Vlc) {
        return;
    }
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    let (_draws, service) = start_for_libvlc(
        "vlc-properties",
        &json!({
            "Engine": { "Video": "VlcPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    if !libvlc_ready(&portal) {
        skipped(
            NAME,
            "libVLC is not installed next to the executable (cargo xtask fetch-engines --engine libvlc)",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Vlc\""), "libVLC plays on slot {slot}: {log}");
    }
    wait_for_renderer_log(&service, "vlc properties applied", os_secs(10, 30));

    portal.request(&PortalRequest::OpenProperties {
        folder: "tone-video".to_owned(),
    });
    let (view, document) = open_properties(&portal, "tone-video");
    assert_eq!(view.kind, "VlcPlayer");
    assert_eq!(view.engine, Some(EngineType::VlcPlayerLive));
    let mute = document.find("\"mute\"").expect("the built-in set holds mute");
    let volume = document.find("\"volume\"").expect("the built-in set holds the volume");
    assert!(mute < volume, "volume stays after mute (D-06): {document}");
    assert!(document.contains("\"onlyVlc\""), "the legacy VLC set: {document}");
    let copy = service.dir.join("Properties").join("tone-videoVlcPlayer");
    assert!(!copy.exists(), "opening writes nothing");

    portal.request(&PortalRequest::ChangeProperty {
        folder: "tone-video".to_owned(),
        key: "brightness".to_owned(),
        control: json!({"type": "slider", "text": "Brightness", "min": -100, "max": 100, "step": 1, "value": 20})
            .to_string(),
    });
    wait_for_renderer_log(&service, "property applied key=brightness", os_secs(10, 30));
    let saved = wait_for_copy(&copy, "\"value\": 20", os_secs(5, 15));
    assert!(saved.contains("\"volume\""), "the whole built-in set is kept");
    assert!(
        !service
            .dir
            .join("Library")
            .join("tone-video")
            .join("SucroseProperties.json")
            .exists(),
        "nothing is written into the theme folder (D-20)"
    );

    portal.request(&PortalRequest::ChangeProperty {
        folder: "tone-video".to_owned(),
        key: "volume".to_owned(),
        control: json!({"type": "slider", "text": "Volume", "min": 0, "max": 100, "step": 1, "value": 30}).to_string(),
    });
    wait_for_renderer_log(&service, "property applied key=volume", os_secs(10, 30));
    wait_for_copy(&copy, "\"value\": 30", os_secs(5, 15));
    // macOS has no volume per process: libVLC's player takes the level as its own volume. Hearing it needs a permission
    // row that the step of this test does not have, so another test does it.
    #[cfg(target_os = "macos")]
    eprintln!("{NAME}: the volume of libVLC is heard by a_volume_change_is_heard_on_a_running_libvlc_video");
    #[cfg(not(target_os = "macos"))]
    {
        // The master's sessions get the wallpaper volume (100) times the set's volume over 100.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let applied = loop {
            let logs = renderer_logs(&service);
            if let Some(line) = logs
                .lines()
                .find(|line| line.contains("audio level applied") && line.contains("level=0.30"))
            {
                break line.to_owned();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no session was given the level 0.30: {logs}"
            );
            std::thread::sleep(std::time::Duration::from_millis(250));
        };
        eprintln!("{NAME}: {applied}");
    }
    let logs = renderer_logs(&service);
    assert!(
        !logs.contains("property not applied") && !logs.contains("libVLC refused"),
        "no property was refused: {logs}"
    );
}

/// The `volume` of the VLC set reaches what libVLC plays on macOS (PROP-05, D-047): the tone video is heard at 100, the
/// set's `volume` changes to 30 and the peak falls to about 0.3 of what it was. The player takes the cube root of the level
/// and libVLC cubes its volume, so the level itself arrives; a cube without the root would leave 0.03. It needs the
/// permission row for the sound of the Mac, so it runs in the audio step only.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "hears a video on libVLC; the macOS audio step runs it"]
#[allow(clippy::print_stderr)]
fn a_volume_change_is_heard_on_a_running_libvlc_video() {
    const NAME: &str = "a_volume_change_is_heard_on_a_running_libvlc_video";
    if !service_runs(NAME) || !needs(NAME, Need::Vlc) {
        return;
    }
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    let (_draws, service) = start_for_libvlc(
        "vlc-volume",
        &json!({
            "Engine": { "Video": "VlcPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    if !libvlc_ready(&portal) {
        skipped(
            NAME,
            "libVLC is not installed next to the executable (cargo xtask fetch-engines --engine libvlc)",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Vlc\""), "libVLC plays on slot {slot}: {log}");
    }
    wait_for_renderer_log(&service, "vlc properties applied", os_secs(10, 30));
    let before = read_tone(&service);

    portal.request(&PortalRequest::OpenProperties {
        folder: "tone-video".to_owned(),
    });
    let (view, _document) = open_properties(&portal, "tone-video");
    assert_eq!(view.kind, "VlcPlayer");
    portal.request(&PortalRequest::ChangeProperty {
        folder: "tone-video".to_owned(),
        key: "volume".to_owned(),
        control: json!({"type": "slider", "text": "Volume", "min": 0, "max": 100, "step": 1, "value": 30}).to_string(),
    });
    wait_for_renderer_log(&service, "property applied key=volume", os_secs(10, 30));
    // libVLC hands its audio output buffers that were filled before the change, and a busy Mac can play nothing for a
    // while (macos-15-intel in run 53096052018).
    wait_for_quieter(&service, before.max_peak / 2.0);
    let after = read_tree_audio(&service, std::time::Duration::from_secs(2));

    let ratio = after.max_peak / before.max_peak;
    eprintln!("{NAME}: at 100 {before:?}, at 30 {after:?}");
    eprintln!("macos audio: libvlc volume 30 ratio={ratio:.2}");
    assert!(
        (0.2..=0.4).contains(&ratio),
        "the peak at 30 is about 0.3 of the peak at 100: {before:?} {after:?}"
    );
    portal.request(&PortalRequest::RemoveWallpaper { monitor_id: None });
}

/// An H.264 Video theme plays on the built-in video player (Media Foundation): the renderer logs
/// `engine started engine="MediaFoundation"` and `media foundation first frame`. The Video engine is NebulaLive, so the
/// choice needs no engine file next to the executable (D-006). A second theme on the same engine loads in the running
/// renderer (plan 77).
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plans 76 and 77 run it"]
#[allow(clippy::print_stderr)]
fn a_video_plays_on_media_foundation() {
    const NAME: &str = "a_video_plays_on_media_foundation";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Media Foundation")) {
        return;
    }
    let Some(video) = h264_video_file() else {
        skipped(
            NAME,
            "no H.264 video: make target/tone-h264/tone.mp4 with ffmpeg (plan 76) or set SUCROSE_TEST_H264_VIDEO",
        );
        return;
    };
    let service = TestService::start(
        "mf-video",
        &json!({
            "Engine": { "Video": "NebulaLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "h264-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    assert!(
        report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::NebulaLive),
        "the built-in video player is ready: {report:?}"
    );
    assert_eq!(use_theme(&mut portal, "h264-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"MediaFoundation\""),
            "Media Foundation plays on slot {slot}: {log}"
        );
    }
    wait_for_renderer_log(&service, "media foundation first frame", 20);
    let logs = renderer_logs(&service);
    let first = logs
        .lines()
        .find(|line| line.contains("media foundation first frame"))
        .expect("the first frame line");
    eprintln!("{NAME}: {first}");

    // Every slot shows its first frame before the next theme is used: the first frame is the first one Sucrose presented
    // for the current media (plan 82), so a theme used while a slower slot still waits for its first frame would give that
    // slot one first-frame line, not two (the line above only proves that some slot has one).
    let first_frames_deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !renderer_logs_by_slot(&service)
        .values()
        .all(|log| log.contains("media foundation first frame"))
    {
        assert!(
            std::time::Instant::now() < first_frames_deadline,
            "every slot shows its first frame: {:?}",
            renderer_logs_by_slot(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    // Another theme on the same engine is loaded in the running renderer (D-26, plan 77): no new renderer starts, the
    // renderer logs `source loaded` and shows the new file's first frame.
    write_video_theme(&service, "h264-video-2", &video);
    assert_eq!(use_theme(&mut portal, "h264-video-2"), UseOutcome::Applied);
    wait_for_renderer_log(&service, "source loaded", 20);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let by_slot = renderer_logs_by_slot(&service);
        if by_slot
            .values()
            .all(|log| log.matches("media foundation first frame").count() >= 2)
        {
            for (slot, log) in &by_slot {
                assert_eq!(
                    starts(log).len(),
                    1,
                    "the renderer of slot {slot} was not started again: {log}"
                );
                assert!(!log.contains("ERROR"), "no error on slot {slot}: {log}");
            }
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the new file shows no first frame: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// An H.264 Video theme plays on Media Foundation on every monitor in Duplicate, one renderer is the master and the others
/// follow its clock in step (D-030, DESK-02): two `engine started engine="MediaFoundation"` lines, a master and a follower,
/// at least two `follower drift summary` lines whose `max_drift_frames` stays below 10 after the first one, and no
/// `drift beyond half a second, seeking` after the first 5 s. It needs the second monitor (DISPLAY9) and plays on the desktop.
#[test]
#[ignore = "plays a video on two monitors from a scratch data folder; plan 77 runs it"]
#[allow(clippy::print_stderr)]
fn a_video_on_media_foundation_plays_in_step_on_two_monitors() {
    const NAME: &str = "a_video_on_media_foundation_plays_in_step_on_two_monitors";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Media Foundation")) {
        return;
    }
    if common::monitor_slots() < 2 {
        skipped(NAME, "only one monitor is attached (DISPLAY9 is needed)");
        return;
    }
    let Some(video) = h264_video_file() else {
        skipped(
            NAME,
            "no H.264 video: make target/tone-h264/tone.mp4 with ffmpeg (plan 76) or set SUCROSE_TEST_H264_VIDEO",
        );
        return;
    };
    let service = TestService::start(
        "mf-duplicate",
        &json!({
            "Engine": { "Video": "NebulaLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "h264-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    assert!(
        report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::NebulaLive),
        "the built-in video player is ready: {report:?}"
    );
    assert_eq!(use_theme(&mut portal, "h264-video"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &started {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"MediaFoundation\""),
            "Media Foundation plays on slot {slot}: {log}"
        );
    }
    assert!(started.len() >= 2, "two renderers play: {started:?}");

    // The follower logs a drift summary every 30 ticks: two of them take a little over a minute.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(100);
    let follower_log = loop {
        let by_slot = renderer_logs_by_slot(&service);
        let follower = by_slot.values().find(|log| {
            last_role(log) == Some("Follower")
                && log
                    .lines()
                    .filter(|line| line.contains("follower drift summary"))
                    .count()
                    >= 2
        });
        if let Some(log) = follower {
            break log.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no follower logged two drift summaries: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    let by_slot = renderer_logs_by_slot(&service);
    let masters = by_slot.values().filter(|log| last_role(log) == Some("Master")).count();
    assert_eq!(masters, 1, "exactly one master: {by_slot:?}");

    let summaries: Vec<&str> = follower_log
        .lines()
        .filter(|line| line.contains("follower drift summary"))
        .collect();
    for summary in &summaries {
        eprintln!("{NAME}: {summary}");
    }
    for summary in summaries.iter().skip(1) {
        let max = field_number(summary, "max_drift_frames").expect("a summary has max_drift_frames");
        assert!(max < 10.0, "the follower stays within 10 frames: {summary}");
    }
    let first_start = follower_log
        .lines()
        .find(|line| line.contains("engine started"))
        .and_then(log_instant)
        .expect("the follower logs its start");
    for line in follower_log
        .lines()
        .filter(|line| line.contains("drift beyond half a second, seeking"))
    {
        let at = log_instant(line).expect("a timestamp");
        assert!(
            log_span(first_start, at) <= 5.0,
            "no seek for drift after the first 5 s: {line}"
        );
    }
}

/// A Heavy pause keeps the picture and releases Media Foundation (PERF-01, PLAY-05, D-044): with PausePerformanceType Heavy
/// and a memory rule that pauses (MemoryUsage 1), the renderer pauses like Light, the surface holds the picture (a share of
/// lit pixels above 0.01) and the media engine is shut down; `PerformanceAction` Memory Resume creates it again and plays
/// on from the saved position (within 0.3 s); a second pause after the resume captures a picture again. It plays the
/// H.264 fixture on the desktop from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 77 runs it"]
#[allow(clippy::print_stderr)]
fn a_heavy_pause_keeps_the_picture_and_releases_media_foundation() {
    const NAME: &str = "a_heavy_pause_keeps_the_picture_and_releases_media_foundation";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Media Foundation")) {
        return;
    }
    let Some(video) = h264_video_file() else {
        skipped(
            NAME,
            "no H.264 video: make target/tone-h264/tone.mp4 with ffmpeg (plan 76) or set SUCROSE_TEST_H264_VIDEO",
        );
        return;
    };
    let service = TestService::start(
        "heavy-pause-mf",
        &json!({
            "Engine": { "Video": "NebulaLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[
                ("MemoryPerformance", json!("Pause")),
                ("MemoryUsage", json!(1)),
                ("PausePerformanceType", json!("Heavy")),
            ]),
        }),
    );
    write_video_theme(&service, "h264-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    assert!(
        report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::NebulaLive),
        "the built-in video player is ready: {report:?}"
    );
    assert_eq!(use_theme(&mut portal, "h264-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"MediaFoundation\""),
            "Media Foundation plays on slot {slot}: {log}"
        );
    }

    // The rule acts after 5 polls; the Light step comes first, the held picture and the release after it.
    wait_for_renderer_log(&service, "heavy pause engine=\"MediaFoundation\" frame=", 40);
    let logs = renderer_logs(&service);
    let held = logs
        .lines()
        .find(|line| {
            line.contains("heavy pause") && line.contains("engine=\"MediaFoundation\"") && line.contains("frame=")
        })
        .expect("the held-frame line");
    eprintln!("{NAME}: {held}");
    assert!(
        field_number(held, "frame").is_some_and(|fraction| fraction >= 0.01),
        "the held frame has a picture: {held}"
    );
    assert!(
        !logs.contains("no frame captured"),
        "Media Foundation must keep a held frame, not stay at Light: {logs}"
    );
    wait_for_renderer_log(&service, "heavy pause position=", 10);
    let logs = renderer_logs(&service);
    let paused_line = logs
        .lines()
        .find(|line| line.contains("heavy pause position="))
        .expect("Media Foundation logs the position it stopped at");
    eprintln!("{NAME}: {paused_line}");
    let paused = field_number(paused_line, "position").expect("a position");

    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Resume,
    }));
    wait_for_renderer_log(&service, "heavy resume position=", 20);
    wait_for_renderer_log(&service, "held frame released", 20);
    let logs = renderer_logs(&service);
    for line in logs.lines().filter(|line| {
        line.contains("heavy resume")
            || line.contains("held frame released")
            || line.contains("media foundation output")
    }) {
        eprintln!("{NAME}: {line}");
    }
    // The Heavy pause freed the video output's GPU objects too (plan 82), and the resume made them again.
    assert!(
        logs.contains("media foundation output released"),
        "the Heavy pause releases the video output: {logs}"
    );
    assert!(
        logs.matches("media foundation output created").count() >= 2,
        "the resume creates the video output again: {logs}"
    );
    let resumed_line = logs
        .lines()
        .find(|line| line.contains("heavy resume position="))
        .expect("the resume line");
    let resumed = field_number(resumed_line, "position").expect("a position");
    assert!(
        (resumed - paused).abs() <= 0.3,
        "playback goes on within 0.3 s of {paused}, it came back at {resumed}"
    );

    // A second pause after the resume captures a picture again.
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Pause,
    }));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
    let second = loop {
        let logs = renderer_logs(&service);
        let frames: Vec<&str> = logs
            .lines()
            .filter(|line| {
                line.contains("heavy pause") && line.contains("engine=\"MediaFoundation\"") && line.contains("frame=")
            })
            .collect();
        if frames.len() >= 2 {
            break frames[1].to_owned();
        }
        assert!(std::time::Instant::now() < deadline, "no second held frame: {logs}");
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    eprintln!("{NAME}: {second}");
    assert!(
        field_number(&second, "frame").is_some_and(|fraction| fraction >= 0.01),
        "the second held frame has a picture: {second}"
    );
}

/// Loop Mode turned on after the end plays a Media Foundation video again from its start (PLAY-01): the 6 s H.264 fixture
/// plays once with Loop Mode off and ends; the saved Loop Mode switched on reaches the renderer, which logs
/// `loop turned on after the end`, and the video shows a picture again (a second `media foundation first frame` is not
/// needed: the media engine seeks, so the position is read back near the start).
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 77 runs it"]
#[allow(clippy::print_stderr)]
fn loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again() {
    const NAME: &str = "loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Media Foundation")) {
        return;
    }
    let Some(video) = h264_video_file() else {
        skipped(
            NAME,
            "no H.264 video: make target/tone-h264/tone.mp4 with ffmpeg (plan 76) or set SUCROSE_TEST_H264_VIDEO",
        );
        return;
    };
    let service = TestService::start(
        "mf-loop-late",
        &json!({
            "Engine": { "Video": "NebulaLive", "WallpaperLoop": false },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "h264-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    assert!(
        report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::NebulaLive),
        "the built-in video player is ready: {report:?}"
    );
    assert_eq!(use_theme(&mut portal, "h264-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"MediaFoundation\""),
            "Media Foundation plays on slot {slot}"
        );
    }
    // The 6 s clip has ended well before this, and nothing played it again.
    std::thread::sleep(std::time::Duration::from_secs(9));
    assert!(
        !renderer_logs(&service).contains("loop turned on after the end"),
        "nothing replays an ended video while Loop Mode is off"
    );

    portal.request(&PortalRequest::Change(SettingChange::WallpaperLoop(true)));
    wait_for_renderer_log(&service, "loop turned on after the end", 20);
    for line in renderer_logs(&service)
        .lines()
        .filter(|line| line.contains("loop turned on after the end"))
    {
        eprintln!("{NAME}: {line}");
    }
    assert!(
        !renderer_logs(&service).contains("ERROR"),
        "no error: {}",
        renderer_logs(&service)
    );
}

/// An Application theme runs one program per assigned monitor in Per display (TYPE-06, D-28): `app-plain` on the first
/// monitor and a window of class `Engine` on the last, each program's window embedded in its own monitor's surface and
/// filling exactly that monitor. It needs the second monitor (DISPLAY9) and plays on the desktop.
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn an_application_theme_runs_one_process_per_assigned_monitor() {
    const NAME: &str = "an_application_theme_runs_one_process_per_assigned_monitor";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let mut monitors = sucrose_platform::current().monitors();
    monitors.sort_by(|a, b| a.id.cmp(&b.id));
    if monitors.len() < 2 {
        skipped(NAME, "only one monitor is attached (DISPLAY9 is needed)");
        return;
    }
    let (first, last) = (monitors[0].clone(), monitors[monitors.len() - 1].clone());
    let service = TestService::start(
        "app-per-display",
        &json!({
            "Library": { "Selected": "app-plain" },
            "Engine": {
                "DisplayScreenType": "PerDisplay",
                "ScreenDevice": "",
                "DisplayAssignments": [assignment(&first, "app-plain"), assignment(&last, "app-engine")],
            },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_app_theme(&service, "app-plain", &exe, None);
    write_app_theme(&service, "app-engine", &exe, Some("engine-class"));
    let service = service.restart();
    let embedded = wait_for_embedded(&service, 2, 40);
    let apps = app_processes();
    eprintln!("{NAME}: app processes {apps:?}");
    assert_eq!(apps.len(), 2, "one program per assigned monitor: {apps:?}");
    assert_eq!(embedded.len(), 2, "two windows were embedded: {embedded:?}");
    for found in &embedded {
        eprintln!("{NAME}: {}", found.line);
        let (want_class, monitor) = if found.monitor.eq_ignore_ascii_case(&first.id) {
            ("SucroseAppFixture", &first)
        } else {
            ("Engine", &last)
        };
        assert_eq!(
            found.class, want_class,
            "the theme of {} runs there: {}",
            monitor.id, found.line
        );
        let want = monitor_rect(&monitor.id).expect("the monitor is connected");
        assert_embedded_fills(NAME, found, want);
    }
    assert_ne!(embedded[0].app_pid, embedded[1].app_pid, "two programs, two processes");
}

/// Duplicate runs one program per monitor, every window filling its own monitor (TYPE-06, DESK-02, D-28).
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn duplicate_runs_one_application_per_monitor() {
    const NAME: &str = "duplicate_runs_one_application_per_monitor";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = TestService::start(
        "app-duplicate",
        &json!({
            "Library": { "Selected": "app-plain" },
            "Engine": { "DisplayScreenType": "SameDuplicate" },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_app_theme(&service, "app-plain", &exe, None);
    let service = service.restart();
    let want = monitor_slots();
    let embedded = wait_for_embedded(&service, want, 40);
    let apps = app_processes();
    eprintln!("{NAME}: {want} monitor(s), app processes {apps:?}");
    assert_eq!(apps.len(), want, "one program per monitor: {apps:?}");
    assert_eq!(embedded.len(), want, "one window per monitor: {embedded:?}");
    let mut slots: Vec<u32> = embedded.iter().map(|found| found.slot).collect();
    slots.sort_unstable();
    slots.dedup();
    assert_eq!(slots.len(), want, "every renderer embeds its own program");
    for found in &embedded {
        eprintln!("{NAME}: {}", found.line);
        let monitor = monitor_rect(&found.monitor).expect("the monitor is connected");
        assert_embedded_fills(NAME, found, monitor);
    }
}

/// Span runs one program whose window covers the union of the monitors with no seam (TYPE-06, D-28).
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn span_runs_one_application_over_the_union() {
    const NAME: &str = "span_runs_one_application_over_the_union";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = TestService::start(
        "app-span",
        &json!({
            "Library": { "Selected": "app-plain" },
            "Engine": { "DisplayScreenType": "SpanAcross" },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_app_theme(&service, "app-plain", &exe, None);
    let service = service.restart();
    let embedded = wait_for_embedded(&service, 1, 40);
    // A second renderer would show up within a moment.
    std::thread::sleep(std::time::Duration::from_secs(2));
    let embedded_all = embedded_windows(&service);
    let apps = app_processes();
    eprintln!("{NAME}: app processes {apps:?}");
    assert_eq!(apps.len(), 1, "one program over the union: {apps:?}");
    assert_eq!(embedded_all.len(), 1, "one window: {embedded_all:?}");
    let union = monitors_union();
    eprintln!("{NAME}: {} (union {union:?})", embedded[0].line);
    assert_embedded_fills(NAME, &embedded[0], union);
}

/// Ending a renderer ends its program at once (the kill-on-close job, D-28), and the restart brings a new one (TYPE-06).
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn the_application_ends_with_its_renderer() {
    const NAME: &str = "the_application_ends_with_its_renderer";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = TestService::start(
        "app-kill",
        &json!({
            "Library": { "Selected": "app-plain" },
            "Engine": { "DisplayScreenType": "SameDuplicate" },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_app_theme(&service, "app-plain", &exe, None);
    let service = service.restart();
    let want = monitor_slots();
    let first = wait_for_embedded(&service, want, 40);
    let victim = first[0].clone();
    assert!(
        app_processes().contains(&victim.app_pid),
        "the program runs before its renderer is killed"
    );
    kill_process(victim.renderer_pid);
    let took = wait_until_gone(victim.app_pid, 2.0).expect("the program ends within 2 s of its renderer");
    eprintln!(
        "{NAME}: renderer {} killed, program {} gone after {took:?}",
        victim.renderer_pid, victim.app_pid
    );

    // The restart budget brings a new renderer with a new program on the same monitor.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(40);
    loop {
        let again = embedded_windows(&service)
            .into_iter()
            .filter(|found| found.slot == victim.slot)
            .count();
        if again >= 2 && app_processes().len() == want {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer of slot {} was not restarted with a program: {:?}, programs {:?}",
            victim.slot,
            embedded_windows(&service),
            app_processes()
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let restarted: Vec<_> = embedded_windows(&service)
        .into_iter()
        .filter(|found| found.slot == victim.slot)
        .collect();
    let newest = restarted.last().expect("the restart embedded a window");
    eprintln!("{NAME}: {}", newest.line);
    assert_ne!(newest.app_pid, victim.app_pid, "a new program, not the old one");
}

/// `Arguments` reaches the program as one quoted argument (D-30, a kept legacy quirk): the program's own log shows the
/// command line ending with the quoted words, and they select its modes (a window of class `Engine`, a tone).
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn arguments_reach_the_application_as_one_quoted_argument() {
    const NAME: &str = "arguments_reach_the_application_as_one_quoted_argument";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let mut monitors = sucrose_platform::current().monitors();
    monitors.sort_by(|a, b| a.id.cmp(&b.id));
    let first = monitors.first().expect("a monitor is connected").clone();
    // Only the first monitor plays: the program writes its log next to its exe, one program keeps it readable.
    let service = TestService::start(
        "app-arguments",
        &json!({
            "Library": { "Selected": "app-engine" },
            "Engine": {
                "DisplayScreenType": "PerDisplay",
                "ScreenDevice": "",
                "DisplayAssignments": [assignment(&first, "app-engine")],
            },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_app_theme(&service, "app-engine", &exe, Some("engine-class sound"));
    let service = service.restart();
    let embedded = wait_for_embedded(&service, 1, 40);
    let log = wait_for_copy(&app_log_path(&service, "app-engine"), "sound on", 10);
    let command_line = log
        .lines()
        .find(|line| line.starts_with("started pid="))
        .expect("the program logs its command line");
    eprintln!("{NAME}: {command_line}");
    eprintln!("{NAME}: {}", embedded[0].line);
    assert!(
        command_line.trim_end().ends_with("\"engine-class sound\""),
        "the arguments are one quoted argument: {command_line}"
    );
    assert_eq!(embedded[0].class, "Engine", "the words selected the program's mode");
}

/// A Use from the Portal gives the program of an Application theme its `Arguments` too, not only a start with the theme
/// already selected (debug app-arguments-dropped-on-use): a theme without Arguments plays first, then the Use (the
/// service's Use request, as the Portal sends it) restarts the renderer on `app-engine`, whose program must start with
/// `"engine-class"` and so make a window of class `Engine` (a silent mode: no tone on the desktop).
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; run on purpose"]
#[allow(clippy::print_stderr)]
fn a_use_gives_the_program_of_an_application_theme_its_arguments() {
    const NAME: &str = "a_use_gives_the_program_of_an_application_theme_its_arguments";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service("app-use-arguments", "app-plain", &exe, None);
    let before = wait_for_embedded(&service, 1, 40);
    eprintln!("{NAME}: {}", before[0].line);
    write_app_theme(&service, "app-engine", &exe, Some("engine-class"));

    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "app-engine"), UseOutcome::Applied);

    let log = wait_for_copy(&app_log_path(&service, "app-engine"), "started pid=", 40);
    let command_line = log
        .lines()
        .find(|line| line.starts_with("started pid="))
        .expect("the program logs its command line");
    eprintln!("{NAME}: {command_line}");
    assert!(
        command_line.trim_end().ends_with("\"engine-class\""),
        "the program of the used theme gets its Arguments: {command_line}"
    );
    let embedded = wait_for_embedded(&service, 2, 40);
    let newest = embedded.last().expect("the used theme's window is embedded");
    eprintln!("{NAME}: {}", newest.line);
    assert_eq!(newest.class, "Engine", "the Arguments selected the program's mode");
}

/// A launcher that shows a `Play!` button is clicked and the window it opens is the one embedded (D-29, legacy
/// compatibility): the renderer logs `application launcher clicked` and embeds the main window, never the launcher.
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn the_play_button_of_a_launcher_is_clicked_and_its_window_embeds() {
    const NAME: &str = "the_play_button_of_a_launcher_is_clicked_and_its_window_embeds";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service("app-launcher", "app-launcher", &exe, Some("launcher"));
    wait_for_renderer_log(&service, "application launcher clicked", 40);
    let embedded = wait_for_embedded(&service, 1, 40);
    eprintln!("{NAME}: {}", embedded[0].line);
    assert_eq!(
        embedded[0].class, "SucroseAppFixture",
        "the window the launcher opened is embedded, not the launcher"
    );
    let log = wait_for_copy(&app_log_path(&service, "app-launcher"), "launcher play clicked", 10);
    assert!(log.contains("launcher shown"), "the launcher was shown first: {log}");
    let monitor = monitor_rect(&embedded[0].monitor).expect("the monitor is connected");
    assert_embedded_fills(NAME, &embedded[0], monitor);
}

/// An app that shows no window within the timeout is closed and its renderer ends as a failed start: the Service log (and
/// so the tray tooltip) holds `Application: app_wallpaper.exe didn't show a window in time.` within the timeout plus 5 s,
/// and the program that never showed a window is gone (D-29, UI-SPEC tray copy).
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn an_application_without_a_window_is_closed_and_reported() {
    const NAME: &str = "an_application_without_a_window_is_closed_and_reported";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service("app-nowindow", "app-nowindow", &exe, Some("nowindow"));
    let started = std::time::Instant::now();
    let pid = first_app_pid(&service, "app-nowindow");
    assert!(
        common::process_alive(pid),
        "the program runs while the renderer waits for its window"
    );
    let log = wait_for_service_log(
        &service,
        "Application: app_wallpaper.exe didn't show a window in time.",
        30,
    );
    let took = started.elapsed().as_secs_f64();
    for line in log.lines().filter(|line| line.contains("didn't show a window in time")) {
        eprintln!("{NAME}: {line}");
    }
    eprintln!("{NAME}: reported {took:.1} s after the start");
    assert!(
        took <= sucrose_platform::app::APP_WINDOW_TIMEOUT.as_secs_f64() + 5.0,
        "reported within the timeout plus 5 s: {took}"
    );
    let gone = wait_until_gone(pid, 3.0);
    eprintln!("{NAME}: the program {pid} was gone after {gone:?}");
    assert!(gone.is_some(), "the program that showed no window is closed");
    assert!(
        renderer_logs(&service).contains("the application showed no window in time"),
        "the renderer logs why: {}",
        renderer_logs(&service)
    );
}

/// A window that keeps moving itself out of place is put back up to the cap and then reported as a failed start (Pitfall 13,
/// restart budget): the renderer logs `application window put back` between 1 and 20 times, then the Service log holds
/// `Application: app_wallpaper.exe keeps moving its window.` and the program is gone.
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn a_window_that_keeps_moving_is_put_back_until_the_cap() {
    const NAME: &str = "a_window_that_keeps_moving_is_put_back_until_the_cap";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service("app-mover", "app-mover", &exe, Some("mover"));
    let pid = first_app_pid(&service, "app-mover");
    wait_for_service_log(&service, "Application: app_wallpaper.exe keeps moving its window.", 40);
    let logs = renderer_logs(&service);
    let first_run = logs
        .split("the application keeps moving its window")
        .next()
        .expect("a split has a first part");
    let corrections = first_run
        .lines()
        .filter(|line| line.contains("application window put back"))
        .count();
    eprintln!("{NAME}: {corrections} corrections before the cap");
    assert!(
        (1..=sucrose_platform::app::MAX_CORRECTIONS).contains(&corrections),
        "the window is put back, but never more than the cap: {corrections}"
    );
    assert!(
        wait_until_gone(pid, 3.0).is_some(),
        "the program that fights the embed is closed"
    );
    assert!(
        logs.contains("the renderer exits as a failed start") || logs.contains("the engine cannot go on"),
        "the renderer ends as a failed start: {logs}"
    );
}

/// A main window the app destroys and makes anew is found and embedded again (D-29): the renderer logs
/// `application window embedded again` for a window with another handle of the same program, filling the monitor, and
/// reports no failure.
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn a_recreated_main_window_is_embedded_again() {
    const NAME: &str = "a_recreated_main_window_is_embedded_again";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service("app-recreate", "app-recreate", &exe, Some("recreate"));
    wait_for_renderer_log(&service, "application window embedded again", 40);
    let embedded = wait_for_embedded(&service, 2, 10);
    let (first, again) = (&embedded[0], &embedded[1]);
    eprintln!("{NAME}: {}", first.line);
    eprintln!("{NAME}: {}", again.line);
    assert!(!first.again && again.again);
    assert_ne!(first.hwnd, again.hwnd, "a new window, not the old one");
    assert_eq!(first.app_pid, again.app_pid, "the same program made it");
    assert_eq!(
        sucrose_platform::AppProcess::screen_rect(first.hwnd),
        None,
        "the old window is gone"
    );
    let monitor = monitor_rect(&again.monitor).expect("the monitor is connected");
    assert_embedded_fills(NAME, again, monitor);
    // The first start of the setup selected the theme before its folder was written and logged `no wallpaper:`.
    let log = service_log(&service);
    let restarted = last_start(&log);
    assert!(
        !restarted.contains("no wallpaper:"),
        "no failure is reported by the service that plays the theme: {restarted}"
    );
}

/// [`last_start`] keeps only the start a restarted test service is about: the `no wallpaper:` line of the first start of
/// [`single_app_service`] (its theme folder was not written yet) is left out, and a log of one start is kept whole.
#[test]
fn the_log_of_the_last_start_leaves_out_the_starts_before_it() {
    let first = "2026-11-30T19:56:13.324189Z  INFO sucrose: the service is starting open_portal=false pid=33128\n\
                 2026-11-30T19:56:13.353972Z  WARN sucrose::service: no wallpaper, the service waits in the tray status=Sucrose — no wallpaper: The folder of the selected theme app-recreate does not exist.\n";
    let second = "2026-11-30T19:56:13.385281Z  INFO sucrose: the service is starting open_portal=false pid=17760\n\
                  2026-11-30T19:56:14.580487Z  INFO sucrose::service: wallpaper status status=Sucrose — playing Sucrose fixture: app-recreate\n";
    let both = format!("{first}{second}");
    assert_eq!(last_start(&both), second);
    assert!(!last_start(&both).contains("no wallpaper:"));
    assert_eq!(last_start(first), first, "one start is kept whole");
    assert_eq!(last_start(""), "");
    let no_marker = "2026-11-30T19:56:13.353972Z  WARN sucrose::service: no wallpaper\n";
    assert_eq!(
        last_start(no_marker),
        no_marker,
        "a log without a start line is kept whole"
    );
}

/// A renderer whose app exits ends as a failed start so the restart budget applies (D-22): the Service log holds
/// `Application: app_wallpaper.exe has ended.` and the program is gone.
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 79 runs it"]
#[allow(clippy::print_stderr)]
fn an_application_that_exits_ends_its_renderer_as_a_failed_start() {
    const NAME: &str = "an_application_that_exits_ends_its_renderer_as_a_failed_start";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service("app-exits", "app-exits", &exe, Some("exits"));
    let pid = first_app_pid(&service, "app-exits");
    let log = wait_for_service_log(&service, "Application: app_wallpaper.exe has ended.", 40);
    for line in log.lines().filter(|line| line.contains("has ended")) {
        eprintln!("{NAME}: {line}");
    }
    assert!(wait_until_gone(pid, 3.0).is_some(), "the program that exited is gone");
    assert!(
        renderer_logs(&service).contains("the engine cannot go on, the renderer exits as a failed start"),
        "the renderer ends as a failed start: {}",
        renderer_logs(&service)
    );
}

/// The levels of the `audio level applied` lines of a renderer log, in log order.
fn applied_levels(log: &str) -> Vec<f64> {
    log.lines()
        .filter(|line| line.contains("audio level applied"))
        .filter_map(|line| field_number(line, "level"))
        .collect()
}

/// Whether `level` is the one `want` (two decimals, as the log prints it).
fn level_is(level: Option<f64>, want: f64) -> bool {
    level.is_some_and(|level| (level - want).abs() < 0.005)
}

/// Waits up to `seconds` until the last applied level of the renderer logs of every slot satisfies `done`, and returns the logs.
fn wait_for_levels(
    service: &TestService,
    seconds: u64,
    done: impl Fn(&std::collections::BTreeMap<u32, String>) -> bool,
) -> std::collections::BTreeMap<u32, String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        let by_slot = renderer_logs_by_slot(service);
        if done(&by_slot) {
            return by_slot;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the applied levels never matched: {:?}",
            by_slot
                .iter()
                .map(|(slot, log)| (*slot, applied_levels(log)))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// An Application theme that plays a tone is heard once, at the global volume, in Duplicate (PLAY-02, D-02, D-045): at a
/// WallpaperVolume of 40 the renderer that is the master gives its program's audio sessions the level 0.40 and the
/// follower gives its program 0.00 (a level, never a mute). It needs the second monitor (DISPLAY9) and plays a real, quiet
/// sound on the desktop from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays an application's sound on two monitors from a scratch data folder; plan 80 runs it"]
#[allow(clippy::print_stderr)]
fn an_application_plays_at_the_global_volume_and_its_follower_is_silent() {
    const NAME: &str = "an_application_plays_at_the_global_volume_and_its_follower_is_silent";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let slots = monitor_slots();
    if slots < 2 {
        skipped(NAME, "needs the second monitor (DISPLAY9)");
        return;
    }
    let service = TestService::start(
        "app-sound-duplicate",
        &json!({
            "Library": { "Selected": "app-sound" },
            "Engine": { "DisplayScreenType": "SameDuplicate", "WallpaperVolume": 40 },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_app_theme(&service, "app-sound", &exe, Some("sound"));
    let service = service.restart();
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"Application\""),
            "an application plays on slot {slot}: {log}"
        );
    }
    let by_slot = wait_for_levels(&service, 40, |by_slot| {
        let last = |log: &String| applied_levels(log).last().copied();
        by_slot.len() >= slots
            && by_slot.values().filter(|log| level_is(last(log), 0.4)).count() == 1
            && by_slot.values().filter(|log| level_is(last(log), 0.0)).count() == slots - 1
    });
    for (slot, log) in &by_slot {
        let role = last_role(log);
        eprintln!(
            "{NAME}: slot {slot}: role {role:?}, applied levels {:?}",
            applied_levels(log)
        );
        let last = applied_levels(log).last().copied();
        match role {
            Some("Master") => assert!(level_is(last, 0.4), "the master plays at 0.40: {log}"),
            _ => assert!(level_is(last, 0.0), "a follower is at level 0: {log}"),
        }
        assert!(!log.contains("muted=true"), "nothing is muted by a session: {log}");
    }
}

/// A silence of the sound rules is level 0 on the program's sessions and gives the sound back (PLAY-03, D-045): with
/// VolumeDesktop on the unattended run never has the desktop in front, so the program is at level 0.00; with it off
/// again the level comes back to 0.40. It plays a real, quiet sound on the desktop from a scratch data folder.
#[test]
#[ignore = "plays an application's sound on the desktop from a scratch data folder; plan 80 runs it"]
#[allow(clippy::print_stderr)]
fn a_silenced_application_is_set_to_level_zero_and_comes_back() {
    const NAME: &str = "a_silenced_application_is_set_to_level_zero_and_comes_back";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service_with(
        "app-sound-silenced",
        "app-sound",
        &exe,
        Some("sound"),
        &json!({ "WallpaperVolume": 40, "VolumeDesktop": true }),
    );
    // One renderer, on the first monitor only.
    wait_for_renderer_log(&service, "engine started engine=\"Application\"", 40);
    for (slot, log) in &renderer_logs_by_slot(&service) {
        eprintln!(
            "{NAME}: slot {slot}: {}",
            starts(log).first().copied().unwrap_or("no start")
        );
    }
    let last = |by_slot: &std::collections::BTreeMap<u32, String>| {
        by_slot
            .values()
            .next()
            .and_then(|log| applied_levels(log).last().copied())
    };
    let silent = wait_for_levels(&service, 40, |by_slot| {
        level_is(last(by_slot), 0.0)
            && by_slot
                .values()
                .any(|log| last_role(log) == Some("Master") && !applied_levels(log).is_empty())
    });
    // The rule is polled every second: the level stays 0 after the first poll.
    std::thread::sleep(std::time::Duration::from_secs(4));
    let still = renderer_logs_by_slot(&service);
    eprintln!(
        "{NAME}: silenced, applied levels {:?}",
        still.values().map(|log| applied_levels(log)).collect::<Vec<_>>()
    );
    assert!(
        level_is(last(&still), 0.0),
        "the desktop is not in front, the program is at level 0: {silent:?}"
    );

    let (mut portal, _) = PortalClient::hello(&service, None);
    portal.request(&PortalRequest::Change(SettingChange::VolumeDesktop(false)));
    let back = wait_for_levels(&service, 20, |by_slot| level_is(last(by_slot), 0.4));
    eprintln!(
        "{NAME}: back, applied levels {:?}",
        back.values().map(|log| applied_levels(log)).collect::<Vec<_>>()
    );
    assert!(
        !renderer_logs(&service).contains("muted=true"),
        "no session is ever muted"
    );
}

/// Input posted the way the renderer posts it reaches the embedded program (WAPI-07): the test posts a move, a click, the
/// wheel and a key to the program's embedded window with [`sucrose_platform::AppProcess::post_input`] (the renderer's own
/// call; no real mouse or keyboard input is made) and the test app logs what it received, with the position inside its
/// surface. It plays on the desktop from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 80 runs it"]
#[allow(clippy::print_stderr)]
fn input_posted_to_an_application_reaches_its_window() {
    use sucrose_platform::{
        AppProcess,
        input::{InputEvent, MouseButton},
    };
    const NAME: &str = "input_posted_to_an_application_reaches_its_window";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service("app-input", "app-plain", &exe, None);
    let embedded = wait_for_embedded(&service, 1, 40);
    let found = &embedded[0];
    eprintln!("{NAME}: {}", found.line);
    let rect = found.rect;
    let (x, y) = (rect[0] + 80, rect[1] + 50);
    for event in [
        InputEvent::MouseMove { x, y },
        InputEvent::Button {
            button: MouseButton::Left,
            down: true,
            x,
            y,
        },
        InputEvent::Button {
            button: MouseButton::Left,
            down: false,
            x,
            y,
        },
        InputEvent::Wheel { delta: 120, x, y },
        InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: true,
            extended: false,
        },
        InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: false,
            extended: false,
        },
    ] {
        AppProcess::post_input(found.hwnd, &event, rect);
    }
    let log = wait_for_copy(&app_log_path(&service, "app-plain"), "input key vk=65 up=true", 10);
    for line in log.lines().filter(|line| line.starts_with("input ")) {
        eprintln!("{NAME}: the program received: {line}");
    }
    for needle in [
        "input mousemove x=80 y=50",
        "input lbuttondown x=80 y=50",
        "input lbuttonup x=80 y=50",
        "input key vk=65 up=false",
        "input key vk=65 up=true",
    ] {
        assert!(log.contains(needle), "the program received {needle:?}: {log}");
    }
}

/// A Heavy pause hides an Application's window behind the picture the surface holds, never suspends the program, and the
/// resume shows the window again (PLAY-05, D-044): the Memory rule pauses at Heavy, the renderer logs `heavy pause` with a
/// held frame that has a picture and `application paused level=Heavy`, the window is hidden and the program still runs;
/// with the rule at Resume the renderer logs `application resumed` and the window is visible again. It plays on the desktop
/// from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays an application on the desktop from a scratch data folder; plan 80 runs it"]
#[allow(clippy::print_stderr)]
fn a_heavy_pause_hides_the_application_behind_its_picture() {
    use sucrose_platform::AppProcess;
    const NAME: &str = "a_heavy_pause_hides_the_application_behind_its_picture";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Application wallpapers")) {
        return;
    }
    let Some(exe) = app_exe_or_skip(NAME) else { return };
    let service = single_app_service_ruled(
        "app-heavy-pause",
        "app-plain",
        &exe,
        None,
        &json!({}),
        &rules_resume_except(&[
            ("MemoryPerformance", json!("Pause")),
            ("MemoryUsage", json!(1)),
            ("PausePerformanceType", json!("Heavy")),
        ]),
    );
    wait_for_renderer_log(&service, "engine started engine=\"Application\"", 40);
    let embedded = wait_for_embedded(&service, 1, 40);
    let found = &embedded[0];
    eprintln!("{NAME}: {}", found.line);

    // The rule acts after 5 polls; the Light step comes first, the held picture and the hiding after it.
    wait_for_renderer_log(&service, "heavy pause engine=\"Application\" frame=", 40);
    let logs = renderer_logs(&service);
    let held = logs
        .lines()
        .find(|line| line.contains("heavy pause") && line.contains("engine=\"Application\"") && line.contains("frame="))
        .expect("the held-frame line");
    eprintln!("{NAME}: {held}");
    assert!(
        field_number(held, "frame").is_some_and(|fraction| fraction >= 0.01),
        "the held frame has a picture: {held}"
    );
    assert!(
        !logs.contains("no frame captured"),
        "the desktop must not turn black: {logs}"
    );
    let paused = logs
        .lines()
        .find(|line| line.contains("application paused level=Heavy"))
        .expect("the Heavy pause of the application is logged");
    eprintln!("{NAME}: {paused}");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        !AppProcess::is_shown(found.hwnd),
        "the window is hidden behind the held picture"
    );
    let apps = app_processes();
    eprintln!("{NAME}: program still running while paused: {apps:?}");
    assert_eq!(
        apps.len(),
        1,
        "a pause never ends or suspends the program's process: {apps:?}"
    );

    let (mut portal, _) = PortalClient::hello(&service, None);
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Resume,
    }));
    wait_for_renderer_log(&service, "application resumed", 20);
    wait_for_renderer_log(&service, "held frame released", 20);
    for line in renderer_logs(&service)
        .lines()
        .filter(|line| line.contains("application resumed") || line.contains("held frame released"))
    {
        eprintln!("{NAME}: {line}");
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !AppProcess::is_shown(found.hwnd) {
        assert!(
            std::time::Instant::now() < deadline,
            "the window is visible again after the resume"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// The `from_working_copy` field of every `theme set applied` line of `log`, in log order.
fn theme_set_sources(log: &str) -> Vec<bool> {
    log.lines()
        .filter(|line| line.contains("theme set applied"))
        .filter_map(|line| {
            let value = line.split("from_working_copy=").nth(1)?;
            Some(value.starts_with("true"))
        })
        .collect()
}

/// A Use between two mpv themes shows the second theme's property set in the running renderer, without a restart
/// (D-26, D-31 gap 2): the renderer starts once, loads three sources in place and logs one `theme set applied` line per
/// Use, read from the working copy (`from_working_copy=true`) for the theme that has one and from the theme's own file or
/// the built-in set (`false`) for the theme that has none. Plan 85 runs it; plan 91 records it again.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 85 runs it"]
#[allow(clippy::print_stderr)]
fn a_use_between_two_mpv_themes_applies_the_second_themes_set() {
    const NAME: &str = "a_use_between_two_mpv_themes_applies_the_second_themes_set";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    let Some(video) = h264_video_file() else {
        skipped(
            NAME,
            "no H.264 video: make target/tone-h264/tone.mp4 with ffmpeg (plan 76) or set SUCROSE_TEST_H264_VIDEO",
        );
        return;
    };
    let service = TestService::start(
        "mpv-use-set",
        &json!({
            "Engine": { "Video": "MpvPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "gap-a", &video);
    write_video_theme(&service, "gap-b", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !(report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::MpvPlayerLive)) {
        skipped(NAME, "libmpv is not next to the executable (cargo xtask fetch-engines)");
        return;
    }

    // gap-b plays first and has no working copy; gap-a gets one while it is not playing.
    assert_eq!(use_theme(&mut portal, "gap-b"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Mpv\""), "mpv plays on slot {slot}: {log}");
    }
    portal.request(&PortalRequest::OpenProperties {
        folder: "gap-a".to_owned(),
    });
    let (view, _document) = open_properties(&portal, "gap-a");
    portal.request(&PortalRequest::ChangeProperty {
        folder: "gap-a".to_owned(),
        key: "saturation".to_owned(),
        control: json!({"type": "slider", "text": "Saturation", "min": -100, "max": 100, "step": 1, "value": -100})
            .to_string(),
    });
    let copy = service.dir.join("Properties").join(format!("gap-a{}", view.kind));
    wait_for_copy(&copy, "\"value\": -100", 30);

    // gap-a (has its copy), gap-b (none), gap-a again: each Use loads in place and replaces the set.
    for (theme, applied) in [("gap-a", 1), ("gap-b", 2), ("gap-a", 3)] {
        assert_eq!(use_theme(&mut portal, theme), UseOutcome::Applied);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !renderer_logs_by_slot(&service)
            .values()
            .all(|log| theme_set_sources(log).len() >= applied)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "no slot logged {applied} theme set line(s) after Use {theme}: {:?}",
                renderer_logs_by_slot(&service)
            );
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    for (slot, log) in &renderer_logs_by_slot(&service) {
        assert_eq!(
            starts(log).len(),
            1,
            "the renderer of slot {slot} was not started again: {log}"
        );
        assert_eq!(
            log.matches("source loaded").count(),
            3,
            "three sources loaded in place on slot {slot}: {log}"
        );
        assert_eq!(
            theme_set_sources(log),
            [true, false, true],
            "the set came from the working copy, the theme's file or the built-in set, the working copy again: {log}"
        );
        for line in log.lines().filter(|line| line.contains("theme set applied")) {
            eprintln!("{NAME}: slot {slot}: {line}");
        }
        assert!(
            !log.contains("panicked") && !log.contains("ERROR"),
            "no panic and no error on slot {slot}: {log}"
        );
    }
}

/// A Use between two libVLC themes shows the second theme's property set in the running renderer, without a restart
/// (D-26, D-31 gap 2, D-050): the renderer starts once, loads two sources in place and logs one `theme set applied` line per
/// Use, from the theme's own file or the built-in set (`from_working_copy=false`) for the theme that has no copy and from
/// the working copy (`true`) for the one that has. Plan 86 runs it; plan 91 records it again.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 86 runs it"]
#[allow(clippy::print_stderr)]
fn a_use_between_two_vlc_themes_applies_the_second_themes_set() {
    const NAME: &str = "a_use_between_two_vlc_themes_applies_the_second_themes_set";
    if !service_runs(NAME) || !needs(NAME, Need::Vlc) {
        return;
    }
    let Some(video) = h264_video_file() else {
        skipped(
            NAME,
            "no H.264 video: make target/tone-h264/tone.mp4 with ffmpeg (plan 76) or set SUCROSE_TEST_H264_VIDEO",
        );
        return;
    };
    let (_draws, service) = start_for_libvlc(
        "vlc-use-set",
        &json!({
            "Engine": { "Video": "VlcPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "gap-a", &video);
    write_video_theme(&service, "gap-b", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !(report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::VlcPlayerLive)) {
        skipped(NAME, "libVLC is not next to the executable (cargo xtask fetch-engines)");
        return;
    }

    // gap-a plays first and has no working copy: the renderer starts once.
    assert_eq!(use_theme(&mut portal, "gap-a"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Vlc\""), "libVLC plays on slot {slot}: {log}");
    }
    // gap-b has none either: the Use replaces the set from the built-in set.
    assert_eq!(use_theme(&mut portal, "gap-b"), UseOutcome::Applied);
    wait_for_theme_sets(&service, 1);
    // gap-a gets a working copy while it is not playing; the next Use reads it.
    portal.request(&PortalRequest::OpenProperties {
        folder: "gap-a".to_owned(),
    });
    let (view, _document) = open_properties(&portal, "gap-a");
    portal.request(&PortalRequest::ChangeProperty {
        folder: "gap-a".to_owned(),
        key: "saturation".to_owned(),
        control: json!({"type": "slider", "text": "Saturation", "min": -100, "max": 100, "step": 1, "value": -100})
            .to_string(),
    });
    let copy = service.dir.join("Properties").join(format!("gap-a{}", view.kind));
    wait_for_copy(&copy, "\"value\": -100", 30);
    assert_eq!(use_theme(&mut portal, "gap-a"), UseOutcome::Applied);
    wait_for_theme_sets(&service, 2);

    for (slot, log) in &renderer_logs_by_slot(&service) {
        assert_eq!(
            starts(log).len(),
            1,
            "the renderer of slot {slot} was not started again: {log}"
        );
        assert_eq!(
            log.matches("source loaded").count(),
            2,
            "two sources loaded in place on slot {slot}: {log}"
        );
        assert_eq!(
            theme_set_sources(log),
            [false, true],
            "the built-in set, then the working copy: {log}"
        );
        for line in log.lines().filter(|line| line.contains("theme set applied")) {
            eprintln!("{NAME}: slot {slot}: {line}");
        }
        assert!(
            !log.contains("panicked") && !log.contains("ERROR"),
            "no panic and no error on slot {slot}: {log}"
        );
    }
}

/// Waits until every renderer slot logged `count` `theme set applied` lines.
fn wait_for_theme_sets(service: &TestService, count: usize) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(20, 40));
    while !{
        let logs = renderer_logs_by_slot(service);
        !logs.is_empty() && logs.values().all(|log| theme_set_sources(log).len() >= count)
    } {
        assert!(
            std::time::Instant::now() < deadline,
            "no slot logged {count} theme set line(s): {:?}",
            renderer_logs_by_slot(service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// The pid of the newest renderer of every slot, from the `renderer spawned` lines of the service log.
fn renderer_pids_by_slot(service_log: &str) -> std::collections::BTreeMap<u32, u32> {
    let mut pids = std::collections::BTreeMap::new();
    for line in service_log.lines().filter(|line| line.contains("renderer spawned")) {
        if let (Some(pid), Some(slot)) = (field_number(line, "pid"), field_number(line, "slot")) {
            pids.insert(slot as u32, pid as u32);
        }
    }
    pids
}

/// WR-01: a renderer that is respawned reads the working copy the editor made after the renderer started. mpv plays a
/// theme with no copy, one `ChangeProperty` makes the copy, every renderer process is killed (the supervisor restarts it
/// from the stored assignment) and the second start of each slot reads the copy. Plan 86 runs it.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 86 runs it"]
#[allow(clippy::print_stderr)]
fn a_restarted_renderer_starts_from_the_working_copy_made_after_its_start() {
    const NAME: &str = "a_restarted_renderer_starts_from_the_working_copy_made_after_its_start";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    let Some(video) = h264_video_file() else {
        skipped(
            NAME,
            "no H.264 video: make target/tone-h264/tone.mp4 with ffmpeg (plan 76) or set SUCROSE_TEST_H264_VIDEO",
        );
        return;
    };
    let service = TestService::start(
        "mpv-respawn-copy",
        &json!({
            "Engine": { "Video": "MpvPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[]),
        }),
    );
    write_video_theme(&service, "gap-a", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !(report.playable.contains(&WallpaperType::Video) && engine_ready(&report, EngineType::MpvPlayerLive)) {
        skipped(NAME, "libmpv is not next to the executable (cargo xtask fetch-engines)");
        return;
    }

    assert_eq!(use_theme(&mut portal, "gap-a"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        eprintln!("{NAME}: slot {slot}: {}", starts(log)[0]);
        assert!(
            !log.contains("properties from working copy"),
            "the first start has no copy: {log}"
        );
    }
    // The editor makes the copy while the renderers run.
    portal.request(&PortalRequest::OpenProperties {
        folder: "gap-a".to_owned(),
    });
    let (view, _document) = open_properties(&portal, "gap-a");
    portal.request(&PortalRequest::ChangeProperty {
        folder: "gap-a".to_owned(),
        key: "saturation".to_owned(),
        control: json!({"type": "slider", "text": "Saturation", "min": -100, "max": 100, "step": 1, "value": -100})
            .to_string(),
    });
    let copy = service.dir.join("Properties").join(format!("gap-a{}", view.kind));
    wait_for_copy(&copy, "\"value\": -100", 30);

    // Every renderer ends without being asked to: the supervisor starts it again from the stored assignment.
    let pids = renderer_pids_by_slot(&service_log(&service));
    assert_eq!(pids.len(), monitor_slots(), "one renderer per slot: {pids:?}");
    for (slot, pid) in &pids {
        eprintln!("{NAME}: killing the renderer {pid} of slot {slot}");
        kill_process(*pid);
    }
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 2) {
        eprintln!("{NAME}: slot {slot}: {}", starts(log)[1]);
        let first_copy = log
            .lines()
            .position(|line| line.contains("properties from working copy"))
            .unwrap_or_else(|| panic!("the second start of slot {slot} did not read the copy: {log}"));
        let first_start = log
            .lines()
            .position(|line| line.contains("engine started"))
            .expect("a first start");
        assert!(
            first_copy > first_start,
            "the copy was read by the second start, not the first: {log}"
        );
        assert!(
            !log.contains("panicked") && !log.contains("ERROR"),
            "no panic and no error on slot {slot}: {log}"
        );
    }
}

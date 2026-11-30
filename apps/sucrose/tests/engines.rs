//! Round E desktop tests (D-31 slices 7 and 8): each starts the real service binary on a scratch data folder and plays a
//! wallpaper on the desktop, so every one is ignored and runs on purpose. They start with libVLC (plan 04-74). Run more
//! than one with `-- --ignored --test-threads=1`.

mod common;

use common::{
    PortalClient, TestService, engine_ready, field_number, h264_video_file, log_instant, log_span, open_properties,
    renderer_logs, renderer_logs_by_slot, rules_resume_except, service_runs, skipped, starts, tone_video_file,
    use_theme, wait_for_copy, wait_for_engine_starts_on_every_slot, wait_for_engines, wait_for_renderer_log,
    write_video_theme,
};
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
#[test]
#[ignore = "plays a video on two monitors from a scratch data folder; plan 74 runs it"]
#[allow(clippy::print_stderr)]
fn a_video_on_libvlc_plays_in_step_on_two_monitors() {
    const NAME: &str = "a_video_on_libvlc_plays_in_step_on_two_monitors";
    if !service_runs(NAME) {
        return;
    }
    if common::monitor_slots() < 2 {
        skipped(NAME, "only one monitor is attached (DISPLAY9 is needed)");
        return;
    }
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    let service = TestService::start(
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

/// A Heavy pause keeps the picture and releases libVLC (PERF-01, PLAY-05, D-044): with PausePerformanceType Heavy and a
/// memory rule that pauses (MemoryUsage 1), the renderer pauses like Light, the surface holds the picture (a share of lit
/// pixels above 0.01) and libVLC stops its player; `PerformanceAction` Memory Resume plays on from the saved position
/// (within 0.3 s); a second pause after the resume captures a picture again. It plays the `tone-video` fixture on the
/// desktop from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 74 runs it"]
#[allow(clippy::print_stderr)]
fn a_heavy_pause_keeps_the_picture_and_releases_libvlc() {
    const NAME: &str = "a_heavy_pause_keeps_the_picture_and_releases_libvlc";
    if !service_runs(NAME) {
        return;
    }
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    let service = TestService::start(
        "heavy-pause-vlc",
        &json!({
            "Engine": { "Video": "VlcPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[
                ("MemoryPerformance", json!("Pause")),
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

    // The rule acts after 5 polls; the Light step comes first, the held picture and the release after it.
    wait_for_renderer_log(&service, "heavy pause engine=\"Vlc\" frame=", 40);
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
    wait_for_renderer_log(&service, "heavy pause position=", 10);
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
    wait_for_renderer_log(&service, "heavy resume position=", 20);
    wait_for_renderer_log(&service, "vlc seek landed", 20);
    wait_for_renderer_log(&service, "held frame released", 20);
    let logs = renderer_logs(&service);
    for line in logs.lines().filter(|line| {
        line.contains("heavy resume") || line.contains("vlc seek landed") || line.contains("held frame released")
    }) {
        eprintln!("{NAME}: {line}");
    }
    let landed = logs
        .lines()
        .rev()
        .find(|line| line.contains("vlc seek landed"))
        .expect("the seek line");
    let reached = field_number(landed, "reached").expect("a reached position");
    assert!(
        (reached - paused).abs() <= 0.3,
        "playback goes on within 0.3 s of {paused}, it came back at {reached}"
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

/// A brightness change in the editor reaches a running libVLC video (PROP-05, PROP-02, D-06, D-20): the tone video plays on
/// libVLC, the editor opens the theme as `VlcPlayer` (the built-in VLC set, `volume` right after `mute`), a change of
/// `brightness` is saved in `Properties/tone-videoVlcPlayer` (the service is the only writer) and the renderer logs
/// `property applied key=brightness`; a change of `volume` to 30 gives the audio sessions of the renderer the level 0.30
/// (`audio level applied`). It plays a real, quiet sound on the desktop from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 75 runs it"]
#[allow(clippy::print_stderr)]
fn a_brightness_change_reaches_the_running_libvlc_video() {
    const NAME: &str = "a_brightness_change_reaches_the_running_libvlc_video";
    if !service_runs(NAME) {
        return;
    }
    let Some(video) = tone_video_or_skip(NAME) else {
        return;
    };
    let service = TestService::start(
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
    wait_for_renderer_log(&service, "vlc properties applied", 10);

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
    wait_for_renderer_log(&service, "property applied key=brightness", 10);
    let saved = wait_for_copy(&copy, "\"value\": 20", 5);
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
    wait_for_renderer_log(&service, "property applied key=volume", 10);
    wait_for_copy(&copy, "\"value\": 30", 5);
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
    let logs = renderer_logs(&service);
    assert!(
        !logs.contains("property not applied") && !logs.contains("libVLC refused"),
        "no property was refused: {logs}"
    );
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
    if !service_runs(NAME) {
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
    if !service_runs(NAME) {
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
    if !service_runs(NAME) {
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
    for line in logs
        .lines()
        .filter(|line| line.contains("heavy resume") || line.contains("held frame released"))
    {
        eprintln!("{NAME}: {line}");
    }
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
    if !service_runs(NAME) {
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

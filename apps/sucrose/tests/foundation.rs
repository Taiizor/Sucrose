//! Phase 5 Round A against the real service binary (D-033): the Portal as a client of the foundation changes. Each test
//! starts `sucrose` on its own scratch folder, so it never meets another test's service or the user's own.

mod common;

use std::time::{Duration, Instant};

use common::{
    ANSWER_TIMEOUT, Need, PortalClient, TestService, engine_ready, needs, service_log, service_runs, skipped,
    tone_video_file, use_theme, wait_for_engine_starts_on_every_slot, wait_for_engines, wait_for_service_log,
    write_video_theme,
};
use serde_json::json;
use sucrose_core::{settings::EngineType, theme::WallpaperType};
use sucrose_ipc::portal::{PortalEvent, PortalRequest, SettingChange, UseOutcome};

#[test]
fn a_culture_change_is_saved_and_broadcast() {
    if !service_runs("a_culture_change_is_saved_and_broadcast") {
        return;
    }
    let service = TestService::start("culture", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = first else {
        panic!("the first event is not a Welcome: {first:?}");
    };
    assert_eq!(
        settings.culture, None,
        "no language is stored in a fresh scratch folder"
    );

    // A lowercase code is stored and broadcast in the legacy form, two capital letters.
    portal.request(&PortalRequest::Change(SettingChange::Culture(Some("de".to_owned()))));

    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Changed(SettingChange::Culture(Some("DE".to_owned()))))
    );
    assert_eq!(service.settings_file()["General"]["Culture"], "DE");

    // A code outside the 25 languages is refused and the file keeps the language.
    let unknown = SettingChange::Culture(Some("xx".to_owned()));
    portal.request(&PortalRequest::Change(unknown.clone()));

    let Some(PortalEvent::Rejected { change, .. }) = portal.next_event() else {
        panic!("an unknown language is not answered Rejected");
    };
    assert_eq!(change, unknown);
    assert_eq!(service.settings_file()["General"]["Culture"], "DE");
    drop(portal);

    // The stored language is what the next Portal is told in its Welcome.
    let service = service.restart();
    let (_portal, event) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = event else {
        panic!("the first event is not a Welcome: {event:?}");
    };
    assert_eq!(settings.culture.as_deref(), Some("DE"));
}

#[test]
fn welcome_carries_the_user_agent() {
    if !service_runs("welcome_carries_the_user_agent") {
        return;
    }
    // A sample agent in the pattern the server checks; never the value of anyone's own settings.
    const CUSTOM: &str = "Sucrose/9.9.9 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit";
    let service = TestService::start("user-agent", &json!({ "General": { "UserAgent": CUSTOM } }));
    let (_portal, first) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = first else {
        panic!("the first event is not a Welcome: {first:?}");
    };

    assert_eq!(settings.user_agent, CUSTOM);
}

/// The time of day of a log line, in microseconds: the line starts with the RFC 3339 time the default
/// `tracing_subscriber::fmt` timer writes (`2026-12-03T23:00:33.443181Z`).
fn micros_of_day(line: &str) -> Option<u64> {
    let time = line.split_whitespace().next()?.split_once('T')?.1.trim_end_matches('Z');
    let (clock, fraction) = time.split_once('.')?;
    let mut parts = clock.split(':').map(|part| part.parse::<u64>());
    let (hours, minutes, seconds) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
    // Six digits are microseconds; a timer with fewer or more digits is scaled to them.
    let digits: String = fraction.chars().take(6).collect();
    let micros = format!("{digits:0<6}").parse::<u64>().ok()?;
    Some(((hours * 60 + minutes) * 60 + seconds) * 1_000_000 + micros)
}

/// The log line that holds `first` and the first line after it that holds `second`, once both are in the service log (the
/// log is written by a non-blocking worker, so a line may arrive a moment after the event it reports).
fn two_lines_in_order(service: &TestService, first: &str, second: &str) -> Option<(String, String)> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let log = service_log(service);
        let mut lines = log.lines();
        if let Some(earlier) = lines.find(|line| line.contains(first))
            && let Some(later) = lines.find(|line| line.contains(second))
        {
            return Some((earlier.to_owned(), later.to_owned()));
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[allow(clippy::print_stderr)]
fn a_culture_change_relabels_the_tray_within_a_second() {
    if !service_runs("a_culture_change_relabels_the_tray_within_a_second") {
        return;
    }
    // The tray is shown, as tests/portal.rs does for its tray tests. English is stored, so the service starts in English
    // whatever the OS language is: on a German machine it would start in German otherwise, and the change below would
    // change nothing.
    let service = TestService::start(
        "culture-tray",
        &json!({ "General": { "AppVisible": true, "Culture": "EN" } }),
    );
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    portal.request(&PortalRequest::Change(SettingChange::Culture(Some("DE".to_owned()))));

    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Changed(SettingChange::Culture(Some("DE".to_owned()))))
    );
    // Only the change can write this line (the start wrote `code="en" source=settings`), so the relabel that follows it
    // is the one the change caused.
    let (applied, updated) = two_lines_in_order(
        &service,
        "service language applied code=\"de\" source=settings",
        "tray menu updated locale=\"de\"",
    )
    .expect("the service log holds the language line and then the relabel line");
    eprintln!("{applied}");
    eprintln!("{updated}");
    let (applied_at, updated_at) = (
        micros_of_day(&applied).expect("the language line starts with a time"),
        micros_of_day(&updated).expect("the relabel line starts with a time"),
    );
    // A midnight between the two lines is one day later.
    let apart = (updated_at + 86_400_000_000 - applied_at) % 86_400_000_000;
    assert!(
        apart < 1_000_000,
        "the menu was relabelled {apart} microseconds after the language changed"
    );
}

/// What the OS says the whole system holds: bit 0x1 is "system required" and bit 0x2 "display required".
const SYSTEM_AND_DISPLAY: u32 = 0x3;

/// The state [`SYSTEM_AND_DISPLAY`] describes: the execution state Windows reports, and on macOS, which has none, the bits of
/// Sucrose's own power assertions ([`power_assertions`]). `None` where neither can be read.
fn execution_state(platform: &dyn sucrose_platform::Platform) -> Option<u32> {
    if cfg!(target_os = "macos") {
        return Some(power_assertions());
    }
    platform.system_execution_state()
}

/// The bits of the power assertions `pmset -g assertions` lists for a process named `sucrose` (the service and its
/// renderers) or under the reason the platform layer gives: an assertion that keeps the display on keeps the system awake
/// too (both bits), one that only keeps the system awake is bit 0x1. An assertion another program holds is not counted,
/// the one `coreaudiod` takes while sound plays among them. It prints what it lists, so a failed run shows it.
#[allow(clippy::print_stderr)]
fn power_assertions() -> u32 {
    let output = std::process::Command::new("/usr/bin/pmset")
        .args(["-g", "assertions"])
        .output()
        .expect("pmset runs");
    assert!(output.status.success(), "pmset failed: {}", output.status);
    let mut state = 0;
    for line in String::from_utf8_lossy(&output.stdout).lines().map(str::trim) {
        let own = line.contains("(sucrose)") || line.contains("Sucrose: a wallpaper is playing");
        if !line.starts_with("pid ") || !own {
            continue;
        }
        eprintln!("pmset: {line}");
        if line.contains("PreventUserIdleDisplaySleep") {
            state |= SYSTEM_AND_DISPLAY;
        } else if line.contains("PreventUserIdleSystemSleep") {
            state |= 0x1;
        }
    }
    state
}

/// Stay Awake holds the system and the display awake while a wallpaper plays, and a service started with the setting off holds
/// nothing (DESK-11, D-008). It plays the `tone-video` fixture on the desktop from a scratch data folder, so it runs on
/// purpose. The execution state it reads is the sum of every program's request, so it reads a baseline before the wallpaper
/// plays and fails when another program already holds the system or the display awake: only on a quiet machine does the state
/// with the setting on prove the service's request and the state with it off prove that nothing is held. It prints the three
/// states for the plan's summary.
///
/// It never toggles Stay Awake through the Portal. Since 05-84 an accepted Stay Awake change makes the service ask the elevated
/// helper for the power override, which raises the OS's permission prompt, runs powercfg and writes HKLM; no automated test may do
/// that (D-065). So the third state comes from a second scratch service that starts with the setting off and plays the same
/// theme, after the first one ended (Windows ends a process's request with the process). That the module is dropped when the
/// setting goes off stays proven in the service's own tests, `keep_awake::tests::keep_awake_does_not_exist_while_the_setting_is_off`
/// and `keep_awake::tests::keep_awake_follows_the_setting_and_the_wallpapers`.
///
/// On macOS the states are read from the power assertions ([`execution_state`]).
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 05-18 runs it"]
#[allow(clippy::print_stderr)]
fn stay_awake_holds_while_a_wallpaper_plays() {
    const NAME: &str = "stay_awake_holds_while_a_wallpaper_plays";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    let Some(video) = tone_video_file() else {
        skipped(
            NAME,
            "no tone video: run cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force first",
        );
        return;
    };
    let platform = sucrose_platform::current();
    if !platform.capabilities().keep_awake {
        skipped(NAME, "this OS has no keep awake request");
        return;
    }
    if execution_state(platform.as_ref()).is_none() {
        skipped(NAME, "this OS has no system execution state to read");
        return;
    }
    let service = TestService::start(
        "stay-awake",
        &json!({ "Engine": { "Video": "MpvPlayerLive", "StayAwake": true, "WallpaperLoop": true } }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Video) || !engine_ready(&report, EngineType::MpvPlayerLive) {
        skipped(NAME, "libmpv is not installed next to the executable");
        return;
    }
    // Nothing plays yet: the module exists (the setting is on) and holds nothing.
    wait_for_service_log(&service, "module started name=\"keep awake\"", 60);
    assert!(
        !service_log(&service).contains("keep awake held"),
        "nothing is held before a wallpaper plays"
    );
    // The baseline: with both bits clear now, a bit that is set later is the service's own request.
    let before = execution_state(platform.as_ref()).expect("the system execution state can be read");
    eprintln!("{NAME}: setting on, nothing playing: system execution state 0x{before:x}");
    assert_eq!(
        before & SYSTEM_AND_DISPLAY,
        0,
        "another program already holds the system or the display awake (0x{before:x}): the check cannot tell its \
         request from the service's; close it and run again"
    );

    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    wait_for_service_log(&service, "keep awake held", 60);
    let on = execution_state(platform.as_ref()).expect("the system execution state can be read");
    eprintln!("{NAME}: setting on, wallpaper playing: system execution state 0x{on:x}");
    assert_eq!(
        on & SYSTEM_AND_DISPLAY,
        SYSTEM_AND_DISPLAY,
        "the system and the display are held while the wallpaper plays: 0x{on:x}"
    );

    // The first service ends with its request. The second one starts with the setting off and plays the same theme.
    drop(portal);
    drop(service);
    let off_service = TestService::start(
        "stay-awake-off",
        &json!({ "Engine": { "Video": "MpvPlayerLive", "StayAwake": false, "WallpaperLoop": true } }),
    );
    write_video_theme(&off_service, "tone-video", &video);
    let (mut off_portal, _) = PortalClient::hello(&off_service, None);
    let off_report = wait_for_engines(&off_portal);
    assert!(
        engine_ready(&off_report, EngineType::MpvPlayerLive),
        "libmpv was ready for the first service and is for the second"
    );
    assert_eq!(use_theme(&mut off_portal, "tone-video"), UseOutcome::Applied);
    wait_for_engine_starts_on_every_slot(&off_service, 1);
    let off = execution_state(platform.as_ref()).expect("the system execution state can be read");
    eprintln!("{NAME}: setting off, wallpaper playing: system execution state 0x{off:x}");
    // The bits were clear before the first wallpaper played, so they stay clear while this one plays with the setting off:
    // the video asks the OS for nothing itself.
    assert_eq!(
        off & SYSTEM_AND_DISPLAY,
        0,
        "nothing holds the system and the display while the wallpaper plays with the setting off: 0x{off:x}"
    );
    let log = service_log(&off_service);
    assert!(
        !log.contains("module started name=\"keep awake\""),
        "no keep awake module exists while the setting is off"
    );
    assert!(
        !log.contains("power override requested"),
        "a start with the setting off asks for no power override"
    );
    assert_eq!(
        off_service.settings_file()["Engine"]["StayAwake"],
        false,
        "the stored setting stays off"
    );
}

/// The state of the desktop icons is reported to a Portal and never changed by a read or by a service start (DESK-08). This
/// test only reads: it never sends a change, so the icons of the machine it runs on keep the state they had.
#[test]
fn desktop_icons_state_is_reported_without_a_change() {
    const NAME: &str = "desktop_icons_state_is_reported_without_a_change";
    if !service_runs(NAME) {
        return;
    }
    let platform = sucrose_platform::current();
    let service = TestService::start("desktop-icons-read", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");
    let before = platform.desktop_icons_visible();

    for _ in 0..2 {
        portal.request(&PortalRequest::GetDesktopIcons);
        let answer = portal.wait_for(
            "DesktopIcons answer to GetDesktopIcons",
            ANSWER_TIMEOUT,
            |event| match event {
                PortalEvent::DesktopIcons { visible, failed } => Some((visible, failed)),
                _ => None,
            },
        );
        assert_eq!(
            answer,
            (before, false),
            "the answer is the state of the desktop, read, with no failure"
        );
    }
    assert_eq!(
        platform.desktop_icons_visible(),
        before,
        "asking changed nothing on the desktop"
    );
    let log = service_log(&service);
    assert!(
        !log.contains("desktop icons set") && !log.contains("desktop icons not changed"),
        "a service that was only asked never tried to change the icons: {log}"
    );
}

#[test]
fn the_time_of_a_log_line_is_read_in_microseconds() {
    assert_eq!(
        micros_of_day("2026-12-03T23:00:33.443181Z  INFO sucrose::i18n: x"),
        Some(((23 * 60) * 60 + 33) * 1_000_000 + 443_181)
    );
    assert_eq!(micros_of_day("2026-12-03T00:00:01.5Z INFO"), Some(1_500_000));
    assert_eq!(micros_of_day("no time here"), None);
}

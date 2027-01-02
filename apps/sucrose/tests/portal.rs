//! The real service binary as a Portal client (D-033). Each test starts `sucrose` on its own scratch folder, so it
//! never meets another test's service or the user's own.

mod common;

use std::{collections::BTreeMap, path::PathBuf};

use common::{
    ANSWER_TIMEOUT, EVENT_TIMEOUT, EXIT_TIMEOUT, Need, OS_WEB_VIEW_CLOSED, OS_WEB_VIEW_ENGINE, PortalClient,
    TestService, TreeAudio, copy_fixture_library, copy_web_fixture, launch_reply, needs, open_properties, os_secs,
    read_tone, read_tree_audio, readings::devtools_end_problem, service_runs, skipped, start_for_libvlc, use_theme,
    wait_for_engines, wait_for_quieter, write_gif_theme,
};
use serde_json::{Value, json};
use sucrose_core::{
    library::scan,
    settings::{
        DisplayScreenType, EngineType, FullScreenAction, PauseKind, RuleCondition, ScreenArea, Stretch, ThemeMode,
    },
    theme::{WallpaperType, check_selected},
    version::app_version,
};
use sucrose_ipc::{
    connect,
    portal::{
        EngineReportView, EngineState, EngineStateView, FallbackView, HintView, Launch, LaunchReply, MaintainReport,
        MoveOutcome, MoveRefusal, PORTAL_PROTOCOL_VERSION, PortalEvent, PortalPage, PortalRequest, PropertyFileOutcome,
        RestoreSourceView, RuleState, RuntimeState, SettingChange, StartupInfo, StartupMode, SystemActionView,
        SystemFailureView, SystemOutcomeView, SystemResultView, SystemSizesView, UseOutcome, UseRefusal,
    },
    protocol::ToService,
    service_endpoint_for,
};

#[test]
fn welcome_carries_the_settings_view() {
    if !service_runs("welcome_carries_the_settings_view") {
        return;
    }
    let service = TestService::start(
        "welcome",
        &json!({ "Portal": { "LibraryPagination": 17, "ThemeMode": "Dark" } }),
    );

    let (_portal, first) = PortalClient::hello(&service, None);

    let PortalEvent::Welcome { settings, runtime } = first else {
        panic!("the first event is not a Welcome: {first:?}");
    };
    assert_eq!(settings.library_pagination, 17);
    assert_eq!(settings.theme_mode, ThemeMode::Dark);
    assert!(!settings.app_visible);
    assert_eq!(runtime.selected, None);
    assert!(!runtime.running);
    assert!(!runtime.tray_visible);
}

#[test]
fn the_engine_report_follows_the_welcome_and_comes_again_on_request() {
    if !service_runs("the_engine_report_follows_the_welcome_and_comes_again_on_request") {
        return;
    }
    let service = TestService::start("engines", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    let report = wait_for_engines(&portal);

    assert_eq!(report.engines.len(), 7, "{report:?}");
    // libVLC is in the build since plan 04-72: Ready when its vlc folder is next to the executable, Missing otherwise.
    assert!(
        report
            .engines
            .iter()
            .any(|engine| engine.engine == EngineType::VlcPlayerLive
                && matches!(engine.state, EngineState::Ready { .. } | EngineState::Missing { .. })),
        "libVLC is in this build: {report:?}"
    );
    // The built-in video player is part of the executable: Media Foundation on Windows (plan 04-76), which has no version,
    // and AVFoundation on macOS (plan 06-43), which carries the system's (06-CONTEXT D-20).
    let video_player = |state: &EngineState| {
        if sucrose_engine_mf::BUILT {
            *state == EngineState::Ready { version: None }
        } else if sucrose_engine_avf::BUILT {
            matches!(state, EngineState::Ready { version: Some(version) } if !version.is_empty())
        } else {
            *state == EngineState::Unsupported { architecture: false }
        }
    };
    assert!(
        report
            .engines
            .iter()
            .any(|engine| engine.engine == EngineType::NebulaLive && video_player(&engine.state)),
        "the built-in video player is Ready where it is built: {report:?}"
    );
    assert!(report.fallbacks.is_empty(), "nothing plays, so no fallback: {report:?}");

    portal.request(&PortalRequest::DetectEngines);

    assert_eq!(wait_for_engines(&portal), report);
}

#[test]
fn memory_reports_arrive_while_connected() {
    if !service_runs("memory_reports_arrive_while_connected") {
        return;
    }
    let service = TestService::start("memory", &json!({}));
    let (portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");
    let started = std::time::Instant::now();

    let mut reports = Vec::new();
    portal.wait_for("second Memory report", EVENT_TIMEOUT, |event| {
        if let PortalEvent::Memory(report) = event {
            reports.push(report);
        }
        (reports.len() == 2).then_some(())
    });

    assert!(
        started.elapsed() < std::time::Duration::from_secs(3),
        "two reports took {:?}",
        started.elapsed()
    );
    for report in &reports {
        assert!(report.service > 0, "the service figure is above 0: {report:?}");
        assert!(
            report.renderers.is_empty(),
            "no wallpaper plays, so no renderer: {report:?}"
        );
        assert!(
            report.portal > 0,
            "the Portal (this test process) is counted: {report:?}"
        );
    }
}

/// Reads events until a Runtime with this tray state arrives, skipping the others (Memory and the like).
#[track_caller]
fn wait_for_tray(portal: &PortalClient, visible: bool) {
    let what = format!("Runtime with tray_visible {visible}");
    portal.wait_for(&what, std::time::Duration::from_secs(20), |event| match event {
        PortalEvent::Runtime(runtime) if runtime.tray_visible == visible => Some(()),
        _ => None,
    });
}

#[test]
fn the_tray_follows_the_notification_area_switch_live() {
    if !service_runs("the_tray_follows_the_notification_area_switch_live") {
        return;
    }
    let service = TestService::start("tray-live", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { runtime, .. } = first else {
        panic!("the first event is not a Welcome: {first:?}");
    };
    assert!(!runtime.tray_visible, "AppVisible is false: no tray at start");

    portal.request(&PortalRequest::Change(SettingChange::AppVisible(true)));
    wait_for_tray(&portal, true);

    // The tray is removed again, so no icon is left behind when the service is killed at the end of the test.
    portal.request(&PortalRequest::Change(SettingChange::AppVisible(false)));
    wait_for_tray(&portal, false);
    assert_eq!(service.settings_file()["General"]["AppVisible"], false);
}

#[test]
fn quick_toggles_leave_the_state_of_the_last_value() {
    if !service_runs("quick_toggles_leave_the_state_of_the_last_value") {
        return;
    }
    let mut service = TestService::start("tray-quick", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    for visible in [true, false, true, false] {
        portal.request(&PortalRequest::Change(SettingChange::AppVisible(visible)));
    }
    let mut changed = 0;
    portal.wait_for(
        "answer to the last of 4 changes",
        std::time::Duration::from_secs(20),
        |event| {
            if matches!(event, PortalEvent::Changed(SettingChange::AppVisible(_))) {
                changed += 1;
            }
            (changed == 4).then_some(())
        },
    );
    assert_eq!(service.settings_file()["General"]["AppVisible"], false);
    drop(portal);

    // With the tray hidden and nothing to play, the service ends once the Portal is gone (D-13); that only happens when
    // the tray ended as the last value says.
    assert!(
        service.exits_within(EXIT_TIMEOUT),
        "the tray ended visible although the last value hides it: {}",
        service_log(&service)
    );
}

#[test]
fn a_second_portal_is_told_the_first_is_open_and_the_first_is_focused() {
    if !service_runs("a_second_portal_is_told_the_first_is_open_and_the_first_is_focused") {
        return;
    }
    let service = TestService::start("second", &json!({}));
    let (first, first_event) = PortalClient::hello_as(&service, 1001, None);
    assert!(matches!(first_event, PortalEvent::Welcome { .. }), "{first_event:?}");

    let (mut second, second_event) = PortalClient::hello_as(&service, 1002, Some(PortalPage::General));

    assert_eq!(second_event, PortalEvent::AlreadyOpen { existing_pid: 1001 });
    // The first one is focused once the second has passed on the foreground right, not before.
    second
        .connection()
        .send(&ToService::Launch(Launch::ForegroundGranted {
            page: Some(PortalPage::General),
        }))
        .expect("the grant is sent");
    assert_eq!(
        first.next_event(),
        Some(PortalEvent::Focus {
            page: Some(PortalPage::General)
        })
    );
}

#[test]
fn a_launch_with_a_portal_registered_gets_portal_running() {
    if !service_runs("a_launch_with_a_portal_registered_gets_portal_running") {
        return;
    }
    let service = TestService::start("launch", &json!({}));
    let (_portal, first_event) = PortalClient::hello_as(&service, 1001, None);
    assert!(matches!(first_event, PortalEvent::Welcome { .. }), "{first_event:?}");

    let mut launcher = service.connect().expect("the service accepts a launcher");
    launcher
        .send(&ToService::Launch(Launch::OpenPortal { page: None }))
        .expect("the request is sent");

    assert_eq!(launch_reply(&launcher), LaunchReply::PortalRunning { pid: 1001 });
}

#[test]
fn a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves() {
    if !service_runs("a_service_with_the_tray_hidden_and_nothing_to_play_exits_when_its_only_portal_leaves") {
        return;
    }
    let mut service = TestService::start("exit-hidden", &json!({}));
    let (portal, event) = PortalClient::hello_as(&service, 1001, None);
    assert!(matches!(event, PortalEvent::Welcome { .. }), "{event:?}");
    assert!(
        !service.exits_within(std::time::Duration::from_millis(500)),
        "the service stays while the Portal is connected"
    );
    drop(portal);

    assert!(
        service.exits_within(EXIT_TIMEOUT),
        "nothing needs the service any more, it exits: {}",
        service_log(&service)
    );
}

#[test]
fn a_service_with_the_tray_visible_stays_when_its_only_portal_leaves() {
    if !service_runs("a_service_with_the_tray_visible_stays_when_its_only_portal_leaves") {
        return;
    }
    let mut service = TestService::start("stay-visible", &json!({ "General": { "AppVisible": true } }));
    let (portal, event) = PortalClient::hello_as(&service, 1001, None);
    assert!(matches!(event, PortalEvent::Welcome { .. }), "{event:?}");
    drop(portal);

    assert!(
        !service.exits_within(std::time::Duration::from_secs(2)),
        "the tray keeps the service until Exit"
    );
}

/// A process this test started, ended and waited for when dropped, so no test leaves one behind.
struct OwnedProcess(std::process::Child);

impl OwnedProcess {
    /// A process that stands in for a Portal's own process: `cmd /c pause` reading a pipe nobody writes, so it waits without using the
    /// CPU until it is ended.
    fn stand_in() -> Self {
        let child = std::process::Command::new("cmd")
            .args(["/d", "/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the stand-in process starts");
        Self(child)
    }

    fn id(&self) -> u32 {
        self.0.id()
    }

    /// Whether the process has ended by itself.
    fn has_ended(&mut self) -> bool {
        self.0.try_wait().expect("the process can be polled").is_some()
    }

    fn end(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for OwnedProcess {
    fn drop(&mut self) {
        self.end();
    }
}

/// A Portal as its link behaves at a Close: says `PortalHello` as process `pid`, reads the service's events on a thread of its own
/// and ends its connection the moment the service tells it to close (`sucrose-portal` ipc.rs `serve`: both handles are dropped
/// there, before the window has quit). `PortalClient` keeps a second handle on its reader thread until the next event, which a
/// closing service never sends, so it cannot show this. The receiver hears once the connection was ended.
fn portal_that_leaves_at_close(service: &TestService, pid: u32) -> std::sync::mpsc::Receiver<()> {
    let mut connection = service.connect().expect("the service accepts the Portal");
    connection
        .send(&ToService::PortalHello {
            portal_protocol_version: PORTAL_PROTOCOL_VERSION,
            pid,
            page: None,
        })
        .expect("the PortalHello is sent");
    let first: PortalEvent = connection.recv().expect("the service answers the PortalHello");
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");
    let (left, gone) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(event) = connection.recv::<PortalEvent>() {
            if event == PortalEvent::Close {
                break;
            }
        }
        drop(connection);
        let _ = left.send(());
    });
    gone
}

/// A service with no wallpaper and no Portal ends a few milliseconds after it took the setup's close request. The setup has its
/// answer all the same: the end of the process waits until the connection's thread wrote it (CI runs 51698067987 and
/// 51793481297, where the connection ended first).
#[test]
fn the_setup_close_is_answered_when_nothing_is_left_to_close() {
    let test = "the_setup_close_is_answered_when_nothing_is_left_to_close";
    if !service_runs(test) {
        return;
    }
    let mut service = TestService::start("setup-close-answer", &json!({}));
    let mut setup = service.connect().expect("the service accepts the setup");
    setup
        .send(&ToService::Launch(Launch::CloseForUpdate))
        .expect("the request is sent");
    let reply: LaunchReply = setup
        .recv()
        .unwrap_or_else(|error| panic!("no answer: {error}\n{}", service_log(&service)));
    assert_eq!(reply, LaunchReply::Closing);
    assert!(
        service.exits_within(std::time::Duration::from_secs(10)),
        "the service did not close: {}",
        service_log(&service)
    );
}

/// The setup's close request (05-103) closes the Portal and then the service. A Portal ends its connection as soon as it reads the
/// Close (its link does, before its window has quit), so the service waits for the Portal's process, not for its connection: a service
/// that exited at the disconnect left the compact Update window running, and the setup waited its 10 s and terminated it (debug
/// session update-window-outlives-close). The Portal here is this test, and the process it names in its hello is a stand-in that runs
/// until the test ends it.
#[test]
fn the_setup_close_waits_for_the_portal_process_not_for_its_connection() {
    let test = "the_setup_close_waits_for_the_portal_process_not_for_its_connection";
    if !service_runs(test) || !needs(test, Need::Windows("the setup")) {
        return;
    }
    let mut service = TestService::start("setup-close-portal-process", &json!({}));
    let mut portal_process = OwnedProcess::stand_in();
    let portal_left = portal_that_leaves_at_close(&service, portal_process.id());

    // The setup's request, on a connection of its own, as the setup's Closing stage sends it.
    let mut setup = service.connect().expect("the service accepts the setup");
    setup
        .send(&ToService::Launch(Launch::CloseForUpdate))
        .expect("the request is sent");
    let reply: LaunchReply = setup.recv().expect("the service answers the setup");
    assert_eq!(reply, LaunchReply::Closing);

    // The Portal reads the Close and ends its connection at once; its process goes on for a while.
    portal_left
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the Portal was told to close and left");
    assert!(
        !service.exits_within(std::time::Duration::from_millis(800)),
        "the service exited while its Portal's process still ran: {}",
        service_log(&service)
    );

    // The end of the process lets the service go, before the close grace (2 s) would have decided.
    portal_process.end();
    assert!(
        service.exits_within(EXIT_TIMEOUT),
        "the service did not exit after its Portal's process ended: {}",
        service_log(&service)
    );
    let log = service_log(&service);
    assert!(log.contains("the Portal process ended"), "{log}");
    // The exit followed the process end, not the close grace: the grace's own lines are absent.
    assert!(
        log.contains("the renderers ended and the Portal is gone, the service exits"),
        "{log}"
    );
    for grace_line in [
        "Close Applications is done",
        "already gone",
        "did not close in time",
        "left alone",
    ] {
        assert!(
            !log.contains(grace_line),
            "the close grace decided, not the process end ({grace_line}): {log}"
        );
    }
}

/// The text of the Portal logs of `service`'s data folder (`<data>/Log/Portal.<date>.log`), empty while there is none yet.
fn portal_log(service: &TestService) -> String {
    let Ok(entries) = std::fs::read_dir(service.dir.join("Log")) else {
        return String::new();
    };
    let mut files: Vec<(String, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("Portal.").then_some(())?;
            Some((name, std::fs::read_to_string(entry.path()).ok()?))
        })
        .collect();
    files.sort();
    files.into_iter().map(|(_, text)| text).collect()
}

/// The compact Update window ends with Sucrose when the setup asks Sucrose to close (debug session update-window-outlives-close): the
/// real `sucrose-portal UpdateWindow --no-focus` on a scratch service, the setup's close request, then the window's process must end
/// by itself and the service after it, both within the close grace (2 s). It opens the window on the desktop, so only an ignored run
/// does it, and only on an update-trial build: the window asks for a check, which that build sends to 127.0.0.1:8787 (nothing may
/// listen there) and never to the real update server, so no package can be found and nothing is installed. The Portal has to be built
/// into the same target folder first.
#[test]
#[ignore = "opens the compact Update window on the desktop from a scratch data folder on an update-trial build; debug update-window-outlives-close runs it"]
#[allow(clippy::print_stderr, reason = "the timings are the result of the check")]
fn the_update_window_ends_with_sucrose_when_the_setup_asks_it_to_close() {
    let test = "the_update_window_ends_with_sucrose_when_the_setup_asks_it_to_close";
    if !service_runs(test) || !needs(test, Need::Windows("the setup")) {
        return;
    }
    if !cfg!(feature = "update-trial") {
        skipped(
            test,
            "it needs the update-trial build (--features update-trial), whose update check never reaches the real server",
        );
        return;
    }
    let trial_server = std::net::SocketAddr::from(([127, 0, 0, 1], 8787));
    assert!(
        std::net::TcpStream::connect_timeout(&trial_server, std::time::Duration::from_millis(500)).is_err(),
        "something answers on 127.0.0.1:8787 (cargo xtask serve-update?): stop it first, the window's check must find no package"
    );
    let portal_exe = PathBuf::from(env!("CARGO_BIN_EXE_sucrose"))
        .with_file_name(format!("sucrose-portal{}", std::env::consts::EXE_SUFFIX));
    assert!(
        portal_exe.is_file(),
        "build the Portal into the same target folder first: {}",
        portal_exe.display()
    );
    let mut service = TestService::start("update-window-close", &json!({}));
    let mut window = OwnedProcess(
        std::process::Command::new(&portal_exe)
            .args(["UpdateWindow", "--no-focus"])
            .env("SUCROSE_DATA_DIR", &service.dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the Update window starts"),
    );
    let window_pid = window.id();
    let registered = format!("portal registered pid={window_pid}");
    wait_for_service_log(&service, "the Update window registered", |log| {
        log.contains(&registered)
    });
    // The window is open and its check is over: with nothing on the trial port it shows the failure.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !portal_log(&service).contains("update dialog state=Failed") {
        assert!(
            std::time::Instant::now() < deadline,
            "the Update window never showed its check's end: {}",
            portal_log(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        portal_log(&service).contains("Update window opened"),
        "{}",
        portal_log(&service)
    );

    // The setup's request, as its Closing stage sends it.
    let mut setup = service.connect().expect("the service accepts the setup");
    let asked = std::time::Instant::now();
    setup
        .send(&ToService::Launch(Launch::CloseForUpdate))
        .expect("the request is sent");
    let reply: LaunchReply = setup.recv().expect("the service answers the setup");
    assert_eq!(reply, LaunchReply::Closing);
    let mut window_gone = None;
    let mut service_gone = None;
    while (window_gone.is_none() || service_gone.is_none()) && asked.elapsed() < std::time::Duration::from_secs(12) {
        if window_gone.is_none() && window.has_ended() {
            window_gone = Some(asked.elapsed());
        }
        if service_gone.is_none() && service.exits_within(std::time::Duration::ZERO) {
            service_gone = Some(asked.elapsed());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if window_gone.is_none() {
        window.end();
    }
    eprintln!(
        "{test}: Update window gone after {window_gone:?}, service gone after {service_gone:?} (from the request)"
    );
    let service_text = service_log(&service);
    let portal_text = portal_log(&service);

    let (Some(window_gone), Some(service_gone)) = (window_gone, service_gone) else {
        panic!(
            "not everything ended within 12 s: window {window_gone:?}, service {service_gone:?}\n{service_text}\n{portal_text}"
        );
    };
    assert!(
        portal_text.contains("the service is stopping, closing the Update window"),
        "the window did not hear the Close: {portal_text}"
    );
    assert!(
        !service_text.contains("did not close in time"),
        "the service had to end the window: {service_text}\n{portal_text}"
    );
    assert!(
        portal_text.contains("the Update window ended"),
        "the window's GPUI loop never returned: {portal_text}"
    );
    assert!(
        service_text.contains("the Portal process ended"),
        "the service did not wait for the window's process: {service_text}"
    );
    assert!(
        window_gone < std::time::Duration::from_secs(2),
        "the window took {window_gone:?}, longer than the close grace"
    );
    assert!(
        service_gone >= window_gone,
        "the service ({service_gone:?}) ended before the window ({window_gone:?})"
    );
}

#[test]
fn a_launcher_that_passes_on_the_foreground_gets_the_open_portal_focused() {
    if !service_runs("a_launcher_that_passes_on_the_foreground_gets_the_open_portal_focused") {
        return;
    }
    let service = TestService::start("grant", &json!({}));
    let (portal, first_event) = PortalClient::hello_as(&service, 1001, None);
    assert!(matches!(first_event, PortalEvent::Welcome { .. }), "{first_event:?}");

    let mut launcher = service.connect().expect("the service accepts a launcher");
    launcher
        .send(&ToService::Launch(Launch::OpenPortal { page: None }))
        .expect("the request is sent");
    assert_eq!(launch_reply(&launcher), LaunchReply::PortalRunning { pid: 1001 });
    launcher
        .send(&ToService::Launch(Launch::ForegroundGranted { page: None }))
        .expect("the grant is sent");

    assert_eq!(portal.next_event(), Some(PortalEvent::Focus { page: None }));
}

#[test]
fn the_connecting_end_of_the_pipe_names_the_service_process() {
    if !service_runs("the_connecting_end_of_the_pipe_names_the_service_process") {
        return;
    }
    // Before the Portal asks for Priority startup it hands the service the right to take the foreground, and it reads
    // the service's process id from its own end of the connection for that. This test is the connecting end, as the
    // Portal is, and the service is another process, so an end that named itself or the wrong side would show here.
    // Nothing is sent: the connection is only asked who is at its other end.
    let service = TestService::start("peer-pid", &json!({}));
    let connection = service.connect().expect("the service accepts a connection");

    let peer = connection.peer_pid();

    assert_ne!(service.pid(), std::process::id(), "the service is a process of its own");
    assert_ne!(
        peer,
        Some(std::process::id()),
        "the connecting end is not told its own id"
    );
    // `None` is the answer of an OS that cannot say; Windows can.
    if cfg!(windows) || peer.is_some() {
        assert_eq!(
            peer,
            Some(service.pid()),
            "the connecting end is told the id of the service process"
        );
    }
}

#[test]
fn a_portal_that_left_makes_room_for_the_next() {
    if !service_runs("a_portal_that_left_makes_room_for_the_next") {
        return;
    }
    // The tray keeps the service running after the first Portal leaves (D-13).
    let service = TestService::start("left", &json!({ "General": { "AppVisible": true } }));
    let (first, first_event) = PortalClient::hello_as(&service, 1001, None);
    assert!(matches!(first_event, PortalEvent::Welcome { .. }), "{first_event:?}");
    drop(first);

    // The service notices the closed connection on its reader thread; a Portal that comes a moment too early is
    // told AlreadyOpen, so the next one tries again.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let (_next, event) = PortalClient::hello_as(&service, 1002, None);
        if matches!(event, PortalEvent::Welcome { .. }) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no Welcome after the first Portal left: {event:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_connection_whose_first_frame_is_garbage_is_dropped_and_a_portal_still_gets_welcome() {
    if !service_runs("a_connection_whose_first_frame_is_garbage_is_dropped_and_a_portal_still_gets_welcome") {
        return;
    }
    let service = TestService::start("garbage", &json!({}));

    // A frame whose payload is no message, one that is a message but not a hello, and a message of another peer.
    let garbage = PortalClient::connect_with_garbage(&service);
    let not_a_hello = PortalClient::connect_with(&service, &ToService::Playing);

    assert_eq!(garbage.next_event(), None, "the garbage connection is closed");
    assert_eq!(
        not_a_hello.next_event(),
        None,
        "a first message that is no hello is closed"
    );
    let (_portal, event) = PortalClient::hello(&service, None);
    assert!(matches!(event, PortalEvent::Welcome { .. }), "{event:?}");
}

#[test]
fn a_change_survives_a_restart() {
    if !service_runs("a_change_survives_a_restart") {
        return;
    }
    let service = TestService::start("restart", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    portal.request(&PortalRequest::Change(SettingChange::LibraryPagination(42)));

    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Changed(SettingChange::LibraryPagination(42)))
    );
    assert_eq!(service.settings_file()["Portal"]["LibraryPagination"], 42);
    drop(portal);

    let service = service.restart();
    let (_portal, event) = PortalClient::hello(&service, None);

    let PortalEvent::Welcome { settings, .. } = event else {
        panic!("the first event is not a Welcome: {event:?}");
    };
    assert_eq!(settings.library_pagination, 42);
}

#[test]
fn changes_are_applied_in_arrival_order_and_the_last_one_wins() {
    if !service_runs("changes_are_applied_in_arrival_order_and_the_last_one_wins") {
        return;
    }
    let service = TestService::start("order", &json!({}));
    let (mut portal, _) = PortalClient::hello(&service, None);

    portal.request(&PortalRequest::Change(SettingChange::LibraryPagination(10)));
    portal.request(&PortalRequest::Change(SettingChange::LibraryPagination(20)));

    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Changed(SettingChange::LibraryPagination(10)))
    );
    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Changed(SettingChange::LibraryPagination(20)))
    );
    assert_eq!(service.settings_file()["Portal"]["LibraryPagination"], 20);
}

#[test]
fn an_out_of_range_change_comes_back_clamped() {
    if !service_runs("an_out_of_range_change_comes_back_clamped") {
        return;
    }
    let service = TestService::start("clamp", &json!({}));
    let (mut portal, _) = PortalClient::hello(&service, None);

    portal.request(&PortalRequest::Change(SettingChange::BackgroundOpacity(150)));

    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Changed(SettingChange::BackgroundOpacity(100)))
    );
    assert_eq!(service.settings_file()["Portal"]["BackgroundOpacity"], 100);
}

#[test]
fn store_settings_round_trip_through_the_service() {
    if !service_runs("store_settings_round_trip_through_the_service") {
        return;
    }
    let service = TestService::start("store-settings", &json!({}));
    let (mut portal, welcome) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = welcome else {
        panic!("the first answer is not a Welcome");
    };
    assert_eq!(
        (settings.store_duration, settings.store_start, settings.store_adult),
        (3, true, true)
    );
    assert_eq!(settings.store_pagination, 30);

    // Each change is broadcast as it was stored (the numbers clamped) and written under its legacy key.
    let cases = [
        (
            SettingChange::StoreDuration(0),
            SettingChange::StoreDuration(1),
            "Portal",
            "StoreDuration",
            json!(1),
        ),
        (
            SettingChange::StoreDuration(30),
            SettingChange::StoreDuration(24),
            "Portal",
            "StoreDuration",
            json!(24),
        ),
        (
            SettingChange::StoreStart(false),
            SettingChange::StoreStart(false),
            "Engine",
            "StoreStart",
            json!(false),
        ),
        (
            SettingChange::StoreAdult(false),
            SettingChange::StoreAdult(false),
            "Portal",
            "StoreAdult",
            json!(false),
        ),
        (
            SettingChange::StorePreview(true),
            SettingChange::StorePreview(true),
            "Portal",
            "StorePreview",
            json!(true),
        ),
        (
            SettingChange::StorePreviewHide(true),
            SettingChange::StorePreviewHide(true),
            "Portal",
            "StorePreviewHide",
            json!(true),
        ),
        (
            SettingChange::StorePagination(250),
            SettingChange::StorePagination(100),
            "Portal",
            "StorePagination",
            json!(100),
        ),
    ];
    for (asked, stored, section, key, value) in cases {
        portal.request(&PortalRequest::Change(asked.clone()));
        assert_eq!(portal.next_event(), Some(PortalEvent::Changed(stored)), "{asked:?}");
        assert_eq!(service.settings_file()[section][key], value, "{asked:?}");
    }
}

#[test]
fn library_settings_round_trip_through_the_service() {
    if !service_runs("library_settings_round_trip_through_the_service") {
        return;
    }
    let service = TestService::start("library-settings", &json!({}));
    let (mut portal, welcome) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = welcome else {
        panic!("the first answer is not a Welcome");
    };
    assert!(
        settings.delete_confirm && settings.library_start,
        "the legacy defaults are on"
    );

    // Each change is broadcast as it was stored and written under its legacy key.
    let cases = [
        (
            SettingChange::DeleteConfirm(false),
            "Library",
            "DeleteConfirm",
            json!(false),
        ),
        (
            SettingChange::LibraryStart(false),
            "Engine",
            "LibraryStart",
            json!(false),
        ),
        (
            SettingChange::DeleteConfirm(true),
            "Library",
            "DeleteConfirm",
            json!(true),
        ),
        (SettingChange::LibraryStart(true), "Engine", "LibraryStart", json!(true)),
    ];
    for (change, section, key, value) in cases {
        portal.request(&PortalRequest::Change(change.clone()));
        assert_eq!(
            portal.next_event(),
            Some(PortalEvent::Changed(change.clone())),
            "{change:?}"
        );
        assert_eq!(service.settings_file()[section][key], value, "{change:?}");
    }
}

#[test]
fn a_refused_image_is_rejected_and_nothing_is_stored() {
    if !service_runs("a_refused_image_is_rejected_and_nothing_is_stored") {
        return;
    }
    let service = TestService::start("image", &json!({}));
    let (mut portal, _) = PortalClient::hello(&service, None);
    let change = SettingChange::BackgroundImage("relative.png".to_owned());

    portal.request(&PortalRequest::Change(change.clone()));

    let Some(PortalEvent::Rejected { change: refused, .. }) = portal.next_event() else {
        panic!("the change is not answered Rejected");
    };
    assert_eq!(refused, change);
    // The default is not written out, so the key is absent or empty; either way the refused path is not there.
    let stored = service.settings_file();
    assert_eq!(stored["Portal"]["BackgroundImage"].as_str().unwrap_or(""), "");
}

/// Makes a file unwritable until it is dropped, and then gives back what it had, so a failed assertion cannot leave a
/// read-only file in the scratch folder that the next run could not remove. Windows refuses to replace a read-only file.
/// Elsewhere a save renames a new file over the old one, which only a folder that cannot be written refuses, so there the
/// file's folder is made read-only too.
struct ReadOnly(Vec<(PathBuf, std::fs::Permissions)>);

impl ReadOnly {
    fn new(path: PathBuf) -> Self {
        let folder = path.parent().filter(|_| cfg!(unix)).map(PathBuf::from);
        let mut locked = Self(Vec::new());
        for path in std::iter::once(path).chain(folder) {
            let before = std::fs::metadata(&path).expect("it exists").permissions();
            let mut read_only = before.clone();
            read_only.set_readonly(true);
            std::fs::set_permissions(&path, read_only).expect("it can be made read-only");
            locked.0.push((path, before));
        }
        locked
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        for (path, before) in self.0.drain(..).rev() {
            let _ = std::fs::set_permissions(path, before);
        }
    }
}

#[test]
fn a_failed_write_is_rejected_with_the_not_saved_text_and_nothing_is_broadcast() {
    if !service_runs("a_failed_write_is_rejected_with_the_not_saved_text_and_nothing_is_broadcast") {
        return;
    }
    // The tray keeps the service running after the first Portal leaves (D-13).
    let service = TestService::start(
        "readonly",
        &json!({ "Portal": { "LibraryPagination": 12 }, "General": { "AppVisible": true } }),
    );
    let (mut portal, _) = PortalClient::hello(&service, None);
    let _readonly = ReadOnly::new(service.dir.join("Setting").join("Sucrose.json"));

    portal.request(&PortalRequest::Change(SettingChange::LibraryPagination(30)));

    // The first event after the Welcome is the rejection: no Changed came before it.
    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Rejected {
            change: SettingChange::LibraryPagination(30),
            reason: "Your setting couldn't be saved. Try again.".to_owned(),
        })
    );
    drop(portal);

    // The next Portal still sees the old value; it may have to wait until the service noticed the first one left.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let (_next, event) = PortalClient::hello(&service, None);
        if let PortalEvent::Welcome { settings, .. } = event {
            assert_eq!(settings.library_pagination, 12);
            break;
        }
        assert!(std::time::Instant::now() < deadline, "no Welcome: {event:?}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn use_of_an_application_theme_whose_source_is_not_an_exe_is_refused_and_the_selection_is_unchanged() {
    if !service_runs("use_of_an_application_theme_whose_source_is_not_an_exe_is_refused_and_the_selection_is_unchanged")
    {
        return;
    }
    let service = TestService::start("use-application", &json!({}));
    copy_fixture_library(&service);
    // An Application theme: no fixture holds one. The type plays since 04-78 (Round E), but only an .exe inside the theme
    // folder is a Source the gate accepts.
    let theme = service.dir.join("Library").join("application-source");
    std::fs::create_dir_all(&theme).expect("the theme folder can be created");
    std::fs::write(
        theme.join("SucroseInfo.json"),
        r#"{"AppVersion":"26.10.19.0","Title":"Clip","Type":5,"Source":"clip.bat"}"#,
    )
    .expect("the theme file can be written");
    std::fs::write(theme.join("clip.bat"), b"not a program").expect("the source file can be written");
    let (mut portal, _) = PortalClient::hello(&service, None);

    let outcome = use_theme(&mut portal, "application-source");

    assert_eq!(outcome, UseOutcome::Refused(UseRefusal::Corrupt));
    assert_eq!(service.settings_file()["Library"]["Selected"], "");
}

/// The slot of a renderer log file (`Renderer-<slot>.<date>.log`); `CefRenderer-` and `Service.` files are not renderer logs.
fn slot_of(file_name: &str) -> Option<u32> {
    let (slot, _) = file_name.strip_prefix("Renderer-")?.split_once('.')?;
    slot.parse().ok()
}

/// Turns (file name, text) pairs into the text of each renderer slot: the files of one slot are joined in file-name
/// (date) order, each ending in a line break, so the lines of two files never merge.
fn logs_by_slot(mut files: Vec<(String, String)>) -> BTreeMap<u32, String> {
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

/// The renderer logs of `service` (`<data>/Log/Renderer-<slot>.<date>.log`) by slot, empty while there are none yet.
fn renderer_logs_by_slot(service: &TestService) -> BTreeMap<u32, String> {
    let Ok(entries) = std::fs::read_dir(service.dir.join("Log")) else {
        return BTreeMap::new();
    };
    let files = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            slot_of(&name)?;
            Some((name, std::fs::read_to_string(entry.path()).ok()?))
        })
        .collect();
    logs_by_slot(files)
}

/// The text of the renderer logs of `service` joined over all slots, for presence checks that hold with any number of
/// monitors; counts belong to one slot's log.
fn renderer_logs(service: &TestService) -> String {
    renderer_logs_by_slot(service).into_values().collect()
}

/// The engine-start lines of one slot's log, in log order.
fn starts(log: &str) -> Vec<&str> {
    log.lines().filter(|line| line.contains("engine started")).collect()
}

/// Whether the renderer of every monitor slot logged exactly one engine start.
fn exactly_one_start_per_slot(by_slot: &BTreeMap<u32, String>) -> bool {
    by_slot.len() == monitor_slots() && by_slot.values().all(|log| starts(log).len() == 1)
}

/// Whether at least `slots` slots have at least `count` engine starts each.
fn every_slot_started(by_slot: &BTreeMap<u32, String>, slots: usize, count: usize) -> bool {
    by_slot.values().filter(|log| starts(log).len() >= count).count() >= slots
}

/// How many renderer slots a Use starts: the service starts one renderer per connected monitor (apps/sucrose/src/service.rs),
/// and the OS list reaches this process too. Never less than one.
fn monitor_slots() -> usize {
    common::monitor_slots()
}

/// Waits until the renderer of every monitor slot logged at least `count` engine starts and returns the logs by slot.
fn wait_for_engine_starts_on_every_slot(service: &TestService, count: usize) -> BTreeMap<u32, String> {
    wait_for_engine_starts_polling(service, count, std::time::Duration::from_millis(250))
}

/// The wait of [`wait_for_engine_starts_on_every_slot`] with its own poll interval, for a test that has to act right
/// after the starts.
fn wait_for_engine_starts_polling(
    service: &TestService,
    count: usize,
    poll: std::time::Duration,
) -> BTreeMap<u32, String> {
    let slots = monitor_slots();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(60, 90));
    loop {
        let by_slot = renderer_logs_by_slot(service);
        if every_slot_started(&by_slot, slots, count) {
            return by_slot;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{slots} slot(s) had to log {count} start(s) each, seen {:?}: {by_slot:?}",
            by_slot
                .iter()
                .map(|(slot, log)| (*slot, starts(log).len()))
                .collect::<Vec<_>>()
        );
        std::thread::sleep(poll);
    }
}

/// The renderer log file names carry the slot (`Renderer-<slot>.<date>.log`); the files of one slot are joined in date
/// order, and the engine-start lines of a slot's log are told apart from the rest.
#[test]
fn renderer_logs_are_grouped_by_the_slot_in_their_file_name() {
    assert_eq!(slot_of("Renderer-0.2026-11-27.log"), Some(0));
    assert_eq!(slot_of("Renderer-12.2026-11-28.log"), Some(12));
    assert_eq!(slot_of("CefRenderer-0.log"), None);
    assert_eq!(slot_of("Service.2026-11-27.log"), None);
    assert_eq!(slot_of("Renderer-x.2026-11-27.log"), None);
    assert_eq!(slot_of("Renderer-.log"), None);

    let by_slot = logs_by_slot(vec![
        ("Renderer-1.2026-11-28.log".to_string(), "b2".to_string()),
        ("Service.2026-11-27.log".to_string(), "svc".to_string()),
        ("Renderer-0.2026-11-27.log".to_string(), "a0".to_string()),
        ("CefRenderer-0.log".to_string(), "cef".to_string()),
        ("Renderer-1.2026-11-27.log".to_string(), "b1".to_string()),
    ]);
    assert_eq!(by_slot.keys().copied().collect::<Vec<_>>(), vec![0, 1]);
    assert_eq!(by_slot[&0], "a0\n");
    assert_eq!(by_slot[&1], "b1\nb2\n");

    let log = "t engine started engine=\"Cef\"\nassignment received slot=0\nchromium switches x\nt engine started engine=\"WebView2\"\n";
    assert_eq!(
        starts(log),
        vec![
            "t engine started engine=\"Cef\"",
            "t engine started engine=\"WebView2\""
        ]
    );
}

/// The 04-37 shape: two monitors, one CEF renderer each. The joined count already read 2 after the first Use, so a wait
/// for the restart returned before the second renderer existed; every slot has to reach the count on its own.
#[test]
fn every_monitor_slot_has_to_reach_the_count() {
    let start = "t engine started engine=\"Cef\"\n";
    let two_slots_one_start = BTreeMap::from([(0, start.to_string()), (1, start.to_string())]);
    assert!(every_slot_started(&two_slots_one_start, 2, 1));
    assert!(!every_slot_started(&two_slots_one_start, 2, 2));

    let one_slot_two_starts = BTreeMap::from([(0, start.repeat(2))]);
    assert!(
        !every_slot_started(&one_slot_two_starts, 2, 1),
        "the second monitor has no renderer yet"
    );
    assert!(every_slot_started(&one_slot_two_starts, 1, 2));

    assert!(!every_slot_started(&BTreeMap::new(), 1, 1));
}

/// Whether a test that checks CEF can run: `false` (the caller skips) where this build has no CEF. A build with CEF
/// that cannot start it here fails the test with the reason, because Web would then play on WebView2 and the test
/// would fail later on the engine name instead (CI run 47465463502, debug session windows-ci-red-05-18-f2).
fn cef_runs_here(test: &str, report: &EngineReportView) -> bool {
    // The engine that would stand in for a missing CEF on this OS.
    let other = if cfg!(target_os = "macos") {
        "WKWebView"
    } else {
        "WebView2"
    };
    let cef = report
        .engines
        .iter()
        .find(|engine| engine.engine == EngineType::CefSharpLive)
        .map(|engine| &engine.state);
    match cef {
        Some(EngineState::Ready { .. }) => true,
        Some(EngineState::Missing {
            hint: HintView::FilesMissing,
            ..
        }) => panic!(
            "{test}: CEF is not installed next to the executable, so Web would play on {other}. Run \
             `cargo xtask fetch-engines --engine cef` (add `--arch i686` for an i686 build): it places the CEF runtime \
             next to target/<profile> and target/<triple>/<profile>. Engine report: {report:?}"
        ),
        Some(EngineState::Missing { hint, .. }) => {
            panic!("{test}: CEF is not usable here ({hint:?}), so Web would play on {other}. Engine report: {report:?}")
        }
        Some(EngineState::NotLoadable { reason, .. }) => panic!(
            "{test}: CEF is next to the executable but cannot be loaded ({reason}), so Web would play on {other}. \
             Engine report: {report:?}"
        ),
        Some(EngineState::Unsupported { .. }) | None => false,
    }
}

/// The guard of the CEF tests: a build whose CEF files are not next to the executable fails with that reason and the
/// fix, a ready CEF runs the test, and a build without CEF skips it.
#[test]
fn the_cef_tests_fail_with_the_reason_where_the_cef_files_are_missing() {
    let report = |state| EngineReportView {
        engines: vec![EngineStateView {
            engine: EngineType::CefSharpLive,
            state,
        }],
        supported: vec![WallpaperType::Web],
        playable: vec![WallpaperType::Web],
        offered: Vec::new(),
        fallbacks: Vec::new(),
    };
    let missing = report(EngineState::Missing {
        hint: HintView::FilesMissing,
        installable: false,
    });

    let failure = std::panic::catch_unwind(|| cef_runs_here("guard", &missing)).expect_err("a missing CEF fails");
    let message = failure.downcast_ref::<String>().expect("a formatted message");
    assert!(
        message.contains("CEF is not installed next to the executable"),
        "{message}"
    );
    assert!(message.contains("cargo xtask fetch-engines --engine cef"), "{message}");
    assert!(cef_runs_here("guard", &report(EngineState::Ready { version: None })));
    assert!(!cef_runs_here(
        "guard",
        &report(EngineState::Unsupported { architecture: false })
    ));
}

/// The whole chain of a Web theme: the engine report says CEF is ready and Web plays, Use of the `hello` fixture is
/// applied, the settings select it and its renderer starts CEF. It plays a real wallpaper and closes what it started.
/// It skips only where this build has no CEF; a build with CEF whose files are not next to the executable fails with
/// that reason ([`cef_runs_here`]).
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "plays on the runner's desktop; the step macOS service tests on the new engines runs it"
)]
fn use_plays_a_web_theme() {
    const NAME: &str = "use_plays_a_web_theme";
    if !service_runs(NAME) || !needs(NAME, Need::Cef) {
        return;
    }
    let service = TestService::start("use-web", &json!({}));
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    assert!(report.supported.contains(&WallpaperType::Web), "{report:?}");
    if !cef_runs_here(NAME, &report) {
        skipped(NAME, "this build has no CEF");
        return;
    }
    assert!(
        report.playable.contains(&WallpaperType::Web),
        "CEF is ready, so Web plays: {report:?}"
    );

    let outcome = use_theme(&mut portal, "hello");

    assert_eq!(outcome, UseOutcome::Applied);
    assert_eq!(service.settings_file()["Library"]["Selected"], "hello");
    // A hosted Mac's first start of CEF reads a framework of 300 MB (PLAY_LIMIT of macos_engines.rs).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 90));
    let started = loop {
        let logs = renderer_logs(&service);
        if logs.contains("engine started") {
            break logs;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no renderer started its engine: {logs}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    assert!(started.contains("Cef"), "the engine that started is CEF: {started}");
}

/// Turning Loop Mode off in the Portal reaches the playing wallpaper (PLAY-01): the switch's change is saved, comes back
/// as Changed, and the renderer logs `loop changed` with `looping=false`. On Windows the harness writes the scratch
/// settings from the maintainer's legacy settings (read-only) with the update check, the data switches and Discord off, and
/// the service plays the Video theme they select. macOS has no classic app, and its `legacy_data_dir()` is Sucrose's own data
/// folder, so there a scratch service plays the tone video on mpv. Either way it opens a real wallpaper on the desktop, so
/// the test only runs when asked for (`--include-ignored`) and the service is stopped when it ends.
#[test]
#[ignore = "plays the maintainer's selected Video theme on the desktop from a scratch data folder; plan 14 runs it"]
fn a_loop_change_reaches_the_running_renderer() {
    const NAME: &str = "a_loop_change_reaches_the_running_renderer";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    let scratch = cfg!(target_os = "macos");
    let service = if scratch {
        let service = TestService::start(
            "loop-live",
            &json!({ "Engine": { "Video": "MpvPlayerLive", "WallpaperLoop": true } }),
        );
        let video = tone_video_file().expect(
            "the tone video: run cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force",
        );
        write_video_theme(&service, "tone-video", &video);
        service
    } else {
        TestService::start_migrated("loop-live", &json!({}))
    };
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");
    if scratch {
        assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let logs = renderer_logs(&service);
        if logs.contains("engine started") {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no renderer started: {}",
            if scratch {
                format!("the tone video did not play: {logs}")
            } else {
                format!("the legacy settings of this machine select no playable Video theme? {logs}")
            }
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }

    portal.request(&PortalRequest::Change(SettingChange::WallpaperLoop(false)));

    portal.wait_for("Changed for the loop change", ANSWER_TIMEOUT, |event| match event {
        PortalEvent::Changed(SettingChange::WallpaperLoop(false)) => Some(()),
        PortalEvent::Rejected { change, reason } => panic!("{change:?} was rejected: {reason}"),
        _ => None,
    });
    assert_eq!(service.settings_file()["Engine"]["WallpaperLoop"], false);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let logs = renderer_logs(&service);
        if logs
            .lines()
            .any(|line| line.contains("loop changed") && line.contains("looping=false"))
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer never logged the loop change: {logs}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[test]
fn an_engine_choice_is_saved_and_broadcast_and_one_outside_the_list_of_the_type_is_rejected() {
    if !service_runs("an_engine_choice_is_saved_and_broadcast_and_one_outside_the_list_of_the_type_is_rejected") {
        return;
    }
    let service = TestService::start("engine-choice", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = first else {
        panic!("the first event is not a Welcome: {first:?}");
    };
    assert_eq!(settings.web_engine, EngineType::CefSharpLive, "the legacy default");

    portal.request(&PortalRequest::Change(SettingChange::WebEngine(
        EngineType::WebViewLive,
    )));
    let change = SettingChange::VideoEngine(EngineType::AuroraLive);
    portal.request(&PortalRequest::Change(change.clone()));

    let mut changed = false;
    let mut rejected = false;
    portal.wait_for(
        "Changed for the Web engine and Rejected for the Video engine",
        std::time::Duration::from_secs(20),
        |event| {
            match event {
                PortalEvent::Changed(SettingChange::WebEngine(EngineType::WebViewLive)) => changed = true,
                PortalEvent::Rejected { change: refused, .. } if refused == change => rejected = true,
                _ => {}
            }
            (changed && rejected).then_some(())
        },
    );
    let file = service.settings_file();
    assert_eq!(file["Engine"]["Web"], "WebViewLive");
    assert_ne!(file["Engine"]["Video"], "AuroraLive");
}

/// What a test of the web engine `engine_name` (as the renderer logs name it) needs.
fn web_engine_need(engine_name: &str) -> Need {
    if engine_name == "WebView2" {
        Need::OsWebView
    } else {
        Need::Cef
    }
}

/// Whether the engine report lists WebView2 as ready (its runtime is installed and new enough).
fn webview2_is_ready(report: &EngineReportView) -> bool {
    report
        .engines
        .iter()
        .any(|engine| engine.engine == EngineType::WebViewLive && matches!(engine.state, EngineState::Ready { .. }))
}

/// A running Web wallpaper restarts on the engine just chosen: with WebView2 installed, choosing it ends the CEF renderer
/// and starts a new one on WebView2, so nothing falls back. (The fallback itself is covered where an engine is missing:
/// `engines::tests::a_missing_configured_engine_falls_back_for_this_run_and_says_why`.) It plays a real wallpaper, so
/// it skips where this build has no CEF or the WebView2 Runtime is missing; a build with CEF whose files are not next to
/// the executable fails with that reason ([`cef_runs_here`]). With several monitors every monitor's renderer restarts
/// on the engine chosen. On macOS the engine chosen is WKWebView, the OS web view there.
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "plays on the runner's desktop; the step macOS service tests on the new engines runs it"
)]
fn an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen() {
    const NAME: &str = "an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen";
    if !service_runs(NAME) || !needs(NAME, Need::Cef) {
        return;
    }
    let service = TestService::start("engine-restart", &json!({}));
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !cef_runs_here(NAME, &report) {
        skipped(NAME, "this build has no CEF");
        return;
    }
    if !webview2_is_ready(&report) {
        skipped(NAME, "the WebView2 Runtime is missing");
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &first {
        assert!(
            starts(log)[0].contains("engine=\"Cef\""),
            "the default engine is CEF on slot {slot}: {log}"
        );
    }

    portal.request(&PortalRequest::Change(SettingChange::WebEngine(
        EngineType::WebViewLive,
    )));

    let after = wait_for_engine_starts_on_every_slot(&service, 2);
    for (slot, log) in &after {
        let restarted = &starts(log)[1..];
        assert!(
            restarted
                .iter()
                .all(|line| line.contains(&format!("engine=\"{OS_WEB_VIEW_ENGINE}\""))),
            "the renderer of slot {slot} after the change plays on {OS_WEB_VIEW_ENGINE}: {log}"
        );
    }
}

/// An engine change for Gif (D-10, D-11): with mpv chosen, a GIF theme plays on mpv; choosing the built-in choice (written
/// as `XavierLive`) ends that renderer and starts one on the built-in GIF renderer with no fallback; choosing libVLC,
/// which this build lacks, keeps the stored value, plays on the built-in renderer and reports the fallback. It plays a real
/// wallpaper on the desktop from a scratch data folder, so it runs on purpose and skips where mpv is not installed.
/// A Mac's package always has libVLC (06-CONTEXT D-54), so on macOS the last choice plays the GIF on libVLC, with no
/// fallback and the setting as chosen.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder; plan 36 runs it"]
fn a_gif_engine_change_moves_the_running_gif_to_the_built_in_renderer() {
    const NAME: &str = "a_gif_engine_change_moves_the_running_gif_to_the_built_in_renderer";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) || !needs(NAME, Need::Vlc) {
        return;
    }
    let (_draws, service) = start_for_libvlc("gif-engine", &json!({ "Engine": { "Gif": "MpvPlayerLive" } }));
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    let mpv_ready = report
        .engines
        .iter()
        .any(|engine| engine.engine == EngineType::MpvPlayerLive && matches!(engine.state, EngineState::Ready { .. }));
    if !report.playable.contains(&WallpaperType::Gif) || !mpv_ready {
        skipped(NAME, "libmpv is not installed next to the executable");
        return;
    }
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &first {
        assert!(
            starts(log)[0].contains("engine=\"Mpv\""),
            "the configured engine is mpv on slot {slot}: {log}"
        );
    }

    portal.request(&PortalRequest::Change(SettingChange::GifEngine(EngineType::XavierLive)));

    let after = wait_for_engine_starts_on_every_slot(&service, 2);
    for (slot, log) in &after {
        let started = |engine: &str| starts(log).iter().filter(|line| line.contains(engine)).count();
        assert_eq!(
            started("engine=\"BuiltInGif\""),
            1,
            "the second renderer of slot {slot} plays on the built-in one: {log}"
        );
        assert_eq!(started("engine=\"Mpv\""), 1, "mpv started once on slot {slot}: {log}");
    }
    assert_eq!(service.settings_file()["Engine"]["Gif"], "XavierLive");
    // Whatever reports followed the restart, the last one names no fallback for Gif.
    portal.request(&PortalRequest::DetectEngines);
    // The service answers in order, so the report of DetectEngines is the last one; Memory events keep coming, so the
    // read ends at the deadline, not at silence.
    let mut last = None;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        if let Some(PortalEvent::Engines(report)) = portal.next_event_before(deadline) {
            last = Some(report);
        }
    }
    let last = last.expect("an engine report followed the change");
    assert!(
        !last
            .fallbacks
            .iter()
            .any(|fallback| fallback.kind == WallpaperType::Gif),
        "the built-in renderer is the configured engine, so nothing falls back: {last:?}"
    );

    portal.request(&PortalRequest::Change(SettingChange::GifEngine(
        EngineType::VlcPlayerLive,
    )));

    #[cfg(not(target_os = "macos"))]
    {
        let fallback = wait_for_fallback(&portal, |fallback| fallback.kind == WallpaperType::Gif);
        assert_eq!(fallback.configured, EngineType::VlcPlayerLive);
        assert_eq!(
            fallback.playing,
            EngineType::XavierLive,
            "the built-in renderer plays instead (its one canonical name)"
        );
        assert_eq!(
            service.settings_file()["Engine"]["Gif"],
            "VlcPlayerLive",
            "the fallback keeps the setting (D-11)"
        );
    }
    #[cfg(target_os = "macos")]
    {
        for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 3) {
            let line = starts(log)[2];
            assert!(
                line.contains("engine=\"Vlc\""),
                "libVLC plays the GIF on slot {slot}: {log}"
            );
        }
        // Its picture first: a fallback would follow a start that fails.
        wait_for_renderer_log(&service, "vlc first frame", 40);
        portal.request(&PortalRequest::DetectEngines);
        // Every report since the change is read, the answer to DetectEngines last.
        let mut reports = 0;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if let Some(PortalEvent::Engines(report)) = portal.next_event_before(deadline) {
                reports += 1;
                assert!(
                    !report
                        .fallbacks
                        .iter()
                        .any(|fallback| fallback.kind == WallpaperType::Gif),
                    "libVLC is the configured engine and it plays, so nothing falls back: {report:?}"
                );
            }
        }
        assert!(reports > 0, "an engine report followed the change to libVLC");
        assert_eq!(service.settings_file()["Engine"]["Gif"], "VlcPlayerLive");
    }
}

/// A Stretch Mode change and a Screen Layout change on a GIF wallpaper (DESK-04, DESK-05): the renderers refit their content
/// and the service moves the surfaces, with no restart (one engine start per slot) and with both values stored under their
/// legacy names. The GIF plays on the built-in renderer, and on macOS on mpv, the default there.
/// It plays a real wallpaper on the desktop from a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder; plan 45 runs it"]
fn a_stretch_and_a_layout_change_reach_the_running_renderer_without_a_restart() {
    const NAME: &str = "a_stretch_and_a_layout_change_reach_the_running_renderer_without_a_restart";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    // The stored GIF engine and the name its renderer logs, as one pair.
    let (setting, engine) = if cfg!(target_os = "macos") {
        ("MpvPlayerLive", "Mpv")
    } else {
        ("XavierLive", "BuiltInGif")
    };
    let service = TestService::start("stretch-layout", &json!({ "Engine": { "Gif": setting } }));
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &first {
        assert!(
            starts(log)[0].contains(&format!("engine=\"{engine}\"")),
            "{engine} plays on slot {slot}: {log}"
        );
    }
    let mut changed = |change: SettingChange| {
        portal.request(&PortalRequest::Change(change.clone()));
        let what = format!("Changed for {change:?}");
        portal.wait_for(&what, ANSWER_TIMEOUT, |event| match event {
            PortalEvent::Changed(stored) if stored == change => Some(()),
            PortalEvent::Rejected { change, reason } => panic!("{change:?} was rejected: {reason}"),
            _ => None,
        });
    };

    changed(SettingChange::StretchType(Stretch::None));
    changed(SettingChange::ScreenType(ScreenArea::WorkingArea));

    assert_eq!(service.settings_file()["Engine"]["StretchType"], "None");
    assert_eq!(service.settings_file()["Engine"]["ScreenType"], "WorkingArea");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let by_slot = renderer_logs_by_slot(&service);
        let refit = by_slot.len() == monitor_slots()
            && by_slot.values().all(|log| {
                log.lines()
                    .any(|line| line.contains("stretch changed") && line.contains("None"))
            });
        if refit {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "a renderer never logged the stretch change: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let log = wait_for_service_log(&service, "the surfaces re-placed on the working area", |log| {
        log.contains("the screen layout was applied") && log.contains("re-placing its surface")
    });
    assert!(!log.contains("closing its renderer"), "no renderer was closed: {log}");
    let after = renderer_logs_by_slot(&service);
    assert!(
        exactly_one_start_per_slot(&after),
        "neither change restarts a renderer: {after:?}"
    );
}

/// What the Portal last heard of the monitors: the displays of the newest Runtime event (or of the Welcome), read until
/// `wanted` holds for them. Returns that runtime state.
fn wait_for_runtime(
    portal: &PortalClient,
    first: Option<RuntimeState>,
    wanted: impl Fn(&RuntimeState) -> bool,
) -> RuntimeState {
    let mut seen = first;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 60));
    loop {
        if let Some(runtime) = &seen
            && wanted(runtime)
        {
            return runtime.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the runtime state never matched, the last one was {seen:?}"
        );
        if let Some(PortalEvent::Runtime(runtime)) = portal.next_event_before(deadline) {
            seen = Some(runtime);
        }
    }
}

/// Per display on two monitors: the Portal sees both of them with their themes (`RuntimeState.displays`), moves the target
/// monitor with `ScreenDevice`, uses a theme there (only that monitor's renderer restarts) and removes it again with
/// `RemoveWallpaper` (its renderer ends and its entry leaves the file; the other monitor plays on). It plays real
/// wallpapers on two monitors from a scratch data folder, so it runs on purpose and skips with fewer than two. On macOS
/// it makes the second one a virtual display where it may.
#[test]
#[ignore = "plays wallpapers on two monitors from a scratch data folder; plan 42 runs it"]
#[allow(clippy::print_stderr)]
fn the_target_monitor_gets_the_use_and_remove_frees_it() {
    const NAME: &str = "the_target_monitor_gets_the_use_and_remove_frees_it";
    if !service_runs(NAME) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _second = common::macos::second_display();
    let mut monitors = common::monitors();
    monitors.sort_by(|a, b| a.id.cmp(&b.id));
    if monitors.len() < 2 {
        eprintln!("{NAME}: skipped: fewer than two monitors are connected");
        return;
    }
    let (first, last) = (monitors[0].clone(), monitors[monitors.len() - 1].clone());
    let entry = |monitor: &sucrose_platform::MonitorInfo, theme: &str| json!({ "MonitorId": monitor.stable_id(), "DeviceName": monitor.id, "Theme": theme });
    // Only these two monitors play: a third one would have no entry and no renderer.
    let service = TestService::start(
        "target-monitor",
        &json!({
            "Library": { "Selected": "gif-anim" },
            "Engine": {
                "Gif": "XavierLive",
                "DisplayScreenType": "PerDisplay",
                "ScreenDevice": "",
                "DisplayAssignments": [entry(&first, "gif-anim"), entry(&last, "gif-two")],
            },
        }),
    );
    // The themes exist before the service reads its settings, so it places both wallpapers at its start.
    for theme in ["gif-anim", "gif-two", "gif-three"] {
        write_gif_theme(&service, theme);
    }
    let service = service.restart();
    let (mut portal, welcome) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { runtime, .. } = welcome else {
        panic!("the first event is the Welcome: {welcome:?}");
    };

    // Both monitors play their own theme, and the Portal is told which.
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    assert_eq!(started.len(), 2, "one renderer per assigned monitor: {started:?}");
    let both = |runtime: &RuntimeState| {
        runtime.displays.len() == 2
            && runtime
                .displays
                .iter()
                .all(|display| display.connected && display.running)
    };
    let runtime = wait_for_runtime(&portal, Some(runtime), both);
    let theme_of = |runtime: &RuntimeState, monitor: &sucrose_platform::MonitorInfo| {
        runtime
            .displays
            .iter()
            .find(|display| display.device_name == monitor.id)
            .and_then(|display| display.theme.clone())
    };
    assert_eq!(theme_of(&runtime, &first).as_deref(), Some("gif-anim"));
    assert_eq!(theme_of(&runtime, &last).as_deref(), Some("gif-two"));
    assert!(
        runtime.displays[0].rect[0] <= runtime.displays[1].rect[0],
        "left to right: {:?}",
        runtime.displays
    );
    assert_eq!(
        runtime.selected.as_deref(),
        Some("gif-anim"),
        "the target is the first monitor"
    );

    // The target moves to the other monitor: only the setting and what is selected change.
    portal.request(&PortalRequest::Change(SettingChange::ScreenDevice(last.id.clone())));
    let runtime = wait_for_runtime(&portal, None, |runtime| runtime.selected.as_deref() == Some("gif-two"));
    assert!(both(&runtime), "no renderer changed: {runtime:?}");
    assert_eq!(service.settings_file()["Engine"]["ScreenDevice"], last.id.as_str());
    assert!(
        renderer_logs_by_slot(&service)
            .values()
            .all(|log| starts(log).len() == 1),
        "no renderer restarted for a new target"
    );

    // A Use goes to the target monitor: its renderer restarts on the new theme, the other one is not touched.
    assert_eq!(use_theme(&mut portal, "gif-three"), UseOutcome::Applied);
    let runtime = wait_for_runtime(&portal, None, |runtime| {
        both(runtime) && runtime.selected.as_deref() == Some("gif-three")
    });
    assert_eq!(theme_of(&runtime, &last).as_deref(), Some("gif-three"));
    assert_eq!(theme_of(&runtime, &first).as_deref(), Some("gif-anim"));
    // The renderer of the target monitor ends and comes back on the new theme: wait for its second engine start.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let after = loop {
        let by_slot = renderer_logs_by_slot(&service);
        if by_slot.values().any(|log| starts(log).len() >= 2) {
            break by_slot;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "no renderer started a second time: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    let restarted: Vec<u32> = after
        .iter()
        .filter(|(_, log)| starts(log).len() >= 2)
        .map(|(slot, _)| *slot)
        .collect();
    assert_eq!(restarted.len(), 1, "exactly one renderer restarted: {after:?}");
    assert!(
        after
            .iter()
            .filter(|(slot, _)| !restarted.contains(slot))
            .all(|(_, log)| starts(log).len() == 1),
        "the other monitor kept its single engine start: {after:?}"
    );
    let stored = &service.settings_file()["Engine"]["DisplayAssignments"];
    let themes: Vec<(&str, &str)> = stored
        .as_array()
        .expect("the assignments are stored")
        .iter()
        .map(|entry| {
            (
                entry["DeviceName"].as_str().unwrap_or(""),
                entry["Theme"].as_str().unwrap_or(""),
            )
        })
        .collect();
    assert!(themes.contains(&(last.id.as_str(), "gif-three")), "{themes:?}");
    assert!(themes.contains(&(first.id.as_str(), "gif-anim")), "{themes:?}");

    // Remove Wallpaper frees the target monitor: its renderer ends, its entry leaves the file, the other plays on.
    portal.request(&PortalRequest::RemoveWallpaper {
        monitor_id: Some(last.stable_id().to_owned()),
    });
    let runtime = wait_for_runtime(&portal, None, |runtime| {
        runtime
            .displays
            .iter()
            .any(|display| display.device_name == last.id && display.theme.is_none() && !display.running)
    });
    assert!(
        runtime.displays.iter().any(|display| display.device_name == first.id
            && display.running
            && display.theme.as_deref() == Some("gif-anim")),
        "the other monitor plays on: {runtime:?}"
    );
    assert_eq!(runtime.selected, None, "the target monitor shows nothing now");
    let stored = service.settings_file();
    let entries = stored["Engine"]["DisplayAssignments"]
        .as_array()
        .expect("the assignments are stored");
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0]["DeviceName"], first.id.as_str());
    // The theme itself is untouched.
    assert!(
        service
            .dir
            .join("Library")
            .join("gif-three")
            .join("SucroseInfo.json")
            .is_file()
    );
}

/// The text of the service logs of `service` (`<data>/Log/Service.<date>.log`), empty while there is none yet.
fn service_log(service: &TestService) -> String {
    let Ok(entries) = std::fs::read_dir(service.dir.join("Log")) else {
        return String::new();
    };
    let mut files: Vec<(String, String)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("Service.").then_some(())?;
            Some((name, std::fs::read_to_string(entry.path()).ok()?))
        })
        .collect();
    files.sort();
    files.into_iter().map(|(_, text)| text).collect()
}

/// Waits until `done` holds for the service log and returns it; fails after 60 s.
fn wait_for_service_log(service: &TestService, what: &str, done: impl Fn(&str) -> bool) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let log = service_log(service);
        if done(&log) {
            return log;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the service log never showed {what}: {log}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// The engine starts of every renderer log together.
fn total_engine_starts(service: &TestService) -> usize {
    renderer_logs_by_slot(service)
        .values()
        .map(|log| starts(log).len())
        .sum()
}

/// Waits until the renderer logs hold `count` engine starts altogether, and returns the logs by slot.
fn wait_for_total_engine_starts(service: &TestService, count: usize) -> BTreeMap<u32, String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 60));
    loop {
        if total_engine_starts(service) >= count {
            return renderer_logs_by_slot(service);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{count} engine starts were expected, seen {}: {:?}",
            total_engine_starts(service),
            renderer_logs_by_slot(service)
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Waits until the surface of the renderer of every one of `slots` slots was placed last with `picture`, which the line
/// the macOS surface logs for it holds.
#[cfg(target_os = "macos")]
fn wait_for_pictures(service: &TestService, slots: usize, picture: &str) {
    let last_placement = |log: &str| -> Option<String> {
        common::macos::last_run(log)
            .lines()
            .rfind(|line| {
                line.contains("desktop surface attached") || line.contains("the view of the desktop surface placed")
            })
            .map(str::to_owned)
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let by_slot = renderer_logs_by_slot(service);
        let placed: Vec<Option<String>> = by_slot.values().map(|log| last_placement(log)).collect();
        if placed.len() == slots
            && placed
                .iter()
                .all(|line| line.as_ref().is_some_and(|line| line.contains(picture)))
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "not every one of {slots} surfaces was placed with {picture}: {placed:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Per display on two monitors, then Span, Duplicate and Per display again through `SettingChange::DisplayScreenType`:
/// Span runs one renderer over the union of the monitors (the service log's `wallpaper placed` line names `span:all`
/// and the union), Duplicate one renderer on each monitor with the selected theme, and Per display gives each monitor
/// its own theme back. It plays real wallpapers on two monitors from a scratch data folder, so it runs on purpose and
/// skips with fewer than two. On macOS, where a window shows on one display only, Span keeps one renderer per monitor,
/// each with the union as its picture, and Duplicate takes the picture away again with no new renderer (D-075).
#[test]
#[ignore = "plays wallpapers on two monitors from a scratch data folder; plan 43 runs it"]
#[allow(clippy::print_stderr)]
fn a_display_mode_change_moves_the_wallpaper_to_the_union_and_back() {
    const NAME: &str = "a_display_mode_change_moves_the_wallpaper_to_the_union_and_back";
    if !service_runs(NAME) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _second = common::macos::second_display();
    let mut monitors = common::monitors();
    monitors.sort_by(|a, b| a.id.cmp(&b.id));
    if monitors.len() < 2 {
        eprintln!("{NAME}: skipped: fewer than two monitors are connected");
        return;
    }
    // Both monitors are assigned, so Per display plays one renderer on each.
    let (first, last) = (monitors[0].clone(), monitors[monitors.len() - 1].clone());
    let entry = |monitor: &sucrose_platform::MonitorInfo, theme: &str| json!({ "MonitorId": monitor.stable_id(), "DeviceName": monitor.id, "Theme": theme });
    let service = TestService::start(
        "display-mode",
        &json!({
            "Library": { "Selected": "gif-anim" },
            "Engine": {
                "Gif": "XavierLive",
                "DisplayScreenType": "PerDisplay",
                "ScreenDevice": "",
                "DisplayAssignments": [entry(&first, "gif-anim"), entry(&last, "gif-two")],
            },
        }),
    );
    for theme in ["gif-anim", "gif-two"] {
        write_gif_theme(&service, theme);
    }
    let service = service.restart();
    let (mut portal, welcome) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { runtime, .. } = welcome else {
        panic!("the first event is the Welcome: {welcome:?}");
    };
    let slots = monitors.len();
    let theme_of = |runtime: &RuntimeState, monitor: &sucrose_platform::MonitorInfo| {
        runtime
            .displays
            .iter()
            .find(|display| display.device_name == monitor.id)
            .and_then(|display| display.theme.clone())
    };

    // Per display: every connected monitor plays, the first its own theme and the last another one.
    let after_start = wait_for_total_engine_starts(&service, slots);
    assert_eq!(after_start.len(), slots, "one renderer per monitor: {after_start:?}");
    let runtime = wait_for_runtime(&portal, Some(runtime), |runtime| {
        runtime.displays.len() == slots && runtime.displays.iter().all(|display| display.running)
    });
    assert_eq!(theme_of(&runtime, &first).as_deref(), Some("gif-anim"));
    assert_eq!(theme_of(&runtime, &last).as_deref(), Some("gif-two"));

    // Span: one renderer over the union of the monitors, playing the selected theme. On macOS one renderer per monitor
    // stays, each with the union as its picture.
    portal.request(&PortalRequest::Change(SettingChange::DisplayScreenType(
        DisplayScreenType::SpanAcross,
    )));
    let union = {
        let left = monitors
            .iter()
            .map(|monitor| monitor.rect.left)
            .min()
            .expect("a monitor");
        let top = monitors
            .iter()
            .map(|monitor| monitor.rect.top)
            .min()
            .expect("a monitor");
        let right = monitors
            .iter()
            .map(|monitor| monitor.rect.right)
            .max()
            .expect("a monitor");
        let bottom = monitors
            .iter()
            .map(|monitor| monitor.rect.bottom)
            .max()
            .expect("a monitor");
        if cfg!(target_os = "macos") {
            format!("picture=Some(RectPx {{ left: {left}, top: {top}, right: {right}, bottom: {bottom} }})")
        } else {
            format!("rect=[{left}, {top}, {right}, {bottom}]")
        }
    };
    #[cfg(not(target_os = "macos"))]
    {
        let log = wait_for_service_log(&service, "the span placement", |log| {
            log.lines()
                .any(|line| line.contains("wallpaper placed") && line.contains("monitor=span:all"))
        });
        let placed = log
            .lines()
            .rev()
            .find(|line| line.contains("wallpaper placed") && line.contains("monitor=span:all"))
            .expect("the span line");
        assert!(
            placed.contains(&union),
            "the span covers the union of the monitors ({union}): {placed}"
        );
    }
    let runtime = wait_for_runtime(&portal, None, |runtime| {
        runtime
            .displays
            .iter()
            .all(|display| display.running && display.theme.as_deref() == Some("gif-anim"))
    });
    assert_eq!(runtime.displays.len(), slots);
    let by_slot = wait_for_total_engine_starts(&service, slots + 1);
    assert_eq!(
        total_engine_starts(&service),
        slots + 1,
        "exactly one renderer started for the span: {by_slot:?}"
    );
    #[cfg(not(target_os = "macos"))]
    assert!(
        by_slot.values().any(|log| log.contains("monitor=span:all")),
        "the new renderer was assigned the span target: {by_slot:?}"
    );
    #[cfg(target_os = "macos")]
    wait_for_pictures(&service, slots, &union);
    assert_eq!(service.settings_file()["Engine"]["DisplayScreenType"], "SpanAcross");

    // Duplicate: the span renderer ends and every monitor gets a renderer with the selected theme.
    portal.request(&PortalRequest::Change(SettingChange::DisplayScreenType(
        DisplayScreenType::SameDuplicate,
    )));
    #[cfg(not(target_os = "macos"))]
    {
        let runtime = wait_for_runtime(&portal, None, |runtime| {
            runtime.displays.len() == slots
                && runtime
                    .displays
                    .iter()
                    .all(|display| display.running && display.theme.as_deref() == Some("gif-anim"))
                && runtime.displays.iter().all(|display| display.engine.is_some())
        });
        assert_eq!(
            theme_of(&runtime, &last).as_deref(),
            Some("gif-anim"),
            "both monitors play the selected theme"
        );
        wait_for_total_engine_starts(&service, slots + 1 + slots);
    }
    // No runtime state changes on macOS: the same renderers go on with the same theme and lose the picture.
    #[cfg(target_os = "macos")]
    {
        wait_for_pictures(&service, slots, "picture=None");
        assert_eq!(
            total_engine_starts(&service),
            slots + 1,
            "Duplicate keeps the renderers of the span"
        );
    }
    let log = service_log(&service);
    for monitor in &monitors {
        assert!(
            log.lines().any(|line| line.contains("wallpaper placed")
                && line.contains(&format!("monitor={}", monitor.id))
                && line.contains("theme=\"gif-anim\"")),
            "{} was placed with the selected theme: {log}",
            monitor.id
        );
    }
    assert_eq!(service.settings_file()["Engine"]["DisplayScreenType"], "SameDuplicate");

    // Per display again: the stored assignments come back.
    portal.request(&PortalRequest::Change(SettingChange::DisplayScreenType(
        DisplayScreenType::PerDisplay,
    )));
    let runtime = wait_for_runtime(&portal, None, |runtime| {
        runtime.displays.len() == slots
            && runtime.displays.iter().all(|display| display.running)
            && runtime
                .displays
                .iter()
                .find(|display| display.device_name == last.id)
                .is_some_and(|display| display.theme.as_deref() == Some("gif-two"))
    });
    assert_eq!(theme_of(&runtime, &first).as_deref(), Some("gif-anim"));
    assert_eq!(service.settings_file()["Engine"]["DisplayScreenType"], "PerDisplay");
}

/// Two theme switches in a row on the OS web view, WebView2 (the Round A CEF close lesson): the renderer of each theme closes its
/// controller before the surface goes, the service starts the next one, and the logs show the close and nothing that
/// went wrong ([`webview2_switch_problems`]: no WARN but D-040's late browser exit, every renderer on the profile kind
/// it wanted). It plays real wallpapers, so it skips where CEF or WebView2 is not available. With several monitors every
/// monitor's renderer is checked. On macOS it is WKWebView, whose renderer says that it stopped.
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "plays on the runner's desktop; the step macOS service tests on the new engines runs it"
)]
fn switching_web_themes_on_webview2_closes_each_renderer_cleanly() {
    const NAME: &str = "switching_web_themes_on_webview2_closes_each_renderer_cleanly";
    if !service_runs(NAME) || !needs(NAME, Need::OsWebView) {
        return;
    }
    let service = TestService::start("webview2-switch", &json!({ "Engine": { "Web": "WebViewLive" } }));
    copy_web_fixture(&service, "hello");
    copy_web_fixture(&service, "storage");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || !webview2_is_ready(&report) {
        skipped(
            "switching_web_themes_on_webview2_closes_each_renderer_cleanly",
            "the WebView2 Runtime is missing",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    wait_for_engine_starts_on_every_slot(&service, 1);
    assert_eq!(use_theme(&mut portal, "storage"), UseOutcome::Applied);
    wait_for_engine_starts_on_every_slot(&service, 2);
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);

    let by_slot = wait_for_engine_starts_on_every_slot(&service, 3);

    for (slot, logs) in &by_slot {
        let closed = logs.matches(OS_WEB_VIEW_CLOSED).count();
        assert!(
            closed >= 2,
            "the first two renderers of slot {slot} logged their close ({closed}): {logs}"
        );
        assert!(
            starts(logs)
                .iter()
                .all(|line| line.contains(&format!("engine=\"{OS_WEB_VIEW_ENGINE}\""))),
            "every renderer of slot {slot} plays on {OS_WEB_VIEW_ENGINE}: {logs}"
        );
        let problems = webview2_switch_problems(logs);
        assert!(
            problems.is_empty(),
            "the switches of slot {slot} went wrong: {problems:#?}\n{logs}"
        );
    }
}

/// The WARN a closing WebView2 renderer logs when its browser process outlasts the exit-wait bound
/// (`BROWSER_EXIT_WAIT` in crates/sucrose-engine-webview2/src/host.rs, D-040).
const LATE_BROWSER_EXIT: &str =
    "the WebView2 browser process did not exit in time; its profile folder may still be in use";

/// What one slot's WebView2 renderer logs show went wrong across theme switches, one entry per problem; empty when
/// nothing did. D-040 bounds how long a closing renderer waits for its browser process and logs [`LATE_BROWSER_EXIT`]
/// when the browser outlasts the bound. A busy machine causes that: the browser's shutdown makes no progress while every
/// CPU it may use is taken, and on the 4-vCPU CI runners the i686 leg's first close outlasted the bound in 2 of 9 runs
/// (debug session i686-webview2-exit-wait-flaky), so that WARN alone is no failure. What a late exit could cost is a
/// problem: the next renderer's environment failing on the folder ("trying once more"), no profile folder at all ("no
/// web profile folder"), or a renderer on another profile kind than it wanted (the folder's lock still held). Every
/// other WARN is a problem too, and every started renderer must have logged its profile, so the kind check cannot pass
/// on a log without profile lines.
fn webview2_switch_problems(log: &str) -> Vec<String> {
    let mut problems: Vec<String> = log
        .lines()
        .filter(|line| line.contains(" WARN ") && !line.contains(LATE_BROWSER_EXIT))
        .map(|line| format!("a WARN: {line}"))
        .collect();
    let profiles: Vec<&str> = log.lines().filter(|line| line.contains(" web profile kind=")).collect();
    for line in &profiles {
        match profile_kinds(line) {
            Some((kind, wanted)) if kind == wanted => {}
            Some((kind, wanted)) => problems.push(format!("a renderer runs on {kind} but wanted {wanted}: {line}")),
            None => problems.push(format!("a web profile line without kind and wanted first: {line}")),
        }
    }
    let started = starts(log).len();
    if profiles.len() < started {
        problems.push(format!(
            "{started} engine start(s) but {} web profile line(s)",
            profiles.len()
        ));
    }
    problems
}

/// The `kind` and `wanted` fields of a renderer's `web profile` line, the first two fields of that line.
fn profile_kinds(line: &str) -> Option<(&str, &str)> {
    let (_, fields) = line.split_once(" web profile ")?;
    let mut fields = fields.split_whitespace();
    let kind = fields.next()?.strip_prefix("kind=")?;
    let wanted = fields.next()?.strip_prefix("wanted=")?;
    Some((kind, wanted))
}

/// Slot 0's renderer log as the switching test read it in the two i686 CI runs that failed on the late-exit WARN (runs
/// 47478931003 and 47487300147, 2026-12-05): three renderers on the persistent profile, the first one's browser process
/// past the exit-wait bound (elapsed_ms=1519 and 1517), nothing else wrong.
const CI_LATE_EXIT_LOGS: [&str; 2] = [
    include_str!("fixtures/renderer-logs/webview2-switch-late-exit-i686-47478931003.txt"),
    include_str!("fixtures/renderer-logs/webview2-switch-late-exit-i686-47487300147.txt"),
];

/// The check of the switching test lets D-040's late browser exit through, in the two CI logs that failed on it and
/// alone, and fails on each consequence a late exit could have, on any other WARN and on a start without its profile
/// line. It reads text only and opens nothing.
#[test]
fn the_webview2_switch_check_allows_the_late_browser_exit_and_nothing_else() {
    const RETRY: &str = "2026-12-05T04:43:23.100000Z  WARN sucrose_engine_webview2::host::imp: the WebView2 environment \
                         failed, trying once more error=The group or resource is not in the correct state to perform \
                         the requested operation. (0x8007139F)";
    const NO_FOLDER: &str = "2026-12-05T04:43:22.700000Z  WARN sucrose_engine_webview2::engine: no web profile folder; the \
                             page keeps nothing error=Access is denied. (os error 5) engine=\"WebView2\" slot=0";
    const OTHER: &str = "2026-12-05T04:43:22.700000Z  WARN sucrose_engine_webview2::engine: no remote debugging port for \
                         this renderer error=the port is out of range slot=0";
    let fails_on = |log: &str, needle: &str, case: &str| {
        let problems = webview2_switch_problems(log);
        assert!(
            problems.iter().any(|problem| problem.contains(needle)),
            "{case}: a problem names {needle:?}: {problems:#?}"
        );
    };

    let late_exit_alone = format!(
        "2026-12-05T04:43:22.314138Z  WARN sucrose_engine_webview2::host::imp: {LATE_BROWSER_EXIT} elapsed_ms=1519"
    );
    assert_eq!(webview2_switch_problems(&late_exit_alone), Vec::<String>::new());

    for log in CI_LATE_EXIT_LOGS {
        assert_eq!(starts(log).len(), 3, "the fixture holds three renderers");
        assert_eq!(
            log.matches(LATE_BROWSER_EXIT).count(),
            1,
            "the fixture holds one late exit"
        );
        assert_eq!(
            webview2_switch_problems(log),
            Vec::<String>::new(),
            "a late exit alone is no failure"
        );
        let clean: String = log
            .lines()
            .filter(|line| !line.contains(LATE_BROWSER_EXIT))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(webview2_switch_problems(&clean), Vec::<String>::new(), "a clean switch");

        // The profile line of the renderer that started after the late exit.
        let next = log
            .lines()
            .filter(|line| line.contains(" web profile kind="))
            .nth(1)
            .expect("the fixture's second renderer logged its profile");
        assert_eq!(profile_kinds(next), Some(("Persistent", "Persistent")));

        fails_on(
            &log.replacen(next, &format!("{next}\n{RETRY}"), 1),
            RETRY,
            "a retry of the environment",
        );
        fails_on(&log.replacen(next, NO_FOLDER, 1), NO_FOLDER, "no profile folder");
        fails_on(
            &log.replacen(next, NO_FOLDER, 1),
            "3 engine start(s) but 2 web profile line(s)",
            "no profile line",
        );
        let other_kind = next.replacen("kind=Persistent", "kind=Ephemeral", 1);
        fails_on(
            &log.replacen(next, &other_kind, 1),
            &other_kind,
            "another profile kind than wanted",
        );
        fails_on(
            &log.replacen(next, &format!("{next}\n{OTHER}"), 1),
            OTHER,
            "another WARN",
        );
        let renamed = next.replacen(" web profile kind=", " web profile folder kind=", 1);
        fails_on(
            &log.replacen(next, &renamed, 1),
            "3 engine start(s) but 2 web profile line(s)",
            "a renamed line",
        );
    }
}

/// A WebView2 renderer closed just after its start on a profile folder that was never used lets go of it at once
/// (debug session webview2-browser-exit-slow, D-041). With Edge SmartScreen on, the first navigation of a new folder sent
/// a SmartScreen check, and a close while it was in flight kept the browser process about 6 s, so a quick theme switch
/// waited that long for the next page. Every folder here is new (the scratch folder is made again and an ephemeral
/// folder is emptied at every start), and the GIF theme that follows starts no browser on them. "At once" is within the
/// exit-wait bound (`BROWSER_EXIT_WAIT`, 1.5 s): while the whole test suite runs, such a close nearly always takes the
/// Runtime's own slower shutdown path, which ended 0.82-1.25 s after the close (debug session
/// webview2-browser-exit-can-exce). It plays real wallpapers, so it skips where WebView2 is not available. On macOS no
/// browser process reports its exit: there the closed renderer has ended and none of its WebKit processes is left after
/// 10 s (06-39).
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "plays on the runner's desktop; the step macOS service tests on the new engines runs it"
)]
#[allow(clippy::print_stderr)]
fn a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once() {
    const TEST: &str = "a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once";
    if !service_runs(TEST) || !needs(TEST, Need::OsWebView) {
        return;
    }
    // WebKit's processes are started by launchd, so those of the renderer are the ones that were not there before.
    #[cfg(target_os = "macos")]
    let before = common::macos::webkit_processes();
    let service = TestService::start("webview2-early-close", &json!({ "Engine": { "Web": "WebViewLive" } }));
    copy_web_fixture(&service, "hello");
    write_gif_theme(&service, "gif");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || !webview2_is_ready(&report) {
        skipped(TEST, "the WebView2 Runtime is missing");
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    let first = wait_for_engine_starts_polling(&service, 1, std::time::Duration::from_millis(10));
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{OS_WEB_VIEW_ENGINE}\"")))
    {
        skipped(TEST, "the OS web view did not start the wallpaper here");
        return;
    }
    // The processes to see end, noted while their renderers run: at least one WebContent process has to be among them.
    #[cfg(target_os = "macos")]
    let (renderers, processes) = {
        let renderers: Vec<u32> = service_log(&service)
            .lines()
            .filter(|line| line.contains("renderer connected"))
            .filter_map(common::macos::pid_of)
            .collect();
        assert!(
            !renderers.is_empty(),
            "no renderer connected: {}",
            service_log(&service)
        );
        let processes = common::macos::wait_seen("a WebContent process of the renderer", 10, || {
            let new = common::macos::new_webkit_processes(&before);
            if new.values().any(|name| name == common::macos::WEBKIT_PROGRAMS[0]) {
                Ok(new)
            } else {
                Err(format!("new WebKit processes: {new:?}"))
            }
        })
        .unwrap_or_else(|problem| panic!("{problem}"));
        (renderers, processes)
    };
    // Every monitor's renderer started (the wait is per slot and polls fast): they are closed just after their own start,
    // while the first navigation is under way.
    assert_eq!(use_theme(&mut portal, "gif"), UseOutcome::Applied);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let by_slot = loop {
        let by_slot = renderer_logs_by_slot(&service);
        if first
            .keys()
            .all(|slot| by_slot.get(slot).is_some_and(|log| log.contains(OS_WEB_VIEW_CLOSED)))
        {
            break by_slot;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the OS web view renderer of every slot did not close: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    };

    #[cfg(not(target_os = "macos"))]
    for slot in first.keys() {
        // The renderer's `BROWSER_EXIT_WAIT` (crates/sucrose-engine-webview2/src/host.rs), in milliseconds.
        const BROWSER_EXIT_WAIT_MS: u64 = 1500;
        let logs = &by_slot[slot];
        let exits: Vec<u64> = logs
            .lines()
            .filter(|line| line.contains("webview2 browser process exited"))
            .filter_map(|line| line.split("elapsed_ms=").nth(1))
            .filter_map(|rest| rest.split_whitespace().next()?.parse().ok())
            .collect();
        assert_eq!(
            exits.len(),
            1,
            "the closed renderer of slot {slot} saw its browser process exit within the bound: {logs}"
        );
        assert!(
            exits.iter().all(|elapsed| *elapsed < BROWSER_EXIT_WAIT_MS),
            "the browser process of slot {slot} exited within the exit-wait bound of the close: {exits:?}"
        );
        assert!(!logs.contains("did not exit in time"), "slot {slot}: {logs}");
        assert!(!logs.contains("no web profile folder"), "slot {slot}: {logs}");
    }
    #[cfg(target_os = "macos")]
    {
        for &renderer in &renderers {
            assert!(
                common::wait_until_gone(renderer, 10.0).is_some(),
                "the closed renderer {renderer} still runs"
            );
        }
        let closed = std::time::Instant::now();
        let left = loop {
            let alive: Vec<u32> = processes
                .keys()
                .copied()
                .filter(|pid| common::process_alive(*pid))
                .collect();
            if alive.is_empty() || closed.elapsed() > std::time::Duration::from_secs(10) {
                break alive;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        eprintln!(
            "{TEST}: {} of {} WebKit processes left after {:.2} s",
            left.len(),
            processes.len(),
            closed.elapsed().as_secs_f64()
        );
        for &pid in &left {
            common::kill_process(pid);
        }
        assert!(
            left.is_empty(),
            "WebKit processes {left:?} outlived their renderer by 10 s"
        );
        for slot in first.keys() {
            let logs = &by_slot[slot];
            assert!(!logs.contains("no web profile folder"), "slot {slot}: {logs}");
        }
    }
}

/// The WebView2 SmartScreen setting is read from the file at the start (D-041): with `Engine.WebViewSmartScreen` true a
/// Web wallpaper on WebView2 starts without `msSmartScreenProtection` in its switches (the legacy `disable-features`
/// items stay) and its `chromium switches` line says `webview_smartscreen=true`. It plays real wallpapers, so it skips
/// where WebView2 is not available.
#[test]
fn the_webview2_smartscreen_setting_leaves_the_smartscreen_switch_out_of_the_renderer() {
    const TEST: &str = "the_webview2_smartscreen_setting_leaves_the_smartscreen_switch_out_of_the_renderer";
    if !service_runs(TEST) || !needs(TEST, Need::Windows("SmartScreen is WebView2's")) {
        return;
    }
    let service = TestService::start(
        "webview2-smartscreen-on",
        &json!({ "Engine": { "Web": "WebViewLive", "WebViewSmartScreen": true } }),
    );
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || !webview2_is_ready(&report) {
        skipped(TEST, "the WebView2 Runtime is missing");
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains("engine=\"WebView2\""))
    {
        skipped(TEST, "WebView2 did not start the wallpaper here");
        return;
    }
    for (slot, logs) in &first {
        let switches: Vec<&str> = logs.lines().filter(|line| line.contains("chromium switches")).collect();
        assert_eq!(
            switches.len(),
            1,
            "one renderer of slot {slot} logged its switches: {logs}"
        );
        let line = switches[0];
        assert!(line.contains("webview_smartscreen=true"), "slot {slot}: {line}");
        assert!(
            line.contains("IsolateOrigins"),
            "the legacy items stay on slot {slot}: {line}"
        );
        assert!(
            !line.contains("msSmartScreenProtection"),
            "SmartScreen is left on on slot {slot}: {line}"
        );
    }
}

/// The restart prompt's "Restart now" (D-17): with a Web wallpaper running on CEF, turning Allow invalid certificates on
/// is saved and broadcast, the runtime state names CEF among the engines that run, and RestartWallpapers for CEF ends that
/// renderer and starts a new one that reads the switch (its log says so). A restart asked for another engine leaves the
/// renderer alone. It plays a real wallpaper, so it runs on purpose and skips where CEF is not installed.
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; plan 16 runs it"]
fn restart_now_restarts_only_the_affected_wallpapers() {
    const NAME: &str = "restart_now_restarts_only_the_affected_wallpapers";
    if !service_runs(NAME) || !needs(NAME, Need::Cef) {
        return;
    }
    let service = TestService::start("restart-now", &json!({}));
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) {
        skipped(
            "restart_now_restarts_only_the_affected_wallpapers",
            "CEF is not installed next to the executable",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &first {
        assert!(
            log.contains("allow_invalid_certificates=false"),
            "certificates are validated by default on slot {slot}: {log}"
        );
    }
    // The runtime state names the engine of the wallpaper that runs, once its renderer is up.
    let runtime = runtime_with_an_engine(&portal);
    assert!(
        runtime
            .running_engines
            .iter()
            .all(|(_, engine)| *engine == EngineType::CefSharpLive),
        "{runtime:?}"
    );

    // Saved first: the change comes back as Changed, whatever happens to the wallpaper.
    portal.request(&PortalRequest::Change(SettingChange::AllowInvalidCertificates(true)));
    portal.wait_for(
        "Changed for the certificate switch",
        ANSWER_TIMEOUT,
        |event| match event {
            PortalEvent::Changed(SettingChange::AllowInvalidCertificates(true)) => Some(()),
            _ => None,
        },
    );
    assert_eq!(service.settings_file()["Engine"]["AllowInvalidCertificates"], true);
    let by_slot = renderer_logs_by_slot(&service);
    assert!(
        exactly_one_start_per_slot(&by_slot),
        "a saved setting never restarts the wallpaper by itself, one start on every slot: {by_slot:?}"
    );

    // Another engine's restart changes nothing.
    portal.request(&PortalRequest::RestartWallpapers {
        engines: vec![EngineType::MpvPlayerLive],
    });
    std::thread::sleep(std::time::Duration::from_secs(2));
    let by_slot = renderer_logs_by_slot(&service);
    assert!(
        exactly_one_start_per_slot(&by_slot),
        "a restart of mpv leaves the CEF renderer alone, one start on every slot: {by_slot:?}"
    );

    portal.request(&PortalRequest::RestartWallpapers {
        engines: vec![EngineType::CefSharpLive],
    });
    let after = wait_for_engine_starts_on_every_slot(&service, 2);
    for (slot, log) in &after {
        assert!(
            log.contains("allow_invalid_certificates=true"),
            "the new renderer of slot {slot} reads the switch: {log}"
        );
    }
}

/// WebView2 switches saved from a Portal client reach the next renderer (D-17, WAPI-10): with a Web wallpaper on
/// WebView2, the legacy defaults plus `Translate` in `disable-features` are saved through `WebArguments`, stored in the
/// legacy list form, and `RestartWallpapers` for WebView2 starts a renderer whose `chromium switches` line has the
/// merged value, while the first renderer did not have it. It plays a real wallpaper, so it runs on purpose and skips
/// where WebView2 cannot play Web here.
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; plan 26 runs it"]
fn saved_webview2_arguments_reach_the_restarted_renderer() {
    const TEST: &str = "saved_webview2_arguments_reach_the_restarted_renderer";
    if !service_runs(TEST)
        || !needs(
            TEST,
            Need::Windows("WKWebView has no browser arguments, 06-CONTEXT D-22"),
        )
    {
        return;
    }
    let service = TestService::start("webview2-arguments", &json!({ "Engine": { "Web": "WebViewLive" } }));
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || !webview2_is_ready(&report) {
        skipped(TEST, "the WebView2 Runtime is missing");
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains("engine=\"WebView2\""))
    {
        skipped(
            TEST,
            "WebView2 did not start the wallpaper here (the service fell back to another engine)",
        );
        return;
    }
    for (slot, log) in &first {
        assert!(
            !log.contains("Translate"),
            "the legacy defaults do not name Translate on slot {slot}: {log}"
        );
    }

    // The list the editor would start from: the legacy defaults, with Translate added to disable-features.
    portal.request(&PortalRequest::GetArguments {
        engine: EngineType::WebViewLive,
    });
    let mut list = portal.wait_for("Arguments answer for WebView2", ANSWER_TIMEOUT, |event| match event {
        PortalEvent::Arguments {
            engine: EngineType::WebViewLive,
            user,
            ..
        } => Some(user),
        _ => None,
    });
    let disabled = list
        .iter_mut()
        .find(|switch| switch.name == "disable-features")
        .expect("the legacy defaults carry disable-features");
    let merged = format!("{},Translate", disabled.value.as_deref().unwrap_or_default());
    disabled.value = Some(merged);

    portal.request(&PortalRequest::Change(SettingChange::WebArguments(list.clone())));
    let stored = portal.wait_for(
        "Changed for the WebView2 switches",
        ANSWER_TIMEOUT,
        |event| match event {
            PortalEvent::Changed(SettingChange::WebArguments(stored)) => Some(stored),
            PortalEvent::Rejected { reason, .. } => panic!("the list was refused: {reason}"),
            _ => None,
        },
    );
    assert_eq!(stored, list, "the service stores what it was sent");
    let stored = &service.settings_file()["Engine"]["WebArguments"];
    let stored = stored.as_array().expect("WebArguments is the legacy list");
    assert!(
        stored.iter().any(|entry| entry == "--disable-web-security"),
        "a flag is stored as --name: {stored:?}"
    );
    assert!(
        stored
            .iter()
            .filter_map(Value::as_str)
            .any(|entry| entry.starts_with("--disable-features=") && entry.ends_with(",Translate")),
        "a valued switch is stored as --name=value: {stored:?}"
    );
    let by_slot = renderer_logs_by_slot(&service);
    assert!(
        exactly_one_start_per_slot(&by_slot),
        "a saved setting never restarts the wallpaper by itself, one start on every slot: {by_slot:?}"
    );

    portal.request(&PortalRequest::RestartWallpapers {
        engines: vec![EngineType::WebViewLive],
    });
    let after = wait_for_engine_starts_on_every_slot(&service, 2);
    for (slot, logs) in &after {
        let switches: Vec<&str> = logs.lines().filter(|line| line.contains("chromium switches")).collect();
        assert_eq!(
            switches.len(),
            2,
            "two renderers of slot {slot} logged their switches: {logs}"
        );
        assert!(
            switches[1].contains("Translate") && switches[1].contains("disable-features="),
            "the second renderer of slot {slot} has the saved switch: {logs}"
        );
    }
}

/// The WebView2 SmartScreen switch of the Portal (D-041): with a Web wallpaper on WebView2, `WebViewSmartScreen(true)` is
/// saved, broadcast and written to `Engine.WebViewSmartScreen`, and restarts nothing by itself. A restart asked for CEF
/// leaves the renderer alone; `RestartWallpapers` for WebView2 starts a second renderer per slot whose `chromium
/// switches` line has no `msSmartScreenProtection` while the first one had it. It plays a real wallpaper, so it runs on
/// purpose and skips where WebView2 cannot play Web here.
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; quick 261128-0du runs it"]
fn webview2_smartscreen_saved_from_the_portal_restarts_only_the_webview2_wallpapers() {
    const TEST: &str = "webview2_smartscreen_saved_from_the_portal_restarts_only_the_webview2_wallpapers";
    if !service_runs(TEST) || !needs(TEST, Need::Windows("SmartScreen is WebView2's")) {
        return;
    }
    let service = TestService::start("webview2-smartscreen", &json!({ "Engine": { "Web": "WebViewLive" } }));
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || !webview2_is_ready(&report) {
        skipped(TEST, "the WebView2 Runtime is missing");
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains("engine=\"WebView2\""))
    {
        skipped(
            TEST,
            "WebView2 did not start the wallpaper here (the service fell back to another engine)",
        );
        return;
    }
    for (slot, log) in &first {
        assert!(
            log.contains("msSmartScreenProtection") && log.contains("webview_smartscreen=false"),
            "SmartScreen is off by default on slot {slot}: {log}"
        );
    }

    portal.request(&PortalRequest::Change(SettingChange::WebViewSmartScreen(true)));
    portal.wait_for(
        "Changed for the SmartScreen switch",
        ANSWER_TIMEOUT,
        |event| match event {
            PortalEvent::Changed(SettingChange::WebViewSmartScreen(true)) => Some(()),
            PortalEvent::Rejected { reason, .. } => panic!("the SmartScreen switch was refused: {reason}"),
            _ => None,
        },
    );
    assert_eq!(service.settings_file()["Engine"]["WebViewSmartScreen"], true);
    let by_slot = renderer_logs_by_slot(&service);
    assert!(
        exactly_one_start_per_slot(&by_slot),
        "a saved setting never restarts the wallpaper by itself, one start on every slot: {by_slot:?}"
    );

    // A restart asked for CEF changes nothing: the wallpaper runs on WebView2.
    portal.request(&PortalRequest::RestartWallpapers {
        engines: vec![EngineType::CefSharpLive],
    });
    std::thread::sleep(std::time::Duration::from_secs(2));
    let by_slot = renderer_logs_by_slot(&service);
    assert!(
        exactly_one_start_per_slot(&by_slot),
        "a restart of CEF leaves the WebView2 renderer alone, one start on every slot: {by_slot:?}"
    );

    portal.request(&PortalRequest::RestartWallpapers {
        engines: vec![EngineType::WebViewLive],
    });
    let after = wait_for_engine_starts_on_every_slot(&service, 2);
    for (slot, logs) in &after {
        let switches: Vec<&str> = logs.lines().filter(|line| line.contains("chromium switches")).collect();
        assert_eq!(
            switches.len(),
            2,
            "two renderers of slot {slot} logged their switches: {logs}"
        );
        assert!(
            switches[0].contains("msSmartScreenProtection"),
            "the first renderer of slot {slot} had SmartScreen off: {}",
            switches[0]
        );
        assert!(
            switches[1].contains("webview_smartscreen=true") && !switches[1].contains("msSmartScreenProtection"),
            "the second renderer of slot {slot} reads the saved setting: {}",
            switches[1]
        );
    }
}

/// Open DevTools (D-13): with a Web wallpaper running on CEF, the Portal's `OpenDevTools` for its monitor reaches that
/// monitor's renderer, which opens the developer tools, logs `devtools opened` and confirms, so the answer is `opened: true`.
/// A monitor without a wallpaper is answered `opened: false` and nothing opens. Nothing opens the developer tools before
/// the request. It plays a real wallpaper and opens a real DevTools window, so it runs on purpose and skips where CEF is
/// not installed. At its end the service is stopped with the window still open: the renderer closes the window, then the
/// browser, and comes to its own end ([`ends_with_devtools_open`]).
#[test]
#[ignore = "plays a Web wallpaper and opens DevTools on the desktop from a scratch data folder; plan 17 runs it"]
fn open_devtools_reaches_the_web_renderer() {
    let service = open_devtools_roundtrip(
        "open_devtools_reaches_the_web_renderer",
        "open-devtools",
        &json!({}),
        None,
    );
    if let Some(service) = service {
        ends_with_devtools_open(service);
    }
}

/// Closes `service` as Close Applications does and requires the CEF renderer that has a DevTools window open to end in
/// order: DevTools, the browser, the renderer. CEF that shuts down over an open DevTools window crashes most of the time,
/// and a service that is gone reports no crash of its renderer: this test was green on all eight macOS legs of runs
/// 51847276534, 51864882066 and 51877372415 while each of them wrote a crash report. So the test asks for every step.
///
/// DevTools may take longer than the engine waits for it, and CEF's own shutdown longer than the service waits for the
/// renderer. That is said and is no failure; a renderer that crashed is one ([`devtools_end_problem`]).
#[allow(clippy::print_stderr)]
fn ends_with_devtools_open(mut service: TestService) {
    // The answer came when the engine took the command. The first window after a build can take some seconds (a virus scan
    // on Windows, 5 s on 2026-12-26), and a renderer that is still opening it hears of the close too late.
    wait_for_renderer_log(&service, "DevTools window opened", os_secs(30, 90));
    let mut launcher = service.connect().expect("the service accepts a launcher");
    launcher
        .send(&ToService::Launch(Launch::CloseForUpdate))
        .expect("the request is sent");
    assert_eq!(launch_reply(&launcher), LaunchReply::Closing);
    assert!(
        service.exits_within(EXIT_TIMEOUT),
        "the service did not close: {}",
        service_log(&service)
    );

    let log = renderer_logs_by_slot(&service)
        .into_values()
        .find(|log| log.contains("devtools opened"))
        .expect("the renderer that opened DevTools has a log");
    let service_log = service_log(&service);
    for late in log
        .lines()
        .chain(service_log.lines())
        .filter(|line| line.contains(" in time"))
    {
        eprintln!("the end with DevTools open: {late}");
    }
    if let Some(problem) = devtools_end_problem(&log, &service_log) {
        panic!("{problem}: {log}\n{service_log}");
    }
}

/// The same steps with the web engine WebView2 (plan 25, D-13): skipped when WebView2 cannot play Web here (the service
/// then plays it with CEF, which the first test covers). Closing what it started is stopping the service, never input.
#[test]
#[ignore = "plays a Web wallpaper and opens DevTools on the desktop from a scratch data folder; plan 25 runs it"]
fn open_devtools_reaches_the_webview2_renderer() {
    let macos = Need::Windows("WKWebView's tools open in Safari, 06-CONTEXT D-22");
    if !needs("open_devtools_reaches_the_webview2_renderer", macos) {
        return;
    }
    open_devtools_roundtrip(
        "open_devtools_reaches_the_webview2_renderer",
        "open-devtools-webview2",
        &json!({ "Engine": { "Web": "WebViewLive" } }),
        Some("WebView2"),
    );
}

/// Plays the `hello` Web fixture on a scratch service with `overrides`, asks an unknown monitor and the real one to open
/// the developer tools and checks the answers and the renderer log. `engine` names the engine the renderer has to start;
/// the run is skipped when another one starts. The service with DevTools open, or `None` for a skipped run.
fn open_devtools_roundtrip(test: &str, scratch: &str, overrides: &Value, engine: Option<&str>) -> Option<TestService> {
    if !service_runs(test) || !needs(test, web_engine_need(engine.unwrap_or("Cef"))) {
        return None;
    }
    let service = TestService::start(scratch, overrides);
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) {
        skipped(test, "no web engine is installed next to the executable");
        return None;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 90));
    while !renderer_logs(&service).contains("engine started") {
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer did not start its engine: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if let Some(engine) = engine
        && !renderer_logs(&service).contains(&format!("engine started engine=\"{engine}\""))
    {
        skipped(
            test,
            &format!("{engine} did not start the wallpaper here (the service fell back to another engine)"),
        );
        return None;
    }
    assert!(
        !renderer_logs(&service).contains("devtools opened"),
        "nothing opens the developer tools by itself (D-13)"
    );
    // The monitor the wallpaper plays on, from the runtime state.
    let monitor = runtime_with_an_engine(&portal).running_engines[0].0.clone();
    let answer = |portal: &mut PortalClient| {
        portal.wait_for("DevToolsResult", ANSWER_TIMEOUT, |event| match event {
            PortalEvent::DevToolsResult { opened } => Some(opened),
            _ => None,
        })
    };

    // A monitor without a wallpaper has nothing to open.
    portal.request(&PortalRequest::OpenDevTools {
        monitor: "NO-SUCH-MONITOR".to_owned(),
    });
    assert!(!answer(&mut portal), "an unknown monitor opens nothing");
    assert!(!renderer_logs(&service).contains("devtools opened"));

    portal.request(&PortalRequest::OpenDevTools { monitor });
    assert!(
        answer(&mut portal),
        "the web renderer confirms that it opened the developer tools"
    );
    // The renderer logs it before it answers, but its log file is written by a thread of its own and can lag behind.
    wait_for_renderer_log(&service, "devtools opened", 10);

    // The answer says that the engine took the command, not that a window opened. CEF opens it in the renderer's process a
    // moment later, and the service starts a new renderer at once when that one crashes.
    #[cfg(target_os = "macos")]
    {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let log = service_log(&service);
        assert_eq!(
            common::macos::crashes(&log),
            0,
            "the renderer ended after it opened the developer tools: {log}"
        );
        for (slot, log) in &renderer_logs_by_slot(&service) {
            assert_eq!(starts(log).len(), 1, "the renderer of slot {slot} started again: {log}");
        }
    }
    Some(service)
}

/// The next runtime state that names the engine of a wallpaper that runs, skipping the other events.
fn runtime_with_an_engine(portal: &PortalClient) -> RuntimeState {
    portal.wait_for(
        "Runtime with a running engine",
        std::time::Duration::from_secs(60),
        |event| match event {
            PortalEvent::Runtime(runtime) if !runtime.running_engines.is_empty() => Some(runtime),
            _ => None,
        },
    )
}

/// Waits for an engine report whose first fallback satisfies `wanted`, skipping the other events.
fn wait_for_fallback(portal: &PortalClient, wanted: impl Fn(&FallbackView) -> bool) -> FallbackView {
    portal.wait_for(
        "engine report with the expected fallback",
        std::time::Duration::from_secs(os_secs(15, 30)),
        |event| match event {
            PortalEvent::Engines(report) => report.fallbacks.into_iter().find(&wanted),
            _ => None,
        },
    )
}

/// "Don't remind me for a day" (D-16): a Web wallpaper whose configured engine is WebView2 plays with CEF, the Portal is
/// told to notify; after SnoozeFallback the Warehouse field holds a quiet time and the report says notify false, also
/// after a restart. It plays a real wallpaper, so it runs on purpose and skips where CEF is not installed. WKWebView is
/// never missing on macOS, so there the pair is the other way round: CEF is configured and missing from a copy of the
/// program folder, and WKWebView plays.
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; plan 15 runs it"]
fn a_snoozed_fallback_is_not_announced_again() {
    const NAME: &str = "a_snoozed_fallback_is_not_announced_again";
    // The engine of the setting, the one that plays instead, and the field of each in the Warehouse section.
    let (configured, playing, snoozed, untouched) = if cfg!(target_os = "macos") {
        (
            EngineType::CefSharpLive,
            EngineType::WebViewLive,
            "CefSharpTime",
            "WebViewTime",
        )
    } else {
        (
            EngineType::WebViewLive,
            EngineType::CefSharpLive,
            "WebViewTime",
            "CefSharpTime",
        )
    };
    if !service_runs(NAME) || !needs(NAME, Need::OsWebView) {
        return;
    }
    // Declared before the service, so that the program folder outlives it.
    #[cfg(target_os = "macos")]
    let copy = {
        // The copy is made of a program folder that has CEF.
        if !needs(NAME, Need::Cef) {
            return;
        }
        common::macos::ProgramCopy::without_cef("snooze")
    };
    #[cfg(target_os = "macos")]
    let service = TestService::start_program(
        &copy.program(),
        "snooze",
        &json!({ "Engine": { "Web": "CefSharpLive" } }),
        "info",
    );
    #[cfg(not(target_os = "macos"))]
    let service = TestService::start("snooze", &json!({ "Engine": { "Web": "WebViewLive" } }));
    copy_web_fixture(&service, "hello");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) {
        skipped(
            "a_snoozed_fallback_is_not_announced_again",
            "CEF is not installed next to the executable",
        );
        return;
    }
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    // `use_theme` skips the engine reports that came with the Use, so ask for the current one.
    portal.request(&PortalRequest::DetectEngines);
    let fallback = wait_for_fallback(&portal, |_| true);
    assert_eq!(fallback.configured, configured);
    assert!(fallback.notify, "nothing was snoozed yet");

    portal.request(&PortalRequest::SnoozeFallback { engine: configured });

    let fallback = wait_for_fallback(&portal, |fallback| !fallback.notify);
    assert_eq!(fallback.playing, playing, "the fallback itself stays");
    let stored = service.settings_file()["Warehouse"][snoozed]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        !stored.is_empty() && !stored.starts_with("0001"),
        "the quiet time is stored: {stored:?}"
    );
    assert_eq!(
        service.settings_file()["Warehouse"][untouched],
        "0001-01-01T00:00:00",
        "the other engine's field is untouched"
    );
    drop(portal);

    let service = service.restart();
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "hello"), UseOutcome::Applied);
    portal.request(&PortalRequest::DetectEngines);
    let fallback = wait_for_fallback(&portal, |_| true);
    assert_eq!(fallback.configured, configured);
    assert!(!fallback.notify, "the snooze survives a restart");
}

#[test]
fn use_of_a_theme_for_a_newer_sucrose_is_refused_and_the_selection_is_unchanged() {
    if !service_runs("use_of_a_theme_for_a_newer_sucrose_is_refused_and_the_selection_is_unchanged") {
        return;
    }
    let service = TestService::start("use-newer", &json!({}));
    copy_fixture_library(&service);
    let (mut portal, _) = PortalClient::hello(&service, None);

    let outcome = use_theme(&mut portal, "newer-version");

    assert_eq!(outcome, UseOutcome::Refused(UseRefusal::NewerVersion));
    assert_eq!(service.settings_file()["Library"]["Selected"], "");
}

#[test]
fn use_of_a_name_that_leaves_the_library_or_does_not_exist_is_refused_as_not_found() {
    if !service_runs("use_of_a_name_that_leaves_the_library_or_does_not_exist_is_refused_as_not_found") {
        return;
    }
    let service = TestService::start("use-escape", &json!({}));
    copy_fixture_library(&service);
    let (mut portal, _) = PortalClient::hello(&service, None);

    for folder in ["../escape", "web/../video", "no-such-theme", ""] {
        let outcome = use_theme(&mut portal, folder);

        assert_eq!(outcome, UseOutcome::Refused(UseRefusal::NotFound), "folder {folder:?}");
    }
    assert_eq!(service.settings_file()["Library"]["Selected"], "");
}

#[test]
fn use_of_a_damaged_theme_is_refused_as_corrupt() {
    if !service_runs("use_of_a_damaged_theme_is_refused_as_corrupt") {
        return;
    }
    let service = TestService::start("use-corrupt", &json!({}));
    copy_fixture_library(&service);
    let (mut portal, _) = PortalClient::hello(&service, None);

    let outcome = use_theme(&mut portal, "broken-json");

    assert_eq!(outcome, UseOutcome::Refused(UseRefusal::Corrupt));
    assert_eq!(service.settings_file()["Library"]["Selected"], "");
}

/// Plan 11 runs this against the real service on the maintainer's screen; it needs two Video themes the gate accepts
/// in the library of `SUCROSE_DATA_DIR`. `SUCROSE_SWITCH_COUNT` (default 10) Uses alternate between them,
/// `SUCROSE_SWITCH_SECONDS` (default 10) apart, after `SUCROSE_SWITCH_DELAY` seconds (default 30) to start recording.
/// These are knobs of this test, not flags of the app.
#[test]
#[ignore = "drives the real service of SUCROSE_DATA_DIR and changes its wallpaper; plan 11 runs it"]
#[allow(clippy::print_stdout)]
fn use_switches_between_video_themes() {
    let count = env_number("SUCROSE_SWITCH_COUNT", 10);
    let seconds = env_number("SUCROSE_SWITCH_SECONDS", 10);
    let delay = env_number("SUCROSE_SWITCH_DELAY", 30);
    let data_dir = std::env::var_os("SUCROSE_DATA_DIR").expect("SUCROSE_DATA_DIR names the data folder of the service");
    let endpoint = service_endpoint_for(Some(data_dir.as_os_str())).expect("the endpoint of that folder is known");
    let connection = connect(&endpoint.name).expect("a service runs on that data folder");
    let (mut portal, first) = PortalClient::hello_on(connection, std::process::id());
    let PortalEvent::Welcome { settings, runtime } = first else {
        panic!("the first event is not a Welcome: {first:?}");
    };

    let location = if settings.library_location.is_empty() {
        PathBuf::from(&data_dir).join("Library")
    } else {
        PathBuf::from(&settings.library_location)
    };
    let version = app_version();
    let scan = scan(&location, &version).expect("the library can be scanned");
    let mut playable: Vec<String> = scan
        .themes
        .iter()
        .filter(|theme| check_selected(&location, &theme.folder, &version, &[WallpaperType::Video]).is_ok())
        .map(|theme| theme.folder.clone())
        .collect();
    // The current selection first, when it is one of them.
    if let Some(selected) = &runtime.selected
        && let Some(at) = playable.iter().position(|folder| folder == selected)
    {
        playable.swap(0, at);
    }
    assert!(
        playable.len() >= 2,
        "the library needs two Video themes the gate accepts, it has {}",
        playable.len()
    );
    println!(
        "{} start recording: {} themes, {count} switches {seconds} s apart",
        utc_now(),
        playable.len()
    );
    std::thread::sleep(std::time::Duration::from_secs(delay));
    for index in 0..count {
        // The first Use goes to the second theme: the first one is what plays now.
        let folder = &playable[usize::from(index % 2 == 0)];
        let outcome = use_theme(&mut portal, folder);
        println!("{} use {index}: {outcome:?}", utc_now());
        assert_eq!(outcome, UseOutcome::Applied, "switch {index}");
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    println!("{} done", utc_now());
}

/// A whole number from the environment, or `default`.
fn env_number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(default)
}

/// The current UTC time as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
fn utc_now() -> String {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let (days, rest) = (since_epoch.as_secs() / 86_400, since_epoch.as_secs() % 86_400);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let shifted = i64::try_from(days).unwrap_or_default() + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60,
        since_epoch.subsec_millis()
    )
}

/// Sends a MaintainLibrary and returns the report the service answers with, skipping the other events.
fn maintain(portal: &mut PortalClient) -> MaintainReport {
    portal.request(&PortalRequest::MaintainLibrary);
    portal.wait_for("LibraryMaintained", ANSWER_TIMEOUT, |event| match event {
        PortalEvent::LibraryMaintained(report) => Some(report),
        _ => None,
    })
}

#[test]
fn showcase_themes_are_copied_once_and_recorded_in_the_settings() {
    if !service_runs("showcase_themes_are_copied_once_and_recorded_in_the_settings") {
        return;
    }
    let service = TestService::start("showcase-once", &json!({ "Warehouse": { "Showcase": ["Listed"] } }));
    for name in ["Listed", "Fresh"] {
        let theme = service.dir.join("Showcase").join(name);
        std::fs::create_dir_all(&theme).expect("the showcase theme folder can be created");
        std::fs::write(theme.join("SucroseInfo.json"), b"{}").expect("the showcase file can be written");
    }
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    let report = maintain(&mut portal);

    assert_eq!(report.showcase_copied, 1);
    assert_eq!(report.corrupt_moved, 0);
    assert!(service.dir.join("Library/Fresh/SucroseInfo.json").is_file());
    assert!(
        !service.dir.join("Library/Listed").exists(),
        "a listed name is not copied"
    );
    let recorded = service.settings_file()["Warehouse"]["Showcase"].clone();
    assert_eq!(recorded, json!(["Listed", "Fresh"]));

    // The second run finds every name recorded and copies nothing.
    assert_eq!(maintain(&mut portal).showcase_copied, 0);
}

/// The next Startup answer. It is not read with `next_event`, which skips a Startup on macOS.
#[track_caller]
fn next_startup(portal: &PortalClient) -> StartupInfo {
    portal.wait_for(
        "Startup answer",
        std::time::Duration::from_secs(10),
        |event| match event {
            PortalEvent::Startup(info) => Some(info),
            _ => None,
        },
    )
}

/// Why a test that talks to a real service about its start entries must not run, from a read of the machine-wide
/// Userinit value (`read`, read-only) and the service executable of this test run (`exe`). A token for that
/// executable makes the service ask for its removal when another mode is chosen: a real elevation prompt, and a write
/// to HKLM when it is accepted, which no test may cause. A value that cannot be read may hold such a token, so the
/// test does not guess. `None` when the value was read and holds no token for `exe`.
fn userinit_token_skip(read: Result<String, sucrose_platform::userinit::UserinitError>, exe: &str) -> Option<String> {
    match read {
        Ok(value) if sucrose_platform::userinit::has_token(&value, exe) => Some(format!(
            "the Userinit value holds a token for the service executable of this test run ({exe}): {value}"
        )),
        Ok(_) => None,
        Err(error) => Some(format!(
            "the Userinit value cannot be read ({error}), so a token for the service executable of this test run ({exe}) cannot be ruled out"
        )),
    }
}

#[test]
fn startup_guard_skips_for_a_userinit_token_of_the_service_executable_of_this_run() {
    const DEFAULT: &str = r"C:\WINDOWS\system32\userinit.exe,";
    const EXE: &str = r"C:\Work\Sucrose\target\debug\sucrose.exe";

    // The token is there, in whatever spelling the value holds it: skip, and name it.
    for value in [
        format!("{DEFAULT}{EXE},"),
        format!("{DEFAULT}\"{}\",", EXE.to_ascii_uppercase()),
    ] {
        let skip = userinit_token_skip(Ok(value.clone()), EXE).expect("a token of this run skips the test");
        assert!(skip.contains("Userinit") && skip.contains(EXE), "{skip}");
        assert!(skip.contains(&value), "the value is quoted: {skip}");
    }
}

#[test]
fn startup_guard_runs_when_the_userinit_value_has_no_token_of_this_run() {
    const DEFAULT: &str = r"C:\WINDOWS\system32\userinit.exe,";
    const EXE: &str = r"C:\Work\Sucrose\target\debug\sucrose.exe";

    assert_eq!(userinit_token_skip(Ok(DEFAULT.to_owned()), EXE), None);
    // Another build's token (the release executable, the C# Launcher) is not this run's: the service leaves it alone.
    let others = format!(r"{DEFAULT}C:\Work\Sucrose\target\release\sucrose.exe,C:\Apps\Sucrose\Sucrose.Launcher.exe,");
    assert_eq!(userinit_token_skip(Ok(others), EXE), None);
}

#[test]
fn startup_guard_skips_when_the_userinit_value_cannot_be_read() {
    use sucrose_platform::userinit::UserinitError;
    const EXE: &str = r"C:\Work\Sucrose\target\debug\sucrose.exe";

    for error in [
        UserinitError::NotPlainString,
        UserinitError::Registry {
            context: "RegOpenKeyExW",
            code: 5,
        },
    ] {
        let skip = userinit_token_skip(Err(error.clone()), EXE).expect("a value that cannot be read skips the test");
        assert!(skip.contains("Userinit") && skip.contains("cannot be read"), "{skip}");
        assert!(skip.contains(EXE), "{error:?}: {skip}");
    }
}

/// Whether the machine already has Sucrose's own Run value or its \Sucrose\Sucrose.Service task, with the read-only
/// answers of `reg.exe` and `schtasks.exe`, or a token for the service executable of this test run in the Userinit
/// value (read-only as well; a value that cannot be read counts, see [`userinit_token_skip`]). Tests that would write
/// the entries, or that would make the service ask for an elevation prompt, leave an existing entry alone.
#[cfg(windows)]
fn own_startup_entries() -> Option<String> {
    use std::process::Command;
    let root = std::env::var_os("SystemRoot").map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), Into::into);
    let task = Command::new(root.join("System32").join("schtasks.exe"))
        .args(["/Query", "/TN", sucrose_platform::autostart::SCHEDULER_TASK])
        .output()
        .ok()
        .filter(|output| output.status.success());
    let run = Command::new(root.join("System32").join("reg.exe"))
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            sucrose_platform::autostart::RUN_VALUE_NAME,
        ])
        .output()
        .ok()
        .filter(|output| output.status.success());
    let userinit = userinit_token_skip(
        sucrose_platform::userinit::current_value(),
        env!("CARGO_BIN_EXE_sucrose"),
    );
    if task.is_none() && run.is_none() && userinit.is_none() {
        return None;
    }
    let mut report = String::new();
    for output in [task, run].into_iter().flatten() {
        report.push_str(&String::from_utf8_lossy(&output.stdout));
    }
    if let Some(found) = userinit {
        report.push_str(&found);
    }
    Some(report)
}

#[cfg(not(windows))]
fn own_startup_entries() -> Option<String> {
    None
}

#[test]
fn refresh_startup_reports_a_missing_scheduler_task() {
    const NAME: &str = "refresh_startup_reports_a_missing_scheduler_task";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("the Task Scheduler")) {
        return;
    }
    if let Some(found) = own_startup_entries() {
        skipped(
            "refresh_startup_reports_a_missing_scheduler_task",
            &format!("the machine has an entry of Sucrose's own, which the test leaves alone: {found}"),
        );
        return;
    }
    let service = TestService::start("startup-refresh", &json!({ "General": { "RunStartup": 3 } }));
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    portal.request(&PortalRequest::RefreshStartup);
    let info = next_startup(&portal);

    assert_eq!(info.mode, StartupMode::Scheduler);
    assert!(
        !info.entry_present,
        "a stored Scheduler with no task has no entry: {info:?}"
    );
    assert_eq!(info.refusal, None, "{info:?}");
}

/// The XML of the task of the C# app as `schtasks.exe` prints it, with its exit status: compared before and after.
#[cfg(windows)]
fn csharp_task_xml() -> (bool, Vec<u8>) {
    let root = std::env::var_os("SystemRoot").map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), Into::into);
    let output = std::process::Command::new(root.join("System32").join("schtasks.exe"))
        .args([
            "/Query",
            "/TN",
            sucrose_platform::autostart::LEGACY_SCHEDULER_TASK,
            "/XML",
        ])
        .output()
        .expect("schtasks runs");
    (output.status.success(), output.stdout)
}

/// Removes the real task even when an assertion fails.
#[cfg(windows)]
struct TaskGuard;

#[cfg(windows)]
impl Drop for TaskGuard {
    fn drop(&mut self) {
        let _ = sucrose_platform::disable_scheduler_task(sucrose_platform::autostart::SCHEDULER_TASK);
    }
}

#[test]
#[ignore = "writes the real \\Sucrose\\Sucrose.Service task, run it with --ignored"]
#[allow(clippy::print_stderr)]
fn scheduler_startup_writes_and_removes_its_task() {
    const TEST: &str = "scheduler_startup_writes_and_removes_its_task";
    if !service_runs(TEST) || !needs(TEST, Need::Windows("the Task Scheduler")) {
        return;
    }
    #[cfg(not(windows))]
    skipped(TEST, "this OS has no Task Scheduler");
    #[cfg(windows)]
    {
        use std::process::Command;
        use sucrose_platform::autostart::SCHEDULER_TASK;
        // An entry that was there before the test is never overwritten or deleted.
        if let Some(found) = own_startup_entries() {
            skipped(
                TEST,
                &format!("the machine has an entry of Sucrose's own, which the test leaves alone: {found}"),
            );
            return;
        }
        let legacy_before = csharp_task_xml();
        let exe = std::path::PathBuf::from(env!("CARGO_BIN_EXE_sucrose"));
        let _guard = TaskGuard;
        let service = TestService::start("startup-scheduler-real", &json!({ "General": { "RunStartup": 0 } }));
        let (mut portal, first) = PortalClient::hello(&service, None);
        assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

        portal.request(&PortalRequest::SetStartup(StartupMode::Scheduler));
        let info = next_startup(&portal);

        assert_eq!(info.mode, StartupMode::Scheduler, "{info:?}");
        assert!(info.entry_present, "{info:?}");
        assert!(!info.disabled_by_os, "{info:?}");
        assert_eq!(info.refusal, None, "{info:?}");
        assert_eq!(service.settings_file()["General"]["RunStartup"], 3);
        let root = std::env::var_os("SystemRoot").map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), Into::into);
        let queried = Command::new(root.join("System32").join("schtasks.exe"))
            .args(["/Query", "/TN", SCHEDULER_TASK, "/XML"])
            .output()
            .expect("schtasks runs");
        let xml: String = String::from_utf8_lossy(&queried.stdout)
            .chars()
            .filter(|c| *c != '\0')
            .collect();
        assert!(queried.status.success(), "the task exists: {xml}");
        assert!(
            xml.to_lowercase().contains(&exe.to_string_lossy().to_lowercase()),
            "the task starts the service executable of this run: {xml}"
        );

        portal.request(&PortalRequest::SetStartup(StartupMode::None));
        let info = next_startup(&portal);

        assert_eq!(info.mode, StartupMode::None, "{info:?}");
        assert_eq!(service.settings_file()["General"]["RunStartup"], 0);
        assert!(own_startup_entries().is_none(), "the task is gone");
        assert_eq!(csharp_task_xml(), legacy_before, "the task of the C# app is untouched");
        eprintln!("{TEST}: round trip checked");
    }
}

/// Sends a MoveLibrary and returns the service's answer, skipping the other events (Runtime and the like).
fn move_library(portal: &mut PortalClient, destination: &std::path::Path) -> MoveOutcome {
    portal.request(&PortalRequest::MoveLibrary {
        destination: destination.to_string_lossy().into_owned(),
    });
    portal.wait_for("MoveResult", ANSWER_TIMEOUT, |event| match event {
        PortalEvent::MoveResult(outcome) => Some(outcome),
        _ => None,
    })
}

/// The names inside `folder`, sorted.
fn names_in(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder can be read")
        .map(|entry| {
            entry
                .expect("the entry can be read")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn a_library_moves_to_an_empty_folder_and_the_location_follows() {
    if !service_runs("a_library_moves_to_an_empty_folder_and_the_location_follows") {
        return;
    }
    let service = TestService::start("move-ok", &json!({ "Library": { "Move": true } }));
    copy_fixture_library(&service);
    let old = service.dir.join("Library");
    let before = names_in(&old);
    assert!(!before.is_empty(), "the fixture library has content");
    std::fs::write(old.join("loose.txt"), b"loose").expect("a loose file can be written");
    let new = service.dir.join("NewLibrary");
    std::fs::create_dir_all(&new).expect("the new folder can be created");
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    let outcome = move_library(&mut portal, &new);

    assert_eq!(outcome, MoveOutcome::Moved);
    assert_eq!(
        service.settings_file()["Library"]["Location"],
        json!(new.to_string_lossy())
    );
    assert!(!old.exists(), "the old folder is gone");
    let mut expected = before;
    expected.push("loose.txt".to_owned());
    expected.sort();
    assert_eq!(names_in(&new), expected, "every entry, themes and loose files, arrived");
    assert_eq!(
        std::fs::read(new.join("loose.txt")).ok().as_deref(),
        Some(b"loose".as_slice())
    );
}

#[test]
fn a_destination_that_is_not_empty_is_refused_and_nothing_changes() {
    if !service_runs("a_destination_that_is_not_empty_is_refused_and_nothing_changes") {
        return;
    }
    let service = TestService::start("move-refused", &json!({ "Library": { "Move": true } }));
    copy_fixture_library(&service);
    let old = service.dir.join("Library");
    let inside = old.join("Inner");
    std::fs::create_dir_all(&inside).expect("a folder inside the library can be created");
    let before = names_in(&old);
    let full = service.dir.join("Full");
    std::fs::create_dir_all(&full).expect("the folder can be created");
    std::fs::write(full.join("mine.txt"), b"mine").expect("the file can be written");
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    assert_eq!(
        move_library(&mut portal, &full),
        MoveOutcome::Refused(MoveRefusal::NotEmpty)
    );
    assert_eq!(move_library(&mut portal, &old), MoveOutcome::Refused(MoveRefusal::Same));
    assert_eq!(
        move_library(&mut portal, &inside),
        MoveOutcome::Refused(MoveRefusal::Nested)
    );
    assert_eq!(
        move_library(&mut portal, &service.dir.join("Nowhere")),
        MoveOutcome::Refused(MoveRefusal::Missing)
    );
    assert_eq!(
        move_library(&mut portal, std::path::Path::new("relative")),
        MoveOutcome::Refused(MoveRefusal::Missing)
    );

    assert_eq!(names_in(&old), before, "the library is untouched");
    assert_eq!(names_in(&full), ["mine.txt"]);
    assert_eq!(
        service.settings_file()["Library"]["Location"],
        json!(old.to_string_lossy()),
        "the location is unchanged"
    );
}

#[test]
fn with_move_off_only_the_location_changes() {
    if !service_runs("with_move_off_only_the_location_changes") {
        return;
    }
    let service = TestService::start("move-off", &json!({ "Library": { "Move": false } }));
    copy_fixture_library(&service);
    let old = service.dir.join("Library");
    let before = names_in(&old);
    // Not empty: with Move off a folder that already holds themes is a fine location (legacy).
    let other = service.dir.join("Other");
    std::fs::create_dir_all(&other).expect("the folder can be created");
    std::fs::write(other.join("theme.txt"), b"t").expect("the file can be written");
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    let outcome = move_library(&mut portal, &other);

    assert_eq!(outcome, MoveOutcome::Changed);
    assert_eq!(names_in(&old), before, "the themes stay in the old folder");
    assert_eq!(names_in(&other), ["theme.txt"]);
    assert_eq!(
        service.settings_file()["Library"]["Location"],
        json!(other.to_string_lossy())
    );
}

/// A slider change in the editor reaches the running Web wallpaper (PROP-02): the service answers OpenProperties with the
/// document of the `calls` fixture, a ChangeProperty of `amount` is saved in the Rust-owned working copy
/// (`Properties/callsBase`, written by the service only) and told to the renderer, which logs `property applied`. The
/// theme folder's own file stays byte for byte as it was. It plays a real wallpaper on the desktop, so it runs on
/// purpose and skips where CEF is not installed; stopping the service closes what it started.
#[test]
#[ignore = "plays a Web wallpaper on CEF from a scratch data folder; plan 48 runs it"]
fn a_property_change_reaches_the_running_web_wallpaper() {
    let test = "a_property_change_reaches_the_running_web_wallpaper";
    if !service_runs(test) || !needs(test, Need::Cef) {
        return;
    }
    let service = TestService::start("property-change", &json!({ "Engine": { "Web": "CefSharpLive" } }));
    copy_web_fixture(&service, "calls");
    let theme_file = service.dir.join("Library").join("calls").join("SucroseProperties.json");
    let before = std::fs::read(&theme_file).expect("the fixture has its properties file");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) {
        skipped(test, "CEF is not installed next to the executable");
        return;
    }
    assert_eq!(use_theme(&mut portal, "calls"), UseOutcome::Applied);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 90));
    while !renderer_logs(&service).contains("engine started") {
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer did not start its engine: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if !renderer_logs(&service).contains("engine started engine=\"Cef") {
        skipped(test, "another engine than CEF played the wallpaper here");
        return;
    }

    portal.request(&PortalRequest::OpenProperties {
        folder: "calls".to_owned(),
    });
    let (view, document) = open_properties(&portal, "calls");
    assert_eq!(view.kind, "Base");
    assert!(!view.live_on.is_empty(), "the wallpaper plays on a monitor: {view:?}");
    assert_eq!(view.engine, Some(EngineType::CefSharpLive));
    assert!(
        document.contains("\"amount\""),
        "the document holds the slider: {document}"
    );
    assert!(
        !service.dir.join("Properties").join("callsBase").exists(),
        "opening writes nothing"
    );

    portal.request(&PortalRequest::ChangeProperty {
        folder: "calls".to_owned(),
        key: "amount".to_owned(),
        control: json!({"type": "slider", "text": "Amount", "min": -5, "max": 5, "step": 0.5, "value": 2.5})
            .to_string(),
    });

    let copy = service.dir.join("Properties").join("callsBase");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(3, 10));
    let saved = loop {
        if let Ok(text) = std::fs::read_to_string(&copy)
            && text.contains("\"value\": 2.5")
        {
            break text;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the working copy never held 2.5 (it exists: {})",
            copy.exists()
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    assert!(
        saved.contains("\"PropertyListener\""),
        "the working copy is a whole property file"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(5, 20));
    while !renderer_logs(&service).contains("property applied") {
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer never applied the property: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(
        std::fs::read(&theme_file).expect("the theme file"),
        before,
        "the theme folder's own file is never written"
    );
}

/// Waits until `copy` holds `needle` (the service writes a working copy at most every 300 ms), up to `seconds`.
fn wait_for_copy(copy: &std::path::Path, needle: &str, seconds: u64) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        if let Ok(text) = std::fs::read_to_string(copy)
            && text.contains(needle)
        {
            return text;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{} never held {needle} (it exists: {})",
            copy.display(),
            copy.exists()
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Waits until the renderer logs hold `needle`, up to `seconds`.
fn wait_for_renderer_log(service: &TestService, needle: &str, seconds: u64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    while !renderer_logs(service).contains(needle) {
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer logs never held {needle}: {}",
            renderer_logs(service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Waits until the renderer log of every monitor slot holds `needle`, up to `seconds`, and returns the logs by slot.
fn wait_for_line_on_every_slot(service: &TestService, needle: &str, seconds: u64) -> BTreeMap<u32, String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        let by_slot = renderer_logs_by_slot(service);
        if by_slot.values().filter(|log| log.contains(needle)).count() >= monitor_slots() {
            return by_slot;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer logs of every slot never held {needle}: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// A Web theme's customization survives a restart on WebView2 (PROP-02, PROP-05, D-20): a slider change of the `calls`
/// fixture is applied to the running page and saved in `Properties/callsBase`; the first renderer started without a copy
/// (it logs no `properties from working copy`); after `RestartWallpapers` the new renderer's assignment names the copy
/// and says so in its log; the fixture's own file stays byte for byte as it was. It plays a real wallpaper on the desktop,
/// so it runs on purpose and skips where WebView2 cannot play Web here. On macOS the same steps run on WKWebView.
#[test]
#[ignore = "plays a Web wallpaper on WebView2 from a scratch data folder; plan 49 runs it"]
fn a_web_theme_on_webview2_applies_a_change_and_restarts_with_it() {
    const TEST: &str = "a_web_theme_on_webview2_applies_a_change_and_restarts_with_it";
    if !service_runs(TEST) || !needs(TEST, Need::OsWebView) {
        return;
    }
    let service = TestService::start("webview2-property", &json!({ "Engine": { "Web": "WebViewLive" } }));
    copy_web_fixture(&service, "calls");
    let theme_file = service.dir.join("Library").join("calls").join("SucroseProperties.json");
    let before = std::fs::read(&theme_file).expect("the fixture has its properties file");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || !webview2_is_ready(&report) {
        skipped(TEST, "the WebView2 Runtime is missing");
        return;
    }
    assert_eq!(use_theme(&mut portal, "calls"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{OS_WEB_VIEW_ENGINE}\"")))
    {
        skipped(TEST, "another engine than the OS web view played the wallpaper here");
        return;
    }
    assert!(
        !renderer_logs(&service).contains("properties from working copy"),
        "no copy exists yet, so the first renderer reads the theme's file"
    );

    portal.request(&PortalRequest::OpenProperties {
        folder: "calls".to_owned(),
    });
    let (view, _) = open_properties(&portal, "calls");
    assert_eq!(view.kind, "Base");
    assert_eq!(view.engine, Some(EngineType::WebViewLive));
    portal.request(&PortalRequest::ChangeProperty {
        folder: "calls".to_owned(),
        key: "amount".to_owned(),
        control: json!({"type": "slider", "text": "Amount", "min": -5, "max": 5, "step": 0.5, "value": 2.5})
            .to_string(),
    });
    wait_for_renderer_log(&service, "property applied", os_secs(5, 20));
    let copy = service.dir.join("Properties").join("callsBase");
    wait_for_copy(&copy, "\"value\": 2.5", os_secs(3, 10));

    portal.request(&PortalRequest::RestartWallpapers {
        engines: vec![EngineType::WebViewLive],
    });
    // The page reads the copy when it loads, up to some seconds after the engine started.
    wait_for_engine_starts_on_every_slot(&service, 2);
    for (slot, log) in &wait_for_line_on_every_slot(&service, "properties from working copy", os_secs(10, 30)) {
        assert!(
            log.contains("callsBase"),
            "the restarted renderer of slot {slot} starts from the copy: {log}"
        );
    }
    assert_eq!(
        std::fs::read(&theme_file).expect("the theme file"),
        before,
        "the theme folder's own file is never written"
    );
}

/// A generated page's change is applied live and kept in its CefSharp copy (PROP-02, PROP-05): the `gif-anim` theme with
/// Gif on CEF opens as `CefSharp` from the built-in set, a `scale` change of 2 is saved in
/// `Properties/gif-animCefSharp` (the built-in set's keys, written by the service only) and told to the page (the
/// renderer logs `property applied`). It plays a real wallpaper on the desktop, so it runs on purpose and skips where CEF
/// is not installed.
#[test]
#[ignore = "plays a GIF as a generated page on CEF from a scratch data folder; plan 49 runs it"]
fn a_generated_page_change_applies_live_and_is_kept_in_its_cefsharp_copy() {
    const TEST: &str = "a_generated_page_change_applies_live_and_is_kept_in_its_cefsharp_copy";
    if !service_runs(TEST) || !needs(TEST, Need::Cef) {
        return;
    }
    let service = TestService::start("gif-cefsharp-property", &json!({ "Engine": { "Gif": "CefSharpLive" } }));
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Gif) {
        skipped(TEST, "no engine plays a GIF here");
        return;
    }
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains("engine=\"Cef"))
    {
        skipped(TEST, "another engine than CEF played the wallpaper here");
        return;
    }

    portal.request(&PortalRequest::OpenProperties {
        folder: "gif-anim".to_owned(),
    });
    let (view, document) = open_properties(&portal, "gif-anim");
    assert_eq!(view.kind, "CefSharp");
    assert_eq!(view.engine, Some(EngineType::CefSharpLive));
    assert!(
        document.contains("\"scale\""),
        "the built-in set holds the zoom slider: {document}"
    );
    let copy = service.dir.join("Properties").join("gif-animCefSharp");
    assert!(!copy.exists(), "opening writes nothing");

    portal.request(&PortalRequest::ChangeProperty {
        folder: "gif-anim".to_owned(),
        key: "scale".to_owned(),
        control: json!({"type": "slider", "text": "Zoom", "min": -5, "max": 5, "step": 0.5, "value": 2}).to_string(),
    });

    wait_for_renderer_log(&service, "property applied", os_secs(5, 20));
    let saved = wait_for_copy(&copy, "\"value\": 2", os_secs(3, 10));
    assert!(
        saved.contains("\"muted\"") && saved.contains("\"volume\""),
        "the whole built-in set is kept"
    );
    let muted = saved.find("\"muted\"").expect("muted");
    let volume = saved.find("\"volume\"").expect("volume");
    assert!(muted < volume, "volume stays after muted (D-06)");
}

/// Writes a Video theme `name` into the scratch library of `service`: a `SucroseInfo.json` of Type 3 and the video at
/// `from` (a real clip, copied) as its Source.
fn write_video_theme(service: &TestService, name: &str, from: &std::path::Path) {
    let dir = service.dir.join("Library").join(name);
    std::fs::create_dir_all(&dir).expect("the theme folder can be created");
    std::fs::copy(from, dir.join("clip.mp4")).expect("the clip can be copied");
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
    std::fs::write(
        dir.join("SucroseInfo.json"),
        serde_json::to_vec_pretty(&info).expect("the theme info encodes"),
    )
    .expect("the theme info can be written");
}

/// A brightness change reaches a running mpv video (PROP-05, PROP-02): the Video theme has no file of its own, so the
/// editor opens the built-in mpv set (kind `MpvPlayer`, with `volume` after `mute`), a ChangeProperty of `brightness` is
/// saved in `Properties/video-clipMpvPlayer` (written by the service only) and told to the renderer, which logs
/// `property applied` and no refusal. The clip comes from `SUCROSE_TEST_VIDEO` (a real video the maintainer's library
/// has; the test copies it, nothing is written to its folder) and the test skips with a message when that is unset. It
/// plays a real wallpaper on the desktop, so it runs on purpose; stopping the service closes what it started.
#[test]
#[ignore = "plays a video on mpv from a scratch data folder; plan 50 runs it"]
fn a_brightness_change_reaches_the_running_mpv_video() {
    const TEST: &str = "a_brightness_change_reaches_the_running_mpv_video";
    if !service_runs(TEST) || !needs(TEST, Need::Libmpv) {
        return;
    }
    let Some(video) = std::env::var_os("SUCROSE_TEST_VIDEO").map(PathBuf::from) else {
        skipped(TEST, "SUCROSE_TEST_VIDEO names no video");
        return;
    };
    let service = TestService::start("video-mpv-property", &json!({ "Engine": { "Video": "MpvPlayerLive" } }));
    write_video_theme(&service, "video-clip", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    let mpv_ready = report
        .engines
        .iter()
        .any(|engine| engine.engine == EngineType::MpvPlayerLive && matches!(engine.state, EngineState::Ready { .. }));
    if !report.playable.contains(&WallpaperType::Video) || !mpv_ready {
        skipped(TEST, "libmpv is not installed next to the executable");
        return;
    }
    assert_eq!(use_theme(&mut portal, "video-clip"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &first {
        assert!(
            starts(log)[0].contains("engine=\"Mpv\""),
            "the configured engine is mpv on slot {slot}: {log}"
        );
    }
    wait_for_renderer_log(&service, "mpv properties applied", 30);

    portal.request(&PortalRequest::OpenProperties {
        folder: "video-clip".to_owned(),
    });
    let (view, document) = open_properties(&portal, "video-clip");
    assert_eq!(view.kind, "MpvPlayer");
    assert_eq!(view.engine, Some(EngineType::MpvPlayerLive));
    let mute = document.find("\"mute\"").expect("the built-in set holds mute");
    let volume = document.find("\"volume\"").expect("the built-in set holds the volume");
    assert!(mute < volume, "volume stays after mute (D-06): {document}");
    let copy = service.dir.join("Properties").join("video-clipMpvPlayer");
    assert!(!copy.exists(), "opening writes nothing");

    portal.request(&PortalRequest::ChangeProperty {
        folder: "video-clip".to_owned(),
        key: "brightness".to_owned(),
        control: json!({"type": "slider", "text": "Brightness", "min": -100, "max": 100, "step": 1, "value": 20})
            .to_string(),
    });

    wait_for_renderer_log(&service, "property applied", 30);
    let saved = wait_for_copy(&copy, "\"value\": 20", 30);
    assert!(saved.contains("\"volume\""), "the whole built-in set is kept");
    let logs = renderer_logs(&service);
    assert!(
        !logs.contains("is refused") && !logs.contains("mpv refused"),
        "no property was refused: {logs}"
    );
}

/// The sessions and the level of an `audio level applied` line of a renderer log, for every such line.
fn audio_levels_applied(log: &str) -> Vec<(u32, String)> {
    log.lines()
        .filter(|line| line.contains("audio level applied"))
        .filter_map(|line| {
            let sessions = line
                .split("sessions=")
                .nth(1)?
                .split_whitespace()
                .next()?
                .parse()
                .ok()?;
            let level = line.split("level=").nth(1)?.split_whitespace().next()?.to_owned();
            Some((sessions, level))
        })
        .collect()
}

#[test]
fn the_applied_audio_level_is_read_from_the_renderer_log() {
    let log = "INFO sucrose::render::audio: audio level applied sessions=2 level=0.50\nINFO other\nINFO audio level applied sessions=0 level=0.00";

    // A line without a session is returned too: the callers look for the lines with at least one.
    assert_eq!(
        audio_levels_applied(log),
        [(2, "0.50".to_owned()), (0, "0.00".to_owned())]
    );
}

/// A page that applies its own volume plays at `level` while its sessions stay at full level (D-045, FLAG-04-51): the
/// sessions of `msedgewebview2.exe` are never lowered or muted, and the peak of the stream is `level` percent of the peak
/// at 100. macOS has no session level (see `read_tree_audio`), so there the peaks carry the proof.
#[allow(clippy::print_stderr)]
fn assert_page_volume_follows(test: &str, level: u8, before: TreeAudio, after: TreeAudio) {
    let ratio = after.max_peak / before.max_peak;
    eprintln!(
        "{test}: sessions={} level at 100: min {:.2}, level at {level}: min {:.2}, peak at 100={:.4}, peak at {level}={:.4}, ratio={ratio:.2}",
        after.sessions, before.min_level, after.min_level, before.max_peak, after.max_peak
    );
    assert!(
        before.sessions >= 1 && after.sessions >= 1,
        "the tone has audio sessions"
    );
    assert!(
        before.min_level >= 0.99 && after.min_level >= 0.99,
        "every session stays at full level: {before:?} {after:?}"
    );
    assert!(
        !before.muted && !after.muted,
        "no session is ever muted: {before:?} {after:?}"
    );
    let wanted = f32::from(level) / 100.0;
    assert!(
        (wanted - 0.1..=wanted + 0.1).contains(&ratio),
        "the peak at {level} is about {wanted} of the peak at 100: {before:?} {after:?}"
    );
}

/// The engine of the first start line of every slot is `engine_name`; says so and returns `false` when another engine
/// played.
#[allow(clippy::print_stderr)]
fn web_engine_played(test: &str, service: &TestService, engine_name: &str) -> bool {
    let first = wait_for_engine_starts_on_every_slot(service, 1);
    for line in first.values().filter_map(|log| starts(log).first().copied()) {
        eprintln!("{test}: {line}");
    }
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{engine_name}")))
    {
        skipped(test, "another engine played the wallpaper here");
        return false;
    }
    true
}

/// What a test of the web engine `engine_name` needs: CEF, or the OS web view. Windows has both.
fn web_need(engine_name: &str) -> Need {
    if engine_name == "Cef" {
        Need::Cef
    } else {
        Need::OsWebView
    }
}

/// Sets the `volume` of the Sucrose set of the Web theme `fixture`, as its editor does.
fn change_page_volume(portal: &mut PortalClient, fixture: &str, volume: u8) {
    let control = json!({"type": "slider", "text": "Volume", "min": 0, "max": 100, "step": 1, "value": volume});
    portal.request(&PortalRequest::ChangeProperty {
        folder: fixture.to_owned(),
        key: "volume".to_owned(),
        control: control.to_string(),
    });
}

/// Says what it can about a page that went silent at 30 on a Mac, before its test fails (run 53057872477, macos-26-intel:
/// the tone of `tone-frame` was gone for 17 s on WKWebView): whether the tone comes back at 100, and a picture of the
/// page. `tone-frame` writes the state of its audio element there after every change of its volume.
#[cfg(target_os = "macos")]
#[allow(clippy::print_stderr)]
fn show_the_silent_page(test: &str, service: &TestService, portal: &mut PortalClient, fixture: &str) {
    use common::macos::{evidence_dir, screenshot_problem};

    change_page_volume(portal, fixture, 100);
    std::thread::sleep(std::time::Duration::from_secs(3));
    let again = read_tree_audio(service, std::time::Duration::from_secs(2));
    eprintln!("macos audio: {test}: silent at 30, at 100 again {again:?}");
    let folder = evidence_dir().unwrap_or_else(|| service.dir.join("shots"));
    if let Some(problem) = screenshot_problem("macos audio", 1, &folder.join(format!("silent-{fixture}.png"))) {
        eprintln!("macos audio: {test}: no picture of the silent page: {problem}");
    }
}

/// The Sucrose volume of a Web theme without its own file reaches a page that applies its own volume (FLAG-04-51, D-045:
/// WebView2 on Windows, and both web engines on macOS): the `fixture` plays a quiet tone, the editor changes the set's `volume` to 30 and the peak of the tone falls to
/// about a third of its peak at 100 while every session of the tree stays at level 1.00 and none is muted; the renderer logs
/// `page volume applied level=30`. It plays a real, quiet sound on the desktop, so it runs on purpose.
fn a_webview2_page_plays_at_the_set_volume(
    test: &str,
    scratch: &str,
    fixture: &str,
    engine_setting: &str,
    engine_name: &str,
) {
    if !service_runs(test) || !needs(test, web_need(engine_name)) {
        return;
    }
    let service = TestService::start(scratch, &json!({ "Engine": { "Web": engine_setting } }));
    copy_web_fixture(&service, fixture);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || (engine_name == "WebView2" && !webview2_is_ready(&report)) {
        skipped(test, "the engine is not installed here");
        return;
    }
    assert_eq!(use_theme(&mut portal, fixture), UseOutcome::Applied);
    if !web_engine_played(test, &service, engine_name) {
        return;
    }
    let before = read_tone(&service);

    portal.request(&PortalRequest::OpenProperties {
        folder: fixture.to_owned(),
    });
    let (view, _document) = open_properties(&portal, fixture);
    assert_eq!(view.kind, "Sucrose");
    change_page_volume(&mut portal, fixture, 30);
    wait_for_copy(
        &service.dir.join("Properties").join(format!("{fixture}Sucrose")),
        "\"value\": 30",
        os_secs(5, 15),
    );
    wait_for_renderer_log(&service, "page volume applied level=30", os_secs(20, 60));
    wait_for_quieter(&service, before.max_peak / 2.0);
    let after = read_tree_audio(&service, std::time::Duration::from_secs(2));

    #[cfg(target_os = "macos")]
    if after.max_peak == 0.0 {
        show_the_silent_page(test, &service, &mut portal, fixture);
    }
    assert_page_volume_follows(test, 30, before, after);
    assert!(
        !renderer_logs(&service).contains("audio level applied sessions=1 level=0.30"),
        "no session was set to the level"
    );
    portal.request(&PortalRequest::RemoveWallpaper { monitor_id: None });
}

/// The global wallpaper volume reaches a page that applies its own volume, of a theme with properties of its own: the
/// `tone-props` fixture starts at a WallpaperVolume of 100, a change to 30 lowers the peak to about a third while every
/// session stays at level 1.00 and none is muted. `false` when the engine did not play here.
fn a_webview2_page_follows_the_global_volume(
    test: &str,
    scratch: &str,
    engine_setting: &str,
    engine_name: &str,
) -> bool {
    let service = TestService::start(
        &format!("{scratch}-follow"),
        &json!({ "Engine": { "Web": engine_setting, "WallpaperVolume": 100 } }),
    );
    copy_web_fixture(&service, "tone-props");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || (engine_name == "WebView2" && !webview2_is_ready(&report)) {
        skipped(test, "the engine is not installed here");
        return false;
    }
    assert_eq!(use_theme(&mut portal, "tone-props"), UseOutcome::Applied);
    if !web_engine_played(test, &service, engine_name) {
        return false;
    }
    let before = read_tone(&service);
    portal.request(&PortalRequest::Change(SettingChange::WallpaperVolume(30)));
    wait_for_renderer_log(&service, "page volume applied level=30", os_secs(20, 60));
    wait_for_quieter(&service, before.max_peak / 2.0);
    let after = read_tree_audio(&service, std::time::Duration::from_secs(2));
    assert_page_volume_follows(test, 30, before, after);
    portal.request(&PortalRequest::RemoveWallpaper { monitor_id: None });
    drop(portal);
    drop(service);

    // A document that starts later begins at the current level: a renderer that starts at 30 plays at 30 from its first
    // sound, because the document-created script carries the level of the start (the last level wins).
    let late = TestService::start(
        &format!("{scratch}-late"),
        &json!({ "Engine": { "Web": engine_setting, "WallpaperVolume": 30 } }),
    );
    copy_web_fixture(&late, "tone-props");
    let (mut late_portal, _) = PortalClient::hello(&late, None);
    assert_eq!(use_theme(&mut late_portal, "tone-props"), UseOutcome::Applied);
    if !web_engine_played(test, &late, engine_name) {
        return false;
    }
    let started_at_30 = read_tone(&late);
    assert_page_volume_follows(test, 30, before, started_at_30);
    late_portal.request(&PortalRequest::RemoveWallpaper { monitor_id: None });
    true
}

/// The Sucrose volume of a Web theme without its own file reaches the audio sessions of the renderer (PROP-05, D-06): the
/// `tone` fixture plays a quiet WebAudio tone, the editor opens it as `Sucrose`, a ChangeProperty of `volume` 50 is kept in
/// `Properties/toneSucrose` (the theme folder gets no file) and every renderer logs `audio level applied` with at least one
/// session at level 0.50 (the wallpaper volume is 100). It plays a real, quiet sound on the desktop, so it runs on purpose.
/// WebView2 pages, and on macOS the pages of both web engines, apply the level themselves
/// ([`a_webview2_page_plays_at_the_set_volume`], at 30).
fn the_sucrose_volume_reaches_the_audio_sessions(test: &str, scratch: &str, engine_setting: &str, engine_name: &str) {
    if !service_runs(test) || !needs(test, web_need(engine_name)) {
        return;
    }
    // WebView2 theme pages take the level from Sucrose's page script and keep their sessions at full level (FLAG-04-51);
    // macOS has no volume per process, so there CEF's pages do too (D-045).
    if engine_name != "Cef" || cfg!(target_os = "macos") {
        a_webview2_page_plays_at_the_set_volume(test, scratch, "tone", engine_setting, engine_name);
        return;
    }
    let service = TestService::start(scratch, &json!({ "Engine": { "Web": engine_setting } }));
    copy_web_fixture(&service, "tone");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) {
        skipped(test, "the engine is not installed here");
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    if first
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{engine_name}")))
    {
        skipped(test, "another engine played the wallpaper here");
        return;
    }

    portal.request(&PortalRequest::OpenProperties {
        folder: "tone".to_owned(),
    });
    let (view, document) = open_properties(&portal, "tone");
    assert_eq!(view.kind, "Sucrose");
    assert!(
        document.contains("\"muted\"") && document.contains("\"volume\""),
        "the editor gets the Sucrose set: {document}"
    );
    portal.request(&PortalRequest::ChangeProperty {
        folder: "tone".to_owned(),
        key: "volume".to_owned(),
        control: json!({"type": "slider", "text": "Volume", "min": 0, "max": 100, "step": 1, "value": 50}).to_string(),
    });

    let copy = service.dir.join("Properties").join("toneSucrose");
    wait_for_copy(&copy, "\"value\": 50", 5);
    // One renderer of a group plays the sound and the others are muted (Phase 2 D-02): the master's sessions get 0.50,
    // every follower's page is muted with the engine's own per-page mute and its sessions are left alone (D-045).
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let slots = monitor_slots();
    loop {
        let by_slot = renderer_logs_by_slot(&service);
        let levels: Vec<(bool, Option<String>, bool)> = by_slot
            .values()
            .map(|log| {
                let master = log
                    .lines()
                    .rev()
                    .find_map(|line| line.split("render: role role=").nth(1))
                    .is_none_or(|role| role.trim() == "Master");
                let last = audio_levels_applied(log)
                    .into_iter()
                    .rev()
                    .find(|(sessions, _)| *sessions >= 1)
                    .map(|(_, level)| level);
                (master, last, log.contains("page muted muted=true"))
            })
            .collect();
        let settled = levels.len() >= slots
            && levels.iter().all(|(master, last, muted)| {
                if *master {
                    last.as_deref() == Some("0.50")
                } else {
                    *muted && last.is_none()
                }
            });
        let has_master_at_half = by_slot.values().any(|log| {
            audio_levels_applied(log)
                .iter()
                .any(|(sessions, level)| *sessions >= 1 && level == "0.50")
        });
        if settled && has_master_at_half {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the master sets its sessions to 0.50, every follower mutes its page and sets none: {levels:?} {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    assert!(
        !service
            .dir
            .join("Library")
            .join("tone")
            .join("SucroseProperties.json")
            .exists(),
        "nothing is written into the theme folder"
    );
    assert!(
        !renderer_logs(&service).contains("property not applied"),
        "the page is never asked: {}",
        renderer_logs(&service)
    );

    // Windows keeps the volume of an application's audio session for its next session, so the wallpaper is ended the way
    // the user ends it: every renderer gives its sessions their full volume back before its engine goes away.
    portal.request(&PortalRequest::RemoveWallpaper { monitor_id: None });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let by_slot = renderer_logs_by_slot(&service);
        let restored = by_slot
            .values()
            .all(|log| !log.contains("audio level applied") || log.contains("audio level restored"));
        if by_slot.len() >= slots && restored && by_slot.values().any(|log| log.contains("audio level restored")) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "every renderer that set its sessions gives them their full volume back when its wallpaper is removed: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// The Sucrose volume reaches an `<audio>` element inside a frame on WebView2 (FLAG-04-51, D-045): the `tone-frame` fixture
/// plays its tone from the frame only, the editor changes the set's volume to 30, and the peak falls to about a third of its
/// peak at 100 while every session stays at level 1.00 and none is muted.
#[test]
#[ignore = "plays a sound on WebView2 from a scratch data folder; plan 89 runs it"]
fn a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level() {
    a_webview2_page_plays_at_the_set_volume(
        "a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level",
        "sucrose-volume-frame-webview2",
        "tone-frame",
        "WebViewLive",
        OS_WEB_VIEW_ENGINE,
    );
}

/// The Sucrose volume of a Web theme without its file reaches the audio sessions on CEF (PROP-05, D-06).
#[test]
#[ignore = "plays a sound on CEF from a scratch data folder; plan 51 runs it"]
fn the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions_on_cef() {
    the_sucrose_volume_reaches_the_audio_sessions(
        "the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions_on_cef",
        "sucrose-volume-cef",
        "CefSharpLive",
        "Cef",
    );
}

/// The Sucrose volume of a Web theme without its file reaches the page on WebView2 (PROP-05, D-06, FLAG-04-51): the tone
/// plays at the set's volume and the sessions stay at full level.
#[test]
#[ignore = "plays a sound on WebView2 from a scratch data folder; plan 89 runs it"]
fn the_sucrose_volume_of_a_web_theme_without_properties_reaches_the_page_on_webview2() {
    the_sucrose_volume_reaches_the_audio_sessions(
        "the_sucrose_volume_of_a_web_theme_without_properties_reaches_the_page_on_webview2",
        "sucrose-volume-webview2",
        "WebViewLive",
        OS_WEB_VIEW_ENGINE,
    );
}

/// The global wallpaper volume reaches a Web theme that has properties of its own (PLAY-02, D-045): the `tone-props` fixture
/// plays a quiet WebAudio tone and has a SucroseProperties.json, so no Sucrose set applies. With a WallpaperVolume of 50 the
/// master's sessions get `audio level applied` at 0.50 and the page is never muted by a session; a follower mutes its page
/// (`page muted muted=true`) and sets none. A second run with a WallpaperVolume of 0 mutes every page and sets no session
/// level at all. It plays a real, quiet sound on the desktop, so it runs on purpose.
#[allow(clippy::print_stderr)]
fn the_global_volume_reaches_a_theme_with_properties(
    test: &str,
    scratch: &str,
    engine_setting: &str,
    engine_name: &str,
) {
    if !service_runs(test) || !needs(test, web_need(engine_name)) {
        return;
    }
    // WebView2 applies the volume in the page and keeps its sessions at full level (FLAG-04-51); macOS has no volume per
    // process, so there CEF does too (D-045).
    let in_page = engine_name != "Cef" || cfg!(target_os = "macos");
    let slots = monitor_slots();
    let engine_ready = |portal: &PortalClient| -> bool {
        let report = wait_for_engines(portal);
        if !report.playable.contains(&WallpaperType::Web) || (engine_name == "WebView2" && !webview2_is_ready(&report))
        {
            skipped(test, "the engine is not installed here");
            return false;
        }
        true
    };
    if in_page && !a_webview2_page_follows_the_global_volume(test, scratch, engine_setting, engine_name) {
        return;
    }
    // A volume of 50: the master's sessions are at 0.50, a follower's page is muted.
    if !in_page {
        let service = TestService::start(
            scratch,
            &json!({ "Engine": { "Web": engine_setting, "WallpaperVolume": 50 } }),
        );
        copy_web_fixture(&service, "tone-props");
        let (mut portal, _) = PortalClient::hello(&service, None);
        if !engine_ready(&portal) {
            return;
        }
        assert_eq!(use_theme(&mut portal, "tone-props"), UseOutcome::Applied);
        let first = wait_for_engine_starts_on_every_slot(&service, 1);
        for line in first.values().filter_map(|log| starts(log).first().copied()) {
            eprintln!("{test}: {line}");
        }
        if first
            .values()
            .filter_map(|log| starts(log).first().copied())
            .any(|line| !line.contains(&format!("engine=\"{engine_name}")))
        {
            skipped(test, "another engine played the wallpaper here");
            return;
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let by_slot = renderer_logs_by_slot(&service);
            let master_at_half = by_slot.values().any(|log| {
                audio_levels_applied(log)
                    .iter()
                    .any(|(sessions, level)| *sessions >= 1 && level == "0.50")
            });
            let followers_muted = by_slot.len() >= slots
                && by_slot
                    .values()
                    .all(|log| log.contains("audio level applied") || log.contains("page muted muted=true"));
            if master_at_half && followers_muted {
                assert!(
                    by_slot.values().all(|log| !log.contains("level=0.00")),
                    "a session is never set to silence: {by_slot:?}"
                );
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the master sets its sessions to 0.50 and every follower mutes its page: {by_slot:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        // Ended the way the user ends it, so the sessions get their full volume back before the engine goes away.
        portal.request(&PortalRequest::RemoveWallpaper { monitor_id: None });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            let by_slot = renderer_logs_by_slot(&service);
            if by_slot
                .values()
                .all(|log| !log.contains("audio level applied") || log.contains("audio level restored"))
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "a renderer that set its sessions gives them their full volume back: {by_slot:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    // A volume of 0: every page is muted and no session level is set.
    let zero = format!("{scratch}-zero");
    let service = TestService::start(
        &zero,
        &json!({ "Engine": { "Web": engine_setting, "WallpaperVolume": 0 } }),
    );
    copy_web_fixture(&service, "tone-props");
    let (mut portal, _) = PortalClient::hello(&service, None);
    if !engine_ready(&portal) {
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-props"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    for line in started.values().filter_map(|log| starts(log).first().copied()) {
        eprintln!("{test}: {line}");
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 60));
    loop {
        let by_slot = renderer_logs_by_slot(&service);
        if by_slot.len() >= slots && by_slot.values().all(|log| log.contains("page muted muted=true")) {
            // Give a late session level a moment to show up before saying there is none.
            std::thread::sleep(std::time::Duration::from_secs(3));
            let by_slot = renderer_logs_by_slot(&service);
            assert!(
                by_slot.values().all(|log| !log.contains("audio level applied")),
                "a global volume of 0 sets no session level: {by_slot:?}"
            );
            // Where the level is the page's own, the muted page is also heard to be silent.
            if cfg!(target_os = "macos") {
                let silent = read_tree_audio(&service, std::time::Duration::from_secs(2));
                eprintln!("{test}: at a volume of 0: {silent:?}");
                assert_eq!(silent.max_peak, 0.0, "a muted page is heard: {silent:?}");
                // The same page at 100 is heard, so it did play and the instrument did listen.
                portal.request(&PortalRequest::Change(SettingChange::WallpaperVolume(100)));
                let heard = read_tone(&service);
                eprintln!("{test}: the same page at a volume of 100: {heard:?}");
            }
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "a global volume of 0 mutes every page: {by_slot:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// The global volume reaches a Web theme with properties of its own on CEF (PLAY-02, D-045).
#[test]
#[ignore = "plays a Web wallpaper with a quiet tone from a scratch data folder; plan 67 runs it"]
fn the_global_volume_reaches_a_theme_with_its_own_properties_on_cef() {
    the_global_volume_reaches_a_theme_with_properties(
        "the_global_volume_reaches_a_theme_with_its_own_properties_on_cef",
        "sucrose-global-volume-cef",
        "CefSharpLive",
        "Cef",
    );
}

/// The global volume reaches a Web theme with properties of its own on WebView2 (PLAY-02, D-045).
#[test]
#[ignore = "plays a Web wallpaper with a quiet tone from a scratch data folder; plan 67 runs it"]
fn the_global_volume_reaches_a_theme_with_its_own_properties_on_webview2() {
    the_global_volume_reaches_a_theme_with_properties(
        "the_global_volume_reaches_a_theme_with_its_own_properties_on_webview2",
        "sucrose-global-volume-webview2",
        "WebViewLive",
        OS_WEB_VIEW_ENGINE,
    );
}

/// Reads events until the answer to a file request arrives; other events (runtime states, a document) are skipped.
fn property_file_result(portal: &PortalClient, key: &str) -> PropertyFileOutcome {
    let what = format!("file result for {key:?}");
    portal.wait_for(&what, ANSWER_TIMEOUT, |event| match event {
        PortalEvent::PropertyFileResult {
            key: found, outcome, ..
        } if found == key => Some(outcome),
        _ => None,
    })
}

/// Delete Copy in the editor (PROP-04): the all-controls fixture plays on CEF, a ChangeProperty of its slider is saved,
/// DeletePropertyCopy closes the renderers, makes the working copy again from the fixture's file (byte for byte) and the
/// renderers start again (a second engine start for each slot), and the document comes back. Then a picked png is added to
/// the media folder (AddPropertyFile). The fixture's own file never changes. It plays a real wallpaper on the desktop, so
/// it runs on purpose and skips where CEF is not installed.
#[test]
#[ignore = "plays a Web wallpaper on CEF from a scratch data folder; plan 53 runs it"]
fn delete_copy_restarts_the_wallpaper_with_the_source_values() {
    let test = "delete_copy_restarts_the_wallpaper_with_the_source_values";
    if !service_runs(test) || !needs(test, Need::Cef) {
        return;
    }
    let service = TestService::start("delete-copy", &json!({ "Engine": { "Web": "CefSharpLive" } }));
    copy_web_fixture(&service, "all-controls");
    let theme_file = service
        .dir
        .join("Library")
        .join("all-controls")
        .join("SucroseProperties.json");
    let source = std::fs::read(&theme_file).expect("the fixture has its properties file");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) {
        skipped(test, "CEF is not installed next to the executable");
        return;
    }
    assert_eq!(use_theme(&mut portal, "all-controls"), UseOutcome::Applied);
    wait_for_renderer_log(&service, "engine started", os_secs(30, 90));
    if !renderer_logs(&service).contains("engine started engine=\"Cef") {
        skipped(test, "another engine than CEF played the wallpaper here");
        return;
    }
    wait_for_engine_starts_on_every_slot(&service, 1);

    portal.request(&PortalRequest::OpenProperties {
        folder: "all-controls".to_owned(),
    });
    let (view, _) = open_properties(&portal, "all-controls");
    assert_eq!(view.kind, "Base");
    portal.request(&PortalRequest::ChangeProperty {
        folder: "all-controls".to_owned(),
        key: "amount".to_owned(),
        control: json!({"type": "slider", "text": "loc_amount", "min": 0, "max": 10, "step": 0.5, "value": 7.5})
            .to_string(),
    });
    let copy = service.dir.join("Properties").join("all-controlsBase");
    wait_for_copy(&copy, "\"value\": 7.5", os_secs(5, 15));

    portal.request(&PortalRequest::DeletePropertyCopy {
        folder: "all-controls".to_owned(),
    });
    let (view, document) = open_properties(&portal, "all-controls");
    assert_eq!(view.kind, "Base");
    assert!(
        document.contains("\"value\": 2.5"),
        "the document holds the source value: {document}"
    );
    assert_eq!(
        std::fs::read(&copy).expect("the new working copy"),
        source,
        "the copy is the fixture's file byte for byte"
    );
    wait_for_engine_starts_on_every_slot(&service, 2);
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(
        renderer_logs_by_slot(&service)
            .values()
            .all(|log| starts(log).len() == 2),
        "Delete Copy restarts each renderer once"
    );
    assert_eq!(
        std::fs::read(&theme_file).expect("the theme file"),
        source,
        "the source is never written"
    );

    let picked = service.dir.join("Picked");
    std::fs::create_dir_all(&picked).expect("the folder of the picked file");
    let file = picked.join("added.png");
    std::fs::copy(
        service
            .dir
            .join("Library")
            .join("all-controls")
            .join("media")
            .join("sample.png"),
        &file,
    )
    .expect("a png to pick");
    portal.request(&PortalRequest::AddPropertyFile {
        folder: "all-controls".to_owned(),
        key: "picture".to_owned(),
        path: file.to_string_lossy().into_owned(),
    });
    assert_eq!(property_file_result(&portal, "picture"), PropertyFileOutcome::Added);
    assert!(
        service
            .dir
            .join("Library")
            .join("all-controls")
            .join("media")
            .join("added.png")
            .is_file(),
        "the file is in the theme's media folder"
    );
    wait_for_copy(&copy, "added.png", 5);
    assert_eq!(
        std::fs::read(&theme_file).expect("the theme file"),
        source,
        "the source is never written"
    );
}

/// A memory rule pauses the playing wallpaper (PERF-01, PERF-06, D-25): with PerformanceCounter on, MemoryPerformance
/// Pause and MemoryUsage 1 (any machine is above it) and every other rule Resume, the governor acts after 5 polls: the
/// service log says `rule active` for Memory with Pause, the renderer logs `pause changed` at the Light level, the Portal's
/// runtime state says Paused and a Use is refused with RulePaused. It plays a real GIF wallpaper on the desktop from a
/// scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder; plan 57 runs it"]
#[allow(clippy::print_stderr)]
fn a_memory_rule_pauses_the_wallpaper() {
    const NAME: &str = "a_memory_rule_pauses_the_wallpaper";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(
        "memory-rule",
        &json!({
            // The service words its tray texts in the stored language, else in the OS language: English is stored, so
            // the rule line reads "Paused: Memory Usage" on a machine of any language.
            "General": { "Culture": "EN" },
            "Engine": { "Gif": "XavierLive" },
            "Backgroundog": {
                "PerformanceCounter": true,
                "MemoryPerformance": "Pause",
                "MemoryUsage": 1,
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
                "SleepPerformance": "Resume",
                "LockPerformance": "Resume",
            },
        }),
    );
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &first {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"BuiltInGif\""),
            "the built-in GIF renderer plays on slot {slot}: {log}"
        );
    }

    let log = wait_for_service_log(&service, "the memory rule becoming active", |log| {
        log.lines()
            .any(|line| line.contains("rule active") && line.contains("Memory") && line.contains("Pause"))
    });
    assert!(
        !log.contains("rule recovered"),
        "the load stays above the threshold: {log}"
    );
    assert!(
        log.lines()
            .any(|line| line.contains("tray shows the rule") && line.contains("Paused: Memory Usage")),
        "the tray shows the rule: {log}"
    );
    wait_for_renderer_log(&service, "pause changed", os_secs(20, 30));
    let logs = renderer_logs(&service);
    assert!(
        logs.lines()
            .any(|line| line.contains("pause changed") && line.contains("paused=true") && line.contains("Light")),
        "a renderer paused at the Light level: {logs}"
    );
    let runtime = wait_for_runtime(&portal, None, |runtime| runtime.rule == RuleState::Paused);
    assert_eq!(runtime.rule, RuleState::Paused);
    assert_eq!(runtime.rule_condition, Some(RuleCondition::Memory));
    assert_eq!(
        use_theme(&mut portal, "gif-anim"),
        UseOutcome::Refused(UseRefusal::RulePaused),
        "a Use is refused while a rule holds the wallpaper"
    );
}

/// Every rule of the Backgroundog section at Resume except the ones in `except`, the base of the scratch settings of a test
/// that checks one rule: a migrated file carries the maintainer's rules, and a rule that must not be disturbed is Resume.
fn rules_resume_except(except: &[(&str, serde_json::Value)]) -> serde_json::Value {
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

/// One thread that computes and does nothing else until it is dropped, for a test that needs a processor load.
struct BusyThread {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl BusyThread {
    fn start() -> Self {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let asked = std::sync::Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            while !asked.load(std::sync::atomic::Ordering::Relaxed) {
                std::hint::spin_loop();
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for BusyThread {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // The thread only loops: it has nothing to fail with.
            let _ = thread.join();
        }
    }
}

/// A processor rule pauses the playing wallpaper (PERF-01, PERF-06, D-24): ProcessorPerformance Pause and ProcessorUsage 1
/// (a machine in use is above it) with every other rule Resume; the worker reads the load of the whole processor
/// (`\Processor(_Total)\% Processor Time` on Windows, the tick counters on macOS) once a second and the governor acts after
/// 5 polls: the service log says `rule active` for Processor with Pause. It plays a real GIF wallpaper on the desktop from
/// a scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder; plan 61 runs it"]
#[allow(clippy::print_stderr)]
fn a_processor_rule_pauses_the_wallpaper() {
    const NAME: &str = "a_processor_rule_pauses_the_wallpaper";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(
        "processor-rule",
        &json!({
            "Engine": { "Gif": "XavierLive" },
            "Backgroundog": rules_resume_except(&[
                ("ProcessorPerformance", json!("Pause")),
                ("ProcessorUsage", json!(1)),
            ]),
        }),
    );
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"BuiltInGif\""),
            "the built-in GIF renderer plays on slot {slot}: {log}"
        );
    }

    // The limit of 1 % is above an idle core only some of the time, and a hosted Mac has nothing else to do: there one
    // thread of the test stays busy, a share of one core among three or four, until the test ends.
    let _busy = cfg!(target_os = "macos").then(BusyThread::start);
    let log = wait_for_service_log(&service, "the processor rule becoming active", |log| {
        log.lines()
            .any(|line| line.contains("rule active") && line.contains("Processor") && line.contains("Pause"))
    });
    let active = log
        .lines()
        .find(|line| line.contains("rule active") && line.contains("Processor"))
        .expect("the line was just found");
    eprintln!("{NAME}: {active}");
    assert!(
        log.lines().any(|line| line.contains("module started")
            && line.contains("process watch")
            && line.contains("processor=true")),
        "the worker was started for the processor rule: {log}"
    );
    let runtime = wait_for_runtime(&portal, None, |runtime| runtime.rule == RuleState::Paused);
    assert_eq!(runtime.rule_condition, Some(RuleCondition::Processor));
}

/// A copy of the macOS test fixture under the name of another program, running until it is dropped. The fixture ends by
/// itself when its stdin ends, so a test that dies leaves none behind.
#[cfg(target_os = "macos")]
struct NamedProgram(std::process::Child);

#[cfg(target_os = "macos")]
impl NamedProgram {
    fn start(folder: &std::path::Path, name: &str) -> Self {
        let copy = folder.join(name);
        std::fs::copy(common::macos::fixture_program(), &copy).expect("the fixture can be copied");
        let child = std::process::Command::new(&copy)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap_or_else(|error| panic!("the copy named {name} does not start: {error}"));
        Self(child)
    }

    fn runs(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }

    /// One command of the fixture; the log of the service shows what it changed.
    fn carry_out(&mut self, command: &str) {
        use std::io::Write as _;
        let stdin = self.0.stdin.as_mut().expect("the copy reads its commands");
        writeln!(stdin, "{command}").expect("the copy takes a command");
    }
}

#[cfg(target_os = "macos")]
impl Drop for NamedProgram {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        // Longer than the fixture's own limit of 20 s for a main thread that does not end.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while self.runs() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if self.runs() {
            // It did not end by itself; nothing is left to do with a failure here.
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

/// A folder of this test process in the temporary folder, removed when dropped.
#[cfg(target_os = "macos")]
struct ProgramFolder(PathBuf);

#[cfg(target_os = "macos")]
impl Drop for ProgramFolder {
    fn drop(&mut self) {
        // Nothing can be done about a folder that does not go: it is in the temporary folder.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// On macOS a program of the lists pauses the wallpaper and its end lets it go (PERF-09, D-14, D-64 (3)): a copy of the
/// test fixture named UTM for the Virtual rule, then one named AnyDesk for the Remote rule, both rules on Pause and every
/// other one on Resume. AnyDesk can wait in the background for ever, so its copy counts only while it keeps the Mac awake,
/// as such a tool does during a session (D-68 (1)). The worker reads the programs of this user every 2 s and the governor
/// acts after 5 polls and recovers after 3. Before each copy starts, 15 s pass in which no rule acts: nothing on the image
/// holds one by itself. As long passes while the copy of AnyDesk only waits.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder and starts two programs; rust.yml runs it"]
#[allow(clippy::print_stderr)]
fn a_remote_tool_and_a_virtual_machine_program_pause_the_wallpaper() {
    const NAME: &str = "a_remote_tool_and_a_virtual_machine_program_pause_the_wallpaper";
    // Longer than the 5 polls a rule needs to act, one a second, after the list was read once, which takes up to 2 s.
    const QUIET: std::time::Duration = std::time::Duration::from_secs(15);
    if !service_runs(NAME) {
        return;
    }
    let programs = ProgramFolder(std::env::temp_dir().join(format!("sucrose-programs-{}", std::process::id())));
    std::fs::create_dir_all(&programs.0).expect("the temporary folder takes a folder");
    let service = TestService::start(
        "remote-virtual-rule",
        &json!({
            "Engine": { "Gif": "XavierLive" },
            "Backgroundog": rules_resume_except(&[
                ("VirtualPerformance", json!("Pause")),
                ("RemotePerformance", json!("Pause")),
            ]),
        }),
    );
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    wait_for_engine_starts_on_every_slot(&service, 1);
    let acted = |log: &str| log.lines().filter(|line| line.contains("rule active")).count();

    for (round, (program, condition, matched)) in [
        ("UTM", RuleCondition::Virtual, "virtual app matched"),
        ("AnyDesk", RuleCondition::Remote, "remote tool matched"),
    ]
    .into_iter()
    .enumerate()
    {
        std::thread::sleep(QUIET);
        let log = service_log(&service);
        // One line for each program before this one: a rule that acted since the start of the service shows here.
        assert_eq!(acted(&log), round, "a rule acts without the program {program}: {log}");

        let mut running = NamedProgram::start(&programs.0, program);
        let waits = program == "AnyDesk";
        if waits {
            std::thread::sleep(QUIET);
            let log = service_log(&service);
            assert_eq!(acted(&log), round, "{program} acts although it only waits: {log}");
            eprintln!("{NAME}: {program} held nothing while it only waited");
            running.carry_out("awake on");
        }
        let started = std::time::Instant::now();
        let rule = format!("{condition:?}");
        let log = wait_for_service_log(&service, "the rule of the program becoming active", |log| {
            log.lines()
                .any(|line| line.contains("rule active") && line.contains(&rule))
        });
        eprintln!(
            "{NAME}: {program} held the {rule} rule after {:.1} s",
            started.elapsed().as_secs_f64()
        );
        assert!(running.runs(), "the program {program} is still running");
        assert!(
            log.lines()
                .any(|line| line.contains(matched) && line.contains(&format!("name=\"{program}\""))),
            "the worker named the entry {program}: {log}"
        );
        let runtime = wait_for_runtime(&portal, None, |runtime| runtime.rule == RuleState::Paused);
        assert_eq!(runtime.rule_condition, Some(condition));

        if waits {
            running.carry_out("awake off");
        }
        // The one that only had to run ends here, the other one waits on.
        let waiting = waits.then_some(running);
        let ended = std::time::Instant::now();
        wait_for_service_log(
            &service,
            "the rule recovering after the program or its use ended",
            |log| {
                log.lines()
                    .any(|line| line.contains("rule recovered") && line.contains(&rule))
            },
        );
        wait_for_runtime(&portal, None, |runtime| runtime.rule != RuleState::Paused);
        eprintln!(
            "{NAME}: the wallpaper went on {:.1} s after {program} {}",
            ended.elapsed().as_secs_f64(),
            if waits { "was no longer used" } else { "ended" }
        );
        drop(waiting);
    }
}

/// The graphics rule measures the adapter of the machine (PERF-06, D-24): GraphicPerformance Pause, GraphicUsage 1 and no
/// GraphicAdapter stored; the service chooses the first hardware adapter and saves it (the legacy auto-fill), and the worker
/// reads the 3D load of that adapter once a second (the debug line `graphics load sampled` names it). Whether the rule
/// fired depends on what the GPU does, so it is printed, not asserted. It plays a real GIF wallpaper on the desktop from a
/// scratch data folder, so it runs on purpose.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder; plan 61 runs it"]
#[allow(clippy::print_stderr)]
fn a_graphics_rule_samples_the_selected_adapter() {
    const NAME: &str = "a_graphics_rule_samples_the_selected_adapter";
    const NO_ADAPTER: &str = "no graphics adapter to measure";
    const NO_LOAD: &str = "the graphics load could not be read";
    if !service_runs(NAME) {
        return;
    }
    // Where the GPU's driver reports no utilization (the hosted Macs: `SUCROSE_TEST_GPU_LOAD=none`, rust.yml from the
    // probe's d_gpu) there is no load to sample, and the warning that says exactly this stands for the sample: its reader found
    // the GPU's statistics. Elsewhere only a sample passes.
    let excused = std::env::var("SUCROSE_TEST_GPU_LOAD").is_ok_and(|value| value == "none");
    let service = TestService::start_logging(
        "graphics-rule",
        &json!({
            "Engine": { "Gif": "XavierLive" },
            "Backgroundog": rules_resume_except(&[
                ("GraphicPerformance", json!("Pause")),
                ("GraphicUsage", json!(1)),
                ("GraphicAdapter", json!("")),
            ]),
        }),
        "info,sucrose::signals=debug",
    );
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"BuiltInGif\""),
            "the built-in GIF renderer plays on slot {slot}: {log}"
        );
    }

    let sample = |line: &str| {
        line.contains("graphics load sampled")
            || excused && line.contains(NO_LOAD) && line.contains("the driver reports no utilization")
    };
    let log = wait_for_service_log(&service, "a graphics load sample", |log| {
        log.lines().any(sample) || excused && log.contains(NO_ADAPTER)
    });
    if excused && log.contains(NO_ADAPTER) {
        eprintln!("{NAME}: {NO_ADAPTER}, and SUCROSE_TEST_GPU_LOAD=none");
        return;
    }
    let chosen = log
        .lines()
        .find(|line| line.contains("graphics adapter chosen"))
        .unwrap_or_else(|| panic!("the service chose an adapter: {log}"));
    eprintln!("{NAME}: {chosen}");
    let saved = service.settings_file()["Backgroundog"]["GraphicAdapter"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(!saved.is_empty(), "the chosen adapter was saved");
    let sampled = log.lines().find(|line| sample(line)).expect("the line was just found");
    eprintln!("{NAME}: {sampled}");
    assert!(
        sampled.contains(&saved),
        "the sample names the saved adapter {saved:?}: {sampled}"
    );
    eprintln!(
        "{NAME}: the graphics rule fired: {}",
        log.lines()
            .any(|line| line.contains("rule active") && line.contains("Graphic"))
    );
}

/// Network traffic made on purpose while a test waits: datagrams to the documentation address 192.0.2.1 (nobody answers,
/// but they leave through the adapter) and downloads of a public page. It stops and is joined when dropped.
struct Traffic {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Traffic {
    fn start(upload: bool, download: bool) -> Self {
        use std::sync::atomic::Ordering;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut threads = Vec::new();
        if upload {
            let stop = std::sync::Arc::clone(&stop);
            threads.push(std::thread::spawn(move || {
                let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") else {
                    return;
                };
                while !stop.load(Ordering::Relaxed) {
                    let _ = socket.send_to(&[0_u8; 1024], "192.0.2.1:9");
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }));
        }
        if download {
            let stop = std::sync::Arc::clone(&stop);
            // The curl each OS ships with, and the device that takes what nobody reads.
            let (curl, sink) = if cfg!(target_os = "macos") {
                ("/usr/bin/curl", "/dev/null")
            } else {
                ("curl.exe", "NUL")
            };
            threads.push(std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = std::process::Command::new(curl)
                        .args(["-s", "-o", sink, "--max-time", "5", "https://www.bing.com"])
                        .status();
                }
            }));
        }
        Self { stop, threads }
    }
}

impl Drop for Traffic {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// The network adapter that carries the most traffic while the test makes some: the machine has several interfaces (a
/// virtual switch, a VPN), and the legacy auto-fill takes the first one listed, which may carry nothing.
#[allow(clippy::print_stderr)]
fn adapter_with_traffic(name: &str) -> String {
    let list = sucrose_sysinfo::adapters().expect("the network interfaces are listed");
    eprintln!("{name}: adapters {list:?}");
    let mut samplers: Vec<(String, sucrose_sysinfo::ThroughputSampler)> = list
        .iter()
        .filter_map(|adapter| {
            sucrose_sysinfo::ThroughputSampler::new(adapter)
                .ok()
                .map(|sampler| (adapter.clone(), sampler))
        })
        .collect();
    let traffic = Traffic::start(true, true);
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let best = samplers
        .iter_mut()
        .map(|(adapter, sampler)| {
            let (sent, received) = sampler.read().unwrap_or((0.0, 0.0));
            (sent + received, adapter.clone())
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .expect("the machine has a network interface");
    drop(traffic);
    eprintln!("{name}: the busiest adapter is {:?} at {:.0} bytes/s", best.1, best.0);
    best.1
}

/// One network sub-check pauses the playing wallpaper (PERF-01, PERF-07, D-25): NetworkPerformance Pause with only the
/// thresholds in `thresholds` above 0 and every other rule Resume; the service log says `rule active` for Network with the
/// sub-check that acted as `kind`. `traffic` makes the upload and download the threshold needs.
#[allow(clippy::print_stderr)]
fn a_network_threshold_pauses(
    name: &str,
    label: &str,
    kind: &str,
    thresholds: &[(&str, serde_json::Value)],
    traffic: (bool, bool),
) {
    if !service_runs(name) {
        return;
    }
    let mut rules: Vec<(&str, serde_json::Value)> = vec![
        ("NetworkPerformance", json!("Pause")),
        ("PingValue", json!(0)),
        ("UploadValue", json!(0)),
        ("DownloadValue", json!(0)),
    ];
    for (key, value) in thresholds {
        rules.retain(|(existing, _)| existing != key);
        rules.push((key, value.clone()));
    }
    if traffic.0 || traffic.1 {
        rules.push(("NetworkAdapter", json!(adapter_with_traffic(name))));
    }
    let service = TestService::start_logging(
        label,
        &json!({
            "Engine": { "Gif": "XavierLive" },
            "Backgroundog": rules_resume_except(&rules),
        }),
        "info,sucrose::signals=debug",
    );
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{name}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"BuiltInGif\""),
            "the built-in GIF renderer plays on slot {slot}: {log}"
        );
    }
    let _traffic = Traffic::start(traffic.0, traffic.1);
    let wanted = format!("kind=\"{kind}\"");
    let log = wait_for_service_log(&service, "the network rule becoming active", |log| {
        log.lines()
            .any(|line| line.contains("rule active") && line.contains("Network") && line.contains(&wanted))
    });
    let active = log
        .lines()
        .find(|line| line.contains("rule active") && line.contains("Network"))
        .expect("the line was just found");
    eprintln!("{name}: {active}");
    if let Some(sampled) = log.lines().rev().find(|line| line.contains("network sampled")) {
        eprintln!("{name}: {sampled}");
    }
    let runtime = wait_for_runtime(&portal, None, |runtime| runtime.rule == RuleState::Paused);
    assert_eq!(runtime.rule_condition, Some(RuleCondition::Network));
}

/// The host of the list that takes the longest to answer from here. A round trip is whole milliseconds and the rule acts
/// from 1 ms on, while a hosted Mac can sit within 1 ms of a large host.
#[cfg(target_os = "macos")]
#[allow(clippy::print_stderr)]
fn farthest_host(name: &str) -> &'static str {
    use sucrose_sysinfo::{HOSTS, IcmpBackend, PING_TIMEOUT_MS, PingBackend as _};
    let (key, round_trip) = HOSTS
        .iter()
        .filter_map(|(key, host)| {
            let address = IcmpBackend.resolve(host).into_iter().next()?;
            let echo = IcmpBackend.send(&address, PING_TIMEOUT_MS);
            eprintln!("{name}: {key} status={} round_trip={}", echo.status, echo.round_trip);
            echo.answered().then_some((*key, echo.round_trip))
        })
        .max_by_key(|(_, round_trip)| *round_trip)
        .expect("a host of the list answers");
    eprintln!("{name}: ping host={key} round_trip={round_trip}");
    key
}

/// The ping threshold alone pauses the wallpaper (PERF-07): PingValue 1 with the upload and download thresholds at 0,
/// which the legacy order would have shadowed the other way round. It plays a real GIF wallpaper on the desktop from a
/// scratch data folder and pings a public host, so it runs on purpose.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop and uses the network; plan 63 runs it"]
fn a_ping_threshold_pauses_the_wallpaper() {
    a_network_threshold_pauses(
        "a_ping_threshold_pauses_the_wallpaper",
        "ping-rule",
        "Ping",
        &[
            ("PingValue", json!(1)),
            #[cfg(target_os = "macos")]
            (
                "PingType",
                json!(farthest_host("a_ping_threshold_pauses_the_wallpaper")),
            ),
        ],
        (false, false),
    );
}

/// The upload threshold alone pauses the wallpaper (PERF-07): UploadValue 1 Byte with the ping and download thresholds at 0
/// (a ping threshold of 0 must not shadow it). The test sends datagrams while it waits.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop and uses the network; plan 63 runs it"]
fn an_upload_threshold_pauses_the_wallpaper() {
    a_network_threshold_pauses(
        "an_upload_threshold_pauses_the_wallpaper",
        "upload-rule",
        "Upload",
        &[("UploadValue", json!(1)), ("UploadType", json!("Byte"))],
        (true, false),
    );
}

/// The download threshold alone pauses the wallpaper (PERF-07): DownloadValue 1 Byte with the ping and upload thresholds at
/// 0. The test downloads a public page again and again while it waits.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop and uses the network; plan 63 runs it"]
fn a_download_threshold_pauses_the_wallpaper() {
    a_network_threshold_pauses(
        "a_download_threshold_pauses_the_wallpaper",
        "download-rule",
        "Download",
        &[("DownloadValue", json!(1)), ("DownloadType", json!("Byte"))],
        (false, true),
    );
}

/// A rule change from a Portal client takes effect at once (PERF-01, D-24): with a memory rule that pauses the playing
/// GIF wallpaper (MemoryUsage 1, so any machine is above it), Resume releases it after the recovery debounce, Close
/// closes it after the five polls, and switching PerformanceCounter off starts the closed renderer again and stops the
/// rules; the settings file holds the last values. It plays a real GIF wallpaper on the desktop from a scratch data
/// folder, so it runs on purpose.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder; plan 58 runs it"]
#[allow(clippy::print_stderr)]
fn a_rule_change_from_the_portal_takes_effect_at_once() {
    const NAME: &str = "a_rule_change_from_the_portal_takes_effect_at_once";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(
        "rule-change",
        &json!({
            "Engine": { "Gif": "XavierLive" },
            "Backgroundog": {
                "PerformanceCounter": true,
                "MemoryPerformance": "Pause",
                "MemoryUsage": 1,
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
                "SleepPerformance": "Resume",
                "LockPerformance": "Resume",
            },
        }),
    );
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    let first = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &first {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"BuiltInGif\""),
            "the built-in GIF renderer plays on slot {slot}: {log}"
        );
    }
    wait_for_service_log(&service, "the memory rule becoming active", |log| {
        log.lines()
            .any(|line| line.contains("rule active") && line.contains("Memory") && line.contains("Pause"))
    });
    wait_for_renderer_log(&service, "paused=true", os_secs(20, 30));

    // The Pause Rule reaches the running renderer without a restart and applies from its next pause.
    portal.request(&PortalRequest::Change(SettingChange::PausePerformanceType(
        PauseKind::Heavy,
    )));
    wait_for_renderer_log(&service, "pause level changed", os_secs(10, 30));

    // Resume releases the wallpaper after the recovery debounce.
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Resume,
    }));
    wait_for_renderer_log(&service, "paused=false", os_secs(10, 30));
    let log = wait_for_service_log(&service, "the memory rule recovering", |log| {
        log.contains("rule recovered")
    });
    assert!(
        log.lines()
            .any(|line| line.contains("module off") && line.contains("performance")),
        "no rule is left, so the module goes off: {log}"
    );

    // A new action applies to the next trigger: Close closes the wallpaper.
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Close,
    }));
    wait_for_service_log(&service, "the memory rule closing the wallpaper", |log| {
        log.lines()
            .any(|line| line.contains("rule active") && line.contains("Memory") && line.contains("Close"))
    });
    wait_for_renderer_log(&service, "the service asked this renderer to close", os_secs(15, 30));
    let runtime = wait_for_runtime(&portal, None, |runtime| runtime.rule == RuleState::Closed);
    assert_eq!(runtime.rule_condition, Some(RuleCondition::Memory));
    let before = total_engine_starts(&service);

    // The counter switch off releases everything the rules did.
    portal.request(&PortalRequest::Change(SettingChange::PerformanceCounter(false)));
    // A hosted Mac starts a renderer process and AppKit in it far slower than a Windows machine.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(15, 60));
    while total_engine_starts(&service) <= before {
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer did not start again after the counter went off: {}",
            service_log(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let runtime = wait_for_runtime(&portal, None, |runtime| runtime.rule == RuleState::None);
    assert_eq!(runtime.rule_condition, None);
    for line in renderer_logs(&service)
        .lines()
        .filter(|line| line.contains("engine started"))
    {
        eprintln!("{NAME}: {line}");
    }

    let settings = service.settings_file();
    assert_eq!(settings["Backgroundog"]["PausePerformanceType"], "Heavy");
    assert_eq!(settings["Backgroundog"]["PerformanceCounter"], false);
    assert_eq!(settings["Backgroundog"]["MemoryPerformance"], "Close");
}

/// What writes the video of [`tone_video_file`].
const TONE_VIDEO_COMMAND: &str =
    "cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force";

/// The AVI of the `tone-video` fixture (a counter and a quiet 440 Hz tone, 5 s): `SUCROSE_TEST_TONE_VIDEO` when set, else the
/// one `cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force` wrote.
fn tone_video_file() -> Option<PathBuf> {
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

/// The number after `name=` on `line` (a tracing field), when there is one.
fn field_number(line: &str, name: &str) -> Option<f64> {
    line.split(&format!("{name}="))
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[test]
fn a_field_number_is_read_from_a_log_line() {
    let line = "INFO sucrose_engine_mpv::engine: heavy pause position=2.5 other=1";
    assert_eq!(field_number(line, "position"), Some(2.5));
    assert_eq!(field_number(line, "frame"), None);
    assert_eq!(
        field_number("heavy pause engine=\"Mpv\" frame=0.43", "frame"),
        Some(0.43)
    );
}

/// A Heavy pause keeps the picture and releases mpv (PERF-01, PLAY-05, D-044): with PausePerformanceType Heavy and a memory
/// rule that pauses (MemoryUsage 1), the renderer pauses like Light, the surface holds the picture (a share of lit pixels
/// above 0.01) and mpv stops its file; `PerformanceAction` Memory Resume plays on from the saved position (within 0.2 s)
/// with the loop it had. It plays the `tone-video` fixture on the desktop from a scratch data folder, so it runs on
/// purpose. On macOS the rule starts at Resume and is turned to Pause once mpv has drawn: a hosted Mac took up to 8 s from
/// the start to the first picture, longer than the 5 polls a rule armed from the start waits.
#[test]
#[ignore = "plays a video on the desktop from a scratch data folder; plan 65 runs it"]
#[allow(clippy::print_stderr)]
fn a_heavy_pause_keeps_the_picture_and_releases_mpv() {
    const NAME: &str = "a_heavy_pause_keeps_the_picture_and_releases_mpv";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    let Some(video) = tone_video_file() else {
        // CI writes the video before the tests, so on macOS a missing one is a fault and not a reason to skip.
        if cfg!(target_os = "macos") {
            panic!("{NAME}: no tone video: run {TONE_VIDEO_COMMAND}");
        }
        skipped(
            NAME,
            "no tone video: run cargo xtask synth-library --out target/tone-video --media-fixtures first",
        );
        return;
    };
    let service = TestService::start(
        "heavy-pause-mpv",
        &json!({
            "Engine": { "Video": "MpvPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[
                ("MemoryPerformance", json!(if cfg!(target_os = "macos") { "Resume" } else { "Pause" })),
                ("MemoryUsage", json!(1)),
                ("PausePerformanceType", json!("Heavy")),
            ]),
        }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    let mpv_ready = report
        .engines
        .iter()
        .any(|engine| engine.engine == EngineType::MpvPlayerLive && matches!(engine.state, EngineState::Ready { .. }));
    if !report.playable.contains(&WallpaperType::Video) || !mpv_ready {
        skipped(NAME, "libmpv is not installed next to the executable");
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Mpv\""), "mpv plays on slot {slot}: {log}");
    }
    if cfg!(target_os = "macos") {
        wait_for_line_on_every_slot(&service, MPV_HAS_DRAWN, 90);
        portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
            condition: RuleCondition::Memory,
            action: FullScreenAction::Pause,
        }));
    }

    // The rule acts after 5 polls; the Light step comes first, the held picture and the release after it.
    // A hosted Mac draws mpv in software, a frame in about 230 ms.
    wait_for_renderer_log(&service, "heavy pause engine=\"Mpv\" frame=", os_secs(40, 60));
    let logs = renderer_logs(&service);
    let held = logs
        .lines()
        .find(|line| line.contains("heavy pause") && line.contains("engine=\"Mpv\"") && line.contains("frame="))
        .expect("the held-frame line");
    eprintln!("{NAME}: {held}");
    assert!(
        field_number(held, "frame").is_some_and(|fraction| fraction >= 0.01),
        "the held frame has a picture: {held}"
    );
    assert!(
        !logs.contains("no frame captured"),
        "mpv must keep a held frame, not stay at Light: {logs}"
    );
    let paused = logs
        .lines()
        .find(|line| line.contains("heavy pause position="))
        .and_then(|line| field_number(line, "position"))
        .expect("mpv logs the position it released at");
    eprintln!("{NAME}: released at {paused}");

    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Resume,
    }));
    wait_for_renderer_log(&service, "heavy resume", os_secs(20, 30));
    wait_for_renderer_log(&service, "playback started on the new source", os_secs(20, 60));
    let logs = renderer_logs(&service);
    let resume = logs
        .lines()
        .find(|line| line.contains("heavy resume"))
        .expect("the resume line");
    eprintln!("{NAME}: {resume}");
    assert!(resume.contains("loop_file=\"inf\""), "the loop it had: {resume}");
    let resumed = logs
        .lines()
        .rev()
        .find(|line| line.contains("playback started on the new source"))
        .and_then(|line| field_number(line, "position"))
        .expect("the first frame after the resume logs its position");
    eprintln!("{NAME}: resumed at {resumed}");
    assert!(
        (resumed - paused).abs() <= 0.2 || (resumed - paused).abs() >= 5.0 - 0.2,
        "playback goes on within 0.2 s of {paused}, it came back at {resumed}"
    );
}

/// The instant of a log line, from its leading timestamp (`2026-11-29T19:09:47.198356Z`), in seconds since the start of
/// its day (UTC).
fn log_instant(line: &str) -> Option<f64> {
    let time = line.split_whitespace().next()?.split('T').nth(1)?.strip_suffix('Z')?;
    let mut parts = time.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

/// Seconds from `from` to `to`, two [`log_instant`]s of one run that may straddle midnight.
fn log_span(from: f64, to: f64) -> f64 {
    let span = to - from;
    if span < -43_200.0 { span + 86_400.0 } else { span }
}

#[test]
fn a_log_instant_is_read_from_a_line_and_a_span_crosses_midnight() {
    let line = "2026-11-29T19:09:47.198356Z  INFO sucrose_engine_mpv::engine: heavy resume position=16.9";
    let instant = log_instant(line).expect("the timestamp");
    assert!(
        (instant - (19.0 * 3600.0 + 9.0 * 60.0 + 47.198_356)).abs() < 1e-6,
        "{instant}"
    );
    assert_eq!(log_instant("no timestamp here"), None);
    assert!((log_span(86_399.5, 0.5) - 1.0).abs() < 1e-9);
    assert!((log_span(10.0, 12.5) - 2.5).abs() < 1e-9);
}

/// What mpv's render thread logs once it has drawn the first frame of a file (macOS only).
const MPV_HAS_DRAWN: &str = "mpv rendered first frame";

/// The line of a renderer's `log` that says mpv shows its picture again after the first Heavy resume. Elsewhere mpv's clock
/// starts when the frame is on screen. On `macos` it starts before the render thread has drawn, up to 2 s before on a
/// hosted Mac, so there it is the first frame drawn after the resume.
fn shown_after_resume(log: &str, macos: bool) -> Option<&str> {
    if !macos {
        return log
            .lines()
            .find(|line| line.contains("playback started on the new source"));
    }
    log.lines()
        .skip_while(|line| !line.contains("heavy resume"))
        .find(|line| line.contains(MPV_HAS_DRAWN))
}

/// The renderer of macos-26-intel in run 51815984029 let go of the held frame 1.2 s before mpv had drawn again, and mpv's
/// clock had started by then.
#[test]
fn the_picture_after_a_resume_is_the_drawn_one_on_macos() {
    let log = "\
2026-12-24T01:00:02.000000Z  INFO sucrose_engine_mpv::player: playback started hwdec=no
2026-12-24T01:00:02.500000Z  INFO sucrose_engine_mpv::macos: mpv rendered first frame width=1920 height=1080
2026-12-24T01:00:20.000000Z  INFO sucrose_engine_mpv::engine: heavy resume position=3.2 loop_file=\"inf\"
2026-12-24T01:00:20.227413Z  INFO sucrose_engine_mpv::player: playback started on the new source position=3.2
2026-12-24T01:00:21.066524Z  INFO sucrose::render::heavy: held frame released engine=\"Mpv\" after_ms=1066
2026-12-24T01:00:22.262438Z  INFO sucrose_engine_mpv::macos: mpv rendered first frame width=1920 height=1080
";
    let after_the_resume = |line: &str| log_instant(line).expect("a timestamp") - (3600.0 + 20.0);

    let drawn = shown_after_resume(log, true).expect("the frame drawn after the resume");
    assert!((after_the_resume(drawn) - 2.262_438).abs() < 1e-6, "{drawn}");
    let clock = shown_after_resume(log, false).expect("the start of the clock");
    assert!((after_the_resume(clock) - 0.227_413).abs() < 1e-6, "{clock}");

    // The frame of the start does not stand in for the one that is still to come.
    let early = log.rsplit_once("2026-12-24T01:00:22").expect("the last line").0;
    assert_eq!(shown_after_resume(early, true), None);
}

/// A Heavy resume on mpv keeps the held frame until mpv shows its first frame again (D-044, 04-71 H1). With
/// PausePerformanceType Heavy and the Memory rule pausing, the surface holds the picture and mpv stops its file; on
/// `PerformanceAction` Memory Resume mpv loads the file again, which lasts as long as decoding from the keyframe before
/// the saved position. Per slot, the held frame must go (`held frame released`) no earlier than mpv's first frame after
/// the resume (`playback started on the new source`, on macOS the frame drawn after it, see [`shown_after_resume`]):
/// letting it go before shows the surface's black. The clip comes from
/// `SUCROSE_TEST_VIDEO` and is copied into a scratch data folder; the test only tells the fix apart with a clip whose
/// reload takes longer than a second (a 4K clip with keyframes 10 s apart reloads in 2-3 s). It plays on the desktop,
/// so it runs on purpose.
#[test]
#[ignore = "plays a video on mpv from a scratch data folder; the mpv Heavy resume debug session runs it"]
#[allow(clippy::print_stderr)]
fn a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame() {
    const NAME: &str = "a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    let Some(video) = std::env::var_os("SUCROSE_TEST_VIDEO")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    else {
        if cfg!(target_os = "macos") {
            panic!("{NAME}: SUCROSE_TEST_VIDEO names no video: run {TONE_VIDEO_COMMAND}");
        }
        skipped(NAME, "SUCROSE_TEST_VIDEO names no video");
        return;
    };
    // The Memory rule starts at Resume: it is turned to Pause once the clip has played a while, so the pause lands deep
    // in a group of pictures and the reload has to decode its way back to the position.
    let service = TestService::start(
        "heavy-resume-mpv",
        &json!({
            "Engine": { "Video": "MpvPlayerLive", "WallpaperLoop": true },
            "Backgroundog": rules_resume_except(&[
                ("MemoryUsage", json!(1)),
                ("PausePerformanceType", json!("Heavy")),
            ]),
        }),
    );
    write_video_theme(&service, "heavy-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    let mpv_ready = report
        .engines
        .iter()
        .any(|engine| engine.engine == EngineType::MpvPlayerLive && matches!(engine.state, EngineState::Ready { .. }));
    if !report.playable.contains(&WallpaperType::Video) || !mpv_ready {
        skipped(NAME, "libmpv is not installed next to the executable");
        return;
    }
    assert_eq!(use_theme(&mut portal, "heavy-video"), UseOutcome::Applied);
    let slots = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &slots {
        assert!(
            starts(log)[0].contains("engine=\"Mpv\""),
            "mpv plays on slot {slot}: {log}"
        );
    }
    // The waits are wider on a hosted Mac, where mpv draws in software, a frame in about 230 ms.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 90));
    while !renderer_logs_by_slot(&service)
        .values()
        .all(|log| log.contains("playback started"))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "every slot shows its first frame: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    std::thread::sleep(std::time::Duration::from_secs(3));
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Pause,
    }));

    // The rule acts after 5 polls; every slot holds its picture and releases mpv.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(40, 60));
    while !renderer_logs_by_slot(&service)
        .values()
        .all(|log| log.contains("heavy pause engine=\"Mpv\" frame="))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "every slot holds its picture: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    assert!(
        !renderer_logs(&service).contains("no frame captured"),
        "mpv must keep a held frame, not stay at Light: {}",
        renderer_logs(&service)
    );

    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Resume,
    }));
    let macos = cfg!(target_os = "macos");
    let needles = [
        "heavy resume",
        "playback started on the new source",
        "held frame released",
    ];
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(30, 60));
    while !renderer_logs_by_slot(&service)
        .values()
        .all(|log| needles.iter().all(|needle| log.contains(needle)) && shown_after_resume(log, macos).is_some())
    {
        assert!(
            std::time::Instant::now() < deadline,
            "every slot resumes, shows a frame and lets go of the held one: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    for (slot, log) in &renderer_logs_by_slot(&service) {
        let instant = |needle: &str| {
            log.lines()
                .find(|line| line.contains(needle))
                .and_then(log_instant)
                .unwrap_or_else(|| panic!("slot {slot} logs {needle} with a timestamp: {log}"))
        };
        let resumed = instant("heavy resume");
        let shown = shown_after_resume(log, macos)
            .and_then(log_instant)
            .expect("the line of the picture has a timestamp");
        let shown = log_span(resumed, shown);
        let released = log_span(resumed, instant("held frame released"));
        eprintln!(
            "{NAME}: slot {slot}: first frame {shown:.3} s after the resume, held frame released at {released:.3} s, gap {:.3} s",
            (shown - released).max(0.0)
        );
        // The render thread writes its line just after the word that lets the held frame go.
        let line_late = if macos { 0.01 } else { 0.0 };
        assert!(
            released >= shown - line_late,
            "slot {slot}: the held frame went {released:.3} s after the resume, mpv's first frame only came at {shown:.3} s, so the \
             desktop was black for {:.3} s",
            shown - released
        );
    }
}

/// The page of the system-data fixture keeps each group it receives in `window.__data`; this expression gives, per key, the
/// State and the length of every list, and no other value.
const SYSTEM_DATA_PROBE: &str = "JSON.stringify(Object.fromEntries(Object.entries(window.__data || {}).map(([key, group]) => [key, Object.fromEntries(Object.entries(group || {}).filter(([name, value]) => name === 'State' || Array.isArray(value)).map(([name, value]) => [name, Array.isArray(value) ? value.length : value]))])))";

/// What the page behind the developer port `port` holds in `window.__data`, as [`SYSTEM_DATA_PROBE`] gives it; `None` when
/// nothing answers.
fn read_system_data(service: &TestService, port: u16) -> Option<Value> {
    evaluate_in_page(service, port, SYSTEM_DATA_PROBE)
}

/// Whether this image's GPU driver reports no utilization (`SUCROSE_TEST_GPU_LOAD=none`, rust.yml on the hosted Macs): the
/// Graphic group of a page then has State false.
fn gpu_load_is_excused() -> bool {
    std::env::var("SUCROSE_TEST_GPU_LOAD").is_ok_and(|value| value == "none")
}

/// Each system group a page can ask for, with the keys of the legacy object in the order the legacy code writes them, as
/// the tests of sucrose-sysinfo hold them (`tests/payload.rs`, `src/date.rs`).
const DATA_GROUPS: [(&str, &[&str]); 9] = [
    (
        "SystemDate",
        &[
            "Day",
            "Hour",
            "Year",
            "Month",
            "State",
            "Minute",
            "Second",
            "Kind",
            "DayOfYear",
            "Millisecond",
            "DayOfWeek",
        ],
    ),
    (
        "SystemMemory",
        &[
            "Name",
            "State",
            "MemoryLoad",
            "MemoryUsed",
            "VirtualName",
            "MemoryAvailable",
            "VirtualMemoryLoad",
            "VirtualMemoryUsed",
            "VirtualMemoryAvailable",
        ],
    ),
    (
        "SystemProcessor",
        &[
            "Max",
            "Min",
            "Now",
            "Core",
            "Name",
            "Type",
            "Cores",
            "State",
            "Thread",
            "CoresMax",
            "CoresMin",
            "CoresNow",
            "ProcessorCount",
        ],
    ),
    ("SystemGraphic", &["Max", "Min", "Now", "Name", "State", "Manufacturer"]),
    (
        "SystemNetwork",
        &[
            "Host",
            "Name",
            "Ping",
            "State",
            "Total",
            "Online",
            "Upload",
            "Download",
            "PingData",
            "TotalData",
            "UploadData",
            "PingAddress",
            "DownloadData",
            "FormatTotalData",
            "FormatUploadData",
            "FormatDownloadData",
        ],
    ),
    (
        "SystemStorage",
        &["State", "Drivers", "LogicalDrivers", "PhysicalDrivers"],
    ),
    (
        "SystemBattery",
        &[
            "Name",
            "State",
            "Status",
            "Chemistry",
            "SavingMode",
            "BatteryFlag",
            "Description",
            "LifePercent",
            "SaverStatus",
            "FullLifetime",
            "ACPowerStatus",
            "DesignVoltage",
            "LifeRemaining",
            "ChargeStatus",
            "BatteryLifeTime",
            "PowerPlanType",
            "EstimatedRunTime",
            "EnergySaverType",
            "PowerLineStatus",
            "BatteryLifePercent",
            "BatteryFullLifeTime",
            "EstimatedChargeRemaining",
        ],
    ),
    (
        "SystemBios",
        &[
            "Name",
            "State",
            "Caption",
            "Version",
            "Description",
            "ReleaseDate",
            "Manufacturer",
            "SerialNumber",
            "CurrentLanguage",
        ],
    ),
    (
        "SystemMotherboard",
        &["Name", "State", "Product", "Version", "Manufacturer"],
    ),
];

/// What the page of the data groups theme hands out through the developer port: per group the list of its keys and its
/// State, and beside them five facts that are nobody's. No other value leaves the page, so no message and no line of a
/// test can hold what a group says about the computer.
const DATA_GROUPS_PROBE: &str = r#"JSON.stringify({
  groups: Object.fromEntries(Object.entries(window.__data || {}).map(([name, group]) => [name, { keys: Object.keys(group || {}), State: (group || {}).State }])),
  ProcessorCount: window.__data?.SystemProcessor?.ProcessorCount ?? 0,
  MemoryUsed: window.__data?.SystemMemory?.MemoryUsed ?? 0,
  ProductLength: String(window.__data?.SystemMotherboard?.Product ?? "").length,
  Volumes: window.__data?.SystemStorage?.Drivers?.length ?? 0,
  Online: window.__data?.SystemNetwork?.Online === true
})"#;

/// What is wrong with the `group` the page handed out as `read` (its `keys` and its `State`), against the legacy `keys`;
/// `None` when the keys are these in this order and State is a boolean.
fn group_problem(group: &str, read: &Value, keys: &[&str]) -> Option<String> {
    let found: Vec<&str> = read["keys"]
        .as_array()
        .map(|list| list.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if found != keys {
        return Some(format!("{group}: keys {found:?}, not {keys:?}"));
    }
    let state = &read["State"];
    (!state.is_boolean()).then(|| format!("{group}: State is {state} with the keys {found:?}"))
}

/// Everything that is wrong with what a page handed out through [`DATA_GROUPS_PROBE`]; empty when all nine groups came as
/// they should. `battery` is the State this computer's own power reading gives.
fn data_group_problems(read: &Value, battery: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, keys) in DATA_GROUPS {
        let group = &read["groups"][name];
        if group.is_null() {
            problems.push(format!("{name}: not received"));
        } else if let Some(problem) = group_problem(name, group, keys) {
            problems.push(problem);
        }
    }
    for (name, wanted) in [
        ("SystemDate", json!(true)),
        ("SystemMemory", json!(true)),
        ("SystemProcessor", json!(true)),
        ("SystemGraphic", json!(!gpu_load_is_excused())),
        ("SystemNetwork", json!(true)),
        ("SystemStorage", json!(true)),
        ("SystemBattery", battery.clone()),
        ("SystemBios", json!(true)),
        ("SystemMotherboard", json!(true)),
    ] {
        let state = &read["groups"][name]["State"];
        if *state != wanted {
            problems.push(format!("{name}: State {state}, not {wanted}"));
        }
    }
    for fact in ["ProcessorCount", "MemoryUsed", "ProductLength"] {
        if read[fact].as_f64().is_none_or(|value| value <= 0.0) {
            problems.push(format!("{fact} is {}", read[fact]));
        }
    }
    // The hosted Macs have a network, so there the hub's own pinger is proven too; another computer can be offline.
    if cfg!(target_os = "macos") && read["Online"] != json!(true) {
        problems.push(format!("SystemNetwork: Online is {}", read["Online"]));
    }
    problems
}

/// A copy of the system-data theme whose `SucroseCompatible.json` asks for all nine groups and whose page keeps the last
/// object of each, draws no text and is red until all nine have come with exactly the legacy keys in their order, then
/// green.
fn write_data_groups_theme(service: &TestService) {
    copy_web_fixture(service, "system-data");
    let theme = service.dir.join("Library").join("system-data");
    let compatible = theme.join("SucroseCompatible.json");
    let mut calls: Value = serde_json::from_slice(&std::fs::read(&compatible).expect("the fixture has the file"))
        .expect("the file is JSON");
    for (name, _) in DATA_GROUPS {
        calls[name] = json!(format!("Sucrose('{name}', {{0}});"));
    }
    std::fs::write(&compatible, calls.to_string()).expect("the calls can be written");
    let keys: serde_json::Map<String, Value> = DATA_GROUPS
        .iter()
        .map(|(name, keys)| ((*name).to_owned(), json!(keys)))
        .collect();
    let page = DATA_GROUPS_PAGE.replace("__KEYS__", &Value::Object(keys).to_string());
    std::fs::write(theme.join("index.html"), page).expect("the page can be written");
}

/// The page of [`write_data_groups_theme`]; `__KEYS__` is the legacy key list of each group.
const DATA_GROUPS_PAGE: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Sucrose test: data groups</title>
<style>html, body { margin: 0; width: 100%; height: 100%; overflow: hidden; background: #ff0000; }</style>
</head>
<body>
<script>
  var KEYS = __KEYS__;
  window.__data = {};
  function Sucrose(name, data) {
    window.__data[name] = data;
    var complete = Object.keys(KEYS).every(function (group) {
      var value = window.__data[group];
      return !!value && typeof value === "object" && Object.keys(value).join() === KEYS[group].join();
    });
    var colour = complete ? "#00ff00" : "#ff0000";
    document.documentElement.style.background = colour;
    document.body.style.background = colour;
  }
</script>
</body>
</html>
"##;

/// The mean resident size and the processor use of the service `pid` over 30 s, while a page takes all nine groups.
#[cfg(target_os = "macos")]
#[allow(clippy::print_stdout)]
fn measure_the_service(pid: u32) {
    use std::time::{Duration, Instant};

    // The resident size in MB and the processor time used so far in seconds, as `ps` says them.
    let usage = || -> (f64, f64) {
        let (done, listed) = common::macos::run_tool("/bin/ps", &["-o", "rss=,time=", "-p", &pid.to_string()]);
        let mut words = listed.split_whitespace();
        let rss = words.next().and_then(|word| word.parse::<f64>().ok());
        let time = words.next().and_then(|word| {
            word.split(':').try_fold(0.0, |seconds, part| {
                part.parse::<f64>().ok().map(|part| seconds * 60.0 + part)
            })
        });
        match (done, rss, time) {
            (true, Some(rss), Some(time)) => (rss / 1024.0, time),
            _ => panic!("ps says nothing about the service {pid}: {listed}"),
        }
    };
    let (_, before) = usage();
    let started = Instant::now();
    let mut memory = Vec::new();
    while started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_secs(5));
        memory.push(usage().0);
    }
    let (_, after) = usage();
    let cpu = (after - before) / started.elapsed().as_secs_f64() * 100.0;
    let memory = memory.iter().sum::<f64>() / memory.len() as f64;
    println!("macos system measurement service rss {memory:.0} MB cpu {cpu:.1} % (nine groups, mean of 30 s)");
}

/// Waits up to 60 s on every display until the data groups page is green. WKWebView has no developer port, so the page
/// is judged by its picture: red until the nine groups are there with their keys.
#[cfg(target_os = "macos")]
fn turns_green_on_every_display(test: &str, service: &TestService) {
    use common::macos::{Block, Fixture, evidence_dir, ordered, screenshot_problem, wait_seen, wrong_blocks};

    // Inside the display, clear of the menu bar and the Dock.
    const POINTS: [(f64, f64); 5] = [(0.25, 0.3), (0.75, 0.3), (0.5, 0.5), (0.25, 0.7), (0.75, 0.7)];
    let green = POINTS.map(|(x, y)| Block { x, y, rgb: [0, 255, 0] });
    let mut fixture = Fixture::start();
    let folder = evidence_dir().unwrap_or_else(|| service.dir.join("shots"));
    for (index, display) in ordered(&mut fixture).iter().enumerate() {
        // `screencapture -D` counts the displays from 1, the main one first.
        let number = u32::try_from(index).expect("a few displays") + 1;
        let picture = folder.join(format!("data-groups-webkit-{number}.png"));
        wait_seen(&format!("a green page on display {number}"), 60, || {
            if let Some(problem) = screenshot_problem("macos system", number, &picture) {
                return Err(problem);
            }
            let wrong = wrong_blocks(&picture, display, &green, 48)?;
            wrong.is_empty().then_some(()).ok_or_else(|| format!("{wrong:?}"))
        })
        .unwrap_or_else(|problem| panic!("{test}: {problem}: {}", renderer_logs(service)));
    }
}

/// The nine system groups of a page on `engine_name` (WAPI-03): the theme asks for all of them and each arrives with the
/// legacy keys in the legacy order. Through the developer port of every renderer (`port` plus its slot) the test reads the
/// keys, the States and five harmless facts; WKWebView, which has no such port, shows its answer as a colour. It plays a
/// real wallpaper on the desktop, so it runs on purpose and skips where the engine, or Bun on Windows, is missing.
#[allow(clippy::print_stderr)]
fn every_data_group_reaches_a_web_theme(test: &str, scratch: &str, engine_setting: &str, engine_name: &str, port: u16) {
    let need = if engine_name == "Cef" {
        Need::Cef
    } else {
        Need::OsWebView
    };
    if !service_runs(test) || !needs(test, need) {
        return;
    }
    if cfg!(windows) && std::process::Command::new("bun").arg("--version").output().is_err() {
        skipped(test, "Bun is not on the PATH");
        return;
    }
    // At "info": no line of the service or a renderer then holds what a group says.
    let service = TestService::start_logging(
        scratch,
        &json!({
            "Engine": { "Web": engine_setting, "DeveloperPort": port },
            "Backgroundog": rules_resume_except(&[]),
        }),
        "info",
    );
    write_data_groups_theme(&service);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || (engine_name == "WebView2" && !webview2_is_ready(&report)) {
        skipped(test, "the engine is not installed here");
        return;
    }
    assert_eq!(use_theme(&mut portal, "system-data"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &started {
        eprintln!("{test}: slot {slot}: {}", starts(log)[0]);
    }
    if started
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{engine_name}")))
    {
        skipped(test, "another engine played the wallpaper here");
        return;
    }

    #[cfg(target_os = "macos")]
    if engine_name == "WebKit" {
        turns_green_on_every_display(test, &service);
        eprintln!("{test}: the page turned green on every display");
        return;
    }

    let battery = sucrose_sysinfo::read_power_sources()
        .map(|sources| sucrose_sysinfo::battery_snapshot(&sources)["State"].clone())
        .expect("the power sources read");
    let slots = monitor_slots();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(60, 90));
    let mut seen: BTreeMap<u16, Value> = BTreeMap::new();
    let complete = |read: &Value| data_group_problems(read, &battery).is_empty();
    loop {
        for offset in 0..slots {
            let port = port + u16::try_from(offset).expect("a few slots");
            if seen.get(&port).is_some_and(complete) {
                continue;
            }
            if let Some(read) = evaluate_in_page(&service, port, DATA_GROUPS_PROBE) {
                seen.insert(port, read);
            }
        }
        if seen.len() == slots && seen.values().all(complete) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{slots} page(s) had to hold all nine groups: {:?}: {}",
            seen.iter()
                .map(|(port, read)| (port, data_group_problems(read, &battery)))
                .collect::<Vec<_>>(),
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    for (port, read) in &seen {
        eprintln!("{test}: developer port {port}: {read}");
    }
    let logs = renderer_logs(&service);
    assert!(
        logs.lines().any(|line| line.contains("data wanted")
            && DATA_GROUPS
                .iter()
                .all(|(name, _)| line.contains(name.trim_start_matches("System")))),
        "the renderer asked the service for the nine groups: {logs}"
    );

    if engine_name == "Cef" {
        #[cfg(target_os = "macos")]
        measure_the_service(service.pid());
        // Without the wallpaper no page wants a group, and the hub lets every one go.
        let stopped = |log: &str| log.matches("data hub stopped").count();
        let before = stopped(&service_log(&service));
        portal.request(&PortalRequest::RemoveWallpaper { monitor_id: None });
        wait_for_service_log(&service, "the data hub stopping", |log| stopped(log) > before);
    }
}

/// All nine system groups reach a page on CEF (WAPI-03).
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; the macOS legs of CI run it"]
fn every_data_group_reaches_a_web_theme_on_cef() {
    every_data_group_reaches_a_web_theme(
        "every_data_group_reaches_a_web_theme_on_cef",
        "data-groups-cef",
        "CefSharpLive",
        "Cef",
        9380,
    );
}

/// All nine system groups reach a page on the OS web view: WebView2, and WKWebView on macOS (WAPI-03).
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; the macOS legs of CI run it"]
fn every_data_group_reaches_a_web_theme_on_the_os_web_view() {
    every_data_group_reaches_a_web_theme(
        "every_data_group_reaches_a_web_theme_on_the_os_web_view",
        "data-groups-os-web-view",
        "WebViewLive",
        OS_WEB_VIEW_ENGINE,
        9390,
    );
}

/// The last call of the audio fixture's page as JSON text: the payload without its bands, with the length of the cover
/// text as `Cover` and whether the page was marked as `Old`; null before the first call. Only the last call is kept.
#[cfg(target_os = "macos")]
const LAST_AUDIO_CALL: &str = "(() => { const calls = window.__calls; if (!calls || !calls.length) return null; \
     calls.splice(0, calls.length - 1); \
     const { Data, DataLeft, DataRight, ThumbnailString, ...media } = calls[0].payload; \
     media.Cover = (ThumbnailString || '').length; media.Old = !!window.__old; return JSON.stringify(media); })()";

#[cfg(target_os = "macos")]
fn last_audio_call(port: u16) -> Option<Value> {
    match common::macos::page_value(port, LAST_AUDIO_CALL) {
        Ok(Value::String(json)) => serde_json::from_str(&json).ok(),
        _ => None,
    }
}

/// The last call of the page that passes `done`, within `seconds`. What plays is never printed.
#[cfg(target_os = "macos")]
fn wait_for_audio_call(
    service: &TestService,
    port: u16,
    what: &str,
    seconds: u64,
    done: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        let last = last_audio_call(port);
        if let Some(call) = last.as_ref().filter(|call| done(call)) {
            return call.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{what}: not within {seconds} s; the page was called: {}, filled: {:?}: {}",
            last.is_some(),
            last.as_ref().map(filled_media_keys),
            renderer_logs(service)
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// The names of the media keys of a call that are not those of "nothing playing".
#[cfg(target_os = "macos")]
fn filled_media_keys(call: &Value) -> Vec<String> {
    let differs = |now: &Value, nothing: &Value| match (now.as_f64(), nothing.as_f64()) {
        (Some(now), Some(nothing)) => now != nothing,
        _ => now != nothing,
    };
    sucrose_sysinfo::media_unavailable()
        .into_iter()
        .filter(|(key, nothing)| differs(&call[key.as_str()], nothing))
        .map(|(key, _)| key)
        .collect()
}

/// The processes whose command line names `script`, each with its parent.
#[cfg(target_os = "macos")]
fn processes_of_script(script: &std::path::Path) -> Vec<(u32, u32)> {
    let (ran, listed) = common::macos::run_tool("/bin/ps", &["-axww", "-o", "pid=,ppid=,command="]);
    assert!(ran, "ps: {listed}");
    let script = script.to_string_lossy();
    listed
        .lines()
        .filter(|line| line.contains(script.as_ref()))
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?))
        })
        .collect()
}

/// What plays reaches a web theme on macOS: the title, the state, the length and the cover of the track of the tests'
/// own player, also after the service was killed, and no reader stays behind a service that ends (plan 06-64). On Windows
/// a person's own player is needed, and `now_playing_reads_the_current_session` covers it there.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; the macOS legs of CI run it"]
#[allow(clippy::print_stderr)]
fn now_playing_reaches_a_web_theme() {
    const TEST: &str = "now_playing_reaches_a_web_theme";
    const SONG: &str = "Fixture song";
    if !service_runs(TEST) || !needs(TEST, Need::Cef) {
        return;
    }
    let closed = std::env::var("SUCROSE_TEST_MEDIA").as_deref() == Ok("closed");
    let script = std::path::Path::new(env!("CARGO_BIN_EXE_sucrose"))
        .parent()
        .expect("the program is in a folder")
        .join("media-remote")
        .join("mediaremote-adapter.pl");
    let port = common::macos::free_developer_port();
    let service = TestService::start_logging(
        "now-playing",
        &json!({
            "Engine": { "Web": "CefSharpLive", "DeveloperPort": port },
            "Backgroundog": rules_resume_except(&[]),
        }),
        "info",
    );
    copy_web_fixture(&service, "audio");
    // The listening theme brings a permission view: this client waits with `wait_for` alone.
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    assert!(report.playable.contains(&WallpaperType::Web), "{report:?}");
    assert_eq!(use_theme(&mut portal, "audio"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    assert!(
        started
            .values()
            .all(|log| starts(log).first().is_some_and(|line| line.contains("engine=\"Cef"))),
        "CEF plays the theme"
    );

    let first = wait_for_audio_call(&service, port, "a first call of the page", 90, |_| true);
    assert_eq!(first["State"], false, "nothing plays before the player does");

    if closed {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < until {
            if let Some(call) = last_audio_call(port) {
                assert!(filled_media_keys(&call).is_empty(), "{:?}", filled_media_keys(&call));
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        let log = service_log(&service);
        let said = log.matches("the media session is not available").count();
        assert_eq!(said, 1, "the hub says once that the way is closed: {log}");
        assert_eq!(processes_of_script(&script), [], "no reader runs");
        eprintln!("macos media: page closed filled= cover=0");
        return;
    }

    let mut fixture = common::macos::Fixture::start();
    fixture.expect(&format!("player play 240 {SONG}"), "player playing");
    let shown = |call: &Value| {
        call["State"] == true
            && call["Title"] == SONG
            && call["PlaybackState"] == "Playing"
            && call["EndTime"].as_f64() == Some(240_000.0)
            && call["Cover"].as_u64().is_some_and(|length| length > 0)
    };
    let call = wait_for_audio_call(&service, port, "the song and its cover", 20, shown);
    eprintln!(
        "macos media: page playing filled={} cover={}",
        filled_media_keys(&call).join(","),
        call["Cover"]
    );
    wait_for_service_log(&service, "the session being followed", |log| {
        log.contains("media session followed")
    });

    // What the reader costs while the page shows the title, measured here because the service is killed below and another
    // reader runs after that.
    let reader = processes_of_script(&script);
    let [(reader, _)] = reader[..] else {
        panic!("not one reader: (process, parent) {reader:?}");
    };
    let usage = || {
        let (ran, listed) = common::macos::run_tool("/bin/ps", &["-o", "rss=,time=", "-p", &reader.to_string()]);
        let mut words = listed.split_whitespace();
        let (Some(rss), Some(time)) = (words.next(), words.next()) else {
            panic!("ps of the reader {reader}: ran={ran} {listed}");
        };
        let seconds = time
            .split(':')
            .fold(0.0, |seconds, part| seconds * 60.0 + part.parse::<f64>().unwrap_or(0.0));
        (seconds, rss.parse::<f64>().unwrap_or(0.0) / 1024.0)
    };
    let (before, _) = usage();
    let since = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_secs(10));
    let (after, memory) = usage();
    eprintln!(
        "macos media measurement perl cpu={:.1} rss={memory:.0}",
        (after - before) / since.elapsed().as_secs_f64() * 100.0
    );

    // Last in the test. The service is killed as a crash would end it and started again on its folder; the old page is
    // marked, so that it cannot pass for the new one.
    let _ = common::macos::page_value(port, "window.__old = true");
    common::kill_process(service.pid());
    std::thread::sleep(std::time::Duration::from_secs(2));
    let ended_by_itself = processes_of_script(&script).is_empty();
    let mut service = service.restart();
    let restarted = std::time::Instant::now();
    let call = wait_for_audio_call(&service, port, "the song after a new start", 30, |call| {
        call["Old"] == false && shown(call)
    });
    let one_child = |running: &[(u32, u32)]| matches!(running, [(_, parent)] if *parent == service.pid());
    while !one_child(&processes_of_script(&script)) {
        assert!(
            restarted.elapsed() < std::time::Duration::from_secs(30),
            "not one reader of the new service {}: (process, parent) {:?}",
            service.pid(),
            processes_of_script(&script)
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    eprintln!(
        "macos media: page restarted filled={} cover={} reader_of_the_killed_service_ended_by_itself={ended_by_itself}",
        filled_media_keys(&call).join(","),
        call["Cover"]
    );

    let (ran, said) = common::macos::run_tool("/bin/kill", &["-TERM", &service.pid().to_string()]);
    assert!(ran, "kill -TERM: {said}");
    assert!(service.exits_within(EXIT_TIMEOUT), "the service ends on SIGTERM");
    std::thread::sleep(std::time::Duration::from_secs(6));
    assert_eq!(processes_of_script(&script), [], "no reader stays behind");
    eprintln!("macos media: page ended");
}

/// A group is told by its keys: what a page hands out is compared with the legacy list, order included, so a key that is
/// missing, moved or new shows, and so does a State that is not a boolean.
#[test]
fn a_data_group_that_differs_is_told_by_its_keys() {
    let keys = ["Name", "State", "Version"];
    let read = |keys: &[&str], state: Value| json!({ "keys": keys, "State": state });

    assert_eq!(group_problem("SystemBios", &read(&keys, json!(true)), &keys), None);
    assert_eq!(group_problem("SystemBios", &read(&keys, json!(false)), &keys), None);
    for (what, handed_out) in [
        ("a missing key", read(&["Name", "State"], json!(true))),
        ("a moved key", read(&["State", "Name", "Version"], json!(true))),
        ("a new key", read(&["Name", "State", "Version", "Extra"], json!(true))),
        ("a State that is text", read(&keys, json!("true"))),
        ("no State", json!({ "keys": keys })),
        ("nothing", Value::Null),
    ] {
        let problem = group_problem("SystemBios", &handed_out, &keys).unwrap_or_else(|| panic!("{what} passes"));
        assert!(problem.contains("SystemBios"), "{what}: {problem}");
        assert!(problem.contains("keys"), "{what}: {problem}");
        for key in handed_out["keys"].as_array().into_iter().flatten() {
            let key = key.as_str().expect("a key is text");
            assert!(problem.contains(key), "{what}: {problem} does not name {key}");
        }
    }
}

/// The page of the `system-data` fixture receives the Graphic, Network, Storage and Battery groups on `engine_name` (WAPI-03):
/// the renderer asks for the four groups and the page holds each group in `window.__data`, which is read through the
/// developer port of every renderer (`port` plus its slot). Storage and Network have State true, Graphic too where the
/// image's driver reports a load ([`gpu_load_is_excused`]), and the Battery State is what this machine's own power reading
/// gives. It plays a real wallpaper on the desktop and on Windows needs Bun on the PATH, so it runs on purpose and skips
/// where the engine or Bun is missing.
#[allow(clippy::print_stderr)]
fn system_data_reaches_a_web_theme(test: &str, scratch: &str, engine_setting: &str, engine_name: &str, port: u16) {
    if cfg!(windows) && std::process::Command::new("bun").arg("--version").output().is_err() {
        skipped(test, "Bun is not on the PATH");
        return;
    }
    let service = TestService::start_logging(
        scratch,
        &json!({
            "Engine": { "Web": engine_setting, "DeveloperPort": port },
            "Backgroundog": rules_resume_except(&[]),
        }),
        "info,sucrose_engine_cef=debug,sucrose_engine_webview2=debug",
    );
    copy_web_fixture(&service, "system-data");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web) || (engine_name == "WebView2" && !webview2_is_ready(&report)) {
        skipped(test, "the engine is not installed here");
        return;
    }
    assert_eq!(use_theme(&mut portal, "system-data"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &started {
        eprintln!("{test}: slot {slot}: {}", starts(log)[0]);
    }
    if started
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{engine_name}")))
    {
        skipped(test, "another engine played the wallpaper here");
        return;
    }

    let slots = monitor_slots();
    let keys = ["SystemGraphic", "SystemNetwork", "SystemStorage", "SystemBattery"];
    let complete = |data: &Value| {
        keys.iter().all(|key| !data[*key].is_null())
            && data["SystemStorage"]["LogicalDrivers"].as_u64().unwrap_or(0) > 0
            && data["SystemStorage"]["PhysicalDrivers"].as_u64().unwrap_or(0) > 0
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut seen: BTreeMap<u16, Value> = BTreeMap::new();
    loop {
        for offset in 0..slots {
            let port = port + u16::try_from(offset).expect("a few slots");
            if seen.get(&port).is_some_and(complete) {
                continue;
            }
            if let Some(data) = read_system_data(&service, port) {
                seen.insert(port, data);
            }
        }
        if seen.len() == slots && seen.values().all(complete) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{slots} page(s) had to hold all four groups, seen {seen:?}: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    }

    // The data pushes are not logged one by one; the page asked for the four groups once.
    let logs = renderer_logs(&service);
    assert!(
        logs.lines().any(|line| line.contains("data wanted")
            && ["Battery", "Graphic", "Network", "Storage"]
                .iter()
                .all(|group| line.contains(group))),
        "the renderer asked the service for the four groups: {logs}"
    );
    let battery = sucrose_sysinfo::read_power_sources()
        .map(|sources| sucrose_sysinfo::battery_snapshot(&sources)["State"].clone())
        .expect("the power sources read");
    for (port, data) in &seen {
        eprintln!("{test}: developer port {port}: {data}");
        assert_eq!(
            data["SystemGraphic"]["State"],
            !gpu_load_is_excused(),
            "Graphic State on port {port}: {data}"
        );
        assert_eq!(
            data["SystemNetwork"]["State"], true,
            "Network State on port {port}: {data}"
        );
        assert_eq!(
            data["SystemStorage"]["State"], true,
            "Storage State on port {port}: {data}"
        );
        assert!(
            data["SystemStorage"]["Drivers"].as_u64().unwrap_or(0) > 0,
            "the page holds the drives on port {port}: {data}"
        );
        assert_eq!(
            data["SystemBattery"]["State"], battery,
            "Battery State follows this machine's battery on port {port}: {data}"
        );
    }
}

/// All four Round D data groups reach a page on CEF (WAPI-03).
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; plan 64 runs it"]
fn system_data_reaches_a_web_theme_on_cef() {
    const NAME: &str = "system_data_reaches_a_web_theme_on_cef";
    if !service_runs(NAME) || !needs(NAME, Need::Cef) {
        return;
    }
    system_data_reaches_a_web_theme(
        "system_data_reaches_a_web_theme_on_cef",
        "system-data-cef",
        "CefSharpLive",
        "Cef",
        9340,
    );
}

/// All four Round D data groups reach a page on WebView2 (WAPI-03).
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; plan 64 runs it"]
fn system_data_reaches_a_web_theme_on_webview2() {
    const NAME: &str = "system_data_reaches_a_web_theme_on_webview2";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("WKWebView has no developer port, 06-CONTEXT D-22")) {
        return;
    }
    system_data_reaches_a_web_theme(
        "system_data_reaches_a_web_theme_on_webview2",
        "system-data-webview2",
        "WebViewLive",
        "WebView2",
        9350,
    );
}

/// What a Heavy pause does to a Web wallpaper on `engine_name` (PERF-01, PLAY-05, D-044): with PausePerformanceType Heavy and a
/// memory rule turned to Pause once the page has loaded (MemoryUsage 1) the renderer pauses the page, the surface holds the picture (a share of lit pixels
/// above 0.01) and the engine lets go (CEF hides the window and freezes the page lifecycle, WebView2 sets the view invisible
/// and suspends it); `PerformanceAction` Memory Resume thaws or shows it and plays on, and once the held frame is gone a
/// second Heavy pause captures a picture again on every slot (04-71 H3). It plays the `tone` fixture on the desktop from a
/// scratch data folder, so it runs on purpose and skips where the engine is missing.
#[allow(clippy::print_stderr)]
fn a_heavy_pause_suspends_a_web_theme(
    test: &str,
    need: Need,
    scratch: &str,
    engine_setting: &str,
    engine_name: &str,
    held_by: &str,
) {
    if !service_runs(test) || !needs(test, need) {
        return;
    }
    let service = TestService::start_logging(
        scratch,
        &json!({
            "Engine": { "Web": engine_setting },
            "Backgroundog": rules_resume_except(&[
                ("MemoryUsage", json!(1)),
                ("PausePerformanceType", json!("Heavy")),
            ]),
        }),
        "info",
    );
    copy_web_fixture(&service, "tone");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Web)
        || (engine_setting == "WebViewLive" && !webview2_is_ready(&report))
    {
        skipped(test, "the engine is not installed here");
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &started {
        eprintln!("{test}: slot {slot}: {}", starts(log)[0]);
    }
    if started
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{engine_name}")))
    {
        skipped(test, "another engine played the wallpaper here");
        return;
    }
    // The Memory rule is turned to Pause once every page has loaded and painted: a pause that lands before the first
    // paint captures nothing and keeps the engine at Light (a CEF start on a new scratch profile took 6 s once).
    // A hosted Mac reads an engine from disk at its first start: a page there has a minute, as in macos_engines.rs.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(40, 60));
    while !renderer_logs_by_slot(&service)
        .values()
        .all(|log| log.contains("page loaded"))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "every page loads: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Pause,
    }));

    // The rule acts after 5 polls; the Light step comes first, the held picture and the engine's release after it.
    let frame_marker = format!("heavy pause engine=\"{engine_name}\" frame=");
    // The engine's own line says what it let go of in a field. WKWebView has none to name (it hides its view and
    // suspends its media), so its line is the one of the two without the frame.
    let names_what = engine_name != "WebKit";
    let release_marker = if names_what {
        format!("heavy pause engine=\"{engine_name}\" {held_by}=")
    } else {
        format!("heavy pause engine=\"{engine_name}\"")
    };
    let releases = |line: &str| line.contains(&release_marker) && !line.contains("frame=");
    wait_for_renderer_log(&service, &frame_marker, os_secs(40, 60));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(20, 60));
    while !renderer_logs(&service).lines().any(releases) {
        assert!(
            std::time::Instant::now() < deadline,
            "the renderer logs never held {release_marker}: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let logs = renderer_logs(&service);
    let held = logs
        .lines()
        .find(|line| line.contains(&frame_marker))
        .expect("the held-frame line");
    eprintln!("{test}: {held}");
    assert!(
        field_number(held, "frame").is_some_and(|fraction| fraction >= 0.01),
        "the held frame has a picture: {held}"
    );
    assert!(
        !logs.contains("no frame captured"),
        "{engine_name} must keep a held frame, not stay at Light: {logs}"
    );
    let released = logs.lines().find(|line| releases(line)).expect("the engine's own line");
    eprintln!("{test}: {released}");
    if names_what {
        assert!(
            released.contains(&format!("{held_by}=true")),
            "the engine let go of the page: {released}"
        );
    }
    if engine_name == "WebView2" {
        wait_for_renderer_log(&service, "webview suspended ok=", 20);
        let suspended = renderer_logs(&service)
            .lines()
            .find(|line| line.contains("webview suspended ok="))
            .map(str::to_owned)
            .expect("WebView2 answers TrySuspend");
        eprintln!("{test}: {suspended}");
        assert!(
            suspended.contains("ok=true"),
            "WebView2 suspended the page: {suspended}"
        );
    }

    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Resume,
    }));
    let resume_marker = format!("heavy resume engine=\"{engine_name}\"");
    wait_for_renderer_log(&service, &resume_marker, os_secs(20, 30));
    let logs = renderer_logs(&service);
    eprintln!(
        "{test}: {}",
        logs.lines()
            .find(|line| line.contains(&resume_marker))
            .expect("the resume line")
    );

    // The page shows its own picture again once the held frame is gone (04-71 H3: on CEF it stayed hidden and black), so
    // the next Heavy pause captures a picture on every slot instead of keeping the engine at Light.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(20, 60));
    while !renderer_logs_by_slot(&service)
        .values()
        .all(|log| log.contains("held frame released"))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "every slot lets go of the held frame: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // CEF shows its window on the resume before Chromium has painted into it, so the held frame stays above that window
    // from the hold on, and goes no earlier than a second after the resume and once the page produces frames again (the
    // short black at the resume, debug session cef-heavy-resume-stays-black); WebView2 keeps the frame below its view.
    // On macOS the held frame is above what every engine draws, WKWebView's view included (apps/sucrose/src/render/heavy.rs).
    for (slot, log) in &renderer_logs_by_slot(&service) {
        let instant = |needle: &str| log.lines().find(|line| line.contains(needle)).and_then(log_instant);
        let above = instant("held frame above the engine");
        if engine_name == "Cef" {
            let frozen = instant(&release_marker).expect("the freeze line");
            assert!(
                above.is_some_and(|above| log_span(above, frozen) >= 0.0),
                "slot {slot}: the held frame is above CEF's window before the window is hidden: {log}"
            );
            let resumed = instant(&resume_marker).expect("the resume line");
            let frames = instant("the page produces frames again after the resume").unwrap_or_else(|| {
                panic!("slot {slot}: Chromium produces frames for the page after the resume: {log}")
            });
            let released = instant("held frame released").expect("the release line");
            eprintln!(
                "{test}: slot {slot}: frames {:.3} s after the resume, held frame released at {:.3} s",
                log_span(resumed, frames),
                log_span(resumed, released)
            );
            assert!(
                log_span(resumed, released) >= 0.9 && log_span(frames, released) >= 0.0,
                "slot {slot}: the held frame stays a second after the resume and until the page produces frames: {log}"
            );
        } else if engine_name == "WebKit" {
            let hidden = log
                .lines()
                .find(|line| releases(line))
                .and_then(log_instant)
                .unwrap_or_else(|| panic!("slot {slot}: the line of the hidden view: {log}"));
            assert!(
                above.is_some_and(|above| log_span(above, hidden) >= 0.0),
                "slot {slot}: the held frame is above WKWebView's view before the view is hidden: {log}"
            );
            let resumed = instant(&resume_marker).expect("the resume line");
            let released = instant("held frame released").expect("the release line");
            eprintln!(
                "{test}: slot {slot}: held frame released at {:.3} s after the resume",
                log_span(resumed, released)
            );
            assert!(
                log_span(resumed, released) >= 0.9,
                "slot {slot}: the held frame stays a second after the resume: {log}"
            );
        } else {
            assert!(
                above.is_none(),
                "slot {slot}: {engine_name} keeps the held frame below its own window: {log}"
            );
        }
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
    portal.request(&PortalRequest::Change(SettingChange::PerformanceAction {
        condition: RuleCondition::Memory,
        action: FullScreenAction::Pause,
    }));
    let captures = |log: &str| -> Vec<String> {
        log.lines()
            .filter(|line| line.contains(&frame_marker) || line.contains("no frame captured"))
            .map(str::to_owned)
            .collect()
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(40, 60));
    while !renderer_logs_by_slot(&service)
        .values()
        .all(|log| captures(log).len() >= 2)
    {
        assert!(
            std::time::Instant::now() < deadline,
            "every slot pauses at Heavy a second time: {}",
            renderer_logs(&service)
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    for (slot, log) in &renderer_logs_by_slot(&service) {
        let second = captures(log).swap_remove(1);
        eprintln!("{test}: slot {slot}: {second}");
        assert!(
            !second.contains("no frame captured")
                && field_number(&second, "frame").is_some_and(|fraction| fraction >= 0.01),
            "slot {slot}: the page shows a picture again after the resume, so the next Heavy pause holds it: {second}"
        );
    }
}

/// A Heavy pause freezes a Web theme on CEF and keeps its picture, and the page shows again after the resume (PERF-01,
/// PLAY-05, debug session cef-heavy-resume-stays-black).
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; plan 66 runs it"]
fn a_heavy_pause_suspends_a_web_theme_on_cef() {
    a_heavy_pause_suspends_a_web_theme(
        "a_heavy_pause_suspends_a_web_theme_on_cef",
        Need::Cef,
        "heavy-pause-cef",
        "CefSharpLive",
        "Cef",
        "frozen",
    );
}

/// A Heavy pause suspends a Web theme on the OS web view, WebView2 on Windows and WKWebView on macOS, and keeps its
/// picture (PERF-01, PLAY-05).
#[test]
#[ignore = "plays a Web wallpaper on the desktop from a scratch data folder; plan 66 runs it"]
fn a_heavy_pause_suspends_a_web_theme_on_webview2() {
    a_heavy_pause_suspends_a_web_theme(
        "a_heavy_pause_suspends_a_web_theme_on_webview2",
        Need::OsWebView,
        "heavy-pause-webview2",
        "WebViewLive",
        OS_WEB_VIEW_ENGINE,
        "suspended",
    );
}
/// How many times `needle` is in `text`.
fn occurrences(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

#[test]
fn occurrences_counts_every_match() {
    assert_eq!(
        occurrences("page muted muted=true\npage muted muted=true", "muted=true"),
        2
    );
    assert_eq!(occurrences("nothing", "muted=true"), 0);
}

/// Waits until `text_of` holds `needle` more often than `before` times, up to `seconds`.
fn wait_for_more(text_of: impl Fn() -> String, needle: &str, before: usize, seconds: u64) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    while occurrences(&text_of(), needle) <= before {
        assert!(
            std::time::Instant::now() < deadline,
            "the log never held more than {before} of {needle}: {}",
            text_of()
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// A volume change from a Portal client reaches the running wallpaper (PLAY-02): the `tone-props` page on CEF lowers its audio
/// sessions to 0.30 for a WallpaperVolume of 30, mutes its page for 0 and comes back for 100 (on macOS the page applies the
/// level itself, and the tone is heard: about a third of its peak at 30, none at 0); the `tone-video` fixture on mpv
/// logs `volume changed volume=20`. It plays real, quiet sounds on the desktop, so it runs on purpose and skips where CEF,
/// libmpv or the tone video are missing.
#[test]
#[ignore = "plays a Web wallpaper with a quiet tone from a scratch data folder; plan 68 runs it"]
#[allow(clippy::print_stderr)]
fn a_volume_change_reaches_the_running_wallpaper() {
    const NAME: &str = "a_volume_change_reaches_the_running_wallpaper";
    if !service_runs(NAME) || !needs(NAME, Need::Cef) {
        return;
    }
    {
        let service = TestService::start(
            "volume-change-cef",
            &json!({ "Engine": { "Web": "CefSharpLive", "WallpaperVolume": 100 } }),
        );
        copy_web_fixture(&service, "tone-props");
        let (mut portal, _) = PortalClient::hello(&service, None);
        let report = wait_for_engines(&portal);
        if !report.playable.contains(&WallpaperType::Web) {
            skipped(NAME, "CEF is not installed next to the executable");
        } else {
            assert_eq!(use_theme(&mut portal, "tone-props"), UseOutcome::Applied);
            let first = wait_for_engine_starts_on_every_slot(&service, 1);
            for line in first.values().filter_map(|log| starts(log).first().copied()) {
                eprintln!("{NAME}: {line}");
            }
            if first
                .values()
                .filter_map(|log| starts(log).first().copied())
                .any(|line| !line.contains("engine=\"Cef"))
            {
                skipped(NAME, "another engine than CEF played the wallpaper here");
            } else {
                let logs = || renderer_logs(&service);
                let change = |portal: &mut PortalClient, volume: u8| {
                    portal.request(&PortalRequest::Change(SettingChange::WallpaperVolume(volume)));
                };
                // macOS has no volume per process, so there the page applies the level and the tone is the proof.
                let before = cfg!(target_os = "macos").then(|| read_tone(&service));
                let muted = occurrences(&logs(), "page muted muted=true");
                change(&mut portal, 30);
                if let Some(before) = before {
                    wait_for_renderer_log(&service, "page volume applied level=30", os_secs(20, 60));
                    wait_for_quieter(&service, before.max_peak / 2.0);
                    let after = read_tree_audio(&service, std::time::Duration::from_secs(2));
                    assert_page_volume_follows(NAME, 30, before, after);
                } else {
                    wait_for_renderer_log(&service, "level=0.30", 20);
                }
                change(&mut portal, 0);
                wait_for_more(logs, "page muted muted=true", muted, os_secs(20, 60));
                if cfg!(target_os = "macos") {
                    wait_for_quieter(&service, 0.0);
                    let silent = read_tree_audio(&service, std::time::Duration::from_secs(2));
                    eprintln!("{NAME}: at a volume of 0: {silent:?}");
                    assert_eq!(silent.max_peak, 0.0, "a muted page is heard: {silent:?}");
                    assert!(silent.sessions >= 1, "nothing was listened to: {silent:?}");
                }
                // What says that the page is back: macOS has no session level to restore.
                let returned = |text: &str| {
                    let restored = if cfg!(target_os = "macos") {
                        0
                    } else {
                        occurrences(text, "audio level restored")
                    };
                    occurrences(text, "page muted muted=false") + restored
                };
                let back = returned(&logs());
                change(&mut portal, 100);
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(20, 60));
                loop {
                    let text = logs();
                    if returned(&text) > back && service.settings_file()["Engine"]["WallpaperVolume"] == 100 {
                        break;
                    }
                    assert!(
                        std::time::Instant::now() < deadline,
                        "the page never came back at the full volume: {text}"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                // Heard again, so the silence before was the volume of 0 and not a page or an instrument that had ended.
                if cfg!(target_os = "macos") {
                    let again = read_tone(&service);
                    eprintln!("{NAME}: back at 100: {again:?}");
                }
            }
        }
    }
    let Some(video) = tone_video_file() else {
        skipped(
            NAME,
            "no tone video: run cargo xtask synth-library --out target/tone-video --media-fixtures first",
        );
        return;
    };
    let service = TestService::start(
        "volume-change-mpv",
        &json!({ "Engine": { "Video": "MpvPlayerLive", "WallpaperLoop": true } }),
    );
    write_video_theme(&service, "tone-video", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    let mpv_ready = report
        .engines
        .iter()
        .any(|engine| engine.engine == EngineType::MpvPlayerLive && matches!(engine.state, EngineState::Ready { .. }));
    if !report.playable.contains(&WallpaperType::Video) || !mpv_ready {
        skipped(NAME, "libmpv is not installed next to the executable");
        return;
    }
    assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{NAME}: slot {slot}: {line}");
        assert!(line.contains("engine=\"Mpv\""), "mpv plays on slot {slot}: {log}");
    }
    portal.request(&PortalRequest::Change(SettingChange::WallpaperVolume(20)));
    wait_for_renderer_log(&service, "volume changed volume=20", os_secs(20, 60));
    assert_eq!(service.settings_file()["Engine"]["WallpaperVolume"], 20);
}

/// The silent rule mutes while another application plays (PLAY-04): a second service plays the `tone` theme (a process tree of
/// its own); the first one has VolumeSilent on with a sensitivity of 1 and plays `tone-props`. It logs `sound rules muted=true
/// reason=silent`, and once the second service is stopped it logs `muted=false` within 5 s (15 s on macOS). Another
/// application's sound on a person's desktop can keep the first one muted: the run says so instead of failing on it. A
/// hosted Mac has no such sound, so there it fails. It plays two quiet tones on the desktop, so it runs on purpose.
#[test]
#[ignore = "plays two quiet tones from scratch data folders; plan 68 runs it"]
#[allow(clippy::print_stderr)]
fn the_silent_rule_mutes_while_another_application_plays() {
    const NAME: &str = "the_silent_rule_mutes_while_another_application_plays";
    if !service_runs(NAME) || !needs(NAME, Need::Cef) {
        return;
    }
    if !sucrose_platform::current().capabilities().other_audio_detection {
        skipped(NAME, "this OS cannot see another application's sound");
        return;
    }
    let first = TestService::start(
        "silent-rule-first",
        &json!({ "Engine": { "Web": "CefSharpLive", "VolumeSilent": true, "VolumeSilentSensitivity": 1 } }),
    );
    copy_web_fixture(&first, "tone-props");
    let (mut first_portal, _) = PortalClient::hello(&first, None);
    let report = wait_for_engines(&first_portal);
    if !report.playable.contains(&WallpaperType::Web) {
        skipped(NAME, "CEF is not installed next to the executable");
        return;
    }
    // Nothing else plays yet (apart from what runs on this desktop): the rule is on and the wallpaper is not muted by it.
    assert_eq!(use_theme(&mut first_portal, "tone-props"), UseOutcome::Applied);
    for line in wait_for_engine_starts_on_every_slot(&first, 1)
        .values()
        .filter_map(|log| starts(log).first().copied())
    {
        eprintln!("{NAME}: first: {line}");
    }
    // The scan runs every second: give it a few before looking at what it found.
    std::thread::sleep(std::time::Duration::from_secs(3));
    let log = service_log(&first);
    if log
        .lines()
        .rev()
        .find(|line| line.contains("sound rules muted="))
        .is_some_and(|line| line.contains("sound rules muted=true reason=silent"))
    {
        // Another application plays on this desktop, so the second service's tone cannot be told apart: what is left to
        // prove is that the rule mutes for a real other application and gives the volume back when it is turned off.
        let muted_line = log
            .lines()
            .find(|line| line.contains("sound rules muted=true reason=silent"))
            .expect("the muted line");
        eprintln!("{NAME}: another application's sound kept the first service muted: {muted_line}");
        let before = occurrences(&log, "sound rules muted=false");
        first_portal.request(&PortalRequest::Change(SettingChange::VolumeSilent(false)));
        let off = wait_for_service_log(&first, "the rule turned off", |log| {
            occurrences(log, "sound rules muted=false") > before
        });
        eprintln!(
            "{NAME}: {}",
            off.lines()
                .rev()
                .find(|line| line.contains("sound rules muted=false"))
                .expect("the unmuted line")
        );
        let muted = occurrences(&off, "sound rules muted=true reason=silent");
        first_portal.request(&PortalRequest::Change(SettingChange::VolumeSilent(true)));
        wait_for_service_log(&first, "the rule turned on again", |log| {
            occurrences(log, "sound rules muted=true reason=silent") > muted
        });
        skipped(
            NAME,
            "another application's sound kept the first service muted, so the unmute after the second service stops was not checked",
        );
        return;
    }
    let before = occurrences(&service_log(&first), "sound rules muted=true reason=silent");

    let second = TestService::start(
        "silent-rule-second",
        &json!({ "Engine": { "Web": "CefSharpLive", "WallpaperVolume": 100 } }),
    );
    copy_web_fixture(&second, "tone");
    let (mut second_portal, _) = PortalClient::hello(&second, None);
    assert_eq!(use_theme(&mut second_portal, "tone"), UseOutcome::Applied);
    for line in wait_for_engine_starts_on_every_slot(&second, 1)
        .values()
        .filter_map(|log| starts(log).first().copied())
    {
        eprintln!("{NAME}: second: {line}");
    }

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let muted_line = loop {
        let log = service_log(&first);
        if occurrences(&log, "sound rules muted=true reason=silent") > before
            || (before == 0 && log.contains("sound rules muted=true reason=silent"))
        {
            break log
                .lines()
                .rev()
                .find(|line| line.contains("sound rules muted=true reason=silent"))
                .expect("the muted line")
                .to_owned();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the first service never muted for the second one's tone: {log}"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    eprintln!("{NAME}: {muted_line}");

    // The second service ends: its sound stops and the first one's volume returns within a few scans. A Mac has no job
    // that ends the renderer with its service: the renderer and CEF's helpers end once they see the service gone.
    drop(second_portal);
    drop(second);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(os_secs(5, 15));
    let back_line = loop {
        let log = service_log(&first);
        let last = log
            .lines()
            .rev()
            .find(|line| line.contains("sound rules muted="))
            .map(str::to_owned);
        if let Some(line) = last.filter(|line| line.contains("sound rules muted=false")) {
            break line;
        }
        if std::time::Instant::now() >= deadline {
            // Nothing else plays on a hosted Mac, so there this is a failure.
            #[cfg(target_os = "macos")]
            {
                say_sounds(first.pid());
                panic!("{NAME}: not unmuted within 15 s of the second service's end: {log}");
            }
            #[cfg(not(target_os = "macos"))]
            {
                eprintln!(
                    "{NAME}: not unmuted within 5 s: another application's sound on this desktop may keep it muted: {log}"
                );
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    };
    eprintln!("{NAME}: {back_line}");
}

/// What Core Audio says about every process with running output beside the service `service`, and which of the three
/// rules for Sucrose's own sound holds for it. No bundle id is printed (another program is never named).
#[cfg(target_os = "macos")]
#[allow(clippy::print_stderr)]
fn say_sounds(service: u32) {
    use sucrose_platform::audio::{ALERT_SOUNDS, PLAYS_FOR_AN_APP};
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    let mut system = System::new().expect("the process list can be read");
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let pairs: Vec<(u32, u32)> = system
        .processes()
        .values()
        .map(|process| (process.pid().as_u32(), process.parent().map_or(0, Pid::as_u32)))
        .collect();
    let tree = sucrose_platform::audio::descendants(service, &pairs);
    let own = sucrose_platform::own_sound_processes(service);
    let sounds = match sucrose_platform::sounds() {
        Ok(sounds) => sounds,
        Err(error) => {
            eprintln!("macos audio: the processes with sound cannot be read: {error}");
            return;
        }
    };
    eprintln!(
        "macos audio: service pid={service}, {} processes with a Core Audio object",
        sounds.len()
    );
    for sound in sounds.iter().filter(|sound| sound.running) {
        let in_tree = tree.contains(&sound.process);
        let holder_in_tree = sound.responsible.is_some_and(|holder| tree.contains(&holder));
        let is_own = own.contains(&sound.process);
        eprintln!(
            "macos audio: running pid={} parent={} responsible={:?} webkit={} alert={} rule1_tree={in_tree} \
             rule2_responsible={holder_in_tree} rule3_webkit={} own={is_own}",
            sound.process,
            sound.parent,
            sound.responsible,
            PLAYS_FOR_AN_APP.iter().any(|start| sound.bundle.starts_with(start)),
            sound.bundle == ALERT_SOUNDS,
            is_own && !in_tree && !holder_in_tree,
        );
    }
}

/// How many processes with running output are the service's own.
#[cfg(target_os = "macos")]
fn own_running(service: u32) -> usize {
    let own = sucrose_platform::own_sound_processes(service);
    sucrose_platform::sounds().map_or(0, |sounds| {
        sounds
            .iter()
            .filter(|sound| sound.running && own.contains(&sound.process))
            .count()
    })
}

/// The volume a renderer's log names last in a line `volume changed volume=<n>`; `None` without one.
#[cfg(target_os = "macos")]
fn last_volume(log: &str) -> Option<&str> {
    let (_, volume) = log
        .lines()
        .rev()
        .find_map(|line| line.split_once("volume changed volume="))?;
    volume.split_whitespace().next()
}

/// Waits up to `limit` until `done` answers and says how long it took; the panic names `what` and shows the sounds and
/// the log of the service.
#[cfg(target_os = "macos")]
fn wait_for_sound(
    service: &TestService,
    what: &str,
    limit: std::time::Duration,
    mut done: impl FnMut() -> bool,
) -> std::time::Duration {
    let started = std::time::Instant::now();
    while !done() {
        if started.elapsed() >= limit {
            say_sounds(service.pid());
            panic!("{what} not within {limit:?}: {}", service_log(service));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    started.elapsed()
}

/// Sucrose's own sound never silences the wallpaper, whichever engine plays it, and another program's does (06-CONTEXT
/// D-09). With VolumeSilent on and a sensitivity of 1, a theme with sound plays on CEF, WKWebView, mpv, libVLC and the
/// built-in player, one after the other (the first three with `SUCROSE_ENGINE_TESTS=short`). For each the wallpaper's
/// own output runs and five scans pass without a mute; `afplay`, started by this test and no child of the service,
/// mutes it within 5 s of its first sound, and its end gives the volume back within 5 s. mpv's renderer also says that it
/// went to volume 0 and back. It plays quiet tones, so it runs on purpose.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "plays quiet tones from scratch data folders; rust.yml runs it on the macOS legs"]
#[allow(clippy::print_stderr)]
fn own_sound_never_silences_the_wallpaper_and_another_program_does() {
    use std::time::{Duration, Instant};

    use common::{h264_video_file, macos::Tone, write_tone_wav, write_video_theme};
    use sucrose_platform::audio::ALERT_SOUNDS;

    const NAME: &str = "own_sound_never_silences_the_wallpaper_and_another_program_does";
    // The name in the line, the settings key and engine, the engine of the renderer's log.
    const ENGINES: [(&str, &str, &str, &str); 5] = [
        ("cef", "Web", "CefSharpLive", "Cef"),
        ("webkit", "Web", "WebViewLive", "WebKit"),
        ("mpv", "Video", "MpvPlayerLive", "Mpv"),
        ("libvlc", "Video", "VlcPlayerLive", "Vlc"),
        ("avfoundation", "Video", "NebulaLive", "AVFoundation"),
    ];
    let short = std::env::var("SUCROSE_ENGINE_TESTS").is_ok_and(|value| value == "short");
    let engines = &ENGINES[..if short { 3 } else { ENGINES.len() }];
    if !service_runs(NAME) || !needs(NAME, Need::Cef) || !needs(NAME, Need::Libmpv) {
        return;
    }
    if !short && !needs(NAME, Need::Vlc) {
        return;
    }
    let video = h264_video_file().expect("SUCROSE_TEST_H264_VIDEO names the H.264 tone video of MakeVideo.swift");

    for &(engine, kind, setting, log_name) in engines {
        // Nothing has sound before the service starts: what the service before this one played has ended (a killed
        // service's renderer takes a moment to follow), and the image plays nothing of its own. A read that fails says
        // nothing, so it is asked again.
        let quiet = Instant::now() + Duration::from_secs(15);
        while !sucrose_platform::sounds().is_ok_and(|sounds| {
            sounds
                .iter()
                .all(|sound| !sound.running || sound.bundle == ALERT_SOUNDS)
        }) {
            if Instant::now() >= quiet {
                say_sounds(std::process::id());
                panic!("{NAME}: something has sound before the {engine} wallpaper starts, or nothing tells");
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        // No performance rule acts: a pause on a loaded image would end the wallpaper's sound.
        let settings = json!({
            "Engine": {
                kind: setting, "WallpaperLoop": true, "WallpaperVolume": 100, "VolumeSilent": true,
                "VolumeSilentSensitivity": 1
            },
            "Backgroundog": common::rules_resume_except(&[]),
        });
        let scratch = format!("own-sound-{engine}");
        let (_draws, service) = if engine == "libvlc" {
            let (draws, service) = start_for_libvlc(&scratch, &settings);
            (Some(draws), service)
        } else {
            (None, TestService::start(&scratch, &settings))
        };
        let theme = if kind == "Web" {
            copy_web_fixture(&service, "tone-props");
            "tone-props"
        } else {
            write_video_theme(&service, "tone-h264", &video);
            "tone-h264"
        };
        let (mut portal, _) = PortalClient::hello(&service, None);
        wait_for_engines(&portal);
        assert_eq!(use_theme(&mut portal, theme), UseOutcome::Applied, "{engine}");
        for log in wait_for_engine_starts_on_every_slot(&service, 1).values() {
            let line = starts(log)[0];
            assert!(
                line.contains(&format!("engine=\"{log_name}\"")),
                "{engine} plays: {line}"
            );
        }

        // Without sound of its own, a rule that stays quiet would prove nothing. A web engine's first start on a slow
        // image takes long.
        let pid = service.pid();
        let own_after = wait_for_sound(&service, "the wallpaper's own sound", Duration::from_secs(30), || {
            own_running(pid) > 0
        });
        let heard_from = service_log(&service).len();
        // Five scans: one second between two of them, and up to 0.4 s for the reading itself on the Intel images.
        std::thread::sleep(Duration::from_secs(8));
        // The output can close for a moment where the clip starts again.
        let mut own = 0;
        wait_for_sound(
            &service,
            "the wallpaper's own sound after the scans",
            Duration::from_secs(5),
            || {
                own = own_running(pid);
                own > 0
            },
        );
        eprintln!(
            "macos audio: {engine} own sound after {} ms, {own} own processes with output after five scans",
            own_after.as_millis()
        );
        let log = service_log(&service);
        // A slow reading while the service started says nothing about these scans. One that never works again is found
        // below: afplay is not heard then.
        const UNREAD: &str = "the audio sessions cannot be read";
        let scans = log.get(heard_from..).unwrap_or(&log);
        if log.contains("sound rules muted=true") || scans.contains(UNREAD) {
            say_sounds(pid);
            panic!("{NAME}: {engine}: the wallpaper's own sound silenced it or could not be told: {log}");
        }
        if log.contains(UNREAD) {
            eprintln!("macos audio: {engine} a reading failed before the wallpaper had sound");
        }

        let tone = service.dir.join("other.wav");
        write_tone_wav(&tone, 60);
        let other = Tone::heard(&tone);
        // The 5 s are the rule's: a player's own start can take seconds on an image that draws in software.
        let player = other.pid();
        let sounds_after = wait_for_sound(&service, "the output of afplay", Duration::from_secs(20), || {
            sucrose_platform::sounds()
                .is_ok_and(|sounds| sounds.iter().any(|sound| sound.process == player && sound.running))
        });
        let muted_after = wait_for_sound(&service, "the mute for another program", Duration::from_secs(5), || {
            service_log(&service).contains("sound rules muted=true reason=silent")
        });
        // The line above is what the service decided; mpv's renderer says that it followed. The audio controller of the
        // other engines writes no such line on a Mac: the volume tests read their peaks.
        let renderers_at = |volume: &str| {
            let logs = renderer_logs_by_slot(&service);
            !logs.is_empty() && logs.values().all(|log| last_volume(log) == Some(volume))
        };
        if engine == "mpv" {
            wait_for_sound(&service, "volume 0 in mpv's renderer", Duration::from_secs(20), || {
                renderers_at("0")
            });
        }
        drop(other);
        let back_after = wait_for_sound(&service, "the volume after its end", Duration::from_secs(5), || {
            service_log(&service).contains("sound rules muted=false")
        });
        if engine == "mpv" {
            wait_for_sound(
                &service,
                "volume 100 in mpv's renderer",
                Duration::from_secs(20),
                || renderers_at("100"),
            );
        }
        eprintln!(
            "macos audio: {engine} afplay heard after {} ms, muted after {} ms, back after {} ms",
            sounds_after.as_millis(),
            muted_after.as_millis(),
            back_after.as_millis()
        );
        eprintln!("macos audio: silent rule {engine} own=quiet other=muted back=yes");
        drop(portal);
    }
}

/// A Bun script that evaluates one expression in the generated page behind a developer port (CDP `Runtime.evaluate`,
/// awaiting a promise) and prints the string the expression returns, or `null`. The test writes it into the scratch
/// folder with the expression filled in; it is never kept in the repository.
#[cfg(not(target_os = "macos"))]
const PAGE_PROBE: &str = r#"const port = Number(Bun.argv[2]);
const expression = __EXPRESSION__;
const targets: any[] = await (await fetch("http://127.0.0.1:" + port + "/json")).json();
const page = targets.find((t) => t.type === "page" && String(t.url).startsWith("https://sucrose.wallpaper.engine/"));
if (!page) {
  console.log("null");
  process.exit(0);
}
const socket = new WebSocket(page.webSocketDebuggerUrl);
socket.onopen = () =>
  socket.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, returnByValue: true, awaitPromise: true } }));
socket.onmessage = (event) => {
  const message = JSON.parse(String(event.data));
  if (message.id === 1) {
    console.log(message.result?.result?.value ?? "null");
    process.exit(0);
  }
};
setTimeout(() => {
  console.log("null");
  process.exit(0);
}, 8000);
"#;

/// What the `<video>` of a generated Video page holds, as a JSON text: whether it loops, is paused or has ended, where it
/// is and how long the clip is.
const VIDEO_STATE: &str = "JSON.stringify((function(){var v=document.getElementById('video');\
return v?{loop:v.loop,paused:v.paused,ended:v.ended,time:v.currentTime,duration:v.duration}:null;})())";

/// A plain `play()` on the `<video>` of a generated Video page and where it is half a second later, as a JSON text; the
/// failure message of a test that expected the page to play on its own uses it to tell a refused play from one never made.
const PLAIN_PLAY: &str = "(async function(){var v=document.getElementById('video');var from=v.currentTime;\
try{await v.play();}catch(e){return JSON.stringify({refused:String(e)});}\
await new Promise(function(r){setTimeout(r,500);});\
return JSON.stringify({from:from,paused:v.paused,time:v.currentTime});})()";

/// Loop Mode turned off and on again while the clip plays mid-way, through the page's own function, and where the clip was
/// before and after, as a JSON text. Both calls run in one task, so the group sync (D-043) cannot move the clip in between.
const LOOP_WHILE_PLAYING: &str = "(async function(){var v=document.getElementById('video');\
for(var i=0;i<60&&!(v.currentTime>0.5&&v.currentTime<v.duration-0.5);i++){await new Promise(function(r){setTimeout(r,50);});}\
var before=v.currentTime;SucroseLoopMode(false);SucroseLoopMode(true);\
return JSON.stringify({before:before,after:v.currentTime,paused:v.paused,loop:v.loop});})()";

/// The clip sent to its end with the loop off, the engine's Light pause script, Loop Mode turned on, half a second, then the
/// engine's resume script, as one expression whose JSON text says whether the clip had ended, stayed paused during the
/// pause and played after the resume.
fn loop_on_during_a_light_pause() -> String {
    [
        "(async function(){var v=document.getElementById('video');",
        "var wait=function(ms){return new Promise(function(r){setTimeout(r,ms);});};",
        "SucroseLoopMode(false);v.currentTime=v.duration;",
        "for(var i=0;i<40&&!v.ended;i++){await wait(50);}",
        "var ended=v.ended;",
        sucrose_engine_web::js::pause_script(true),
        "SucroseLoopMode(true);await wait(500);",
        "var held={ended:ended,paused:v.paused,time:v.currentTime};",
        sucrose_engine_web::js::pause_script(false),
        "await wait(500);",
        "return JSON.stringify({held:held,resumed:{paused:v.paused,loop:v.loop}});})()",
    ]
    .concat()
}

/// The value `expression` gives in the page behind the developer port `port`, parsed from the JSON text it returns;
/// `None` when Bun cannot run or nothing answers yet. The macOS runners have no Bun: there the tests' own client of the
/// developer port asks.
#[cfg(target_os = "macos")]
fn evaluate_in_page(_service: &TestService, port: u16, expression: &str) -> Option<Value> {
    match common::macos::page_value_without_gesture(port, expression) {
        Ok(Value::String(json)) => serde_json::from_str(&json).ok(),
        _ => None,
    }
}

/// The value `expression` gives in the page behind the developer port `port`, parsed from the JSON text it returns;
/// `None` when Bun cannot run or nothing answers yet.
#[cfg(not(target_os = "macos"))]
fn evaluate_in_page(service: &TestService, port: u16, expression: &str) -> Option<Value> {
    let script = service.dir.join("page-probe.ts");
    let literal = serde_json::to_string(expression).expect("a string encodes");
    std::fs::write(&script, PAGE_PROBE.replace("__EXPRESSION__", &literal)).expect("the probe script can be written");
    let output = std::process::Command::new("bun")
        .arg(&script)
        .arg(port.to_string())
        .current_dir(&service.dir)
        .output()
        .ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

/// Waits up to `seconds` until the video of the page behind every port in `ports` passes `done` and returns their
/// states; the states last seen when the time is up.
fn wait_for_videos(
    service: &TestService,
    ports: &[u16],
    seconds: u64,
    done: impl Fn(&Value) -> bool,
) -> Result<BTreeMap<u16, Value>, BTreeMap<u16, Value>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let mut seen: BTreeMap<u16, Value> = BTreeMap::new();
    loop {
        for &port in ports {
            if seen.get(&port).is_some_and(&done) {
                continue;
            }
            if let Some(state) = evaluate_in_page(service, port, VIDEO_STATE) {
                seen.insert(port, state);
            }
        }
        if seen.len() == ports.len() && seen.values().all(&done) {
            return Ok(seen);
        }
        if std::time::Instant::now() >= deadline {
            return Err(seen);
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// A short clip the Chromium engines play (VP9, AV1 or H.264 in MP4 or WebM): `SUCROSE_TEST_WEB_VIDEO` when set, else
/// `target/web-loop-video/clip.mp4` (for example
/// `ffmpeg -f lavfi -i testsrc=size=640x360:rate=30 -t 3 -c:v libvpx-vp9 -pix_fmt yuv420p clip.mp4`). The `tone-video`
/// fixture is an AVI, which Chromium does not play. On macOS it is the WebM of 3 s that CEF records for the engine tests
/// (`webm_fixture`, its length written into it), because the official build there has no H.264.
fn web_video_file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_WEB_VIDEO").map(PathBuf::from) {
        return Some(path).filter(|path| path.is_file());
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if cfg!(target_os = "macos") {
        let file = root.join("../../target/macos-video/vp9.webm");
        assert!(
            file.is_file(),
            "no WebM at {}: the step \"macOS engine tests (Round C)\" records it",
            file.display()
        );
        return Some(file);
    }
    let file = root
        .ancestors()
        .nth(2)?
        .join("target")
        .join("web-loop-video")
        .join("clip.mp4");
    file.is_file().then_some(file)
}

/// Loop Mode turned on after a Web Video ended plays it again (PLAY-06 parity with the legacy SetLoop, debug
/// web-video-loop-on-after-end): a Video theme on `engine_name` with WallpaperLoop off plays its clip once and every
/// page reports `ended`; after WallpaperLoop on, every page loops, is not paused and is back before the end of the clip.
/// Then, on the same pages, a loop change while the clip plays leaves it where it is, and a loop turned on after the end
/// during the engine's Light pause keeps the clip paused until the resume plays it. The pages are read through the
/// developer port of every renderer (`port` plus its slot). It plays a real wallpaper on
/// the desktop and needs Bun and a short clip, so it runs on purpose and skips where the engine, Bun or the clip is
/// missing.
#[allow(clippy::print_stderr)]
fn a_loop_turned_on_after_the_end_plays_the_web_video_again(
    test: &str,
    scratch: &str,
    engine_setting: &str,
    engine_name: &str,
    port: u16,
) {
    if !service_runs(test) || !needs(test, web_engine_need(engine_name)) {
        return;
    }
    if !cfg!(target_os = "macos") && std::process::Command::new("bun").arg("--version").output().is_err() {
        skipped(test, "Bun is not on the PATH");
        return;
    }
    let Some(video) = web_video_file() else {
        skipped(
            test,
            "no clip: set SUCROSE_TEST_WEB_VIDEO or write target/web-loop-video/clip.mp4 (see web_video_file)",
        );
        return;
    };
    let service = TestService::start_logging(
        scratch,
        &json!({
            "Engine": { "Video": engine_setting, "DeveloperPort": port, "WallpaperLoop": false },
            "Backgroundog": rules_resume_except(&[]),
        }),
        "info,sucrose_engine_cef=debug,sucrose_engine_webview2=debug",
    );
    // Under its own name on macOS: the clip there is a WebM.
    #[cfg(target_os = "macos")]
    common::macos::write_needle_video_theme(&service.dir.join("Library"), "web-video-loop", &video);
    #[cfg(not(target_os = "macos"))]
    write_video_theme(&service, "web-video-loop", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Video) || (engine_name == "WebView2" && !webview2_is_ready(&report)) {
        skipped(test, "the engine is not installed here");
        return;
    }
    assert_eq!(use_theme(&mut portal, "web-video-loop"), UseOutcome::Applied);
    let started = wait_for_engine_starts_on_every_slot(&service, 1);
    for (slot, log) in &started {
        eprintln!("{test}: slot {slot}: {}", starts(log)[0]);
    }
    if started
        .values()
        .filter_map(|log| starts(log).first().copied())
        .any(|line| !line.contains(&format!("engine=\"{engine_name}")))
    {
        skipped(test, "another engine played the wallpaper here");
        return;
    }
    let ports: Vec<u16> = (0..monitor_slots())
        .map(|offset| port + u16::try_from(offset).expect("a few slots"))
        .collect();

    // Loop Mode off: every page plays the clip once and stops on its last frame.
    let ended = wait_for_videos(&service, &ports, 60, |state| {
        state["loop"] == false && state["ended"] == true
    })
    .unwrap_or_else(|seen| {
        panic!(
            "every page had to end its clip with the loop off, seen {seen:?}: {}",
            renderer_logs(&service)
        )
    });
    for (port, state) in &ended {
        eprintln!("{test}: developer port {port}, loop off: {state}");
    }

    portal.request(&PortalRequest::Change(SettingChange::WallpaperLoop(true)));
    wait_for_renderer_log(&service, "loop changed looping=true", 10);

    // Loop Mode on: every page plays the clip again from its start and keeps looping.
    let playing = |state: &Value| {
        state["loop"] == true
            && state["paused"] == false
            && state["time"]
                .as_f64()
                .zip(state["duration"].as_f64())
                .is_some_and(|(time, duration)| time < duration - 0.1)
    };
    match wait_for_videos(&service, &ports, os_secs(10, 20), playing) {
        Ok(again) => {
            for (port, state) in &again {
                eprintln!("{test}: developer port {port}, loop on: {state}");
            }
        }
        Err(seen) => {
            let plain: BTreeMap<u16, Option<Value>> = ports
                .iter()
                .map(|&port| (port, evaluate_in_page(&service, port, PLAIN_PLAY)))
                .collect();
            panic!(
                "every page had to play its clip again after Loop Mode was turned on, seen {seen:?}; a plain play() \
                 through the developer port then gave {plain:?}: {}",
                renderer_logs(&service)
            );
        }
    }

    // The neighbours on the same pages: Loop Mode off and on again while the clip plays does not send it back to its
    // start, and Loop Mode turned on after the end during a Light pause leaves the clip paused until the resume.
    for &port in &ports {
        let mid = evaluate_in_page(&service, port, LOOP_WHILE_PLAYING).expect("the page answers");
        eprintln!("{test}: developer port {port}, loop off and on while playing: {mid}");
        let before = mid["before"].as_f64().unwrap_or(0.0);
        let after = mid["after"].as_f64().unwrap_or(0.0);
        assert!(
            before > 0.5 && after >= before - 0.05 && mid["paused"] == false && mid["loop"] == true,
            "a loop change while the clip plays must not restart it on port {port}: {mid}"
        );

        let paused = evaluate_in_page(&service, port, &loop_on_during_a_light_pause()).expect("the page answers");
        eprintln!("{test}: developer port {port}, loop on after the end during a Light pause: {paused}");
        assert_eq!(
            paused["held"]["ended"], true,
            "the clip reached its end before the pause on port {port}: {paused}"
        );
        assert_eq!(
            paused["held"]["paused"], true,
            "a Light pause keeps the ended clip paused on port {port}: {paused}"
        );
        assert_eq!(
            paused["resumed"]["paused"], false,
            "the resume plays the clip on port {port}: {paused}"
        );
        assert_eq!(
            paused["resumed"]["loop"], true,
            "the loop stays on on port {port}: {paused}"
        );
    }
}

/// Loop Mode turned on after the end plays a Video theme again on CEF.
#[test]
#[ignore = "plays a video on CEF from a scratch data folder; debug web-video-loop-on-after-end runs it"]
fn a_loop_turned_on_after_the_end_plays_the_web_video_again_on_cef() {
    a_loop_turned_on_after_the_end_plays_the_web_video_again(
        "a_loop_turned_on_after_the_end_plays_the_web_video_again_on_cef",
        "web-video-loop-cef",
        "CefSharpLive",
        "Cef",
        9360,
    );
}

/// Loop Mode turned on after the end plays a Video theme again on WebView2. WKWebView has no developer port (06-CONTEXT
/// D-22), so on macOS the clip is the steps once and the screen says what the page does.
#[test]
#[ignore = "plays a video on WebView2 from a scratch data folder; debug web-video-loop-on-after-end runs it"]
fn a_loop_turned_on_after_the_end_plays_the_web_video_again_on_webview2() {
    const NAME: &str = "a_loop_turned_on_after_the_end_plays_the_web_video_again_on_webview2";
    #[cfg(target_os = "macos")]
    a_loop_turned_on_after_the_end_on_wkwebview(NAME);
    #[cfg(not(target_os = "macos"))]
    a_loop_turned_on_after_the_end_plays_the_web_video_again(
        NAME,
        "web-video-loop-webview2",
        "WebViewLive",
        "WebView2",
        9370,
    );
}

/// The loop test on WKWebView, read from captures of the screen with `steps-once.mp4`: with Loop Mode off the last step
/// stands still; after Loop Mode on new steps follow; Loop Mode off and on in the middle of a pass goes on with the next
/// step and not with the first; and Loop Mode turned on after the end during a Light pause keeps the last step until the
/// resume.
#[cfg(target_os = "macos")]
#[allow(clippy::print_stderr)]
fn a_loop_turned_on_after_the_end_on_wkwebview(test: &str) {
    use std::time::{Duration, Instant};

    use common::{
        macos::{
            Fixture, STEPS, evidence_dir, main_display, screenshot_problem, sees_steps, step_now, step_seen,
            steps_once_video, wait_seen,
        },
        readings::LOOKS_APART,
    };

    // The step in the middle of a pass at which the loop is turned off and on: a clip that started again shows one of the
    // first three steps for the next 3 s, one that went on none of them for as long.
    const MIDDLE: usize = 4;
    const QUICK: Duration = Duration::from_secs(3);

    if !service_runs(test) || !needs(test, Need::OsWebView) {
        return;
    }
    let video = steps_once_video();
    let mut fixture = Fixture::start();
    let display = main_display(&mut fixture);
    let service = TestService::start_logging(
        "web-video-loop-webkit",
        &json!({
            "Engine": { "Video": "WebViewLive", "WallpaperLoop": false },
            "Backgroundog": rules_resume_except(&[("LockPerformance", json!("Pause"))]),
        }),
        "info",
    );
    write_video_theme(&service, "web-video-loop", &video);
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    assert!(report.playable.contains(&WallpaperType::Video), "{report:?}");
    assert_eq!(use_theme(&mut portal, "web-video-loop"), UseOutcome::Applied);
    for (slot, log) in &wait_for_engine_starts_on_every_slot(&service, 1) {
        let line = starts(log)[0];
        eprintln!("{test}: slot {slot}: {line}");
        assert!(
            line.contains("engine=\"WebKit\""),
            "WKWebView plays on slot {slot}: {log}"
        );
    }

    let picture = evidence_dir()
        .unwrap_or_else(|| service.dir.join("shots"))
        .join("wkwebview-loop.png");
    let last = STEPS.len() - 1;
    let lines = |needle: &str| renderer_logs(&service).matches(needle).count();
    // Waits for one more line with `needle` than the `before` there were.
    let wait_for_line = |needle: &str, before: usize| {
        wait_seen(&format!("another line {needle:?} of the renderer"), 30, || {
            (lines(needle) > before)
                .then_some(())
                .ok_or_else(|| renderer_logs(&service))
        })
        .unwrap_or_else(|problem| panic!("{problem}"));
    };
    // Waits until the screen shows `wanted`; the moment before the capture that showed it.
    let wait_for_step = |wanted: usize| {
        wait_seen(&format!("step {wanted} on the screen"), 60, || {
            let taken = Instant::now();
            if let Some(problem) = screenshot_problem("macos engines", 1, &picture) {
                return Err(problem);
            }
            match step_seen(&picture, &display) {
                Some(step) if step == wanted => Ok(taken),
                other => Err(format!("step {other:?}")),
            }
        })
        .unwrap_or_else(|problem| panic!("{problem}"))
    };
    // A step is 1 s long, so a picture that shows the last one twice more, 1.5 s apart, has stopped there.
    let ends_on_the_last_step = |what: &str| {
        wait_for_step(last);
        for look in 1..=2 {
            std::thread::sleep(LOOKS_APART);
            let step = step_now(&display, &picture, what);
            assert_eq!(step, last, "{what}: look {look} after the end shows another step");
        }
    };
    let loop_mode = |portal: &mut PortalClient, looping: bool| {
        let needle = format!("loop changed looping={looping}");
        let before = lines(&needle);
        portal.request(&PortalRequest::Change(SettingChange::WallpaperLoop(looping)));
        wait_for_line(&needle, before);
    };

    ends_on_the_last_step("Loop Mode off");

    loop_mode(&mut portal, true);
    sees_steps(&display, 3, 15, &picture);

    let mut slow = 0;
    loop {
        let seen = wait_for_step(MIDDLE);
        loop_mode(&mut portal, false);
        loop_mode(&mut portal, true);
        if let Some(problem) = screenshot_problem("macos engines", 1, &picture) {
            panic!("{problem}");
        }
        let took = seen.elapsed();
        let step = step_seen(&picture, &display).expect("a step on the screen");
        if took < QUICK {
            assert!(
                step >= MIDDLE,
                "a loop change while the clip plays started it again: step {step} after {took:?}"
            );
            break;
        }
        // Too long after the middle step to tell a pass that went on from one that reached its end.
        slow += 1;
        eprintln!("{test}: step {step} came {took:?} after step {MIDDLE}, once more");
        assert!(slow < 5, "no capture within {QUICK:?} of step {MIDDLE} in {slow} tries");
    }

    loop_mode(&mut portal, false);
    ends_on_the_last_step("Loop Mode off again");
    let paused = "pause changed paused=true";
    let before = lines(paused);
    fixture.expect("post lock", "posted ");
    wait_for_line(paused, before);
    loop_mode(&mut portal, true);
    std::thread::sleep(Duration::from_secs(2));
    keeps_the_step(&display, &picture, last);
    let resumed = "pause changed paused=false";
    let before = lines(resumed);
    fixture.expect("post unlock", "posted ");
    wait_for_line(resumed, before);
    sees_steps(&display, 3, 15, &picture);
    eprintln!("{test}: the loop followed every change");
}

/// Fails unless the screen shows `step` now and 1.5 s later.
#[cfg(target_os = "macos")]
fn keeps_the_step(display: &common::macos::FixtureDisplay, picture: &std::path::Path, step: usize) {
    for wait in [std::time::Duration::ZERO, common::readings::LOOKS_APART] {
        std::thread::sleep(wait);
        let seen = common::macos::step_now(display, picture, "a Light pause");
        assert_eq!(seen, step, "Loop Mode turned on during a Light pause moved the picture");
    }
}

/// A level a killed web renderer left does not lower the next start (PLAY-02, debug first-start-volume-quieter): Windows
/// keeps one audio session level per executable, and a killed service ends its renderers and their CEF processes (the job)
/// before they give their sessions full volume back. A first run plays the `tone` fixture on CEF at a WallpaperVolume of 60
/// (`audio level applied sessions=1 level=0.60`) and is killed; the next run plays `tone-video` on mpv at 100, a third
/// `tone` on CEF at 60 again and a last one `tone` on CEF at 100, and both runs at 100 log `audio level applied sessions=1
/// level=1.00` for their master, so the level the first run left does not play. The last run leaves full volume. It plays
/// quiet tones on the desktop, so it runs on purpose and skips where CEF, libmpv or the tone video are missing.
#[test]
#[ignore = "plays quiet tones on CEF and mpv from scratch data folders; debug first-start-volume-quieter runs it"]
fn a_level_left_by_a_killed_web_renderer_does_not_lower_the_next_start() {
    const NAME: &str = "a_level_left_by_a_killed_web_renderer_does_not_lower_the_next_start";
    if !service_runs(NAME) || !needs(NAME, Need::Windows("Windows remembers a session's level per program")) {
        return;
    }
    // Plays `tone` on CEF at `volume` until a renderer logs `needle`, then kills the service; `false` when CEF cannot play.
    let cef_tone = |scratch: &str, volume: u8, needle: &str| -> bool {
        let service = TestService::start(
            scratch,
            &json!({ "Engine": { "Web": "CefSharpLive", "WallpaperVolume": volume } }),
        );
        copy_web_fixture(&service, "tone");
        let (mut portal, _) = PortalClient::hello(&service, None);
        if !wait_for_engines(&portal).playable.contains(&WallpaperType::Web) {
            skipped(NAME, "CEF is not installed next to the executable");
            return false;
        }
        assert_eq!(use_theme(&mut portal, "tone"), UseOutcome::Applied);
        if wait_for_engine_starts_on_every_slot(&service, 1)
            .values()
            .filter_map(|log| starts(log).first().copied())
            .any(|line| !line.contains("engine=\"Cef"))
        {
            skipped(NAME, "another engine than CEF played the wallpaper here");
            return false;
        }
        wait_for_renderer_log(&service, needle, 30);
        // Dropping the service kills it, and its job ends the renderers with it: nothing gives their level back.
        true
    };
    if !cef_tone("killed-level-cef-60", 60, "audio level applied sessions=1 level=0.60") {
        return;
    }
    match tone_video_file() {
        Some(video) => {
            let service = TestService::start(
                "killed-level-mpv",
                &json!({ "Engine": { "Video": "MpvPlayerLive", "WallpaperLoop": true, "WallpaperVolume": 100 } }),
            );
            write_video_theme(&service, "tone-video", &video);
            let (mut portal, _) = PortalClient::hello(&service, None);
            let report = wait_for_engines(&portal);
            if report.engines.iter().any(|engine| {
                engine.engine == EngineType::MpvPlayerLive && matches!(engine.state, EngineState::Ready { .. })
            }) {
                assert_eq!(use_theme(&mut portal, "tone-video"), UseOutcome::Applied);
                // mpv applies the volume in its player; its own session gets full volume, not the level CEF left.
                wait_for_renderer_log(&service, "audio level applied sessions=1 level=1.00", 20);
            } else {
                skipped(
                    NAME,
                    "libmpv is not installed next to the executable, mpv is not checked",
                );
            }
        }
        None => skipped(
            NAME,
            "no tone video (cargo xtask synth-library --out target/tone-video --media-fixtures), mpv is not checked",
        ),
    }
    if !cef_tone(
        "killed-level-cef-60-again",
        60,
        "audio level applied sessions=1 level=0.60",
    ) {
        return;
    }
    cef_tone("killed-level-cef-100", 100, "audio level applied sessions=1 level=1.00");
}

/// Sends `request` and returns the System answer the service sends, skipping the other events.
fn system_answer(portal: &mut PortalClient, request: &PortalRequest) -> SystemResultView {
    portal.request(request);
    let what = format!("System answer to {}", request.kind());
    portal.wait_for(&what, ANSWER_TIMEOUT, |event| match event {
        PortalEvent::System(result) => Some(result),
        _ => None,
    })
}

#[test]
fn system_log_bundle_reaches_the_chosen_path() {
    const NAME: &str = "system_log_bundle_reaches_the_chosen_path";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(NAME, &json!({}));
    // The settings file the person marked objectionable never goes into the bundle.
    std::fs::write(service.dir.join("Setting").join("Objectionable.json"), b"{}").expect("the scratch file is written");
    // The Service log of today holds the line the first log message wrote.
    common::wait_for_service_log(&service, "the service is starting", 10);
    let (mut portal, _welcome) = PortalClient::hello(&service, None);
    let dest = service.dir.join("chosen.zip");

    let answer = system_answer(
        &mut portal,
        &PortalRequest::CreateLogBundle {
            path: dest.to_string_lossy().into_owned(),
        },
    );

    let SystemOutcomeView::Done { bytes, path } = answer.outcome else {
        panic!("the bundle did not complete: {answer:?}");
    };
    assert_eq!(answer.action, SystemActionView::LogBundle);
    assert_eq!(path.as_deref(), Some(dest.to_string_lossy().as_ref()));
    assert_eq!(
        bytes,
        std::fs::metadata(&dest).expect("the zip is at the chosen path").len()
    );
    let archive = zip::ZipArchive::new(std::fs::File::open(&dest).expect("the zip opens")).expect("a zip");
    let names: Vec<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .map(|name| name.into_owned())
        .collect();
    assert!(
        names
            .iter()
            .any(|name| name.starts_with("Log/Service.") && name.ends_with(".log")),
        "the Service log is in the bundle: {names:?}"
    );
    assert!(names.iter().any(|name| name == "Setting/Sucrose.json"), "{names:?}");
    assert!(
        names
            .iter()
            .all(|name| !name.to_ascii_lowercase().contains("objectionable")),
        "Objectionable.json stays out: {names:?}"
    );
    assert!(!service.dir.join("chosen.zip.tmp").exists());
    common::wait_for_service_log(&service, "log bundle written", 10);
}

#[test]
fn system_log_bundle_refuses_a_relative_destination_and_writes_nothing() {
    const NAME: &str = "system_log_bundle_refuses_a_relative_destination_and_writes_nothing";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(NAME, &json!({}));
    let (mut portal, _welcome) = PortalClient::hello(&service, None);

    let answer = system_answer(
        &mut portal,
        &PortalRequest::CreateLogBundle {
            path: "relative.zip".to_owned(),
        },
    );

    assert_eq!(
        answer,
        SystemResultView {
            action: SystemActionView::LogBundle,
            outcome: SystemOutcomeView::Failed(SystemFailureView::Other),
        }
    );
}

#[test]
fn system_clear_logs_keeps_the_log_of_the_running_service() {
    const NAME: &str = "system_clear_logs_keeps_the_log_of_the_running_service";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(NAME, &json!({}));
    common::wait_for_service_log(&service, "the service is starting", 10);
    let old = service.dir.join("Log").join("Service.2020-01-01.log");
    std::fs::write(&old, b"an old log line\n").expect("the old log is written");
    let (mut portal, _welcome) = PortalClient::hello(&service, None);

    let answer = system_answer(&mut portal, &PortalRequest::ClearLogs);

    assert_eq!(
        answer,
        SystemResultView {
            action: SystemActionView::ClearLogs,
            outcome: SystemOutcomeView::Done { bytes: 16, path: None },
        }
    );
    assert!(!old.exists(), "the old log is gone");
    assert!(
        service_log_files(&service)
            .iter()
            .any(|name| name.starts_with("Service.") && name != "Service.2020-01-01.log"),
        "the log of the running service stays"
    );
}

/// Sends GetSystemSizes and returns the sizes the service answers with, skipping the other events.
fn sizes_answer(portal: &mut PortalClient) -> SystemSizesView {
    portal.request(&PortalRequest::GetSystemSizes);
    portal.wait_for("SystemSizes answer", ANSWER_TIMEOUT, |event| match event {
        PortalEvent::SystemSizes(view) => Some(view),
        _ => None,
    })
}

/// Writes `bytes` bytes into `path`, the folders above it made.
fn put_bytes(path: &std::path::Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
    std::fs::write(path, vec![b'x'; bytes]).expect("a file");
}

#[test]
fn system_clear_store_and_sizes_round_trip() {
    const NAME: &str = "system_clear_store_and_sizes_round_trip";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(NAME, &json!({}));
    common::wait_for_service_log(&service, "the service is starting", 10);
    put_bytes(&service.dir.join("Cache").join("Store").join("Store.json"), 120);
    put_bytes(
        &service
            .dir
            .join("Cache")
            .join("Store")
            .join("Anime")
            .join("key")
            .join("Preview.gif"),
        80,
    );
    put_bytes(&service.dir.join("Cache").join("keep.bin"), 10);
    let (mut portal, _welcome) = PortalClient::hello(&service, None);

    let before = sizes_answer(&mut portal);

    assert_eq!(before.store_bytes, 200);
    assert!(
        before.cache_bytes >= 210,
        "the store cache is part of the cache: {before:?}"
    );
    assert!(before.log_bytes > 0, "the service's own log: {before:?}");
    assert_eq!(
        before.log_clearable_bytes, 0,
        "the log of the running service is not clearable"
    );
    assert_eq!(before.library_themes, 0);
    assert_eq!(before.library_bytes, 0);

    let answer = system_answer(&mut portal, &PortalRequest::ClearStore);
    assert_eq!(
        answer,
        SystemResultView {
            action: SystemActionView::ClearStore,
            outcome: SystemOutcomeView::Done { bytes: 200, path: None },
        }
    );
    assert!(
        service.dir.join("Cache").join("keep.bin").is_file(),
        "the rest of the cache stays"
    );
    let after = sizes_answer(&mut portal);
    assert_eq!(after.store_bytes, 0);
    assert!(after.cache_bytes >= 10);

    // A second clear frees nothing and still answers Done.
    let again = system_answer(&mut portal, &PortalRequest::ClearStore);
    assert_eq!(again.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    common::wait_for_service_log(&service, "store cache cleared", 10);
}

#[test]
fn system_clear_cache_empties_the_cache_and_keeps_web_data_and_properties() {
    const NAME: &str = "system_clear_cache_empties_the_cache_and_keeps_web_data_and_properties";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(NAME, &json!({}));
    common::wait_for_service_log(&service, "the service is starting", 10);
    let cache = service.dir.join("Cache");
    put_bytes(&cache.join("Content").join("page.html"), 100);
    put_bytes(&cache.join("y.bin"), 5);
    put_bytes(&service.dir.join("Web").join("Cef").join("state.db"), 7);
    put_bytes(&service.dir.join("Properties").join("ThemeA"), 3);
    let (mut portal, _welcome) = PortalClient::hello(&service, None);

    let answer = system_answer(&mut portal, &PortalRequest::ClearCache);

    assert_eq!(answer.action, SystemActionView::ClearCache);
    let SystemOutcomeView::Done { bytes, path } = answer.outcome else {
        panic!("the clear did not complete: {answer:?}");
    };
    assert!(bytes >= 105, "at least the two files written: {bytes}");
    assert_eq!(path, None);
    assert!(cache.is_dir(), "the Cache folder itself stays");
    assert!(!cache.join("Content").exists() && !cache.join("y.bin").exists());
    assert!(
        service.dir.join("Web").join("Cef").join("state.db").is_file(),
        "the web data stays"
    );
    assert!(
        service.dir.join("Properties").join("ThemeA").is_file(),
        "the working copies stay"
    );

    // A second clear (the move state of the first one is gone) frees nothing the first one left.
    let again = system_answer(&mut portal, &PortalRequest::ClearCache);
    assert!(
        matches!(again.outcome, SystemOutcomeView::Done { .. }),
        "the second clear is not Busy: {again:?}"
    );
    common::wait_for_service_log(&service, "cache cleared", 10);
}

#[test]
fn system_clear_library_unselects_and_leaves_what_is_not_a_theme() {
    const NAME: &str = "system_clear_library_unselects_and_leaves_what_is_not_a_theme";
    if !service_runs(NAME) {
        return;
    }
    // An empty scratch library: nothing goes to the recycle bin of the machine that runs the test.
    let service = TestService::start(NAME, &json!({ "Library": { "Selected": "ghost" } }));
    common::wait_for_service_log(&service, "the service is starting", 10);
    let library = service.dir.join("Library");
    put_bytes(&library.join("note.txt"), 3);
    assert_eq!(service.settings_file()["Library"]["Selected"], json!("ghost"));
    let (mut portal, _welcome) = PortalClient::hello(&service, None);

    let (_view, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::ClearLibrary,
        SystemActionView::ClearLibrary,
        false,
    );

    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(
        service.settings_file()["Library"]["Selected"],
        json!(""),
        "the selection is empty"
    );
    assert!(library.join("note.txt").is_file(), "a loose file is not a theme");
    common::wait_for_service_log(&service, "library cleared", 10);

    // The library is not stuck in a move: another clear is answered, not Busy.
    let again = system_answer(&mut portal, &PortalRequest::ClearLibrary);
    assert_eq!(again.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
}

/// Clear Cache with a wallpaper playing (SVC-08): the renderer is closed and awaited before the cache is emptied, the wallpaper
/// starts again after it and the answer comes last. It plays a real wallpaper on the desktop from a scratch data folder, so it runs
/// on purpose; nothing is deleted but the scratch folder's own cache.
#[test]
#[ignore = "plays a GIF wallpaper on the desktop from a scratch data folder; plan 68 runs it"]
fn a_clear_cache_stops_the_wallpaper_and_starts_it_again() {
    const NAME: &str = "a_clear_cache_stops_the_wallpaper_and_starts_it_again";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(NAME, &json!({ "Engine": { "Gif": "XavierLive" } }));
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let report = wait_for_engines(&portal);
    if !report.playable.contains(&WallpaperType::Gif) {
        skipped(NAME, "no engine plays a GIF here");
        return;
    }
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    wait_for_engine_starts_on_every_slot(&service, 1);
    let cache = service.dir.join("Cache");
    put_bytes(&cache.join("Content").join("page.html"), 100);

    let answer = system_answer(&mut portal, &PortalRequest::ClearCache);

    assert_eq!(answer.action, SystemActionView::ClearCache);
    assert!(
        matches!(answer.outcome, SystemOutcomeView::Done { bytes, .. } if bytes >= 100),
        "{answer:?}"
    );
    assert!(!cache.join("Content").exists(), "the cache is empty");
    // The renderer that was closed for the clear is started again: a second engine start on every slot.
    wait_for_engine_starts_on_every_slot(&service, 2);
    let log = common::wait_for_service_log(&service, "a clear started", 10);
    assert!(
        log.contains("renderers=1"),
        "the playing renderer was closed for the clear: {log}"
    );
}

/// The file names in the Log folder of the service's data folder.
fn service_log_files(service: &TestService) -> Vec<String> {
    std::fs::read_dir(service.dir.join("Log"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// Every scratch service the harness starts has Discord off (`Hook::default()` has it on), so no test service ever looks for
/// a Discord pipe or sets a presence on a real Discord (SVC-02, D-03).
#[test]
fn the_test_harness_turns_discord_off() {
    if !service_runs("the_test_harness_turns_discord_off") {
        return;
    }
    let service = TestService::start("harness-discord-off", &json!({}));

    assert_eq!(
        service.settings_file()["Hook"]["DiscordConnect"],
        json!(false),
        "the scratch settings file the service started on has Discord off"
    );
    let log = common::wait_for_service_log(&service, "module off name=\"discord\"", 20);
    assert!(!log.contains("discord connected"), "no Discord pipe was used: {log}");
}

/// A fake classic folder (the C# data folder layout) for one test: every switch the harness must turn off is on, nothing is
/// selected and the tray icon is hidden, so no wallpaper plays and no icon shows. It lives in the OS temp folder, unique per
/// process, outside the repository.
fn fake_classic_folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sucrose-harness-{name}-{}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("the fake classic folder of an earlier run can be removed");
    }
    std::fs::create_dir_all(root.join("Library")).expect("the fake classic library can be created");
    let setting = root.join("Setting");
    std::fs::create_dir_all(&setting).expect("the fake classic settings folder can be created");
    for (file, body) in [
        (
            "General.json",
            r#"{"Properties": {"TelemetryData": true, "ExceptionData": true, "AppVisible": false}}"#,
        ),
        ("Hook.json", r#"{"Properties": {"DiscordConnect": true}}"#),
        ("Update.json", r#"{"Properties": {"Auto": true}}"#),
        ("Portal.json", r#"{"Properties": {"LibraryPagination": 12}}"#),
    ] {
        std::fs::write(setting.join(file), body).expect("the fake classic setting file can be written");
    }
    root
}

/// The harness writes the quiet keys over migrated classic settings before the start, so the service starts no update check,
/// no telemetry and no Discord. Proven on a fake classic folder with every switch on, because `start_migrated` itself reads the
/// maintainer's settings and plays a real wallpaper.
#[test]
fn a_migrated_start_starts_no_update_check_telemetry_or_discord() {
    if !service_runs("a_migrated_start_starts_no_update_check_telemetry_or_discord") {
        return;
    }
    let classic = fake_classic_folder("quiet-start");
    let service = TestService::start_migrated_from("harness-migrated-quiet", &classic, &json!({}));

    let log = common::wait_for_service_log(&service, "module off name=\"discord\"", 20);
    assert!(
        log.contains("outcome=Loaded"),
        "the service read the harness file: {log}"
    );
    assert!(
        !log.contains("outcome=Migrated"),
        "the service did not migrate by itself: {log}"
    );
    assert!(log.contains("module off name=\"update\""), "no update module: {log}");
    assert!(
        log.contains("module off name=\"telemetry\""),
        "no telemetry module: {log}"
    );
    assert!(
        !log.contains("update automatic check"),
        "no automatic update check: {log}"
    );
    assert!(
        !log.contains("module started name=\"telemetry\""),
        "telemetry did not start: {log}"
    );
    assert!(!log.contains("discord connected"), "no Discord pipe was used: {log}");
    let settings = service.settings_file();
    assert_eq!(settings["Update"]["Auto"], json!(false));
    assert_eq!(settings["General"]["ConsentAnswered"], json!(true));

    drop(service);
    let _ = std::fs::remove_dir_all(&classic);
}

/// The file `write_migrated_settings` makes from classic settings with every switch on, and that an override wins only for
/// the key it names. It starts no service, so it runs on every OS.
#[test]
fn a_migrated_start_writes_the_quiet_keys_over_the_classic_settings() {
    let classic = fake_classic_folder("quiet-file");
    let dir = classic.join("Data");
    let settings_path = dir.join("Setting").join("Sucrose.json");

    common::write_migrated_settings(&dir, &classic, &json!({}));
    let bytes = std::fs::read(&settings_path).expect("the written settings can be read");
    let file: Value = serde_json::from_slice(&bytes).expect("the written settings are JSON");
    assert_eq!(file["Update"]["Auto"], json!(false));
    assert_eq!(file["Hook"]["DiscordConnect"], json!(false));
    assert_eq!(file["General"]["ConsentAnswered"], json!(true));
    assert_eq!(file["General"]["TelemetryData"], json!(false));
    assert_eq!(file["General"]["ExceptionData"], json!(false));
    assert_eq!(
        file["Portal"]["LibraryPagination"],
        json!(12),
        "a migrated value that is not a quiet key survives"
    );
    assert_eq!(file["General"]["AppVisible"], json!(false));
    assert_eq!(
        file["Library"]["Location"],
        json!(classic.join("Library").to_string_lossy()),
        "the classic library is kept by its path"
    );
    let typed = sucrose_config::model::Settings::from_slice(&bytes).expect("the service's parser reads the file");
    assert!(!typed.update.auto);
    assert!(!typed.hook.discord_connect);
    assert!(typed.general.consent_answered);
    assert!(!typed.general.telemetry_data);
    assert!(!typed.general.exception_data);
    assert_eq!(typed.portal.library_pagination, 12);

    common::write_migrated_settings(
        &dir,
        &classic,
        &json!({ "Update": { "Auto": true }, "Portal": { "LibraryPagination": 20 } }),
    );
    let file: Value =
        serde_json::from_slice(&std::fs::read(&settings_path).expect("the rewritten settings can be read"))
            .expect("the rewritten settings are JSON");
    assert_eq!(file["Update"]["Auto"], json!(true), "an override wins");
    assert_eq!(file["Portal"]["LibraryPagination"], json!(20));
    assert_eq!(
        file["Hook"]["DiscordConnect"],
        json!(false),
        "the other quiet keys stay"
    );
    assert_eq!(file["General"]["ConsentAnswered"], json!(true));

    let _ = std::fs::remove_dir_all(&classic);
}

/// Sends `request` and reads until the whole new settings view and the System answer of `action` have both arrived (in either
/// order). With `quiet`, the notification area icon and Discord are turned off the moment the view arrives: a reset or a classic
/// restore brings the legacy defaults, which have both on, and no test may show an icon or look for the maintainer's Discord.
fn whole_settings_answer(
    portal: &mut PortalClient,
    request: &PortalRequest,
    action: SystemActionView,
    quiet: bool,
) -> (sucrose_ipc::portal::PortalSettings, SystemResultView) {
    portal.request(request);
    let deadline = std::time::Instant::now() + ANSWER_TIMEOUT;
    let (mut view, mut result) = (None, None);
    while (view.is_none() || result.is_none())
        && let Some(event) = portal.next_event_before(deadline)
    {
        match event {
            PortalEvent::Settings(shown) => {
                if quiet {
                    portal.request(&PortalRequest::Change(SettingChange::DiscordConnect(false)));
                    portal.request(&PortalRequest::Change(SettingChange::AppVisible(false)));
                }
                view = Some(shown);
            }
            PortalEvent::System(answer) if answer.action == action => result = Some(answer),
            _ => {}
        }
    }
    (
        view.unwrap_or_else(|| panic!("no Settings event after {}", request.kind())),
        result.unwrap_or_else(|| panic!("no System answer after {}", request.kind())),
    )
}

#[test]
fn system_backup_reset_and_restore_round_trip() {
    const NAME: &str = "system_backup_reset_and_restore_round_trip";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(NAME, &json!({ "Portal": { "LibraryPagination": 12 } }));
    let (mut portal, welcome) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings: first, .. } = welcome else {
        panic!("the first event is not a Welcome: {welcome:?}");
    };
    assert_eq!(first.library_pagination, 12);
    let id = first.installation_id.clone();
    assert!(!id.is_empty(), "the service made an installation ID at its start");
    let properties = service.dir.join("Properties");
    std::fs::create_dir_all(&properties).expect("the Properties folder");
    std::fs::write(properties.join("ThemeA"), b"{\"a\":1}").expect("a property file");

    // Back up: one zip with the settings file and the Properties folder.
    let backup = service.dir.join("settings-backup.zip");
    let answer = system_answer(
        &mut portal,
        &PortalRequest::BackUpSettings {
            path: backup.to_string_lossy().into_owned(),
        },
    );
    assert_eq!(answer.action, SystemActionView::Backup);
    let SystemOutcomeView::Done { bytes, path } = answer.outcome else {
        panic!("the backup did not complete: {answer:?}");
    };
    assert_eq!(bytes, std::fs::metadata(&backup).expect("the zip exists").len());
    assert_eq!(path.as_deref(), Some(backup.to_string_lossy().as_ref()));
    let archive = zip::ZipArchive::new(std::fs::File::open(&backup).expect("opens")).expect("a zip");
    let names: Vec<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .map(|name| name.into_owned())
        .collect();
    assert!(names.iter().any(|name| name == "Setting/Sucrose.json"), "{names:?}");
    assert!(names.iter().any(|name| name == "Properties/ThemeA"), "{names:?}");
    assert!(
        names
            .iter()
            .all(|name| name.starts_with("Setting/") || name.starts_with("Properties/")),
        "{names:?}"
    );
    std::fs::remove_file(properties.join("ThemeA")).expect("the property file is removed");

    // Reset: the defaults, the ID kept, the consent answer cleared, the previous file kept as .bak.
    let (view, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::ResetSettings,
        SystemActionView::Reset,
        true,
    );
    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(view.library_pagination, 30, "the legacy default");
    assert_eq!(view.installation_id, id);
    assert!(!view.consent_answered);
    assert!(service.dir.join("Setting").join("Sucrose.json.bak").exists());
    assert!(
        !properties.join("ThemeA").exists(),
        "a reset leaves the Properties folder alone"
    );

    // Restore from the zip: the settings and the customization come back.
    let (restored, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::Zip(backup.to_string_lossy().into_owned())),
        SystemActionView::Restore,
        false,
    );
    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(restored.library_pagination, 12);
    assert_eq!(restored.installation_id, id, "the current ID is kept");
    assert!(
        !restored.discord_connect && !restored.app_visible,
        "the backup had both off"
    );
    assert_eq!(
        std::fs::read(properties.join("ThemeA")).expect("the property file is back"),
        b"{\"a\":1}"
    );
    assert_eq!(service.settings_file()["Portal"]["LibraryPagination"], json!(12));

    // The same backup twice gives the same settings.
    let (again, _) = whole_settings_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::Zip(backup.to_string_lossy().into_owned())),
        SystemActionView::Restore,
        false,
    );
    assert_eq!(again, restored);

    // A backup that is refused changes nothing.
    let missing = service.dir.join("missing.zip");
    let refused = system_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::Zip(missing.to_string_lossy().into_owned())),
    );
    assert!(
        matches!(
            refused.outcome,
            SystemOutcomeView::Failed(SystemFailureView::Unusable(_))
        ),
        "{refused:?}"
    );
    let relative = system_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::ClassicFolder("Setting".to_owned())),
    );
    assert_eq!(relative.outcome, SystemOutcomeView::Failed(SystemFailureView::Other));
    assert_eq!(service.settings_file()["Portal"]["LibraryPagination"], json!(12));

    // A classic C# folder: converted by the migration; it has no consent answer, so the window asks again. Its library location
    // names the scratch library, never the real one.
    let classic = service.dir.join("classic-backup");
    std::fs::create_dir_all(&classic).expect("a classic folder");
    let library = service.dir.join("Library");
    std::fs::write(
        classic.join("Library.json"),
        json!({ "Properties": { "Location": library.to_string_lossy() } }).to_string(),
    )
    .expect("a classic file");
    std::fs::write(
        classic.join("Hook.json"),
        json!({ "Properties": { "DiscordConnect": false } }).to_string(),
    )
    .expect("a classic file");
    keep_to_the_mouse(&classic);
    let (converted, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::ClassicFolder(classic.to_string_lossy().into_owned())),
        SystemActionView::Restore,
        true,
    );
    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(
        converted.library_pagination, 30,
        "the classic folder holds no Portal.json: the legacy default"
    );
    assert_eq!(converted.installation_id, id);
    assert!(!converted.consent_answered);
    common::wait_for_service_log(&service, "settings restored", 10);
    common::wait_for_service_log(&service, "settings reset", 10);
}

/// Gives the classic folder `classic` an `Engine.json` with Mouse Only. Without one a restore turns the keyboard on, on a
/// Mac too, and a service that runs with the keyboard on asks macOS about Input Monitoring: these tests run before any
/// permission row of a runner, and in the `cargo test` of a person's Mac.
fn keep_to_the_mouse(classic: &std::path::Path) {
    std::fs::write(
        classic.join("Engine.json"),
        json!({ "Properties": { "InputType": "OnlyMouse" } }).to_string(),
    )
    .expect("a classic file");
}

/// Sends `CyclingExclude { folder, excluded: true }` and returns whether the service took it. The service takes it only when
/// `folder` is a folder of the library it resolves from its settings (`check_in_library` only asks `is_dir`), so the answer
/// tells which library the service uses without writing anything in it.
fn exclude_from_cycling(portal: &mut PortalClient, folder: &str) -> Result<(), String> {
    portal.request(&PortalRequest::Change(SettingChange::CyclingExclude {
        folder: folder.to_owned(),
        excluded: true,
    }));
    let what = format!("answer to the exclusion of {folder}");
    portal.wait_for(&what, ANSWER_TIMEOUT, |event| match event {
        PortalEvent::Changed(SettingChange::CyclingExclude { folder: taken, .. }) if taken == folder => Some(Ok(())),
        PortalEvent::Rejected {
            change: SettingChange::CyclingExclude { .. },
            reason,
        } => Some(Err(reason)),
        _ => None,
    })
}

/// Debug classic-restore-library-empty (05-75 R7, 05-67 reset note): a restore or a reset stores an empty library location, which
/// means the `Library` folder of the data folder the service runs on. Under `SUCROSE_DATA_DIR` that is the scratch library, never
/// the real `%APPDATA%\Sucrose\Library`: a theme folder that exists only in the scratch library must stay a library folder after a
/// classic restore (whose `Library.json` names the scratch library, as in R7, or names none), a reset and a zip restore.
#[test]
fn a_restore_or_a_reset_keeps_the_library_of_the_data_folder() {
    const NAME: &str = "a_restore_or_a_reset_keeps_the_library_of_the_data_folder";
    if !service_runs(NAME) {
        return;
    }
    // A name no real library holds: only the scratch library has it.
    const FOLDER: &str = "scratch-only-theme-classic-restore-library-empty";
    let service = TestService::start(NAME, &json!({}));
    let library = service.dir.join("Library");
    std::fs::create_dir_all(library.join(FOLDER)).expect("a theme folder in the scratch library");
    let (mut portal, welcome) = PortalClient::hello(&service, None);
    assert!(matches!(welcome, PortalEvent::Welcome { .. }), "{welcome:?}");
    assert_eq!(
        exclude_from_cycling(&mut portal, FOLDER),
        Ok(()),
        "the harness names the scratch library"
    );

    // A classic folder whose Library.json names the scratch library (the R7 folder): stored as the default, the empty location.
    let classic = service.dir.join("classic-names-the-scratch-library");
    std::fs::create_dir_all(&classic).expect("a classic folder");
    std::fs::write(
        classic.join("Library.json"),
        json!({ "Properties": { "Location": library.to_string_lossy() } }).to_string(),
    )
    .expect("a classic file");
    keep_to_the_mouse(&classic);
    let (view, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::ClassicFolder(classic.to_string_lossy().into_owned())),
        SystemActionView::Restore,
        true,
    );
    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(
        view.library_location, "",
        "the default library is stored as the empty location"
    );
    assert_eq!(
        exclude_from_cycling(&mut portal, FOLDER),
        Ok(()),
        "after a classic restore the service uses the scratch library"
    );

    // A classic folder with no location at all (a C# install that never moved its library).
    let bare = service.dir.join("classic-without-a-location");
    std::fs::create_dir_all(&bare).expect("a classic folder");
    std::fs::write(bare.join("Library.json"), json!({ "Properties": {} }).to_string()).expect("a classic file");
    keep_to_the_mouse(&bare);
    let (view, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::ClassicFolder(bare.to_string_lossy().into_owned())),
        SystemActionView::Restore,
        true,
    );
    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(view.library_location, "");
    assert_eq!(
        exclude_from_cycling(&mut portal, FOLDER),
        Ok(()),
        "after a classic restore without a location the service uses the scratch library"
    );

    // Reset: the defaults, so the empty location.
    let (view, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::ResetSettings,
        SystemActionView::Reset,
        true,
    );
    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(view.library_location, "");
    assert_eq!(
        exclude_from_cycling(&mut portal, FOLDER),
        Ok(()),
        "after a reset the service uses the scratch library"
    );

    // A zip backup of those reset settings, restored: the empty location again.
    let backup = service.dir.join("reset-backup.zip");
    let answer = system_answer(
        &mut portal,
        &PortalRequest::BackUpSettings {
            path: backup.to_string_lossy().into_owned(),
        },
    );
    assert!(matches!(answer.outcome, SystemOutcomeView::Done { .. }), "{answer:?}");
    let (view, answer) = whole_settings_answer(
        &mut portal,
        &PortalRequest::RestoreSettings(RestoreSourceView::Zip(backup.to_string_lossy().into_owned())),
        SystemActionView::Restore,
        true,
    );
    assert_eq!(answer.outcome, SystemOutcomeView::Done { bytes: 0, path: None });
    assert_eq!(view.library_location, "");
    assert_eq!(
        exclude_from_cycling(&mut portal, FOLDER),
        Ok(()),
        "after a zip restore the service uses the scratch library"
    );
}

/// SVC-03, SVC-06 (05-79): a check against the real release list. It reads the live `Kernel/Release` (a read only) and sends no Update
/// post, because Share Usage Statistics is off. The download limit is 1 KiB/s and the test ends its own service as soon as the
/// final state arrives, so a later build that starts a download for a found release cannot finish one.
#[test]
#[ignore = "reads the real release list of the update server (a read only, no post); plan 79 and plan 98 run it alone"]
fn live_a_check_reads_the_release_list_and_answers_up_to_date_without_a_post() {
    use sucrose_ipc::portal::{UpdateFailure, UpdateStage};

    const NAME: &str = "live_a_check_reads_the_release_list_and_answers_up_to_date_without_a_post";
    if !service_runs(NAME) {
        return;
    }
    let service = TestService::start(
        "update-live",
        &json!({
            "General": { "ConsentAnswered": true, "TelemetryData": false, "ExceptionData": false },
            "Hook": { "DiscordConnect": false },
            "Update": { "Auto": false, "LimitValue": 1, "LimitType": "Kilobyte" },
        }),
    );
    let pid = service.pid();
    let (mut portal, first) = PortalClient::hello(&service, None);
    assert!(matches!(first, PortalEvent::Welcome { .. }), "{first:?}");

    portal.request(&PortalRequest::CheckForUpdates);

    let mut stages = Vec::new();
    let last = portal.wait_for(
        "final state of the check",
        std::time::Duration::from_secs(60),
        |event| match event {
            PortalEvent::UpdateState(view) => {
                stages.push(view.stage);
                (view.stage != UpdateStage::Checking).then_some(view)
            }
            _ => None,
        },
    );
    assert_eq!(
        stages.first(),
        Some(&UpdateStage::Checking),
        "the check says it is checking first: {stages:?}"
    );
    assert!(last.manual, "a check the person asked for is manual");
    let read_the_list = match last.stage {
        UpdateStage::UpToDate | UpdateStage::Found => true,
        UpdateStage::Failed => last.failure == Some(UpdateFailure::NoInstallerForArch),
        _ => false,
    };
    assert!(read_the_list, "the list was read and parsed: {last:?}");

    // The final state is sent after the result line; wait for the line anyway, then end the service this test started.
    let log = common::wait_for_service_log(&service, "update check result=", 10);
    drop(portal);
    let dir = service.dir.clone();
    drop(service);

    assert!(log.contains("update check started kind="), "{log}");
    assert!(!log.contains("update post status="), "no Update post was sent: {log}");
    assert!(
        log.contains("update post skipped"),
        "the post was skipped on purpose: {log}"
    );
    assert!(
        dir.join("Log").exists(),
        "the service wrote its log in the scratch folder"
    );
    assert!(
        common::wait_until_gone(pid, 10.0).is_some(),
        "the service this test started (pid {pid}) is gone"
    );
}

/// SVC-03 (05-82): with `Update.Auto` on the service checks once at start and says the mode; with it off no update module starts.
/// The mode is Update Invisible, so no window opens, and the download limit is 1 KiB/s. Each service is ended at once (its own child
/// handle) as soon as the check result is in the log, so nothing a later build finds can install: the product key set refuses a `.sig`
/// it cannot verify before any package byte, and the test asserts that no installer started and no window started. Statistics stay off.
#[test]
#[ignore = "reads the real release list of the update server (a read only, no post); plan 82 and plan 98 run it alone"]
fn live_auto_update_at_start_checks_once_and_off_starts_nothing() {
    const NAME: &str = "live_auto_update_at_start_checks_once_and_off_starts_nothing";
    if !service_runs(NAME) {
        return;
    }
    let settings = |auto: bool| {
        json!({
            "General": { "ConsentAnswered": true, "TelemetryData": false, "ExceptionData": false },
            "Hook": { "DiscordConnect": false },
            "Update": { "Auto": auto, "AutoType": "UpdateSilent", "LimitValue": 1, "LimitType": "Kilobyte" },
        })
    };

    // Run 1: Auto on, one check at start.
    let service = TestService::start("update-auto-on", &settings(true));
    let pid = service.pid();
    let log = common::wait_for_service_log(&service, "update check result=", 60);
    drop(service);
    assert_eq!(
        log.matches("update automatic check mode=UpdateSilent").count(),
        1,
        "{log}"
    );
    assert_eq!(log.matches("update check result=").count(), 1, "{log}");
    assert!(!log.contains("update installer started"), "no installer started: {log}");
    assert!(
        !log.contains("update window started"),
        "UpdateSilent shows nothing: {log}"
    );
    assert!(
        common::wait_until_gone(pid, 10.0).is_some(),
        "the service this test started (pid {pid}) is gone"
    );

    // Run 2: Auto off, nothing starts.
    let service = TestService::start("update-auto-off", &settings(false));
    let pid = service.pid();
    common::wait_for_service_log(&service, "service started", 30);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let log = loop {
        let log = common::service_log(&service);
        let off = log
            .lines()
            .any(|line| line.contains("module off") && line.contains("update"));
        if off || std::time::Instant::now() > deadline {
            break log;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    drop(service);
    assert!(
        log.lines()
            .any(|line| line.contains("module off") && line.contains("update")),
        "the update module says it is off: {log}"
    );
    assert!(!log.contains("update check started"), "no check started: {log}");
    assert!(!log.contains("update automatic check"), "{log}");
    assert!(
        common::wait_until_gone(pid, 10.0).is_some(),
        "the service this test started (pid {pid}) is gone"
    );
}

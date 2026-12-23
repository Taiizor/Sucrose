//! `Sucrose.app` on a macOS runner, used the way a person uses it (06-25): opened like from Finder, its data in
//! `~/Library/Application Support/Sucrose`, the Portal brought back by a second open, start at login switched on and off,
//! the desktop icons and the desktop picture changed and given back, and the temporary folder cleaned under a running
//! service.
//!
//! Nothing here runs on a person's Mac: every test is ignored and `AppUnderTest` refuses without `CI=true` and
//! `SUCROSE_APP_TEST=1`. rust.yml builds the app, copies it to `/Applications` and runs
//! `cargo test --workspace --test macos_app -- --ignored --test-threads=1 --nocapture`. The app is started by macOS, so
//! it never has `SUCROSE_DATA_DIR`: it works on the runner's real data folder. `SUCROSE_DESKTOP_EVIDENCE` (an absolute
//! path) takes screenshots and the logs, `SUCROSE_APP_SIGNATURE` names how the copy was signed (`adhoc` or
//! `selfsigned`). The tone video fixture and the `macos_fixture` example of `sucrose-platform` have to be built, as for
//! `macos_desktop.rs`.

#![cfg(target_os = "macos")]
// What they saw is printed for the CI log (`--nocapture`).
#![allow(clippy::print_stdout)]

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use common::macos::{APP_THEME, AppUnderTest, Program, bundle_processes, evidence_dir, run_tool, wait_seen};
use sucrose_ipc::portal::{PortalEvent, PortalRequest, UseOutcome};

/// The lines of the three processes that can be told of a second open.
const REOPEN_LINES: [(&str, &str, &str); 3] = [
    ("renderer", "Renderer-", "reopen: asked the service for the Portal"),
    ("portal", "Portal.", "reopen: the Portal comes forward"),
    ("service", "Service.", "reopen: the app was opened while Sucrose runs"),
];

/// How often each of [`REOPEN_LINES`] is in the logs now.
fn reopen_lines(app: &AppUnderTest) -> [usize; 3] {
    REOPEN_LINES.map(|(_, prefix, line)| app.log(prefix).matches(line).count())
}

/// Who logged a second open since `before`: the process macOS told, the service last because the others ask it.
fn reopened_by(before: [usize; 3], now: [usize; 3]) -> Option<&'static str> {
    REOPEN_LINES
        .iter()
        .zip(before.iter().zip(now))
        .find_map(|((who, ..), (before, now))| (now > *before).then_some(*who))
}

/// Waits for the Portal the opening of the app shows and ends it, so that the test can connect in its place.
fn end_the_portal_of_the_opening(app: &mut AppUnderTest) {
    if app.portal_window(60).is_none() {
        app.fail("the opening showed no Portal window");
    }
    app.end_portal();
}

/// Makes the tone video the wallpaper and waits until a renderer runs it.
fn use_the_theme(app: &mut AppUnderTest) {
    let used = app.session(
        "Use the tone video",
        Some(PortalRequest::Use {
            folder: APP_THEME.to_owned(),
        }),
        |event| matches!(event, PortalEvent::UseResult { .. }),
    );
    match used {
        Ok(events) => {
            let applied = events.iter().any(|event| {
                matches!(
                    event,
                    PortalEvent::UseResult {
                        outcome: UseOutcome::Applied,
                        ..
                    }
                )
            });
            app.check(applied, || format!("the theme was not applied: {:?}", events.last()));
        }
        Err(problem) => app.fail(problem),
    }
    let running = wait_seen("renderer", 60, || {
        let renderers = app.pids(Program::Renderer);
        if !renderers.is_empty() && app.service_log().contains("renderer connected") {
            Ok(renderers)
        } else {
            Err(format!("renderers {renderers:?}"))
        }
    });
    match running {
        Ok(renderers) => println!("macos app: renderer {renderers:?} plays the tone video"),
        Err(problem) => app.fail(problem),
    }
}

/// The block of `lsappinfo list` about the process `pid`: what LaunchServices knows of it.
fn launch_services_block(pid: u32) -> Option<String> {
    let (_, list) = run_tool("/usr/bin/lsappinfo", &["list"]);
    let mut blocks: Vec<String> = Vec::new();
    for line in list.lines() {
        let starts = line
            .trim_start()
            .split_once(") \"")
            .is_some_and(|(number, _)| number.parse::<u32>().is_ok());
        if starts || blocks.is_empty() {
            blocks.push(String::new());
        }
        if let Some(block) = blocks.last_mut() {
            block.push_str(line);
            block.push('\n');
        }
    }
    let wanted = format!("pid = {pid} ");
    blocks.into_iter().find(|block| block.contains(&wanted))
}

/// What the OS itself writes for an app outside the app's data folder, by where it lies below the home folder: the
/// preferences and window state AppKit keeps for the bundle identifier, the caches its frameworks make for it, the
/// recent documents of LaunchServices and the crash reporter's files.
const OS_PLACES: [&str; 8] = [
    "Library/Preferences/dev.sucrose.Sucrose.plist",
    "Library/Saved Application State/dev.sucrose.Sucrose.savedState",
    "Library/Caches/dev.sucrose.Sucrose",
    "Library/HTTPStorages/dev.sucrose.Sucrose",
    "Library/Application Support/com.apple.sharedfilelist/",
    "Library/Application Support/CrashReporter/",
    "Library/Logs/DiagnosticReports/",
    "Library/Logs/CrashReporter/",
];

/// Every file or folder below `~/Library` and `~/.config` that is newer than `marker` and has Sucrose in its name, apart
/// from the data folder and what is in it.
fn new_outside_the_data_folder(app: &AppUnderTest, marker: &Path) -> Vec<String> {
    let folders: Vec<String> = ["Library", ".config"]
        .iter()
        .map(|folder| app.home.join(folder))
        .filter(|folder| folder.is_dir())
        .map(|folder| folder.to_string_lossy().into_owned())
        .collect();
    let mut args: Vec<&str> = folders.iter().map(String::as_str).collect();
    let marker = marker.to_string_lossy();
    args.extend(["-newer", &marker, "-iname", "*sucrose*"]);
    // `find` also fails for the folders macOS keeps closed; what it could read is listed all the same.
    let (_, found) = run_tool("/usr/bin/find", &args);
    let data = app.data.to_string_lossy().into_owned();
    found
        .lines()
        .filter(|line| line.starts_with('/'))
        .filter(|line| *line != data && !line.starts_with(&format!("{data}/")))
        .filter(|line| !line.contains("Operation not permitted"))
        .map(str::to_owned)
        .collect()
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn opening_the_app_starts_one_service_and_the_portal() {
    let mut app = AppUnderTest::new("opening_the_app_starts_one_service_and_the_portal", evidence_dir());
    let marker = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("macos-app-marker");
    fs::write(&marker, b"the app was opened after this").expect("the marker can be written");
    // The file times of the marker and of what is made next have to differ.
    thread::sleep(Duration::from_secs(1));

    let opened = Instant::now();
    app.open();
    let service = app.wait_service();
    let service_ms = opened.elapsed().as_millis();
    let connected = app.wait_service_log("portal registered", 60);
    let portal_ms = opened.elapsed().as_millis();
    match connected {
        Ok(()) => println!("macos app: start service_ms={service_ms} portal_connected_ms={portal_ms}"),
        Err(problem) => app.fail(format!("no Portal connected: {problem}")),
    }
    let portal = app.portal_window(60);
    app.check(portal.is_some(), || "no Portal window".to_owned());

    let services = app.pids(Program::Service);
    let portals = app.pids(Program::Portal);
    app.check(services == [service], || format!("services: {services:?}"));
    app.check(portals.len() == 1, || format!("Portals: {portals:?}"));
    if let Err(problem) = app.wait_service_log("tray menu built", 30) {
        app.fail(problem);
    }

    // No Dock icon: LaunchServices calls the activation policy Accessory "UIElement".
    match launch_services_block(service) {
        Some(block) => {
            println!("macos app: lsappinfo of the service:\n{block}");
            app.check(block.contains("\"UIElement\""), || {
                format!("the service is not a UIElement application: {block}")
            });
        }
        None => app.fail(format!("lsappinfo does not list the service pid {service}")),
    }

    let present = |name: &str| app.data.join(name).is_dir();
    let [setting, library, cache, log] = ["Setting", "Library", "Cache", "Log"].map(present);
    println!("macos app: data folders Setting={setting} Library={library} Cache={cache} Log={log}");
    let data = app.data.display().to_string();
    app.check(setting && library && log, || {
        format!("a folder is missing below {data}")
    });
    let outside = new_outside_the_data_folder(&app, &marker);
    let unexpected: Vec<&String> = outside
        .iter()
        .filter(|path| {
            let below_home = Path::new(path.as_str())
                .strip_prefix(&app.home)
                .map(|rest| rest.to_string_lossy().into_owned())
                .unwrap_or_default();
            !OS_PLACES.iter().any(|place| below_home.starts_with(place))
        })
        .collect();
    println!("macos app: new outside the data folder: {outside:?}");
    app.check(unexpected.is_empty(), || {
        format!("Sucrose's files outside the data folder: {unexpected:?}")
    });

    app.screenshot("app-open.png");
    app.passed();
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn opening_it_again_brings_the_portal_forward() {
    let mut app = AppUnderTest::new("opening_it_again_brings_the_portal_forward", evidence_dir());
    app.open();
    let service = app.wait_service();
    end_the_portal_of_the_opening(&mut app);
    use_the_theme(&mut app);

    // Without a Portal the second open has to start one.
    let before = reopen_lines(&app);
    app.open();
    let portal = app.portal_window(60);
    app.check(portal.is_some(), || {
        "the second open showed no Portal window".to_owned()
    });
    match reopened_by(before, reopen_lines(&app)) {
        Some(who) => println!("macos app: reopen handled by {who}"),
        None => app.fail(format!(
            "no log names the second open; processes {:?}",
            bundle_processes()
        )),
    }
    let services = app.pids(Program::Service);
    app.check(services == [service], || {
        format!("services after the second open: {services:?}")
    });

    // With the Portal open the same one stays.
    let portals = app.pids(Program::Portal);
    let before = reopen_lines(&app);
    app.open();
    thread::sleep(Duration::from_secs(5));
    let after = app.pids(Program::Portal);
    app.check(portals.len() == 1 && after == portals, || {
        format!("Portals before the third open {portals:?}, after it {after:?}")
    });
    let services = app.pids(Program::Service);
    app.check(services == [service], || {
        format!("services after the third open: {services:?}")
    });
    match reopened_by(before, reopen_lines(&app)) {
        Some(who) => println!("macos app: reopen with the Portal open handled by {who}"),
        // GPUI calls the Portal back only when none of its windows is visible.
        None => println!("macos app: reopen with the Portal open logged by no process"),
    }

    app.screenshot("app-reopened.png");
    app.passed();
}

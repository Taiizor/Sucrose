//! `Sucrose.app` on a macOS runner, used the way a person uses it (06-25): opened like from Finder, its data in
//! `~/Library/Application Support/Sucrose`, the Portal brought back by a second open, start at login switched on and off,
//! the desktop icons and the desktop picture changed and given back, and the temporary folder cleaned under a running
//! service.
//!
//! Nothing here runs on a person's Mac: every test is ignored and `AppUnderTest` refuses without `CI=true` and
//! `SUCROSE_APP_TEST=1`. rust.yml builds the app, moves it to `/Applications` and runs
//! `cargo test --workspace --test macos_app -- --ignored --test-threads=1 --nocapture`. The app is started by macOS, so
//! it never has `SUCROSE_DATA_DIR`: it works on the runner's real data folder. `SUCROSE_DESKTOP_EVIDENCE` (an absolute
//! path) takes screenshots and the logs, `SUCROSE_APP_SIGNATURE` names how the copy was signed (`adhoc` or
//! `selfsigned`). The tone video fixture and the `macos_fixture` example of `sucrose-platform` have to be built, as for
//! `macos_desktop.rs`.
//!
//! `a_login_item_that_starts_nothing_gives_way_to_the_file` puts a changed copy of the app in `/Applications` for a
//! while. rust.yml leaves it out of the run above and gives it a step of its own. A later step needs the app again (the
//! system audio tests of 06-62) and checks that the unchanged one is installed before it runs them.
//!
//! A test with `_refused_` or `_allowed_` in its name needs a row in macOS's permission database that only rust.yml
//! writes, on a hosted runner, before the app is started; the run above skips these two words.

#![cfg(target_os = "macos")]
// What they saw is printed for the CI log (`--nocapture`).
#![allow(clippy::print_stdout)]

mod common;

use std::{
    collections::BTreeSet,
    env, fs,
    os::unix::fs::MetadataExt as _,
    panic::{self, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime},
};

use common::{
    log_instant, log_span,
    macos::{
        APP, APP_THEME, ARRIVED, ASK_SCRIPT, AppUnderTest, CAPTURE_SCRIPT, Fixture, LSREGISTER, Program, TIMED_OUT,
        Tone, WebServer, bundle_processes, connected_renderer, crashes, evidence_dir, free_developer_port,
        launch_services, needle_page, needle_theme, page_value, page_value_at, picture_change, process_table,
        program_name, refuse_outside_ci, run_tool, screen_closed, send_signal, wait_seen,
    },
    readings::names_a_portal_that_left,
    write_tone_wav,
};
use serde_json::{Value, json};
use sucrose_core::settings::EngineType;
use sucrose_engine_web::args::legacy_defaults_cef;
use sucrose_ipc::{
    connect,
    portal::{
        Launch, LaunchReply, PORTAL_PROTOCOL_VERSION, PermissionCause, PermissionsView, PortalEvent, PortalPage,
        PortalRequest, SettingChange, StartupInfo, StartupMode, UseOutcome,
    },
    protocol::ToService,
    service_endpoint_for,
};
use sucrose_platform::{
    autostart::{BUNDLED_AGENT_FILE, BUNDLED_AGENT_LABEL, LAUNCH_AGENT_LABEL, LOGIN_FLAG, entry_stands_in},
    current_uid,
    macos::{WindowEntry, window_server_windows},
    user_temp_dir,
};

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

/// Waits for the Portal the opening of the app shows and ends it, so that the test can connect in its place. A Portal
/// that shows no window is printed, not failed: what these tests prove does not depend on it, the two tests about the
/// Portal check it themselves.
fn end_the_portal_of_the_opening(app: &AppUnderTest) {
    app.portal_window(45);
    app.end_portal();
}

/// Makes the tone video the wallpaper and waits until a renderer runs it.
fn use_the_theme(app: &mut AppUnderTest) {
    use_in_the_app(app, APP_THEME);
}

/// Makes the theme in the library folder `folder` the wallpaper and waits until a renderer runs it.
fn use_in_the_app(app: &mut AppUnderTest, folder: &str) {
    let used = app.session(
        &format!("Use the theme {folder}"),
        Some(PortalRequest::Use {
            folder: folder.to_owned(),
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
        Ok(renderers) => println!("macos app: renderer {renderers:?} plays the theme {folder}"),
        Err(problem) => app.fail(problem),
    }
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
/// from the data folder and what is in it. The containers of other apps are not searched: macOS can ask the person before
/// anything reads them, and Sucrose, which has no sandbox, writes nothing there.
fn new_outside_the_data_folder(app: &AppUnderTest, marker: &Path) -> Result<Vec<String>, String> {
    let folders: Vec<String> = ["Library", ".config"]
        .iter()
        .map(|folder| app.home.join(folder))
        .filter(|folder| folder.is_dir())
        .map(|folder| folder.to_string_lossy().into_owned())
        .collect();
    let [containers, groups] = ["Containers", "Group Containers"]
        .map(|folder| app.home.join("Library").join(folder).to_string_lossy().into_owned());
    let mut args: Vec<&str> = folders.iter().map(String::as_str).collect();
    let marker = marker.to_string_lossy();
    args.extend(["(", "-path", &containers, "-o", "-path", &groups, ")", "-prune", "-o"]);
    args.extend(["-newer", &marker, "-iname", "*sucrose*", "-print"]);
    // `find` also fails for the folders macOS keeps closed; what it could read is listed all the same.
    let (_, found) = run_tool("/usr/bin/find", &args);
    if found.starts_with(TIMED_OUT) {
        return Err(found);
    }
    let data = app.data.to_string_lossy().into_owned();
    Ok(found
        .lines()
        .filter(|line| line.starts_with('/'))
        .filter(|line| *line != data && !line.starts_with(&format!("{data}/")))
        .filter(|line| !line.contains("Operation not permitted"))
        .map(str::to_owned)
        .collect())
}

/// The time of day now in UTC, in seconds: the clock of the log lines ([`log_instant`]).
fn day_seconds() -> f64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64() % 86_400.0)
}

/// The milliseconds from `from` to the first line of `log` that holds `needle`, `?` when no line says.
fn ms_until(log: &str, from: f64, needle: &str) -> String {
    log.lines()
        .find(|line| line.contains(needle))
        .and_then(log_instant)
        .map_or_else(|| "?".to_owned(), |to| format!("{:.0}", log_span(from, to) * 1000.0))
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn opening_the_app_starts_one_service_and_the_portal() {
    let mut app = AppUnderTest::new("opening_the_app_starts_one_service_and_the_portal", evidence_dir());
    let marker = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("macos-app-marker");
    fs::write(&marker, b"the app was opened after this").expect("the marker can be written");
    // The file times of the marker and of what is made next have to differ.
    thread::sleep(Duration::from_secs(1));

    // Both times are read from the service's log: a poll would only tell when the test looked.
    let opened = day_seconds();
    app.open();
    let service = app.wait_service();
    match app.wait_service_log("portal registered", 60) {
        Ok(()) => {
            let log = app.service_log();
            println!(
                "macos app: start service_ms={} portal_connected_ms={}",
                ms_until(&log, opened, "the service is starting"),
                ms_until(&log, opened, "portal registered")
            );
        }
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
    let warned = app
        .service_log()
        .contains("cannot make the process an accessory application");
    app.check(!warned, || "the service warns about a Dock icon".to_owned());

    // No Dock icon: LaunchServices calls the activation policy Accessory "UIElement".
    match launch_services(Some(service)).first() {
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
    let outside = new_outside_the_data_folder(&app, &marker).unwrap_or_else(|problem| {
        app.fail(format!("the search outside the data folder did not end: {problem}"));
        Vec::new()
    });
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
    let service = app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    use_the_theme(&mut app);

    // Without a Portal the second open has to start one. The connection that chose the theme was one.
    app.wait_portal_left();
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

/// Whether launchd has a job with `label` in the user's session, and what it says about it.
fn launch_job(label: &str) -> (bool, String) {
    run_tool("/bin/launchctl", &["print", &format!("gui/{}/{label}", current_uid())])
}

/// [`launch_job`] of the login item inside the app.
fn item_job() -> (bool, String) {
    launch_job(BUNDLED_AGENT_LABEL)
}

/// Asks for the startup mode `mode` as the Portal does, and returns the service's answer about it.
fn set_startup(app: &mut AppUnderTest, mode: StartupMode) -> Option<StartupInfo> {
    // The answer names the mode asked for, or why it was refused. What the service read about its entry at its start can
    // still arrive before it: that one names the stored mode, which is never the one asked for here.
    let answer = app.session(
        &format!("SetStartup({mode:?})"),
        Some(PortalRequest::SetStartup(mode)),
        move |event| matches!(event, PortalEvent::Startup(info) if info.mode == mode || info.refusal.is_some()),
    );
    match answer {
        Ok(events) => events.iter().rev().find_map(|event| match event {
            PortalEvent::Startup(info) => Some(*info),
            _ => None,
        }),
        Err(problem) => {
            app.fail(problem);
            None
        }
    }
}

/// What macOS said about the login item when the entry was kept, from the service's line (`status=Some(Enabled)`).
fn kept_status(log: &str) -> String {
    log.lines()
        .rfind(|line| line.contains("start at login: ") && line.contains(" is kept"))
        .and_then(|line| line.split("status=").nth(1))
        .and_then(|word| word.trim_start_matches("Some(").split([')', ' ']).next())
        .unwrap_or("unknown")
        .to_owned()
}

/// The line of a login start that found the service.
const ALREADY_RUNS: &str = "Sucrose already runs, the login start ends";

/// The service's warning when it puts the file in the place of a login item that started nothing (D-079).
const FELL_BACK: &str = "takes the place of the login item inside the app";

/// The service's line about the LaunchAgent file it found at its start, with what macOS said about the item.
const FILE_SEEN: &str = "start at login: a LaunchAgent file is in the user's folder";

/// What [`login_case`] says when the service put the file in the item's place.
const FELL_BACK_CASE: &str = "fell-back-to-file";

/// Prints what macOS keeps and what its daemons logged about Sucrose's start entries: the background task records of
/// the app, of the item inside it and of the file, and one line per log entry. It is printed where the item starts and
/// where it does not, so that two runners can be compared.
fn entry_facts(after: &str) {
    let (_, records) = run_tool("/usr/bin/sudo", &["-n", "/usr/bin/sfltool", "dumpbtm"]);
    let ours: Vec<&str> = records
        .split("\n\n")
        .filter(|block| block.contains("dev.sucrose"))
        .collect();
    println!(
        "macos app: background task records of Sucrose after {after}:\n{}",
        ours.join("\n\n")
    );
    let (_, logged) = run_tool(
        "/usr/bin/log",
        &[
            "show",
            "--last",
            "2m",
            "--style",
            "compact",
            "--predicate",
            "eventMessage CONTAINS[c] \"sucrose\" AND (process == \"launchd\" OR process == \"smd\" OR process == \
             \"backgroundtaskmanagementd\" OR process == \"amfid\" OR process == \"syspolicyd\")",
        ],
    );
    // An entry starts with its time; the lines below it repeat the property list of the agent.
    let lines: Vec<&str> = logged
        .lines()
        .filter(|line| line.starts_with(|first: char| first.is_ascii_digit()))
        .collect();
    println!(
        "macos app: the system log after {after}:\n{}",
        lines[lines.len().saturating_sub(120)..].join("\n")
    );
}

/// Prints everything that could tell why macOS did not run the login item: launchd's job, [`entry_facts`], every copy of
/// the app the system knows and the program's signature.
fn explain_login(why: &str) {
    println!("macos app: explaining the login item: {why}");
    let (loaded, job) = item_job();
    println!("macos app: launchctl print, loaded={loaded}:\n{job}");
    entry_facts(why);
    let (_, found) = run_tool(
        "/usr/bin/mdfind",
        &["kMDItemCFBundleIdentifier == 'dev.sucrose.Sucrose'"],
    );
    println!("macos app: bundles Spotlight knows:\n{found}");
    let (_, dump) = run_tool(LSREGISTER, &["-dump"]);
    let paths: BTreeSet<&str> = dump
        .lines()
        .filter(|line| line.contains("Sucrose.app"))
        .map(str::trim)
        .collect();
    println!("macos app: lines of LaunchServices that name Sucrose.app: {paths:#?}");
    let program = format!("{APP}/Contents/MacOS/sucrose");
    let (_, signed) = run_tool("/usr/bin/codesign", &["-d", "-vvv", &program]);
    println!("macos app: signature of the program:\n{signed}");
    let domain = format!("gui/{}", current_uid());
    let (_, disabled) = run_tool("/bin/launchctl", &["print-disabled", &domain]);
    let ours: Vec<&str> = disabled.lines().filter(|line| line.contains("sucrose")).collect();
    println!("macos app: labels of Sucrose that launchd holds disabled or enabled: {ours:?}");
    let (_, system) = run_tool("/usr/bin/sw_vers", &[]);
    println!("macos app: {system}");
}

/// How often the log says so far that a login start found the service, and that the file took the item's place.
#[derive(Debug, Clone, Copy)]
struct LoginLines {
    reached: usize,
    fell_back: usize,
}

fn login_lines(app: &AppUnderTest) -> LoginLines {
    let log = app.service_log();
    LoginLines {
        reached: log.matches(ALREADY_RUNS).count(),
        fell_back: log.matches(FELL_BACK).count(),
    }
}

/// What the new start entry did since `before`: `started-by-launchd` when the login start of the registration reached
/// the service, `fell-back-to-file` when the service put the file in the item's place, `file-at-once` when macOS did not
/// take the item, `neither` otherwise. While a login start is missing, what could explain it is printed (`explain`).
fn login_case(app: &AppUnderTest, before: LoginLines, explain: bool) -> &'static str {
    if app.agent_file().is_file() && !item_job().0 {
        return "file-at-once";
    }
    let look = || {
        let now = login_lines(app);
        if now.reached > before.reached {
            Ok("started-by-launchd")
        } else if now.fell_back > before.fell_back {
            Ok(FELL_BACK_CASE)
        } else {
            Err(app.service_log().lines().last().unwrap_or("an empty log").to_owned())
        }
    };
    if let Ok(case) = wait_seen("login start of launchd", 10, look) {
        return case;
    }
    if explain {
        explain_login("no login start 10 s after the registration");
    }
    match wait_seen("login start, or the file in the item's place", 60, look) {
        Ok(case) => case,
        Err(problem) => {
            println!("macos app: {problem}");
            "neither"
        }
    }
}

/// Waits until one start entry is left and says which: the job of the item where launchd started it (`case`), else the
/// file. A job that was taken back can be listed for a moment.
fn one_entry(app: &mut AppUnderTest, case: &str) -> &'static str {
    app.check(case != "neither", || {
        "the login item started nothing and no file took its place".to_owned()
    });
    let wanted_loaded = case == "started-by-launchd";
    let settled = wait_seen("one start entry", 15, || {
        match (item_job().0, app.agent_file().is_file()) {
            (loaded, file) if loaded != file && loaded == wanted_loaded => Ok(()),
            (loaded, file) => Err(format!("loaded={loaded} file={file}")),
        }
    });
    if let Err(problem) = settled {
        app.fail(format!("case {case}: {problem}"));
    }
    let entry = match (item_job().0, app.agent_file().is_file()) {
        (true, false) => "bundled",
        (false, true) => "file",
        (true, true) => "both",
        (false, false) => "none",
    };
    app.check(matches!(entry, "bundled" | "file"), || {
        format!("start entries: {entry}")
    });
    entry
}

/// How often a service has looked at the LaunchAgent file at its start, by the log.
fn file_looks(app: &AppUnderTest) -> usize {
    app.service_log().matches(FILE_SEEN).count()
}

/// Waits until the service that started last has looked at its start entries, the `looks`th look at the file in the log,
/// and checks that it left the file where it is. The line it logged about the file.
fn file_stays(app: &mut AppUnderTest, looks: usize, who: &str) -> Option<String> {
    let looked = wait_seen("look at the LaunchAgent file", 30, || {
        let log = app.service_log();
        let seen: Vec<&str> = log.lines().filter(|line| line.contains(FILE_SEEN)).collect();
        match seen.last() {
            Some(line) if seen.len() >= looks => Ok((*line).to_owned()),
            _ => Err(format!("{} of {looks} looks", seen.len())),
        }
    });
    let line = match looked {
        Ok(line) => {
            println!("macos app: {who} looked at the file: {line}");
            Some(line)
        }
        Err(problem) => {
            app.fail(format!("{who}: {problem}"));
            None
        }
    };
    // What it decided is done right after that line.
    thread::sleep(Duration::from_secs(2));
    let stays = app.agent_file().is_file();
    app.check(stays, || format!("{who} removed the LaunchAgent file"));
    line
}

/// Ends Sucrose and starts it by its start entry, as at a login: the file (`entry` is `file`) is loaded into launchd, the
/// item inside the app is started. The id of the service that came up; `None`, a failed proof, when none did.
fn start_by_entry(app: &mut AppUnderTest, entry: &str) -> Option<u32> {
    app.close();
    let session = format!("gui/{}", current_uid());
    let (started, said) = if entry == "file" {
        let agent = app.agent_file().to_string_lossy().into_owned();
        run_tool("/bin/launchctl", &["bootstrap", &session, &agent])
    } else {
        run_tool(
            "/bin/launchctl",
            &["kickstart", &format!("{session}/{BUNDLED_AGENT_LABEL}")],
        )
    };
    println!("macos app: the entry was started succeeded={started} {said}");
    app.check(started, || format!("launchctl could not start the entry: {said}"));
    let started_by_entry = wait_seen("Sucrose started by the entry", 60, || {
        match app.pids(Program::Service)[..] {
            [pid] => Ok(pid),
            _ => Err(format!("processes {:?}", bundle_processes())),
        }
    });
    let service = match started_by_entry {
        Ok(pid) => pid,
        Err(problem) => {
            app.fail(format!("the {entry} entry started nothing: {problem}"));
            explain_login("the entry started no Sucrose");
            return None;
        }
    };
    println!("macos app: the {entry} entry started Sucrose pid={service}");
    if let Err(problem) = app.wait_service_log("Sucrose was started, the login start ends", 30) {
        app.fail(problem);
    }
    // Nothing is selected, so this start shows the Portal, as every start of Sucrose does then.
    app.portal_window(30);
    app.end_portal();
    Some(service)
}

/// Prints what the service, its login starts and macOS said about the start entries, also when every proof holds.
fn print_login_lines(app: &AppUnderTest) {
    const ABOUT: [&str; 4] = [
        "start at login",
        "login item",
        "startup entr",
        "the command line is not understood",
    ];
    let log = app.service_log();
    let said: Vec<&str> = log
        .lines()
        .filter(|line| ABOUT.iter().any(|about| line.contains(about)))
        .collect();
    println!(
        "macos app: the service's lines about start at login:\n{}",
        said.join("\n")
    );
}

/// Turns startup off and waits until no start entry is left. The job of the file is one this test may have loaded, as a
/// login does; it stays loaded until it is booted out, and the file is what the next login reads.
fn startup_off(app: &mut AppUnderTest) {
    let info = set_startup(app, StartupMode::None);
    app.check(info.is_some_and(|info| info.mode == StartupMode::None), || {
        format!("the answer to startup off: {info:?}")
    });
    if launch_job(LAUNCH_AGENT_LABEL).0 {
        let job = format!("gui/{}/{LAUNCH_AGENT_LABEL}", current_uid());
        let (removed, said) = run_tool("/bin/launchctl", &["bootout", &job]);
        println!("macos app: bootout of the file's job succeeded={removed} {said}");
    }
    let agent = app.agent_file();
    if let Err(problem) = wait_seen("end of the start entry", 30, || {
        match (agent.is_file(), item_job().0, launch_job(LAUNCH_AGENT_LABEL).0) {
            (false, false, false) => Ok(()),
            (file, item, job) => Err(format!("file={file} item loaded={item} job of the file loaded={job}")),
        }
    }) {
        app.fail(problem);
    }
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn normal_startup_leaves_one_entry_and_no_second_sucrose() {
    let signature = env::var("SUCROSE_APP_SIGNATURE").unwrap_or_else(|_| "adhoc".to_owned());
    let mut app = AppUnderTest::new("normal_startup_leaves_one_entry_and_no_second_sucrose", evidence_dir());
    let (_, signed) = run_tool("/usr/bin/codesign", &["-d", "-vv", "-r-", APP]);
    println!("macos app: codesign of the app:\n{signed}");
    app.check((signature == "adhoc") == signed.contains("Signature=adhoc"), || {
        format!("the app is not signed as asked ({signature})")
    });
    let service = app.open_and_wait();
    end_the_portal_of_the_opening(&app);

    let before = login_lines(&app);
    let info = set_startup(&mut app, StartupMode::Normal);
    // Registering the item starts it at once. Either that login start reaches the service, or the service puts the file
    // in the item's place 30 s later (D-079): both mean that start at login is on.
    let case = login_case(&app, before, true);
    println!("macos app: login item case={case}");
    let entry = one_entry(&mut app, case);
    let (loaded, job) = item_job();
    println!("macos app: launchctl print, loaded={loaded}:\n{job}");
    println!(
        "macos app: login item signature={signature} entry={entry} disabled_by_os={} status={}",
        info.is_some_and(|info| info.disabled_by_os),
        kept_status(&app.service_log())
    );
    if entry == "file" {
        println!(
            "macos app: the LaunchAgent file:\n{}",
            fs::read_to_string(app.agent_file()).unwrap_or_else(|error| error.to_string())
        );
    }
    entry_facts("the registration");
    app.check(
        info.is_some_and(|info| info.mode == StartupMode::Normal && info.entry_present),
        || format!("the answer to Normal startup: {info:?}"),
    );
    let services = app.pids(Program::Service);
    app.check(services == [service], || {
        format!("services after startup on: {services:?}")
    });
    let portals = app.pids(Program::Portal);
    app.check(portals.is_empty(), || {
        format!("a Portal came up by itself: {portals:?}")
    });
    // The entry starts Sucrose when none runs, as at a login.
    let Some(again) = start_by_entry(&mut app, entry) else {
        app.passed();
        return;
    };
    if entry == "file" {
        // The service a login start made does not go back from the file to the item.
        file_stays(&mut app, 1, "the next service");
        entry_facts("the start by the file");
    }

    startup_off(&mut app);
    thread::sleep(Duration::from_secs(2));
    let services = app.pids(Program::Service);
    app.check(services == [again], || {
        format!("services after startup off: {services:?}")
    });
    if entry == "file" {
        startup_on_again(&mut app);
    }
    print_login_lines(&app);
    app.passed();
}

/// Where the file took the item's place: turning startup on again, in the service the file's login start made, tries the
/// item anew and it has to prove itself again; a file that takes its place again also outlives an ordinary start.
fn startup_on_again(app: &mut AppUnderTest) {
    let before = login_lines(app);
    let info = set_startup(app, StartupMode::Normal);
    app.check(
        info.is_some_and(|info| info.mode == StartupMode::Normal && info.entry_present),
        || format!("the answer to Normal startup again: {info:?}"),
    );
    let case = login_case(app, before, false);
    let entry = one_entry(app, case);
    println!("macos app: startup on again case={case} entry={entry}");
    app.close();
    app.open_and_wait();
    end_the_portal_of_the_opening(app);
    if entry == "file" {
        file_stays(app, 2, "a service a person opened");
    }
    startup_off(app);
}

/// An argument `sucrose` does not know: it logs that nothing was started and ends with code 64.
const UNKNOWN_ARGUMENT: &str = "--not-an-argument";

/// How the test makes a login item that macOS takes and that starts no Sucrose. Sucrose itself is not told of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeadItem {
    /// The app with one word of its LaunchAgent changed and signed again: launchd runs `sucrose` with
    /// [`UNKNOWN_ARGUMENT`].
    UnknownArgument,
    /// The app as it was, its program without the permission to run while the item is registered. The signature does not
    /// cover a file's mode, and the service runs already. Whether macOS takes an item it cannot run is not known, so this
    /// is the second way.
    NoPermission,
}

impl DeadItem {
    /// Lets launchd run the program again, or not, where this way works by the program's permission.
    fn may_run(self, may: bool) {
        if self == Self::NoPermission {
            let program = format!("{APP}/Contents/MacOS/sucrose");
            let (changed, said) = run_tool("/bin/chmod", &[if may { "a+x" } else { "a-x" }, &program]);
            println!("macos app: the program may run={may} changed={changed} {said}");
        }
    }
}

/// Copies the bundle `from` to `to` with the modes of its files and without extended attributes, some of which codesign
/// refuses.
fn copy_bundle(from: &Path, to: &Path) -> Result<(), String> {
    let (copied, said) = run_tool("/bin/cp", &["-RpX", &from.to_string_lossy(), &to.to_string_lossy()]);
    if copied {
        Ok(())
    } else {
        Err(format!("cannot copy {}: {said}", from.display()))
    }
}

/// Changes the word the LaunchAgent of the bundle `app` passes to `sucrose` into [`UNKNOWN_ARGUMENT`] and signs the bundle
/// again. The programs and libraries in it keep their signatures; the bundle's own covers the LaunchAgent.
fn make_the_item_start_nothing(app: &Path) -> Result<(), String> {
    let agent = app
        .join("Contents")
        .join("Library")
        .join("LaunchAgents")
        .join(BUNDLED_AGENT_FILE);
    let text = fs::read_to_string(&agent).map_err(|error| format!("cannot read the LaunchAgent: {error}"))?;
    let [known, unknown] = [LOGIN_FLAG, UNKNOWN_ARGUMENT].map(|word| format!("<string>{word}</string>"));
    if text.matches(&known).count() != 1 {
        return Err(format!("the LaunchAgent does not name {LOGIN_FLAG} once:\n{text}"));
    }
    fs::write(&agent, text.replace(&known, &unknown))
        .map_err(|error| format!("cannot write the LaunchAgent: {error}"))?;
    let app = app.to_string_lossy();
    for args in [
        &["--force", "--timestamp=none", "--sign", "-", &*app][..],
        &["--verify", "--deep", "--strict", &*app],
    ] {
        let (done, said) = run_tool("/usr/bin/codesign", args);
        if !done {
            return Err(format!("codesign {args:?}: {said}"));
        }
    }
    Ok(())
}

/// [`APP`] as the steps before left it: a copy is kept, and put back when this is dropped, so that a test can put a
/// changed one in its place.
struct InstalledApp {
    /// A folder of the test's own below the temporary folder.
    folder: PathBuf,
}

impl InstalledApp {
    /// Keeps the copy, in a folder whose name does not end in `.app`: the system goes on knowing one Sucrose.app.
    fn keep() -> Self {
        refuse_outside_ci();
        let folder = env::temp_dir().join("sucrose-app-test-bundle");
        // What a run that was ended may have left.
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("the folder of the kept app can be made");
        if let Err(problem) = copy_bundle(Path::new(APP), &folder.join("kept")) {
            panic!("{problem}");
        }
        Self { folder }
    }

    /// Puts a copy of the kept app, after `change`, in the place of [`APP`], the way rust.yml puts it there: the old one
    /// goes first, because macOS ends a program whose file was overwritten in place, and the new one is moved.
    fn install(&self, change: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
        let next = self.folder.join("Sucrose.app");
        // One that could not be moved.
        let _ = fs::remove_dir_all(&next);
        copy_bundle(&self.folder.join("kept"), &next)?;
        change(&next)?;
        let (removed, said) = run_tool("/bin/rm", &["-rf", APP]);
        if !removed {
            return Err(format!("cannot remove {APP}: {said}"));
        }
        let (moved, said) = run_tool("/bin/mv", &[&next.to_string_lossy(), APP]);
        if moved {
            Ok(())
        } else {
            Err(format!("cannot move the app to {APP}: {said}"))
        }
    }
}

impl Drop for InstalledApp {
    fn drop(&mut self) {
        let back = self.install(|_| Ok(()));
        let (valid, said) = run_tool("/usr/bin/codesign", &["--verify", "--deep", "--strict", APP]);
        let (registered, _) = run_tool(LSREGISTER, &["-f", APP]);
        println!(
            "macos app: the app from before is back={back:?} signature valid={valid} registered={registered} {said}"
        );
        if let Err(error) = fs::remove_dir_all(&self.folder) {
            println!("macos app: cannot remove {}: {error}", self.folder.display());
        }
    }
}

/// Turns Normal startup on while the item starts nothing, and says what came of it: the [`login_case`], and whether
/// macOS turned the item off.
fn register_dead(app: &mut AppUnderTest, dead: DeadItem, explain: bool) -> (&'static str, bool) {
    dead.may_run(false);
    let before = login_lines(app);
    let info = set_startup(app, StartupMode::Normal);
    app.check(
        info.is_some_and(|info| info.mode == StartupMode::Normal && info.entry_present),
        || format!("the answer to Normal startup: {info:?}"),
    );
    let case = login_case(app, before, explain);
    dead.may_run(true);
    (case, info.is_some_and(|info| info.disabled_by_os))
}

/// What came of one way to force the fallback.
enum Forced {
    /// The service put the file in the item's place: the app as it runs then, and the id of the service.
    FellBack(AppUnderTest, u32),
    /// The app could not be made or opened, macOS did not take the item, or it started Sucrose after all: this way proves
    /// nothing about the fallback.
    Missed(String),
    /// macOS took the item, no login start came and no file took its place.
    Broken(String),
}

/// Opens the app with an item that starts nothing, turns Normal startup on and waits for the file.
fn force_the_fallback(installed: &InstalledApp, dead: DeadItem) -> Forced {
    let made = match dead {
        DeadItem::UnknownArgument => installed.install(make_the_item_start_nothing),
        DeadItem::NoPermission => installed.install(|_| Ok(())),
    };
    if let Err(problem) = made {
        return Forced::Missed(format!("{dead:?}: {problem}"));
    }
    let mut app = AppUnderTest::new("a_login_item_that_starts_nothing_gives_way_to_the_file", evidence_dir());
    let service = app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    // An item a failed test left registered would not count as new. The log is waited for, not the answer: what the
    // service read about its entry at its start names the mode None too.
    let _ = set_startup(&mut app, StartupMode::None);
    if let Err(problem) = app.wait_service_log("startup entries removed", 30) {
        println!("macos app: {problem}");
    }

    let (case, turned_off) = register_dead(&mut app, dead, true);
    println!("macos app: forced fallback way={dead:?} case={case} turned off by macOS={turned_off}");
    if case == FELL_BACK_CASE {
        return Forced::FellBack(app, service);
    }
    explain_login("the fallback was not forced");
    print_login_lines(&app);
    startup_off(&mut app);
    let what = format!("{dead:?}: case={case} turned off by macOS={turned_off}");
    if case == "neither" && !turned_off {
        Forced::Broken(what)
    } else {
        Forced::Missed(what)
    }
}

/// The word after `name` on a line of the log, `?` without one.
fn word_after<'a>(line: &'a str, name: &str) -> &'a str {
    line.split(name)
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or("?")
}

/// Checks that the marked file is the one start entry, after `what`.
fn the_marked_file_is_the_entry(app: &mut AppUnderTest, what: &str) {
    let entry = one_entry(app, FELL_BACK_CASE);
    let marked = entry_stands_in(&app.home);
    println!("macos app: after {what}: entry={entry} marked={marked}");
    app.check(entry == "file" && marked, || {
        format!("after {what} the marked file is not the entry: entry={entry} marked={marked}")
    });
}

/// Checks the line a service logged about the file at its start: it knew the stand-in and how it was started, and it
/// left the file alone. What macOS said about the item beside the file, which only a Mac can tell, is answered.
fn left_the_stand_in(app: &mut AppUnderTest, line: Option<&str>, from_login: bool) -> String {
    let line = line.unwrap_or_default();
    for fact in [
        "stands_in=true",
        if from_login {
            "from_login=true"
        } else {
            "from_login=false"
        },
        "repair=Nothing",
    ] {
        app.check(line.contains(fact), || {
            format!("the service's line about the file has no {fact}: {line}")
        });
    }
    word_after(line, " status=").to_owned()
}

/// Everything D-079 promises once the file took the item's place. `service` is the service that wrote the file.
fn the_file_stands_in(app: &mut AppUnderTest, dead: DeadItem, service: u32) {
    the_marked_file_is_the_entry(app, "the fallback");
    let log = app.service_log();
    let fell_back = log.lines().rfind(|line| line.contains(FELL_BACK)).unwrap_or_default();
    println!("macos app: the service fell back: {fell_back}");
    let status_now = word_after(fell_back, " status_now=");
    println!(
        "macos app: the LaunchAgent file:\n{}",
        fs::read_to_string(app.agent_file()).unwrap_or_else(|error| error.to_string())
    );
    entry_facts("the forced fallback");
    let (services, portals) = (app.pids(Program::Service), app.pids(Program::Portal));
    app.check(services == [service] && portals.is_empty(), || {
        format!("after the fallback: services {services:?}, wanted {service}, Portals {portals:?}")
    });

    // The next login: the service the file starts leaves the file.
    let looks = file_looks(app) + 1;
    let Some(by_file) = start_by_entry(app, "file") else {
        return;
    };
    let line = file_stays(app, looks, "the service the file's login start made");
    let at_login = left_the_stand_in(app, line.as_deref(), true);
    entry_facts("the start by the file");

    // Off, and on again in that service: the item has to prove itself anew, and it starts nothing still.
    startup_off(app);
    let (case, _) = register_dead(app, dead, false);
    println!("macos app: forced fallback, startup on again case={case}");
    app.check(case == FELL_BACK_CASE, || {
        format!("startup on again with an item that starts nothing: case={case}")
    });
    the_marked_file_is_the_entry(app, "startup on again");
    let services = app.pids(Program::Service);
    app.check(services == [by_file], || {
        format!("after startup off and on: services {services:?}, wanted {by_file}")
    });

    // An ordinary start leaves the file too, and startup off removes it.
    let looks = file_looks(app) + 1;
    app.close();
    let opened = open_without_portal(app);
    let line = file_stays(app, looks, "a service a person opened");
    let at_open = left_the_stand_in(app, line.as_deref(), false);
    startup_off(app);
    let services = app.pids(Program::Service);
    app.check(services == [opened], || {
        format!("after startup off: services {services:?}, wanted {opened}")
    });
    print_login_lines(app);
    println!(
        "macos app: forced fallback status of the item beside the file: after the fallback={status_now} at the file's \
         login start={at_login} at an ordinary start={at_open}; SMAppServiceErrorDomain lines={}",
        app.service_log().matches("SMAppServiceErrorDomain").count()
    );
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn a_login_item_that_starts_nothing_gives_way_to_the_file() {
    // Declared first, so the app from before comes back after Sucrose was ended, also when a proof fails.
    let installed = InstalledApp::keep();
    let (mut missed, mut broken) = (Vec::new(), Vec::new());
    for dead in [DeadItem::UnknownArgument, DeadItem::NoPermission] {
        // An app that does not open leaves the other way to try. A proof that fails after the fallback does not.
        let forced = panic::catch_unwind(AssertUnwindSafe(|| force_the_fallback(&installed, dead)))
            .unwrap_or_else(|_| Forced::Missed(format!("{dead:?}: it panicked before the fallback")));
        match forced {
            Forced::FellBack(mut app, service) => {
                println!("macos app: the ways that did not force it: {missed:?}");
                the_file_stands_in(&mut app, dead, service);
                app.check(broken.is_empty(), || {
                    format!("no file took the item's place: {broken:?}")
                });
                app.passed();
                return;
            }
            Forced::Missed(why) => missed.push(why),
            Forced::Broken(why) => broken.push(why),
        }
    }
    panic!(
        "the fallback did not run, so nothing about it is proven here: not forced {missed:#?}, no file in the item's \
         place {broken:#?}"
    );
}

/// Finder's preference for the desktop icons, `None` while it is not set.
fn create_desktop() -> Option<String> {
    let (read, value) = run_tool("/usr/bin/defaults", &["read", "com.apple.finder", "CreateDesktop"]);
    read.then_some(value)
}

/// The process id of Finder.
fn finder_pid() -> Option<u32> {
    let (_, listed) = run_tool("/usr/bin/pgrep", &["-x", "Finder"]);
    listed.lines().next()?.trim().parse().ok()
}

/// What Finder had before the test: given back when this is dropped, so that a failed run does not leave the icons
/// hidden for the steps after it.
struct FinderAsItWas(Option<String>);

impl Drop for FinderAsItWas {
    fn drop(&mut self) {
        if create_desktop() == self.0 {
            return;
        }
        println!(
            "macos app: the test left CreateDesktop changed, putting back {:?}",
            self.0
        );
        let shown = match self.0.as_deref() {
            None => None,
            Some(value) => Some(if value == "0" { "false" } else { "true" }),
        };
        match shown {
            None => run_tool("/usr/bin/defaults", &["delete", "com.apple.finder", "CreateDesktop"]),
            Some(value) => run_tool(
                "/usr/bin/defaults",
                &["write", "com.apple.finder", "CreateDesktop", "-bool", value],
            ),
        };
        run_tool("/usr/bin/killall", &["Finder"]);
    }
}

/// A file of the test's own, so that the desktop has an icon to hide; removed when dropped.
struct DesktopIcon(PathBuf);

impl Drop for DesktopIcon {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) {
            println!("macos app: cannot remove the desktop file of the test: {error}");
        }
    }
}

/// Whether the state file holds a value of Finder to give back.
fn holds_icons_value(app: &AppUnderTest) -> bool {
    fs::read(app.data.join("Desktop").join("State.json"))
        .ok()
        .and_then(|text| serde_json::from_slice::<Value>(&text).ok())
        .is_some_and(|state| state.get("icons_previous").is_some())
}

/// Whether the session is locked, as the I/O registry tells.
fn session_locked() -> &'static str {
    let (_, root) = run_tool("/usr/sbin/ioreg", &["-n", "Root", "-d1"]);
    match root.lines().find(|line| line.contains("IOConsoleLocked")) {
        Some(line) if line.ends_with("Yes") => "yes",
        Some(line) if line.ends_with("No") => "no",
        _ => "unknown",
    }
}

/// Waits for a Finder that is not `before`.
fn finder_restarted(app: &mut AppUnderTest, before: Option<u32>, after: &str) {
    if let Err(problem) = wait_seen(&format!("new Finder after {after}"), 20, || match finder_pid() {
        Some(pid) if Some(pid) != before => Ok(()),
        pid => Err(format!("Finder {pid:?}, before {before:?}")),
    }) {
        app.fail(problem);
    }
}

/// Shows or hides the icons as the Portal does, and checks Finder's preference and its restart. `wanted` is the value
/// the preference has to have afterwards.
fn set_icons(app: &mut AppUnderTest, visible: bool, wanted: Option<&str>) {
    let finder = finder_pid();
    let asked = Instant::now();
    let answer = app.session(
        &format!("SetDesktopIcons({visible})"),
        Some(PortalRequest::SetDesktopIcons(visible)),
        |event| matches!(event, PortalEvent::DesktopIcons { .. }),
    );
    let ms = asked.elapsed().as_millis();
    match answer {
        Ok(events) => {
            let held = matches!(
                events.last(),
                Some(PortalEvent::DesktopIcons { visible: Some(shown), failed: false }) if *shown == visible
            );
            app.check(held, || {
                format!("SetDesktopIcons({visible}) answered {:?}", events.last())
            });
        }
        Err(problem) => app.fail(problem),
    }
    let value = create_desktop();
    app.check(value.as_deref() == wanted, || {
        format!("CreateDesktop after SetDesktopIcons({visible}) is {value:?}, wanted {wanted:?}")
    });
    finder_restarted(app, finder, "the toggle");
    println!("macos app: finder restart ms={ms}");
}

/// Waits for the value from before and a new Finder once Sucrose ended by `way`.
fn given_back(app: &mut AppUnderTest, before: Option<&str>, finder: Option<u32>, way: &str) {
    let value = create_desktop();
    app.check(value.as_deref() == before, || {
        format!("CreateDesktop after {way} is {value:?}, before it was {before:?}")
    });
    finder_restarted(app, finder, way);
    let held = holds_icons_value(app);
    app.check(!held, || {
        format!("the state file still holds Finder's value after {way}")
    });
    let late = app.service_log().contains("the desktop was not put back in time");
    app.check(!late, || {
        format!("the exit did not wait for Finder to be put back after {way}")
    });
}

/// Opens the app and ends the Portal its opening shows.
fn open_without_portal(app: &mut AppUnderTest) -> u32 {
    let service = app.open_and_wait();
    end_the_portal_of_the_opening(app);
    service
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn hidden_icons_come_back_on_toggle_quit_and_after_a_kill() {
    const HIDDEN: Option<&str> = Some("0");
    // Declared first, so dropped after the app was ended.
    let _finder = FinderAsItWas(create_desktop());
    let mut app = AppUnderTest::new("hidden_icons_come_back_on_toggle_quit_and_after_a_kill", evidence_dir());
    let before = create_desktop();
    let before = before.as_deref();
    println!(
        "macos app: CreateDesktop before={before:?} session locked={}",
        session_locked()
    );
    let icon = DesktopIcon(app.home.join("Desktop").join("Sucrose app test.txt"));
    // macOS may keep the Desktop folder closed to the runner; the toggle is proven without the icon.
    if let Err(error) = fs::write(&icon.0, b"a desktop icon of the app test") {
        println!("macos app: no file on the desktop: {error}");
    }

    // The toggle.
    open_without_portal(&mut app);
    app.screenshot("icons-shown.png");
    set_icons(&mut app, false, HIDDEN);
    app.screenshot("icons-hidden.png");
    set_icons(&mut app, true, before);

    // Quit.
    set_icons(&mut app, false, HIDDEN);
    let finder = finder_pid();
    app.close();
    given_back(&mut app, before, finder, "quit");

    // SIGTERM, as launchd and `kill` send it.
    let service = open_without_portal(&mut app);
    set_icons(&mut app, false, HIDDEN);
    let finder = finder_pid();
    send_signal(service, "-TERM");
    if let Err(problem) = app.wait_all_gone(30) {
        app.fail(format!("after SIGTERM: {problem}"));
    }
    given_back(&mut app, before, finder, "SIGTERM");

    // A kill: the value from before is kept for the next service.
    let service = open_without_portal(&mut app);
    set_icons(&mut app, false, HIDDEN);
    send_signal(service, "-9");
    if let Err(problem) = app.wait_all_gone(20) {
        app.fail(format!("after the kill: {problem}"));
    }
    let (value, held) = (create_desktop(), holds_icons_value(&app));
    app.check(value.as_deref() == HIDDEN && held, || {
        format!("after the kill CreateDesktop is {value:?} and the state file holds a value: {held}")
    });
    open_without_portal(&mut app);
    if let Err(problem) = app.wait_service_log("the desktop icons are still hidden, the value from before is kept", 20)
    {
        app.fail(problem);
    }
    let (value, held) = (create_desktop(), holds_icons_value(&app));
    app.check(value.as_deref() == HIDDEN && held, || {
        format!("after the next start CreateDesktop is {value:?} and the state file holds a value: {held}")
    });
    let finder = finder_pid();
    app.close();
    given_back(&mut app, before, finder, "quit after a kill");
    app.passed();
}

/// The desktop picture of the first display and what the library says about it, as the fixture reads them.
fn desktop_picture(fixture: &mut Fixture) -> (String, PathBuf) {
    let answer = fixture.expect("picture get", "picture ");
    // Two facts and then the path, which can hold spaces.
    let mut words = answer.splitn(3, ' ');
    let mut word = || words.next().unwrap_or_default().to_owned();
    let facts = format!("{} {}", word(), word());
    (facts, PathBuf::from(word()))
}

/// Waits until the desktop picture's path is one `wanted` accepts.
fn wait_picture(fixture: &mut Fixture, what: &str, wanted: impl Fn(&Path) -> bool) -> Result<PathBuf, String> {
    wait_seen(what, 30, || {
        let (_, path) = desktop_picture(fixture);
        if wanted(&path) {
            Ok(path)
        } else {
            thread::sleep(Duration::from_secs(1));
            Err(path.display().to_string())
        }
    })
}

/// Switches Background Image as the Wallpaper page does.
fn set_background_image(app: &mut AppUnderTest, on: bool) {
    let answer = app.session(
        &format!("Background Image {on}"),
        Some(PortalRequest::Change(SettingChange::WallpaperBackgroundImage(on))),
        |event| {
            matches!(
                event,
                PortalEvent::Changed(SettingChange::WallpaperBackgroundImage(_))
                    | PortalEvent::Rejected { .. }
                    | PortalEvent::BackgroundImageFailed
            )
        },
    );
    match answer {
        Ok(events) => {
            let taken = matches!(
                events.last(),
                Some(PortalEvent::Changed(SettingChange::WallpaperBackgroundImage(value))) if *value == on
            );
            app.check(taken, || format!("Background Image {on} answered {:?}", events.last()));
        }
        Err(problem) => app.fail(problem),
    }
}

/// A folder the test made below the home folder; removed with what is in it when dropped.
struct OwnFolder(PathBuf);

impl Drop for OwnFolder {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            println!("macos app: cannot remove {}: {error}", self.0.display());
        }
    }
}

/// Turns Background Image on and waits for a copy of Sucrose's own on the desktop, or off and waits for `before`.
fn background_image(app: &mut AppUnderTest, fixture: &mut Fixture, on: bool, before: &Path) {
    set_background_image(app, on);
    let copies = app.data.join("Desktop");
    let waited = if on {
        wait_picture(fixture, "copy of Sucrose on the desktop", |path| {
            path.starts_with(&copies)
        })
    } else {
        wait_picture(fixture, "picture from before", |path| path == before)
    };
    match waited {
        Ok(path) => println!("macos app: Background Image {on}: the desktop shows {}", path.display()),
        Err(problem) => {
            println!(
                "macos app: Background Image {on}: session locked={}, the folder of the copies:\n{}\nState.json: {}",
                session_locked(),
                listing(&copies),
                fs::read_to_string(copies.join("State.json")).unwrap_or_else(|error| error.to_string())
            );
            app.fail(problem);
        }
    }
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn the_desktop_picture_is_set_and_comes_back_after_a_kill() {
    const PICTURE_SET: &str = "a picture was set on the open Space";
    let mut fixture = Fixture::start();
    let (facts, original) = desktop_picture(&mut fixture);
    println!(
        "macos app: desktop picture of the runner={} {facts} session locked={}",
        original.display(),
        session_locked()
    );
    let mut app = AppUnderTest::new("the_desktop_picture_is_set_and_comes_back_after_a_kill", evidence_dir());

    // A plain picture file of the test's own, in a folder of its own (a runner image can lack ~/Pictures): macOS brings
    // such a path back, which it does not for its default.
    let pictures = OwnFolder(app.home.join("sucrose-app-test-pictures"));
    fs::create_dir_all(&pictures.0).expect("the folder of the plain picture can be made");
    let plain = pictures.0.join("plain.png");
    image::RgbImage::from_pixel(640, 400, image::Rgb([160, 40, 40]))
        .save(&plain)
        .expect("the plain picture can be written");
    fixture.send(&format!("picture set {}", plain.display()));
    if let Err(problem) = wait_picture(&mut fixture, "plain picture of the test", |path| path == plain) {
        // Nothing of Sucrose has run yet: the image takes no picture, as the probe saw on macos-26-intel (06-PROBE.md,
        // `b_desktop_picture`). The test ends without failing and without its "passed" line.
        println!(
            "macos app: this image does not take a desktop picture: {problem}; session locked={}",
            session_locked()
        );
        println!("macos app: not proven here: the_desktop_picture_is_set_and_comes_back_after_a_kill");
        let (_, system) = run_tool("/usr/bin/sw_vers", &[]);
        println!("macos app: {system}");
        println!("macos app: displays {:?}", fixture.displays());
        println!("macos app: the fixture said {:?}", fixture.notes());
        app.screenshot("picture-not-taken.png");
        // Asked back all the same: a set can take effect late.
        fixture.send(&format!("picture set {}", original.display()));
        return;
    }
    let (facts, before) = desktop_picture(&mut fixture);
    println!("macos app: picture before Sucrose={} {facts}", before.display());

    open_without_portal(&mut app);
    use_the_theme(&mut app);
    background_image(&mut app, &mut fixture, true, &before);
    app.screenshot("picture-set.png");
    let converted = app
        .data
        .join("Cache")
        .join("Wallpaper")
        .join(format!("{APP_THEME}.png"));
    println!("macos app: cache written under the data folder={}", converted.is_file());
    app.check(converted.is_file(), || {
        format!("no converted picture at {}", converted.display())
    });
    background_image(&mut app, &mut fixture, false, &before);

    // A kill between the set and the give-back loses nothing.
    background_image(&mut app, &mut fixture, true, &before);
    let service = app.wait_service();
    send_signal(service, "-9");
    if let Err(problem) = app.wait_all_gone(20) {
        app.fail(format!("after the kill: {problem}"));
        app.end_all();
    }
    // Background Image is still on, so the next service sets a copy again: a line of its own, after the ones so far.
    let set = app.service_log().matches(PICTURE_SET).count();
    app.open_and_wait();
    app.end_portal();
    if let Err(problem) = wait_seen("set of the next service", 30, || {
        let now = app.service_log().matches(PICTURE_SET).count();
        if now > set { Ok(()) } else { Err(format!("{now} lines")) }
    }) {
        app.fail(problem);
    }
    background_image(&mut app, &mut fixture, false, &before);
    app.screenshot("picture-back.png");
    app.close();

    fixture.send(&format!("picture set {}", original.display()));
    let given_back = wait_picture(&mut fixture, "runner's own picture", |path| path == original);
    println!("macos app: the runner's picture given back={given_back:?}");
    app.passed();
}

/// Every file of `folder` with its times, one per line.
fn listing(folder: &Path) -> String {
    let Ok(entries) = fs::read_dir(folder) else {
        return format!("cannot read {}", folder.display());
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| match fs::symlink_metadata(entry.path()) {
            Ok(found) => format!(
                "{} inode={} accessed={} modified={} changed={} created={:?}",
                entry.file_name().to_string_lossy(),
                found.ino(),
                found.atime(),
                found.mtime(),
                found.ctime(),
                found
                    .created()
                    .ok()
                    .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|time| time.as_secs())
            ),
            Err(error) => format!("{}: {error}", entry.file_name().to_string_lossy()),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The files of `folder` with the extension `extension`.
fn files_with(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect()
}

/// Sets the access and modification time of `path` ten days back, as `touch -h -t` does.
fn age_ten_days(app: &mut AppUnderTest, path: &Path) {
    let (_, stamp) = run_tool("/bin/date", &["-v-10d", "+%Y%m%d%H%M"]);
    let (set, said) = run_tool("/usr/bin/touch", &["-h", "-t", &stamp, &path.to_string_lossy()]);
    app.check(set, || format!("touch -h -t {stamp}: {said}"));
}

/// The step, the folder's files, the service and the end of its log: what explains a failed cleaning run.
fn explain(app: &AppUnderTest, step: &str, folder: &Path) {
    let log = app.service_log();
    let lines: Vec<&str> = log.lines().collect();
    println!(
        "macos app: temp cleaning, {step}: services {:?}\n{}\n{}",
        app.pids(Program::Service),
        listing(folder),
        lines[lines.len().saturating_sub(40)..].join("\n")
    );
}

#[test]
#[ignore = "changes the Mac it runs on; rust.yml runs it on the macOS runners"]
fn the_temp_cleaning_leaves_the_service_reachable() {
    const JOB: &str = "system/com.apple.bsd.dirhelper";
    let mut app = AppUnderTest::new("the_temp_cleaning_leaves_the_service_reachable", evidence_dir());
    let folder = user_temp_dir().join(format!("sucrose-{}", current_uid()));
    for path in ["lock", "sock"].iter().flat_map(|kind| files_with(&folder, kind)) {
        if let Err(error) = fs::remove_file(&path) {
            println!("macos app: cannot remove {}: {error}", path.display());
        }
    }

    // 1. One run of the app leaves its lock file, which stays by design.
    open_without_portal(&mut app);
    app.close();
    let locks = files_with(&folder, "lock");
    println!("macos app: temp cleaning, after one run:\n{}", listing(&folder));
    let [lock] = locks.as_slice() else {
        explain(&app, "step 1", &folder);
        app.fail(format!("lock files: {locks:?}"));
        app.passed();
        return;
    };

    // 2. While no service runs, the lock file gets old.
    age_ten_days(&mut app, lock);

    // 3. Only the service's own check renews it: opening and locking a file changes no time. The bind gives the socket
    //    one creation and modification time, the check comes 5 s after the start.
    open_without_portal(&mut app);
    let renewed = wait_seen("renewed endpoint files", 60, || {
        let lock_age = fs::metadata(lock)
            .and_then(|found| found.modified())
            .ok()
            .and_then(|time| time.elapsed().ok())
            .ok_or("no lock file")?;
        let sockets = files_with(&folder, "sock");
        let socket = sockets.first().ok_or("no socket")?;
        let found = fs::symlink_metadata(socket).map_err(|error| error.to_string())?;
        let since_bind = match (found.modified(), found.created()) {
            (Ok(modified), Ok(created)) => modified.duration_since(created).unwrap_or_default(),
            _ => return Err("the socket has no times".to_owned()),
        };
        if lock_age < Duration::from_secs(120) && since_bind >= Duration::from_secs(3) {
            Ok(socket.clone())
        } else {
            Err(format!(
                "lock aged {lock_age:?}, socket modified {since_bind:?} after its creation"
            ))
        }
    });
    let socket = match renewed {
        Ok(socket) => socket,
        Err(problem) => {
            explain(&app, "step 3", &folder);
            app.fail(problem);
            app.passed();
            return;
        }
    };

    // 4. The job that cleans the temporary folder, with an old plain file beside the folder to show what it did.
    let control = user_temp_dir().join("sucrose-app-test-control");
    fs::write(&control, b"an old plain file").expect("the control file can be written");
    age_ten_days(&mut app, &control);
    let inode = fs::symlink_metadata(&socket).map(|found| found.ino()).ok();
    // Only ever on a CI runner: AppUnderTest was made, and `-n` never asks for a password.
    let (kicked, said) = run_tool("/usr/bin/sudo", &["-n", "/bin/launchctl", "kickstart", "-k", JOB]);
    app.check(kicked, || format!("the cleaning job was not started: {said}"));
    // The job stays loaded after it cleaned (06-PROBE.md, `b_dirhelper`), so its work is waited for: the control file
    // gone, or about the time the probe gave it.
    let cleaned = wait_seen("removal of the old control file", 30, || {
        if control.exists() {
            Err("the control file is there".to_owned())
        } else {
            Ok(())
        }
    });
    thread::sleep(Duration::from_secs(5));
    let (_, job) = run_tool("/usr/bin/sudo", &["-n", "/bin/launchctl", "print", JOB]);
    let state: Vec<&str> = job
        .lines()
        .filter(|line| line.contains("state =") || line.contains("runs =") || line.contains("last exit code"))
        .map(str::trim)
        .collect();
    println!("macos app: temp cleaning job: {state:?} cleaned={cleaned:?}");
    println!(
        "macos app: temp cleaning removed the old control file={}",
        if control.exists() { "no" } else { "yes" }
    );
    if control.exists()
        && let Err(error) = fs::remove_file(&control)
    {
        println!("macos app: cannot remove the control file: {error}");
    }
    let now = fs::symlink_metadata(&socket).map(|found| found.ino()).ok();
    let welcomed = app.session("a client after the cleaning", None, |_| true);
    let reachable = now == inode && inode.is_some() && welcomed.is_ok();
    if !reachable {
        explain(&app, "step 4", &folder);
    }
    app.check(reachable, || {
        format!(
            "socket inode before {inode:?}, after {now:?}; client: {:?}",
            welcomed.err()
        )
    });
    app.passed();
}

// The sound of the Mac (06-62). The two tests with a permission row run only in the step of rust.yml that writes the row
// (their names carry _refused_ and _allowed_, which the run of the whole file skips); no test writes, changes or removes
// a row. What differs on a Mac: the app is opened by macOS and reads its own row (06-PROBE.md d_tcc_client names it by
// its bundle id), macOS tells a running program nothing new after a row changed (d_preflight_live `stale`), so rust.yml
// starts the permission service anew between the two, and CEF draws in software, so its page can take long to come. The
// tone is `afplay`'s, another program; the log lines and the page's values are printed, never what a media session says.

/// The web theme of the fixtures whose page keeps every Audio group it is handed in `window.__calls`.
const AUDIO_THEME: &str = "audio";

/// What the page was handed last: how many Audio groups so far, the length of each of its three spectra, the highest
/// band of them and its keys, without the values a media session filled in.
const LAST_AUDIO: &str = "(() => { const calls = window.__calls || []; if (!calls.length) { return null; } \
    const audio = calls[calls.length - 1].payload; const bands = [audio.Data, audio.DataLeft, audio.DataRight]; \
    return { calls: calls.length, lengths: bands.map((band) => band.length), \
    highest: Math.max(0, ...bands.flat()), keys: Object.keys(audio) }; })()";

/// Every key of the Audio group beside the three spectra. `State` belongs to the media session, whose values are not
/// asserted: the runner may or may not count `afplay` as one.
const MEDIA_KEYS: [&str; 24] = [
    "State",
    "Title",
    "Artist",
    "Subtitle",
    "AlbumTitle",
    "AlbumArtist",
    "SourceAppId",
    "TrackNumber",
    "MediaType",
    "PlaybackRate",
    "PropsValid",
    "RepeatMode",
    "ShuffleEnabled",
    "PlaybackMode",
    "AlbumTrackCount",
    "ThumbnailString",
    "PlaybackState",
    "EndTime",
    "Position",
    "StartTime",
    "LastPlayingFileTime",
    "PositionSetFileTime",
    "MaxSeekTime",
    "MinSeekTime",
];

/// How long the app, its renderer and the CEF page may take on a hosted Mac that draws in software, in seconds.
const AUDIO_PAGE_LIMIT: u64 = 120;

/// The programs that show macOS's questions (as `macos_engines.rs` looks for them).
const QUESTION_OWNERS: [&str; 3] = ["SecurityAgent", "CoreAuthUI", "UserNotificationCenter"];

/// Writes `engine` as the Engine settings of the app, which is not running yet.
fn set_engine(app: &AppUnderTest, engine: Value) {
    let path = app.data.join("Setting").join("Sucrose.json");
    let mut settings: Value =
        serde_json::from_slice(&fs::read(&path).expect("the seeded settings")).expect("the settings are JSON");
    settings["Engine"] = engine;
    fs::write(
        &path,
        serde_json::to_vec_pretty(&settings).expect("the settings encode"),
    )
    .expect("the settings can be written");
}

/// The app with the Web theme `theme` of the fixtures in its library and `engine` as the Engine settings.
fn web_theme_app(test: &'static str, theme: &str, engine: Value) -> AppUnderTest {
    let app = AppUnderTest::new(test, evidence_dir());
    set_engine(&app, engine);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("web-themes")
        .join(theme);
    let folder = app.data.join("Library").join(theme);
    fs::create_dir_all(&folder).expect("the theme folder can be made");
    for entry in fs::read_dir(&fixture).expect("the fixture theme") {
        let entry = entry.expect("a file of the fixture theme");
        fs::copy(entry.path(), folder.join(entry.file_name())).expect("the fixture theme can be copied");
    }
    app
}

/// The app with the audio theme in its library, set to play Web themes with CEF behind a free developer port; the port,
/// and a tone file of ten minutes, more than a test lasts.
fn audio_app(test: &'static str) -> (AppUnderTest, u16, PathBuf) {
    let port = free_developer_port();
    let engine = json!({ "Web": "CefSharpLive", "DeveloperPort": port });
    let app = web_theme_app(test, AUDIO_THEME, engine);
    let wav = app.data.join("tone.wav");
    write_tone_wav(&wav, 600);
    (app, port, wav)
}

/// What the Audio group last handed to the page behind `port`, as soon as `wanted` holds for it.
fn page_audio(port: u16, what: &str, seconds: u64, wanted: impl Fn(&Value) -> bool) -> Result<Value, String> {
    wait_seen(what, seconds, || match page_value(port, LAST_AUDIO) {
        Ok(audio) if !audio.is_null() && wanted(&audio) => Ok(audio),
        Ok(audio) => Err(format!("the page holds {audio}")),
        Err(problem) => Err(problem),
    })
}

/// How many Audio groups the page was handed, by what [`page_audio`] read.
fn calls(audio: &Value) -> u64 {
    audio["calls"].as_u64().unwrap_or(0)
}

/// The highest band of the three spectra, -1 where the value does not say.
fn highest(audio: &Value) -> f64 {
    audio["highest"].as_f64().unwrap_or(-1.0)
}

/// Records a failure unless `audio` is silence with every key of the group: 128 zeros in each of the three spectra.
fn check_silence(app: &mut AppUnderTest, audio: &Value) {
    let keys: Vec<&str> = audio["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let missing: Vec<&str> = MEDIA_KEYS.into_iter().filter(|key| !keys.contains(key)).collect();
    println!(
        "macos app: the refused page: calls={} lengths={} highest={} keys={} missing={missing:?}",
        calls(audio),
        audio["lengths"],
        highest(audio),
        keys.len()
    );
    app.check(audio["lengths"] == json!([128, 128, 128]), || {
        format!("not 128 bands in each spectrum: {audio}")
    });
    app.check(highest(audio) == 0.0, || format!("the refused page hears: {audio}"));
    app.check(missing.is_empty(), || format!("keys are missing: {missing:?}"));
}

/// Whether a view holds that the person refused the Mac's sound.
fn says_refused(view: &PermissionsView) -> bool {
    view.causes.contains(&PermissionCause::SystemAudioDenied)
}

/// Connects as the Portal, sends `request` and reads until a view of the permissions that `wanted` holds for; returns
/// every view seen until then. The app's own Portal has to be ended first. Returns once the service saw the connection
/// end.
fn permission_views(
    app: &mut AppUnderTest,
    what: &str,
    request: PortalRequest,
    wanted: fn(&PermissionsView) -> bool,
) -> Vec<PermissionsView> {
    let seen = app.session(
        what,
        Some(request),
        move |event| matches!(event, PortalEvent::Permissions(view) if wanted(view)),
    );
    let views: Vec<PermissionsView> = match seen {
        Ok(events) => events
            .into_iter()
            .filter_map(|event| match event {
                PortalEvent::Permissions(view) => Some(view),
                _ => None,
            })
            .collect(),
        Err(problem) => {
            app.fail(problem);
            Vec::new()
        }
    };
    println!("macos app: {what}: the views of the permissions {views:?}");
    app.wait_portal_left();
    views
}

/// The stable id of the monitor that shows the audio theme, asked as the Portal.
fn audio_monitor(app: &mut AppUnderTest) -> Option<String> {
    let seen = app.session("the monitors", None, |_| true);
    app.wait_portal_left();
    let events = seen.map_err(|problem| app.fail(problem)).ok()?;
    events.into_iter().find_map(|event| match event {
        PortalEvent::Welcome { runtime, .. } => runtime
            .displays
            .into_iter()
            .find(|display| display.theme.as_deref() == Some(AUDIO_THEME))
            .map(|display| display.monitor_id),
        _ => None,
    })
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

/// Asks the running service to open the Portal on `page`, as a launcher does, and asks again for up to 10 s while the
/// answer names a Portal that has left. A Portal that is open is told the page with the grant that follows the answer.
fn open_portal_page(app: &mut AppUnderTest, page: PortalPage) {
    let asked = wait_seen("Portal for the page", 10, || {
        let endpoint = service_endpoint_for(None).map_err(|error| error.to_string())?.name;
        let (sender, answer) = mpsc::channel();
        thread::spawn(move || {
            let reply = connect(&endpoint).and_then(|mut connection| {
                connection.send(&ToService::Launch(Launch::OpenPortal { page: Some(page) }))?;
                let reply = connection.recv::<LaunchReply>()?;
                // The service drops the page of the request for a Portal that is open: only the grant brings it there.
                if matches!(reply, LaunchReply::PortalRunning { .. }) {
                    connection.send(&ToService::Launch(Launch::ForegroundGranted { page: Some(page) }))?;
                }
                Ok(reply)
            });
            let _ = sender.send(reply.map_err(|error| error.to_string()));
        });
        let reply = answer.recv_timeout(Duration::from_secs(30));
        println!("macos app: the request for the Portal's {page:?} page was answered {reply:?}");
        match reply {
            Ok(Ok(reply @ (LaunchReply::Opened | LaunchReply::PortalRunning { .. })))
                if !names_a_portal_that_left(&reply, &app.pids(Program::Portal)) =>
            {
                Ok(())
            }
            other => Err(format!("{other:?}")),
        }
    });
    if let Err(problem) = asked {
        app.fail(problem);
    }
}

/// The real Portal, pictured on the Library as `library` and, where `general` names one, on the General page scrolled to
/// its end, where the Sound group stands above the Library group; then the Portal is ended.
fn picture_the_portal(app: &mut AppUnderTest, library: &str, general: Option<&str>) {
    open_portal_page(app, PortalPage::Library);
    let Some(portal) = app.portal_window(60) else {
        app.fail("no Portal window to picture");
        return;
    };
    // The window is there before the service has told it what it shows.
    thread::sleep(Duration::from_secs(5));
    app.screenshot(library);
    if let Some(general) = general {
        open_portal_page(app, PortalPage::General);
        thread::sleep(Duration::from_secs(3));
        scroll_to_the_end(app, portal, "General");
        app.screenshot(general);
        check_another_page(app, library, general, 0.02);
    }
    app.end_portal();
}

/// Scrolls the page `page` that the window of the Portal `portal` shows to its end.
fn scroll_to_the_end(app: &mut AppUnderTest, portal: u32, page: &str) {
    let window = window_server_windows(portal)
        .into_iter()
        .find(|window| window.layer == 0 && window.onscreen && window.bounds[2] > 300.0 && window.bounds[3] > 200.0);
    match window {
        Some(window) => {
            let [left, top, width, height] = window.bounds;
            let at = ((left + width * 0.65) as i32, (top + height * 0.6) as i32);
            // Where macOS lets the fixture post no events (`access=false`), the picture shows the top of the page.
            let mut fixture = Fixture::start();
            let answer = fixture.expect(&format!("scroll {} {} -5000", at.0, at.1), "scrolled");
            println!("macos app: the {page} page scrolled to its end: {answer}");
            thread::sleep(Duration::from_secs(2));
        }
        None => app.fail(format!("the Portal's window is gone from the {page} page")),
    }
}

/// A Portal that stayed where it was gives the same page twice, and nothing but the pictures tells: records a failure
/// unless at least the share `least` of the middle of the picture `after` differs from that of `before`. Where macOS
/// reveals the desktop it moves the windows aside, and a window it counts as hidden is drawn no more (CI runs 53146296465
/// and 53174266354, macos-26-intel), so a page that did not change leaves where the window is and what the Portal does.
fn check_another_page(app: &mut AppUnderTest, before: &str, after: &str, least: f64) {
    let Some(folder) = app.evidence.clone() else {
        return;
    };
    match picture_change(&folder.join(before), &folder.join(after)) {
        Ok(changed) => {
            println!("macos app: from {before} to {after} {changed:.3} of the middle changed");
            if changed < least {
                for pid in app.pids(Program::Portal) {
                    println!(
                        "macos app: the windows of the Portal {pid}: {:?}",
                        window_server_windows(pid)
                    );
                    let (_, calls) = run_tool("/usr/bin/sample", &[&pid.to_string(), "2", "-mayDie"]);
                    let file = folder.join(format!("{after}.{pid}.sample.txt"));
                    println!(
                        "macos app: what the Portal {pid} does, kept={} in {}:",
                        fs::write(&file, &calls).is_ok(),
                        file.display()
                    );
                    // The main thread stands first.
                    for line in calls
                        .lines()
                        .skip_while(|line| !line.starts_with("Call graph"))
                        .take(40)
                    {
                        println!("  {line}");
                    }
                }
                let later = format!("later-{after}");
                app.screenshot(&later);
                println!(
                    "macos app: from {before} to {later}: {:?}",
                    picture_change(&folder.join(before), &folder.join(&later))
                );
            }
            app.check(changed >= least, || {
                format!("{after} shows the page of {before}: {changed:.4} changed")
            });
        }
        Err(problem) => app.fail(format!("the two pictures of the Portal: {problem}")),
    }
}

#[test]
#[ignore = "needs a row that refuses Sucrose.app the Mac's sound; rust.yml writes it and runs this test by its exact name"]
fn system_audio_refused_leaves_the_theme_silent_and_tells_the_portal() {
    const DENIED: &str = "permission system-audio state=denied";
    let (mut app, port, wav) = audio_app("system_audio_refused_leaves_the_theme_silent_and_tells_the_portal");
    let _tone = Tone::heard(&wav);
    let earlier: BTreeSet<u32> = question_windows().iter().map(|(_, window)| window.number).collect();
    app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    use_in_the_app(&mut app, AUDIO_THEME);
    if let Err(problem) = app.wait_service_log(DENIED, 60) {
        app.fail(problem);
    }
    // The page is handed silence at every reading while the tone plays: two seconds of readings more say so.
    let silent = page_audio(port, "an Audio group in the page", AUDIO_PAGE_LIMIT, |_| true).and_then(|first| {
        let from = calls(&first);
        page_audio(port, "20 more Audio groups", 60, |audio| calls(audio) >= from + 20)
    });
    match silent {
        Ok(audio) => check_silence(&mut app, &audio),
        Err(problem) => app.fail(problem),
    }
    // A tap that is made while the sound is refused hears zeros too (06-PROBE.md d_tap_denied): there must be none.
    let started = app.service_log().contains("audio capture started");
    app.check(!started, || {
        "a capture was started although the sound is refused".to_owned()
    });
    // A question of macOS would be a window of another program. The window server has to list the renderer's own window,
    // or an empty list would say nothing.
    let renderer = connected_renderer(&app.service_log());
    app.check(
        renderer.is_some_and(|pid| !window_server_windows(pid).is_empty()),
        || format!("the window server lists no window of the renderer {renderer:?}"),
    );
    let raised: Vec<(String, WindowEntry)> = question_windows()
        .into_iter()
        .filter(|(_, window)| !earlier.contains(&window.number))
        .collect();
    println!("macos app: questions of macOS since the app was opened: {raised:?}");
    app.check(raised.is_empty(), || format!("macOS asks the person: {raised:?}"));
    // On macos-26-intel no window showed although macOS asked (06-PROBE.md d_tap_unasked), so the log counts as well: the
    // service asks only where it read that nobody was asked before.
    let asked = app.service_log().contains("permission system-audio state=not-asked");
    app.check(!asked, || "the service asked macOS for the sound".to_owned());

    let views = permission_views(
        &mut app,
        "the cause while the theme runs",
        PortalRequest::ReadPermissions,
        says_refused,
    );
    app.check(views.iter().any(says_refused), || {
        format!("the Portal is not told the refusal: {views:?}")
    });
    match audio_monitor(&mut app) {
        Some(monitor) => {
            let request = PortalRequest::RemoveWallpaper {
                monitor_id: Some(monitor),
            };
            let views = permission_views(&mut app, "after the theme is removed", request, |view| {
                !says_refused(view)
            });
            app.check(views.last().is_some_and(|view| !says_refused(view)), || {
                format!("the cause stays without the theme: {views:?}")
            });
        }
        None => app.fail("no monitor shows the audio theme"),
    }

    // The theme runs again, and the real Portal shows the banner, on the General page without the note that says the same.
    use_in_the_app(&mut app, AUDIO_THEME);
    let views = permission_views(
        &mut app,
        "the cause when the theme runs again",
        PortalRequest::ReadPermissions,
        says_refused,
    );
    app.check(views.iter().any(says_refused), || {
        format!("the refusal is not told again: {views:?}")
    });
    picture_the_portal(
        &mut app,
        "system-audio-refused-banner.png",
        Some("system-audio-refused-general.png"),
    );
    let crashed = crashes(&app.service_log());
    app.check(crashed == 0, || format!("{crashed} renderers crashed"));
    app.passed();
    println!("macos app: system audio refused state=denied page=silent cause=SystemAudioDenied cleared=yes");
}

#[test]
#[ignore = "needs a row that allows Sucrose.app the Mac's sound; rust.yml writes it and runs this test by its exact name"]
fn system_audio_allowed_moves_the_page_with_the_sound_of_the_mac() {
    const GRANTED: &str = "permission system-audio state=granted";
    let (mut app, port, wav) = audio_app("system_audio_allowed_moves_the_page_with_the_sound_of_the_mac");
    app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    use_in_the_app(&mut app, AUDIO_THEME);
    if let Err(problem) = app.wait_service_log(GRANTED, 60) {
        app.fail(problem);
    }
    // The page is there before the tone starts, so that the time to the first band is the sound's, not the renderer's.
    if let Err(problem) = page_audio(port, "an Audio group in the page", AUDIO_PAGE_LIMIT, |_| true) {
        app.fail(problem);
    }
    let started = Instant::now();
    let tone = Tone::heard(&wav);
    // The band comes within a second. A tap that is deaf from its start (macos-26-intel, d_tap_hears) is built again only
    // after 5 to 10 s, and the new one can be deaf too.
    match page_audio(port, "a band above 0", 30, |audio| highest(audio) > 0.0) {
        Ok(audio) => println!(
            "macos app: the allowed page: highest={} after {} ms of the tone",
            highest(&audio),
            started.elapsed().as_millis()
        ),
        Err(problem) => app.fail(problem),
    }
    drop(tone);
    let ended = Instant::now();
    match page_audio(port, "the bands at rest", 5, |audio| highest(audio) == 0.0) {
        Ok(_) => println!(
            "macos app: the allowed page: at rest {} ms after the tone",
            ended.elapsed().as_millis()
        ),
        Err(problem) => app.fail(problem),
    }
    let views = permission_views(
        &mut app,
        "the permissions while allowed",
        PortalRequest::ReadPermissions,
        |_| true,
    );
    app.check(!views.is_empty() && !views.iter().any(says_refused), || {
        format!("an allowed Sucrose is told as refused, or nothing is told: {views:?}")
    });
    app.check(
        !app.service_log().contains("permission system-audio state=denied"),
        || "the service read a refusal".to_owned(),
    );
    picture_the_portal(&mut app, "system-audio-allowed.png", None);
    let crashed = crashes(&app.service_log());
    app.check(crashed == 0, || format!("{crashed} renderers crashed"));

    // Killed and opened again: the new processes read the row, and the tap of the old one is no obstacle.
    app.end_all();
    let _tone = Tone::heard(&wav);
    app.open_and_wait();
    // With a wallpaper to play the service starts no Portal, so none is waited for.
    app.end_portal();
    match page_audio(port, "a band above 0 after the kill", AUDIO_PAGE_LIMIT, |audio| {
        highest(audio) > 0.0
    }) {
        Ok(audio) => println!(
            "macos app: the allowed page after the kill: highest={}",
            highest(&audio)
        ),
        Err(problem) => app.fail(problem),
    }
    // Only the lines of this start: the kill above can reach a renderer before its service, which then calls it crashed.
    let log = app.service_log();
    let crashed = crashes(
        log.rfind("the service is starting")
            .map_or(log.as_str(), |at| &log[at..]),
    );
    app.check(crashed == 0, || format!("{crashed} renderers crashed"));
    app.passed();
    println!("macos app: system audio allowed state=granted bands=move audio_cause=none after_kill=move");
}

// Input and focus in the installed app (06-69, D-11, D-13, D-26), refused first and allowed then. rust.yml writes the
// app's rows of Input Monitoring and Accessibility and starts the permission service anew before each of the two. With
// the keyboard in the Interaction Method and no row at all macOS would put its question on the screen, so the two run
// only behind their rows.

/// The Web theme of the fixtures that takes the mouse and the keys.
const INPUT_THEME: &str = "input";

/// What the Portal is told with both permissions refused, in the order of the table of the UI-SPEC. The runners have no
/// value for the setting about a click on the wallpaper, which counts as `Always` (06-PROBE.md d_reveal).
const INPUT_REFUSED: &[PermissionCause] = &[
    PermissionCause::InputMonitoringDenied,
    PermissionCause::AccessibilityMissing,
    PermissionCause::RevealDesktop,
];

/// What the Portal is told with both permissions allowed.
const INPUT_ALLOWED: &[PermissionCause] = &[PermissionCause::AccessibilityGranted, PermissionCause::RevealDesktop];

/// The app with the input theme in its library, set to play Web themes with CEF and to forward the mouse and the keys.
fn input_app(test: &'static str) -> AppUnderTest {
    let engine = json!({ "Web": "CefSharpLive", "InputType": "MouseKeyboard" });
    web_theme_app(test, INPUT_THEME, engine)
}

/// Waits until the renderer has registered its input and returns the lines of its log that say what of it is read.
fn input_lines(app: &mut AppUnderTest) -> String {
    let read = wait_seen("the renderer's registered input", AUDIO_PAGE_LIMIT, || {
        let log = app.log("Renderer-");
        if log.contains("raw input registered") {
            Ok(())
        } else {
            Err(log.lines().last().unwrap_or("an empty log").to_owned())
        }
    });
    if let Err(problem) = read {
        app.fail(problem);
    }
    let log = app.log("Renderer-");
    let lines: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("keys are not read") || line.contains("raw input registered"))
        .collect();
    let lines = lines.join("\n");
    println!("macos app: the renderer says:\n{lines}");
    lines
}

/// One connection of a Portal: waits for the view of the permissions with the causes `wanted`, asks for a new look with
/// nothing changed and returns the views the service sends in the 5 s after that. Then it asks for the lock screen,
/// which the service answers at once: every event it sent before arrives before that answer, so nothing here waits for
/// an event that may never come.
fn look_again(endpoint: &str, wanted: &[PermissionCause]) -> Result<Vec<PermissionsView>, String> {
    let failed = |error: &dyn std::fmt::Display| error.to_string();
    let mut connection = connect(endpoint).map_err(|error| failed(&error))?;
    let hello = ToService::PortalHello {
        portal_protocol_version: PORTAL_PROTOCOL_VERSION,
        pid: std::process::id(),
        page: None,
    };
    connection.send(&hello).map_err(|error| failed(&error))?;
    match connection.recv::<PortalEvent>().map_err(|error| failed(&error))? {
        PortalEvent::Welcome { .. } => {}
        _ => return Err("the hello was not answered with a Welcome".to_owned()),
    }
    loop {
        match connection.recv::<PortalEvent>().map_err(|error| failed(&error))? {
            PortalEvent::Permissions(view) if view.causes == wanted => break,
            _ => {}
        }
    }
    connection
        .send(&PortalRequest::ReadPermissions)
        .map_err(|error| failed(&error))?;
    thread::sleep(Duration::from_secs(5));
    connection
        .send(&PortalRequest::GetLockScreen)
        .map_err(|error| failed(&error))?;
    let mut again = Vec::new();
    loop {
        match connection.recv::<PortalEvent>().map_err(|error| failed(&error))? {
            PortalEvent::Permissions(view) => again.push(view),
            PortalEvent::LockScreen(_) => return Ok(again),
            _ => {}
        }
    }
}

/// Records a failure unless a new look with nothing changed tells the Portal nothing.
fn check_nothing_is_told_again(app: &mut AppUnderTest, wanted: &'static [PermissionCause]) {
    app.wait_portal_left();
    let (sender, answer) = mpsc::channel();
    match service_endpoint_for(None) {
        Ok(endpoint) => {
            thread::spawn(move || {
                let _ = sender.send(look_again(&endpoint.name, wanted));
            });
        }
        Err(error) => return app.fail(error.to_string()),
    }
    match answer.recv_timeout(Duration::from_secs(60)) {
        Ok(Ok(again)) => {
            println!("macos app: views told after a look with nothing changed: {again:?}");
            app.check(again.is_empty(), || {
                format!("a look with nothing changed told {again:?}")
            });
        }
        Ok(Err(problem)) => app.fail(problem),
        Err(_) => app.fail("the look with nothing changed did not end within 60 s"),
    }
    app.wait_portal_left();
}

/// The real Portal, pictured on the three pages that carry a note of input or focus, as `<stem>-<page>.png`: the
/// Wallpaper page from its top, where Interaction Method stands, and the General and the Performance page scrolled to
/// their end, where the Sound group and the Focus Mode row are. Then the Portal is ended.
fn picture_the_notes(app: &mut AppUnderTest, stem: &str) {
    open_portal_page(app, PortalPage::Wallpaper);
    let Some(portal) = app.portal_window(60) else {
        app.fail("no Portal window to picture");
        return;
    };
    // The window is there before the service has told it what it shows.
    thread::sleep(Duration::from_secs(5));
    let mut before = format!("{stem}-wallpaper.png");
    app.screenshot(&before);
    for (page, name) in [
        (PortalPage::General, "General"),
        (PortalPage::Performance, "Performance"),
    ] {
        open_portal_page(app, page);
        thread::sleep(Duration::from_secs(3));
        scroll_to_the_end(app, portal, name);
        let picture = format!("{stem}-{}.png", name.to_lowercase());
        app.screenshot(&picture);
        // Two settings pages differ in their texts alone, and on a large display the window fills less of the middle.
        check_another_page(app, &before, &picture, 0.01);
        before = picture;
    }
    app.end_portal();
}

#[test]
#[ignore = "needs rows that refuse Sucrose.app Input Monitoring and Accessibility; rust.yml writes them and runs this test by its exact name"]
fn input_and_focus_refused_are_explained_in_the_portal() {
    let mut app = input_app("input_and_focus_refused_are_explained_in_the_portal");
    let earlier: BTreeSet<u32> = question_windows().iter().map(|(_, window)| window.number).collect();
    app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    use_in_the_app(&mut app, INPUT_THEME);
    for line in [
        "permission input-monitoring state=denied",
        "permission accessibility state=denied",
    ] {
        if let Err(problem) = app.wait_service_log(line, 60) {
            app.fail(problem);
        }
    }
    let lines = input_lines(&mut app);
    app.check(
        lines
            .lines()
            .any(|line| line.contains("keys are not read") && line.contains("denied")),
        || format!("the renderer does not say that keys are refused: {lines}"),
    );
    app.check(lines.contains("raw input registered mouse=true keyboard=false"), || {
        format!("the renderer does not read the mouse alone: {lines}")
    });
    let views = permission_views(
        &mut app,
        "the causes after a refusal",
        PortalRequest::ReadPermissions,
        |view| view.causes == INPUT_REFUSED,
    );
    app.check(views.last().is_some_and(|view| view.causes == INPUT_REFUSED), || {
        format!("the Portal is not told {INPUT_REFUSED:?}: {views:?}")
    });
    // As for the sound: the window server has to list the renderer's own window, or an empty list of questions would say
    // nothing, and the log counts too, because macos-26-intel showed no window for a question (06-PROBE.md).
    let renderer = connected_renderer(&app.service_log());
    app.check(
        renderer.is_some_and(|pid| !window_server_windows(pid).is_empty()),
        || format!("the window server lists no window of the renderer {renderer:?}"),
    );
    let raised: Vec<(String, WindowEntry)> = question_windows()
        .into_iter()
        .filter(|(_, window)| !earlier.contains(&window.number))
        .collect();
    println!("macos app: questions of macOS since the app was opened: {raised:?}");
    app.check(raised.is_empty(), || format!("macOS asks the person: {raised:?}"));
    let asked = app
        .service_log()
        .contains("permission input-monitoring state=not-asked");
    app.check(!asked, || {
        "macOS was not asked yet, so the row does not count".to_owned()
    });

    picture_the_notes(&mut app, "input-focus-refused");
    let crashed = crashes(&app.service_log());
    app.check(crashed == 0, || format!("{crashed} renderers crashed"));
    app.passed();
    println!(
        "macos app: input and focus refused keyboard=denied accessibility=denied causes={}",
        INPUT_REFUSED.len()
    );
}

#[test]
#[ignore = "needs rows that allow Sucrose.app Input Monitoring and Accessibility; rust.yml writes them and runs this test by its exact name"]
fn input_and_focus_allowed_show_the_granted_line() {
    let mut app = input_app("input_and_focus_allowed_show_the_granted_line");
    app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    use_in_the_app(&mut app, INPUT_THEME);
    for line in [
        "permission input-monitoring state=granted",
        "permission accessibility state=granted",
    ] {
        if let Err(problem) = app.wait_service_log(line, 60) {
            app.fail(problem);
        }
    }
    let lines = input_lines(&mut app);
    app.check(
        lines.contains("raw input registered mouse=true keyboard=true") && !lines.contains("keys are not read"),
        || format!("the renderer does not read the keys: {lines}"),
    );
    let views = permission_views(
        &mut app,
        "the causes while both are allowed",
        PortalRequest::ReadPermissions,
        |view| view.causes == INPUT_ALLOWED,
    );
    app.check(views.last().is_some_and(|view| view.causes == INPUT_ALLOWED), || {
        format!("the Portal is not told {INPUT_ALLOWED:?}: {views:?}")
    });
    check_nothing_is_told_again(&mut app, INPUT_ALLOWED);

    picture_the_notes(&mut app, "input-focus-allowed");
    let crashed = crashes(&app.service_log());
    app.check(crashed == 0, || format!("{crashed} renderers crashed"));
    app.passed();
    println!(
        "macos app: input and focus allowed keyboard=granted accessibility=granted causes={}",
        INPUT_ALLOWED.len()
    );
}

/// The texts of macOS's questions the installed app has to carry, one for each question it may raise (06-72).
const USAGE_KEYS: [&str; 10] = [
    "NSAudioCaptureUsageDescription",
    "NSInputMonitoringUsageDescription",
    "NSMicrophoneUsageDescription",
    "NSCameraUsageDescription",
    "NSLocalNetworkUsageDescription",
    "NSDesktopFolderUsageDescription",
    "NSDocumentsFolderUsageDescription",
    "NSDownloadsFolderUsageDescription",
    "NSRemovableVolumesUsageDescription",
    "NSNetworkVolumesUsageDescription",
];

/// What `plutil` reads from the property list at `path`, strings files among them.
fn property_list(path: &Path) -> Result<Value, String> {
    let file = path.to_string_lossy();
    let (lint, said) = run_tool("/usr/bin/plutil", &["-lint", &file]);
    if !lint {
        return Err(format!("plutil -lint {file}: {said}"));
    }
    let (read, json) = run_tool("/usr/bin/plutil", &["-convert", "json", "-o", "-", &file]);
    if !read {
        return Err(format!("plutil -convert {file}: {json}"));
    }
    serde_json::from_str(&json).map_err(|error| format!("{file} as JSON: {error}: {json}"))
}

#[test]
#[ignore = "reads the installed Sucrose.app; rust.yml runs it with the app tests on the macOS runners"]
fn the_bundle_says_why_it_listens_in_25_languages() {
    refuse_outside_ci();
    let contents = Path::new(APP).join("Contents");
    let info = property_list(&contents.join("Info.plist")).unwrap_or_else(|problem| panic!("{problem}"));
    let usage: BTreeSet<&str> = info
        .as_object()
        .into_iter()
        .flat_map(|keys| keys.keys())
        .map(String::as_str)
        .filter(|key| key.ends_with("UsageDescription"))
        .collect();
    assert_eq!(usage, BTreeSet::from(USAGE_KEYS), "the usage texts of Info.plist");

    let mut languages: Vec<PathBuf> = fs::read_dir(contents.join("Resources"))
        .expect("the Resources of the app")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "lproj"))
        .collect();
    languages.sort();
    // A strings file without a byte order mark has to be read as UTF-8: a wrong reading still gives texts that are not
    // empty, so two folders are asked for a name that is not ASCII, as `plutil` of this Mac reads it.
    let mut problems = Vec::new();
    for (folder, word) in [("de", "„Schreibtisch“"), ("zh-Hans", "“桌面”")] {
        let file = contents
            .join("Resources")
            .join(format!("{folder}.lproj"))
            .join("InfoPlist.strings");
        match property_list(&file) {
            Ok(strings) => {
                let text = strings["NSDesktopFolderUsageDescription"].as_str().unwrap_or_default();
                if !text.contains(word) {
                    problems.push(format!("{folder}: {word} is not in {text:?}"));
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    for folder in &languages {
        match property_list(&folder.join("InfoPlist.strings")) {
            Ok(strings) => {
                for key in USAGE_KEYS {
                    if strings[key].as_str().is_none_or(str::is_empty) {
                        problems.push(format!("{}: no {key}", folder.display()));
                    }
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    assert_eq!(languages.len(), 25, "{languages:?}");
    println!(
        "macos app: usage texts languages={} keys={}",
        languages.len(),
        usage.len()
    );
}

// The microphone and the camera in the installed app (06-72, D-61, D-65 (1)), refused first and allowed then. rust.yml
// writes the app's rows of both and starts the permission service anew before each of the two. The page is the one of
// the engine tests, a Url theme under the host name `localhost`, which CEF and WKWebView count as a secure context
// without a certificate. Both engines start with one app: Url themes play with CEF, then the setting is changed to
// WKWebView, which a short leg does not ask.

/// The capture page's theme for CEF and the one for WKWebView, in the app's library.
const CAPTURE_CEF: &str = "capture-cef";
const CAPTURE_WEBKIT: &str = "capture-wkwebview";

/// The two devices, as the page posts their answers.
const DEVICES: [&str; 2] = ["microphone", "camera"];

/// Whether this leg asks WKWebView too.
fn asks_wkwebview() -> bool {
    !env::var("SUCROSE_ENGINE_TESTS").is_ok_and(|value| value == "short")
}

/// The address of the capture page with the query `query`, served by `server` under the host name `localhost`.
fn capture_url(server: &WebServer, query: &str) -> String {
    let script = format!("{ASK_SCRIPT}{CAPTURE_SCRIPT}")
        .replace("ARRIVED", &format!("rgb({},{},{})", ARRIVED[0], ARRIVED[1], ARRIVED[2]));
    server.put(
        "/capture",
        "text/html",
        needle_page("needle capture", &script).into_bytes(),
    );
    server
        .url(&format!("/capture{query}"))
        .replace("//127.0.0.1:", "//localhost:")
}

/// The app with a capture page for each engine in its library, set to play Url themes with CEF behind the developer
/// port `port`. CEF gets Chromium's made-up microphone and camera beside the legacy default switches, which a dictionary
/// of this one key would drop (06-70), because an image may have no camera. The switch stands without a value.
fn capture_app(test: &'static str, port: u16, cef_page: &str, webkit_page: &str) -> AppUnderTest {
    let app = AppUnderTest::new(test, evidence_dir());
    let mut switches = legacy_defaults_cef();
    switches.insert("use-fake-device-for-media-stream".to_owned(), String::new());
    let engine = json!({ "Url": "CefSharpLive", "DeveloperPort": port, "CefArguments": switches });
    set_engine(&app, engine);
    let library = app.data.join("Library");
    needle_theme(&library, CAPTURE_CEF, 1, cef_page);
    needle_theme(&library, CAPTURE_WEBKIT, 1, webkit_page);
    app
}

/// Changes the engine of Url themes to WKWebView and makes the theme of its capture page the wallpaper.
fn use_with_wkwebview(app: &mut AppUnderTest) {
    let wanted = SettingChange::UrlEngine(EngineType::WebViewLive);
    let answer = app.session(
        "Url themes with WKWebView",
        Some(PortalRequest::Change(wanted)),
        |event| {
            matches!(
                event,
                PortalEvent::Changed(SettingChange::UrlEngine(_)) | PortalEvent::Rejected { .. }
            )
        },
    );
    match answer {
        Ok(events) => {
            let taken = matches!(
                events.last(),
                Some(PortalEvent::Changed(SettingChange::UrlEngine(EngineType::WebViewLive)))
            );
            app.check(taken, || {
                format!("WKWebView for Url themes answered {:?}", events.last())
            });
        }
        Err(problem) => app.fail(problem),
    }
    app.wait_portal_left();
    use_in_the_app(app, CAPTURE_WEBKIT);
}

/// How long the capture page may take for what follows its first answer, in seconds: the page is there by then and gives
/// a request up after 15 s itself. Short, so that a run that fails stays within the step's time.
const NEXT_ANSWER_LIMIT: u64 = 30;

/// What the capture page posted to `server` under `name`, once it has, within `seconds`.
fn posted_answer(server: &WebServer, name: &str, seconds: u64) -> Result<String, String> {
    wait_seen(&format!("the answer `{name}` of the capture page"), seconds, || {
        server
            .latest_post(name)
            .map(|body| String::from_utf8_lossy(&body).into_owned())
            .ok_or_else(|| "nothing posted yet".to_owned())
    })
}

/// The word of the record for the page's answer to a request for one device: `track` for a live track,
/// `NotAllowedError`, and `no-device` for any other error. None for what proves nothing: no answer within 15 s, a page
/// without `mediaDevices` (the app has its usage texts) and a track that is not live.
fn device_word(answer: &str) -> Option<&'static str> {
    match answer {
        "audio-live" | "video-live" => Some("track"),
        "NotAllowedError" => Some("NotAllowedError"),
        "" | "no answer" | "no mediaDevices" => None,
        other if other.starts_with("audio-") || other.starts_with("video-") => None,
        _ => Some("no-device"),
    }
}

/// The words for the microphone and the camera of the page that posts to `server`, `none` where there is none, which is
/// recorded as a failure.
fn device_words(app: &mut AppUnderTest, server: &WebServer, engine: &str) -> [&'static str; 2] {
    let mut limit = AUDIO_PAGE_LIMIT;
    DEVICES.map(
        |device| match posted_answer(server, device, std::mem::replace(&mut limit, NEXT_ANSWER_LIMIT)) {
            Ok(answer) => {
                println!("macos app: {}: engine={engine} {device}={answer}", app.test);
                device_word(&answer).unwrap_or_else(|| {
                    app.fail(format!("{engine}: the {device} is answered {answer:?}"));
                    "none"
                })
            }
            Err(problem) => {
                app.fail(format!("{engine}: {problem}"));
                "none"
            }
        },
    )
}

/// Records a failure unless the capture page that posts to `server` counts on: the wallpaper runs.
fn page_counts_on(app: &mut AppUnderTest, server: &WebServer, engine: &str) {
    let count = || {
        server
            .latest_post("count")
            .and_then(|body| String::from_utf8(body).ok()?.parse::<u64>().ok())
            .ok_or_else(|| "no count yet".to_owned())
    };
    let counted = wait_seen("the count of the capture page", NEXT_ANSWER_LIMIT, count).and_then(|before| {
        wait_seen("the capture page counting on", 20, || {
            let now = count()?;
            (now > before + 1)
                .then_some(())
                .ok_or_else(|| format!("{before} then {now}"))
        })
    });
    if let Err(problem) = counted {
        app.fail(format!("{engine}: {problem}"));
    }
}

/// Records a failure where macOS put a question on the screen since `earlier` was read. The window server has to list
/// the renderer's own window, or an empty list of questions would say nothing.
fn check_no_question(app: &mut AppUnderTest, earlier: &BTreeSet<u32>, engine: &str) {
    let renderer = connected_renderer(&app.service_log());
    app.check(
        renderer.is_some_and(|pid| !window_server_windows(pid).is_empty()),
        || format!("{engine}: the window server lists no window of the renderer {renderer:?}"),
    );
    let raised: Vec<(String, WindowEntry)> = question_windows()
        .into_iter()
        .filter(|(_, window)| !earlier.contains(&window.number))
        .collect();
    println!("macos app: {engine}: questions of macOS since the app was opened: {raised:?}");
    app.check(raised.is_empty(), || {
        format!("{engine}: macOS asks the person: {raised:?}")
    });
}

/// The end of a capture test: no renderer crashed, every proof held, and the logs say what each engine was asked.
fn capture_passed(app: &mut AppUnderTest) {
    let crashed = crashes(&app.service_log());
    app.check(crashed == 0, || format!("{crashed} renderers crashed"));
    app.passed();
}

/// The words of the record for each engine that was asked, as `cef=<microphone>+<camera> wkwebview=<...>`.
fn engine_words(cef: [&str; 2], webkit: Option<[&str; 2]>) -> String {
    let cef = format!("cef={}", cef.join("+"));
    webkit.map_or_else(|| cef.clone(), |words| format!("{cef} wkwebview={}", words.join("+")))
}

#[test]
#[ignore = "needs rows that refuse Sucrose.app the microphone and the camera; rust.yml writes them and runs this test by its exact name"]
fn capture_refused_in_the_app_leaves_the_wallpaper_running() {
    let (server, webkit_server) = (WebServer::start(), WebServer::start());
    let port = free_developer_port();
    let mut app = capture_app(
        "capture_refused_in_the_app_leaves_the_wallpaper_running",
        port,
        &capture_url(&server, "?first"),
        &capture_url(&webkit_server, "?first&visible"),
    );
    let earlier: BTreeSet<u32> = question_windows().iter().map(|(_, window)| window.number).collect();
    app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    use_in_the_app(&mut app, CAPTURE_CEF);
    let cef = device_words(&mut app, &server, "cef");
    app.check(cef == ["NotAllowedError"; 2], || {
        format!("CEF was not refused both devices: {cef:?}")
    });
    page_counts_on(&mut app, &server, "cef");
    check_no_question(&mut app, &earlier, "cef");
    app.screenshot("capture-refused-cef.png");

    let webkit = asks_wkwebview().then(|| {
        use_with_wkwebview(&mut app);
        let words = device_words(&mut app, &webkit_server, "wkwebview");
        // Every image has a microphone (06-PROBE.md d_wk_media); a camera it lacks is not refused but not found.
        let [microphone, camera] = words;
        app.check(
            microphone == "NotAllowedError" && ["NotAllowedError", "no-device"].contains(&camera),
            || format!("WKWebView was not refused: {words:?}"),
        );
        page_counts_on(&mut app, &webkit_server, "wkwebview");
        check_no_question(&mut app, &earlier, "wkwebview");
        app.screenshot("capture-refused-wkwebview.png");
        words
    });
    capture_passed(&mut app);
    println!(
        "macos app: capture refused {} page=runs questions=none",
        engine_words(cef, webkit)
    );
}

#[test]
#[ignore = "needs rows that allow Sucrose.app the microphone and the camera; rust.yml writes them and runs this test by its exact name"]
fn capture_allowed_in_the_app_reaches_the_page() {
    let (server, webkit_server) = (WebServer::start(), WebServer::start());
    let port = free_developer_port();
    let page = capture_url(&server, "?first");
    let mut app = capture_app(
        "capture_allowed_in_the_app_reaches_the_page",
        port,
        &page,
        &capture_url(&webkit_server, "?first&visible&screen"),
    );
    app.open_and_wait();
    end_the_portal_of_the_opening(&app);
    use_in_the_app(&mut app, CAPTURE_CEF);
    let cef = device_words(&mut app, &server, "cef");
    app.check(cef == ["track"; 2], || {
        format!("CEF did not get both made-up devices: {cef:?}")
    });
    page_counts_on(&mut app, &server, "cef");
    // The screen, although the developer port gives the page its gesture: in the page, and from the empty document of a
    // new frame, which is made before the call that asks so that the gesture reaches it.
    let screens = page_value_at(port, &page, "window.empty = emptyFrame(), true").and_then(|_| {
        page_value_at(
            port,
            &page,
            "(async () => [await askScreen(window), await askScreen(window.empty)])()",
        )
    });
    match screens {
        Ok(screens) => {
            println!("macos app: cef: the screen in the page and in an empty frame: {screens}");
            app.check(
                screens[0] == "NotAllowedError"
                    && (screens[1] == "NotAllowedError" || screens[1] == "InvalidStateError"),
                || format!("CEF did not refuse the screen: {screens}"),
            );
        }
        Err(problem) => app.fail(problem),
    }
    app.screenshot("capture-allowed-cef.png");

    let webkit = asks_wkwebview().then(|| {
        use_with_wkwebview(&mut app);
        let words = device_words(&mut app, &webkit_server, "wkwebview");
        app.check(words.iter().all(|word| ["track", "no-device"].contains(word)), || {
            format!("WKWebView did not get the image's devices: {words:?}")
        });
        match posted_answer(&webkit_server, "screen", NEXT_ANSWER_LIMIT) {
            Ok(screen) => {
                println!("macos app: wkwebview: the screen in the page, then an empty frame: {screen}");
                app.check(screen_closed(&screen), || {
                    format!("WKWebView did not keep the screen closed: {screen}")
                });
            }
            Err(problem) => app.fail(problem),
        }
        page_counts_on(&mut app, &webkit_server, "wkwebview");
        app.screenshot("capture-allowed-wkwebview.png");
        words
    });
    capture_passed(&mut app);
    println!(
        "macos app: capture allowed {} screen=refused",
        engine_words(cef, webkit)
    );
}

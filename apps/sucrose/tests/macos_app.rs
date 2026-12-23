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

#![cfg(target_os = "macos")]
// What they saw is printed for the CI log (`--nocapture`).
#![allow(clippy::print_stdout)]

mod common;

use std::{
    collections::BTreeSet,
    env, fs,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant, SystemTime},
};

use common::{
    log_instant, log_span,
    macos::{
        APP, APP_THEME, AppUnderTest, Fixture, LSREGISTER, Program, TIMED_OUT, bundle_processes, evidence_dir,
        run_tool, send_signal, wait_seen,
    },
};
use serde_json::Value;
use sucrose_ipc::portal::{PortalEvent, PortalRequest, SettingChange, StartupInfo, StartupMode, UseOutcome};
use sucrose_platform::{
    autostart::{BUNDLED_AGENT_LABEL, LAUNCH_AGENT_LABEL},
    current_uid, user_temp_dir,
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
    app.open();
    let service = app.wait_service();
    end_the_portal_of_the_opening(&app);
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
            Ok("fell-back-to-file")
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

/// Waits until the service that started last has looked at its start entries, the `looks`th look at the file in the log,
/// and checks that it left the file where it is.
fn file_stays(app: &mut AppUnderTest, looks: usize, who: &str) {
    let looked = wait_seen("look at the LaunchAgent file", 30, || {
        let log = app.service_log();
        let seen: Vec<&str> = log.lines().filter(|line| line.contains(FILE_SEEN)).collect();
        match seen.last() {
            Some(line) if seen.len() >= looks => Ok((*line).to_owned()),
            _ => Err(format!("{} of {looks} looks", seen.len())),
        }
    });
    match looked {
        Ok(line) => println!("macos app: {who} looked at the file: {line}"),
        Err(problem) => app.fail(format!("{who}: {problem}")),
    }
    // What it decided is done right after that line.
    thread::sleep(Duration::from_secs(2));
    let stays = app.agent_file().is_file();
    app.check(stays, || format!("{who} removed the LaunchAgent file"));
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
    app.open();
    let service = app.wait_service();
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
    let again = match started_by_entry {
        Ok(pid) => pid,
        Err(problem) => {
            app.fail(format!("the {entry} entry started nothing: {problem}"));
            explain_login("the entry started no Sucrose");
            app.passed();
            return;
        }
    };
    println!("macos app: the {entry} entry started Sucrose pid={again}");
    if let Err(problem) = app.wait_service_log("Sucrose was started, the login start ends", 30) {
        app.fail(problem);
    }
    // Nothing is selected, so this start shows the Portal, as every start of Sucrose does then.
    app.portal_window(30);
    app.end_portal();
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
    // What the service and macOS said about the entries, also when every proof holds.
    let log = app.service_log();
    let said: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("start at login") || line.contains("login item"))
        .collect();
    println!(
        "macos app: the service's lines about start at login:\n{}",
        said.join("\n")
    );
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
    app.open();
    app.wait_service();
    end_the_portal_of_the_opening(app);
    if entry == "file" {
        file_stays(app, 2, "a service a person opened");
    }
    startup_off(app);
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
    app.open();
    let service = app.wait_service();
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
    app.open();
    app.wait_service();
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

//! Scheduler startup (TRAY-04, D-35): the name rules and the path checks run on every OS, and the real Task Scheduler runs
//! only in the ignored Windows test, which uses a task name of its own and compares the XML of the C# task before and
//! after. No test hands the name of the C# task to the platform's write, removal or reads: that the name is refused is
//! proved by the checks of `scheduler_task_parts` here and by the unit test of the checked name next to the COM code,
//! and neither opens a Task Scheduler session, so a check that stops refusing fails a test and touches no task.

use std::path::Path;

use sucrose_platform::autostart::{
    LEGACY_SCHEDULER_TASK, SCHEDULER_TASK, SCHEDULER_TASK_DESCRIPTION, scheduler_action_matches, scheduler_exe_text,
    scheduler_task_parts,
};

#[test]
fn scheduler_task_names_are_the_ones_d35_records() {
    assert_eq!(SCHEDULER_TASK, r"\Sucrose\Sucrose.Service");
    assert_eq!(LEGACY_SCHEDULER_TASK, r"\Sucrose\Autorun for Sucrose");
    assert_eq!(SCHEDULER_TASK_DESCRIPTION, "Sucrose Wallpaper Engine");
}

#[test]
fn scheduler_task_parts_split_the_folder_and_the_name() {
    assert_eq!(
        scheduler_task_parts(SCHEDULER_TASK).ok(),
        Some((r"\Sucrose", "Sucrose.Service"))
    );
    assert_eq!(
        scheduler_task_parts(r"\Sucrose\Sucrose.Service.Test-1").ok(),
        Some((r"\Sucrose", "Sucrose.Service.Test-1"))
    );
}

#[test]
fn scheduler_task_parts_refuse_the_task_of_the_csharp_app() {
    // Its name, and what the Task Scheduler might take for the same task: another case, a trailing space or dot, a
    // doubled or a forward slash, no leading slash, a path that climbs out of a folder.
    for name in [
        LEGACY_SCHEDULER_TASK,
        r"\SUCROSE\AUTORUN FOR SUCROSE",
        r"\sucrose\autorun for sucrose",
        r"\Sucrose\Autorun for Sucrose ",
        r"\Sucrose\Autorun for Sucrose.",
        r"\Sucrose\\Autorun for Sucrose",
        r"\\Sucrose\Autorun for Sucrose",
        "/Sucrose/Autorun for Sucrose",
        r"\Sucrose/Autorun for Sucrose",
        r"Sucrose\Autorun for Sucrose",
        r"\Sucrose\Sucrose.Service\..\Autorun for Sucrose",
    ] {
        assert!(scheduler_task_parts(name).is_err(), "{name:?}");
    }
}

#[test]
fn scheduler_task_parts_refuse_every_name_that_is_not_the_task_of_sucrose_or_of_its_test() {
    for name in [
        r"\Sucrose\Other",
        r"\Other\Sucrose.Service",
        r"\sucrose\sucrose.service",
        r"\Sucrose\Sucrose.Service ",
        r"\Sucrose\Sucrose.Service.",
        r"\Sucrose\Sucrose.Service.Test-",
        r"\Sucrose\Sucrose.Service.Test-12a",
        r"\Sucrose\Sucrose.Service.Test--1",
        r"\Sucrose\Sucrose.Service.Test-1 ",
        r"\Sucrose\Sucrose.Service.Test-1\Autorun for Sucrose",
        r"\Sucrose\Sucrose.Service.Other-1",
    ] {
        assert!(scheduler_task_parts(name).is_err(), "{name:?}");
    }
}

#[test]
fn scheduler_task_parts_refuse_a_name_that_is_not_a_folder_and_a_name() {
    for name in [
        "",
        "Sucrose.Service",
        r"\Sucrose.Service",
        r"\Sucrose\",
        r"\\Sucrose.Service",
        r"\Sucrose\Sub\Sucrose.Service",
        "\\Sucrose\\Sucrose\nService",
    ] {
        assert!(scheduler_task_parts(name).is_err(), "{name:?}");
    }
}

#[test]
fn scheduler_exe_text_takes_a_plain_path_and_drops_the_verbatim_prefix() {
    assert_eq!(
        scheduler_exe_text(Path::new(r"C:\Apps\Sucrose\sucrose.exe")).ok(),
        Some(r"C:\Apps\Sucrose\sucrose.exe")
    );
    assert_eq!(
        scheduler_exe_text(Path::new(r"\\?\C:\Apps\Sucrose\sucrose.exe")).ok(),
        Some(r"C:\Apps\Sucrose\sucrose.exe")
    );
}

#[test]
fn scheduler_exe_text_refuses_what_cannot_be_one_program() {
    for text in ["", "C:\\Apps\\su\"crose.exe", "C:\\Apps\\su\ncrose.exe"] {
        assert!(scheduler_exe_text(Path::new(text)).is_err(), "{text:?}");
    }
}

#[test]
fn scheduler_action_matches_ignores_case_and_the_quotes_of_the_task_ui() {
    let exe = Path::new(r"C:\Apps\Sucrose\sucrose.exe");

    assert!(scheduler_action_matches(r"C:\Apps\Sucrose\sucrose.exe", exe));
    assert!(scheduler_action_matches(r"c:\apps\sucrose\SUCROSE.EXE", exe));
    assert!(scheduler_action_matches(r#""C:\Apps\Sucrose\sucrose.exe""#, exe));
    assert!(!scheduler_action_matches(r"C:\Apps\Sucrose\other.exe", exe));
    assert!(!scheduler_action_matches("", exe));
    assert!(!scheduler_action_matches(r"C:\Apps\Sucrose\sucrose.exe", Path::new("")));
}

#[test]
fn scheduler_startup_is_a_capability_only_where_the_os_has_a_task_scheduler() {
    assert_eq!(
        sucrose_platform::current().capabilities().scheduler_startup,
        cfg!(windows)
    );
}

#[cfg(not(windows))]
#[test]
fn scheduler_startup_is_unsupported_where_there_is_no_task_scheduler() {
    let platform = sucrose_platform::current();
    let exe = std::env::current_exe().expect("the test executable");

    assert!(platform.enable_scheduler_task(SCHEDULER_TASK, &exe).is_err());
    assert!(platform.disable_scheduler_task(SCHEDULER_TASK).is_err());
    assert_eq!(
        platform.scheduler_task_state(SCHEDULER_TASK, &exe),
        sucrose_platform::AutostartState::default()
    );
    // No Task Scheduler, so no task: the answer is "not there", not "cannot tell".
    assert_eq!(platform.scheduler_task_exists(SCHEDULER_TASK).ok(), Some(false));
}

#[cfg(windows)]
mod real {
    use std::{path::PathBuf, process::Command};

    use sucrose_platform::{
        autostart::{LEGACY_SCHEDULER_TASK, SCHEDULER_TASK, SCHEDULER_TASK_DESCRIPTION},
        disable_scheduler_task, enable_scheduler_task, scheduler_task_exists, scheduler_task_state,
    };

    /// A program of the Windows system folder.
    fn system32(program: &str) -> PathBuf {
        std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
            .join("System32")
            .join(program)
    }

    fn schtasks() -> PathBuf {
        system32("schtasks.exe")
    }

    /// The user who runs the test, as `whoami` prints them: the account (`domain\user`) and the SID. The export of a
    /// task names the user by the account in the trigger and by the SID in the principal.
    fn current_user() -> (String, String) {
        let output = Command::new(system32("whoami.exe"))
            .args(["/user", "/fo", "csv", "/nh"])
            .output()
            .expect("whoami runs");
        let line = text(&output.stdout);
        let mut fields = line.trim().split(',').map(|field| field.trim_matches('"').to_owned());
        let account = fields.next().expect("whoami prints the account");
        let sid = fields.next().expect("whoami prints the SID");
        assert!(
            account.contains('\\') && sid.starts_with("S-1-"),
            "an account and a SID"
        );
        (account, sid)
    }

    /// The text between the first `start` and the `end` that follows it.
    fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
        let (_, rest) = text.split_once(start)?;
        let (inner, _) = rest.split_once(end)?;
        Some(inner)
    }

    /// The exit status and the XML of the task `name`, as `schtasks` prints them; a task that does not exist gives a
    /// failure status and its error text, which the comparison treats like any other answer.
    fn query_xml(name: &str) -> (bool, Vec<u8>) {
        let output = Command::new(schtasks())
            .args(["/Query", "/TN", name, "/XML"])
            .output()
            .expect("schtasks runs");
        (output.status.success(), output.stdout)
    }

    /// The text of a `schtasks` answer: the bytes without NULs, so a UTF-16 answer reads like an ASCII one.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(&bytes.iter().copied().filter(|byte| *byte != 0).collect::<Vec<u8>>()).into_owned()
    }

    /// Removes the test task even when an assertion fails.
    struct Cleanup(String);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = disable_scheduler_task(&self.0);
        }
    }

    #[test]
    #[ignore = "writes a test task into the real Task Scheduler, run it with --ignored"]
    fn scheduler_registers_reads_and_deletes_a_test_task() {
        let name = format!(r"{SCHEDULER_TASK}.Test-{}", std::process::id());
        // The real task of Sucrose and the task of the C# app are never touched.
        assert_ne!(name, SCHEDULER_TASK);
        let legacy_before = query_xml(LEGACY_SCHEDULER_TASK);
        let exe = std::env::current_exe().expect("the test executable");
        let _cleanup = Cleanup(name.clone());

        assert!(
            !scheduler_task_state(&name, &exe).entry_present,
            "no task before the test"
        );
        assert_eq!(
            scheduler_task_exists(&name).ok(),
            Some(false),
            "a missing task is not there, and that is no error"
        );
        enable_scheduler_task(&name, &exe).expect("the task is registered");
        let state = scheduler_task_state(&name, &exe);
        assert!(state.entry_present, "{state:?}");
        assert!(!state.disabled_by_os, "{state:?}");
        assert!(
            !scheduler_task_state(&name, std::path::Path::new(r"C:\Elsewhere\sucrose.exe")).entry_present,
            "a task that starts another executable is not Sucrose's entry"
        );
        assert_eq!(
            scheduler_task_exists(&name).ok(),
            Some(true),
            "the task exists, whatever it starts"
        );

        // The task has the legacy shape plus the working directory (the legacy task set none), and the hardening of
        // T-05-15.
        let (found, xml) = query_xml(&name);
        let xml = text(&xml);
        assert!(found, "{xml}");
        assert!(xml.contains(SCHEDULER_TASK_DESCRIPTION), "{xml}");
        // The trigger is the sign-in of this user, not of every user, and the task runs as this user.
        let (account, sid) = current_user();
        let is_current_user = |user: &str| user.eq_ignore_ascii_case(&account) || user.eq_ignore_ascii_case(&sid);
        let trigger = between(&xml, "<LogonTrigger>", "</LogonTrigger>").expect("a logon trigger");
        let trigger_user = between(trigger, "<UserId>", "</UserId>").expect("the trigger names a user");
        assert!(
            is_current_user(trigger_user.trim()),
            "the trigger is the sign-in of the current user: {xml}"
        );
        let principal = between(&xml, "<Principals>", "</Principals>").expect("a principal");
        let principal_user = between(principal, "<UserId>", "</UserId>").expect("the principal names a user");
        assert!(
            is_current_user(principal_user.trim()),
            "the task runs as the current user: {xml}"
        );
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"), "{xml}");
        assert!(
            xml.contains("<RunLevel>LeastPrivilege</RunLevel>") || !xml.contains("<RunLevel>"),
            "{xml}"
        );
        assert!(!xml.contains("HighestAvailable"), "{xml}");
        // No logon type that stores a password or signs in without the user: only the token of the signed-in user.
        for stored in [
            "<LogonType>Password</LogonType>",
            "<LogonType>S4U</LogonType>",
            "InteractiveTokenOrPassword",
        ] {
            assert!(!xml.contains(stored), "{stored}: {xml}");
        }
        assert!(
            xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"),
            "{xml}"
        );
        assert!(
            xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"),
            "{xml}"
        );
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"), "{xml}");
        assert!(
            xml.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"),
            "{xml}"
        );
        let folder = exe.parent().expect("the test executable is in a folder");
        assert!(
            xml.contains(&format!("<WorkingDirectory>{}</WorkingDirectory>", folder.display())),
            "the working directory is the folder of the executable: {xml}"
        );
        assert!(!xml.contains("<Arguments>"), "{xml}");
        assert!(
            xml.contains(&format!("<Command>{}</Command>", exe.display())),
            "the action starts the executable: {xml}"
        );

        // Writing it again updates it: still one task.
        enable_scheduler_task(&name, &exe).expect("the task is updated");
        assert!(scheduler_task_state(&name, &exe).entry_present);

        // A task the OS turned off is reported as such.
        let disabled = Command::new(schtasks())
            .args(["/Change", "/TN", &name, "/DISABLE"])
            .output()
            .expect("schtasks runs");
        assert!(disabled.status.success(), "{}", text(&disabled.stdout));
        let state = scheduler_task_state(&name, &exe);
        assert!(state.entry_present && state.disabled_by_os, "{state:?}");
        // Writing it again turns it on.
        enable_scheduler_task(&name, &exe).expect("the task is written again");
        assert!(!scheduler_task_state(&name, &exe).disabled_by_os);

        disable_scheduler_task(&name).expect("the task is removed");
        assert!(!scheduler_task_state(&name, &exe).entry_present, "the task is gone");
        assert_eq!(scheduler_task_exists(&name).ok(), Some(false), "and reads as gone");
        disable_scheduler_task(&name).expect("removing a missing task is success");

        assert_eq!(
            query_xml(LEGACY_SCHEDULER_TASK),
            legacy_before,
            "the task of the C# app is untouched"
        );
    }
}

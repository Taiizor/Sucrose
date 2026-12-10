//! The panic hook of the service and the renderers (SVC-05, D-017, D-42): one crash report in the legacy layout, written only when the
//! person allowed it.
//!
//! A panic is always logged (`panicked` and its source location, never its text: a message can hold a path). A report
//! `<data>/Cache/Report/<report id>.json` is written only while the consent is answered and Automatic Error Reporting is on
//! ([`privacy::may_write_reports`]); before the answer, or with the switch off, nothing is written (the C# Watchdog wrote it regardless,
//! which is not carried over). The telemetry module sends the saved report once and deletes it ([`crate::telemetry`]).
//!
//! The service learns the answer from its settings after every event ([`follow`]). A renderer has no settings of its own: it reads
//! `Setting/Sucrose.json` read-only at its start and again at a panic, so a switch turned off after it started still holds.
//!
//! The hook does no `unwrap`, takes its state with `try_lock` (a panic inside a lock must not deadlock it) and swallows every error of
//! its own work: a full disk or a read-only folder ends in a log line, never in a second panic. The report is written to a temporary file
//! and renamed ([`sucrose_core::crash_report::write_report`]), so no half-written file is ever seen by the module.
//!
//! A panic inside a callback that cannot unwind (a window procedure, a COM, thread pool or engine callback) makes Rust raise a second panic
//! of its own ("panic in a function that cannot unwind") and abort the process after the hook ran for it again. That second call is the
//! end of the panic already logged and reported ([`panic_kind`]), so it is one `INFO` line with Rust's fixed text, never a second
//! `panicked` or a second report.

use std::{
    backtrace::Backtrace,
    fs,
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
    sync::{
        Mutex, Once, PoisonError, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
};

use sucrose_config::{model::Settings, store::SETTINGS_FILE};
use sucrose_core::{
    crash_report::{
        AppKind, CrashReport, PLACEHOLDER, PanicKind, exception_object, panic_kind, report_dir, scrub_home,
        write_report,
    },
    language::Language,
    paths::setting_dir,
    version::app_version,
};
use sucrose_platform::DeviceNames;

use crate::{
    analytic::{FRAMEWORK, architectures, cut, name_or_default, operating_system, operating_system_build},
    privacy,
};

/// What the hook knows about the process: which one it is and what the person allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Context {
    kind: AppKind,
    /// Whether a report may be written: the consent is answered and error reporting is on.
    reporting: bool,
    /// The installation ID, which is the report's `Sid`.
    installation_id: String,
    /// The stored UI language code, if any (the OS language is read at a panic).
    culture: Option<String>,
    /// Whether the answer is read from the settings file at a panic (a renderer) rather than followed (the service).
    from_file: bool,
}

impl Context {
    fn new(kind: AppKind) -> Self {
        Self {
            kind,
            reporting: false,
            installation_id: String::new(),
            culture: None,
            from_file: kind == AppKind::Renderer,
        }
    }

    /// Takes the answer, the ID and the language from `settings`.
    fn follow(&mut self, settings: &Settings) {
        self.reporting = privacy::may_write_reports(settings);
        settings.general.installation_id.clone_into(&mut self.installation_id);
        self.culture.clone_from(&settings.general.culture);
    }
}

static CONTEXT: Mutex<Option<Context>> = Mutex::new(None);
static HOOK: Once = Once::new();
/// Whether the hook already saw a panic in this process, so Rust's abort of it is told from a crash of its own.
static PANICKED: AtomicBool = AtomicBool::new(false);

/// Runs `change` on the context when the process has installed the hook.
fn with_context(change: impl FnOnce(&mut Context)) {
    if let Some(context) = CONTEXT.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        change(context);
    }
}

/// Installs the panic hook of this process (the previous hook still runs after it). Until the answer is known nothing is written: the
/// service learns it from [`follow`], a renderer reads the settings file here and again at a panic.
pub fn install(kind: AppKind) {
    *CONTEXT.lock().unwrap_or_else(PoisonError::into_inner) = Some(Context::new(kind));
    if kind == AppKind::Renderer {
        with_context(refresh_from_file);
    }
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            on_panic(info);
            previous(info);
        }));
    });
}

/// Follows the service's settings: the answer, the installation ID and the language. Called at the start of the service and after every
/// event of its loop.
pub fn follow(settings: &Settings) {
    with_context(|context| {
        if context.from_file {
            return;
        }
        let allowed = privacy::may_write_reports(settings);
        if context.reporting != allowed {
            tracing::info!(reporting = %if allowed { "on" } else { "off" }, "crash report switch");
        }
        context.follow(settings);
    });
}

/// Reads `Setting/Sucrose.json` without writing anything; a file that is missing or cannot be read says "no".
fn refresh_from_file(context: &mut Context) {
    let settings = setting_dir()
        .and_then(|dir| fs::read(dir.join(SETTINGS_FILE)).ok())
        .and_then(|bytes| Settings::from_slice(&bytes).ok());
    match settings {
        Some(settings) => context.follow(&settings),
        None => context.reporting = false,
    }
}

/// What a panic says about itself.
struct PanicFacts {
    message: String,
    location: String,
    backtrace: String,
}

/// The text of a panic.
fn message_of(info: &PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the panic carried no text".to_owned())
}

impl PanicFacts {
    fn from_hook(info: &PanicHookInfo<'_>, message: String) -> Self {
        let location = info
            .location()
            .map_or_else(String::new, |at| format!("{}:{}:{}", at.file(), at.line(), at.column()));
        Self {
            message,
            location,
            backtrace: Backtrace::force_capture().to_string(),
        }
    }
}

/// What a report is built from besides the panic and the context: the computer, the OS language, the user's profile folder (scrubbed
/// from the texts) and the report's own id.
struct Environment {
    device: DeviceNames,
    ui_language: Option<String>,
    home: Option<String>,
    report_id: String,
}

impl Environment {
    fn read() -> Self {
        Self {
            device: sucrose_platform::device_names(),
            ui_language: sucrose_platform::current().os_ui_language(),
            home: std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok(),
            report_id: privacy::new_installation_id(),
        }
    }
}

/// What [`record_panic`] did.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The report was written to this file.
    Saved(PathBuf),
    /// Reporting is off or not answered: nothing was written.
    Off,
    /// Reporting is on but the report could not be written.
    Failed,
}

/// The hook's work after the panic is logged. Never panics.
fn on_panic(info: &PanicHookInfo<'_>) {
    let message = message_of(info);
    if panic_kind(&message, PANICKED.swap(true, Ordering::SeqCst)) == PanicKind::UnwindAbort {
        // Rust's abort of the panic logged and reported before; the process ends after this call. Its text is Rust's own, never a path.
        tracing::info!(note = %message, "the panic cannot unwind further, the process ends");
        return;
    }
    let facts = PanicFacts::from_hook(info, message);
    tracing::error!(location = %facts.location, "panicked");
    let context = match CONTEXT.try_lock() {
        Ok(guard) => guard.clone(),
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().clone(),
        Err(TryLockError::WouldBlock) => None,
    };
    let Some(mut context) = context else {
        tracing::info!(reporting = %"off", "crash report not saved");
        return;
    };
    if context.from_file {
        refresh_from_file(&mut context);
    }
    if !context.reporting {
        tracing::info!(reporting = %"off", "crash report not saved");
        return;
    }
    let dir = report_dir();
    let _ = record_panic(&facts, &context, dir.as_deref(), &Environment::read());
}

/// Writes the report of one panic into `dir` when `context` allows it. The only place a report is made.
fn record_panic(facts: &PanicFacts, context: &Context, dir: Option<&Path>, environment: &Environment) -> Outcome {
    if !context.reporting {
        tracing::info!(reporting = %"off", "crash report not saved");
        return Outcome::Off;
    }
    let Some(dir) = dir else {
        tracing::warn!("crash report not saved, the OS reports no data folder");
        return Outcome::Failed;
    };
    let report = build_report(facts, context, environment);
    if let Err(field) = report.validate() {
        tracing::warn!(field, "crash report not saved, it would be refused");
        return Outcome::Failed;
    }
    match write_report(dir, &report) {
        Ok(path) => {
            tracing::info!("crash report saved");
            Outcome::Saved(path)
        }
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "crash report not saved");
            Outcome::Failed
        }
    }
}

/// The legacy report of one panic: no user name (D-32), the installation ID as `Sid` (D-43), the profile folder scrubbed from the texts.
fn build_report(facts: &PanicFacts, context: &Context, environment: &Environment) -> CrashReport {
    let scrub = |text: &str| {
        environment
            .home
            .as_deref()
            .map_or_else(|| text.to_owned(), |home| scrub_home(text, home))
    };
    let (app_architecture, process_architecture, processor_architecture) = architectures();
    let language = Language::effective(context.culture.as_deref(), environment.ui_language.as_deref()).0;
    let culture_name = environment
        .ui_language
        .as_deref()
        .map_or_else(|| language.locale().to_owned(), |name| cut(name, 10));
    CrashReport {
        id: environment.report_id.clone(),
        sid: context.installation_id.clone(),
        app_id: context.kind.app_id().to_owned(),
        is_server: false,
        app_name: context.kind.app_name().to_owned(),
        user_name: PLACEHOLDER.to_owned(),
        app_version: cut(&app_version().to_string(), 15),
        exception: exception_object(
            &scrub(&facts.message),
            &scrub(&facts.location),
            &scrub(&facts.backtrace),
        ),
        culture_code: language.code().to_owned(),
        culture_name,
        device_model: name_or_default(environment.device.model.as_deref()),
        is_workstation: true,
        app_framework: FRAMEWORK.to_owned(),
        culture_display: cut(language.name(), 100),
        app_architecture: app_architecture.to_owned(),
        operating_system: operating_system().to_owned(),
        manufacturer_brand: name_or_default(environment.device.manufacturer.as_deref()),
        process_architecture: process_architecture.to_owned(),
        operating_system_build: operating_system_build(),
        processor_architecture: processor_architecture.to_owned(),
        operating_system_architecture: process_architecture.to_owned(),
    }
}

/// Helpers the telemetry tests share: a scratch folder and a valid report.
#[cfg(test)]
pub(crate) mod test_support {
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU32, Ordering},
    };

    use super::*;

    /// A per-process scratch folder, removed on drop.
    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new(name: &str) -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "sucrose-crash-{}-{}-{name}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub const INSTALLATION_ID: &str = "3d3b197b-1833-4444-906f-41ddf733783b";

    /// A valid report with a new id, as the service would write it.
    pub fn sample_report() -> CrashReport {
        let mut report = build_report(
            &PanicFacts {
                message: "it broke".to_owned(),
                location: "src/a.rs:1:2".to_owned(),
                backtrace: "0: a\n1: b".to_owned(),
            },
            &Context {
                reporting: true,
                installation_id: INSTALLATION_ID.to_owned(),
                ..Context::new(AppKind::Service)
            },
            &Environment {
                device: DeviceNames::default(),
                ui_language: Some("en-US".to_owned()),
                home: None,
                report_id: privacy::new_installation_id(),
            },
        );
        report.exception = exception_object("it broke", "src/a.rs:1:2", "0: a\n1: b");
        report
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::crash_report::read_reports;

    use super::{test_support::Scratch, *};

    const ID: &str = "3d3b197b-1833-4444-906f-41ddf733783b";
    const HOME: &str = r"C:\Users\Someone";

    fn facts() -> PanicFacts {
        PanicFacts {
            message: format!(r"could not open {HOME}\Documents\a.txt"),
            location: "apps/sucrose/src/service.rs:10:5".to_owned(),
            backtrace: format!("0: frame at {HOME}\\.cargo\\x.rs\n1: frame two"),
        }
    }

    fn environment() -> Environment {
        Environment {
            device: DeviceNames {
                model: Some("Model A".to_owned()),
                manufacturer: Some("Maker A".to_owned()),
            },
            ui_language: Some("tr-TR".to_owned()),
            home: Some(HOME.to_owned()),
            report_id: privacy::new_installation_id(),
        }
    }

    fn context(kind: AppKind, reporting: bool) -> Context {
        Context {
            reporting,
            installation_id: ID.to_owned(),
            ..Context::new(kind)
        }
    }

    fn files(dir: &Path) -> usize {
        fs::read_dir(dir).map_or(0, Iterator::count)
    }

    #[test]
    fn a_panic_writes_one_report_only_when_reporting_is_allowed() {
        let scratch = Scratch::new("allowed");
        let dir = scratch.0.join("Report");

        // Off: nothing is written, not even the folder.
        assert_eq!(
            record_panic(&facts(), &context(AppKind::Service, false), Some(&dir), &environment()),
            Outcome::Off
        );
        assert!(!dir.exists());

        // Unanswered: the consent is not answered, whatever the switch says.
        let mut settings = Settings::default();
        settings.general.consent_answered = false;
        settings.general.exception_data = true;
        settings.general.installation_id = ID.to_owned();
        let mut unanswered = Context::new(AppKind::Service);
        unanswered.follow(&settings);
        assert!(!unanswered.reporting);
        assert_eq!(
            record_panic(&facts(), &unanswered, Some(&dir), &environment()),
            Outcome::Off
        );
        assert!(!dir.exists());

        // Answered and on: one report.
        settings.general.consent_answered = true;
        let mut allowed = Context::new(AppKind::Service);
        allowed.follow(&settings);
        assert!(allowed.reporting);
        let Outcome::Saved(path) = record_panic(&facts(), &allowed, Some(&dir), &environment()) else {
            panic!("the report is saved");
        };
        assert_eq!(files(&dir), 1);
        let found = read_reports(&dir).expect("listed");
        assert_eq!(found.valid.len(), 1);
        assert_eq!(found.valid[0].0, path);
        assert_eq!(found.valid[0].1.validate(), Ok(()));

        // Answered and the switch off: nothing more.
        settings.general.exception_data = false;
        let mut off = Context::new(AppKind::Service);
        off.follow(&settings);
        assert_eq!(record_panic(&facts(), &off, Some(&dir), &environment()), Outcome::Off);
        assert_eq!(files(&dir), 1, "still the one report");
    }

    #[test]
    fn the_hook_never_panics_when_the_report_folder_cannot_be_written() {
        let scratch = Scratch::new("blocked");
        // A file where the folder should be: the folder cannot be created.
        let blocker = scratch.0.join("Report");
        fs::write(&blocker, b"a file").expect("write");
        let run = |dir: Option<&Path>| {
            std::panic::catch_unwind(|| record_panic(&facts(), &context(AppKind::Renderer, true), dir, &environment()))
        };

        assert_eq!(run(Some(&blocker)).expect("no panic"), Outcome::Failed);
        assert_eq!(run(Some(&blocker.join("deeper"))).expect("no panic"), Outcome::Failed);
        assert_eq!(run(None).expect("no panic"), Outcome::Failed);
        // No installation ID: the report could not be valid, so nothing is written.
        let mut no_id = context(AppKind::Renderer, true);
        no_id.installation_id = String::new();
        let dir = scratch.0.join("Other");
        assert_eq!(
            record_panic(&facts(), &no_id, Some(&dir), &environment()),
            Outcome::Failed
        );
        assert!(!dir.exists());
        assert_eq!(fs::read(&blocker).expect("read"), b"a file", "the blocker is untouched");
    }

    #[test]
    fn the_report_names_the_service_or_the_renderer_and_holds_no_personal_value() {
        let service = build_report(&facts(), &context(AppKind::Service, true), &environment());
        let renderer = build_report(&facts(), &context(AppKind::Renderer, true), &environment());

        assert_eq!(service.app_name, "Sucrose.Service");
        assert_eq!(service.app_id, AppKind::Service.app_id());
        assert_eq!(renderer.app_name, "Sucrose.Renderer");
        assert_eq!(renderer.app_id, AppKind::Renderer.app_id());
        for report in [&service, &renderer] {
            assert_eq!(report.validate(), Ok(()));
            assert_eq!(report.user_name, "-", "D-32");
            assert_eq!(report.sid, ID, "the installation ID, D-43");
            assert_ne!(report.id, report.sid);
            assert_eq!(report.app_framework, "Rust");
            assert_eq!(report.culture_code, "TR");
            assert_eq!(report.culture_name, "tr-TR");
            assert_eq!(report.device_model, "Model A");
            assert_eq!(report.manufacturer_brand, "Maker A");
            let text = serde_json::to_string(report).expect("json");
            assert!(!text.contains("Someone"), "the profile folder is scrubbed: {text}");
            assert!(text.contains("~\\\\Documents\\\\a.txt"), "{text}");
            assert_eq!(report.exception["Location"], "apps/sucrose/src/service.rs:10:5");
        }
        assert_ne!(service.id, renderer.id, "every report has its own id");
    }

    const CHILD_MODE: &str = "SUCROSE_CRASH_TEST_CHILD";

    /// The child half of [`a_real_panic_in_a_child_process_leaves_a_report_only_when_allowed`]: with the marker set it installs the hook as the
    /// service does and panics on a thread; without it (every normal run) it does nothing.
    #[test]
    fn child_entry_of_the_real_panic_test() {
        let Ok(mode) = std::env::var(CHILD_MODE) else {
            return;
        };
        install(AppKind::Service);
        let mut settings = Settings::default();
        settings.general.consent_answered = true;
        settings.general.exception_data = mode == "on";
        settings.general.installation_id = ID.to_owned();
        follow(&settings);
        let _ = std::thread::spawn(|| panic!("a panic on purpose in the child process")).join();
    }

    #[test]
    fn a_real_panic_in_a_child_process_leaves_a_report_only_when_allowed() {
        let exe = std::env::current_exe().expect("the test binary");
        for (mode, expected) in [("on", 1), ("off", 0)] {
            let scratch = Scratch::new(&format!("child-{mode}"));
            let status = std::process::Command::new(&exe)
                .args([
                    "--exact",
                    "crash::tests::child_entry_of_the_real_panic_test",
                    "--test-threads=1",
                ])
                .env(CHILD_MODE, mode)
                .env(sucrose_core::paths::DATA_DIR_ENV, &scratch.0)
                .output()
                .expect("the child runs");
            assert!(
                status.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&status.stdout)
            );
            let dir = scratch.0.join("Cache").join("Report");
            let found = read_reports(&dir).expect("listed");
            assert_eq!(found.valid.len(), expected, "{mode}");
            assert!(found.corrupt.is_empty() && found.busy.is_empty());
            if let Some((_, report)) = found.valid.first() {
                assert_eq!(report.validate(), Ok(()));
                assert_eq!(report.app_name, "Sucrose.Service");
                assert_eq!(report.sid, ID);
                assert_eq!(report.exception["Message"], "a panic on purpose in the child process");
                assert!(
                    report.exception["Location"]
                        .as_str()
                        .is_some_and(|at| at.contains("crash.rs")),
                    "{}",
                    report.exception["Location"]
                );
                assert!(
                    !report.exception["StackTraceString"]
                        .as_str()
                        .unwrap_or_default()
                        .is_empty()
                );
            }
            assert!(
                !dir.exists()
                    || fs::read_dir(&dir)
                        .expect("dir")
                        .all(|entry| { entry.expect("entry").file_name().to_string_lossy().ends_with(".json") }),
                "no temporary file is left"
            );
        }
    }

    const UNWIND_CHILD: &str = "SUCROSE_CRASH_UNWIND_CHILD";

    /// A callback with the C ABI, as a window procedure or an engine callback has: a panic cannot unwind out of it, so Rust raises a second
    /// panic of its own and aborts the process.
    extern "C" fn a_callback_that_panics() {
        panic!("a panic on purpose in a callback");
    }

    /// The child half of [`a_panic_that_cannot_unwind_out_of_a_callback_is_logged_and_reported_once`]: with the marker set it logs to the
    /// given file, installs the hook as the service does with reporting on and panics inside a callback that cannot unwind; without it
    /// (every normal run) it does nothing.
    #[test]
    fn child_entry_of_the_unwind_test() {
        let Some(log) = std::env::var_os(UNWIND_CHILD) else {
            return;
        };
        let file = fs::File::create(log).expect("the child log");
        let subscriber = tracing_subscriber::fmt()
            .with_writer(Mutex::new(file))
            .with_ansi(false)
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("the only subscriber of the child");
        install(AppKind::Service);
        let mut settings = Settings::default();
        settings.general.consent_answered = true;
        settings.general.exception_data = true;
        settings.general.installation_id = ID.to_owned();
        follow(&settings);
        a_callback_that_panics();
    }

    #[test]
    fn a_panic_that_cannot_unwind_out_of_a_callback_is_logged_and_reported_once() {
        let scratch = Scratch::new("unwind");
        let log = scratch.0.join("child.log");
        let exe = std::env::current_exe().expect("the test binary");
        let output = std::process::Command::new(&exe)
            .args([
                "--exact",
                "crash::tests::child_entry_of_the_unwind_test",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(UNWIND_CHILD, &log)
            .env(sucrose_core::paths::DATA_DIR_ENV, &scratch.0)
            .output()
            .expect("the child runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        // The child really ended in Rust's abort of a panic that cannot unwind.
        assert!(!output.status.success(), "the child aborts: {stderr}");
        assert!(stderr.contains("panic in a function that cannot unwind"), "{stderr}");
        let text = fs::read_to_string(&log).expect("the child log reads");
        let panicked: Vec<&str> = text.lines().filter(|line| line.contains("panicked")).collect();
        assert_eq!(panicked.len(), 1, "one line for one panic: {text}");
        assert!(
            panicked[0].contains("ERROR") && panicked[0].contains("crash.rs"),
            "{text}"
        );
        assert_eq!(text.lines().filter(|line| line.contains("ERROR")).count(), 1, "{text}");
        let abort: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("cannot unwind further"))
            .collect();
        assert_eq!(abort.len(), 1, "{text}");
        assert!(
            abort[0].contains(" INFO ") && abort[0].contains("panic in a function that cannot unwind"),
            "{text}"
        );
        // One report, of the panic itself: Rust's abort is not a second crash.
        let found = read_reports(&scratch.0.join("Cache").join("Report")).expect("listed");
        assert_eq!(found.valid.len(), 1, "{text}");
        assert_eq!(
            found.valid[0].1.exception["Message"],
            "a panic on purpose in a callback"
        );
    }
}

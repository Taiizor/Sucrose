//! The Portal's panic hook and the hand-over to the crash process (SVC-05, D-31, planner proposal P9).
//!
//! A panic in the Portal (the properties editor runs inside it) is logged as `panicked` with its source location and starts
//! `sucrose-portal.exe --crash`, the same executable as a separate process, so the dialog can appear although this process is the one
//! that crashed. The crashed Portal gives that process, on its stdin, one JSON [`CrashPayload`]: the panic and what this Portal last
//! knew from the service (the language, the theme mode, whether reporting is allowed, the installation ID). The crash process never reads
//! `Sucrose.json` (D-11) and never starts the service; it writes the report itself, only when the payload says reporting is allowed
//! (the consent answered and Automatic Error Reporting on, D-017, D-42), and then shows the dialog ([`crate::crash_window`]).
//!
//! The hook does no `unwrap`, takes its state with `try_lock` and swallows every error of its own work: a failure to start the crash
//! process ends in a log line, never in a second panic. It hands over once per process, so a cascade of panics opens one dialog, and the
//! crash process installs no hook, so it cannot start another crash process.
//!
//! GPUI runs its tasks and window events inside window procedures, which cannot unwind: a panic there makes Rust raise a second panic of
//! its own ("panic in a function that cannot unwind") and abort the Portal after the hook ran for it again. That second call is the end of
//! the panic already logged ([`panic_kind`]), so it is one `INFO` line with Rust's fixed text, never a second `panicked`.

use std::{
    backtrace::Backtrace,
    collections::hash_map::RandomState,
    hash::{BuildHasher as _, Hasher as _},
    io::{Read, Write as _},
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Mutex, Once, PoisonError, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sucrose_core::{
    crash_report::{
        AppKind, CrashReport, PLACEHOLDER, PanicKind, exception_object, panic_kind, scrub_home, write_report,
    },
    language::Language,
    settings::ThemeMode,
    version::app_version,
};
use sucrose_ipc::portal::PortalSettings;
use sucrose_platform::DeviceNames;

/// The most bytes the crash process reads from its stdin (and the most the hook writes): a payload is cut, never read without bound.
pub const MAX_PAYLOAD_BYTES: usize = 256 * 1024;

/// The environment variable that makes a `crash-test` build panic once (verification only; it is not an app flag).
pub const CRASH_TEST_VARIABLE: &str = "SUCROSE_CRASH_TEST";

/// The message of the deliberate panic of a `crash-test` build; the only message the log line `panicked` repeats.
pub const CRASH_TEST_MESSAGE: &str = "crash test";

/// How long the hook waits for the crash process to take the payload before the crashed Portal goes on.
const HAND_OVER_WAIT: Duration = Duration::from_secs(15);

/// What a text the computer does not give is reported as (the legacy `SMMRG.Default`).
const UNREADABLE: &str = "Default";

/// The text of `AppFramework`: this build has no .NET framework.
const FRAMEWORK: &str = "Rust";

/// What the crashed Portal hands to the crash process. The JSON has exactly these keys; a key that is missing reads as reporting off, English,
/// the OS theme, an empty ID and the focus taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrashPayload {
    /// The process that crashed: `Portal`.
    pub kind: String,
    /// The text of the panic.
    pub message: String,
    /// Where it happened (`file:line:column`).
    pub location: String,
    /// The backtrace.
    pub backtrace: String,
    /// The language the Portal showed (a two-letter code), or `null` when it had none.
    pub culture: Option<String>,
    /// Whether the Portal showed the dark theme; `null` follows the OS (the mode System).
    pub theme_dark: Option<bool>,
    /// Whether a report may be written: the consent is answered and Automatic Error Reporting is on.
    pub reporting_allowed: bool,
    /// The installation ID, empty when the service had not told it yet.
    pub installation_id: String,
    /// Whether the crashed Portal ran with `--no-focus` (automated checks), so the crash window takes no focus either.
    pub no_focus: bool,
}

impl Default for CrashPayload {
    fn default() -> Self {
        Self {
            kind: "Portal".to_owned(),
            message: String::new(),
            location: String::new(),
            backtrace: String::new(),
            culture: None,
            theme_dark: None,
            reporting_allowed: false,
            installation_id: String::new(),
            no_focus: false,
        }
    }
}

/// What the Portal last knew from the service, kept for the hook (a panic cannot ask the service).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Context {
    culture: Option<String>,
    theme_dark: Option<bool>,
    reporting_allowed: bool,
    installation_id: String,
    no_focus: bool,
}

impl Context {
    const fn empty() -> Self {
        Self {
            culture: None,
            theme_dark: None,
            reporting_allowed: false,
            installation_id: String::new(),
            no_focus: false,
        }
    }

    /// Takes the language, the theme mode, the answer and the ID from `settings`.
    fn follow(&mut self, settings: &PortalSettings) {
        self.culture.clone_from(&settings.culture);
        self.theme_dark = match settings.theme_mode {
            ThemeMode::Light => Some(false),
            ThemeMode::Dark => Some(true),
            ThemeMode::System => None,
        };
        // Reporting counts only after the consent was answered (D-42): before that both switches are off whatever is stored.
        self.reporting_allowed = settings.consent_answered && settings.exception_data;
        settings.installation_id.clone_into(&mut self.installation_id);
    }
}

static CONTEXT: Mutex<Context> = Mutex::new(Context::empty());
static HOOK: Once = Once::new();
static HANDED_OVER: AtomicBool = AtomicBool::new(false);
/// Whether the hook already saw a panic in this process, so Rust's abort of it is told from a crash of its own.
static PANICKED: AtomicBool = AtomicBool::new(false);

/// Keeps what the crash dialog will need: called with the settings of every Welcome and every change the service reports.
pub fn update_context(settings: &PortalSettings) {
    CONTEXT.lock().unwrap_or_else(PoisonError::into_inner).follow(settings);
}

/// Installs the panic hook of this Portal (the previous hook still runs after it). Until the first Welcome the context says reporting off
/// and no ID, so a crash before the service answered writes nothing.
pub fn install(no_focus: bool) {
    CONTEXT.lock().unwrap_or_else(PoisonError::into_inner).no_focus = no_focus;
    HOOK.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            on_panic(info);
            previous(info);
        }));
    });
}

/// The facts of one panic.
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

/// The hook's work. Never panics.
fn on_panic(info: &PanicHookInfo<'_>) {
    let message = message_of(info);
    if panic_kind(&message, PANICKED.swap(true, Ordering::SeqCst)) == PanicKind::UnwindAbort {
        // Rust's abort of the panic logged before; the Portal ends after this call. Its text is Rust's own, never a path.
        tracing::info!(note = %message, "the panic cannot unwind further, the process ends");
        return;
    }
    let facts = PanicFacts::from_hook(info, message);
    // The text of a panic can hold a path, so the log keeps the location only (the one text it repeats is the deliberate crash-test panic).
    if facts.message == CRASH_TEST_MESSAGE {
        tracing::error!(location = %facts.location, note = %CRASH_TEST_MESSAGE, "panicked");
    } else {
        tracing::error!(location = %facts.location, "panicked");
    }
    if HANDED_OVER.swap(true, Ordering::SeqCst) {
        return;
    }
    let context = match CONTEXT.try_lock() {
        Ok(guard) => guard.clone(),
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().clone(),
        Err(TryLockError::WouldBlock) => Context::empty(),
    };
    let payload = payload_for(&facts.message, &facts.location, &facts.backtrace, &context);
    if hand_over(&payload) {
        tracing::info!("crash process started");
    } else {
        tracing::warn!("the crash process could not be started");
    }
}

/// The payload of one panic and the last context.
fn payload_for(message: &str, location: &str, backtrace: &str, context: &Context) -> CrashPayload {
    CrashPayload {
        kind: "Portal".to_owned(),
        message: message.to_owned(),
        location: location.to_owned(),
        backtrace: backtrace.to_owned(),
        culture: context.culture.clone(),
        theme_dark: context.theme_dark,
        reporting_allowed: context.reporting_allowed,
        installation_id: context.installation_id.clone(),
        no_focus: context.no_focus,
    }
}

/// `text` cut to about its first half, never inside a character.
fn halve(text: &mut String) {
    let mut keep = text.len() / 2;
    while keep > 0 && !text.is_char_boundary(keep) {
        keep -= 1;
    }
    text.truncate(keep);
}

/// The JSON of `payload`, at most [`MAX_PAYLOAD_BYTES`]: while it is too long the longest of the three texts is cut in half.
#[must_use]
pub fn encode(payload: &CrashPayload) -> Vec<u8> {
    let mut payload = payload.clone();
    loop {
        let bytes = serde_json::to_vec(&payload).unwrap_or_default();
        if bytes.len() <= MAX_PAYLOAD_BYTES {
            return bytes;
        }
        let longest = [&mut payload.backtrace, &mut payload.message, &mut payload.location]
            .into_iter()
            .max_by_key(|text| text.len());
        match longest {
            Some(text) if !text.is_empty() => halve(text),
            // Nothing left to cut: what remains is the fixed part, which is far below the cap.
            _ => return bytes,
        }
    }
}

/// Whether the value of [`CRASH_TEST_VARIABLE`] arms the deliberate panic: only `portal`.
#[cfg(any(test, feature = "crash-test"))]
fn crash_test_armed(value: Option<&str>) -> bool {
    value == Some("portal")
}

/// How long after the window opened a `crash-test` build panics, so the window has drawn (planner assumption P7).
#[cfg(feature = "crash-test")]
const CRASH_TEST_DELAY: Duration = Duration::from_secs(5);

/// The deliberate crash of a `crash-test` build: with `SUCROSE_CRASH_TEST=portal` set, the Portal panics once, [`CRASH_TEST_DELAY`] after its
/// window opened, with the message [`CRASH_TEST_MESSAGE`]. The feature is off by default and built only into `target/crash-test` (never in CI
/// or a release), and the variable is no app flag; the dialog's Restart removes it, so a restart does not crash again.
#[cfg(feature = "crash-test")]
pub fn arm_crash_test(cx: &mut gpui_kit::App) {
    if !crash_test_armed(std::env::var(CRASH_TEST_VARIABLE).ok().as_deref()) {
        return;
    }
    tracing::warn!(
        seconds = CRASH_TEST_DELAY.as_secs(),
        "crash test armed, the Portal panics on purpose"
    );
    cx.spawn(async move |cx| {
        cx.background_executor().timer(CRASH_TEST_DELAY).await;
        panic!("{CRASH_TEST_MESSAGE}");
    })
    .detach();
}

/// The command that starts the crash process: this executable with `--crash` (and `--no-focus` for an automated check) and a piped stdin.
fn crash_command(exe: &Path, no_focus: bool) -> Command {
    let mut command = Command::new(exe);
    command.arg("--crash");
    if no_focus {
        command.arg("--no-focus");
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Starts the crash process and gives it the payload. `false` when it could not be started or did not take the payload in time.
fn hand_over(payload: &CrashPayload) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Ok(mut child) = sucrose_platform::spawn_detached(&mut crash_command(&exe, payload.no_focus)) else {
        return false;
    };
    let Some(mut stdin) = child.stdin.take() else {
        return false;
    };
    let bytes = encode(payload);
    let (done, taken) = std::sync::mpsc::channel();
    // A thread writes, because a crash process that starts slowly (a virus scan) would otherwise hold the crashed Portal here.
    let writer = std::thread::Builder::new()
        .name("crash-hand-over".to_owned())
        .spawn(move || {
            let written = stdin.write_all(&bytes).is_ok();
            drop(stdin);
            let _ = done.send(written);
        });
    writer.is_ok() && taken.recv_timeout(HAND_OVER_WAIT).unwrap_or(false)
}

/// The command that starts the Portal again from the dialog: this executable with no argument and without the crash-test variable, so a
/// crash-test build does not crash the same way again.
#[must_use]
pub fn restart_command(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command.env_remove(CRASH_TEST_VARIABLE);
    command
}

/// What the crash process reads from `reader`: at most [`MAX_PAYLOAD_BYTES`] bytes. A payload that cannot be read as the JSON of
/// [`CrashPayload`] (cut, or not ours) reads as the default one: reporting off, no details.
pub fn read_payload(reader: impl Read) -> CrashPayload {
    let mut bytes = Vec::new();
    // A read that fails half way keeps what came.
    let _ = reader.take(MAX_PAYLOAD_BYTES as u64).read_to_end(&mut bytes);
    match serde_json::from_slice(&bytes) {
        Ok(payload) => payload,
        Err(_) => {
            tracing::warn!(
                bytes = bytes.len(),
                "the crash details cannot be read, the dialog shows none"
            );
            CrashPayload::default()
        }
    }
}

/// What a report is built from besides the payload: the computer, the OS language, the user's profile folder (scrubbed from the texts)
/// and the report's own id.
pub struct ReportEnvironment {
    /// The product name and the maker of the computer.
    pub device: DeviceNames,
    /// The OS UI language.
    pub ui_language: Option<String>,
    /// The user's profile folder, scrubbed from the texts of the report.
    pub home: Option<String>,
    /// The report's own id (a GUID).
    pub report_id: String,
}

impl ReportEnvironment {
    /// Reads the environment of this process.
    #[must_use]
    pub fn read() -> Self {
        Self {
            device: sucrose_platform::device_names(),
            ui_language: sucrose_platform::current().os_ui_language(),
            home: std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok(),
            report_id: new_guid(),
        }
    }
}

/// What [`save_report`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The report was written to this file.
    Saved(PathBuf),
    /// Reporting is off or not answered: nothing was written.
    Off,
    /// Reporting is allowed but the report could not be written.
    Failed,
}

/// Writes the report of `payload` into `dir` when the payload allows it. The only place the crash process makes a report.
pub fn save_report(payload: &CrashPayload, dir: Option<&Path>, environment: &ReportEnvironment) -> Outcome {
    if !payload.reporting_allowed {
        tracing::info!(reporting = %"off", "crash report not saved");
        return Outcome::Off;
    }
    let Some(dir) = dir else {
        tracing::warn!("crash report not saved, the OS reports no data folder");
        return Outcome::Failed;
    };
    let report = build_report(payload, environment);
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

/// `text` cut at `units` UTF-16 code units, never inside a character.
fn cut(text: &str, units: usize) -> String {
    let mut used = 0;
    let mut kept = String::new();
    for character in text.chars() {
        used += character.len_utf16();
        if used > units {
            break;
        }
        kept.push(character);
    }
    kept
}

/// The name, or the legacy default where the computer gives none.
fn name_or_default(name: Option<&str>) -> String {
    name.map_or_else(|| UNREADABLE.to_owned(), |name| cut(name, 250))
}

/// The architecture of this build in the three spellings the legacy fields use: the app, the process and the processor.
const fn architectures() -> (&'static str, &'static str, &'static str) {
    if cfg!(target_arch = "x86_64") {
        ("x64", "X64", "AMD64")
    } else if cfg!(target_arch = "x86") {
        ("x86", "X86", "x86")
    } else if cfg!(target_arch = "aarch64") {
        ("ARM64", "Arm64", "ARM64")
    } else {
        ("Unknown", "Unknown", "Unknown")
    }
}

/// The OS name as the legacy report writes it.
fn operating_system() -> &'static str {
    if cfg!(windows) {
        if sucrose_platform::os_build() >= 22_000 {
            "Windows11"
        } else {
            "Windows10"
        }
    } else if cfg!(target_os = "macos") {
        "MacOS"
    } else {
        "Linux"
    }
}

/// The OS build as the legacy text without the update revision; `0` where the OS has no build number.
fn operating_system_build() -> String {
    match sucrose_platform::os_build() {
        0 => "0".to_owned(),
        build => format!("10.0.{build}"),
    }
}

/// A random version 4 GUID. The bytes come from two values of std's randomly keyed `RandomState`, mixed with the process id and the time, so
/// no crate is added and nothing of the computer is read (the service makes its ids the same way).
fn new_guid() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let mut bytes = [0_u8; 16];
    for (index, half) in bytes.chunks_mut(8).enumerate() {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.write_u128(nanos);
        hasher.write_usize(index);
        half.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = |range: std::ops::Range<usize>| {
        bytes[range]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    format!(
        "{}-{}-{}-{}-{}",
        hex(0..4),
        hex(4..6),
        hex(6..8),
        hex(8..10),
        hex(10..16)
    )
}

/// The legacy report of one panic of the Portal: no user name (D-32), the installation ID as `Sid` (D-43), the profile folder scrubbed from the texts.
fn build_report(payload: &CrashPayload, environment: &ReportEnvironment) -> CrashReport {
    let scrub = |text: &str| {
        environment
            .home
            .as_deref()
            .map_or_else(|| text.to_owned(), |home| scrub_home(text, home))
    };
    let (app_architecture, process_architecture, processor_architecture) = architectures();
    let language = Language::effective(payload.culture.as_deref(), environment.ui_language.as_deref()).0;
    let culture_name = environment
        .ui_language
        .as_deref()
        .map_or_else(|| language.locale().to_owned(), |name| cut(name, 10));
    let kind = AppKind::Portal;
    CrashReport {
        id: environment.report_id.clone(),
        sid: payload.installation_id.clone(),
        app_id: kind.app_id().to_owned(),
        is_server: false,
        app_name: kind.app_name().to_owned(),
        user_name: PLACEHOLDER.to_owned(),
        app_version: cut(&app_version().to_string(), 15),
        exception: exception_object(
            &scrub(&payload.message),
            &scrub(&payload.location),
            &scrub(&payload.backtrace),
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

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicU32, Ordering as AtomicOrdering},
    };

    use sucrose_core::crash_report::{PORTAL_APP_ID, read_reports};

    use super::*;

    /// A per-process scratch folder, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "sucrose-portal-crash-{}-{}-{name}",
                std::process::id(),
                COUNTER.fetch_add(1, AtomicOrdering::Relaxed)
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

    const ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";
    const REPORT_ID: &str = "3d3b197b-1833-4444-906f-41ddf733783b";

    fn environment() -> ReportEnvironment {
        ReportEnvironment {
            device: DeviceNames {
                model: Some("Model A".to_owned()),
                manufacturer: None,
            },
            ui_language: Some("en-US".to_owned()),
            home: Some("C:\\Users\\someone".to_owned()),
            report_id: REPORT_ID.to_owned(),
        }
    }

    fn allowed_payload() -> CrashPayload {
        CrashPayload {
            message: "it broke at C:\\Users\\someone\\x".to_owned(),
            location: "src/a.rs:1:2".to_owned(),
            backtrace: "0: a\n1: b".to_owned(),
            culture: Some("EN".to_owned()),
            theme_dark: Some(true),
            reporting_allowed: true,
            installation_id: ID.to_owned(),
            ..CrashPayload::default()
        }
    }

    #[test]
    fn crash_payload_holds_the_message_location_trace_and_the_last_settings() {
        let settings = PortalSettings {
            culture: Some("DE".to_owned()),
            theme_mode: ThemeMode::Dark,
            consent_answered: true,
            exception_data: true,
            installation_id: ID.to_owned(),
            ..PortalSettings::default()
        };
        let mut context = Context::empty();
        context.follow(&settings);
        context.no_focus = true;
        let payload = payload_for("boom", "src/a.rs:3:4", "0: frame", &context);
        let json: serde_json::Value = serde_json::from_slice(&encode(&payload)).expect("the payload is JSON");
        let object = json.as_object().expect("an object");
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "backtrace",
                "culture",
                "installation_id",
                "kind",
                "location",
                "message",
                "no_focus",
                "reporting_allowed",
                "theme_dark"
            ]
        );
        assert_eq!(object["kind"], "Portal");
        assert_eq!(object["message"], "boom");
        assert_eq!(object["location"], "src/a.rs:3:4");
        assert_eq!(object["backtrace"], "0: frame");
        assert_eq!(object["culture"], "DE");
        assert_eq!(object["theme_dark"], true);
        assert_eq!(object["reporting_allowed"], true);
        assert_eq!(object["installation_id"], ID);
        assert_eq!(object["no_focus"], true);
        // The same JSON reads back as the same payload.
        assert_eq!(read_payload(encode(&payload).as_slice()), payload);
    }

    #[test]
    fn a_crash_before_the_welcome_hands_over_reporting_off_and_no_id() {
        let payload = payload_for("boom", "", "", &Context::empty());
        assert!(!payload.reporting_allowed);
        assert!(payload.installation_id.is_empty());
        // The consent is not answered yet: the stored switches count for nothing.
        let mut context = Context::empty();
        context.follow(&PortalSettings {
            exception_data: true,
            consent_answered: false,
            ..PortalSettings::default()
        });
        assert!(!context.reporting_allowed);
        // The mode System follows the OS.
        assert_eq!(context.theme_dark, None);
    }

    #[test]
    fn a_missing_key_reads_as_reporting_off_english_the_os_theme_and_no_id() {
        let payload = read_payload(&br#"{"message":"only this"}"#[..]);
        assert_eq!(payload.message, "only this");
        assert!(!payload.reporting_allowed);
        assert_eq!(payload.culture, None);
        assert_eq!(payload.theme_dark, None);
        assert!(payload.installation_id.is_empty());
        assert!(!payload.no_focus);
        // Not JSON, or cut: the default payload, with reporting off.
        for bad in [&b"not json"[..], &b"{\"message\":\"cut"[..], &b""[..]] {
            assert_eq!(read_payload(bad), CrashPayload::default());
        }
    }

    #[test]
    fn a_payload_over_the_cap_is_cut_and_the_read_stops_at_the_cap() {
        let payload = CrashPayload {
            backtrace: "frame\n".repeat(200_000),
            message: "m".repeat(10),
            ..allowed_payload()
        };
        let bytes = encode(&payload);
        assert!(bytes.len() <= MAX_PAYLOAD_BYTES, "{}", bytes.len());
        let read = read_payload(bytes.as_slice());
        assert_eq!(read.installation_id, ID);
        assert!(read.backtrace.starts_with("frame"));
        // A reader with more than the cap is read only up to the cap.
        struct Endless(usize);
        impl Read for Endless {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                self.0 += buffer.len();
                buffer.fill(b'x');
                Ok(buffer.len())
            }
        }
        let mut endless = Endless(0);
        let _ = read_payload(&mut endless);
        assert!(endless.0 <= MAX_PAYLOAD_BYTES + 64 * 1024, "{}", endless.0);
    }

    #[test]
    fn crash_no_report_is_written_when_reporting_is_off_or_unanswered() {
        let scratch = Scratch::new("off");
        for payload in [
            // Off, answered.
            CrashPayload {
                reporting_allowed: false,
                ..allowed_payload()
            },
            // A crash before the Welcome: off and no ID.
            CrashPayload::default(),
        ] {
            assert_eq!(save_report(&payload, Some(&scratch.0), &environment()), Outcome::Off);
        }
        assert!(!scratch.0.join("Report").exists());
        assert_eq!(fs::read_dir(&scratch.0).expect("lists").count(), 0);
        // Allowed but without an ID: the server would refuse it, so nothing is written either.
        let no_id = CrashPayload {
            installation_id: String::new(),
            ..allowed_payload()
        };
        assert_eq!(save_report(&no_id, Some(&scratch.0), &environment()), Outcome::Failed);
        assert_eq!(fs::read_dir(&scratch.0).expect("lists").count(), 0);
    }

    #[test]
    fn crash_a_report_is_written_once_with_the_portal_app_id_when_allowed() {
        let scratch = Scratch::new("on");
        let outcome = save_report(&allowed_payload(), Some(&scratch.0), &environment());
        let Outcome::Saved(path) = outcome else {
            panic!("the report is saved, not {outcome:?}");
        };
        assert!(path.starts_with(&scratch.0));
        let reports = read_reports(&scratch.0).expect("the folder reads");
        assert_eq!(reports.valid.len(), 1);
        assert!(reports.corrupt.is_empty());
        let (_, report) = &reports.valid[0];
        assert_eq!(report.app_id, PORTAL_APP_ID);
        assert_eq!(report.app_name, "Sucrose.Portal");
        assert_eq!(report.user_name, "-");
        assert_eq!(report.sid, ID);
        assert_eq!(report.id, REPORT_ID);
        assert_eq!(report.app_framework, "Rust");
        assert_eq!(report.validate(), Ok(()));
        // The profile folder never reaches the report.
        let text = serde_json::to_string(&report.exception).expect("serializes");
        assert!(!text.contains("someone"), "{text}");
        assert!(text.contains('~'), "{text}");
    }

    #[test]
    fn crash_restart_starts_the_portal_without_the_crash_test_variable() {
        let command = restart_command(Path::new("sucrose-portal.exe"));
        assert_eq!(command.get_program(), "sucrose-portal.exe");
        assert_eq!(command.get_args().count(), 0, "no argument, so no --crash");
        let removed: Vec<_> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name.to_owned())
            .collect();
        assert_eq!(removed, [std::ffi::OsString::from(CRASH_TEST_VARIABLE)]);
    }

    #[test]
    fn the_crash_process_command_has_the_flag_and_a_piped_stdin() {
        let plain = crash_command(Path::new("p.exe"), false);
        assert_eq!(plain.get_args().collect::<Vec<_>>(), ["--crash"]);
        let quiet = crash_command(Path::new("p.exe"), true);
        assert_eq!(quiet.get_args().collect::<Vec<_>>(), ["--crash", "--no-focus"]);
    }

    #[test]
    fn crash_test_feature_is_off_in_a_default_build() {
        let built_in = cfg!(feature = "crash-test");
        assert!(!built_in, "the deliberate crash is built only into target/crash-test");
        // Only the exact value arms it.
        assert!(crash_test_armed(Some("portal")));
        for other in [None, Some(""), Some("1"), Some("Portal"), Some("service")] {
            assert!(!crash_test_armed(other), "{other:?}");
        }
        // No CI job names the feature, and the xtask checks do not turn it on.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let mut checked = 0;
        for folder in [root.join(".github").join("workflows"), root.join("xtask").join("src")] {
            for entry in fs::read_dir(&folder).expect("the folder reads").flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let text = fs::read_to_string(&path).unwrap_or_default();
                assert!(
                    !text.contains("crash-test"),
                    "{} names the crash-test feature",
                    path.display()
                );
                checked += 1;
            }
        }
        assert!(checked >= 3, "the scan found the workflow and xtask files: {checked}");
    }

    #[test]
    fn a_guid_is_a_random_version_four_one() {
        let (one, two) = (new_guid(), new_guid());
        assert_ne!(one, two);
        let probe = CrashReport {
            id: one.clone(),
            ..{
                let scratch = Scratch::new("guid");
                let Outcome::Saved(_) = save_report(&allowed_payload(), Some(&scratch.0), &environment()) else {
                    panic!("saved");
                };
                read_reports(&scratch.0).expect("reads").valid.remove(0).1
            }
        };
        assert_eq!(probe.validate(), Ok(()));
        assert_eq!(&one[14..15], "4");
    }

    const UNWIND_CHILD: &str = "SUCROSE_PORTAL_UNWIND_CHILD";

    /// A callback with the C ABI, as GPUI's window procedure has: a panic cannot unwind out of it, so Rust raises a second panic of its
    /// own and aborts the process.
    extern "C" fn a_callback_that_panics() {
        panic!("a panic on purpose in a callback");
    }

    /// The child half of [`a_panic_that_cannot_unwind_out_of_a_callback_is_logged_once`]: with the marker set it logs to the given file,
    /// installs the hook as the Portal does and panics inside a callback that cannot unwind; without it (every normal run) it does nothing.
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
        install(true);
        // A test binary is no Portal: no crash process is started, the hand-over counts as done.
        HANDED_OVER.store(true, Ordering::SeqCst);
        a_callback_that_panics();
    }

    #[test]
    fn a_panic_that_cannot_unwind_out_of_a_callback_is_logged_once() {
        let scratch = Scratch::new("unwind");
        let log = scratch.0.join("child.log");
        let exe = std::env::current_exe().expect("the test binary");
        let output = Command::new(&exe)
            .args([
                "--exact",
                "crash::tests::child_entry_of_the_unwind_test",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(UNWIND_CHILD, &log)
            .output()
            .expect("the child runs");
        let stderr = String::from_utf8_lossy(&output.stderr);
        // The child really ended in Rust's abort of a panic that cannot unwind, as a crashed Portal does.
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
        // Rust's own abort is one lower line that names it.
        let abort: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("cannot unwind further"))
            .collect();
        assert_eq!(abort.len(), 1, "{text}");
        assert!(
            abort[0].contains(" INFO ") && abort[0].contains("panic in a function that cannot unwind"),
            "{text}"
        );
    }
}

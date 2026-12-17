//! The crash report of the background processes and the Portal (SVC-05, D-017, D-32, D-42): the legacy `ThrowExceptionData` model,
//! its folder and its atomic write. No OS code lives here; the callers read the computer and decide whether a report may be written
//! at all (`Automatic Error Reporting` on and the consent answered).
//!
//! The JSON names and their order are those of the C# `ThrowExceptionData` (`src/Shared/Sucrose.Shared.Space/Model/ThrowExceptionData.cs`),
//! the file is `<data>/Cache/Report/<report id>.json` as the legacy Watchdog wrote it, and [`CrashReport::validate`] holds the rules of the
//! server's `ThrowExceptionController`, so a report that passes it is one the server accepts. What is personal stays out: the user name is
//! the placeholder `-` (D-32) and `Sid` is the random installation ID (D-43), not a hash of the user, the model and the maker.

use std::{
    fs::{self, File},
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::paths;

/// The most characters the server takes for the text of the `Exception` object (`$"{Exception}".Length > 50000` is refused).
pub const MAX_EXCEPTION_CHARS: usize = 50_000;

/// What a personal text is sent as (D-32): the user name.
pub const PLACEHOLDER: &str = "-";

/// The app id of the Portal (and its editor): the legacy MD5-GUID of `Sucrose.Portal`.
pub const PORTAL_APP_ID: &str = "60e91620-b15f-80c8-8d03-588ceec2353b";

/// The app id of the service: the legacy MD5-GUID of `Sucrose.Service`.
pub const SERVICE_APP_ID: &str = "2d0dcbc3-7158-0e26-6fc0-6e09d9a1fff7";

/// The app id of a wallpaper renderer: the legacy MD5-GUID of `Sucrose.Renderer`.
pub const RENDERER_APP_ID: &str = "f2ffee3a-e4b2-e172-ea43-a3f43314d228";

/// The folder of the reports inside the cache folder (legacy `Cache\Report`).
const REPORT_FOLDER: &str = "Report";

/// The extension of a report file.
const REPORT_EXTENSION: &str = "json";

/// The largest report file that is read; a bigger file is not one of ours (the text of the exception is cut at
/// [`MAX_EXCEPTION_CHARS`], so a real report is well under this).
const MAX_REPORT_BYTES: u64 = 1024 * 1024;

/// Which process a report is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    /// The Portal and its editor (the legacy name `Sucrose.Portal`).
    Portal,
    /// The service (`Sucrose.Service`: the Rust processes have no legacy counterpart).
    Service,
    /// A wallpaper renderer (`Sucrose.Renderer`).
    Renderer,
}

impl AppKind {
    /// The `AppName` of the report.
    #[must_use]
    pub const fn app_name(self) -> &'static str {
        match self {
            Self::Portal => "Sucrose.Portal",
            Self::Service => "Sucrose.Service",
            Self::Renderer => "Sucrose.Renderer",
        }
    }

    /// The `AppId` of the report: the legacy MD5-GUID (`Unique.Generate`) of [`AppKind::app_name`], fixed so that no MD5 runs in the app.
    #[must_use]
    pub const fn app_id(self) -> &'static str {
        match self {
            Self::Portal => PORTAL_APP_ID,
            Self::Service => SERVICE_APP_ID,
            Self::Renderer => RENDERER_APP_ID,
        }
    }
}

/// One crash report in the legacy `ThrowExceptionData` layout (the JSON names and their order are the legacy ones).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CrashReport {
    /// The report's own id, a new random GUID; it names the file.
    pub id: String,
    /// The installation ID (D-43); the server keeps it as the reporter.
    pub sid: String,
    /// The app id, see [`AppKind::app_id`].
    pub app_id: String,
    /// Whether the OS is a server edition.
    pub is_server: bool,
    /// The app name, see [`AppKind::app_name`] (at most 100 characters).
    pub app_name: String,
    /// The placeholder [`PLACEHOLDER`] (at most 250 characters).
    pub user_name: String,
    /// The version of this app as the C# app writes it (at most 15 characters).
    pub app_version: String,
    /// The exception as an object, see [`exception_object`].
    pub exception: Value,
    /// The language code in capitals (at most 2 characters).
    pub culture_code: String,
    /// The culture name such as `en-US` (at most 10 characters).
    pub culture_name: String,
    /// The product name of the computer (at most 250 characters).
    pub device_model: String,
    /// Whether the OS is a workstation edition.
    pub is_workstation: bool,
    /// The framework the app runs on: `Rust` (at most 25 characters).
    pub app_framework: String,
    /// The native name of the language (at most 100 characters).
    pub culture_display: String,
    /// The architecture of the app (at most 10 characters).
    pub app_architecture: String,
    /// The OS name (at most 50 characters).
    pub operating_system: String,
    /// The maker of the computer (at most 250 characters).
    pub manufacturer_brand: String,
    /// The architecture of the process (at most 10 characters).
    pub process_architecture: String,
    /// The OS build (at most 25 characters).
    pub operating_system_build: String,
    /// The architecture of the processor (at most 10 characters).
    pub processor_architecture: String,
    /// The architecture of the OS (at most 25 characters).
    pub operating_system_architecture: String,
}

impl CrashReport {
    /// The texts the server requires and their most characters (UTF-16 code units, as C# counts), in payload order.
    fn limits(&self) -> [(&'static str, &str, usize); 15] {
        [
            ("AppName", &self.app_name, 100),
            ("UserName", &self.user_name, 250),
            ("AppVersion", &self.app_version, 15),
            ("CultureCode", &self.culture_code, 2),
            ("CultureName", &self.culture_name, 10),
            ("DeviceModel", &self.device_model, 250),
            ("AppFramework", &self.app_framework, 25),
            ("CultureDisplay", &self.culture_display, 100),
            ("AppArchitecture", &self.app_architecture, 10),
            ("OperatingSystem", &self.operating_system, 50),
            ("ManufacturerBrand", &self.manufacturer_brand, 250),
            ("ProcessArchitecture", &self.process_architecture, 10),
            ("OperatingSystemBuild", &self.operating_system_build, 25),
            ("ProcessorArchitecture", &self.processor_architecture, 10),
            ("OperatingSystemArchitecture", &self.operating_system_architecture, 25),
        ]
    }

    /// Checks what the server's `ThrowExceptionController` checks: the three ids are GUIDs, the `Exception` is an object, no required
    /// text is empty, no text is longer than its limit and the text of the exception stays within [`MAX_EXCEPTION_CHARS`].
    ///
    /// # Errors
    ///
    /// The JSON name of the first field the server would refuse; never a value.
    pub fn validate(&self) -> Result<(), &'static str> {
        for (name, value) in [("Id", &self.id), ("Sid", &self.sid), ("AppId", &self.app_id)] {
            if !is_guid(value) {
                return Err(name);
            }
        }
        if !self.exception.is_object() {
            return Err("Exception");
        }
        if let Some((name, ..)) = self.limits().into_iter().find(|(_, value, _)| value.is_empty()) {
            return Err(name);
        }
        if let Some((name, ..)) = self
            .limits()
            .into_iter()
            .find(|(_, value, limit)| utf16_len(value) > *limit)
        {
            return Err(name);
        }
        if exception_text_len(&self.exception) > MAX_EXCEPTION_CHARS {
            return Err("Exception");
        }
        Ok(())
    }
}

/// Whether `text` is a GUID in the "D" form.
fn is_guid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// The UTF-16 code units of `text`: the length C# gives it.
fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The length the server measures for an `Exception` object: the indented JSON text of the object (`JObject.ToString()`), in UTF-16
/// code units, with every line break counted as two characters (a server on Windows writes CR LF), so a text that fits here fits there.
#[must_use]
pub fn exception_text_len(exception: &Value) -> usize {
    let text = serde_json::to_string_pretty(exception).unwrap_or_default();
    utf16_len(&text) + text.matches('\n').count()
}

/// The `Exception` object of a panic: its type, message, location and backtrace, cut from the end of the backtrace (then the message,
/// then the location) until [`exception_text_len`] is at most [`MAX_EXCEPTION_CHARS`].
#[must_use]
pub fn exception_object(message: &str, location: &str, backtrace: &str) -> Value {
    let build = |parts: &[String; 3]| {
        let mut object = Map::new();
        object.insert("ClassName".to_owned(), Value::String("Panic".to_owned()));
        object.insert("Message".to_owned(), Value::String(parts[0].clone()));
        object.insert("Location".to_owned(), Value::String(parts[1].clone()));
        object.insert("StackTraceString".to_owned(), Value::String(parts[2].clone()));
        Value::Object(object)
    };
    let mut parts = [message.to_owned(), location.to_owned(), backtrace.to_owned()];
    // The backtrace is the longest part and the least useful at its end, then the message, then the location.
    for index in [2, 0, 1] {
        if exception_text_len(&build(&parts)) <= MAX_EXCEPTION_CHARS {
            break;
        }
        let characters = parts[index].chars().count();
        let original = std::mem::take(&mut parts[index]);
        // The text grows with the characters kept, so the largest count that fits is found by halving.
        let (mut fits, mut over) = (0, characters + 1);
        while over - fits > 1 {
            let middle = fits + (over - fits) / 2;
            let kept = original
                .char_indices()
                .nth(middle)
                .map_or(original.len(), |(end, _)| end);
            parts[index] = original[..kept].to_owned();
            if exception_text_len(&build(&parts)) <= MAX_EXCEPTION_CHARS {
                fits = middle;
            } else {
                over = middle;
            }
        }
        let kept = original.char_indices().nth(fits).map_or(original.len(), |(end, _)| end);
        parts[index] = original[..kept].to_owned();
    }
    build(&parts)
}

/// `text` with every place `home` (the user's profile folder, either slash, also with the backslashes doubled as `{:?}` writes them) appears — in any letter case — replaced by `~`, so a path
/// in a panic message or a backtrace does not carry the person's account name. An empty `home` changes nothing.
#[must_use]
pub fn scrub_home(text: &str, home: &str) -> String {
    let home = home.trim_end_matches(['\\', '/']);
    if home.is_empty() {
        return text.to_owned();
    }
    let forward = home.replace('\\', "/");
    let backward = home.replace('/', "\\");
    // A path written with `{:?}` or as JSON text has every backslash doubled; the single spelling does not match it.
    let escaped = backward.replace('\\', "\\\\");
    let mut scrubbed = text.to_owned();
    for needle in [escaped.as_str(), backward.as_str(), forward.as_str(), home] {
        scrubbed = replace_ignoring_ascii_case(&scrubbed, needle, "~");
    }
    scrubbed
}

/// Replaces every ASCII-case-insensitive occurrence of `needle` in `text`.
fn replace_ignoring_ascii_case(text: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    let lower_text = text.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    while let Some(found) = lower_text[from..].find(&lower_needle) {
        let start = from + found;
        out.push_str(&text[from..start]);
        out.push_str(with);
        from = start + needle.len();
    }
    out.push_str(&text[from..]);
    out
}

/// The texts of the panic Rust raises itself when an earlier panic cannot unwind any further: out of a function that cannot unwind (an
/// `extern "system"` callback such as a window procedure, a COM, thread pool or engine callback) or out of a destructor during the
/// unwinding (`core::panicking::panic_cannot_unwind` and `panic_in_cleanup`). Rust aborts the process right after the panic hook ran for it.
const UNWIND_ABORT_MESSAGES: [&str; 2] = [
    "panic in a function that cannot unwind",
    "panic in a destructor during cleanup",
];

/// What one call of a panic hook is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicKind {
    /// A panic of its own: logged as `panicked` and reported.
    Crash,
    /// Rust's abort of a panic the hook already saw, which reached a frame that cannot unwind: not a second crash.
    UnwindAbort,
}

/// Tells a panic from Rust's abort of an earlier one. Only one of Rust's fixed abort texts after the hook already saw a panic in this
/// process is the abort; the same text without an earlier panic (a foreign exception that reached such a frame) stays a crash, so a
/// process never ends without its `panicked` line.
#[must_use]
pub fn panic_kind(message: &str, earlier_panic: bool) -> PanicKind {
    if earlier_panic && UNWIND_ABORT_MESSAGES.contains(&message) {
        PanicKind::UnwindAbort
    } else {
        PanicKind::Crash
    }
}

/// The folder of the reports (`<data>/Cache/Report`), or `None` when the OS reports no data folder.
#[must_use]
pub fn report_dir() -> Option<PathBuf> {
    paths::cache_dir().map(|dir| dir.join(REPORT_FOLDER))
}

/// Writes `report` to `<dir>/<id>.json` (indented, as the legacy Watchdog wrote it) whole or not at all: the bytes go to
/// `<id>.json.tmp`, are flushed, and the file is renamed over the name; a failure removes the temporary file.
///
/// # Errors
///
/// The report's id is not a GUID (it names the file), or the folder or a file could not be written.
pub fn write_report(dir: &Path, report: &CrashReport) -> io::Result<PathBuf> {
    if !is_guid(&report.id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the report id is not a GUID, so it cannot name a file",
        ));
    }
    let bytes = serde_json::to_vec_pretty(report).map_err(io::Error::other)?;
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("{}.{REPORT_EXTENSION}", report.id));
    let temporary = dir.join(format!("{}.{REPORT_EXTENSION}.tmp", report.id));
    let written = (|| {
        let mut file = File::create(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &target)
    })();
    match written {
        Ok(()) => Ok(target),
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            Err(error)
        }
    }
}

/// What a scan of the report folder found.
#[derive(Debug, Default)]
pub struct Reports {
    /// The reports that parse, with their files, in file-name order.
    pub valid: Vec<(PathBuf, CrashReport)>,
    /// The files that cannot be one of our reports (not JSON of the model, or over the size cap): nothing is lost by deleting them.
    pub corrupt: Vec<PathBuf>,
    /// The files that could not be opened or read (another program holds them): they say nothing about the content, so they are left.
    pub busy: Vec<PathBuf>,
}

/// Lists the reports of `dir` (the files ending in `.json`; a `.tmp` of a write in progress is not one). A folder that does not exist
/// holds none.
///
/// # Errors
///
/// The folder exists but cannot be listed.
pub fn read_reports(dir: &Path) -> io::Result<Reports> {
    let mut reports = Reports::default();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(reports),
        Err(error) => return Err(error),
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case(REPORT_EXTENSION))
                && path.is_file()
        })
        .collect();
    files.sort();
    for path in files {
        match read_capped(&path) {
            Ok(Some(bytes)) => match serde_json::from_slice::<CrashReport>(&bytes) {
                Ok(report) => reports.valid.push((path, report)),
                Err(_) => reports.corrupt.push(path),
            },
            Ok(None) => reports.corrupt.push(path),
            Err(_) => reports.busy.push(path),
        }
    }
    Ok(reports)
}

/// The bytes of `path`, or `None` when the file is over [`MAX_REPORT_BYTES`].
fn read_capped(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX_REPORT_BYTES + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= MAX_REPORT_BYTES).then_some(bytes))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// A per-process scratch folder, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static COUNTER: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "sucrose-core-crash-{}-{}-{name}",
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

    const ID: &str = "3d3b197b-1833-4444-906f-41ddf733783b";
    const SID: &str = "0b9a8f2e-6f53-4a4b-8c8e-0d5a11d2f6a7";

    fn report() -> CrashReport {
        CrashReport {
            id: ID.to_owned(),
            sid: SID.to_owned(),
            app_id: SERVICE_APP_ID.to_owned(),
            is_server: false,
            app_name: AppKind::Service.app_name().to_owned(),
            user_name: PLACEHOLDER.to_owned(),
            app_version: "26.11.22.1".to_owned(),
            exception: exception_object("it broke", "src/a.rs:1:2", "0: a\n1: b"),
            culture_code: "EN".to_owned(),
            culture_name: "en-US".to_owned(),
            device_model: "Model A".to_owned(),
            is_workstation: true,
            app_framework: "Rust".to_owned(),
            culture_display: "English".to_owned(),
            app_architecture: "x64".to_owned(),
            operating_system: "Windows11".to_owned(),
            manufacturer_brand: "Maker A".to_owned(),
            process_architecture: "X64".to_owned(),
            operating_system_build: "10.0.26100".to_owned(),
            processor_architecture: "AMD64".to_owned(),
            operating_system_architecture: "X64".to_owned(),
        }
    }

    #[test]
    fn a_report_has_every_field_of_the_legacy_model_in_order() {
        let value = serde_json::to_value(report()).expect("json");
        let names: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        // The declaration order of src/Shared/Sucrose.Shared.Space/Model/ThrowExceptionData.cs.
        assert_eq!(
            names,
            [
                "Id",
                "Sid",
                "AppId",
                "IsServer",
                "AppName",
                "UserName",
                "AppVersion",
                "Exception",
                "CultureCode",
                "CultureName",
                "DeviceModel",
                "IsWorkstation",
                "AppFramework",
                "CultureDisplay",
                "AppArchitecture",
                "OperatingSystem",
                "ManufacturerBrand",
                "ProcessArchitecture",
                "OperatingSystemBuild",
                "ProcessorArchitecture",
                "OperatingSystemArchitecture",
            ]
        );
        assert_eq!(report().validate(), Ok(()));
        let object = report().exception;
        let keys: Vec<&str> = object
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["ClassName", "Message", "Location", "StackTraceString"]);
    }

    #[test]
    fn the_app_ids_are_fixed_guids_that_differ_per_app() {
        for kind in [AppKind::Portal, AppKind::Service, AppKind::Renderer] {
            assert!(is_guid(kind.app_id()), "{kind:?}");
            assert!(!kind.app_id().bytes().any(|byte| byte.is_ascii_uppercase()), "{kind:?}");
        }
        assert_ne!(AppKind::Portal.app_id(), AppKind::Service.app_id());
        assert_ne!(AppKind::Service.app_id(), AppKind::Renderer.app_id());
        assert_eq!(AppKind::Portal.app_name(), "Sucrose.Portal");
        assert_eq!(AppKind::Service.app_name(), "Sucrose.Service");
        assert_eq!(AppKind::Renderer.app_name(), "Sucrose.Renderer");
    }

    #[test]
    fn the_report_is_written_whole_or_not_at_all() {
        let scratch = Scratch::new("write");
        let dir = scratch.0.join("Report");

        let path = write_report(&dir, &report()).expect("written");

        assert_eq!(path, dir.join(format!("{ID}.json")));
        assert!(
            !dir.join(format!("{ID}.json.tmp")).exists(),
            "no temporary file is left"
        );
        let read: CrashReport = serde_json::from_slice(&fs::read(&path).expect("read")).expect("parses");
        assert_eq!(read, report());
        let text = fs::read_to_string(&path).expect("text");
        assert!(text.contains("\n  \"Id\""), "indented as the legacy file is");

        // A name that cannot be renamed over (a folder) fails and leaves no temporary file.
        let blocked = Scratch::new("blocked");
        fs::create_dir_all(blocked.0.join(format!("{ID}.json"))).expect("folder in the way");
        assert!(write_report(&blocked.0, &report()).is_err());
        assert!(!blocked.0.join(format!("{ID}.json.tmp")).exists());

        // An id that is not a GUID cannot name a file.
        let mut bad = report();
        bad.id = "..\\..\\x".to_owned();
        let other = Scratch::new("bad-id");
        assert!(write_report(&other.0, &bad).is_err());
        assert_eq!(fs::read_dir(&other.0).expect("dir").count(), 0, "nothing was written");
    }

    #[test]
    fn the_exception_text_is_cut_at_50000_characters() {
        let short = exception_object("m", "l", "b");
        assert_eq!(short["Message"], "m");
        assert_eq!(short["StackTraceString"], "b");

        // Quotes, line breaks and characters outside the BMP take more units once written.
        let trace = "0: frame \"x\"\n\u{1f600}\\\n".repeat(10_000);
        let cut = exception_object("message", "src/a.rs:1:2", &trace);
        let length = exception_text_len(&cut);
        assert!(length <= MAX_EXCEPTION_CHARS, "{length}");
        assert!(
            length > MAX_EXCEPTION_CHARS - 40,
            "only what is needed is cut: {length}"
        );
        assert_eq!(cut["Message"], "message", "the message survives a long trace");
        let kept = cut["StackTraceString"].as_str().expect("text");
        assert!(trace.starts_with(kept), "the trace is cut from its end");

        // A huge message is cut too, and a report with it still validates.
        let huge = exception_object(&"m".repeat(80_000), "l", "b");
        assert!(exception_text_len(&huge) <= MAX_EXCEPTION_CHARS);
        let mut with_huge = report();
        with_huge.exception = huge;
        assert_eq!(with_huge.validate(), Ok(()));
    }

    #[test]
    fn validate_refuses_what_the_throw_controller_refuses() {
        assert_eq!(report().validate(), Ok(()));
        let broken = |change: fn(&mut CrashReport)| {
            let mut changed = report();
            change(&mut changed);
            changed.validate()
        };
        assert_eq!(broken(|r| r.id = "x".to_owned()), Err("Id"));
        assert_eq!(broken(|r| r.sid = String::new()), Err("Sid"));
        assert_eq!(broken(|r| r.app_id = "1234".to_owned()), Err("AppId"));
        assert_eq!(broken(|r| r.exception = Value::Null), Err("Exception"));
        assert_eq!(broken(|r| r.app_name = String::new()), Err("AppName"));
        assert_eq!(broken(|r| r.app_name = "a".repeat(101)), Err("AppName"));
        assert_eq!(broken(|r| r.app_version = "1".repeat(16)), Err("AppVersion"));
        assert_eq!(broken(|r| r.culture_code = "EEN".to_owned()), Err("CultureCode"));
        assert_eq!(broken(|r| r.culture_name = "x".repeat(11)), Err("CultureName"));
        assert_eq!(broken(|r| r.operating_system = "x".repeat(51)), Err("OperatingSystem"));
        assert_eq!(
            broken(|r| r.operating_system_build = "x".repeat(26)),
            Err("OperatingSystemBuild")
        );
        assert_eq!(
            broken(|r| r.manufacturer_brand = String::new()),
            Err("ManufacturerBrand")
        );
        assert_eq!(broken(|r| r.device_model = "x".repeat(251)), Err("DeviceModel"));
        // The limits count UTF-16 code units, as C# does.
        assert_eq!(
            broken(|r| r.culture_code = "\u{1f600}".to_owned()),
            Ok(()),
            "two units fit in 2"
        );
        assert_eq!(broken(|r| r.culture_code = "\u{1f600}x".to_owned()), Err("CultureCode"));
        let mut long = report();
        long.exception = Value::Object(Map::from_iter([(
            "Message".to_owned(),
            Value::String("m".repeat(60_000)),
        )]));
        assert_eq!(long.validate(), Err("Exception"));
    }

    #[test]
    fn the_folder_scan_tells_reports_from_corrupt_files_and_leaves_a_temporary_alone() {
        let scratch = Scratch::new("scan");
        assert!(
            read_reports(&scratch.0.join("missing"))
                .expect("a missing folder holds none")
                .valid
                .is_empty()
        );
        write_report(&scratch.0, &report()).expect("written");
        fs::write(scratch.0.join("broken.json"), b"{ not json").expect("write");
        fs::write(scratch.0.join("empty.json"), b"").expect("write");
        fs::write(
            scratch.0.join("big.json"),
            vec![b' '; usize::try_from(MAX_REPORT_BYTES).expect("fits") + 1],
        )
        .expect("write");
        fs::write(scratch.0.join(format!("{SID}.json.tmp")), b"half").expect("write");
        fs::write(scratch.0.join("notes.txt"), b"x").expect("write");

        let found = read_reports(&scratch.0).expect("listed");

        assert_eq!(found.valid.len(), 1);
        assert_eq!(found.valid[0].1, report());
        let names: Vec<String> = found
            .corrupt
            .iter()
            .map(|path| path.file_name().expect("name").to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["big.json", "broken.json", "empty.json"]);
        assert!(found.busy.is_empty());
    }

    #[test]
    fn the_home_folder_is_scrubbed_in_either_slash_and_any_case() {
        let home = r"C:\Users\Someone";
        assert_eq!(
            scrub_home(r"open c:\users\SOMEONE\a.txt and C:/Users/Someone/b", home),
            r"open ~\a.txt and ~/b"
        );
        assert_eq!(scrub_home("nothing here", home), "nothing here");
        assert_eq!(scrub_home("keep C:\\Users\\Someone2", ""), "keep C:\\Users\\Someone2");
        assert_eq!(scrub_home(r"C:\Users\Someone\", r"C:\Users\Someone\"), r"~\");
    }

    #[test]
    fn the_home_folder_is_scrubbed_when_a_debug_formatted_path_doubles_the_backslashes() {
        let home = r"C:\Users\Someone";
        let debug = format!("{:?}", r"C:\Users\Someone\a.txt");
        assert!(debug.contains(r"C:\\Users\\Someone"), "{debug}");
        assert_eq!(scrub_home(&debug, home), r#""~\\a.txt""#);
        // A message that holds both spellings, and a JSON string, in any letter case.
        assert_eq!(
            scrub_home(r#"{"p":"c:\\USERS\\someone\\x"} and C:\Users\Someone\y"#, home),
            r#"{"p":"~\\x"} and ~\y"#
        );
        assert!(!scrub_home(&format!("{:?}", std::path::Path::new(home).join("d")), home).contains("Someone"));
    }

    #[test]
    fn only_rusts_abort_text_after_a_panic_is_the_unwind_abort() {
        // Rust's own texts (core::panicking::panic_cannot_unwind and panic_in_cleanup), written out so a changed list fails here.
        for text in [
            "panic in a function that cannot unwind",
            "panic in a destructor during cleanup",
        ] {
            assert_eq!(panic_kind(text, true), PanicKind::UnwindAbort, "{text}");
            // No panic before it: a foreign exception reached the frame, so it is the crash itself.
            assert_eq!(panic_kind(text, false), PanicKind::Crash, "{text}");
        }
        // Every other panic is a crash, also a second one and one that only resembles the abort text.
        for text in [
            "a panic on purpose",
            "crash test",
            "",
            "Panic in a function that cannot unwind",
            "panic in a function that cannot unwind ",
            "panic in a function that cannot",
            "unsafe precondition(s) violated: slice::get_unchecked requires that the index is within the slice",
        ] {
            assert_eq!(panic_kind(text, true), PanicKind::Crash, "{text:?}");
            assert_eq!(panic_kind(text, false), PanicKind::Crash, "{text:?}");
        }
    }
}

//! What this machine can play with, and the fallbacks that run (ENG-06, ENG-07, D-11, D-15, D-028).
//!
//! The service decides from files and registry values only: it never loads an engine library, because only renderers
//! load engines (D-028) and the service stays light (D-008). The report is built at service start and again when a
//! Portal asks; a fallback applies to the current run, the configured engine stays in the settings (D-11).

use std::{
    cell::RefCell,
    ffi::OsStr,
    path::{Path, PathBuf},
};

use sucrose_config::model::Warehouse;
use sucrose_core::{settings::EngineType, theme::WallpaperType};
use sucrose_engine::{
    Availability, EngineId, Hint, Unsupported, VC_REDIST_MIN, WEBVIEW2_FLOOR, choose_engine, fallback_order,
    os_web_view_name, version_at_least, version_newer_than,
};
use sucrose_engine_avf::refusal::{self, Refusal};
use sucrose_ipc::portal::{
    EngineReportView, EngineState, EngineStateView, FallbackCauseView, FallbackView, HintView, OfferedView,
};
use sucrose_platform::{Arch, Platform, VcRedist};

use crate::install::Prerequisite;

/// Every engine the report covers, in the order the Portal lists them.
pub const ALL: [EngineId; 7] = [
    EngineId::Mpv,
    EngineId::Vlc,
    EngineId::Cef,
    EngineId::OsWebView,
    EngineId::BuiltInGif,
    EngineId::BuiltInVideo,
    EngineId::AppEmbedder,
];

/// What a Use or a start says when no engine can play the wallpaper's type (UI-SPEC, Use-disabled reason 4).
pub const NO_ENGINE: &str = "No installed engine can play this wallpaper.";

/// The files CEF needs next to the executable on Windows (D-028): the library, its Chromium helper, the data files and
/// the V8 snapshot. On macOS the framework's loader names them ([`sucrose_engine_cef::loader::locate`]).
const CEF_FILES: [&str; 5] = [
    "libcef.dll",
    "chrome_elf.dll",
    "icudtl.dat",
    "resources.pak",
    "v8_context_snapshot.bin",
];

/// The folders CEF needs next to the executable on Windows.
const CEF_DIRS: [&str; 1] = ["locales"];

/// The name the user knows an engine by, for the log (the tray tooltip uses [`tray_label`]).
pub fn label(engine: EngineId) -> &'static str {
    match engine {
        EngineId::Mpv => "mpv",
        EngineId::Vlc => "libVLC",
        EngineId::Cef => "CEF",
        EngineId::OsWebView => os_web_view_name(),
        EngineId::BuiltInGif => "the built-in GIF renderer",
        EngineId::BuiltInVideo => "the built-in video player",
        EngineId::AppEmbedder => "the application embedder",
    }
}

/// The name the tray tooltip gives an engine, in the service's language: the built-in engines are words each language
/// translates (the `Service.Engine.*` keys), the others are product names and read as [`label`] gives them.
pub fn tray_label(engine: EngineId) -> String {
    match engine {
        EngineId::BuiltInGif => crate::i18n::tr("Service.Engine.BuiltInGif"),
        EngineId::BuiltInVideo => crate::i18n::tr("Service.Engine.BuiltInVideo"),
        EngineId::AppEmbedder => crate::i18n::tr("Service.Engine.AppEmbedder"),
        EngineId::Mpv | EngineId::Vlc | EngineId::Cef | EngineId::OsWebView => label(engine).to_owned(),
    }
}

/// What the machine can run of each engine (D-028): the report [`choose_engine`] works from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineReport {
    states: Vec<(EngineId, Availability)>,
}

impl EngineReport {
    /// A report that asks `state` for every engine.
    pub fn from_fn(state: impl Fn(EngineId) -> Availability) -> Self {
        Self {
            states: ALL.iter().map(|engine| (*engine, state(*engine))).collect(),
        }
    }

    /// What is known of `engine`; an engine the report does not list is not in this build.
    pub fn availability(&self, engine: EngineId) -> Availability {
        self.states.iter().find(|(known, _)| *known == engine).map_or(
            Availability::Unsupported {
                why: Unsupported::NotInThisBuild,
            },
            |(_, availability)| availability.clone(),
        )
    }

    /// What `engine` can play a wallpaper of `kind` with in this build: the engine's own state, except that the web
    /// engines (CEF and the OS web view) play only the types whose page they have: Web themes, and the types that
    /// have a generated page (GIF, Video and YouTube) or an address (URL). A type they cannot play yet counts as not
    /// in this build.
    pub fn availability_for(&self, kind: WallpaperType, engine: EngineId) -> Availability {
        let plays = match engine {
            EngineId::Cef | EngineId::OsWebView => {
                matches!(
                    kind,
                    WallpaperType::Web
                        | WallpaperType::Gif
                        | WallpaperType::Video
                        | WallpaperType::Url
                        | WallpaperType::YouTube
                )
            }
            _ => true,
        };
        if !plays {
            return Availability::Unsupported {
                why: Unsupported::NotInThisBuild,
            };
        }
        self.availability(engine)
    }
}

impl EngineReport {
    /// What the Portal is told (ENG-06, ENG-07): every engine with its state, the types of `kinds` some available
    /// engine can play, and the fallbacks that run now.
    pub fn view(
        &self,
        kinds: &[WallpaperType],
        fallbacks: &Fallbacks,
        warehouse: &Warehouse,
        now: i64,
    ) -> EngineReportView {
        EngineReportView {
            engines: ALL
                .iter()
                .map(|engine| EngineStateView {
                    engine: engine.to_legacy(),
                    state: state_view(&self.availability(*engine)),
                })
                .collect(),
            supported: kinds.to_vec(),
            offered: kinds
                .iter()
                .map(|kind| OfferedView {
                    kind: *kind,
                    engines: ALL
                        .iter()
                        .filter(|engine| {
                            engine.supports(*kind)
                                && !matches!(
                                    self.availability_for(*kind, **engine),
                                    Availability::Unsupported {
                                        why: Unsupported::NotInThisBuild
                                    }
                                )
                        })
                        .map(|engine| engine.to_legacy())
                        .collect(),
                })
                .collect(),
            playable: kinds
                .iter()
                .copied()
                .filter(|kind| {
                    fallback_order(*kind)
                        .iter()
                        .any(|engine| self.availability_for(*kind, *engine).is_available())
                })
                .collect(),
            fallbacks: fallbacks
                .notes()
                .iter()
                .map(|note| FallbackView {
                    kind: note.kind,
                    configured: note.configured.to_legacy(),
                    playing: note.playing.to_legacy(),
                    notify: !snoozed(warehouse, note.configured, now),
                    cause: match note.cause {
                        FallbackCause::Unavailable => FallbackCauseView::Unavailable,
                        FallbackCause::Codec => FallbackCauseView::Codec,
                    },
                })
                .collect(),
        }
    }
}

/// How long "Don't remind me for a day" keeps the fallback toast of an engine quiet (D-16).
pub const SNOOZE_SECS: i64 = 86_400;

/// The Warehouse field that holds the snooze of an engine's fallback toast: the legacy `CefSharpTime` and `WebViewTime`
/// (D-16). Every other engine has none (its snooze lasts until the Portal restarts, UI-SPEC E3).
fn snooze_field(warehouse: &mut Warehouse, engine: EngineId) -> Option<&mut String> {
    match engine {
        EngineId::Cef => Some(&mut warehouse.cef_sharp_time),
        EngineId::OsWebView => Some(&mut warehouse.web_view_time),
        _ => None,
    }
}

/// Seconds since the Unix epoch.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX))
}

/// Whether the toast of `engine`'s fallback is snoozed at `now`. Like the legacy apps the field holds the time until
/// which to stay quiet (`DateTime.Now.AddDays(1)`), so a migrated value counts. A time in the past, one more than a
/// day ahead (a changed clock must not silence a fallback for good), an empty or an unparsable text is no snooze.
fn snoozed(warehouse: &Warehouse, engine: EngineId, now: i64) -> bool {
    let text = match engine {
        EngineId::Cef => &warehouse.cef_sharp_time,
        EngineId::OsWebView => &warehouse.web_view_time,
        _ => return false,
    };
    parse_time(text).is_some_and(|until| until > now && until <= now + SNOOZE_SECS + 60)
}

/// Whether `engine` has a Warehouse field to keep a snooze in (T-04-34): only CEF and the OS web view do.
pub fn can_snooze(engine: EngineId) -> bool {
    matches!(engine, EngineId::Cef | EngineId::OsWebView)
}

/// Starts the snooze of `engine` at `now`: the quiet time is written into its Warehouse field in the legacy text format.
/// Returns whether the engine has a field to write.
pub fn snooze(warehouse: &mut Warehouse, engine: EngineId, now: i64) -> bool {
    match snooze_field(warehouse, engine) {
        Some(field) => {
            *field = format_time(now + SNOOZE_SECS);
            true
        }
        None => false,
    }
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date (year, month, day) of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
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
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// Writes `unix` seconds as the legacy date-time text (`2026-11-22T01:02:03.0000000+00:00`): UTC with an explicit
/// offset, which .NET reads as the same instant (the local offset would need OS code outside `sucrose-platform`).
fn format_time(unix: i64) -> String {
    let (days, rest) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.0000000+00:00",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

/// Reads the legacy date-time text (`YYYY-MM-DDTHH:MM:SS`, optional fraction, optional `Z` or `±HH:MM`) as Unix seconds.
/// A text without an offset is taken as UTC; a different text gives `None`.
fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-');
    let (year, month, day) = (date.next()?, date.next()?, date.next()?);
    if date.next().is_some() {
        return None;
    }
    let (year, month, day): (i64, i64, i64) = (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // The clock part ends where the offset starts: `Z`, `+` or `-`.
    let (clock, offset) = match time.find(['Z', '+', '-']) {
        Some(index) => time.split_at(index),
        None => (time, ""),
    };
    let clock = clock.split_once('.').map_or(clock, |(whole, _)| whole);
    let mut clock = clock.split(':');
    let (hour, minute, second) = (clock.next()?, clock.next()?, clock.next()?);
    if clock.next().is_some() {
        return None;
    }
    let (hour, minute, second): (i64, i64, i64) = (hour.parse().ok()?, minute.parse().ok()?, second.parse().ok()?);
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let offset_secs = match offset {
        "" | "Z" => 0,
        signed => {
            let sign = if signed.starts_with('-') { -1 } else { 1 };
            let (hours, minutes) = signed.get(1..)?.split_once(':')?;
            let (hours, minutes): (i64, i64) = (hours.parse().ok()?, minutes.parse().ok()?);
            if hours > 14 || minutes > 59 {
                return None;
            }
            sign * (hours * 3_600 + minutes * 60)
        }
    };
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second - offset_secs)
}

/// The Portal's form of a hint.
fn hint_view(hint: &Hint) -> HintView {
    match hint {
        Hint::FilesMissing => HintView::FilesMissing,
        Hint::VcRedistMissing { needed } => HintView::VcRedistMissing { needed: needed.clone() },
        Hint::RuntimeMissing => HintView::RuntimeMissing,
        Hint::RuntimeOutdated { found, needed } => HintView::RuntimeOutdated {
            found: found.clone(),
            needed: needed.clone(),
        },
    }
}

/// Whether Sucrose can fix a missing part itself: a prerequisite it can download and run (04-18, 04-27) for this
/// processor, not its own files.
fn installable(hint: &Hint) -> bool {
    installable_on(hint, Arch::current())
}

/// [`installable`] for the processor `arch`: true when the prerequisite the hint names has a download address there.
fn installable_on(hint: &Hint, arch: Arch) -> bool {
    let prerequisite = match hint {
        Hint::FilesMissing => return false,
        Hint::VcRedistMissing { .. } => Prerequisite::VcRedist,
        Hint::RuntimeMissing | Hint::RuntimeOutdated { .. } => Prerequisite::WebView2Runtime,
    };
    prerequisite.url(arch).is_some()
}

/// The Portal's form of an availability.
fn state_view(availability: &Availability) -> EngineState {
    match availability {
        Availability::Installed { version } => EngineState::Ready {
            version: version.clone(),
        },
        Availability::Missing { hint } => EngineState::Missing {
            hint: hint_view(hint),
            installable: installable(hint),
        },
        Availability::NotLoadable { reason, hint } => EngineState::NotLoadable {
            reason: reason.clone(),
            hint: hint_view(hint),
        },
        Availability::Unsupported { why } => EngineState::Unsupported {
            architecture: *why == Unsupported::Architecture,
        },
    }
}

/// Builds the report for this machine from files and the registry, without loading anything (D-028): libmpv and libVLC
/// where their loaders look (on macOS a library without code for this processor, read from its header, counts as no
/// build for it), CEF with its files next to the executable (on macOS its framework with its data and its helper app,
/// in Sucrose.app or the side bundle of a build folder), the OS web view from the system (WKWebView is part of macOS and
/// carries its version; WebView2 is the installed runtime's) and the built-in engines by what this build holds.
pub fn detect(exe_dir: &Path, platform: &dyn Platform) -> EngineReport {
    let found = platform.vc_redist(Arch::current());
    // The loader reads the installed runtime's version; no WebView is created in the service (D-008, D-028).
    let webview2 = sucrose_engine_webview2::runtime_version();
    log_windows_prerequisites(found.as_ref(), sucrose_engine_webview2::BUILT, webview2.as_deref());
    // WKWebView has no version of its own that a person knows: it is the system's.
    let os_web_view = if sucrose_engine_webkit::BUILT {
        sysinfo::System::os_version().ok()
    } else {
        webview2
    };
    let report = detect_with(
        exe_dir,
        std::env::var_os("PATH").as_deref(),
        &|path| present(path),
        &|path| sucrose_engine::mach_o::lacks_code_for(path, Arch::current()),
        vc_missing(found.as_ref()),
        os_web_view.as_deref(),
    );
    tracing::info!(
        mpv = ?report.availability(EngineId::Mpv),
        vlc = ?report.availability(EngineId::Vlc),
        cef = ?report.availability(EngineId::Cef),
        os_web_view = ?report.availability(EngineId::OsWebView),
        "engines detected"
    );
    report
}

/// Whether a file or folder is there. CEF's helper program on macOS also has to be one CEF can start, as the engine asks
/// it: without an execute bit it counts as missing.
fn present(path: &Path) -> bool {
    path.exists() && sucrose_engine_cef::loader::helper_can_start(path)
}

/// The two log lines on the prerequisites only Windows has, each only where there is something to say: the
/// redistributable's when `vc_redist` answered, the runtime's where this build has the WebView2 engine.
fn log_windows_prerequisites(found: Option<&VcRedist>, webview2_built: bool, runtime: Option<&str>) {
    if let Some(found) = found {
        tracing::info!(
            installed = found.installed,
            version = found.version.as_str(),
            arch = ?Arch::current(),
            "Visual C++ Redistributable"
        );
    }
    if webview2_built {
        tracing::info!(version = runtime, floor = WEBVIEW2_FLOOR, "WebView2 Runtime");
    }
}

/// The repair hint when the Visual C++ Redistributable is missing or older than CEF accepts (D-15); `None` when it is
/// fine or the OS has no such prerequisite (`found` is `None`).
fn vc_missing(found: Option<&VcRedist>) -> Option<Hint> {
    let found = found?;
    if found.installed && version_at_least(&found.version, VC_REDIST_MIN) {
        return None;
    }
    Some(Hint::VcRedistMissing {
        needed: VC_REDIST_MIN.to_owned(),
    })
}

/// Whether the Visual C++ Redistributable is installed and new enough now (or the OS has no such prerequisite): the rule
/// [`detect`] applies, asked again after an install.
pub fn vc_is_fine(found: Option<&VcRedist>) -> bool {
    vc_missing(found).is_none()
}

/// Whether a WebView2 Runtime newer than the legacy floor is installed (version `None`: none): the rule [`detect`]
/// applies, asked again after an install.
pub fn webview2_is_fine(version: Option<&str>) -> bool {
    matches!(webview2_state(true, version), Availability::Installed { .. })
}

/// [`detect`] with the machine's answers given: `exists` says whether a file or folder is there, `lacks_code` whether a
/// library has no code for the processor this process runs as, `vc_missing` is the repair hint when the Visual C++
/// Redistributable CEF needs is missing or too old, and `os_web_view_version` is the version of the OS web view: that of
/// macOS where WKWebView is built, else that of the installed WebView2 Runtime, `None` when there is none.
fn detect_with(
    exe_dir: &Path,
    path_var: Option<&OsStr>,
    exists: &dyn Fn(&Path) -> bool,
    lacks_code: &dyn Fn(&Path) -> bool,
    vc_missing: Option<Hint>,
    os_web_view_version: Option<&str>,
) -> EngineReport {
    EngineReport::from_fn(|engine| match engine {
        EngineId::Mpv => library_state(
            sucrose_engine_mpv::loader::locate(exe_dir, path_var).as_deref(),
            lacks_code,
        ),
        // libVLC: its library, core library and plugins in the `vlc` folder next to the executable, found by files only
        // and never loaded here (D-028, D-008).
        EngineId::Vlc => library_state(
            sucrose_engine_vlc::loader::locate(exe_dir, path_var).as_deref(),
            lacks_code,
        ),
        EngineId::Cef => cef_state(exe_dir, exists, lacks_code, vc_missing.clone()),
        EngineId::OsWebView => os_web_view_state(sucrose_engine_webkit::BUILT, os_web_view_version),
        // On macOS the built-in renderer and the built-in player draw with what the system brings (Core Animation,
        // AVFoundation) and carry its version, as the OS web view beside them does.
        EngineId::BuiltInGif => built_in_gif_state(
            sucrose_engine_gif::BUILT,
            os_web_view_version.filter(|_| cfg!(target_os = "macos")),
        ),
        EngineId::BuiltInVideo => built_in_state(
            sucrose_engine_mf::BUILT || sucrose_engine_avf::BUILT,
            os_web_view_version.filter(|_| sucrose_engine_avf::BUILT),
        ),
        EngineId::AppEmbedder => app_embedder_state(sucrose_platform::app::EMBED_BUILT),
    })
}

/// An engine that is a library loaded at runtime (libmpv, libVLC): missing without the file, without a build for this
/// processor when the file has no code for it (06-CONTEXT D-05), else installed.
fn library_state(found: Option<&Path>, lacks_code: &dyn Fn(&Path) -> bool) -> Availability {
    match found {
        Some(library) if lacks_code(library) => Availability::Unsupported {
            why: Unsupported::Architecture,
        },
        Some(_) => Availability::Installed { version: None },
        None => Availability::Missing {
            hint: Hint::FilesMissing,
        },
    }
}

/// The application embedder (TYPE-06): part of the executable like the GIF renderer, so it is installed wherever it is built
/// (Windows, D-002); the program it embeds is the theme's own.
fn app_embedder_state(built: bool) -> Availability {
    built_in_state(built, None)
}

/// The built-in GIF renderer (Direct2D on Windows, Core Animation on macOS): see [`built_in_state`].
fn built_in_gif_state(built: bool, system: Option<&str>) -> Availability {
    built_in_state(built, system)
}

/// An engine that is part of the executable (the built-in GIF renderer and video player, the application embedder): it is
/// installed wherever it is built (D-002) and has no files. On macOS the renderer and the player draw with what the
/// system brings and carry `system`, the version of macOS (06-CONTEXT D-20); elsewhere `system` is `None`. Which codecs
/// the video player plays is the OS installation's.
fn built_in_state(built: bool, system: Option<&str>) -> Availability {
    if built {
        Availability::Installed {
            version: system.map(str::to_owned),
        }
    } else {
        Availability::Unsupported {
            why: Unsupported::NotInThisBuild,
        }
    }
}

/// Why the built-in video player of macOS cannot play the file at `source`, one clause; `None` when only the player can
/// tell. The answer comes from the file's bytes, never from its name, and nothing of AVFoundation is loaded for it;
/// `av1` says whether this Mac decodes AV1 and is asked only about an AV1 file. A file that cannot be read gives
/// `None`: the renderer reports it when it opens it. `built` is false where that player is not in the build, and then
/// nothing is read.
pub fn built_in_refusal(built: bool, source: &Path, av1: fn() -> bool) -> Option<String> {
    // Only a regular file is opened: opening a named pipe would hold the service up.
    if !built || !std::fs::metadata(source).is_ok_and(|found| found.is_file()) {
        return None;
    }
    let mut file = std::fs::File::open(source).ok()?;
    let format = match refusal::refusal(&mut file, false).ok()?? {
        Refusal::Matroska => "WebM".to_owned(),
        Refusal::Codec(codec) => match codec.as_str() {
            "vp08" => "VP8".to_owned(),
            "vp09" => "VP9".to_owned(),
            "av01" if av1() => return None,
            "av01" => "AV1".to_owned(),
            _ => codec,
        },
    };
    Some(format!(
        "the file is {format} and macOS's own player does not decode it"
    ))
}

/// CEF: built for this architecture, its files there ([`cef_files_state`]) and its prerequisite installed.
fn cef_state(
    exe_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
    lacks_code: &dyn Fn(&Path) -> bool,
    vc_missing: Option<Hint>,
) -> Availability {
    if !sucrose_engine_cef::BUILT {
        // Windows and macOS on another architecture have no pinned dist; Linux gets CEF in a later phase.
        let why = if sucrose_engine_cef::NO_BUILD_FOR_ARCHITECTURE {
            Unsupported::Architecture
        } else {
            Unsupported::NotInThisBuild
        };
        return Availability::Unsupported { why };
    }
    if let Some(state) = cef_files_state(cfg!(target_os = "macos"), exe_dir, exists, lacks_code) {
        return state;
    }
    if let Some(hint) = vc_missing {
        return Availability::Missing { hint };
    }
    Availability::Installed {
        version: Some(sucrose_engine_cef::CEF_VERSION.to_owned()),
    }
}

/// What CEF's files say, `None` when everything is there. On Windows they lie next to the executable. On macOS (`mac`)
/// they are the framework, its data and the helper app where the loader looks for them, and a framework without code
/// for this processor means that there is no build for it (06-CONTEXT D-05).
fn cef_files_state(
    mac: bool,
    exe_dir: &Path,
    exists: &dyn Fn(&Path) -> bool,
    lacks_code: &dyn Fn(&Path) -> bool,
) -> Option<Availability> {
    let missing = Availability::Missing {
        hint: Hint::FilesMissing,
    };
    if mac {
        let Some(files) = sucrose_engine_cef::loader::locate(exe_dir, exists) else {
            return Some(missing);
        };
        return lacks_code(&files.framework).then_some(Availability::Unsupported {
            why: Unsupported::Architecture,
        });
    }
    let present = |name: &&str| exists(&exe_dir.join(name));
    (!CEF_FILES.iter().all(present) || !CEF_DIRS.iter().all(present)).then_some(missing)
}

/// The OS web view (D-21). WKWebView (`webkit`) is part of macOS, so it is always there, with the system's version;
/// elsewhere it is WebView2, and `version` is its runtime's ([`webview2_state`]).
fn os_web_view_state(webkit: bool, version: Option<&str>) -> Availability {
    if webkit {
        return Availability::Installed {
            version: version.map(str::to_owned),
        };
    }
    webview2_state(sucrose_engine_webview2::BUILT, version)
}

/// WebView2: built for this system and a runtime installed that is newer than the legacy floor (D-15, ENG-06). The
/// runtime is the user's, so there are no files of ours to check; a runtime at the floor or older is outdated, and the
/// hint names what was found.
fn webview2_state(built: bool, runtime: Option<&str>) -> Availability {
    if !built {
        return Availability::Unsupported {
            why: Unsupported::NotInThisBuild,
        };
    }
    match runtime {
        None => Availability::Missing {
            hint: Hint::RuntimeMissing,
        },
        Some(found) if version_newer_than(found, WEBVIEW2_FLOOR) => Availability::Installed {
            version: Some(found.to_owned()),
        },
        Some(found) => Availability::Missing {
            hint: Hint::RuntimeOutdated {
                found: found.to_owned(),
                needed: WEBVIEW2_FLOOR.to_owned(),
            },
        },
    }
}

/// The folder of the running executable, where the engines' files are looked for.
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// One sentence on what the user can do about an engine that is not usable (ENG-06).
pub fn hint_text(engine: EngineId, hint: &Hint) -> String {
    let name = label(engine);
    match hint {
        Hint::FilesMissing => format!("The files of {name} are missing. Reinstall or repair Sucrose."),
        Hint::VcRedistMissing { needed } => {
            format!("{name} needs the Visual C++ Redistributable {needed} or newer.")
        }
        Hint::RuntimeMissing => format!("{name} needs the WebView2 Runtime."),
        Hint::RuntimeOutdated { found, needed } => {
            format!("{name} needs a WebView2 Runtime newer than {needed} (found {found}).")
        }
    }
}

/// Why an engine cannot play, in one clause for the log.
fn reason_text(engine: EngineId, availability: &Availability) -> String {
    match availability {
        Availability::Installed { .. } => "it is available".to_owned(),
        Availability::Missing { hint } | Availability::NotLoadable { hint, .. } => match hint {
            Hint::FilesMissing => "its files are missing".to_owned(),
            Hint::VcRedistMissing { needed } => format!("the Visual C++ Redistributable {needed} or newer is missing"),
            Hint::RuntimeMissing => "the WebView2 Runtime is missing".to_owned(),
            Hint::RuntimeOutdated { found, needed } => {
                format!("the WebView2 Runtime {found} is not newer than {needed}")
            }
        },
        Availability::Unsupported {
            why: Unsupported::Architecture,
        } => format!("there is no build of {} for this processor architecture", label(engine)),
        Availability::Unsupported {
            why: Unsupported::NotInThisBuild,
        } => format!(
            "this build of Sucrose does not play this wallpaper with {}",
            label(engine)
        ),
    }
}

/// Why the configured engine does not play a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackCause {
    /// It cannot be used on this machine or in this build.
    Unavailable,
    /// It is here and cannot decode this file.
    Codec,
}

/// A job that plays with another engine than the configured one, for this run only (D-11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FallbackNote {
    /// The wallpaper type.
    pub kind: WallpaperType,
    /// The engine the settings ask for, which could not be used.
    pub configured: EngineId,
    /// The engine that plays instead.
    pub playing: EngineId,
    /// Why the configured engine could not be used, one clause.
    pub reason: String,
    /// Whether the engine or the file is the reason.
    pub cause: FallbackCause,
}

/// What [`pick`] chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    /// The engine that plays.
    pub engine: EngineId,
    /// Set when it is not the configured one.
    pub fallback: Option<FallbackNote>,
}

/// Chooses the engine that plays a wallpaper of `kind` from `report` (D-11): the configured engine when it is
/// available, otherwise the first of the fallback order that is. With no engine available the error is the sentence
/// the tray and the Portal show, with the hint for the configured engine when it has one.
///
/// `refusal` says why an engine that is here cannot decode the wallpaper's file. It is asked about the built-in video
/// player only, only for a Video theme and only when the choice comes to that engine; a refusing engine counts as
/// unavailable for this choice, as the configured one and as a stand-in (06-CONTEXT D-57 (2)).
pub fn pick(
    report: &EngineReport,
    kind: WallpaperType,
    configured: EngineType,
    refusal: &dyn Fn(EngineId) -> Option<String>,
) -> Result<Picked, String> {
    let refused = RefCell::new(None);
    let choice = choose_engine(kind, configured, &|engine| {
        let state = report.availability_for(kind, engine);
        if engine != EngineId::BuiltInVideo || kind != WallpaperType::Video || !state.is_available() {
            return state;
        }
        let Some(reason) = refusal(engine) else {
            return state;
        };
        refused.replace(Some(reason));
        Availability::Unsupported {
            why: Unsupported::NotInThisBuild,
        }
    });
    let Some(engine) = choice.engine else {
        let hint = choice
            .fell_back_from
            .as_ref()
            .and_then(|(wanted, availability)| match availability {
                Availability::Missing { hint } | Availability::NotLoadable { hint, .. } => {
                    Some(hint_text(*wanted, hint))
                }
                _ => None,
            });
        return Err(match hint {
            Some(hint) => format!("{NO_ENGINE} {hint}"),
            None => NO_ENGINE.to_owned(),
        });
    };
    let fallback = choice.fell_back_from.map(|(wanted, availability)| {
        // The file is the reason only where the configured engine is the one that refused it.
        let refused = refused.take().filter(|_| wanted == EngineId::BuiltInVideo);
        let (cause, reason) = match refused {
            Some(reason) => (FallbackCause::Codec, reason),
            None => (FallbackCause::Unavailable, reason_text(wanted, &availability)),
        };
        FallbackNote {
            kind,
            configured: wanted,
            playing: engine,
            reason,
            cause,
        }
    });
    Ok(Picked { engine, fallback })
}

/// The fallbacks that run now, one per wallpaper type (D-11). Nothing is stored: a restart starts with none, and the
/// configured engine is used again as soon as it is available.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Fallbacks {
    notes: Vec<FallbackNote>,
}

impl Fallbacks {
    /// Records the fallback a job of `kind` plays with, or that it plays with the configured engine (`None`). A
    /// fallback that is new or changed is logged once.
    pub fn set(&mut self, kind: WallpaperType, note: Option<FallbackNote>) {
        let known = self.notes.iter().position(|known| known.kind == kind);
        match (known, note) {
            (Some(index), Some(note)) => {
                if self.notes[index] != note {
                    log_fallback(&note);
                    self.notes[index] = note;
                }
            }
            (None, Some(note)) => {
                log_fallback(&note);
                self.notes.push(note);
            }
            (Some(index), None) => {
                self.notes.remove(index);
            }
            (None, None) => {}
        }
    }

    /// Forgets every fallback: nothing plays.
    pub fn clear(&mut self) {
        self.notes.clear();
    }

    /// The fallbacks that run now.
    pub fn notes(&self) -> &[FallbackNote] {
        &self.notes
    }
}

/// The log line of a fallback (D-11): the stored names of the configured and the playing engine and why.
fn log_fallback(note: &FallbackNote) {
    tracing::warn!(
        r#type = ?note.kind,
        configured = ?note.configured.to_legacy(),
        playing = ?note.playing.to_legacy(),
        reason = %note.reason,
        "engine fallback"
    );
}

#[cfg(test)]
mod tests {
    use sucrose_config::model::Settings;

    use super::*;

    /// 2026-11-26T12:00:00Z.
    const NOW: i64 = 1_795_694_400;

    fn nothing_there(_: &Path) -> bool {
        false
    }

    fn everything_there(_: &Path) -> bool {
        true
    }

    /// No library lacks code for this processor.
    fn nothing_lacks(_: &Path) -> bool {
        false
    }

    /// A folder with the named files, removed when dropped.
    struct Folder(PathBuf);

    impl Folder {
        fn with(files: &[&str]) -> Self {
            // Its own folder for every call: two tests with the same files run at once, and each removes its own.
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("sucrose-engines-{}-{next}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create the scratch folder");
            for name in files {
                let file = path.join(name);
                let parent = file.parent().expect("a file under the scratch folder");
                std::fs::create_dir_all(parent).expect("create the scratch folder");
                std::fs::write(file, b"x").expect("write a scratch file");
            }
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// libmpv where the loader looks for it first, relative to the executable's folder: beside it, on macOS in `mpv`.
    fn mpv_file() -> String {
        let exe_dir = std::env::temp_dir();
        let first = sucrose_engine_mpv::loader::candidates(&exe_dir, None).swap_remove(0);
        let relative = first
            .strip_prefix(&exe_dir)
            .expect("the loader looks under the executable's folder");
        relative.to_string_lossy().into_owned()
    }

    #[test]
    fn engines_next_to_the_executable_are_found_without_loading_anything() {
        let folder = Folder::with(&[&mpv_file()]);

        let report = detect_with(&folder.0, None, &everything_there, &nothing_lacks, None, None);

        assert_eq!(
            report.availability(EngineId::Mpv),
            Availability::Installed { version: None }
        );
    }

    /// A scratch folder holding a libVLC package the way `fetch-engines` places it, removed when dropped.
    struct VlcFolder(PathBuf);

    impl VlcFolder {
        fn new(name: &str, core: bool, plugins: bool) -> Self {
            let root = std::env::temp_dir().join(format!("sucrose-engines-vlc-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let bundle = root.join("vlc");
            std::fs::create_dir_all(&bundle).expect("create the vlc folder");
            std::fs::write(bundle.join(sucrose_engine_vlc::loader::LIBRARY_NAMES[0]), b"x").expect("write the library");
            if core {
                std::fs::write(bundle.join(sucrose_engine_vlc::loader::CORE_NAME), b"x")
                    .expect("write the core library");
            }
            if plugins {
                let codec = bundle.join(sucrose_engine_vlc::loader::PLUGINS_FOLDER).join("codec");
                std::fs::create_dir_all(&codec).expect("create the plugins folder");
                std::fs::write(codec.join("plugin.dll"), b"x").expect("write a plugin");
            }
            Self(root)
        }
    }

    impl Drop for VlcFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn libvlc_is_installed_when_its_library_core_and_plugins_are_in_the_vlc_folder() {
        let whole = VlcFolder::new("whole", true, true);
        let no_core = VlcFolder::new("no-core", false, true);
        let no_plugins = VlcFolder::new("no-plugins", true, false);

        let found = detect_with(
            &whole.0,
            Some(OsStr::new("")),
            &nothing_there,
            &nothing_lacks,
            None,
            None,
        );
        let torn_core = detect_with(
            &no_core.0,
            Some(OsStr::new("")),
            &nothing_there,
            &nothing_lacks,
            None,
            None,
        );
        let torn_plugins = detect_with(
            &no_plugins.0,
            Some(OsStr::new("")),
            &nothing_there,
            &nothing_lacks,
            None,
            None,
        );

        assert_eq!(
            found.availability(EngineId::Vlc),
            Availability::Installed { version: None }
        );
        for report in [torn_core, torn_plugins] {
            assert_eq!(
                report.availability(EngineId::Vlc),
                Availability::Missing {
                    hint: Hint::FilesMissing
                }
            );
        }
    }

    #[test]
    fn libvlc_is_offered_for_gif_and_video_installed_or_missing() {
        let offered = |vlc: Availability| {
            let report = EngineReport::from_fn(|engine| match engine {
                EngineId::Vlc => vlc.clone(),
                _ => Availability::Unsupported {
                    why: Unsupported::NotInThisBuild,
                },
            });
            report
                .view(
                    &[WallpaperType::Gif, WallpaperType::Video, WallpaperType::Web],
                    &Fallbacks::default(),
                    &Warehouse::default(),
                    NOW,
                )
                .offered
        };
        let listed = |engines: Vec<EngineType>| engines.contains(&EngineType::VlcPlayerLive);

        for state in [
            Availability::Installed { version: None },
            Availability::Missing {
                hint: Hint::FilesMissing,
            },
        ] {
            let views = offered(state);
            assert!(listed(views[0].engines.clone()), "Gif");
            assert!(listed(views[1].engines.clone()), "Video");
            assert!(!listed(views[2].engines.clone()), "Web");
        }
    }

    #[test]
    fn the_built_in_video_player_is_offered_for_video_only_and_alone_makes_video_playable() {
        let report = EngineReport::from_fn(|engine| {
            if engine == EngineId::BuiltInVideo {
                Availability::Installed { version: None }
            } else {
                Availability::Missing {
                    hint: Hint::FilesMissing,
                }
            }
        });

        let view = report.view(
            &[WallpaperType::Gif, WallpaperType::Video, WallpaperType::Web],
            &Fallbacks::default(),
            &Warehouse::default(),
            NOW,
        );

        let offered = |kind: WallpaperType| {
            view.offered
                .iter()
                .find(|offered| offered.kind == kind)
                .map(|offered| offered.engines.clone())
                .unwrap_or_default()
        };
        assert!(offered(WallpaperType::Video).contains(&EngineType::NebulaLive), "Video");
        assert!(!offered(WallpaperType::Gif).contains(&EngineType::NebulaLive), "Gif");
        assert!(!offered(WallpaperType::Web).contains(&EngineType::NebulaLive), "Web");
        assert_eq!(
            view.playable,
            vec![WallpaperType::Video],
            "only Video plays with only this engine"
        );
        assert!(
            view.engines
                .iter()
                .any(|entry| entry.engine == EngineType::NebulaLive && matches!(entry.state, EngineState::Ready { .. })),
            "{:?}",
            view.engines
        );
    }

    #[test]
    fn a_library_without_code_for_this_processor_has_no_build_for_it() {
        let library = Path::new("libmpv.2.dylib");

        assert_eq!(
            library_state(None, &|_| true),
            Availability::Missing {
                hint: Hint::FilesMissing
            }
        );
        assert_eq!(
            library_state(Some(library), &|_| true),
            Availability::Unsupported {
                why: Unsupported::Architecture
            }
        );
        assert_eq!(
            library_state(Some(library), &nothing_lacks),
            Availability::Installed { version: None }
        );
        // The report asks it about the file it found.
        let folder = Folder::with(&[&mpv_file()]);
        let asked_about_mpv = |path: &Path| path.starts_with(&folder.0);
        let report = detect_with(&folder.0, None, &everything_there, &asked_about_mpv, None, None);
        assert_eq!(
            report.availability(EngineId::Mpv),
            Availability::Unsupported {
                why: Unsupported::Architecture
            }
        );
    }

    /// A cloneable in-memory sink for the log formatter.
    #[derive(Clone, Default)]
    struct Sink(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The lines `run` logged on this thread, without level, target, time or colors.
    fn lines_during(run: impl FnOnce()) -> Vec<String> {
        let sink = Sink::default();
        let writer = sink.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .without_time()
            .with_target(false)
            .with_level(false)
            .finish();
        crate::test_log::with_subscriber(subscriber, run);
        let bytes = sink.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(|line| line.trim().to_owned())
            .collect()
    }

    #[test]
    fn the_windows_lines_are_written_where_windows_answers() {
        let redist = VcRedist {
            installed: true,
            version: "v14.44.35211.00".to_owned(),
        };
        let arch = Arch::current();

        let windows = lines_during(|| log_windows_prerequisites(Some(&redist), true, Some("158.0.4370.33")));
        assert_eq!(
            windows,
            [
                format!("Visual C++ Redistributable installed=true version=\"v14.44.35211.00\" arch={arch:?}"),
                format!("WebView2 Runtime version=\"158.0.4370.33\" floor=\"{WEBVIEW2_FLOOR}\""),
            ]
        );
        let no_runtime = lines_during(|| log_windows_prerequisites(None, true, None));
        assert_eq!(no_runtime, [format!("WebView2 Runtime floor=\"{WEBVIEW2_FLOOR}\"")]);
        // macOS and Linux: neither prerequisite exists, so neither is written about.
        let elsewhere = lines_during(|| log_windows_prerequisites(None, false, None));
        assert!(elsewhere.is_empty(), "{elsewhere:?}");
    }

    #[test]
    fn a_missing_mpv_library_is_reported_with_the_repair_hint() {
        let folder = Folder::with(&[]);

        let report = detect_with(
            &folder.0,
            Some(OsStr::new("")),
            &nothing_there,
            &nothing_lacks,
            None,
            None,
        );

        assert_eq!(
            report.availability(EngineId::Mpv),
            Availability::Missing {
                hint: Hint::FilesMissing
            }
        );
    }

    #[test]
    fn cef_needs_every_file_next_to_the_executable() {
        let folder = Folder::with(&[]);

        let whole =
            detect_with(&folder.0, None, &everything_there, &nothing_lacks, None, None).availability(EngineId::Cef);
        let torn = detect_with(
            &folder.0,
            None,
            &|path| !path.ends_with("icudtl.dat"),
            &nothing_lacks,
            None,
            None,
        )
        .availability(EngineId::Cef);

        if sucrose_engine_cef::BUILT {
            assert!(
                matches!(whole, Availability::Installed { version: Some(_) }),
                "{whole:?}"
            );
            assert_eq!(
                torn,
                Availability::Missing {
                    hint: Hint::FilesMissing
                }
            );
        } else {
            assert!(matches!(whole, Availability::Unsupported { .. }), "{whole:?}");
        }
    }

    #[test]
    fn cef_with_a_missing_redistributable_is_missing_with_the_version_to_install() {
        let hint = Hint::VcRedistMissing {
            needed: "14.40.33816.0".to_owned(),
        };

        let state = cef_state(Path::new("."), &everything_there, &nothing_lacks, Some(hint.clone()));

        if sucrose_engine_cef::BUILT {
            assert_eq!(state, Availability::Missing { hint });
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_helper_of_cef_without_an_execute_bit_is_not_there() {
        use std::os::unix::fs::PermissionsExt as _;

        let folder = Folder::with(&["Sucrose Helper", "resources.pak"]);
        let helper = folder.0.join("Sucrose Helper");
        let mode = |mode| std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(mode)).expect("mode");

        mode(0o644);
        assert!(!present(&helper));
        mode(0o755);
        assert!(present(&helper));
        assert!(
            present(&folder.0.join("resources.pak")),
            "other files need no execute bit"
        );
        assert!(!present(&folder.0.join("missing")));
    }

    #[test]
    fn cef_on_macos_needs_its_framework_its_data_and_its_helper_and_code_for_this_mac() {
        let program = Path::new("Sucrose.app").join("Contents").join("MacOS");
        let state = |exists: &dyn Fn(&Path) -> bool, lacks_code: &dyn Fn(&Path) -> bool| {
            cef_files_state(true, &program, exists, lacks_code)
        };
        let missing = Some(Availability::Missing {
            hint: Hint::FilesMissing,
        });

        assert_eq!(state(&everything_there, &nothing_lacks), None);
        for name in [
            "Chromium Embedded Framework",
            "icudtl.dat",
            "resources.pak",
            "Sucrose Helper",
        ] {
            assert_eq!(state(&|path| !path.ends_with(name), &nothing_lacks), missing, "{name}");
        }
        // The files Windows needs are not what a Mac is asked for.
        assert_eq!(state(&|path| path.ends_with("libcef.dll"), &nothing_lacks), missing);
        assert_eq!(
            state(&everything_there, &|path| path.ends_with("Chromium Embedded Framework")),
            Some(Availability::Unsupported {
                why: Unsupported::Architecture
            })
        );
    }

    #[test]
    fn the_redistributable_must_be_installed_and_at_least_the_legacy_version() {
        let redist = |installed, version: &str| VcRedist {
            installed,
            version: version.to_owned(),
        };

        assert_eq!(vc_missing(None), None);
        assert_eq!(vc_missing(Some(&redist(true, "v14.44.35211.00"))), None);
        assert_eq!(vc_missing(Some(&redist(true, "v14.40.33816.00"))), None);
        for refused in [
            redist(false, "v14.44.35211.00"),
            redist(true, "v14.38.33135.00"),
            redist(true, ""),
            redist(false, ""),
        ] {
            assert_eq!(
                vc_missing(Some(&refused)),
                Some(Hint::VcRedistMissing {
                    needed: "14.40.33816.0".to_owned()
                }),
                "{refused:?}"
            );
        }
    }

    #[test]
    fn the_view_lists_every_engine_the_playable_types_and_the_fallbacks() {
        let report = EngineReport::from_fn(|engine| match engine {
            EngineId::Mpv => Availability::Installed {
                version: Some("0.40".to_owned()),
            },
            EngineId::Cef => Availability::Missing {
                hint: Hint::VcRedistMissing {
                    needed: "14.40.33816.0".to_owned(),
                },
            },
            _ => Availability::Unsupported {
                why: Unsupported::Architecture,
            },
        });
        let mut fallbacks = Fallbacks::default();
        fallbacks.set(
            WallpaperType::Web,
            Some(FallbackNote {
                kind: WallpaperType::Web,
                configured: EngineId::OsWebView,
                playing: EngineId::Cef,
                reason: "x".to_owned(),
                cause: FallbackCause::Unavailable,
            }),
        );

        fallbacks.set(
            WallpaperType::Video,
            Some(FallbackNote {
                kind: WallpaperType::Video,
                configured: EngineId::BuiltInVideo,
                playing: EngineId::Mpv,
                reason: "x".to_owned(),
                cause: FallbackCause::Codec,
            }),
        );

        let view = report.view(
            &[WallpaperType::Video, WallpaperType::Web],
            &fallbacks,
            &Warehouse::default(),
            NOW,
        );

        assert_eq!(view.engines.len(), ALL.len());
        assert_eq!(view.engines[0].engine, EngineType::MpvPlayerLive);
        assert_eq!(
            view.engines[0].state,
            EngineState::Ready {
                version: Some("0.40".to_owned())
            }
        );
        assert_eq!(
            view.engines[2].state,
            EngineState::Missing {
                hint: HintView::VcRedistMissing {
                    needed: "14.40.33816.0".to_owned()
                },
                installable: true
            }
        );
        assert_eq!(view.engines[3].state, EngineState::Unsupported { architecture: true });
        assert_eq!(view.supported, [WallpaperType::Video, WallpaperType::Web]);
        assert_eq!(view.playable, [WallpaperType::Video]);
        assert_eq!(
            view.fallbacks,
            [
                FallbackView {
                    kind: WallpaperType::Web,
                    configured: EngineType::WebViewLive,
                    playing: EngineType::CefSharpLive,
                    notify: true,
                    cause: FallbackCauseView::Unavailable
                },
                FallbackView {
                    kind: WallpaperType::Video,
                    configured: EngineType::NebulaLive,
                    playing: EngineType::MpvPlayerLive,
                    notify: true,
                    cause: FallbackCauseView::Codec
                },
            ]
        );
    }

    #[test]
    fn the_view_offers_each_type_the_engines_whose_slice_landed_for_it_installed_or_not() {
        let report = EngineReport::from_fn(|engine| match engine {
            EngineId::Mpv => Availability::Installed { version: None },
            EngineId::Cef => Availability::Missing {
                hint: Hint::FilesMissing,
            },
            _ => Availability::Unsupported {
                why: Unsupported::NotInThisBuild,
            },
        });

        let view = report.view(
            &[WallpaperType::Video, WallpaperType::Web],
            &Fallbacks::default(),
            &Warehouse::default(),
            NOW,
        );

        assert_eq!(
            view.offered,
            [
                OfferedView {
                    kind: WallpaperType::Video,
                    engines: vec![EngineType::MpvPlayerLive, EngineType::CefSharpLive],
                },
                OfferedView {
                    kind: WallpaperType::Web,
                    engines: vec![EngineType::CefSharpLive],
                },
            ],
            "CEF plays a video through its generated page, so Video offers it; WebView2 is not in this build"
        );
    }

    #[test]
    fn the_legacy_date_time_text_reads_and_writes_as_the_same_instant() {
        assert_eq!(parse_time("2026-11-26T12:00:00"), Some(NOW));
        assert_eq!(parse_time("2026-11-26T12:00:00Z"), Some(NOW));
        assert_eq!(parse_time("2026-11-26T15:00:00.1234567+03:00"), Some(NOW));
        assert_eq!(parse_time("2026-11-26T09:00:00-03:00"), Some(NOW));
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time(&format_time(NOW)), Some(NOW));
        assert_eq!(format_time(NOW), "2026-11-26T12:00:00.0000000+00:00");
    }

    #[test]
    fn a_text_that_is_not_a_date_time_does_not_parse() {
        for text in [
            "",
            "yesterday",
            "2026-13-01T00:00:00",
            "2026-11-26",
            "2026-11-26T25:00:00",
            "2026-11-26T12:00",
        ] {
            assert_eq!(parse_time(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_fallback_is_announced_unless_its_engine_is_snoozed_for_now() {
        let mut warehouse = Warehouse::default();
        assert!(
            !snoozed(&warehouse, EngineId::OsWebView, NOW),
            "the default is the minimum date"
        );

        warehouse.web_view_time = format_time(NOW + 3_600);
        assert!(snoozed(&warehouse, EngineId::OsWebView, NOW), "the quiet time is ahead");
        assert!(
            !snoozed(&warehouse, EngineId::Cef, NOW),
            "the other engine has its own field"
        );
        assert!(
            !snoozed(&warehouse, EngineId::OsWebView, NOW + 3_601),
            "the quiet time passed"
        );

        warehouse.web_view_time = format_time(NOW + 10 * SNOOZE_SECS);
        assert!(
            !snoozed(&warehouse, EngineId::OsWebView, NOW),
            "a time far ahead is no snooze"
        );
        warehouse.web_view_time = "not a time".to_owned();
        assert!(
            !snoozed(&warehouse, EngineId::OsWebView, NOW),
            "an unparsable text is no snooze"
        );
    }

    #[test]
    fn a_legacy_value_is_honoured_and_a_snooze_writes_the_field_of_its_engine_only() {
        let mut warehouse = Warehouse {
            cef_sharp_time: "2026-11-27T01:02:03.1234567+03:00".to_owned(),
            ..Warehouse::default()
        };
        assert!(snoozed(&warehouse, EngineId::Cef, NOW), "C# stored now plus a day");

        assert!(snooze(&mut warehouse, EngineId::OsWebView, NOW));
        assert_eq!(warehouse.web_view_time, "2026-11-27T12:00:00.0000000+00:00");
        assert!(snoozed(&warehouse, EngineId::OsWebView, NOW));
        let before = warehouse.clone();
        assert!(!snooze(&mut warehouse, EngineId::Mpv, NOW), "mpv has no field");
        assert!(!can_snooze(EngineId::Mpv) && can_snooze(EngineId::Cef));
        assert_eq!(warehouse, before, "nothing changes for an engine without a field");
    }

    #[test]
    fn the_view_does_not_notify_for_a_snoozed_engine() {
        let report = EngineReport::from_fn(|_| Availability::Unsupported {
            why: Unsupported::NotInThisBuild,
        });
        let mut fallbacks = Fallbacks::default();
        fallbacks.set(
            WallpaperType::Web,
            Some(FallbackNote {
                kind: WallpaperType::Web,
                configured: EngineId::OsWebView,
                playing: EngineId::Cef,
                reason: "x".to_owned(),
                cause: FallbackCause::Unavailable,
            }),
        );
        let mut warehouse = Warehouse::default();
        snooze(&mut warehouse, EngineId::OsWebView, NOW);

        let view = report.view(&[WallpaperType::Web], &fallbacks, &warehouse, NOW);

        assert!(!view.fallbacks[0].notify);
        let fresh = report.view(&[WallpaperType::Web], &fallbacks, &Warehouse::default(), NOW);
        assert!(fresh.fallbacks[0].notify);
    }

    #[test]
    fn missing_engine_files_are_not_installable_by_sucrose() {
        assert!(!installable(&Hint::FilesMissing));
        assert!(installable(&Hint::RuntimeMissing));
    }

    #[test]
    fn a_missing_or_outdated_webview2_runtime_is_installable_where_a_download_exists() {
        let outdated = Hint::RuntimeOutdated {
            found: "100.0".to_owned(),
            needed: WEBVIEW2_FLOOR.to_owned(),
        };
        for arch in [Arch::X86, Arch::X64, Arch::Arm64] {
            assert!(installable_on(&Hint::RuntimeMissing, arch), "{arch:?}");
            assert!(installable_on(&outdated, arch), "{arch:?}");
            assert!(!installable_on(&Hint::FilesMissing, arch), "{arch:?}");
        }
        assert!(!installable_on(&Hint::RuntimeMissing, Arch::Other));
        assert!(!installable_on(&outdated, Arch::Other));
        assert!(installable_on(
            &Hint::VcRedistMissing {
                needed: "14.40".to_owned()
            },
            Arch::X64
        ));
    }

    #[test]
    fn the_install_recheck_accepts_only_a_runtime_newer_than_the_floor() {
        assert!(webview2_is_fine(Some("158.0.4370.33")));
        assert!(!webview2_is_fine(Some(WEBVIEW2_FLOOR)));
        assert!(!webview2_is_fine(Some("100.0.1")));
        assert!(!webview2_is_fine(None));
    }

    #[test]
    fn the_application_embedder_is_installed_where_it_is_built_and_application_is_offered_with_aurora() {
        assert_eq!(app_embedder_state(true), Availability::Installed { version: None });
        assert_eq!(
            app_embedder_state(false),
            Availability::Unsupported {
                why: Unsupported::NotInThisBuild
            }
        );
        let report = detect_with(Path::new("."), None, &everything_there, &nothing_lacks, None, None);
        assert_eq!(
            report.availability(EngineId::AppEmbedder),
            app_embedder_state(sucrose_platform::app::EMBED_BUILT)
        );
        assert!(EngineId::AppEmbedder.supports(WallpaperType::Application));
        assert_eq!(EngineId::AppEmbedder.to_legacy(), EngineType::AuroraLive);
        if cfg!(windows) {
            let picked = pick(
                &report,
                WallpaperType::Application,
                EngineType::AuroraLive,
                &refuses_nothing,
            )
            .expect("Application plays");
            assert_eq!(picked.engine, EngineId::AppEmbedder);
            assert!(picked.fallback.is_none());
        }
    }

    #[test]
    fn the_built_in_video_player_is_installed_where_it_is_built() {
        // macOS: the player is the system's and carries its version. Windows has none to give.
        assert_eq!(
            built_in_state(true, Some("15.7.1")),
            Availability::Installed {
                version: Some("15.7.1".to_owned())
            }
        );
        assert_eq!(built_in_state(true, None), Availability::Installed { version: None });
        assert_eq!(
            built_in_state(false, Some("15.7.1")),
            Availability::Unsupported {
                why: Unsupported::NotInThisBuild
            }
        );
        let system = Some("15.7.1");
        let report = detect_with(Path::new("."), None, &everything_there, &nothing_lacks, None, system);
        assert_eq!(
            report.availability(EngineId::BuiltInVideo),
            built_in_state(
                sucrose_engine_mf::BUILT || sucrose_engine_avf::BUILT,
                system.filter(|_| sucrose_engine_avf::BUILT)
            )
        );
    }

    #[test]
    fn the_built_in_gif_renderer_is_ready_with_the_system_version_on_macos() {
        assert_eq!(
            built_in_gif_state(true, Some("15.7.1")),
            Availability::Installed {
                version: Some("15.7.1".to_owned())
            }
        );
        assert_eq!(
            built_in_gif_state(true, None),
            Availability::Installed { version: None }
        );
        assert_eq!(
            built_in_gif_state(false, Some("15.7.1")),
            Availability::Unsupported {
                why: Unsupported::NotInThisBuild
            }
        );
        // The report of the machine that runs this: Windows has the renderer without a version, macOS with the system's,
        // Linux not at all.
        let report = detect_with(
            Path::new("."),
            None,
            &everything_there,
            &nothing_lacks,
            None,
            Some("15.7.1"),
        );
        let expected = if cfg!(target_os = "macos") {
            Availability::Installed {
                version: Some("15.7.1".to_owned()),
            }
        } else if cfg!(windows) {
            Availability::Installed { version: None }
        } else {
            Availability::Unsupported {
                why: Unsupported::NotInThisBuild,
            }
        };
        assert_eq!(report.availability(EngineId::BuiltInGif), expected);
    }

    #[test]
    fn the_web_engines_play_the_types_whose_pages_they_have_and_nothing_else() {
        let report = EngineReport::from_fn(|_| Availability::Installed { version: None });

        for engine in [EngineId::Cef, EngineId::OsWebView] {
            for kind in [
                WallpaperType::Web,
                WallpaperType::Gif,
                WallpaperType::Video,
                WallpaperType::Url,
                WallpaperType::YouTube,
            ] {
                assert!(
                    report.availability_for(kind, engine).is_available(),
                    "{engine:?} plays {kind:?} (a theme page, a generated page or an address)"
                );
            }
            assert_eq!(
                report.availability_for(WallpaperType::Application, engine),
                Availability::Unsupported {
                    why: Unsupported::NotInThisBuild
                },
                "{engine:?} Application"
            );
        }
    }

    #[test]
    fn webview2_is_installed_with_the_version_of_a_runtime_newer_than_the_floor() {
        assert_eq!(
            webview2_state(true, Some("158.0.4370.33")),
            Availability::Installed {
                version: Some("158.0.4370.33".to_owned())
            }
        );
        assert_eq!(
            webview2_state(true, Some("131.0.2903.71")),
            Availability::Installed {
                version: Some("131.0.2903.71".to_owned())
            }
        );
    }

    #[test]
    fn webview2_at_the_floor_or_older_is_outdated_and_the_hint_says_what_was_found() {
        for found in ["131.0.2903.70", "131.0.2903.69", "100.0.1185.29"] {
            assert_eq!(
                webview2_state(true, Some(found)),
                Availability::Missing {
                    hint: Hint::RuntimeOutdated {
                        found: found.to_owned(),
                        needed: "131.0.2903.70".to_owned()
                    }
                },
                "{found}"
            );
        }
    }

    #[test]
    fn webview2_without_a_runtime_is_missing_and_without_the_engine_it_is_not_in_this_build() {
        assert_eq!(
            webview2_state(true, None),
            Availability::Missing {
                hint: Hint::RuntimeMissing
            }
        );
        assert_eq!(
            webview2_state(false, Some("158.0.4370.33")),
            Availability::Unsupported {
                why: Unsupported::NotInThisBuild
            }
        );
    }

    #[test]
    fn the_os_web_view_of_macos_is_ready_with_the_system_version() {
        assert_eq!(
            os_web_view_state(true, Some("15.7.1")),
            Availability::Installed {
                version: Some("15.7.1".to_owned())
            }
        );
        assert_eq!(os_web_view_state(true, None), Availability::Installed { version: None });
        for version in [Some("158.0.4370.33"), None] {
            assert_eq!(
                os_web_view_state(false, version),
                webview2_state(sucrose_engine_webview2::BUILT, version),
                "{version:?}"
            );
        }
    }

    #[test]
    fn detect_asks_the_runtime_version_through_the_webview2_state() {
        let report = detect_with(
            Path::new("."),
            None,
            &everything_there,
            &nothing_lacks,
            None,
            Some("158.0.4370.33"),
        );

        let state = report.availability(EngineId::OsWebView);

        if sucrose_engine_webview2::BUILT || sucrose_engine_webkit::BUILT {
            assert_eq!(
                state,
                Availability::Installed {
                    version: Some("158.0.4370.33".to_owned())
                }
            );
        } else {
            assert!(matches!(state, Availability::Unsupported { .. }), "{state:?}");
        }
    }

    fn only(available: &'static [EngineId]) -> EngineReport {
        EngineReport::from_fn(|engine| {
            if available.contains(&engine) {
                Availability::Installed { version: None }
            } else {
                Availability::Missing {
                    hint: Hint::FilesMissing,
                }
            }
        })
    }

    #[test]
    fn an_available_configured_engine_plays_without_a_fallback() {
        let picked = pick(
            &only(&[EngineId::Cef]),
            WallpaperType::Web,
            EngineType::CefSharpLive,
            &refuses_nothing,
        )
        .expect("an engine");

        assert_eq!(picked.engine, EngineId::Cef);
        assert_eq!(picked.fallback, None);
    }

    /// What the built-in player of macOS says about a WebM file.
    const WEBM: &str = "the file is WebM and macOS's own player does not decode it";

    fn refuses_nothing(_: EngineId) -> Option<String> {
        None
    }

    fn refuses_the_built_in(engine: EngineId) -> Option<String> {
        (engine == EngineId::BuiltInVideo).then(|| WEBM.to_owned())
    }

    #[test]
    fn a_webm_set_to_the_built_in_player_plays_with_mpv_for_this_run() {
        use EngineId::{BuiltInVideo, Cef, Mpv, OsWebView, Vlc};

        let pick_video = |available, refusal: &dyn Fn(EngineId) -> Option<String>| {
            pick(&only(available), WallpaperType::Video, EngineType::NebulaLive, refusal).expect("an engine")
        };
        let stand_ins: [(&'static [EngineId], EngineId); 4] = [
            (&[BuiltInVideo, Mpv, Vlc, Cef, OsWebView], Mpv),
            (&[BuiltInVideo, Vlc, Cef, OsWebView], Vlc),
            (&[BuiltInVideo, Cef, OsWebView], Cef),
            (&[BuiltInVideo, OsWebView], OsWebView),
        ];
        for (available, playing) in stand_ins {
            let picked = pick_video(available, &refuses_the_built_in);

            assert_eq!(picked.engine, playing);
            let note = picked.fallback.expect("a fallback");
            assert_eq!(
                (note.configured, note.playing, note.cause),
                (BuiltInVideo, playing, FallbackCause::Codec)
            );
            assert_eq!(note.reason, WEBM);
        }
        // The next file the player can decode is its own again, and the note of the type ends.
        let available: &'static [EngineId] = &[BuiltInVideo, Mpv];
        let mut fallbacks = Fallbacks::default();
        fallbacks.set(
            WallpaperType::Video,
            pick_video(available, &refuses_the_built_in).fallback,
        );
        assert_eq!(fallbacks.notes().len(), 1);
        let picked = pick_video(available, &refuses_nothing);
        assert_eq!((picked.engine, &picked.fallback), (BuiltInVideo, &None));
        fallbacks.set(WallpaperType::Video, picked.fallback);
        assert!(fallbacks.notes().is_empty());
    }

    #[test]
    fn a_refused_file_never_stands_in_with_the_built_in_player() {
        let report = only(&[EngineId::BuiltInVideo, EngineId::Vlc]);

        let picked = pick(
            &report,
            WallpaperType::Video,
            EngineType::MpvPlayerLive,
            &refuses_the_built_in,
        )
        .expect("an engine");

        assert_eq!(picked.engine, EngineId::Vlc);
        let note = picked.fallback.expect("a fallback");
        assert_eq!(
            (note.configured, note.cause),
            (EngineId::Mpv, FallbackCause::Unavailable)
        );
        assert_eq!(note.reason, "its files are missing");
        // The file is not read for a choice that never considers the built-in player.
        let picked = pick(
            &only(&[EngineId::Mpv, EngineId::BuiltInVideo]),
            WallpaperType::Video,
            EngineType::MpvPlayerLive,
            &|_| panic!("the file is read although mpv plays it"),
        )
        .expect("an engine");
        assert_eq!(picked.engine, EngineId::Mpv);
    }

    #[test]
    fn the_built_in_players_refusal_is_read_from_the_files_bytes() {
        let folder = Folder::with(&["not-a-video.webm"]);
        let file = folder.0.join("video.mp4");
        // The header of a WebM file under another name: the name does not count.
        let header = [0x1A, 0x45, 0xDF, 0xA3, 0x87, 0x42, 0x82, 0x84, b'w', b'e', b'b', b'm'];
        std::fs::write(&file, header).expect("write a scratch file");

        assert_eq!(built_in_refusal(true, &file, || false).as_deref(), Some(WEBM));
        assert_eq!(built_in_refusal(false, &file, || false), None, "not in this build");
        // What cannot be judged or read is left to the player.
        for path in [
            folder.0.join("not-a-video.webm"),
            folder.0.join("missing"),
            folder.0.clone(),
        ] {
            assert_eq!(built_in_refusal(true, &path, || false), None, "{}", path.display());
        }
    }

    #[test]
    fn a_missing_configured_engine_falls_back_for_this_run_and_says_why() {
        let report = EngineReport::from_fn(|engine| match engine {
            EngineId::Cef => Availability::Installed { version: None },
            _ => Availability::Unsupported {
                why: Unsupported::NotInThisBuild,
            },
        });

        let picked = pick(&report, WallpaperType::Web, EngineType::WebViewLive, &refuses_nothing).expect("an engine");

        assert_eq!(picked.engine, EngineId::Cef);
        let note = picked.fallback.expect("a fallback");
        assert_eq!((note.configured, note.playing), (EngineId::OsWebView, EngineId::Cef));
        assert!(note.reason.contains("does not play"), "{}", note.reason);
    }

    #[test]
    fn a_windows_settings_file_keeps_its_engine_names_and_plays_on_a_mac_or_is_refused() {
        let text =
            br#"{"Engine":{"Gif":"XavierLive","Web":"WebViewLive","Video":"NebulaLive","Application":"AuroraLive"}}"#;
        let settings = Settings::from_slice(text).expect("a settings file");
        // A report like a Mac's in this round: libmpv and CEF, every other engine not in this build.
        let mac = EngineReport::from_fn(|engine| match engine {
            EngineId::Mpv | EngineId::Cef => Availability::Installed { version: None },
            _ => Availability::Unsupported {
                why: Unsupported::NotInThisBuild,
            },
        });

        for (kind, stored, playing) in [
            (WallpaperType::Gif, settings.engine.gif, EngineId::Mpv),
            (WallpaperType::Web, settings.engine.web, EngineId::Cef),
            (WallpaperType::Video, settings.engine.video, EngineId::Mpv),
        ] {
            let picked = pick(&mac, kind, stored, &refuses_nothing).expect("an engine");
            assert_eq!(picked.engine, playing, "{kind:?}");
            let note = picked.fallback.expect("a fallback");
            assert_eq!(
                (note.configured, note.playing),
                (EngineId::from_legacy(stored), playing),
                "{kind:?}"
            );
            assert!(note.reason.contains("does not play"), "{kind:?}: {}", note.reason);
        }
        assert_eq!(
            pick(
                &mac,
                WallpaperType::Application,
                settings.engine.application,
                &refuses_nothing
            ),
            Err(NO_ENGINE.to_owned())
        );

        let written: serde_json::Value =
            serde_json::from_slice(&settings.to_bytes().expect("the settings write")).expect("JSON");
        for (field, name) in [
            ("Gif", "XavierLive"),
            ("Web", "WebViewLive"),
            ("Video", "NebulaLive"),
            ("Application", "AuroraLive"),
        ] {
            assert_eq!(written["Engine"][field], name, "{field}");
        }
    }

    #[test]
    fn a_type_no_available_engine_can_play_is_refused_with_its_own_sentence_and_the_hint() {
        let refused = pick(
            &only(&[]),
            WallpaperType::Video,
            EngineType::MpvPlayerLive,
            &refuses_nothing,
        )
        .expect_err("no engine");

        assert!(refused.starts_with(NO_ENGINE), "{refused}");
        assert!(refused.contains("files of mpv are missing"), "{refused}");
        let bare = pick(
            &EngineReport::from_fn(|_| Availability::Unsupported {
                why: Unsupported::NotInThisBuild,
            }),
            WallpaperType::Video,
            EngineType::MpvPlayerLive,
            &refuses_nothing,
        )
        .expect_err("no engine");
        assert_eq!(bare, NO_ENGINE);
    }

    #[test]
    fn fallbacks_keep_one_note_per_type_and_forget_it_when_the_configured_engine_plays() {
        let note = |playing| FallbackNote {
            kind: WallpaperType::Web,
            configured: EngineId::OsWebView,
            playing,
            reason: "x".to_owned(),
            cause: FallbackCause::Unavailable,
        };
        let mut fallbacks = Fallbacks::default();

        fallbacks.set(WallpaperType::Web, Some(note(EngineId::Cef)));
        fallbacks.set(WallpaperType::Web, Some(note(EngineId::Cef)));
        assert_eq!(fallbacks.notes().len(), 1);
        fallbacks.set(WallpaperType::Web, Some(note(EngineId::Vlc)));
        assert_eq!(fallbacks.notes()[0].playing, EngineId::Vlc);
        fallbacks.set(WallpaperType::Web, None);

        assert!(fallbacks.notes().is_empty());
    }

    #[test]
    fn the_hint_names_the_engine_and_what_to_do() {
        assert_eq!(
            hint_text(
                EngineId::Cef,
                &Hint::VcRedistMissing {
                    needed: "14.40.33816.0".to_owned()
                }
            ),
            "CEF needs the Visual C++ Redistributable 14.40.33816.0 or newer."
        );
        assert!(hint_text(EngineId::Mpv, &Hint::FilesMissing).contains("Reinstall or repair"));
    }
}

//! The service's only owner of the settings store (D-11, ARCH-04, ARCH-05).
//!
//! Every change the Portal asks for passes through [`SettingsHost::apply`]: it is validated, written atomically and the
//! value that was stored is what the Portal is told. Nothing else in the service writes `Sucrose.json`, and the Portal
//! only ever sees [`SettingsHost::view`] and the `Changed` events. Requests are applied one at a time on the service's
//! main thread, so the last change wins and there is no second writer and no cache.

use std::{ffi::OsStr, path::Path};

use sucrose_config::{
    migrate::migrate,
    model::{Backgroundog, Settings},
    store::{LoadOutcome, Store},
};
use sucrose_core::{
    language::Language,
    settings::{EngineType, PerformanceType, RuleCondition},
};
use sucrose_engine_web::args::{self, SucroseInputs, Switch, WebEngine};
use sucrose_ipc::portal::{
    MAX_ADAPTER_TEXT, MAX_CYCLING_EXCLUSION, MAX_CYCLING_FOLDER, MAX_PATH_TEXT, MAX_SWITCH_NAME, MAX_SWITCH_VALUE,
    MAX_SWITCHES, PING_HOSTS, PerformanceView, PortalEvent, PortalSettings, STORAGE_UNITS, SettingChange, SoundView,
    SwitchView,
};

use crate::{governor::RuleSet, portal_link::clip};

/// What the Portal is told when a change could not be written (UI-SPEC "Setting not saved").
pub const NOT_SAVED: &str = "Your setting couldn't be saved. Try again.";

/// The image types the legacy background picker offers (formats, case-insensitive).
const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "tiff", "webp", "gif"];

/// The settings of the running service and the file they are saved in.
#[derive(Debug)]
pub struct SettingsHost {
    /// The store that owns the file; `None` when the file could not be opened, then nothing can be saved.
    store: Option<Store>,
    /// The settings in use while there is no store.
    unsaved: Settings,
}

impl SettingsHost {
    /// Opens the settings in `setting_dir` (see [`Store::open`] for the load order and `legacy`). When the folder cannot
    /// be opened the legacy files are still migrated, in memory only, so the wallpaper plays; changes are then refused.
    pub fn open(setting_dir: &Path, legacy: Option<(&Path, &Path)>) -> (Self, LoadOutcome) {
        match Store::open(setting_dir, legacy) {
            Ok((store, outcome)) => (
                Self {
                    store: Some(store),
                    unsaved: Settings::default(),
                },
                outcome,
            ),
            Err(error) => {
                tracing::error!(%error, "the settings file cannot be opened; using the legacy settings without saving");
                let (unsaved, outcome) = match legacy {
                    Some((legacy_setting_dir, legacy_root)) => {
                        (migrate(legacy_setting_dir, legacy_root), LoadOutcome::Migrated)
                    }
                    None => (Settings::default(), LoadOutcome::Defaults),
                };
                (Self { store: None, unsaved }, outcome)
            }
        }
    }

    /// A host without a file, for when the OS reports no config folder: the defaults, nothing can be saved.
    pub fn unsaved(settings: Settings) -> Self {
        Self {
            store: None,
            unsaved: settings,
        }
    }

    /// Whether changes are written to a file.
    pub fn persists(&self) -> bool {
        self.store.is_some()
    }

    /// The settings in use.
    pub fn settings(&self) -> &Settings {
        self.store.as_ref().map_or(&self.unsaved, Store::settings)
    }

    /// What the Portal sees of the settings: a copy of the values it shows, never the file (D-11).
    pub fn view(&self) -> PortalSettings {
        view_of(self.settings())
    }

    /// Validates `change`, writes it and returns what was stored (numbers clamped to the legacy ranges). On a refused
    /// value or a failed write the previous settings stay and the error is the sentence the Portal shows.
    pub fn apply(&mut self, change: SettingChange) -> Result<SettingChange, String> {
        let stored = validate(change)?;
        check_limit_unit(&self.settings().update.limit_type, &stored)?;
        // An exclusion that is in the wanted state already, or a reset of an empty list, changes and writes nothing.
        if unchanged(self.settings(), &stored) {
            return Ok(stored);
        }
        self.update(|settings| write(settings, &stored))?;
        Ok(stored)
    }

    /// Stores `Update.State` (a package is downloading); nothing is written when it holds that value already.
    pub fn set_update_state(&mut self, state: bool) -> Result<(), String> {
        if self.settings().update.state == state {
            return Ok(());
        }
        self.update(move |settings| settings.update.state = state)
    }

    /// Stores `Update.Time`, the text of the time a check began.
    pub fn set_update_time(&mut self, time: String) -> Result<(), String> {
        self.update(move |settings| settings.update.time = time)
    }

    /// Changes the settings for the service itself (the selected theme, the library location and the like) and saves
    /// them. When the save fails the previous settings stay.
    pub fn update(&mut self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let Some(store) = self.store.as_mut() else {
            return Err(NOT_SAVED.to_owned());
        };
        store.update(change).map_err(|error| {
            tracing::warn!(%error, "the settings cannot be saved");
            NOT_SAVED.to_owned()
        })
    }
}

/// Checks `change` and returns the value to store: numbers are clamped to the ranges of the legacy Portal, a
/// background image must be empty or an absolute path of an image type the legacy picker offers, an engine must be
/// one the legacy list of its wallpaper type allows, and a list of CEF or WebView2 switches must hold valid, distinct names (D-17).
pub fn validate(change: SettingChange) -> Result<SettingChange, String> {
    Ok(match change {
        SettingChange::BackgroundOpacity(value) => SettingChange::BackgroundOpacity(value.min(100)),
        SettingChange::LibraryPagination(value) => SettingChange::LibraryPagination(value.clamp(1, 100)),
        SettingChange::StoreDuration(value) => SettingChange::StoreDuration(value.clamp(1, 24)),
        SettingChange::StorePagination(value) => SettingChange::StorePagination(value.clamp(1, 100)),
        SettingChange::AdaptiveLayout(value) => SettingChange::AdaptiveLayout(value.min(100)),
        SettingChange::AdaptiveMargin(value) => SettingChange::AdaptiveMargin(value.clamp(5, 25)),
        SettingChange::BackgroundImage(path) => {
            check_image(&path)?;
            SettingChange::BackgroundImage(path)
        }
        SettingChange::GifEngine(engine) => SettingChange::GifEngine(allowed_engine(engine, EngineType::GIF)?),
        SettingChange::UrlEngine(engine) => SettingChange::UrlEngine(allowed_engine(engine, EngineType::URL)?),
        SettingChange::WebEngine(engine) => SettingChange::WebEngine(allowed_engine(engine, EngineType::WEB)?),
        SettingChange::VideoEngine(engine) => SettingChange::VideoEngine(allowed_engine(engine, EngineType::VIDEO)?),
        SettingChange::YouTubeEngine(engine) => {
            SettingChange::YouTubeEngine(allowed_engine(engine, EngineType::YOUTUBE)?)
        }
        SettingChange::ApplicationEngine(engine) => {
            SettingChange::ApplicationEngine(allowed_engine(engine, EngineType::APPLICATION)?)
        }
        SettingChange::CefArguments(list) => SettingChange::CefArguments(check_switches(list)?),
        SettingChange::WebArguments(list) => SettingChange::WebArguments(check_switches(list)?),
        SettingChange::ScreenDevice(device) => SettingChange::ScreenDevice(check_device(device)?),
        SettingChange::ProcessorUsage(value) => SettingChange::ProcessorUsage(value.min(MAX_USAGE)),
        SettingChange::GraphicUsage(value) => SettingChange::GraphicUsage(value.min(MAX_USAGE)),
        SettingChange::MemoryUsage(value) => SettingChange::MemoryUsage(value.min(MAX_USAGE)),
        SettingChange::BatteryUsage(value) => SettingChange::BatteryUsage(value.min(MAX_USAGE)),
        SettingChange::PingValue(value) => SettingChange::PingValue(value.min(MAX_PING)),
        SettingChange::UploadValue(value) => SettingChange::UploadValue(value.min(MAX_SIZE)),
        SettingChange::DownloadValue(value) => SettingChange::DownloadValue(value.min(MAX_SIZE)),
        SettingChange::UploadType(unit) => SettingChange::UploadType(check_unit(unit)?),
        SettingChange::DownloadType(unit) => SettingChange::DownloadType(check_unit(unit)?),
        SettingChange::PingType(host) => SettingChange::PingType(check_ping_host(host)?),
        SettingChange::GraphicAdapter(name) => SettingChange::GraphicAdapter(check_adapter(name)?),
        SettingChange::NetworkAdapter(name) => SettingChange::NetworkAdapter(check_adapter(name)?),
        SettingChange::WallpaperVolume(value) => SettingChange::WallpaperVolume(value.min(MAX_VOLUME)),
        SettingChange::VolumeSilentSensitivity(value) => {
            SettingChange::VolumeSilentSensitivity(value.clamp(MIN_SENSITIVITY, MAX_SENSITIVITY))
        }
        SettingChange::Culture(code) => SettingChange::Culture(check_culture(code)?),
        SettingChange::CyclingTime(value) => {
            SettingChange::CyclingTime(value.clamp(MIN_CYCLING_TIME, MAX_CYCLING_TIME))
        }
        SettingChange::CyclingExclude { folder, excluded } => {
            check_cycling_folder(&folder, excluded)?;
            SettingChange::CyclingExclude { folder, excluded }
        }
        SettingChange::DiscordDelay(value) => {
            SettingChange::DiscordDelay(value.clamp(MIN_DISCORD_DELAY, MAX_DISCORD_DELAY))
        }
        SettingChange::UpdateLimit { value, unit } => SettingChange::UpdateLimit {
            value: value.min(MAX_SIZE),
            unit: check_unit(unit)?,
        },
        other => other,
    })
}

/// The shortest and the longest refresh interval of the Discord presence in seconds (legacy `DiscordRefreshDelay`).
const MIN_DISCORD_DELAY: u32 = 60;
const MAX_DISCORD_DELAY: u32 = 3600;

/// The shortest and the longest interval of cycling in seconds (legacy `TransitionTime`).
const MIN_CYCLING_TIME: u32 = 10;
const MAX_CYCLING_TIME: u32 = 99_999;

/// What the Portal is told when an exclusion is not the folder name of a theme.
pub const CYCLING_FOLDER_INVALID: &str = "This is not the name of a theme folder.";

/// What the Portal is told when a theme to add to the cycle list is not in the library.
pub const CYCLING_FOLDER_UNKNOWN: &str = "This theme is not in the library.";

/// An exclusion names one theme folder: a plain name, never a path (T-05-135). Adding one needs a name of at most
/// [`MAX_PATH_TEXT`] bytes with no separator, no drive colon, no control character and not `.` or `..`; removing one only
/// needs a text of that length without a NUL, so an odd name that a legacy file holds can still be taken out of the list.
fn check_cycling_folder(folder: &str, excluded: bool) -> Result<(), String> {
    let plain = !folder.is_empty()
        && folder != "."
        && folder != ".."
        && !folder.contains(['/', '\\', ':'])
        && !folder.chars().any(char::is_control);
    if folder.len() > MAX_PATH_TEXT || folder.contains('\0') || (excluded && !plain) {
        return Err(CYCLING_FOLDER_INVALID.to_owned());
    }
    Ok(())
}

/// Whether the theme a [`SettingChange::CyclingExclude`] adds to the cycle list is a folder of the library in `location`
/// (other changes pass). The folder name was checked by [`validate`], so the join cannot leave the library.
pub fn check_in_library(location: &Path, change: &SettingChange) -> Result<(), String> {
    match change {
        SettingChange::CyclingExclude { folder, excluded: true } => {
            check_cycling_folder(folder, true)?;
            if location.join(folder).is_dir() {
                Ok(())
            } else {
                Err(CYCLING_FOLDER_UNKNOWN.to_owned())
            }
        }
        _ => Ok(()),
    }
}

/// Whether `change` would leave `settings` as they are (only the exclusion list is asked).
fn unchanged(settings: &Settings, change: &SettingChange) -> bool {
    let list = &settings.cycling.exclusion;
    match change {
        SettingChange::CyclingExclude { folder, excluded } => list.contains(folder) == *excluded,
        SettingChange::CyclingResetList => list.is_empty(),
        _ => false,
    }
}

/// What the Portal is told when a language code is none of the 25 languages.
pub const CULTURE_UNKNOWN: &str = "This language is not known.";

/// The language is unset (follow the OS) or one of the 25 codes, stored in capitals as the legacy file keeps it (T-05-03).
fn check_culture(code: Option<String>) -> Result<Option<String>, String> {
    match code {
        None => Ok(None),
        Some(code) => Language::from_code(&code)
            .map(|language| Some(language.code().to_owned()))
            .ok_or_else(|| CULTURE_UNKNOWN.to_owned()),
    }
}

/// The highest Engine Volume (legacy `WallpaperVolume`).
const MAX_VOLUME: u8 = 100;

/// The shortest and the longest scan period of the others-silent rule in seconds (legacy `VolumeSilentSensitivity`).
const MIN_SENSITIVITY: u8 = 1;
const MAX_SENSITIVITY: u8 = 10;

/// The highest load or charge threshold, in percent (legacy Backgroundog).
const MAX_USAGE: u8 = 100;

/// The highest ping threshold in milliseconds (legacy Backgroundog).
const MAX_PING: u16 = 1000;

/// The highest upload or download threshold in its unit (legacy Backgroundog).
const MAX_SIZE: u32 = 99_999_999;

/// What the Portal is told when a threshold unit is none of the legacy storage types.
pub const UNIT_UNKNOWN: &str = "This unit is not known.";

/// What the Portal is told when a ping host is none of the legacy hosts.
pub const PING_HOST_UNKNOWN: &str = "This ping host is not known.";

/// What the Portal is told when an adapter text is too long or holds a control character.
pub const ADAPTER_INVALID: &str = "The adapter name is not valid.";

/// A threshold unit is one of the ten legacy storage type names, written exactly.
fn check_unit(unit: String) -> Result<String, String> {
    if STORAGE_UNITS.contains(&unit.as_str()) {
        Ok(unit)
    } else {
        Err(UNIT_UNKNOWN.to_owned())
    }
}

/// The units the Download Bandwidth Limit takes from a Portal (05-UI-SPEC "Other page"): the legacy page enabled only Megabyte
/// and the larger ones, the Portal offers Kilobyte, Megabyte and Gigabyte.
const LIMIT_UNITS: [&str; 3] = ["Kilobyte", "Megabyte", "Gigabyte"];

/// A [`SettingChange::UpdateLimit`] names one of [`LIMIT_UNITS`], or the unit `stored` already: a larger unit a legacy file
/// holds is kept, and the value can change in it, until the user picks one of the three (other changes pass).
fn check_limit_unit(stored: &str, change: &SettingChange) -> Result<(), String> {
    match change {
        SettingChange::UpdateLimit { unit, .. } if !LIMIT_UNITS.contains(&unit.as_str()) && unit != stored => {
            Err(UNIT_UNKNOWN.to_owned())
        }
        _ => Ok(()),
    }
}

/// A ping host is one of the legacy hosts, written exactly: nothing a client sends reaches a query unchecked (T-04-127).
fn check_ping_host(host: String) -> Result<String, String> {
    if PING_HOSTS.contains(&host.as_str()) {
        Ok(host)
    } else {
        Err(PING_HOST_UNKNOWN.to_owned())
    }
}

/// An adapter is the default (empty) or a text of at most [`MAX_ADAPTER_TEXT`] characters without a control
/// character, so it can neither forge a log line nor garble a counter query.
fn check_adapter(name: String) -> Result<String, String> {
    if name.chars().count() > MAX_ADAPTER_TEXT || name.chars().any(char::is_control) {
        return Err(ADAPTER_INVALID.to_owned());
    }
    Ok(name)
}

/// What the Portal is told when a switch name is not letters, digits and dashes (UI-SPEC E4).
pub const SWITCH_NAME_INVALID: &str = "Use letters, digits and dashes only.";

/// What the Portal is told when a switch name occurs twice (UI-SPEC E4).
pub const SWITCH_NAME_REPEATED: &str = "This switch is already in the list.";

/// The switches Sucrose knows: the legacy defaults and the ones it adds itself. Any other valid name is stored all the
/// same and only logged (D-17, D-021).
fn is_known_switch(name: &str) -> bool {
    const SUCROSE_OWN: [&str; 5] = [
        "enable-gpu",
        "enable-gpu-vsync",
        "disable-gpu",
        "disable-gpu-vsync",
        "remote-allow-origins",
    ];
    SUCROSE_OWN.contains(&name) || args::legacy_defaults_cef().contains_key(name)
}

/// Checks a list of switches from the Portal and returns what is stored: names trimmed and without leading dashes,
/// values trimmed with an empty one meaning none. A name must be letters, digits and dashes, must not repeat, and the
/// list and its texts stay within the limits that keep the answer of `GetArguments` inside one frame. Unknown but valid
/// switches pass and are logged by name (D-17); a value is never logged.
fn check_switches(list: Vec<SwitchView>) -> Result<Vec<SwitchView>, String> {
    if list.len() > MAX_SWITCHES {
        return Err(format!("At most {MAX_SWITCHES} arguments can be saved."));
    }
    let mut checked = Vec::with_capacity(list.len());
    for switch in list {
        let name = switch.name.trim().trim_start_matches('-').to_owned();
        if name.len() > MAX_SWITCH_NAME || args::validate_name(&name).is_err() {
            return Err(SWITCH_NAME_INVALID.to_owned());
        }
        let value = switch
            .value
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        if value.as_ref().is_some_and(|value| value.len() > MAX_SWITCH_VALUE) {
            return Err("An argument value is too long.".to_owned());
        }
        checked.push(SwitchView { name, value });
    }
    let as_switches = to_switches(&checked);
    if !args::repeated_names(&as_switches).is_empty() {
        return Err(SWITCH_NAME_REPEATED.to_owned());
    }
    for switch in &checked {
        if !is_known_switch(&switch.name) {
            tracing::info!(name = %switch.name, "an unknown switch is stored");
        }
    }
    Ok(checked)
}

/// The switches of the engine crate for the views of the wire.
fn to_switches(views: &[SwitchView]) -> Vec<Switch> {
    views
        .iter()
        .map(|view| Switch {
            name: view.name.clone(),
            value: view.value.clone(),
        })
        .collect()
}

/// The wire views of switches, cut to what one frame holds (a stored list from a legacy file has no limit).
fn views(switches: Vec<Switch>) -> Vec<SwitchView> {
    switches
        .into_iter()
        .take(MAX_SWITCHES)
        .map(|switch| SwitchView {
            name: clip_to(&switch.name, MAX_SWITCH_NAME),
            value: switch.value.map(|value| clip_to(&value, MAX_SWITCH_VALUE)),
        })
        .collect()
}

/// `text` cut to at most `max` bytes at a character boundary.
fn clip_to(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

/// The answer to a `GetArguments` for `engine`: the user's switches as the engine reads them (an empty stored list
/// means the legacy defaults, as in the classic app), the ones Sucrose adds from `settings` (read-only in the editor)
/// and the legacy defaults for Reset. An engine without switches gets three empty lists.
pub fn arguments_answer(engine: EngineType, settings: &Settings, windows_build: u32, mac: bool) -> PortalEvent {
    let stored = &settings.engine;
    let (web_engine, user, defaults) = match engine {
        EngineType::CefSharpLive => {
            let defaults = args::from_cef_map(&args::legacy_defaults_cef());
            let user = if stored.cef_arguments.is_empty() {
                defaults.clone()
            } else {
                args::from_cef_map(&stored.cef_arguments)
            };
            (WebEngine::Cef, user, defaults)
        }
        EngineType::WebViewLive => {
            let defaults = args::from_web_list(&args::legacy_defaults_web());
            let user = if stored.web_arguments.is_empty() {
                defaults.clone()
            } else {
                args::from_web_list(&stored.web_arguments)
            };
            (WebEngine::WebView2, user, defaults)
        }
        _ => {
            return PortalEvent::Arguments {
                engine,
                user: Vec::new(),
                sucrose: Vec::new(),
                defaults: Vec::new(),
            };
        }
    };
    let sucrose = args::sucrose_switches(&SucroseInputs {
        hardware_acceleration: stored.hardware_acceleration,
        debugging_port: args::debugging_port(stored.developer_port, 0).ok().flatten(),
        windows_build,
        engine: web_engine,
        webview_smartscreen: stored.webview_smartscreen,
        mac,
    });
    PortalEvent::Arguments {
        engine,
        user: views(user),
        sucrose: views(sucrose),
        defaults: views(defaults),
    }
}

/// `engine` when the legacy list of the wallpaper type (`allowed`) holds it (D-11, T-04-31). An engine that is not
/// installed is allowed: it stays the setting and a fallback plays instead.
fn allowed_engine(engine: EngineType, allowed: &[EngineType]) -> Result<EngineType, String> {
    if allowed.contains(&engine) {
        Ok(engine)
    } else {
        Err("This engine cannot play this type of wallpaper.".to_owned())
    }
}

/// The device name of the monitor the next Use in Per display goes to: empty (the first monitor) or a text of at most
/// [`MAX_PATH_TEXT`] bytes without a NUL. A name that is no connected monitor is stored as it is: the placement falls
/// back to the first monitor (the legacy auto-choose, T-04-93).
fn check_device(device: String) -> Result<String, String> {
    if device.len() > MAX_PATH_TEXT || device.contains('\0') {
        return Err("The monitor name is not valid.".to_owned());
    }
    Ok(device)
}

/// A background image is no image (empty), or an absolute path of at most [`MAX_PATH_TEXT`] bytes that ends in one of
/// [`IMAGE_EXTENSIONS`]. Whether the file exists is the Portal's business when it draws it.
fn check_image(text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    if text.len() > MAX_PATH_TEXT {
        return Err("The image path is too long.".to_owned());
    }
    let path = Path::new(text);
    if !path.is_absolute() {
        return Err("The image path must be an absolute path.".to_owned());
    }
    let known = path.extension().and_then(OsStr::to_str).is_some_and(|extension| {
        IMAGE_EXTENSIONS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(extension))
    });
    if known {
        Ok(())
    } else {
        Err("The image must be a PNG, JPG, JPEG, TIFF, WEBP or GIF file.".to_owned())
    }
}

/// Sets the field `change` names.
fn write(settings: &mut Settings, change: &SettingChange) {
    match change {
        SettingChange::ThemeMode(value) => settings.portal.theme_mode = *value,
        SettingChange::Backdrop(value) => settings.portal.backdrop = *value,
        SettingChange::BackgroundImage(value) => settings.portal.background_image.clone_from(value),
        SettingChange::BackgroundStretch(value) => settings.portal.background_stretch = *value,
        SettingChange::BackgroundOpacity(value) => settings.portal.background_opacity = *value,
        SettingChange::LibraryPagination(value) => settings.portal.library_pagination = *value,
        SettingChange::AdaptiveLayout(value) => settings.portal.adaptive_layout = *value,
        SettingChange::AdaptiveMargin(value) => settings.portal.adaptive_margin = *value,
        SettingChange::LibraryPreview(value) => settings.portal.library_preview = *value,
        SettingChange::LibraryPreviewHide(value) => settings.portal.library_preview_hide = *value,
        SettingChange::LibrarySortMode(value) => settings.portal.library_sort_mode = *value,
        SettingChange::LibrarySortKind(value) => settings.portal.library_sort_kind = *value,
        SettingChange::DeleteCorrupt(value) => settings.library.delete_corrupt = *value,
        SettingChange::LibraryMove(value) => settings.library.move_library = *value,
        SettingChange::AppVisible(value) => settings.general.app_visible = *value,
        SettingChange::AppExit(value) => settings.general.app_exit = *value,
        SettingChange::HintTrayIcon(value) => settings.warehouse.hint_tray_icon = *value,
        SettingChange::GifEngine(value) => settings.engine.gif = *value,
        SettingChange::UrlEngine(value) => settings.engine.url = *value,
        SettingChange::WebEngine(value) => settings.engine.web = *value,
        SettingChange::VideoEngine(value) => settings.engine.video = *value,
        SettingChange::YouTubeEngine(value) => settings.engine.youtube = *value,
        SettingChange::ApplicationEngine(value) => settings.engine.application = *value,
        SettingChange::WallpaperLoop(value) => settings.engine.looping = *value,
        SettingChange::WallpaperShuffle(value) => settings.engine.wallpaper_shuffle = *value,
        SettingChange::HardwareAcceleration(value) => settings.engine.hardware_acceleration = *value,
        SettingChange::InputType(value) => settings.engine.input_type = *value,
        SettingChange::InputModuleType(value) => settings.engine.input_module_type = *value,
        SettingChange::InputDesktop(value) => settings.engine.input_desktop = *value,
        SettingChange::AllowInvalidCertificates(value) => settings.engine.allow_invalid_certificates = *value,
        SettingChange::WebViewSmartScreen(value) => settings.engine.webview_smartscreen = *value,
        SettingChange::ScreenDevice(value) => settings.engine.screen_device.clone_from(value),
        SettingChange::DisplayScreenType(value) => settings.engine.display_screen_type = *value,
        SettingChange::ScreenType(value) => settings.engine.screen = *value,
        SettingChange::StretchType(value) => settings.engine.stretch = *value,
        SettingChange::WallpaperVolume(value) => settings.engine.volume = *value,
        SettingChange::VolumeDesktop(value) => settings.engine.volume_desktop = *value,
        SettingChange::VolumeSilent(value) => settings.engine.volume_silent = *value,
        SettingChange::VolumeSilentSensitivity(value) => settings.engine.volume_silent_sensitivity = *value,
        SettingChange::Culture(value) => settings.general.culture.clone_from(value),
        SettingChange::StayAwake(value) => settings.engine.stay_awake = *value,
        SettingChange::WallpaperBackgroundImage(value) => settings.engine.background_image = *value,
        SettingChange::DisableSlideshow(value) => settings.engine.disable_slideshow = *value,
        SettingChange::DisableSlideshowLive(value) => settings.engine.disable_slideshow_live = *value,
        SettingChange::StoreDuration(value) => settings.portal.store_duration = *value,
        SettingChange::StoreStart(value) => settings.engine.store_start = *value,
        SettingChange::StoreAdult(value) => settings.portal.store_adult = *value,
        SettingChange::StorePreview(value) => settings.portal.store_preview = *value,
        SettingChange::StorePreviewHide(value) => settings.portal.store_preview_hide = *value,
        SettingChange::StorePagination(value) => settings.portal.store_pagination = *value,
        SettingChange::DeleteConfirm(value) => settings.library.delete_confirm = *value,
        SettingChange::LibraryStart(value) => settings.engine.library_start = *value,
        // Both switches and the answer in one write (D-42): the Portal never leaves one stored without the other.
        SettingChange::DataConsent { telemetry, exception } => {
            settings.general.telemetry_data = *telemetry;
            settings.general.exception_data = *exception;
            settings.general.consent_answered = true;
        }
        SettingChange::CyclingActive(value) => settings.cycling.active = *value,
        SettingChange::CyclingTime(value) => settings.cycling.transition_time = *value,
        SettingChange::CyclingMode(value) => settings.cycling.transition_type = *value,
        SettingChange::CyclingMonitors(value) => settings.cycling.monitor_type = *value,
        SettingChange::CyclingExclude { folder, excluded } => {
            let list = &mut settings.cycling.exclusion;
            if *excluded {
                if !list.contains(folder) {
                    list.push(folder.clone());
                }
            } else {
                list.retain(|name| name != folder);
            }
        }
        SettingChange::CyclingResetList => settings.cycling.exclusion.clear(),
        SettingChange::DiscordConnect(value) => settings.hook.discord_connect = *value,
        SettingChange::DiscordRefresh(value) => settings.hook.discord_refresh_connect = *value,
        SettingChange::DiscordDelay(value) => settings.hook.discord_refresh_delay = *value,
        SettingChange::UpdateChannel(value) => settings.update.channel_type = *value,
        SettingChange::UpdateExtension(value) => settings.update.extension_type = *value,
        SettingChange::UpdateLimit { value, unit } => {
            settings.update.limit_value = *value;
            settings.update.limit_type.clone_from(unit);
        }
        SettingChange::UpdateAuto(value) => settings.update.auto = *value,
        SettingChange::UpdateAutoType(value) => settings.update.auto_type = *value,
        SettingChange::CefArguments(list) => settings.engine.cef_arguments = args::to_cef_map(&to_switches(list)),
        SettingChange::WebArguments(list) => settings.engine.web_arguments = args::to_web_list(&to_switches(list)),
        SettingChange::DeveloperMode(value) => settings.engine.developer_mode = *value,
        SettingChange::DeveloperPort(value) => settings.engine.developer_port = *value,
        SettingChange::PerformanceCounter(value) => settings.backgroundog.performance_counter = *value,
        SettingChange::PausePerformanceType(value) => settings.backgroundog.pause = *value,
        SettingChange::FullScreenScope(value) => settings.backgroundog.full_screen_scope = *value,
        SettingChange::ProcessorUsage(value) => settings.backgroundog.processor_usage = *value,
        SettingChange::GraphicUsage(value) => settings.backgroundog.graphic_usage = *value,
        SettingChange::MemoryUsage(value) => settings.backgroundog.memory_usage = *value,
        SettingChange::BatteryUsage(value) => settings.backgroundog.battery_usage = *value,
        SettingChange::PingValue(value) => settings.backgroundog.ping_value = *value,
        SettingChange::PingType(value) => settings.backgroundog.ping_type.clone_from(value),
        SettingChange::UploadValue(value) => settings.backgroundog.upload_value = *value,
        SettingChange::UploadType(value) => settings.backgroundog.upload_type.clone_from(value),
        SettingChange::DownloadValue(value) => settings.backgroundog.download_value = *value,
        SettingChange::DownloadType(value) => settings.backgroundog.download_type.clone_from(value),
        SettingChange::GraphicAdapter(value) => settings.backgroundog.graphic_adapter.clone_from(value),
        SettingChange::NetworkAdapter(value) => settings.backgroundog.network_adapter.clone_from(value),
        SettingChange::PerformanceAction { condition, action } => {
            *action_of(&mut settings.backgroundog, *condition) = *action;
        }
    }
}

/// The `*Performance` key of `condition`.
fn action_of(section: &mut Backgroundog, condition: RuleCondition) -> &mut PerformanceType {
    match condition {
        RuleCondition::Lock => &mut section.lock_performance,
        RuleCondition::Focus => &mut section.focus_performance,
        RuleCondition::Sleep => &mut section.sleep_performance,
        RuleCondition::Memory => &mut section.memory_performance,
        RuleCondition::Remote => &mut section.remote_performance,
        RuleCondition::Battery => &mut section.battery_performance,
        RuleCondition::Console => &mut section.console_performance,
        RuleCondition::Graphic => &mut section.graphic_performance,
        RuleCondition::Network => &mut section.network_performance,
        RuleCondition::Session => &mut section.session_performance,
        RuleCondition::Virtual => &mut section.virtual_performance,
        RuleCondition::Processor => &mut section.processor_performance,
        RuleCondition::FullScreen => &mut section.fullscreen,
        RuleCondition::ScreenSaver => &mut section.screen_saver_performance,
        RuleCondition::BatterySaver => &mut section.battery_saver_performance,
    }
}

/// The change as the log shows it: the variant and its value, never a path (D-08). A variant that holds free text (a path, an
/// address, a hardware name, a command line switch) shows whether it is set, or how many entries it has, and never the text.
pub fn describe(change: &SettingChange) -> String {
    let set = |text: &str| if text.is_empty() { "none" } else { "set" };
    match change {
        SettingChange::BackgroundImage(path) => format!("BackgroundImage({})", set(path)),
        SettingChange::ScreenDevice(name) => format!("ScreenDevice({})", set(name)),
        SettingChange::GraphicAdapter(name) => format!("GraphicAdapter({})", set(name)),
        SettingChange::NetworkAdapter(name) => format!("NetworkAdapter({})", set(name)),
        SettingChange::CefArguments(list) => format!("CefArguments({} switches)", list.len()),
        SettingChange::WebArguments(list) => format!("WebArguments({} switches)", list.len()),
        other => format!("{other:?}"),
    }
}

fn view_of(settings: &Settings) -> PortalSettings {
    PortalSettings {
        app_visible: settings.general.app_visible,
        app_exit: settings.general.app_exit,
        run_startup: settings.general.run_startup,
        theme_mode: settings.portal.theme_mode,
        backdrop: settings.portal.backdrop,
        background_image: clip(&settings.portal.background_image),
        background_stretch: settings.portal.background_stretch,
        background_opacity: settings.portal.background_opacity,
        library_pagination: settings.portal.library_pagination,
        adaptive_layout: settings.portal.adaptive_layout,
        adaptive_margin: settings.portal.adaptive_margin,
        library_preview: settings.portal.library_preview,
        library_preview_hide: settings.portal.library_preview_hide,
        library_sort_mode: settings.portal.library_sort_mode,
        library_sort_kind: settings.portal.library_sort_kind,
        library_location: clip(&settings.library.location),
        library_move: settings.library.move_library,
        delete_corrupt: settings.library.delete_corrupt,
        hint_tray_icon: settings.warehouse.hint_tray_icon,
        gif_engine: settings.engine.gif,
        url_engine: settings.engine.url,
        web_engine: settings.engine.web,
        video_engine: settings.engine.video,
        youtube_engine: settings.engine.youtube,
        application_engine: settings.engine.application,
        wallpaper_loop: settings.engine.looping,
        wallpaper_shuffle: settings.engine.wallpaper_shuffle,
        hardware_acceleration: settings.engine.hardware_acceleration,
        input_type: settings.engine.input_type,
        input_module_type: settings.engine.input_module_type,
        input_desktop: settings.engine.input_desktop,
        allow_invalid_certificates: settings.engine.allow_invalid_certificates,
        developer_mode: settings.engine.developer_mode,
        developer_port: settings.engine.developer_port,
        webview_smartscreen: settings.engine.webview_smartscreen,
        screen_device: clip(&settings.engine.screen_device),
        display_screen_type: settings.engine.display_screen_type,
        screen_type: settings.engine.screen,
        stretch: settings.engine.stretch,
        performance: Box::new(performance_view(&settings.backgroundog)),
        sound: SoundView {
            volume: settings.engine.volume,
            desktop: settings.engine.volume_desktop,
            silent: settings.engine.volume_silent,
            sensitivity: settings.engine.volume_silent_sensitivity,
        },
        // One of the 25 codes or nothing: the file can hold any text, and any other text means "not set" to the Portal.
        culture: settings
            .general
            .culture
            .as_deref()
            .and_then(Language::from_code)
            .map(|language| language.code().to_owned()),
        stay_awake: settings.engine.stay_awake,
        wallpaper_background_image: settings.engine.background_image,
        disable_slideshow: settings.engine.disable_slideshow,
        disable_slideshow_live: settings.engine.disable_slideshow_live,
        user_agent: clip(&shown_user_agent(&settings.general.user_agent)),
        store_adult: settings.portal.store_adult,
        store_pagination: settings.portal.store_pagination,
        store_preview: settings.portal.store_preview,
        store_preview_hide: settings.portal.store_preview_hide,
        store_duration: settings.portal.store_duration,
        store_start: settings.engine.store_start,
        delete_confirm: settings.library.delete_confirm,
        library_start: settings.engine.library_start,
        telemetry_data: settings.general.telemetry_data,
        exception_data: settings.general.exception_data,
        consent_answered: settings.general.consent_answered,
        installation_id: settings.general.installation_id.clone(),
        cycling_active: settings.cycling.active,
        cycling_time: settings.cycling.transition_time,
        cycling_mode: settings.cycling.transition_type,
        cycling_monitors: settings.cycling.monitor_type,
        // A name the view cannot carry stays in the file; the Portal never needs it.
        cycling_exclusion: settings
            .cycling
            .exclusion
            .iter()
            .filter(|name| name.len() <= MAX_CYCLING_FOLDER)
            .take(MAX_CYCLING_EXCLUSION)
            .cloned()
            .collect(),
        discord_connect: settings.hook.discord_connect,
        discord_refresh: settings.hook.discord_refresh_connect,
        discord_delay: settings.hook.discord_refresh_delay,
        update_time: settings.update.time.clone(),
        update_channel: settings.update.channel_type,
        update_extension: settings.update.extension_type,
        update_limit_value: settings.update.limit_value,
        update_limit_type: clip(&settings.update.limit_type),
        update_auto: settings.update.auto,
        update_auto_type: settings.update.auto_type,
    }
}

/// The `User-Agent` of Sucrose's own HTTP requests (the shared client of 05-05: downloads now, the store, update and report
/// requests of later rounds) for the stored `General.UserAgent` `stored`: the stored value when it matches the pattern
/// the server checks, else the legacy default. The Internet Agent row shows this. Web wallpapers are given the stored
/// value as it is (`web_user_agent` in the service, the Web row of docs/FEATURES.md), so for a hand-edited value outside
/// the pattern the row and the web engines differ.
fn shown_user_agent(stored: &str) -> String {
    if sucrose_http::is_valid_user_agent(stored) {
        stored.to_owned()
    } else {
        sucrose_http::DEFAULT_USER_AGENT.to_owned()
    }
}

/// The performance keys as the Portal shows them: what each condition does in the legacy order and the thresholds.
fn performance_view(section: &Backgroundog) -> PerformanceView {
    let rules = RuleSet::from_settings(section);
    PerformanceView {
        counter: section.performance_counter,
        pause: section.pause,
        scope: section.full_screen_scope,
        actions: RuleCondition::ORDER
            .into_iter()
            .map(|condition| (condition, rules.action(condition)))
            .collect(),
        processor_usage: section.processor_usage,
        graphic_usage: section.graphic_usage,
        memory_usage: section.memory_usage,
        battery_usage: section.battery_usage,
        ping_value: section.ping_value,
        ping_type: clip(&section.ping_type),
        upload_value: section.upload_value,
        upload_type: clip(&section.upload_type),
        download_value: section.download_value,
        download_type: clip(&section.download_type),
        graphic_adapter: clip(&section.graphic_adapter),
        network_adapter: clip(&section.network_adapter),
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use sucrose_core::settings::{CycleMonitorType, FullScreenScope, PauseKind, TransitionCycleType};
    use sucrose_core::settings::{
        DisplayScreenType, EngineType, FullScreenAction, InputModuleType, InputType, RuleCondition, ScreenArea,
        Stretch, ThemeMode,
    };
    use sucrose_ipc::portal::{MAX_ADAPTER_TEXT, MAX_PATH_TEXT, PING_HOSTS, STORAGE_UNITS};

    use super::*;

    /// A settings folder of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-settings-host-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// An absolute path with `file_name` that exists on no machine, in the form of this OS.
    fn absolute(file_name: &str) -> String {
        std::env::temp_dir().join(file_name).to_string_lossy().into_owned()
    }

    #[test]
    fn describe_never_shows_free_text_of_a_change() {
        use sucrose_ipc::portal::SwitchView;
        let secret = "user:password@proxy.example";
        let switches = vec![
            SwitchView {
                name: "proxy-server".to_owned(),
                value: Some(secret.to_owned()),
            },
            SwitchView {
                name: "user-data-dir".to_owned(),
                value: Some("C:/Users/someone/profile".to_owned()),
            },
        ];
        let changes = [
            SettingChange::CefArguments(switches.clone()),
            SettingChange::WebArguments(switches),
            SettingChange::GraphicAdapter("Vendor Adapter 9000".to_owned()),
            SettingChange::NetworkAdapter("Vendor Ethernet 9000".to_owned()),
            SettingChange::ScreenDevice("\\\\.\\DISPLAY7".to_owned()),
            SettingChange::BackgroundImage(absolute("secret-picture.png")),
        ];
        for change in &changes {
            let text = describe(change);
            for hidden in [
                "proxy",
                "password",
                "someone",
                "Vendor",
                "9000",
                "DISPLAY7",
                "secret-picture",
            ] {
                assert!(!text.contains(hidden), "{text} shows {hidden}");
            }
        }
        assert_eq!(describe(&changes[0]), "CefArguments(2 switches)");
        assert_eq!(describe(&changes[1]), "WebArguments(2 switches)");
        assert_eq!(describe(&changes[2]), "GraphicAdapter(set)");
        assert_eq!(
            describe(&SettingChange::NetworkAdapter(String::new())),
            "NetworkAdapter(none)"
        );
        assert_eq!(describe(&SettingChange::WallpaperVolume(40)), "WallpaperVolume(40)");
    }

    #[test]
    fn the_view_shows_the_user_agent_sucrose_sends() {
        const CUSTOM: &str = "Sucrose/9.9.9 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit";
        let mut settings = Settings::default();
        assert_eq!(view_of(&settings).user_agent, sucrose_http::DEFAULT_USER_AGENT);
        settings.general.user_agent = CUSTOM.to_owned();
        assert_eq!(view_of(&settings).user_agent, CUSTOM);
        // A stored value the server's pattern refuses is never sent by Sucrose's own HTTP requests, so the row shows the
        // default instead (web wallpapers still get the stored value as it is).
        for invalid in ["", "Mozilla/5.0 sample agent", "Sucrose/2.4 (Wallpaper Engine) Other"] {
            settings.general.user_agent = invalid.to_owned();
            assert_eq!(
                view_of(&settings).user_agent,
                sucrose_http::DEFAULT_USER_AGENT,
                "{invalid:?}"
            );
        }
    }

    #[test]
    fn the_view_reports_the_store_preview_settings() {
        let mut settings = Settings::default();
        let shown = view_of(&settings);
        assert!(
            !shown.store_preview && !shown.store_preview_hide,
            "both are off by default"
        );
        settings.portal.store_preview = true;
        settings.portal.store_preview_hide = true;
        let shown = view_of(&settings);
        assert!(shown.store_preview && shown.store_preview_hide);
    }

    #[test]
    fn validate_clamps_numbers_to_the_legacy_ranges() {
        let cases = [
            (
                SettingChange::BackgroundOpacity(150),
                SettingChange::BackgroundOpacity(100),
            ),
            (
                SettingChange::BackgroundOpacity(40),
                SettingChange::BackgroundOpacity(40),
            ),
            (SettingChange::LibraryPagination(0), SettingChange::LibraryPagination(1)),
            (
                SettingChange::LibraryPagination(250),
                SettingChange::LibraryPagination(100),
            ),
            (SettingChange::AdaptiveLayout(101), SettingChange::AdaptiveLayout(100)),
            (SettingChange::AdaptiveMargin(2), SettingChange::AdaptiveMargin(5)),
            (SettingChange::AdaptiveMargin(30), SettingChange::AdaptiveMargin(25)),
            (SettingChange::AdaptiveMargin(12), SettingChange::AdaptiveMargin(12)),
            (SettingChange::StoreDuration(0), SettingChange::StoreDuration(1)),
            (SettingChange::StoreDuration(30), SettingChange::StoreDuration(24)),
            (SettingChange::StoreDuration(12), SettingChange::StoreDuration(12)),
            (SettingChange::StorePagination(0), SettingChange::StorePagination(1)),
            (SettingChange::StorePagination(250), SettingChange::StorePagination(100)),
            (SettingChange::StorePagination(45), SettingChange::StorePagination(45)),
        ];
        for (asked, stored) in cases {
            assert_eq!(validate(asked.clone()), Ok(stored), "{asked:?}");
        }
    }

    #[test]
    fn validate_passes_the_store_switches() {
        for change in [
            SettingChange::StoreStart(false),
            SettingChange::StoreAdult(false),
            SettingChange::StorePreview(true),
            SettingChange::StorePreviewHide(true),
        ] {
            assert_eq!(validate(change.clone()), Ok(change));
        }
    }

    #[test]
    fn the_consent_answer_stores_both_switches_and_the_answer_at_once() {
        let scratch = Scratch::new("consent-answer");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let shown = host.view();
        assert!(!shown.telemetry_data && !shown.exception_data && !shown.consent_answered);

        let change = SettingChange::DataConsent {
            telemetry: true,
            exception: false,
        };
        assert_eq!(host.apply(change.clone()), Ok(change));

        let shown = host.view();
        assert!(shown.telemetry_data && !shown.exception_data && shown.consent_answered);
        // The same answer again changes nothing and keeps one answer.
        let again = SettingChange::DataConsent {
            telemetry: true,
            exception: false,
        };
        assert_eq!(host.apply(again.clone()), Ok(again));
        assert_eq!(host.view(), shown);
        // What is on disk is the same: a second open reads it back.
        drop(host);
        let (reopened, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(reopened.view(), shown);
        assert!(crate::privacy::may_send_statistics(reopened.settings()));
        assert!(!crate::privacy::may_write_reports(reopened.settings()));
    }

    #[test]
    fn a_new_installation_id_replaces_the_old_one() {
        let scratch = Scratch::new("new-installation-id");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let outcome = crate::privacy::replace_installation_id(&mut host);
        let first = outcome.expect("the first ID is stored");
        assert_eq!(host.view().installation_id, first);

        let second = crate::privacy::replace_installation_id(&mut host).expect("a new ID is stored");

        assert_ne!(first, second, "the ID changes only through a new request");
        assert_eq!(host.view().installation_id, second);
        let (reopened, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(reopened.view().installation_id, second, "and it is saved");
    }

    #[test]
    fn the_store_changes_are_stored_under_their_legacy_keys_and_the_view_reports_them() {
        let scratch = Scratch::new("store-keys");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let shown = host.view();
        assert_eq!(
            (shown.store_duration, shown.store_start, shown.store_adult),
            (3, true, true)
        );
        assert_eq!(shown.store_pagination, 30);

        // A number comes back clamped, and that is what is stored and shown.
        assert_eq!(
            host.apply(SettingChange::StoreDuration(48)),
            Ok(SettingChange::StoreDuration(24))
        );
        assert_eq!(
            host.apply(SettingChange::StorePagination(0)),
            Ok(SettingChange::StorePagination(1))
        );
        for change in [
            SettingChange::StoreStart(false),
            SettingChange::StoreAdult(false),
            SettingChange::StorePreview(true),
            SettingChange::StorePreviewHide(true),
        ] {
            assert_eq!(host.apply(change.clone()), Ok(change));
        }
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Portal"]["StoreDuration"], 24);
        assert_eq!(json["Portal"]["StorePagination"], 1);
        assert_eq!(json["Portal"]["StoreAdult"], false);
        assert_eq!(json["Portal"]["StorePreview"], true);
        assert_eq!(json["Portal"]["StorePreviewHide"], true);
        assert_eq!(json["Engine"]["StoreStart"], false);

        let shown = host.view();
        assert_eq!((shown.store_duration, shown.store_pagination), (24, 1));
        assert!(!shown.store_start && !shown.store_adult && shown.store_preview && shown.store_preview_hide);
    }

    #[test]
    fn delete_confirm_and_library_start_are_stored_under_their_legacy_keys() {
        let scratch = Scratch::new("library-keys");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let shown = host.view();
        assert!(
            shown.delete_confirm && shown.library_start,
            "the legacy defaults are on"
        );
        for change in [SettingChange::DeleteConfirm(false), SettingChange::LibraryStart(false)] {
            assert_eq!(validate(change.clone()), Ok(change.clone()));
            assert_eq!(host.apply(change.clone()), Ok(change));
        }
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Library"]["DeleteConfirm"], false);
        assert_eq!(json["Engine"]["LibraryStart"], false);
        let shown = host.view();
        assert!(!shown.delete_confirm && !shown.library_start);

        // Turning them on again is stored too.
        for change in [SettingChange::DeleteConfirm(true), SettingChange::LibraryStart(true)] {
            assert_eq!(host.apply(change.clone()), Ok(change));
        }
        let shown = host.view();
        assert!(shown.delete_confirm && shown.library_start);
    }

    #[test]
    fn validate_accepts_the_engines_the_legacy_list_of_the_type_allows() {
        for change in [
            SettingChange::WebEngine(EngineType::CefSharpLive),
            SettingChange::WebEngine(EngineType::WebViewLive),
            SettingChange::UrlEngine(EngineType::CefSharpLive),
            SettingChange::YouTubeEngine(EngineType::WebViewLive),
            SettingChange::VideoEngine(EngineType::MpvPlayerLive),
            SettingChange::VideoEngine(EngineType::NebulaLive),
            SettingChange::GifEngine(EngineType::VexanaLive),
            SettingChange::ApplicationEngine(EngineType::AuroraLive),
        ] {
            assert_eq!(validate(change.clone()), Ok(change));
        }
    }

    #[test]
    fn validate_refuses_an_engine_outside_the_legacy_list_of_the_type() {
        for change in [
            SettingChange::WebEngine(EngineType::MpvPlayerLive),
            SettingChange::WebEngine(EngineType::AuroraLive),
            SettingChange::UrlEngine(EngineType::VlcPlayerLive),
            SettingChange::YouTubeEngine(EngineType::MpvPlayerLive),
            SettingChange::VideoEngine(EngineType::AuroraLive),
            SettingChange::GifEngine(EngineType::NebulaLive),
            SettingChange::ApplicationEngine(EngineType::CefSharpLive),
        ] {
            assert!(validate(change.clone()).is_err(), "{change:?}");
        }
    }

    #[test]
    fn an_accepted_engine_is_written_and_shown_and_a_refused_one_changes_nothing() {
        let scratch = Scratch::new("engine");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);

        let stored = host.apply(SettingChange::WebEngine(EngineType::WebViewLive));
        let refused = host.apply(SettingChange::VideoEngine(EngineType::AuroraLive));

        assert_eq!(stored, Ok(SettingChange::WebEngine(EngineType::WebViewLive)));
        assert!(refused.is_err());
        let view = host.view();
        assert_eq!(view.web_engine, EngineType::WebViewLive);
        assert_eq!(
            view.video_engine,
            EngineType::MpvPlayerLive,
            "the refused change left the default"
        );
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["Web"], "WebViewLive");
    }

    #[test]
    fn validate_accepts_every_change_of_the_wallpaper_group() {
        for change in [
            SettingChange::WallpaperLoop(false),
            SettingChange::WallpaperShuffle(false),
            SettingChange::HardwareAcceleration(false),
            SettingChange::InputType(InputType::Close),
            SettingChange::InputType(InputType::OnlyMouse),
            SettingChange::InputType(InputType::OnlyKeyboard),
            SettingChange::InputType(InputType::MouseKeyboard),
            SettingChange::InputModuleType(InputModuleType::RawInput),
            SettingChange::InputDesktop(true),
        ] {
            assert_eq!(validate(change.clone()), Ok(change));
        }
    }

    #[test]
    fn a_wallpaper_group_change_is_written_to_the_engine_section_and_shown() {
        let scratch = Scratch::new("wallpaper-group");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let defaults = host.view();
        assert!(defaults.wallpaper_loop && defaults.wallpaper_shuffle && defaults.hardware_acceleration);
        assert_eq!(
            defaults.input_type,
            sucrose_config::model::default_input_type(std::env::consts::OS)
        );
        assert!(!defaults.input_desktop);

        for change in [
            SettingChange::WallpaperLoop(false),
            SettingChange::WallpaperShuffle(false),
            SettingChange::HardwareAcceleration(false),
            SettingChange::InputType(InputType::OnlyKeyboard),
            SettingChange::InputModuleType(InputModuleType::RawInput),
            SettingChange::InputDesktop(true),
        ] {
            assert_eq!(host.apply(change.clone()), Ok(change));
        }

        let view = host.view();
        assert!(!view.wallpaper_loop && !view.wallpaper_shuffle && !view.hardware_acceleration);
        assert_eq!(view.input_type, InputType::OnlyKeyboard);
        assert_eq!(view.input_module_type, InputModuleType::RawInput);
        assert!(view.input_desktop);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["WallpaperLoop"], false);
        assert_eq!(json["Engine"]["WallpaperShuffle"], false);
        assert_eq!(json["Engine"]["HardwareAcceleration"], false);
        assert_eq!(json["Engine"]["InputType"], "OnlyKeyboard");
        assert_eq!(json["Engine"]["InputModuleType"], "RawInput");
        assert_eq!(json["Engine"]["InputDesktop"], true);
    }

    #[test]
    fn a_stay_awake_change_is_stored_under_its_legacy_key_and_shown() {
        let scratch = Scratch::new("stay-awake");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert!(!host.view().stay_awake, "Stay Awake is off until it is turned on");
        assert_eq!(
            validate(SettingChange::StayAwake(true)),
            Ok(SettingChange::StayAwake(true))
        );

        assert_eq!(
            host.apply(SettingChange::StayAwake(true)),
            Ok(SettingChange::StayAwake(true))
        );

        assert!(host.view().stay_awake);
        assert!(host.settings().engine.stay_awake);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["StayAwake"], true);
        assert_eq!(
            host.apply(SettingChange::StayAwake(false)),
            Ok(SettingChange::StayAwake(false))
        );
        assert!(!host.view().stay_awake);
    }

    #[test]
    fn the_background_image_and_slideshow_changes_are_stored_under_their_own_legacy_keys() {
        let scratch = Scratch::new("background-slideshow");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let shown = host.view();
        assert!(!shown.wallpaper_background_image && !shown.disable_slideshow && !shown.disable_slideshow_live);
        let keys = [
            (SettingChange::WallpaperBackgroundImage(true), "BackgroundImage"),
            (SettingChange::DisableSlideshow(true), "DisableSlideshow"),
            (SettingChange::DisableSlideshowLive(true), "DisableSlideshowLive"),
        ];
        for (index, (change, key)) in keys.iter().enumerate() {
            assert_eq!(validate(change.clone()), Ok(change.clone()));
            assert_eq!(host.apply(change.clone()), Ok(change.clone()));
            let file =
                fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
            let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
            assert_eq!(json["Engine"][*key], true, "{key}");
            // A change writes its own key only: the keys after it in the list are still off.
            for (_, other) in &keys[index + 1..] {
                assert_ne!(json["Engine"][*other], true, "{key} must not write {other}");
            }
        }
        let shown = host.view();
        assert!(shown.wallpaper_background_image && shown.disable_slideshow && shown.disable_slideshow_live);
        // The Portal window's own background image is another key and stays untouched.
        assert!(host.settings().portal.background_image.is_empty());
        assert_eq!(
            host.apply(SettingChange::DisableSlideshow(false)),
            Ok(SettingChange::DisableSlideshow(false))
        );
        let shown = host.view();
        assert!(shown.wallpaper_background_image && !shown.disable_slideshow && shown.disable_slideshow_live);
    }

    #[test]
    fn a_performance_change_is_stored_under_its_legacy_key_and_the_other_keys_are_kept() {
        let scratch = Scratch::new("performance-keys");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert!(host.settings().backgroundog.performance_counter);

        for change in [
            SettingChange::PerformanceCounter(false),
            SettingChange::PerformanceAction {
                condition: RuleCondition::Memory,
                action: FullScreenAction::Pause,
            },
            SettingChange::PerformanceAction {
                condition: RuleCondition::Lock,
                action: FullScreenAction::Resume,
            },
            SettingChange::PerformanceAction {
                condition: RuleCondition::FullScreen,
                action: FullScreenAction::Close,
            },
        ] {
            assert_eq!(host.apply(change.clone()), Ok(change));
        }

        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Backgroundog"]["PerformanceCounter"], false);
        assert_eq!(json["Backgroundog"]["MemoryPerformance"], "Pause");
        assert_eq!(json["Backgroundog"]["LockPerformance"], "Resume");
        assert_eq!(json["Backgroundog"]["FullScreenPerformance"], "Close");
        assert_eq!(
            json["Backgroundog"]["SleepPerformance"], "Close",
            "an untouched rule keeps its value"
        );
    }

    #[test]
    fn validate_clamps_the_volume_and_the_scan_period_to_the_legacy_ranges() {
        for (asked, stored) in [
            (SettingChange::WallpaperVolume(130), SettingChange::WallpaperVolume(100)),
            (SettingChange::WallpaperVolume(100), SettingChange::WallpaperVolume(100)),
            (SettingChange::WallpaperVolume(0), SettingChange::WallpaperVolume(0)),
            (
                SettingChange::VolumeSilentSensitivity(0),
                SettingChange::VolumeSilentSensitivity(1),
            ),
            (
                SettingChange::VolumeSilentSensitivity(11),
                SettingChange::VolumeSilentSensitivity(10),
            ),
            (
                SettingChange::VolumeSilentSensitivity(5),
                SettingChange::VolumeSilentSensitivity(5),
            ),
            (SettingChange::VolumeDesktop(true), SettingChange::VolumeDesktop(true)),
            (SettingChange::VolumeSilent(true), SettingChange::VolumeSilent(true)),
        ] {
            assert_eq!(validate(asked.clone()), Ok(stored), "{asked:?}");
        }
    }

    #[test]
    fn a_sound_change_is_stored_under_its_legacy_key_and_shown() {
        let scratch = Scratch::new("sound-keys");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let defaults = host.view().sound;
        assert_eq!(
            (defaults.volume, defaults.desktop, defaults.silent, defaults.sensitivity),
            (100, false, false, 5),
            "the legacy defaults"
        );

        assert_eq!(
            host.apply(SettingChange::WallpaperVolume(130)),
            Ok(SettingChange::WallpaperVolume(100))
        );
        assert_eq!(
            host.apply(SettingChange::WallpaperVolume(35)),
            Ok(SettingChange::WallpaperVolume(35))
        );
        assert_eq!(
            host.apply(SettingChange::VolumeDesktop(true)),
            Ok(SettingChange::VolumeDesktop(true))
        );
        assert_eq!(
            host.apply(SettingChange::VolumeSilent(true)),
            Ok(SettingChange::VolumeSilent(true))
        );
        assert_eq!(
            host.apply(SettingChange::VolumeSilentSensitivity(0)),
            Ok(SettingChange::VolumeSilentSensitivity(1))
        );

        let sound = host.view().sound;
        assert_eq!(
            (sound.volume, sound.desktop, sound.silent, sound.sensitivity),
            (35, true, true, 1)
        );
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["WallpaperVolume"], 35);
        assert_eq!(json["Engine"]["VolumeDesktop"], true);
        assert_eq!(json["Engine"]["VolumeSilent"], true);
        assert_eq!(json["Engine"]["VolumeSilentSensitivity"], 1);
    }

    #[test]
    fn validate_clamps_the_performance_numbers_to_the_legacy_ranges() {
        for (change, expected) in [
            (SettingChange::ProcessorUsage(250), SettingChange::ProcessorUsage(100)),
            (SettingChange::GraphicUsage(101), SettingChange::GraphicUsage(100)),
            (SettingChange::MemoryUsage(250), SettingChange::MemoryUsage(100)),
            (SettingChange::BatteryUsage(255), SettingChange::BatteryUsage(100)),
            (SettingChange::MemoryUsage(0), SettingChange::MemoryUsage(0)),
            (SettingChange::PingValue(5000), SettingChange::PingValue(1000)),
            (SettingChange::PingValue(1000), SettingChange::PingValue(1000)),
            (
                SettingChange::UploadValue(200_000_000),
                SettingChange::UploadValue(99_999_999),
            ),
            (
                SettingChange::DownloadValue(u32::MAX),
                SettingChange::DownloadValue(99_999_999),
            ),
            (SettingChange::DownloadValue(10), SettingChange::DownloadValue(10)),
        ] {
            assert_eq!(validate(change.clone()), Ok(expected), "{change:?}");
        }
    }

    #[test]
    fn validate_accepts_every_unit_and_ping_host_and_a_clean_adapter_text() {
        for unit in STORAGE_UNITS {
            assert!(validate(SettingChange::UploadType(unit.to_owned())).is_ok(), "{unit}");
            assert!(validate(SettingChange::DownloadType(unit.to_owned())).is_ok(), "{unit}");
        }
        for host in PING_HOSTS {
            assert!(validate(SettingChange::PingType(host.to_owned())).is_ok(), "{host}");
        }
        for adapter in [
            String::new(),
            "Intel(R) Ethernet Connection I219-V".to_owned(),
            "é".repeat(MAX_ADAPTER_TEXT),
        ] {
            assert!(validate(SettingChange::NetworkAdapter(adapter.clone())).is_ok());
            assert!(validate(SettingChange::GraphicAdapter(adapter)).is_ok());
        }
    }

    #[test]
    fn validate_refuses_an_unknown_unit_an_unknown_ping_host_and_an_adapter_text_that_is_not_plain() {
        for change in [
            SettingChange::UploadType("Furlong".to_owned()),
            SettingChange::UploadType(String::new()),
            SettingChange::UploadType("megabyte".to_owned()),
            SettingChange::DownloadType("Furlong".to_owned()),
            SettingChange::PingType("Example".to_owned()),
            SettingChange::PingType(String::new()),
            SettingChange::NetworkAdapter("a\nb".to_owned()),
            SettingChange::NetworkAdapter("a\u{1b}[31m".to_owned()),
            SettingChange::GraphicAdapter("tab\there".to_owned()),
            SettingChange::GraphicAdapter("x".repeat(MAX_ADAPTER_TEXT + 1)),
        ] {
            assert!(validate(change.clone()).is_err(), "{change:?}");
        }
    }

    #[test]
    fn a_refused_performance_value_changes_nothing_in_the_file_or_the_view() {
        let scratch = Scratch::new("performance-refused");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        host.apply(SettingChange::UploadType("Megabyte".to_owned()))
            .expect("a known unit");
        let before = host.view();

        for change in [
            SettingChange::UploadType("Furlong".to_owned()),
            SettingChange::PingType("Example".to_owned()),
            SettingChange::NetworkAdapter("a\nb".to_owned()),
        ] {
            assert!(host.apply(change).is_err());
        }

        assert_eq!(host.view(), before);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Backgroundog"]["UploadType"], "Megabyte");
        assert_eq!(json["Backgroundog"]["PingType"], "Bing");
        assert_eq!(json["Backgroundog"]["NetworkAdapter"], "");
    }

    #[test]
    fn the_performance_keys_are_stored_clamped_under_their_legacy_names_and_shown() {
        let scratch = Scratch::new("performance-keys-all");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);

        for change in [
            SettingChange::PausePerformanceType(PauseKind::Heavy),
            SettingChange::FullScreenScope(FullScreenScope::AffectedMonitor),
            SettingChange::ProcessorUsage(65),
            SettingChange::GraphicUsage(66),
            SettingChange::MemoryUsage(250),
            SettingChange::BatteryUsage(30),
            SettingChange::PingValue(5000),
            SettingChange::PingType("Cloudflare".to_owned()),
            SettingChange::UploadValue(200_000_000),
            SettingChange::UploadType("Gigabyte".to_owned()),
            SettingChange::DownloadValue(7),
            SettingChange::DownloadType("Kilobyte".to_owned()),
            SettingChange::GraphicAdapter("GPU 0".to_owned()),
            SettingChange::NetworkAdapter("Wi-Fi".to_owned()),
        ] {
            assert!(host.apply(change.clone()).is_ok(), "{change:?}");
        }

        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        let section = &json["Backgroundog"];
        assert_eq!(section["PausePerformanceType"], "Heavy");
        assert_eq!(section["FullScreenScope"], "AffectedMonitor");
        assert_eq!(section["ProcessorUsage"], 65);
        assert_eq!(section["GraphicUsage"], 66);
        assert_eq!(section["MemoryUsage"], 100);
        assert_eq!(section["BatteryUsage"], 30);
        assert_eq!(section["PingValue"], 1000);
        assert_eq!(section["PingType"], "Cloudflare");
        assert_eq!(section["UploadValue"], 99_999_999);
        assert_eq!(section["UploadType"], "Gigabyte");
        assert_eq!(section["DownloadValue"], 7);
        assert_eq!(section["DownloadType"], "Kilobyte");
        assert_eq!(section["GraphicAdapter"], "GPU 0");
        assert_eq!(section["NetworkAdapter"], "Wi-Fi");
        let view = host.view().performance;
        assert_eq!(view.pause, PauseKind::Heavy);
        assert_eq!(view.scope, FullScreenScope::AffectedMonitor);
        assert_eq!(
            (
                view.processor_usage,
                view.graphic_usage,
                view.memory_usage,
                view.battery_usage
            ),
            (65, 66, 100, 30)
        );
        assert_eq!((view.ping_value, view.ping_type.as_str()), (1000, "Cloudflare"));
        assert_eq!((view.upload_value, view.upload_type.as_str()), (99_999_999, "Gigabyte"));
        assert_eq!((view.download_value, view.download_type.as_str()), (7, "Kilobyte"));
        assert_eq!(
            (view.graphic_adapter.as_str(), view.network_adapter.as_str()),
            ("GPU 0", "Wi-Fi")
        );
    }

    #[test]
    fn the_view_lists_every_condition_action_in_the_legacy_order_with_the_counter() {
        let mut settings = Settings::default();
        settings.backgroundog.performance_counter = false;
        settings.backgroundog.memory_performance = FullScreenAction::Pause;
        settings.backgroundog.fullscreen = FullScreenAction::Close;

        let view = SettingsHost::unsaved(settings).view().performance;

        assert!(!view.counter);
        assert_eq!(
            view.actions.iter().map(|(condition, _)| *condition).collect::<Vec<_>>(),
            RuleCondition::ORDER
        );
        assert!(view.actions.contains(&(RuleCondition::Memory, FullScreenAction::Pause)));
        assert!(
            view.actions
                .contains(&(RuleCondition::FullScreen, FullScreenAction::Close))
        );
        assert!(view.actions.contains(&(RuleCondition::Lock, FullScreenAction::Close)));
        assert!(view.actions.contains(&(RuleCondition::Focus, FullScreenAction::Resume)));
        assert_eq!(view.ping_type, "Bing");
    }

    #[test]
    fn every_condition_has_its_own_action_key() {
        let mut settings = Settings::default();
        for (index, condition) in RuleCondition::ORDER.into_iter().enumerate() {
            let action = [
                FullScreenAction::Close,
                FullScreenAction::Pause,
                FullScreenAction::Resume,
            ][index % 3];
            write(&mut settings, &SettingChange::PerformanceAction { condition, action });
        }
        let rules = crate::governor::RuleSet::from_settings(&settings.backgroundog);
        for (index, condition) in RuleCondition::ORDER.into_iter().enumerate() {
            let expected = [
                FullScreenAction::Close,
                FullScreenAction::Pause,
                FullScreenAction::Resume,
            ][index % 3];
            assert_eq!(rules.action(condition), expected, "{condition:?}");
        }
    }

    #[test]
    fn a_host_that_cannot_save_refuses_a_wallpaper_group_change_and_keeps_the_value() {
        let mut host = SettingsHost::unsaved(Settings::default());
        let before = host.view();

        let answer = host.apply(SettingChange::WallpaperLoop(false));

        assert_eq!(answer, Err(NOT_SAVED.to_owned()));
        assert_eq!(host.view(), before);
    }

    #[test]
    fn validate_accepts_no_image_and_an_absolute_image_path_in_any_case() {
        for path in [
            "".to_owned(),
            absolute("wall.PNG"),
            absolute("wall.jpeg"),
            absolute("a.WebP"),
        ] {
            let change = SettingChange::BackgroundImage(path);
            assert_eq!(validate(change.clone()), Ok(change));
        }
    }

    #[test]
    fn validate_refuses_a_relative_path_an_unknown_extension_and_a_long_text() {
        let long = format!("{}.png", absolute(&"a".repeat(MAX_PATH_TEXT)));
        for path in [
            "wall.png".to_owned(),
            "..\\wall.png".to_owned(),
            absolute("wall.bmp"),
            absolute("wall"),
            long,
        ] {
            let change = SettingChange::BackgroundImage(path.clone());
            assert!(validate(change).is_err(), "{path}");
        }
    }

    #[test]
    fn the_same_change_twice_leaves_the_same_file_bytes() {
        let scratch = Scratch::new("twice");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let file = scratch.0.join("Sucrose.json");

        let first = host.apply(SettingChange::LibraryPagination(33));
        let after_first = fs::read(&file).expect("the settings file exists");
        let second = host.apply(SettingChange::LibraryPagination(33));
        let after_second = fs::read(&file).expect("the settings file exists");

        assert_eq!(first, Ok(SettingChange::LibraryPagination(33)));
        assert_eq!(second, first);
        assert_eq!(after_first, after_second);
    }

    #[test]
    fn apply_returns_the_clamped_value_and_that_is_what_the_view_shows() {
        let scratch = Scratch::new("clamped");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);

        let stored = host.apply(SettingChange::LibraryPagination(250));

        assert_eq!(stored, Ok(SettingChange::LibraryPagination(100)));
        assert_eq!(host.view().library_pagination, 100);
    }

    #[test]
    fn a_refused_value_changes_nothing() {
        let scratch = Scratch::new("refused");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let before = host.view();

        let answer = host.apply(SettingChange::BackgroundImage("relative.png".to_owned()));

        assert!(answer.is_err());
        assert_eq!(host.view(), before);
    }

    #[test]
    fn a_host_that_cannot_save_answers_with_the_not_saved_text_and_keeps_the_value() {
        let mut host = SettingsHost::unsaved(Settings::default());
        let before = host.view();

        let answer = host.apply(SettingChange::LibraryPagination(7));

        assert_eq!(answer, Err(NOT_SAVED.to_owned()));
        assert_eq!(host.view(), before);
    }

    #[test]
    fn a_host_whose_settings_file_cannot_be_read_saves_nothing() {
        let scratch = Scratch::new("unreadable");
        // A directory where the settings file belongs: it exists and cannot be read as a file, on every OS.
        fs::create_dir_all(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).unwrap();

        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let before = host.view();
        let answer = host.apply(SettingChange::LibraryPagination(7));

        assert!(!host.persists());
        assert_eq!(answer, Err(NOT_SAVED.to_owned()));
        assert_eq!(host.view(), before);
        let names: Vec<String> = fs::read_dir(&scratch.0)
            .unwrap()
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        assert_eq!(
            names,
            [sucrose_config::store::SETTINGS_FILE],
            "the host wrote and migrated nothing"
        );
        assert!(scratch.0.join(sucrose_config::store::SETTINGS_FILE).is_dir());
    }

    #[test]
    fn the_view_carries_the_values_the_portal_shows() {
        let mut settings = Settings::default();
        settings.portal.library_pagination = 17;
        settings.portal.theme_mode = ThemeMode::Dark;
        settings.general.app_visible = false;
        settings.library.location = "D:\\Themes".to_owned();

        let view = SettingsHost::unsaved(settings).view();

        assert_eq!(view.library_pagination, 17);
        assert_eq!(view.theme_mode, ThemeMode::Dark);
        assert!(!view.app_visible);
        assert_eq!(view.library_location, "D:\\Themes");
    }

    #[test]
    fn long_paths_are_cut_at_a_character() {
        let mut settings = Settings::default();
        settings.portal.background_image = "\u{20ac}".repeat(MAX_PATH_TEXT);

        let view = SettingsHost::unsaved(settings).view();

        assert!(view.background_image.len() <= MAX_PATH_TEXT);
        assert!(view.background_image.chars().all(|c| c == '\u{20ac}'));
    }

    #[test]
    fn the_view_carries_the_update_time() {
        let scratch = Scratch::new("update-time");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(host.view().update_time, "0001-01-01T00:00:00", "no check was made yet");

        host.update(|settings| settings.update.time = "2026-12-15T03:11:09".to_owned())
            .expect("stored");

        assert_eq!(host.view().update_time, "2026-12-15T03:11:09");
        // The view of a second open of the same folder reads what was saved.
        let (again, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(again.view().update_time, "2026-12-15T03:11:09");
    }

    #[test]
    fn the_view_carries_the_language_as_one_of_the_25_codes_or_not_at_all() {
        // The file can hold any text (edited by hand, damaged); the Welcome must stay far below the frame limit.
        let shown = |stored: &str| {
            let mut settings = Settings::default();
            settings.general.culture = Some(stored.to_owned());
            SettingsHost::unsaved(settings).view().culture
        };

        assert_eq!(shown("DE"), Some("DE".to_owned()));
        assert_eq!(shown(" tr "), Some("TR".to_owned()), "the code in capitals");
        assert_eq!(shown("FA"), None, "not one of the 25: unset for the Portal");
        assert_eq!(shown(&"x".repeat(100_000)), None, "no text of any length");
    }

    fn switch(name: &str, value: Option<&str>) -> SwitchView {
        SwitchView {
            name: name.to_owned(),
            value: value.map(str::to_owned),
        }
    }

    #[test]
    fn the_certificate_switch_is_written_to_the_engine_section_and_shown() {
        let scratch = Scratch::new("certificates");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert!(!host.view().allow_invalid_certificates, "off by default (D-12)");

        let stored = host.apply(SettingChange::AllowInvalidCertificates(true));

        assert_eq!(stored, Ok(SettingChange::AllowInvalidCertificates(true)));
        assert!(host.view().allow_invalid_certificates);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["AllowInvalidCertificates"], true);
    }

    #[test]
    fn discord_changes_clamp_the_interval_and_are_stored_under_the_legacy_hook_keys() {
        let scratch = Scratch::new("discord");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let shown = host.view();
        assert!(shown.discord_connect && shown.discord_refresh && shown.discord_delay == 60);

        for (sent, stored) in [(0, 60), (59, 60), (600, 600), (3600, 3600), (100_000, 3600)] {
            assert_eq!(
                host.apply(SettingChange::DiscordDelay(sent)),
                Ok(SettingChange::DiscordDelay(stored))
            );
            assert_eq!(host.view().discord_delay, stored);
        }
        host.apply(SettingChange::DiscordConnect(false)).expect("stored");
        host.apply(SettingChange::DiscordRefresh(false)).expect("stored");
        let shown = host.view();
        assert!(!shown.discord_connect && !shown.discord_refresh);
        let file = scratch.0.join(sucrose_config::store::SETTINGS_FILE);
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&file).expect("the file exists")).expect("JSON");
        assert_eq!(json["Hook"]["DiscordConnect"], false);
        assert_eq!(json["Hook"]["DiscordRefreshConnect"], false);
        assert_eq!(json["Hook"]["DiscordRefreshDelay"], 3600);
    }

    /// The `Update` section of the settings file `host` wrote.
    fn update_section(scratch: &Scratch) -> serde_json::Value {
        let file = scratch.0.join(sucrose_config::store::SETTINGS_FILE);
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&file).expect("the file exists")).expect("JSON");
        json["Update"].clone()
    }

    #[test]
    fn update_changes_are_stored_under_the_legacy_update_keys() {
        use sucrose_core::settings::{UpdateAutoType, UpdateChannelType, UpdateExtensionType};

        let scratch = Scratch::new("update-keys");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let shown = host.view();
        assert_eq!(shown.update_channel, UpdateChannelType::Release);
        assert_eq!(shown.update_extension, UpdateExtensionType::Executable);
        assert_eq!(
            (shown.update_limit_value, shown.update_limit_type.as_str()),
            (500, "Megabyte")
        );
        assert!(shown.update_auto);
        assert_eq!(shown.update_auto_type, UpdateAutoType::SemiSilent);

        let changes = [
            SettingChange::UpdateChannel(UpdateChannelType::PreRelease),
            SettingChange::UpdateExtension(UpdateExtensionType::Compressed),
            SettingChange::UpdateLimit {
                value: 250,
                unit: "Kilobyte".to_owned(),
            },
            SettingChange::UpdateAuto(false),
            SettingChange::UpdateAutoType(UpdateAutoType::UpdateSilent),
        ];
        for change in changes {
            assert_eq!(host.apply(change.clone()), Ok(change));
        }
        let shown = host.view();
        assert_eq!(shown.update_channel, UpdateChannelType::PreRelease);
        assert_eq!(shown.update_extension, UpdateExtensionType::Compressed);
        assert_eq!(
            (shown.update_limit_value, shown.update_limit_type.as_str()),
            (250, "Kilobyte")
        );
        assert!(!shown.update_auto);
        assert_eq!(shown.update_auto_type, UpdateAutoType::UpdateSilent);
        let section = update_section(&scratch);
        assert_eq!(section["ChannelType"], "PreRelease");
        assert_eq!(section["ExtensionType"], "Compressed");
        assert_eq!(section["LimitValue"], 250);
        assert_eq!(section["LimitType"], "Kilobyte");
        assert_eq!(section["Auto"], false);
        assert_eq!(section["AutoType"], "UpdateSilent");
        // Update Module and Update Server are not touched (D-13, D-020).
        assert!(section.get("ModuleType").is_some() && section.get("ServerType").is_some());
    }

    #[test]
    fn the_limit_value_is_clamped_and_the_unit_is_one_of_three() {
        let scratch = Scratch::new("update-limit");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let limit = |value: u32, unit: &str| SettingChange::UpdateLimit {
            value,
            unit: unit.to_owned(),
        };

        // 0 is no limit and stays 0; the top of the range is stored unchanged; one past it is clamped back.
        for (sent, stored) in [
            (0, 0),
            (99_999_999, 99_999_999),
            (100_000_000, 99_999_999),
            (u32::MAX, 99_999_999),
        ] {
            assert_eq!(
                host.apply(limit(sent, "Megabyte")),
                Ok(limit(stored, "Megabyte")),
                "{sent}"
            );
            assert_eq!(host.view().update_limit_value, stored, "{sent}");
        }
        assert_eq!(update_section(&scratch)["LimitValue"], 99_999_999);

        // Kilobyte, Megabyte and Gigabyte are accepted.
        for unit in ["Kilobyte", "Megabyte", "Gigabyte"] {
            assert_eq!(host.apply(limit(7, unit)), Ok(limit(7, unit)));
            assert_eq!(host.view().update_limit_type, unit);
        }
        // Any other unit from a Portal is refused, the stored one stays and nothing is written: the legacy ones the Portal
        // does not offer, one that is no storage type at all, and one with the wrong case.
        let before = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the file exists");
        for unit in ["Bit", "Byte", "Terabyte", "Yottabyte", "Furlong", "", "megabyte"] {
            assert!(host.apply(limit(1, unit)).is_err(), "{unit:?}");
            assert_eq!(host.view().update_limit_type, "Gigabyte", "{unit:?}");
            assert_eq!(host.view().update_limit_value, 7, "{unit:?}");
        }
        let after = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the file exists");
        assert_eq!(before, after, "a refused unit writes nothing");
    }

    #[test]
    fn a_migrated_terabyte_unit_is_kept_until_changed() {
        use sucrose_core::settings::UpdateChannelType;

        let scratch = Scratch::new("update-terabyte");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        host.update(|settings| {
            settings.update.limit_type = "Terabyte".to_owned();
            settings.update.limit_value = 3;
        })
        .expect("stored");
        let limit = |value: u32, unit: &str| SettingChange::UpdateLimit {
            value,
            unit: unit.to_owned(),
        };
        assert_eq!(
            (host.view().update_limit_value, host.view().update_limit_type),
            (3, "Terabyte".to_owned()),
            "the Portal is told what is stored"
        );

        // Other update changes leave the unit alone, and the value can change in the unit that is stored.
        host.apply(SettingChange::UpdateChannel(UpdateChannelType::PreRelease))
            .expect("stored");
        host.apply(SettingChange::UpdateAuto(false)).expect("stored");
        assert_eq!(host.view().update_limit_type, "Terabyte");
        assert_eq!(host.apply(limit(9, "Terabyte")), Ok(limit(9, "Terabyte")));
        assert_eq!(update_section(&scratch)["LimitType"], "Terabyte");

        // Another unit the Portal does not offer is still refused, and picking one of the three replaces it for good.
        assert!(host.apply(limit(9, "Petabyte")).is_err());
        assert_eq!(host.view().update_limit_type, "Terabyte");
        assert_eq!(host.apply(limit(9, "Gigabyte")), Ok(limit(9, "Gigabyte")));
        assert!(
            host.apply(limit(9, "Terabyte")).is_err(),
            "the old unit is not stored any more"
        );
        assert_eq!(update_section(&scratch)["LimitType"], "Gigabyte");
    }

    #[test]
    fn cycling_changes_clamp_the_interval_and_edit_the_exclusion_list() {
        let scratch = Scratch::new("cycling");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let shown = host.view();
        assert!(!shown.cycling_active && shown.cycling_time == 1800 && shown.cycling_exclusion.is_empty());

        // The interval is clamped to 10..=99999 and every setting is stored under its legacy key.
        for (sent, stored) in [(0, 10), (9, 10), (600, 600), (100_000, 99_999)] {
            assert_eq!(
                host.apply(SettingChange::CyclingTime(sent)),
                Ok(SettingChange::CyclingTime(stored))
            );
            assert_eq!(host.view().cycling_time, stored);
        }
        host.apply(SettingChange::CyclingActive(true)).expect("stored");
        host.apply(SettingChange::CyclingMode(TransitionCycleType::Sequential))
            .expect("stored");
        host.apply(SettingChange::CyclingMonitors(CycleMonitorType::Same))
            .expect("stored");
        let shown = host.view();
        assert!(shown.cycling_active);
        assert_eq!(shown.cycling_mode, TransitionCycleType::Sequential);
        assert_eq!(shown.cycling_monitors, CycleMonitorType::Same);
        let file = scratch.0.join(sucrose_config::store::SETTINGS_FILE);
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&file).expect("the file exists")).expect("JSON");
        assert_eq!(json["Cycling"]["TransitionTime"], 99_999);
        assert_eq!(json["Cycling"]["Active"], true);
        assert_eq!(json["Cycling"]["TransitionType"], "Sequential");
        assert_eq!(json["Cycling"]["MonitorType"], "Same");

        // Add to Cycle and Remove from Cycle edit the list.
        let exclude = |folder: &str, excluded| SettingChange::CyclingExclude {
            folder: folder.to_owned(),
            excluded,
        };
        host.apply(exclude("one", true)).expect("stored");
        host.apply(exclude("two", true)).expect("stored");
        assert_eq!(host.view().cycling_exclusion, ["one", "two"]);
        host.apply(exclude("one", false)).expect("stored");
        assert_eq!(host.view().cycling_exclusion, ["two"]);

        // A change that finds the list as wanted writes nothing: the file is deleted and does not come back.
        for same in [exclude("two", true), exclude("never-listed", false)] {
            let _ = fs::remove_file(&file);
            assert_eq!(host.apply(same.clone()), Ok(same));
            assert!(!file.exists(), "no write");
        }
        assert_eq!(host.view().cycling_exclusion, ["two"]);
        host.apply(SettingChange::CyclingResetList).expect("stored");
        assert!(host.view().cycling_exclusion.is_empty());
        let _ = fs::remove_file(&file);
        assert_eq!(
            host.apply(SettingChange::CyclingResetList),
            Ok(SettingChange::CyclingResetList)
        );
        assert!(!file.exists(), "an empty list is not written again");

        // An exclusion is one plain folder name: a path, a drive, a dot name or a long text is refused.
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "a\\b",
            "C:",
            "a\nb",
            &"x".repeat(MAX_PATH_TEXT + 1),
        ] {
            assert!(host.apply(exclude(bad, true)).is_err(), "{bad:?}");
        }
        assert!(host.view().cycling_exclusion.is_empty());
        // An odd name a legacy file holds can still be taken out; a long one cannot even be asked for.
        assert!(host.apply(exclude("a/b", false)).is_ok());
        assert!(host.apply(exclude(&"x".repeat(MAX_PATH_TEXT + 1), false)).is_err());

        // A theme that is added must be a folder of the library.
        let library = scratch.0.join("library");
        fs::create_dir_all(library.join("real")).expect("a theme folder");
        assert_eq!(check_in_library(&library, &exclude("real", true)), Ok(()));
        assert_eq!(
            check_in_library(&library, &exclude("missing", true)),
            Err(CYCLING_FOLDER_UNKNOWN.to_owned())
        );
        assert_eq!(check_in_library(&library, &exclude("missing", false)), Ok(()));
        assert!(check_in_library(&library, &exclude("..", true)).is_err());

        // The view carries the names it can hold; the file keeps the others.
        let mut settings = Settings::default();
        settings.cycling.exclusion = vec!["x".repeat(MAX_CYCLING_FOLDER + 1), "ok".to_owned()];
        assert_eq!(view_of(&settings).cycling_exclusion, ["ok"]);
        settings.cycling.exclusion = (0..MAX_CYCLING_EXCLUSION + 5).map(|index| index.to_string()).collect();
        assert_eq!(view_of(&settings).cycling_exclusion.len(), MAX_CYCLING_EXCLUSION);
    }

    #[test]
    fn a_webview2_smartscreen_change_is_stored_and_shown() {
        let scratch = Scratch::new("smartscreen");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert!(!host.view().webview_smartscreen, "off by default (D-041)");

        let stored = host.apply(SettingChange::WebViewSmartScreen(true));

        assert_eq!(stored, Ok(SettingChange::WebViewSmartScreen(true)));
        assert!(host.view().webview_smartscreen);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["WebViewSmartScreen"], true);
    }

    #[test]
    fn a_known_language_code_is_stored_in_capitals_and_shown_and_none_clears_it() {
        let scratch = Scratch::new("culture");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(
            host.view().culture,
            None,
            "unset by default: the OS language is followed"
        );

        assert_eq!(
            host.apply(SettingChange::Culture(Some("DE".to_owned()))),
            Ok(SettingChange::Culture(Some("DE".to_owned())))
        );
        assert_eq!(host.view().culture.as_deref(), Some("DE"));
        // Lowercase input and surrounding blanks are normalized to the stored form.
        assert_eq!(
            host.apply(SettingChange::Culture(Some(" tr ".to_owned()))),
            Ok(SettingChange::Culture(Some("TR".to_owned())))
        );
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["General"]["Culture"], "TR");

        assert_eq!(
            host.apply(SettingChange::Culture(None)),
            Ok(SettingChange::Culture(None))
        );
        assert_eq!(host.view().culture, None);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert!(json["General"].get("Culture").is_none(), "the key goes with the value");
    }

    #[test]
    fn an_unknown_language_code_is_refused_and_changes_nothing() {
        let scratch = Scratch::new("culture-unknown");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        host.apply(SettingChange::Culture(Some("fr".to_owned())))
            .expect("a known code");

        for code in ["xx", "", "ENG", "zh-TW", "../../etc"] {
            assert_eq!(
                host.apply(SettingChange::Culture(Some(code.to_owned()))),
                Err(CULTURE_UNKNOWN.to_owned()),
                "{code:?}"
            );
        }
        assert_eq!(host.view().culture.as_deref(), Some("FR"));
    }

    #[test]
    fn a_screen_device_change_is_stored_shown_and_bounded() {
        let scratch = Scratch::new("screendevice");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(host.view().screen_device, "", "the first monitor by default");

        let device = "\\\\.\\DISPLAY9".to_owned();
        let stored = host.apply(SettingChange::ScreenDevice(device.clone()));

        assert_eq!(stored, Ok(SettingChange::ScreenDevice(device.clone())));
        assert_eq!(host.view().screen_device, device);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["ScreenDevice"], device.as_str());

        assert_eq!(
            host.apply(SettingChange::ScreenDevice(String::new())),
            Ok(SettingChange::ScreenDevice(String::new())),
            "empty means the first monitor"
        );
        assert!(validate(SettingChange::ScreenDevice("d".repeat(MAX_PATH_TEXT + 1))).is_err());
        assert!(validate(SettingChange::ScreenDevice("a\0b".to_owned())).is_err());
        assert!(validate(SettingChange::ScreenDevice("d".repeat(MAX_PATH_TEXT))).is_ok());
        assert_eq!(host.view().screen_device, "", "a refused change stored nothing");
    }

    #[test]
    fn a_display_mode_change_is_stored_under_its_legacy_name_and_shown() {
        let scratch = Scratch::new("displaymode");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(
            host.view().display_screen_type,
            DisplayScreenType::PerDisplay,
            "the legacy default"
        );

        for (mode, name) in [
            (DisplayScreenType::SpanAcross, "SpanAcross"),
            (DisplayScreenType::SameDuplicate, "SameDuplicate"),
            (DisplayScreenType::PerDisplay, "PerDisplay"),
        ] {
            let stored = host.apply(SettingChange::DisplayScreenType(mode));

            assert_eq!(stored, Ok(SettingChange::DisplayScreenType(mode)));
            assert_eq!(host.view().display_screen_type, mode);
            let file =
                fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
            let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
            assert_eq!(json["Engine"]["DisplayScreenType"], name);
        }
    }

    #[test]
    fn a_screen_layout_and_a_stretch_change_are_stored_under_their_legacy_names_and_shown() {
        let scratch = Scratch::new("layoutstretch");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert_eq!(host.view().screen_type, ScreenArea::DisplayBound, "the legacy default");
        assert_eq!(host.view().stretch, Stretch::UniformToFill, "the legacy default");
        let read = |name: &str, key: &str| {
            let file =
                fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
            let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
            assert_eq!(json["Engine"][name], key, "{name}");
        };

        for (area, name) in [
            (ScreenArea::WorkingArea, "WorkingArea"),
            (ScreenArea::DisplayBound, "DisplayBound"),
        ] {
            assert_eq!(
                host.apply(SettingChange::ScreenType(area)),
                Ok(SettingChange::ScreenType(area))
            );
            assert_eq!(host.view().screen_type, area);
            read("ScreenType", name);
        }
        for (stretch, name) in [
            (Stretch::None, "None"),
            (Stretch::Fill, "Fill"),
            (Stretch::Uniform, "Uniform"),
            (Stretch::UniformToFill, "UniformToFill"),
        ] {
            assert_eq!(
                host.apply(SettingChange::StretchType(stretch)),
                Ok(SettingChange::StretchType(stretch))
            );
            assert_eq!(host.view().stretch, stretch);
            read("StretchType", name);
        }
    }

    #[test]
    fn settings_host_validate_accepts_the_whole_port_range_and_both_developer_changes() {
        for change in [
            SettingChange::DeveloperPort(0),
            SettingChange::DeveloperPort(1024),
            SettingChange::DeveloperPort(65535),
            SettingChange::DeveloperMode(true),
            SettingChange::DeveloperMode(false),
        ] {
            assert_eq!(validate(change.clone()), Ok(change));
        }
    }

    #[test]
    fn settings_host_developer_mode_and_port_are_written_to_the_engine_section_and_shown() {
        let scratch = Scratch::new("developer");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let defaults = host.view();
        assert!(!defaults.developer_mode, "developer tools are off by default");
        assert_eq!(defaults.developer_port, 0, "0 means no debugging port");

        assert_eq!(
            host.apply(SettingChange::DeveloperMode(true)),
            Ok(SettingChange::DeveloperMode(true))
        );
        assert_eq!(
            host.apply(SettingChange::DeveloperPort(9222)),
            Ok(SettingChange::DeveloperPort(9222))
        );

        let view = host.view();
        assert!(view.developer_mode);
        assert_eq!(view.developer_port, 9222);
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(json["Engine"]["DeveloperMode"], true);
        assert_eq!(json["Engine"]["DeveloperPort"], 9222);
    }

    #[test]
    fn a_cef_argument_list_is_cleaned_and_stored_as_the_legacy_dictionary() {
        let scratch = Scratch::new("cef-arguments");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);

        let stored = host.apply(SettingChange::CefArguments(vec![
            switch(" --disable-extensions ", None),
            switch("autoplay-policy", Some(" no-user-gesture-required ")),
            switch("my-own-switch", Some("  ")),
        ]));

        assert_eq!(
            stored,
            Ok(SettingChange::CefArguments(vec![
                switch("disable-extensions", None),
                switch("autoplay-policy", Some("no-user-gesture-required")),
                switch("my-own-switch", None),
            ])),
            "dashes and blanks are removed, an unknown switch is stored"
        );
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        let map = &json["Engine"]["CefArguments"];
        assert_eq!(map["disable-extensions"], "");
        assert_eq!(map["autoplay-policy"], "no-user-gesture-required");
        assert_eq!(map["my-own-switch"], "");
        assert_eq!(map.as_object().map(|map| map.len()), Some(3));
    }

    #[test]
    fn a_cef_argument_list_with_a_bad_or_repeated_name_is_refused_and_nothing_is_stored() {
        let scratch = Scratch::new("cef-arguments-refused");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let before = host.settings().engine.cef_arguments.clone();

        for (list, reason) in [
            (vec![switch("has space", None)], SWITCH_NAME_INVALID),
            (vec![switch("", Some("x"))], SWITCH_NAME_INVALID),
            (vec![switch("a=b", None)], SWITCH_NAME_INVALID),
            (vec![switch("--", None)], SWITCH_NAME_INVALID),
            (
                vec![switch("same", None), switch("--same", Some("1"))],
                SWITCH_NAME_REPEATED,
            ),
        ] {
            let answer = host.apply(SettingChange::CefArguments(list.clone()));
            assert_eq!(answer, Err(reason.to_owned()), "{list:?}");
        }
        assert_eq!(host.settings().engine.cef_arguments, before);
    }

    #[test]
    fn a_cef_argument_list_over_the_limits_is_refused() {
        let too_many: Vec<SwitchView> = (0..=MAX_SWITCHES)
            .map(|index| switch(&format!("s{index}"), None))
            .collect();
        assert!(validate(SettingChange::CefArguments(too_many)).is_err());
        let long_name = "n".repeat(MAX_SWITCH_NAME + 1);
        assert!(validate(SettingChange::CefArguments(vec![switch(&long_name, None)])).is_err());
        let long_value = "v".repeat(MAX_SWITCH_VALUE + 1);
        assert!(validate(SettingChange::CefArguments(vec![switch("x", Some(&long_value))])).is_err());
        let longest = "v".repeat(MAX_SWITCH_VALUE);
        assert!(validate(SettingChange::CefArguments(vec![switch("x", Some(&longest))])).is_ok());
    }

    #[test]
    fn a_webview2_argument_list_is_cleaned_and_stored_as_the_legacy_list() {
        let scratch = Scratch::new("web-arguments");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);

        let stored = host.apply(SettingChange::WebArguments(vec![
            switch("disable-web-security", None),
            switch(" --autoplay-policy ", Some(" no-user-gesture-required ")),
        ]));

        assert_eq!(
            stored,
            Ok(SettingChange::WebArguments(vec![
                switch("disable-web-security", None),
                switch("autoplay-policy", Some("no-user-gesture-required")),
            ]))
        );
        assert_eq!(
            host.settings().engine.web_arguments,
            vec![
                "--disable-web-security".to_owned(),
                "--autoplay-policy=no-user-gesture-required".to_owned()
            ]
        );
        let file = fs::read(scratch.0.join(sucrose_config::store::SETTINGS_FILE)).expect("the settings file exists");
        let json: serde_json::Value = serde_json::from_slice(&file).expect("the file is JSON");
        assert_eq!(
            json["Engine"]["WebArguments"],
            serde_json::json!(["--disable-web-security", "--autoplay-policy=no-user-gesture-required"])
        );
        assert!(
            host.settings().engine.cef_arguments.is_empty(),
            "the CEF list is untouched"
        );
    }

    #[test]
    fn a_webview2_argument_list_that_is_bad_repeated_or_too_long_is_refused_and_nothing_is_stored() {
        let scratch = Scratch::new("web-arguments-refused");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let before = host.settings().engine.web_arguments.clone();

        for (list, reason) in [
            (vec![switch("has space", None)], SWITCH_NAME_INVALID),
            (
                vec![switch("same", None), switch("--same", Some("1"))],
                SWITCH_NAME_REPEATED,
            ),
        ] {
            let answer = host.apply(SettingChange::WebArguments(list.clone()));
            assert_eq!(answer, Err(reason.to_owned()), "{list:?}");
        }
        let too_many: Vec<SwitchView> = (0..=MAX_SWITCHES)
            .map(|index| switch(&format!("s{index}"), None))
            .collect();
        assert!(host.apply(SettingChange::WebArguments(too_many)).is_err());
        let long_name = "n".repeat(MAX_SWITCH_NAME + 1);
        assert!(
            host.apply(SettingChange::WebArguments(vec![switch(&long_name, None)]))
                .is_err()
        );
        let long_value = "v".repeat(MAX_SWITCH_VALUE + 1);
        assert!(
            host.apply(SettingChange::WebArguments(vec![switch("x", Some(&long_value))]))
                .is_err()
        );
        assert_eq!(host.settings().engine.web_arguments, before);
    }

    #[test]
    fn the_webview2_arguments_answer_is_the_stored_list_or_the_legacy_defaults_when_it_is_empty() {
        let mut settings = Settings::default();
        let PortalEvent::Arguments { user, defaults, .. } =
            arguments_answer(EngineType::WebViewLive, &settings, 22631, false)
        else {
            panic!("not an Arguments answer");
        };
        assert_eq!(user, defaults, "an empty stored list means the legacy defaults");
        assert!(!defaults.is_empty());
        assert!(
            defaults
                .iter()
                .all(|switch| switch.name != "off-screen-rendering-enabled")
        );

        settings.engine.web_arguments = vec!["--my-own-switch".to_owned(), "--x=1".to_owned()];
        let PortalEvent::Arguments { user, .. } = arguments_answer(EngineType::WebViewLive, &settings, 22631, false)
        else {
            panic!("not an Arguments answer");
        };
        assert_eq!(user, vec![switch("my-own-switch", None), switch("x", Some("1"))]);
    }

    #[test]
    fn the_webview2_arguments_answer_lists_the_smartscreen_switch_only_while_smartscreen_is_off() {
        let mut settings = Settings::default();
        let sucrose_of = |settings: &Settings| {
            let PortalEvent::Arguments { sucrose, .. } =
                arguments_answer(EngineType::WebViewLive, settings, 22631, false)
            else {
                panic!("not an Arguments answer");
            };
            sucrose
        };

        assert!(
            sucrose_of(&settings).contains(&switch("disable-features", Some("msSmartScreenProtection"))),
            "D-041: SmartScreen is off by default"
        );

        settings.engine.webview_smartscreen = true;

        assert!(
            sucrose_of(&settings).iter().all(|view| view.name != "disable-features"),
            "with SmartScreen on the editor lists no disable-features switch of Sucrose's"
        );
    }

    #[test]
    fn the_arguments_answer_gives_the_stored_switches_sucrose_own_and_the_legacy_defaults() {
        let mut settings = Settings::default();
        settings.engine.cef_arguments = args::to_cef_map(&[Switch::flag("my-own-switch")]);
        settings.engine.hardware_acceleration = true;

        let PortalEvent::Arguments {
            engine,
            user,
            sucrose,
            defaults,
        } = arguments_answer(EngineType::CefSharpLive, &settings, 22631, false)
        else {
            panic!("an Arguments event");
        };

        assert_eq!(engine, EngineType::CefSharpLive);
        assert_eq!(user, vec![switch("my-own-switch", None)]);
        assert_eq!(
            sucrose.iter().map(|switch| switch.name.as_str()).collect::<Vec<_>>(),
            ["enable-gpu", "enable-gpu-vsync"]
        );
        assert_eq!(defaults.len(), args::legacy_defaults_cef().len());
        assert!(defaults.iter().any(|switch| switch.name == "autoplay-policy"));
    }

    #[test]
    fn the_cef_arguments_answer_names_the_mock_keychain_on_macos_only() {
        let settings = Settings::default();
        let sucrose_of = |engine, mac| {
            let PortalEvent::Arguments { sucrose, .. } = arguments_answer(engine, &settings, 0, mac) else {
                panic!("an Arguments event");
            };
            sucrose.into_iter().map(|switch| switch.name).collect::<Vec<_>>()
        };

        let mac = sucrose_of(EngineType::CefSharpLive, true);
        let windows = sucrose_of(EngineType::CefSharpLive, false);

        assert!(mac.iter().any(|name| name == "use-mock-keychain"), "{mac:?}");
        assert!(!windows.iter().any(|name| name == "use-mock-keychain"), "{windows:?}");
    }

    #[test]
    fn an_empty_stored_list_reads_as_the_legacy_defaults_and_an_engine_without_switches_as_nothing() {
        let settings = Settings::default();
        let mut with_defaults = settings.clone();
        with_defaults.engine.cef_arguments.clear();

        let PortalEvent::Arguments { user, defaults, .. } =
            arguments_answer(EngineType::CefSharpLive, &with_defaults, 0, false)
        else {
            panic!("an Arguments event");
        };
        assert_eq!(
            user, defaults,
            "an empty dictionary means the defaults, as in the classic app"
        );
        assert!(!user.is_empty());

        let PortalEvent::Arguments {
            user: none,
            sucrose,
            defaults: nothing,
            ..
        } = arguments_answer(EngineType::MpvPlayerLive, &settings, 0, false)
        else {
            panic!("an Arguments event");
        };
        assert!(none.is_empty() && sucrose.is_empty() && nothing.is_empty());
    }

    #[test]
    fn the_arguments_answer_stays_inside_the_limits_of_one_frame() {
        let mut settings = Settings::default();
        settings.engine.cef_arguments = (0..200)
            .map(|index| (format!("switch-{index}"), "v".repeat(5000)))
            .collect();

        let PortalEvent::Arguments { user, .. } = arguments_answer(EngineType::CefSharpLive, &settings, 0, false)
        else {
            panic!("an Arguments event");
        };

        assert_eq!(user.len(), MAX_SWITCHES);
        assert!(
            user.iter()
                .all(|switch| switch.value.as_ref().is_some_and(|v| v.len() <= MAX_SWITCH_VALUE))
        );
    }
}

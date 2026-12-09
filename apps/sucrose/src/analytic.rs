//! The Analytic payload of the telemetry module (SVC-06, D-32): the legacy `AnalyticTelemetryData` filled from the settings and the
//! device the way the legacy Reportdog filled it (`Sucrose.Reportdog/Helper/Initialize.cs`, `SendAnalytic`).
//!
//! What is personal stays out: the user name, the two identifiers and the library location go out as the placeholder `-` (D-32),
//! the background image path goes out empty (a path like the library location). The values of the computer (model, maker,
//! adapters, processors) describe the person's hardware: they are read once per module run, sent only with statistics allowed, and
//! never logged. A setting the rewrite no longer keeps goes out as its legacy default, so the server's statistics keep their shape.

use sucrose_config::model::Settings;
use sucrose_core::{language::Language, settings::ThemeMode, version::app_version};
use sucrose_http::analytic::{AnalyticTelemetry, PLACEHOLDER};
use sucrose_platform::DeviceNames;
use sucrose_sysinfo::{DeviceLists, SysInfoError};

/// What a model, a maker, a list or a name the computer does not give is sent as (the legacy `SMMRG.Default`).
pub const UNREADABLE: &str = "Default";

/// The most characters (UTF-16 code units) the server takes for the joined adapter and processor lists.
const LIST_MAX_UNITS: usize = 10_240;

/// The most characters the server takes for a model or a maker.
const NAME_MAX_UNITS: usize = 250;

/// The text of `AppFramework`: this build has no .NET framework (05-RESEARCH).
pub(crate) const FRAMEWORK: &str = "Rust";

/// The computer the payload describes, read once per run of the module (WMI is slow, so never on a main loop).
#[derive(Clone, PartialEq, Eq)]
pub struct Device {
    /// The product name, or [`UNREADABLE`].
    pub model: String,
    /// The maker, or [`UNREADABLE`].
    pub manufacturer: String,
    /// The names of the video controllers joined with `,`, or [`UNREADABLE`].
    pub graphic_adapters: String,
    /// The names of the network adapters joined with `,`, or [`UNREADABLE`].
    pub network_adapters: String,
    /// The names of the processors joined with `,`, or [`UNREADABLE`].
    pub processors: String,
    /// The cores of the first processor; 0 when unknown (as the legacy code).
    pub cores: u64,
    /// The logical processors (legacy `SYSTEM_INFO.numberOfProcessors`).
    pub processor_count: u32,
    /// The physical memory in bytes (legacy `MEMORYSTATUSEX.ullTotalPhys`).
    pub total_memory: u64,
    /// The OS UI language as a BCP 47 name (for example `tr-TR`), where the OS tells it.
    pub ui_language: Option<String>,
}

impl std::fmt::Debug for Device {
    /// Shows no value: the device is the person's own hardware.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Device").finish_non_exhaustive()
    }
}

/// `text` cut at `units` UTF-16 code units, never inside a character.
pub(crate) fn cut(text: &str, units: usize) -> String {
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

/// The names joined with `,` (legacy `string.Join(",", …)`); a list with no name is [`UNREADABLE`].
fn join(names: &[String]) -> String {
    if names.is_empty() {
        return UNREADABLE.to_owned();
    }
    cut(&names.join(","), LIST_MAX_UNITS)
}

/// The name, or [`UNREADABLE`] where it is missing.
pub(crate) fn name_or_default(name: Option<&str>) -> String {
    name.map_or_else(|| UNREADABLE.to_owned(), |name| cut(name, NAME_MAX_UNITS))
}

/// The device from what the platform and WMI gave: a name or a list that could not be read is [`UNREADABLE`] and the cores are 0.
/// The logical processor count and the physical memory are read here (they cost no WMI).
pub fn read_device(names: &DeviceNames, lists: Result<DeviceLists, SysInfoError>) -> Device {
    let (graphic_adapters, network_adapters, processors, cores) = match lists {
        Ok(lists) => (
            join(&lists.graphics),
            join(&lists.networks),
            join(&lists.processors),
            lists.cores,
        ),
        Err(error) => {
            tracing::info!(%error, "the device lists cannot be read, they are sent as the default text");
            (UNREADABLE.to_owned(), UNREADABLE.to_owned(), UNREADABLE.to_owned(), 0)
        }
    };
    let total_memory = sysinfo::System::new().map_or(0, |mut system| {
        system.refresh_memory();
        system.total_memory()
    });
    Device {
        model: name_or_default(names.model.as_deref()),
        manufacturer: name_or_default(names.manufacturer.as_deref()),
        graphic_adapters,
        network_adapters,
        processors,
        cores,
        processor_count: std::thread::available_parallelism()
            .map_or(1, |count| u32::try_from(count.get()).unwrap_or(u32::MAX)),
        total_memory,
        ui_language: sucrose_platform::current().os_ui_language(),
    }
}

/// A count as the payload's `int`.
fn int(value: impl TryInto<i32>) -> i32 {
    value.try_into().unwrap_or(i32::MAX)
}

/// The Windows edition name of this build number as the legacy `OperatingSystemType` names it for the two supported lines.
pub(crate) fn operating_system() -> &'static str {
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

/// The OS build as the legacy text without the update revision (`10.0.<build>`); `0` where the OS has no build number.
pub(crate) fn operating_system_build() -> String {
    match sucrose_platform::os_build() {
        0 => "0".to_owned(),
        build => format!("10.0.{build}"),
    }
}

/// The architecture of this build in the three spellings the legacy fields use: the app (`ArchitectureType`), the process
/// (.NET `Architecture`) and the processor (`PROCESSOR_ARCHITECTURE`). The Rust app is built per architecture, so the process and the
/// app are the same; the OS architecture is taken to be the same too (an x86 build on a 64-bit OS reports x86, a known approximation).
pub(crate) fn architectures() -> (&'static str, &'static str, &'static str) {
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

/// The payload for these settings and this device, every enum under its legacy name.
///
/// Settings the rewrite does not keep go out as the legacy default read from the legacy managers: `AdvertisingActive` true,
/// `AdvertisingDelay` 30 and `AdvertisingMenuVisible` true (`src/Library/Sucrose.Manager/Manage/Donate.cs`), `CommunicationType`
/// `Transmission` (`src/Shared/Sucrose.Shared.Dependency/Manage/Manager/Backgroundog.cs`) and `StoreServerType` `Soferity`
/// (`…/Manager/Portal.cs`). `UpdateServerType` is the migrated `Update.ServerType`.
pub fn analytic_payload(settings: &Settings, device: &Device) -> AnalyticTelemetry {
    let (app_architecture, process_architecture, processor_architecture) = architectures();
    let language = Language::effective(settings.general.culture.as_deref(), device.ui_language.as_deref()).0;
    let culture_name = device
        .ui_language
        .as_deref()
        .map_or_else(|| language.locale().to_owned(), |name| cut(name, 10));
    let engine = &settings.engine;
    let portal = &settings.portal;
    let background = &settings.backgroundog;
    let update = &settings.update;
    AnalyticTelemetry {
        app_exit: settings.general.app_exit,
        is_server: false,
        run_startup: i32::from(settings.general.run_startup),
        app_visible: settings.general.app_visible,
        store_adult: portal.store_adult,
        store_start: engine.store_start,
        update_auto: update.auto,
        user_name: PLACEHOLDER.to_owned(),
        engine_gif: engine.gif.legacy_name().to_owned(),
        engine_url: engine.url.legacy_name().to_owned(),
        engine_web: engine.web.legacy_name().to_owned(),
        is_exception: settings.general.exception_data,
        is_telemetry: settings.general.telemetry_data,
        library_move: settings.library.move_library,
        theme_type: theme_type(portal.theme_mode).to_owned(),
        total_memory: i64::try_from(device.total_memory).unwrap_or(i64::MAX),
        app_version: app_version().to_string(),
        developer_port: i32::from(engine.developer_port),
        library_start: engine.library_start,
        number_of_cores: int(device.cores),
        store_duration: i32::from(portal.store_duration),
        store_preview: portal.store_preview,
        volume_silent: engine.volume_silent,
        culture_code: language.code().to_owned(),
        culture_name,
        cycling_active: settings.cycling.active,
        developer_mode: engine.developer_mode,
        device_model: device.model.clone(),
        engine_video: engine.video.legacy_name().to_owned(),
        is_workstation: true,
        stretch_type: engine.stretch.legacy_name().to_owned(),
        wallpaper_loop: engine.looping,
        app_framework: FRAMEWORK.to_owned(),
        discord_connect: settings.hook.discord_connect,
        library_preview: portal.library_preview,
        store_pagination: i32::from(portal.store_pagination),
        wallpaper_volume: i32::from(engine.volume),
        advertising_delay: 30,
        engine_you_tube: engine.youtube.legacy_name().to_owned(),
        background_opacity: i32::from(portal.background_opacity),
        culture_display: cut(language.name(), 100),
        graphic_adapter: background.graphic_adapter.clone(),
        library_pagination: i32::from(portal.library_pagination),
        network_adapter: background.network_adapter.clone(),
        update_auto_type: update.auto_type.legacy_name().to_owned(),
        user_identifier: PLACEHOLDER.to_owned(),
        wallpaper_shuffle: engine.wallpaper_shuffle,
        advertising_active: true,
        app_architecture: app_architecture.to_owned(),
        background_image: String::new(),
        engine_input_type: engine.input_type.legacy_name().to_owned(),
        graphic_adapters: device.graphic_adapters.clone(),
        input_module_type: engine.input_module_type.legacy_name().to_owned(),
        library_location: PLACEHOLDER.to_owned(),
        lock_performance: background.lock_performance.legacy_name().to_owned(),
        network_adapters: device.network_adapters.clone(),
        number_of_processors: int(device.processor_count),
        operating_system: operating_system().to_owned(),
        store_server_type: "Soferity".to_owned(),
        user_identifying: PLACEHOLDER.to_owned(),
        device_processors: device.processors.clone(),
        engine_screen_type: engine.screen.legacy_name().to_owned(),
        focus_performance: background.focus_performance.legacy_name().to_owned(),
        engine_input_desktop: engine.input_desktop,
        pause_performance: background.pause.legacy_name().to_owned(),
        performance_counter: background.performance_counter,
        sleep_performance: background.sleep_performance.legacy_name().to_owned(),
        update_module_type: update.module_type.legacy_name().to_owned(),
        update_server_type: update.server_type.legacy_name().to_owned(),
        background_stretch: portal.background_stretch.legacy_name().to_owned(),
        communication_type: "Transmission".to_owned(),
        display_screen_type: engine.display_screen_type.legacy_name().to_owned(),
        engine_application: engine.application.legacy_name().to_owned(),
        engine_volume_desktop: engine.volume_desktop,
        manufacturer_brand: device.manufacturer.clone(),
        memory_performance: background.memory_performance.legacy_name().to_owned(),
        remote_performance: background.remote_performance.legacy_name().to_owned(),
        update_channel_type: update.channel_type.legacy_name().to_owned(),
        battery_performance: background.battery_performance.legacy_name().to_owned(),
        console_performance: background.console_performance.legacy_name().to_owned(),
        cycling_transition_time: int(settings.cycling.transition_time),
        graphic_performance: background.graphic_performance.legacy_name().to_owned(),
        library_delete_confirm: settings.library.delete_confirm,
        library_delete_corrupt: settings.library.delete_corrupt,
        network_performance: background.network_performance.legacy_name().to_owned(),
        session_performance: background.session_performance.legacy_name().to_owned(),
        virtual_performance: background.virtual_performance.legacy_name().to_owned(),
        process_architecture: process_architecture.to_owned(),
        update_extension_type: update.extension_type.legacy_name().to_owned(),
        advertising_menu_visible: true,
        operating_system_build: operating_system_build(),
        processor_performance: background.processor_performance.legacy_name().to_owned(),
        volume_silent_sensitivity: i32::from(engine.volume_silent_sensitivity),
        cycling_transition_type: settings.cycling.transition_type.legacy_name().to_owned(),
        full_screen_performance: background.fullscreen.legacy_name().to_owned(),
        processor_architecture: processor_architecture.to_owned(),
        screen_saver_performance: background.screen_saver_performance.legacy_name().to_owned(),
        battery_saver_performance: background.battery_saver_performance.legacy_name().to_owned(),
        operating_system_architecture: process_architecture.to_owned(),
    }
}

/// The legacy `ThemeType` (`WindowsThemeType`: Dark or Light): the portal's own choice, and the legacy default Dark while it follows the system.
fn theme_type(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Light => "Light",
        ThemeMode::Dark | ThemeMode::System => "Dark",
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use sucrose_core::settings::{
        DisplayScreenType, EngineType, FullScreenAction, InputType, PauseKind, ScreenArea, Stretch,
        TransitionCycleType, UpdateAutoType, UpdateChannelType, UpdateExtensionType, UpdateModuleType,
        UpdateServerType,
    };

    use super::*;

    fn device() -> Device {
        Device {
            model: "Model A".to_owned(),
            manufacturer: "Maker A".to_owned(),
            graphic_adapters: "Graphics A,Graphics B".to_owned(),
            network_adapters: "Network A".to_owned(),
            processors: "Processor A".to_owned(),
            cores: 8,
            processor_count: 16,
            total_memory: 34_359_738_368,
            ui_language: Some("tr-TR".to_owned()),
        }
    }

    fn json(payload: &AnalyticTelemetry) -> Value {
        serde_json::to_value(payload).expect("json")
    }

    #[test]
    fn the_analytic_payload_maps_every_setting_to_its_legacy_name() {
        let mut settings = Settings::default();
        settings.general.culture = Some("tr".to_owned());
        settings.general.run_startup = 2;
        settings.general.app_visible = true;
        settings.general.app_exit = true;
        settings.general.telemetry_data = true;
        settings.general.exception_data = false;
        settings.engine.gif = EngineType::VlcPlayerLive;
        settings.engine.url = EngineType::WebViewLive;
        settings.engine.web = EngineType::CefSharpLive;
        settings.engine.video = EngineType::MpvPlayerLive;
        settings.engine.youtube = EngineType::XavierLive;
        settings.engine.application = EngineType::AuroraLive;
        settings.engine.stretch = Stretch::Fill;
        settings.engine.screen = ScreenArea::WorkingArea;
        settings.engine.display_screen_type = DisplayScreenType::SpanAcross;
        settings.engine.input_type = InputType::OnlyMouse;
        settings.engine.volume = 37;
        settings.engine.volume_silent_sensitivity = 7;
        settings.engine.developer_port = 8080;
        settings.portal.theme_mode = ThemeMode::Light;
        settings.portal.background_stretch = Stretch::Uniform;
        settings.portal.store_pagination = 12;
        settings.portal.library_pagination = 24;
        settings.portal.store_duration = 6;
        settings.portal.background_opacity = 40;
        settings.backgroundog.pause = PauseKind::Heavy;
        settings.backgroundog.fullscreen = FullScreenAction::Close;
        settings.backgroundog.lock_performance = FullScreenAction::Pause;
        settings.backgroundog.graphic_adapter = "Graphics A".to_owned();
        settings.backgroundog.network_adapter = "Network A".to_owned();
        settings.cycling.transition_type = TransitionCycleType::Sequential;
        settings.cycling.transition_time = 900;
        settings.cycling.active = true;
        settings.update.module_type = UpdateModuleType::Native;
        settings.update.server_type = UpdateServerType::GitHub;
        settings.update.auto_type = UpdateAutoType::UpdateSilent;
        settings.update.extension_type = UpdateExtensionType::Compressed;
        settings.update.channel_type = UpdateChannelType::PreRelease;

        let payload = analytic_payload(&settings, &device());
        let value = json(&payload);

        let texts = [
            ("EngineGif", "VlcPlayerLive"),
            ("EngineUrl", "WebViewLive"),
            ("EngineWeb", "CefSharpLive"),
            ("EngineVideo", "MpvPlayerLive"),
            ("EngineYouTube", "XavierLive"),
            ("EngineApplication", "AuroraLive"),
            ("StretchType", "Fill"),
            ("BackgroundStretch", "Uniform"),
            ("EngineScreenType", "WorkingArea"),
            ("DisplayScreenType", "SpanAcross"),
            ("EngineInputType", "OnlyMouse"),
            ("ThemeType", "Light"),
            ("PausePerformance", "Heavy"),
            ("FullScreenPerformance", "Close"),
            ("LockPerformance", "Pause"),
            ("FocusPerformance", "Resume"),
            ("CyclingTransitionType", "Sequential"),
            ("UpdateModuleType", "Native"),
            ("UpdateServerType", "GitHub"),
            ("UpdateAutoType", "UpdateSilent"),
            ("UpdateExtensionType", "Compressed"),
            ("UpdateChannelType", "PreRelease"),
            ("InputModuleType", "RawInput"),
            ("CultureCode", "TR"),
            ("CultureName", "tr-TR"),
            ("GraphicAdapter", "Graphics A"),
            ("NetworkAdapter", "Network A"),
            ("AppFramework", "Rust"),
            // The legacy defaults of the settings the rewrite does not keep.
            ("CommunicationType", "Transmission"),
            ("StoreServerType", "Soferity"),
        ];
        for (name, expected) in texts {
            assert_eq!(value[name], expected, "{name}");
        }
        let numbers = [
            ("RunStartup", 2),
            ("WallpaperVolume", 37),
            ("VolumeSilentSensitivity", 7),
            ("DeveloperPort", 8080),
            ("StorePagination", 12),
            ("LibraryPagination", 24),
            ("StoreDuration", 6),
            ("BackgroundOpacity", 40),
            ("CyclingTransitionTime", 900),
            ("AdvertisingDelay", 30),
            ("NumberOfCores", 8),
            ("NumberOfProcessors", 16),
        ];
        for (name, expected) in numbers {
            assert_eq!(value[name], expected, "{name}");
        }
        for (name, expected) in [
            ("AppVisible", true),
            ("AppExit", true),
            ("IsTelemetry", true),
            ("IsException", false),
            ("CyclingActive", true),
            ("AdvertisingActive", true),
            ("AdvertisingMenuVisible", true),
        ] {
            assert_eq!(value[name], expected, "{name}");
        }
        assert_eq!(value["CultureDisplay"], language_name("TR"));
        assert_eq!(value["AppVersion"], app_version().to_string());
        assert_eq!(value.as_object().expect("an object").len(), 99);
        assert_eq!(payload.validate(), Ok(()), "what the server accepts");
        // A stored code of the 25 languages is two letters; an OS name without a stored code maps the same way.
        settings.general.culture = None;
        let from_os = analytic_payload(&settings, &device());
        assert_eq!(from_os.culture_code, "TR");
        let mut no_language = device();
        no_language.ui_language = None;
        let fallback = analytic_payload(&settings, &no_language);
        assert!(fallback.culture_code.len() == 2 && fallback.culture_name.len() <= 10);
        assert_eq!(fallback.validate(), Ok(()));
    }

    fn language_name(code: &str) -> &'static str {
        Language::from_code(code).expect("a language").name()
    }

    #[test]
    fn personal_fields_are_sent_as_the_placeholder() {
        let mut settings = Settings::default();
        settings.library.location = "Z:/Neutral/Library Place".to_owned();
        settings.portal.background_image = "Z:/Neutral/picture.png".to_owned();
        settings.general.installation_id = "3d3b197b-1833-4444-906f-41ddf733783b".to_owned();

        let payload = analytic_payload(&settings, &device());
        let value = json(&payload);

        for name in ["UserName", "UserIdentifier", "UserIdentifying", "LibraryLocation"] {
            assert_eq!(value[name], "-", "{name}");
        }
        assert_eq!(value["BackgroundImage"], "", "a file path is not sent");
        let text = value.to_string();
        for private in ["Neutral", "picture", "3d3b197b"] {
            assert!(!text.contains(private), "{private} is not in the payload");
        }
        assert_eq!(payload.validate(), Ok(()));
        assert_eq!(
            format!("{payload:?}"),
            "AnalyticTelemetry { .. }",
            "Debug shows no value"
        );
        assert!(
            !format!("{:?}", device()).contains("Model A"),
            "Debug shows no device value"
        );
    }

    #[test]
    fn the_device_fields_come_from_the_device_and_unreadable_values_send_default() {
        // Readable: the lists are joined with a comma and the counts are the ones given.
        let names = DeviceNames {
            model: Some("Model A".to_owned()),
            manufacturer: Some("Maker A".to_owned()),
        };
        let lists = DeviceLists {
            graphics: vec!["Graphics A".to_owned(), "Graphics B".to_owned()],
            networks: vec!["Network A".to_owned()],
            processors: vec!["Processor A".to_owned()],
            cores: 6,
        };
        let read = read_device(&names, Ok(lists));
        assert_eq!(read.model, "Model A");
        assert_eq!(read.manufacturer, "Maker A");
        assert_eq!(read.graphic_adapters, "Graphics A,Graphics B");
        assert_eq!(read.network_adapters, "Network A");
        assert_eq!(read.processors, "Processor A");
        assert_eq!(read.cores, 6);
        assert!(read.processor_count > 0, "the logical processors are counted");
        assert!(read.total_memory > 0, "the physical memory is read");

        // Unreadable: the legacy text, and no cores.
        let unreadable = read_device(
            &DeviceNames::default(),
            Err(SysInfoError::Unsupported("the device lists")),
        );
        for text in [
            &unreadable.model,
            &unreadable.manufacturer,
            &unreadable.graphic_adapters,
            &unreadable.network_adapters,
            &unreadable.processors,
        ] {
            assert_eq!(text, UNREADABLE);
        }
        assert_eq!(unreadable.cores, 0);
        let empty = read_device(&names, Ok(DeviceLists::default()));
        assert_eq!(empty.graphic_adapters, UNREADABLE, "a list with no name is Default");
        assert_eq!(empty.cores, 0);

        // The payload carries the device as given.
        let payload = analytic_payload(&Settings::default(), &device());
        assert_eq!(payload.device_model, "Model A");
        assert_eq!(payload.manufacturer_brand, "Maker A");
        assert_eq!(payload.graphic_adapters, "Graphics A,Graphics B");
        assert_eq!(payload.network_adapters, "Network A");
        assert_eq!(payload.device_processors, "Processor A");
        assert_eq!(payload.number_of_cores, 8);
        assert_eq!(payload.number_of_processors, 16);
        assert_eq!(payload.total_memory, 34_359_738_368);
        let unknown = Device {
            cores: 0,
            ..read_device(&DeviceNames::default(), Err(SysInfoError::Unsupported("x")))
        };
        let from_unknown = analytic_payload(&Settings::default(), &unknown);
        assert_eq!(from_unknown.device_model, UNREADABLE);
        assert_eq!(
            from_unknown.validate(),
            Ok(()),
            "a computer that tells nothing still posts"
        );

        // Long lists and names stay inside what the server takes.
        let long = read_device(
            &DeviceNames {
                model: Some("m".repeat(400)),
                manufacturer: None,
            },
            Ok(DeviceLists {
                graphics: vec!["g".repeat(6000), "h".repeat(6000)],
                ..DeviceLists::default()
            }),
        );
        assert_eq!(long.model.len(), 250);
        assert_eq!(long.graphic_adapters.encode_utf16().count(), 10_240);
        assert_eq!(analytic_payload(&Settings::default(), &long).validate(), Ok(()));
    }
}

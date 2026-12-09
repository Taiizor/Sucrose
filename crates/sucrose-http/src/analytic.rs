//! The Analytic post (SVC-06, D-32): the statistics the legacy Reportdog sent at its start and every 10 minutes until the first
//! success, to `POST <base>/v8/Telemetry/Analytic/<guid>`. The payload has the 99 fields of the legacy `AnalyticTelemetryData` under the
//! legacy names and in the legacy model's order (`Sucrose.Shared.Space/Model/AnalyticTemeletryData.cs`).
//!
//! [`AnalyticTelemetry::validate`] applies every rule of the server's `AnalyticTelemetryController` before a request is made: the
//! required texts are not empty, each text and number is inside its limit (the server counts UTF-16 code units). Nothing personal
//! belongs in the payload: the caller sends [`PLACEHOLDER`] for the user name, the identifiers and the library path (D-32), and the
//! payload's `Debug` shows no value.

use serde::{Deserialize, Serialize};

use crate::{
    Client,
    soferity::{DownloadPostError, ZERO_GUID, is_guid_text, send},
};

/// What stands for a personal value the rewrite does not send (the user name, the identifiers, the library path; D-32).
pub const PLACEHOLDER: &str = "-";

/// The payload of the Analytic post (legacy `AnalyticTelemetryData`); the JSON names and their order are the legacy ones.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AnalyticTelemetry {
    /// `AppExit`.
    pub app_exit: bool,
    /// `IsServer`.
    pub is_server: bool,
    /// `RunStartup`: 0 or more.
    pub run_startup: i32,
    /// `AppVisible`.
    pub app_visible: bool,
    /// `StoreAdult`.
    pub store_adult: bool,
    /// `StoreStart`.
    pub store_start: bool,
    /// `UpdateAuto`.
    pub update_auto: bool,
    /// `UserName`: at most 250 characters, never empty.
    pub user_name: String,
    /// `EngineGif`: at most 25 characters, never empty.
    pub engine_gif: String,
    /// `EngineUrl`: at most 25 characters, never empty.
    pub engine_url: String,
    /// `EngineWeb`: at most 25 characters, never empty.
    pub engine_web: String,
    /// `IsException`.
    pub is_exception: bool,
    /// `IsTelemetry`.
    pub is_telemetry: bool,
    /// `LibraryMove`.
    pub library_move: bool,
    /// `ThemeType`: at most 25 characters, never empty.
    pub theme_type: String,
    /// `TotalMemory`: 0 or more.
    pub total_memory: i64,
    /// `AppVersion`: at most 15 characters, never empty.
    pub app_version: String,
    /// `DeveloperPort`: 0 to 65535.
    pub developer_port: i32,
    /// `LibraryStart`.
    pub library_start: bool,
    /// `NumberOfCores`: 0 or more.
    pub number_of_cores: i32,
    /// `StoreDuration`: 1 to 24.
    pub store_duration: i32,
    /// `StorePreview`.
    pub store_preview: bool,
    /// `VolumeSilent`.
    pub volume_silent: bool,
    /// `CultureCode`: at most 2 characters, never empty.
    pub culture_code: String,
    /// `CultureName`: at most 10 characters, never empty.
    pub culture_name: String,
    /// `CyclingActive`.
    pub cycling_active: bool,
    /// `DeveloperMode`.
    pub developer_mode: bool,
    /// `DeviceModel`: at most 250 characters, never empty.
    pub device_model: String,
    /// `EngineVideo`: at most 25 characters, never empty.
    pub engine_video: String,
    /// `IsWorkstation`.
    pub is_workstation: bool,
    /// `StretchType`: at most 25 characters, never empty.
    pub stretch_type: String,
    /// `WallpaperLoop`.
    pub wallpaper_loop: bool,
    /// `AppFramework`: at most 25 characters, never empty.
    pub app_framework: String,
    /// `DiscordConnect`.
    pub discord_connect: bool,
    /// `LibraryPreview`.
    pub library_preview: bool,
    /// `StorePagination`: 1 to 100.
    pub store_pagination: i32,
    /// `WallpaperVolume`: 0 to 100.
    pub wallpaper_volume: i32,
    /// `AdvertisingDelay`: 30 to 720.
    pub advertising_delay: i32,
    /// `EngineYouTube`: at most 25 characters, never empty.
    pub engine_you_tube: String,
    /// `BackgroundOpacity`: 0 to 100.
    pub background_opacity: i32,
    /// `CultureDisplay`: at most 100 characters, never empty.
    pub culture_display: String,
    /// `GraphicAdapter`: at most 250 characters, may be empty.
    pub graphic_adapter: String,
    /// `LibraryPagination`: 1 to 100.
    pub library_pagination: i32,
    /// `NetworkAdapter`: at most 250 characters, may be empty.
    pub network_adapter: String,
    /// `UpdateAutoType`: at most 25 characters, never empty.
    pub update_auto_type: String,
    /// `UserIdentifier`: at most 100 characters, never empty.
    pub user_identifier: String,
    /// `WallpaperShuffle`.
    pub wallpaper_shuffle: bool,
    /// `AdvertisingActive`.
    pub advertising_active: bool,
    /// `AppArchitecture`: at most 10 characters, never empty.
    pub app_architecture: String,
    /// `BackgroundImage`: at most 4096 characters, may be empty.
    pub background_image: String,
    /// `EngineInputType`: at most 25 characters, never empty.
    pub engine_input_type: String,
    /// `GraphicAdapters`: at most 10240 characters, may be empty.
    pub graphic_adapters: String,
    /// `InputModuleType`: at most 25 characters, never empty.
    pub input_module_type: String,
    /// `LibraryLocation`: at most 4096 characters, never empty.
    pub library_location: String,
    /// `LockPerformance`: at most 25 characters, never empty.
    pub lock_performance: String,
    /// `NetworkAdapters`: at most 10240 characters, may be empty.
    pub network_adapters: String,
    /// `NumberOfProcessors`: 0 or more.
    pub number_of_processors: i32,
    /// `OperatingSystem`: at most 50 characters, never empty.
    pub operating_system: String,
    /// `StoreServerType`: at most 25 characters, never empty.
    pub store_server_type: String,
    /// `UserIdentifying`: at most 100 characters, never empty.
    pub user_identifying: String,
    /// `DeviceProcessors`: at most 10240 characters, never empty.
    pub device_processors: String,
    /// `EngineScreenType`: at most 25 characters, never empty.
    pub engine_screen_type: String,
    /// `FocusPerformance`: at most 25 characters, never empty.
    pub focus_performance: String,
    /// `EngineInputDesktop`.
    pub engine_input_desktop: bool,
    /// `PausePerformance`: at most 25 characters, never empty.
    pub pause_performance: String,
    /// `PerformanceCounter`.
    pub performance_counter: bool,
    /// `SleepPerformance`: at most 25 characters, never empty.
    pub sleep_performance: String,
    /// `UpdateModuleType`: at most 25 characters, never empty.
    pub update_module_type: String,
    /// `UpdateServerType`: at most 25 characters, never empty.
    pub update_server_type: String,
    /// `BackgroundStretch`: at most 25 characters, never empty.
    pub background_stretch: String,
    /// `CommunicationType`: at most 25 characters, never empty.
    pub communication_type: String,
    /// `DisplayScreenType`: at most 25 characters, never empty.
    pub display_screen_type: String,
    /// `EngineApplication`: at most 25 characters, never empty.
    pub engine_application: String,
    /// `EngineVolumeDesktop`.
    pub engine_volume_desktop: bool,
    /// `ManufacturerBrand`: at most 250 characters, never empty.
    pub manufacturer_brand: String,
    /// `MemoryPerformance`: at most 25 characters, never empty.
    pub memory_performance: String,
    /// `RemotePerformance`: at most 25 characters, never empty.
    pub remote_performance: String,
    /// `UpdateChannelType`: at most 25 characters, never empty.
    pub update_channel_type: String,
    /// `BatteryPerformance`: at most 25 characters, never empty.
    pub battery_performance: String,
    /// `ConsolePerformance`: at most 25 characters, never empty.
    pub console_performance: String,
    /// `CyclingTransitionTime`: 1 to 99999.
    pub cycling_transition_time: i32,
    /// `GraphicPerformance`: at most 25 characters, never empty.
    pub graphic_performance: String,
    /// `LibraryDeleteConfirm`.
    pub library_delete_confirm: bool,
    /// `LibraryDeleteCorrupt`.
    pub library_delete_corrupt: bool,
    /// `NetworkPerformance`: at most 25 characters, never empty.
    pub network_performance: String,
    /// `SessionPerformance`: at most 25 characters, never empty.
    pub session_performance: String,
    /// `VirtualPerformance`: at most 25 characters, never empty.
    pub virtual_performance: String,
    /// `ProcessArchitecture`: at most 10 characters, never empty.
    pub process_architecture: String,
    /// `UpdateExtensionType`: at most 25 characters, never empty.
    pub update_extension_type: String,
    /// `AdvertisingMenuVisible`.
    pub advertising_menu_visible: bool,
    /// `OperatingSystemBuild`: at most 25 characters, never empty.
    pub operating_system_build: String,
    /// `ProcessorPerformance`: at most 25 characters, never empty.
    pub processor_performance: String,
    /// `VolumeSilentSensitivity`: 1 to 10.
    pub volume_silent_sensitivity: i32,
    /// `CyclingTransitionType`: at most 25 characters, never empty.
    pub cycling_transition_type: String,
    /// `FullScreenPerformance`: at most 25 characters, never empty.
    pub full_screen_performance: String,
    /// `ProcessorArchitecture`: at most 10 characters, never empty.
    pub processor_architecture: String,
    /// `ScreenSaverPerformance`: at most 25 characters, never empty.
    pub screen_saver_performance: String,
    /// `BatterySaverPerformance`: at most 25 characters, never empty.
    pub battery_saver_performance: String,
    /// `OperatingSystemArchitecture`: at most 25 characters, never empty.
    pub operating_system_architecture: String,
}

impl std::fmt::Debug for AnalyticTelemetry {
    /// Shows no value: the payload describes the person's computer and settings, and nothing here logs it.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("AnalyticTelemetry").finish_non_exhaustive()
    }
}

impl AnalyticTelemetry {
    /// The texts in payload order: the JSON name, the value, the most characters the server accepts and whether it must not be empty.
    fn texts(&self) -> [(&'static str, &str, usize, bool); 60] {
        [
            ("UserName", &self.user_name, 250, true),
            ("EngineGif", &self.engine_gif, 25, true),
            ("EngineUrl", &self.engine_url, 25, true),
            ("EngineWeb", &self.engine_web, 25, true),
            ("ThemeType", &self.theme_type, 25, true),
            ("AppVersion", &self.app_version, 15, true),
            ("CultureCode", &self.culture_code, 2, true),
            ("CultureName", &self.culture_name, 10, true),
            ("DeviceModel", &self.device_model, 250, true),
            ("EngineVideo", &self.engine_video, 25, true),
            ("StretchType", &self.stretch_type, 25, true),
            ("AppFramework", &self.app_framework, 25, true),
            ("EngineYouTube", &self.engine_you_tube, 25, true),
            ("CultureDisplay", &self.culture_display, 100, true),
            ("GraphicAdapter", &self.graphic_adapter, 250, false),
            ("NetworkAdapter", &self.network_adapter, 250, false),
            ("UpdateAutoType", &self.update_auto_type, 25, true),
            ("UserIdentifier", &self.user_identifier, 100, true),
            ("AppArchitecture", &self.app_architecture, 10, true),
            ("BackgroundImage", &self.background_image, 4096, false),
            ("EngineInputType", &self.engine_input_type, 25, true),
            ("GraphicAdapters", &self.graphic_adapters, 10240, false),
            ("InputModuleType", &self.input_module_type, 25, true),
            ("LibraryLocation", &self.library_location, 4096, true),
            ("LockPerformance", &self.lock_performance, 25, true),
            ("NetworkAdapters", &self.network_adapters, 10240, false),
            ("OperatingSystem", &self.operating_system, 50, true),
            ("StoreServerType", &self.store_server_type, 25, true),
            ("UserIdentifying", &self.user_identifying, 100, true),
            ("DeviceProcessors", &self.device_processors, 10240, true),
            ("EngineScreenType", &self.engine_screen_type, 25, true),
            ("FocusPerformance", &self.focus_performance, 25, true),
            ("PausePerformance", &self.pause_performance, 25, true),
            ("SleepPerformance", &self.sleep_performance, 25, true),
            ("UpdateModuleType", &self.update_module_type, 25, true),
            ("UpdateServerType", &self.update_server_type, 25, true),
            ("BackgroundStretch", &self.background_stretch, 25, true),
            ("CommunicationType", &self.communication_type, 25, true),
            ("DisplayScreenType", &self.display_screen_type, 25, true),
            ("EngineApplication", &self.engine_application, 25, true),
            ("ManufacturerBrand", &self.manufacturer_brand, 250, true),
            ("MemoryPerformance", &self.memory_performance, 25, true),
            ("RemotePerformance", &self.remote_performance, 25, true),
            ("UpdateChannelType", &self.update_channel_type, 25, true),
            ("BatteryPerformance", &self.battery_performance, 25, true),
            ("ConsolePerformance", &self.console_performance, 25, true),
            ("GraphicPerformance", &self.graphic_performance, 25, true),
            ("NetworkPerformance", &self.network_performance, 25, true),
            ("SessionPerformance", &self.session_performance, 25, true),
            ("VirtualPerformance", &self.virtual_performance, 25, true),
            ("ProcessArchitecture", &self.process_architecture, 10, true),
            ("UpdateExtensionType", &self.update_extension_type, 25, true),
            ("OperatingSystemBuild", &self.operating_system_build, 25, true),
            ("ProcessorPerformance", &self.processor_performance, 25, true),
            ("CyclingTransitionType", &self.cycling_transition_type, 25, true),
            ("FullScreenPerformance", &self.full_screen_performance, 25, true),
            ("ProcessorArchitecture", &self.processor_architecture, 10, true),
            ("ScreenSaverPerformance", &self.screen_saver_performance, 25, true),
            ("BatterySaverPerformance", &self.battery_saver_performance, 25, true),
            (
                "OperatingSystemArchitecture",
                &self.operating_system_architecture,
                25,
                true,
            ),
        ]
    }

    /// The numbers in payload order: the JSON name, the value and the range the server accepts.
    fn numbers(&self) -> [(&'static str, i64, i64, i64); 13] {
        [
            ("RunStartup", i64::from(self.run_startup), 0, i64::MAX),
            ("TotalMemory", self.total_memory, 0, i64::MAX),
            ("DeveloperPort", i64::from(self.developer_port), 0, 65535),
            ("NumberOfCores", i64::from(self.number_of_cores), 0, i64::MAX),
            ("StoreDuration", i64::from(self.store_duration), 1, 24),
            ("StorePagination", i64::from(self.store_pagination), 1, 100),
            ("WallpaperVolume", i64::from(self.wallpaper_volume), 0, 100),
            ("AdvertisingDelay", i64::from(self.advertising_delay), 30, 720),
            ("BackgroundOpacity", i64::from(self.background_opacity), 0, 100),
            ("LibraryPagination", i64::from(self.library_pagination), 1, 100),
            ("NumberOfProcessors", i64::from(self.number_of_processors), 0, i64::MAX),
            (
                "CyclingTransitionTime",
                i64::from(self.cycling_transition_time),
                1,
                99999,
            ),
            (
                "VolumeSilentSensitivity",
                i64::from(self.volume_silent_sensitivity),
                1,
                10,
            ),
        ]
    }

    /// Checks what the server's `AnalyticTelemetryController` checks: each required text is not empty, each text is at most its
    /// length (UTF-16 code units, as C# counts) and each number is in its range.
    ///
    /// # Errors
    ///
    /// The JSON name of the first field the server would refuse; never its value.
    pub fn validate(&self) -> Result<(), &'static str> {
        if let Some((name, ..)) = self
            .texts()
            .into_iter()
            .find(|(_, value, _, required)| *required && value.is_empty())
        {
            return Err(name);
        }
        if let Some((name, ..)) = self
            .texts()
            .into_iter()
            .find(|(_, value, limit, _)| value.encode_utf16().count() > *limit)
        {
            return Err(name);
        }
        match self
            .numbers()
            .into_iter()
            .find(|(_, value, min, max)| value < min || value > max)
        {
            Some((name, ..)) => Err(name),
            None => Ok(()),
        }
    }
}

/// Why an Analytic post did not succeed: the same cases as the Download post's.
pub type AnalyticPostError = DownloadPostError;

/// Sends the Analytic post to `<base>/v8/Telemetry/Analytic/<guid>` and returns the status the server answered. The post is validated
/// first and never tried again here (the module decides about a retry); the all-zero GUID, which the server refuses, is never sent.
///
/// # Errors
///
/// [`DownloadPostError::NotSent`] before any request, or [`DownloadPostError::Http`] with the request's error.
pub fn post_analytic(
    client: &Client,
    base: &str,
    guid: &str,
    payload: &AnalyticTelemetry,
) -> Result<u16, AnalyticPostError> {
    if guid == ZERO_GUID || !is_guid_text(guid) {
        return Err(DownloadPostError::NotSent("identity"));
    }
    payload.validate().map_err(DownloadPostError::NotSent)?;
    send(client, base, "Analytic", guid, payload)
}

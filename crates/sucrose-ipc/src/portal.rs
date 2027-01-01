//! The messages the service and the Portal exchange (D-009, D-033).
//!
//! The Portal speaks over the same endpoint as the renderers, announced by [`ToService::PortalHello`]. Like the
//! renderer protocol these enums are **append-only**: postcard encodes a variant by its index, so a variant is only
//! ever added at the end, never inserted, reordered or removed. [`PORTAL_PROTOCOL_VERSION`] is bumped only for a change
//! appending cannot express. The Portal never reads the settings file: it gets a [`PortalSettings`] view in
//! [`PortalEvent::Welcome`] and the changes after it (D-11).
//!
//! [`ToService::PortalHello`]: crate::protocol::ToService::PortalHello

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sucrose_core::{
    archive::CompatibilityType,
    author::FieldError,
    guard::GuardRefusal,
    settings::{
        Backdrop, CycleMonitorType, DisplayScreenType, EngineType, FullScreenAction, FullScreenScope, InputModuleType,
        InputType, PauseKind, RuleCondition, ScreenArea, SortKind, SortMode, Stretch, ThemeMode, TransitionCycleType,
        UpdateAutoType, UpdateChannelType, UpdateExtensionType,
    },
    theme::{LocalizedText, WallpaperType},
};

/// Version of the Portal protocol, sent in `PortalHello` so the service can refuse a Portal it cannot talk to.
pub const PORTAL_PROTOCOL_VERSION: u16 = 23;

/// The longest path text, in bytes, the service accepts from a Portal and puts into a message it sends. It keeps the
/// largest possible [`PortalEvent::Welcome`] far below [`crate::frame::MAX_FRAME`].
pub const MAX_PATH_TEXT: usize = 4096;

/// The most monitors [`RuntimeState::displays`] lists (connected ones and stored assignments of monitors that are not
/// connected); the same number as the assignments the settings keep.
pub const MAX_DISPLAYS: usize = 64;

/// The longest text, in bytes, of one field of a [`DisplayView`] (a device path, a device name, a theme folder). The
/// service cuts longer text, which keeps the largest [`RuntimeState`] below the frame limit; real device paths are
/// shorter.
pub const MAX_DISPLAY_TEXT: usize = 128;

/// A page of the Portal that can be opened directly.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalPage {
    /// The theme library.
    Library,
    /// The general settings.
    General,
    /// The personalization settings.
    Personal,
    /// The wallpaper settings: the engine per wallpaper type and the other wallpaper rows.
    Wallpaper,
    /// The other settings: the Developer group in this phase.
    Other,
    /// The performance rules (`PerformanceSetting`, PERF-01). Appended after [`PortalPage::Other`].
    Performance,
    /// The System page (`SystemSetting`, UI-04 Round D part): the log bundle and the clears. Appended after [`PortalPage::Performance`].
    System,
    /// The Update window (`UpdateWindow`, Round E, SVC-03): not a page of the Portal window but its own dialog or compact window. Asked
    /// for in a `PortalHello` it makes an open Portal show the dialog and a new process the compact window. Appended after
    /// [`PortalPage::System`] (protocol 18).
    Update,
}

/// What a launcher asks of the service (the first message of a connection that is neither a renderer nor a Portal).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// Open the Portal, on a page when given.
    OpenPortal {
        /// The page to show.
        page: Option<PortalPage>,
    },
    /// The launcher was given the right to bring a window to the front and passes it on.
    ForegroundGranted {
        /// The page to show.
        page: Option<PortalPage>,
    },
    /// Sent by the setup at its Closing stage: the service closes every Sucrose application as Close Applications does, so the setup
    /// can swap the program folder, as the legacy Bundle closed Sucrose itself (05-103). Appended after [`Launch::ForegroundGranted`].
    CloseForUpdate,
    /// Sent by `sucrose --login` on macOS to a service that runs already: the start entry ran (D-079). It is not
    /// answered. Appended after [`Launch::CloseForUpdate`].
    LoginStart,
}

/// The service's answer to a [`Launch`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum LaunchReply {
    /// The Portal was started.
    Opened,
    /// A Portal already runs; it was asked to focus.
    PortalRunning {
        /// Process id of that Portal.
        pid: u32,
    },
    /// The request was refused.
    Refused {
        /// One sentence saying why.
        reason: String,
    },
    /// The service is closing for the setup ([`Launch::CloseForUpdate`]). Appended after [`LaunchReply::Refused`] (05-103).
    Closing,
}

/// Messages from the Portal to the service, after its `PortalHello`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum PortalRequest {
    /// Make the theme in this library folder the wallpaper.
    Use {
        /// Folder name of the theme inside the library.
        folder: String,
    },
    /// Change one setting.
    Change(SettingChange),
    /// Set how Sucrose starts with the OS.
    SetStartup(StartupMode),
    /// Read the startup state again.
    RefreshStartup,
    /// Run the library maintenance (showcase copy, corrupt themes).
    MaintainLibrary,
    /// Move the library to another folder.
    MoveLibrary {
        /// The absolute path of the new folder.
        destination: String,
    },
    /// Look at the engines again and send the report.
    DetectEngines,
    /// "Don't remind me for a day" on the fallback toast of this engine: the service stores the time until which the
    /// toast stays quiet (D-16). Only the engines with a Warehouse field (CEF, WebView2) store anything.
    SnoozeFallback {
        /// The engine the settings ask for and that is not available.
        engine: EngineType,
    },
    /// Ask for the command line switches of a web engine: the stored ones, the ones Sucrose adds itself and the legacy
    /// defaults. The answer is [`PortalEvent::Arguments`].
    GetArguments {
        /// The web engine whose switches are wanted.
        engine: EngineType,
    },
    /// Restart the running wallpapers that play on one of these engines, so a saved setting that is read when a wallpaper
    /// starts applies now (the "Restart now" of the restart prompt). Wallpapers on other engines are left alone.
    RestartWallpapers {
        /// The engines whose wallpapers restart.
        engines: Vec<EngineType>,
    },
    /// Open the developer tools (DevTools) of the web wallpaper that plays on this monitor: the Portal's Open DevTools
    /// button (D-13). The service routes it to that monitor's renderer only when it plays on a web engine; the answer is
    /// [`PortalEvent::DevToolsResult`]. Nothing else ever opens DevTools.
    OpenDevTools {
        /// The device name of the monitor, as in [`RuntimeState::running_engines`].
        monitor: String,
    },
    /// The user confirmed the install dialog: download the Microsoft installer of this prerequisite, check that it is
    /// signed by Microsoft, run it and look again (D-15). The service reports every stage as
    /// [`PortalEvent::InstallProgress`]. Nothing is downloaded before this request.
    InstallPrerequisite {
        /// The part to install.
        prerequisite: PrerequisiteView,
    },
    /// Stop the running download ("Stop Download"). Once the installer has started it cannot be stopped from here.
    CancelInstall,
    /// Remove the wallpaper of one monitor (D-07): its entry leaves the stored assignments and its renderer closes,
    /// leaving the Windows wallpaper there; the other monitors play on. `None` stops the single wallpaper of Span and
    /// Duplicate. Never deletes a theme or a file. Appended after [`PortalRequest::CancelInstall`].
    RemoveWallpaper {
        /// The stable id of the monitor ([`DisplayView::monitor_id`]), or `None` for the single wallpaper.
        monitor_id: Option<String>,
    },
    /// Open the properties of the theme in this library folder in the editor: the service answers with
    /// [`PortalEvent::Properties`] and its [`PortalEvent::PropertiesBlob`] chunks, or [`PortalEvent::PropertiesFailed`].
    /// Appended after [`PortalRequest::RemoveWallpaper`].
    OpenProperties {
        /// Folder name of the theme inside the library.
        folder: String,
    },
    /// One property of the open theme changed in the editor (PROP-02). The service checks the key and the control type
    /// against its working copy, clamps the value, saves the working copy and tells the theme's renderers.
    ChangeProperty {
        /// Folder name of the theme inside the library.
        folder: String,
        /// The property name, the key in the property list.
        key: String,
        /// The control as its legacy JSON object text, at most [`MAX_PROPERTY_CONTROL`] bytes.
        control: String,
    },
    /// The editor of this theme closed: the service writes the working copy now instead of waiting for its timer.
    CloseProperties {
        /// Folder name of the theme inside the library.
        folder: String,
    },
    /// Restore Default of the editor: the theme's source replaces the working copy at once (no question), a running
    /// wallpaper gets every value as a live change and the editor gets the document again. Appended after
    /// [`PortalRequest::CloseProperties`].
    RestoreProperties {
        /// Folder name of the theme inside the library.
        folder: String,
    },
    /// Delete Copy of the editor, after its confirmation: the theme's renderers close, the working copy under the
    /// service's data folder is deleted and created again from the source, and the renderers start again. Never touches
    /// the source file or the C# copy. The answer is the document again ([`PortalEvent::Properties`]).
    DeletePropertyCopy {
        /// Folder name of the theme inside the library.
        folder: String,
    },
    /// Add a file to a filedropdown: the service copies `path` into the control's folder inside the theme after the legacy
    /// access and lock checks and answers with [`PortalEvent::PropertyFileResult`].
    AddPropertyFile {
        /// Folder name of the theme inside the library.
        folder: String,
        /// The property name of the filedropdown.
        key: String,
        /// The absolute path of the file the user picked, at most [`MAX_PATH_TEXT`] bytes.
        path: String,
    },
    /// Delete a file a filedropdown lists from the theme's folder, after the editor's confirmation. The answer is
    /// [`PortalEvent::PropertyFileResult`].
    DeletePropertyFile {
        /// Folder name of the theme inside the library.
        folder: String,
        /// The property name of the filedropdown.
        key: String,
        /// The plain file name as the control lists it.
        file: String,
    },
    /// The editor window closed: every open working copy is written now. Appended after
    /// [`PortalRequest::DeletePropertyFile`].
    EditorClosed,
    /// Ask for the graphics and network adapters of the machine and the ones that are measured (the Performance page's
    /// adapter lists). The answer is [`PortalEvent::Adapters`]. Appended after [`PortalRequest::EditorClosed`].
    GetAdapters,
    /// Ask whether the desktop icons are shown now (the Wallpaper page's Hide desktop icons row, DESK-08). The answer is
    /// [`PortalEvent::DesktopIcons`]; nothing is changed. Appended after [`PortalRequest::GetAdapters`].
    GetDesktopIcons,
    /// Show (`true`) or hide (`false`) the desktop icons. The state is the OS's and is never stored; the answer is
    /// [`PortalEvent::DesktopIcons`] with the state read back. Appended after [`PortalRequest::GetDesktopIcons`].
    SetDesktopIcons(bool),
    /// Read the store index again (Round B, STOR-01, STOR-02): the service fetches `Store.json` and `Pattern.json` into its
    /// `Cache/Store` unless they are fresh, and answers [`PortalEvent::StoreIndex`] to every request, also to ones that
    /// arrive while a fetch runs. The Portal makes no store request itself. Appended after
    /// [`PortalRequest::SetDesktopIcons`].
    StoreRefresh,
    /// Fill the cache folders of these store cards (`SucroseInfo.json` and the cover) unless they are fresh. At most
    /// [`MAX_STORE_CARDS`] cards are taken from one request (the rest are cut); each card is answered with
    /// [`PortalEvent::StoreCard`]. Appended after [`PortalRequest::StoreRefresh`].
    StoreCards {
        /// The cards, as the Portal shows them.
        cards: Vec<StoreCardRef>,
    },
    /// Fetch the hover preview of one store card into `Cache/Store/Temporary` unless a fresh one is there (Round B, STOR-03).
    /// One preview is fetched at a time and a newer request replaces one that still waits; the answer is
    /// [`PortalEvent::StorePreview`] for the request that was fetched. Appended after [`PortalRequest::StoreCards`].
    StorePreview {
        /// The card whose preview is wanted.
        card: StoreCardRef,
    },
    /// Install this store theme into the library (Round B, STOR-04): the service lists its folder on Soferity, downloads it
    /// into `Cache/Store/Temporary/<key>`, stages it as `<library>/<key>.tmp`, checks it, marks it and renames it, and answers
    /// with [`PortalEvent::StoreInstall`] stages. A card that is being installed is not installed twice. Appended after
    /// [`PortalRequest::StorePreview`].
    StoreInstall {
        /// The card to install.
        card: StoreCardRef,
    },
    /// A search on the Library or the Store page settled (Round B, SVC-06, D-32): the box has not changed for the debounce and
    /// its trimmed text is not empty. The service sends the legacy Search post only while `General.TelemetryData` is on and
    /// otherwise drops the request; nothing answers it. The text is never logged. Appended after
    /// [`PortalRequest::StoreInstall`].
    Searched {
        /// The page the text was typed on.
        page: SearchPageView,
        /// The text as typed, trimmed (the box takes at most 20 characters).
        query: String,
    },
    /// Report a store theme to Soferity (Round B, STOR-05, D-020): the service asks the server whether this identity may report
    /// (`GET /v8/Optional/Report/Check/<guid>`), then posts the legacy report, and tells the dialog each step with
    /// [`PortalEvent::Report`]. One report runs at a time; a request while one runs is refused and logged. It is sent only on the
    /// person's click on Send Report. The email and the notes are the person's own words: never log them (log `kind()` only).
    /// Appended after [`PortalRequest::Searched`].
    ReportTheme {
        /// The card of the reported theme.
        card: StoreCardRef,
        /// The reason the person chose.
        reason: ReportReasonView,
        /// The contact email the person gave.
        email: String,
        /// The notes the person wrote.
        notes: String,
    },
    /// Delete a theme of the library (Round C, THEM-03, D-27): the service checks that `folder` is one plain folder name of the
    /// library (not a staging folder, not a link) and that the theme is not the one that is selected and running, then its theme
    /// worker moves the folder to the recycle bin or trash and deletes the theme's property files. The answer is
    /// [`PortalEvent::ThemeDeleted`]. Appended after [`PortalRequest::ReportTheme`].
    DeleteTheme {
        /// The theme's folder name in the library (never a path).
        folder: String,
    },
    /// Import the theme archives at these absolute paths (Round C, THEM-04, FMT-04), in the order given: the service's theme
    /// worker checks each with the legacy archive check, extracts it into a staging folder of the library and renames it. At
    /// most [`MAX_IMPORT_FILES`] paths are taken (the rest are cut and logged); a path that is not absolute, is longer than
    /// [`MAX_PATH_TEXT`] bytes or is not a regular file is answered as not found. Each file is answered with
    /// [`PortalEvent::ImportRow`] and the run ends with [`PortalEvent::ImportDone`]. A request is one frame
    /// ([`crate::frame::MAX_FRAME`]), so the sender splits a long list. Appended after [`PortalRequest::DeleteTheme`].
    ImportThemes {
        /// The absolute paths of the archives, in the order they are imported.
        paths: Vec<String>,
    },
    /// Create a theme in the library (Round C, THEM-01): the service's theme worker checks the fields again with the legacy
    /// rules ([`sucrose_core::author::validate_fields`]; the Portal's own check is not trusted), builds the theme in
    /// `<key>.tmp`, checks it and renames it. The answers are [`PortalEvent::CreateProgress`], in the order of
    /// [`CreateStageView`]. Appended after [`PortalRequest::ImportThemes`].
    CreateTheme(CreateThemeView),
    /// Stop the create that is running or waiting (Round C, THEM-01, Stop Creating): the theme worker stops between its steps and
    /// inside a copy or the preview encoding, removes the staging folder and answers [`CreateStageView::Cancelled`]. A create that
    /// already finished is not affected and nothing is answered. Appended after [`PortalRequest::CreateTheme`].
    CancelCreate,
    /// Save the edited texts of a theme of the library (Round C, THEM-02): the service's theme worker checks the folder name and the
    /// fields again with the legacy rules ([`sucrose_core::author::validate_fields`] and
    /// [`sucrose_core::author::validate_localization`]), replaces those fields of the theme's `SucroseInfo.json`, raises its
    /// `Version` with the legacy step and writes the file through a temporary file and a rename. Nothing else of the file changes
    /// and a theme that plays is not restarted. The answer is [`PortalEvent::ThemeSaved`]. The texts are the person's own words:
    /// log `kind()` only. Appended after [`PortalRequest::CancelCreate`].
    SaveTheme {
        /// The theme's folder name in the library (never a path).
        folder: String,
        /// What the Edit Theme dialog holds.
        edit: ThemeEditView,
    },
    /// Export a theme of the library as a `.zip` the legacy app imports (Round C, THEM-05): the service's theme worker refuses a
    /// theme that carries `SucrosePremium.json`, refuses a `destination` that is not an absolute path (or lies inside the theme's own
    /// folder), and writes the theme's files at the root of the archive through `<destination>.part` and a rename, so the chosen path
    /// never holds half a file. The answer is [`PortalEvent::ExportResult`]. The destination is the path the person chose in the save
    /// dialog and is never logged. Appended after [`PortalRequest::SaveTheme`].
    ExportTheme {
        /// The theme's folder name in the library (never a path).
        folder: String,
        /// The absolute path of the archive, at most [`MAX_PATH_TEXT`] bytes.
        destination: String,
    },
    /// Publish a theme of the library in the Soferity store (Round C, THEM-05): the service's theme worker runs the legacy steps of the
    /// Theme Sharing dialog in order and answers each as a [`PortalEvent::Publish`]: the daily limit check, the archive in the temp folder,
    /// its size (90 MiB), its integrity check and the upload to `category`. A theme that carries `SucroseStore.json` or
    /// `SucrosePremium.json` is refused ([`PublishStageView::Blocked`]), a `category` of 0 or more than 100 characters, or with a `/`, is
    /// refused ([`PublishStageView::Failed`]), and a publish that is already queued or running refuses a second one (nothing is answered,
    /// so the first one's stages keep their place). The temporary archive is deleted at the end in every case. Only the Publish Theme
    /// button sends it; nothing retries it. The theme's title, author and contact are never logged. Appended after
    /// [`PortalRequest::ExportTheme`].
    PublishTheme {
        /// The theme's folder name in the library (never a path).
        folder: String,
        /// The store category the theme goes to: a key of the store index (at most 100 characters, no `/`).
        category: String,
    },
    /// Stop Upload (Round C, THEM-05): the publish that runs or waits ends at its next check with [`PublishStageView::Cancelled`] and its
    /// temporary archive is deleted. A publish that already ended is not affected and nothing is answered. Appended after
    /// [`PortalRequest::PublishTheme`].
    CancelPublish,
    /// Make a new random installation ID (Round D, D-43): the service stores it as `General.InstallationId` and tells the Portal
    /// with [`PortalEvent::Settings`]; the old ID is gone and the next request carries the new one. Appended
    /// after [`PortalRequest::CancelPublish`].
    NewInstallationId,
    /// Bundle the logs and the settings into one zip at `path` (Round D, SVC-07): the service's system worker writes the `Log` and
    /// `Setting` folders of the data folder under those two names, without any `Objectionable.json`, through `<path>.tmp` and a
    /// rename, and answers [`PortalEvent::System`]. A `path` that is not absolute or exceeds [`MAX_PATH_TEXT`] bytes is refused
    /// (`Failed(Other)`) before anything is written. The path is the person's own choice in a save dialog and is never logged.
    /// Appended after [`PortalRequest::NewInstallationId`].
    CreateLogBundle {
        /// The absolute path of the zip, at most [`MAX_PATH_TEXT`] bytes.
        path: String,
    },
    /// Delete the log files of the `Log` folder except those the running Sucrose processes write now (Round D, SVC-07): the answer
    /// is a [`PortalEvent::System`] with the bytes freed. Appended after [`PortalRequest::CreateLogBundle`].
    ClearLogs,
    /// Dismiss Notice (Round D, SVC-05, D-31): the notice of this kind is cleared and the tray tooltip loses its line; the service answers
    /// with [`PortalEvent::Notices`]. Dismissing the renderer notice dismisses every monitor of it. Appended after
    /// [`PortalRequest::ClearLogs`].
    DismissNotice(NoticeKindView),
    /// Start Wallpaper Again (Round D, SVC-05, D-31): the wallpaper of every monitor of the renderer notice is started with a fresh
    /// restart budget and the renderer notice is cleared; the service answers with [`PortalEvent::Notices`]. Appended after
    /// [`PortalRequest::DismissNotice`].
    StartWallpaperAgain,
    /// Back up the settings and the customizations into one zip at `path` (Round D, SVC-08, D-28): the service's system worker writes
    /// `Setting/Sucrose.json` and the `Properties` folder of the data folder (no web data, no library) through `<path>.tmp` and a
    /// rename, and answers [`PortalEvent::System`] with [`SystemActionView::Backup`]. A `path` that is not absolute or exceeds
    /// [`MAX_PATH_TEXT`] bytes is refused (`Failed(Other)`) before anything is written; it is never logged. Appended after
    /// [`PortalRequest::StartWallpaperAgain`].
    BackUpSettings {
        /// The absolute path of the zip, at most [`MAX_PATH_TEXT`] bytes.
        path: String,
    },
    /// Restore the settings from a backup zip or from a classic C# backup folder (Round D, SVC-08, D-28). Everything is read and checked
    /// first; a backup that is refused changes nothing and is answered [`SystemFailureView::Newer`] or
    /// [`SystemFailureView::Unusable`]. A restore that is applied is answered [`SystemOutcomeView::Done`] and followed by a
    /// [`PortalEvent::Settings`] with the whole new view. A restore during a library move or while another system job runs is
    /// answered [`SystemFailureView::Busy`]. Appended after [`PortalRequest::BackUpSettings`].
    RestoreSettings(RestoreSourceView),
    /// Reset every setting to the legacy defaults (Round D, SVC-08, D-29): the installation ID stays, the consent answer is cleared and
    /// the previous file is kept as `Sucrose.json.bak`. Answered like [`PortalRequest::RestoreSettings`]. Appended after
    /// [`PortalRequest::RestoreSettings`].
    ResetSettings,
    /// Clear Cache (Round D, SVC-08, D-30): the service stops the wallpapers, deletes everything inside `<data>/Cache` (the web data in
    /// `<data>/Web` and the working copies in `<data>/Properties` are outside it and stay), starts the wallpapers again and answers
    /// [`PortalEvent::System`] with [`SystemActionView::ClearCache`] and the bytes freed. Answered [`SystemFailureView::Busy`] while
    /// the store worker, the theme worker, another system job or a library move holds work. Appended after
    /// [`PortalRequest::ResetSettings`].
    ClearCache,
    /// Clear Store Cache (Round D, SVC-08, D-30): everything inside `<data>/Cache/Store` is deleted (installed store themes stay in the
    /// library) and the answer is a [`PortalEvent::System`] with [`SystemActionView::ClearStore`] and the bytes freed. Busy as
    /// [`PortalRequest::ClearCache`]. Appended after [`PortalRequest::ClearCache`].
    ClearStore,
    /// Clear Library (Round D, SVC-08, D-30): the service stops the wallpapers, empties `Library.Selected` and every
    /// `Engine.DisplayAssignments` theme, moves every theme folder of the library to the recycle bin, deletes the themes' `Properties`
    /// copies (D-27) and answers [`PortalEvent::System`] with [`SystemActionView::ClearLibrary`], whose `bytes` is the number of
    /// themes moved. Busy as [`PortalRequest::ClearCache`]; the Portal asks the person first. Appended after
    /// [`PortalRequest::ClearStore`].
    ClearLibrary,
    /// The sizes the System page shows (Round D, SVC-08): answered with [`PortalEvent::SystemSizes`]. The Portal asks every 3 s while
    /// the System page is visible; a request that finds a sizes job queued or running is answered by that job. Appended after
    /// [`PortalRequest::ClearLibrary`].
    GetSystemSizes,
    /// Check for Updates (Round E, SVC-03): the service starts its update module (D-008), which saves `Update.Time`, sends the
    /// Update post when the person allowed statistics, reads the release list and answers with [`PortalEvent::UpdateState`]. A check
    /// that runs is not started twice. Appended after [`PortalRequest::GetSystemSizes`] (protocol 18).
    CheckForUpdates,
    /// Stop the update download (Round E, SVC-03): the download of the check that runs ends and the check reports
    /// [`UpdateFailure::Stopped`]; with no check running it does nothing. Appended after [`PortalRequest::CheckForUpdates`]
    /// (protocol 18, no bump).
    StopUpdate,
    /// Ask for the lock screen's state (Round F, DESK-10): the service reads the installed state without elevation and answers with
    /// [`PortalEvent::LockScreen`]. Nothing is changed. Appended after [`PortalRequest::StopUpdate`] (protocol 19).
    GetLockScreen,
    /// Apply a lock screen choice (Round F, DESK-10, D-18): the service resolves the theme (or the desktop's with Sync), serves its
    /// file to the elevated helper behind one prompt and reports [`PortalEvent::LockScreenProgress`] and, when it ends,
    /// [`PortalEvent::LockScreenApplied`] and a fresh [`PortalEvent::LockScreen`]. One Apply runs at a time: a second is answered
    /// [`LockApplyOutcome::Busy`]. Appended after [`PortalRequest::GetLockScreen`] (protocol 19).
    ApplyLockScreen(LockScreenChoice),
    /// Ask the service to look at the OS's permissions again (06-61), which the Portal does when its window becomes
    /// active. A change comes back as [`PortalEvent::Permissions`]; without one there is no answer. Appended after
    /// [`PortalRequest::ApplyLockScreen`] (protocol 21).
    ReadPermissions,
    /// The person pressed the button that asks for Accessibility (D-13), which gives the exact answer to whether the
    /// desktop has the focus: the OS shows its question. Nothing else ever asks for it. A change comes back as
    /// [`PortalEvent::Permissions`]. Appended after [`PortalRequest::ReadPermissions`] (protocol 22).
    AskAccessibility,
}

/// What a [`PortalRequest::RestoreSettings`] reads.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum RestoreSourceView {
    /// A backup zip made by [`PortalRequest::BackUpSettings`]: an absolute path of at most [`MAX_PATH_TEXT`] bytes.
    Zip(String),
    /// A classic C# backup folder of `*.json` files: an absolute path of at most [`MAX_PATH_TEXT`] bytes.
    ClassicFolder(String),
}

/// Which notice a [`PortalRequest::DismissNotice`] clears.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKindView {
    /// The service stopped unexpectedly and was started again.
    Service,
    /// A renderer used up its restart budget.
    Renderer,
}

/// The service crash notice (D-31): the service did not end cleanly last time.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceNoticeView {
    /// Whether a crash report of the service was saved after the last run began (it exists only with error reporting on).
    pub report_saved: bool,
}

/// The notices the service keeps until the user dismisses them (Round D, SVC-05, D-31).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct NoticesView {
    /// The service crash notice, while one is pending.
    pub service: Option<ServiceNoticeView>,
    /// The monitors whose renderer used up its restart budget (3 crashes in 60 s), in the order they gave up; empty when none did.
    pub monitors: Vec<String>,
}

/// What the Edit Theme dialog saves: the fields the legacy edit dialog changed. Every other field of the theme's description stays
/// as it is.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ThemeEditView {
    /// The title of the Default language.
    pub title: String,
    /// The description of the Default language.
    pub description: String,
    /// The author.
    pub author: String,
    /// The contact, an address or a mail.
    pub contact: String,
    /// The tags, in the order typed; none when the field is empty (the legacy edit writes `null` then).
    pub tags: Option<Vec<String>>,
    /// The arguments (Application themes); none when the field is empty.
    pub arguments: Option<String>,
    /// The texts of the other languages, by the upper case code; none when no language has texts.
    pub localization: Option<BTreeMap<String, LocalizedText>>,
}

/// The fields of a theme to create, as the Portal's create dialog collected them.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CreateThemeView {
    /// The type of the theme.
    pub kind: WallpaperType,
    /// The address (Url and YouTube) or the source file (the other types).
    pub source: String,
    /// The absolute path of a picked cover (png, jpg, jpeg, tiff or webp), or none for the default cover.
    pub thumbnail: Option<String>,
    /// The absolute path of a picked preview (gif), or none for the default preview.
    pub preview: Option<String>,
    /// The title.
    pub title: String,
    /// The description.
    pub description: String,
    /// The author.
    pub author: String,
    /// The contact, an address or a mail.
    pub contact: String,
    /// The tags, in the order typed.
    pub tags: Vec<String>,
    /// The arguments (Application themes only).
    pub arguments: Option<String>,
}

/// The most archives one [`PortalRequest::ImportThemes`] imports; the service cuts a longer list.
pub const MAX_IMPORT_FILES: usize = 100;

/// Why a store theme is reported; the order is the legacy `ReportThemeType` order and `tag` is the legacy name the server stores
/// as `RelatedCategory`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportReasonView {
    /// Spam.
    Spam,
    /// Another reason (the default).
    Other,
    /// Nudity.
    Nudity,
    /// Harmful content.
    Harmful,
    /// Violence.
    Violence,
    /// Malicious content.
    Malicious,
    /// Copyright violation.
    CopyrightViolation,
    /// Misleading information.
    MisleadingInformation,
}

impl ReportReasonView {
    /// Every reason in the legacy order.
    pub const ALL: [Self; 8] = [
        Self::Spam,
        Self::Other,
        Self::Nudity,
        Self::Harmful,
        Self::Violence,
        Self::Malicious,
        Self::CopyrightViolation,
        Self::MisleadingInformation,
    ];

    /// The legacy tag: the `ReportThemeType` name, which the report carries as `RelatedCategory`.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Spam => "Spam",
            Self::Other => "Other",
            Self::Nudity => "Nudity",
            Self::Harmful => "Harmful",
            Self::Violence => "Violence",
            Self::Malicious => "Malicious",
            Self::CopyrightViolation => "CopyrightViolation",
            Self::MisleadingInformation => "MisleadingInformation",
        }
    }
}

/// Where a [`PortalRequest::ReportTheme`] is.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportStateView {
    /// The server is asked whether this identity may report now.
    Checking,
    /// The check passed and the report is being sent.
    Sending,
    /// The server took the report.
    Sent,
    /// The check was refused (legacy `Checking.Status`: the person may not report now).
    LimitReached,
    /// The check could not be made (the server answered with something else than a refusal, or the answer was not understood).
    CheckFailed,
    /// The report was not sent or the server refused it; the status is the server's when it answered.
    Failed {
        /// The status the server answered, when it did.
        status: Option<u16>,
    },
    /// The server cannot be reached.
    Offline,
}

/// The page a [`PortalRequest::Searched`] was typed on; the legacy `ActivePage` names are "Library" and "Store".
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchPageView {
    /// The Library page.
    Library,
    /// The Store page.
    Store,
}

impl PortalRequest {
    /// The name of the request's variant and nothing else: the only part of a request a log line may print, because
    /// a request can carry a secret (a passwordbox value inside [`PortalRequest::ChangeProperty`]).
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Use { .. } => "Use",
            Self::Change(..) => "Change",
            Self::SetStartup(..) => "SetStartup",
            Self::RefreshStartup => "RefreshStartup",
            Self::MaintainLibrary => "MaintainLibrary",
            Self::MoveLibrary { .. } => "MoveLibrary",
            Self::DetectEngines => "DetectEngines",
            Self::SnoozeFallback { .. } => "SnoozeFallback",
            Self::GetArguments { .. } => "GetArguments",
            Self::RestartWallpapers { .. } => "RestartWallpapers",
            Self::OpenDevTools { .. } => "OpenDevTools",
            Self::InstallPrerequisite { .. } => "InstallPrerequisite",
            Self::CancelInstall => "CancelInstall",
            Self::RemoveWallpaper { .. } => "RemoveWallpaper",
            Self::OpenProperties { .. } => "OpenProperties",
            Self::ChangeProperty { .. } => "ChangeProperty",
            Self::CloseProperties { .. } => "CloseProperties",
            Self::RestoreProperties { .. } => "RestoreProperties",
            Self::DeletePropertyCopy { .. } => "DeletePropertyCopy",
            Self::AddPropertyFile { .. } => "AddPropertyFile",
            Self::DeletePropertyFile { .. } => "DeletePropertyFile",
            Self::EditorClosed => "EditorClosed",
            Self::GetAdapters => "GetAdapters",
            Self::GetDesktopIcons => "GetDesktopIcons",
            Self::SetDesktopIcons(..) => "SetDesktopIcons",
            Self::StoreRefresh => "StoreRefresh",
            Self::StoreCards { .. } => "StoreCards",
            Self::StorePreview { .. } => "StorePreview",
            Self::StoreInstall { .. } => "StoreInstall",
            Self::Searched { .. } => "Searched",
            Self::ReportTheme { .. } => "ReportTheme",
            Self::DeleteTheme { .. } => "DeleteTheme",
            Self::ImportThemes { .. } => "ImportThemes",
            Self::CreateTheme(..) => "CreateTheme",
            Self::CancelCreate => "CancelCreate",
            Self::SaveTheme { .. } => "SaveTheme",
            Self::ExportTheme { .. } => "ExportTheme",
            Self::PublishTheme { .. } => "PublishTheme",
            Self::CancelPublish => "CancelPublish",
            Self::NewInstallationId => "NewInstallationId",
            Self::CreateLogBundle { .. } => "CreateLogBundle",
            Self::ClearLogs => "ClearLogs",
            Self::DismissNotice(..) => "DismissNotice",
            Self::StartWallpaperAgain => "StartWallpaperAgain",
            Self::BackUpSettings { .. } => "BackUpSettings",
            Self::RestoreSettings(..) => "RestoreSettings",
            Self::ResetSettings => "ResetSettings",
            Self::ClearCache => "ClearCache",
            Self::ClearStore => "ClearStore",
            Self::ClearLibrary => "ClearLibrary",
            Self::GetSystemSizes => "GetSystemSizes",
            Self::CheckForUpdates => "CheckForUpdates",
            Self::StopUpdate => "StopUpdate",
            Self::GetLockScreen => "GetLockScreen",
            Self::ApplyLockScreen(..) => "ApplyLockScreen",
            Self::ReadPermissions => "ReadPermissions",
            Self::AskAccessibility => "AskAccessibility",
        }
    }
}

/// Messages from the service to the Portal.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum PortalEvent {
    /// Answer to an accepted `PortalHello`: the settings view and the runtime state.
    Welcome {
        /// The settings the Portal shows.
        settings: PortalSettings,
        /// What the service is doing.
        runtime: RuntimeState,
    },
    /// Another Portal is already open; this connection ends.
    AlreadyOpen {
        /// Process id of the Portal that is open.
        existing_pid: u32,
    },
    /// The service cannot talk to this Portal; this connection ends.
    Refused {
        /// One sentence saying why.
        reason: String,
    },
    /// A setting changed (by this Portal, a later plan's other source, or a migration).
    Changed(SettingChange),
    /// A requested change was not applied.
    Rejected {
        /// The change that was refused.
        change: SettingChange,
        /// One sentence saying why.
        reason: String,
    },
    /// The runtime state changed.
    Runtime(RuntimeState),
    /// The outcome of a [`PortalRequest::Use`].
    UseResult {
        /// The folder the request named.
        folder: String,
        /// What became of it.
        outcome: UseOutcome,
    },
    /// The library maintenance finished.
    LibraryMaintained(MaintainReport),
    /// The outcome of a [`PortalRequest::MoveLibrary`].
    MoveResult(MoveOutcome),
    /// Memory use of the Sucrose processes, for the Portal's status page.
    Memory(MemoryReport),
    /// How Sucrose starts with the OS, now.
    Startup(StartupInfo),
    /// Bring the Portal window to the front: another launch asked for it.
    Focus {
        /// The page to show.
        page: Option<PortalPage>,
    },
    /// Close the Portal: the service is stopping.
    Close,
    /// What the service detected about the engines and which fallbacks run.
    Engines(EngineReportView),
    /// The answer to a [`PortalRequest::GetArguments`]: the switches of one web engine.
    Arguments {
        /// The engine the switches are for.
        engine: EngineType,
        /// The user's switches as the engine reads them (an empty stored list reads as the legacy defaults, as in the
        /// classic app).
        user: Vec<SwitchView>,
        /// The switches Sucrose adds from the settings; read-only in the editor, never stored.
        sucrose: Vec<SwitchView>,
        /// What Reset to Defaults puts into the editor: the legacy default switches.
        defaults: Vec<SwitchView>,
    },
    /// A [`PortalRequest::RestartWallpapers`] could not be carried out; the saved setting stays and applies at the next
    /// start of a wallpaper.
    RestartFailed {
        /// One sentence saying why.
        reason: String,
    },
    /// The answer to a [`PortalRequest::OpenDevTools`]: whether the renderer opened the developer tools.
    DevToolsResult {
        /// `false` when no web wallpaper plays on that monitor, the engine has no developer tools or the renderer did not
        /// confirm in time.
        opened: bool,
    },
    /// Where the install the Portal asked for is. Every stage is sent as it starts; `Done`, `Failed` and `Cancelled` are
    /// the last, and a new engine report follows `Done`.
    InstallProgress(InstallStageView),
    /// The answer to a [`PortalRequest::OpenProperties`]: what the document is; its bytes follow as
    /// [`PortalEvent::PropertiesBlob`] chunks of the blob `blob_id`. Appended after [`PortalEvent::InstallProgress`].
    Properties(PropertiesView),
    /// One chunk of the properties document of blob `id`: chunk `seq` of `total`, at most
    /// [`crate::blob::BLOB_CHUNK`] bytes; [`crate::blob::Reassembler`] puts them back together.
    PropertiesBlob {
        /// Which document the chunk belongs to ([`PropertiesView::blob_id`]).
        id: u32,
        /// The chunk's place, from 0.
        seq: u16,
        /// How many chunks the document has.
        total: u16,
        /// The chunk's bytes.
        bytes: Vec<u8>,
    },
    /// A [`PortalRequest::OpenProperties`] could not be answered.
    PropertiesFailed {
        /// The folder the request named.
        folder: String,
        /// Why.
        reason: PropertiesFailure,
    },
    /// The answer to a [`PortalRequest::AddPropertyFile`] or [`PortalRequest::DeletePropertyFile`]. After `Added` and
    /// `Deleted` the document follows again as [`PortalEvent::Properties`] so the editor lists the new files. Appended
    /// after [`PortalEvent::PropertiesFailed`].
    PropertyFileResult {
        /// The folder the request named.
        folder: String,
        /// The property name of the filedropdown.
        key: String,
        /// How it ended.
        outcome: PropertyFileOutcome,
    },
    /// The answer to a [`PortalRequest::GetAdapters`]: the adapters the machine has and which of them the Graphic and the
    /// Network rules measure. A selection the settings did not hold (empty, or an adapter the machine no longer has) is
    /// the first adapter, which the service saved before answering (the legacy auto-fill). Appended after
    /// [`PortalEvent::PropertyFileResult`].
    Adapters {
        /// The names of the graphics adapters, the software renderer left out, at most [`MAX_ADAPTERS`].
        graphics: Vec<String>,
        /// The names of the network interfaces, at most [`MAX_ADAPTERS`].
        network: Vec<String>,
        /// The graphics adapter that is measured, empty when the machine has none.
        graphic_selected: String,
        /// The network adapter that is measured, empty when the machine has none.
        network_selected: String,
    },
    /// Open the properties editor for the theme that plays on a monitor: Customize Wallpaper of the tray. The Portal looks
    /// the theme up in its own runtime view; a monitor it does not know, or one without a theme, gets the "no settings"
    /// notice. The event carries no path. Appended after [`PortalEvent::Adapters`].
    OpenEditor {
        /// The device name of the monitor, as the service names it (`\\.\DISPLAY1`).
        monitor_id: String,
    },
    /// The answer to [`PortalRequest::GetDesktopIcons`] and [`PortalRequest::SetDesktopIcons`] (DESK-08): the state of the
    /// desktop icons as the service read it from the OS just now. Appended after [`PortalEvent::OpenEditor`].
    DesktopIcons {
        /// Whether the icons are shown; `None` where the OS has no such state or it cannot be read.
        visible: Option<bool>,
        /// Whether the change that was asked for could not be carried out: the Portal then shows `visible` as it is and
        /// tells the user the setting was not saved.
        failed: bool,
    },
    /// The Windows desktop picture could not be set from the theme's thumbnail, so the service turned Background Image
    /// off (DESK-09); it comes right after the `Changed(WallpaperBackgroundImage(false))` of that. The Portal tells the
    /// user the setting was turned off. Appended after [`PortalEvent::DesktopIcons`].
    BackgroundImageFailed,
    /// The answer to a [`PortalRequest::StoreRefresh`]: the stage of the store page and the index file in the service's
    /// `Cache/Store` that the Portal reads. Appended after [`PortalEvent::BackgroundImageFailed`].
    StoreIndex(StoreIndexView),
    /// A card of a [`PortalRequest::StoreCards`] was handled: with `ready` its folder holds `SucroseInfo.json` and the cover.
    /// Appended after [`PortalEvent::StoreIndex`].
    StoreCard {
        /// The card.
        card: StoreCardRef,
        /// Whether the card's files are in the cache now.
        ready: bool,
    },
    /// The preview of a [`PortalRequest::StorePreview`] was handled: with `ready` the file
    /// `Cache/Store/Temporary/Preview-<category>-<key>-<live>` (the names with the characters a file name cannot hold removed)
    /// exists. Appended after [`PortalEvent::StoreCard`].
    StorePreview {
        /// The card.
        card: StoreCardRef,
        /// Whether the preview file is in the cache now.
        ready: bool,
    },
    /// Where a [`PortalRequest::StoreInstall`] is: downloading (with a percent that changes at most four times a second),
    /// done (the theme is in the library under `folder`) or failed (nothing of the theme is left). Appended after
    /// [`PortalEvent::StorePreview`].
    StoreInstall {
        /// The card.
        card: StoreCardRef,
        /// The stage.
        stage: StoreInstallView,
    },
    /// Where a [`PortalRequest::ReportTheme`] is (Round B, STOR-05): each step of the check and the post, and how it ended.
    /// Appended after [`PortalEvent::StoreInstall`].
    Report(ReportStateView),
    /// The answer to a [`PortalRequest::DeleteTheme`] (Round C, THEM-03, D-27): how the delete ended. Appended after
    /// [`PortalEvent::Report`].
    ThemeDeleted {
        /// The theme's folder name, as the request named it.
        folder: String,
        /// How the delete ended.
        outcome: DeleteOutcome,
    },
    /// Where one file of a [`PortalRequest::ImportThemes`] is (Round C, THEM-04): it is being checked and extracted, or how it
    /// ended. Appended after [`PortalEvent::ThemeDeleted`].
    ImportRow {
        /// The place of the file in the request, from 0.
        index: u32,
        /// How many files the run has.
        total: u32,
        /// The file name (not the path), at most 255 bytes.
        file: String,
        /// Where the file is.
        outcome: ImportOutcome,
    },
    /// A [`PortalRequest::ImportThemes`] is finished. Appended after [`PortalEvent::ImportRow`].
    ImportDone {
        /// How many files became themes.
        imported: u32,
        /// How many files the run had.
        total: u32,
    },
    /// Where a [`PortalRequest::CreateTheme`] is (Round C, THEM-01): the stages in order, then how it ended. Appended after
    /// [`PortalEvent::ImportDone`].
    CreateProgress(CreateStageView),
    /// The answer to a [`PortalRequest::SaveTheme`] (Round C, THEM-02): how the save ended. Appended after
    /// [`PortalEvent::CreateProgress`].
    ThemeSaved {
        /// The theme's folder name, as the request named it.
        folder: String,
        /// How the save ended.
        outcome: SaveOutcome,
    },
    /// The answer to a [`PortalRequest::ExportTheme`] (Round C, THEM-05): how the export ended. Appended after
    /// [`PortalEvent::ThemeSaved`].
    ExportResult {
        /// The theme's folder name, as the request named it.
        folder: String,
        /// How the export ended.
        outcome: ExportOutcome,
    },
    /// The progress and the end of a [`PortalRequest::PublishTheme`] (Round C, THEM-05): one event for each step the service enters and
    /// one for how it ended, in the order of [`PublishStageView`]. Appended after [`PortalEvent::ExportResult`].
    Publish(PublishStageView),
    /// The whole settings view after the service changed settings on its own (Round D): a new installation ID
    /// ([`PortalRequest::NewInstallationId`], D-43) is the first. The Portal replaces the view it shows. Appended after
    /// [`PortalEvent::Publish`].
    Settings(PortalSettings),
    /// How a job of the service's system worker ended (Round D, SVC-07): the log bundle and Clear Logs, the System page actions of
    /// the later plans. Appended after [`PortalEvent::Settings`].
    System(SystemResultView),
    /// The notices the service keeps (Round D, SVC-05, D-31): sent after the Welcome and whenever they change (a notice is added,
    /// dismissed or answered by Start Wallpaper Again). Appended after [`PortalEvent::System`].
    Notices(NoticesView),
    /// Where wallpaper cycling is (Round D, SVC-01, D-21): sent after the Welcome and whenever cycling starts, changes, pauses,
    /// resumes or stops, and after every interval that restarts. The Portal counts down from `next_in_ms` itself. Appended after
    /// [`PortalEvent::Notices`].
    Cycling(CyclingView),
    /// The folder sizes of the System page (Round D, SVC-08): the answer to a [`PortalRequest::GetSystemSizes`]. Appended after
    /// [`PortalEvent::Cycling`].
    SystemSizes(SystemSizesView),
    /// Where an update check or an update is (Round E, SVC-03): one event for each stage the service enters, with how it ended.
    /// Appended after [`PortalEvent::SystemSizes`] (protocol 18).
    UpdateState(UpdateView),
    /// The lock screen's state (Round F, DESK-10): the answer to a [`PortalRequest::GetLockScreen`] and what follows every Apply.
    /// Appended after [`PortalEvent::UpdateState`] (protocol 19).
    LockScreen(LockScreenView),
    /// Where an Apply waits (Round F, DESK-10): sent before the OS's prompt and again when the elevated helper has connected.
    /// Appended after [`PortalEvent::LockScreen`] (protocol 19).
    LockScreenProgress(LockProgressView),
    /// How an Apply ended (Round F, DESK-10); a [`PortalEvent::LockScreen`] follows. Appended after
    /// [`PortalEvent::LockScreenProgress`] (protocol 19).
    LockScreenApplied(LockApplyOutcome),
    /// Background Image was turned off and the picture from before could not be brought back (macOS: it is not known or its
    /// file is gone), so the picture Sucrose set stays (DESK-09, D-25). Sent once for each time the setting is turned off.
    /// The Portal says so. Appended after [`PortalEvent::LockScreenApplied`] (protocol 19).
    BackgroundImagePreviousUnknown,
    /// What the OS has not allowed that Sucrose would use now (06-61, D-10, D-11, D-13, D-26), an empty list when there
    /// is nothing to say. Sent
    /// only on an OS that asks a person for permissions, from the first state the service read on: once after the Welcome
    /// and at each change. Appended after [`PortalEvent::BackgroundImagePreviousUnknown`] (protocol 21).
    Permissions(PermissionsView),
    /// macOS keeps the running wallpaper from a device of the home network that its own address names (06-71, D-18,
    /// D-65 (8)): sent when a look finds it, and once after the Welcome while that wallpaper runs. The Portal says so.
    /// No address goes with it. Appended after [`PortalEvent::Permissions`] (protocol 23).
    LocalNetworkBlocked,
}

/// The causes of [`PortalEvent::Permissions`] that hold now.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionsView {
    /// What is missing, empty when nothing is.
    pub causes: Vec<PermissionCause>,
}

/// One thing the OS has not allowed. Later causes are appended.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionCause {
    /// A running theme listens to the computer's sound and the person refused it: the theme gets silence.
    SystemAudioDenied,
    /// The Interaction Method has the keyboard and nobody was asked for Input Monitoring yet (D-11). Appended after
    /// [`PermissionCause::SystemAudioDenied`] (protocol 22), as the ones that follow.
    InputMonitoringNotAsked,
    /// The Interaction Method has the keyboard and Input Monitoring is refused: no page hears a key (D-11).
    InputMonitoringDenied,
    /// Accessibility is not given: whether the desktop has the focus is a close guess (D-13).
    AccessibilityMissing,
    /// Accessibility is given: the Finder itself says whether the desktop has the focus (D-13).
    AccessibilityGranted,
    /// The Interaction Method has the mouse and a click on the wallpaper moves the windows aside too (D-26).
    RevealDesktop,
}

/// How a lock screen medium scales to the screen (Round F, DESK-10): the four modes of the dialog, in its order.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LockFitView {
    /// Crop and fill (the default).
    #[default]
    Cover,
    /// Stretch to the screen.
    Fill,
    /// Letterbox to the screen.
    Fit,
    /// 1:1, centered.
    Center,
}

/// What a [`LockScreenChoice`] asks of the lock screen (Round F, DESK-10, D-18). The theme is a library folder name, never a path.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct LockScreenChoice {
    /// The library folder name of the theme the dialog was opened for. With [`LockScreenChoice::sync`] on and a Video or Gif
    /// theme selected on the desktop, the service uses that theme instead (the legacy Sync with Desktop, applied on Apply only).
    pub theme: String,
    /// True to play the theme on the lock screen, false to turn the lock screen off.
    pub enable: bool,
    /// How the medium scales.
    pub fit: LockFitView,
    /// True when the sound is off.
    pub mute: bool,
    /// True when the lock screen follows the desktop's theme at every Apply.
    pub sync: bool,
}

/// Whether live playback on the lock screen is offered on this computer (Round F, DESK-10, D-002): the rule is
/// `sucrose_core::lock_screen::live_support`, never faked.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveSupportView {
    /// This OS (or this package on this OS) has no live route.
    Unsupported,
    /// Live playback is known to work on this Windows build.
    Supported,
    /// The last lock on this build found no elements: only the still image works.
    StillImageOnly,
    /// No lock has been checked on this build yet.
    NotChecked,
}

/// Which kind of lock screen is on (Round F, DESK-10, D-16).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LockModeView {
    /// Nothing of Sucrose is on the lock screen.
    #[default]
    Off,
    /// The theme plays live through the credential provider.
    Live,
    /// A still picture drawn from the theme's thumbnail, set through the OS's lock screen picture (the fallback where live
    /// playback cannot run).
    Picture,
}

/// What the Portal shows of the lock screen (Round F, DESK-10): read from the installed state without elevation. It carries
/// theme folder keys and enums only, never a path.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct LockScreenView {
    /// True while a Sucrose lock screen is on: live playback registered and enabled, or a still picture set (see
    /// [`LockScreenView::mode`]).
    pub enabled: bool,
    /// The library folder name of the theme on the lock screen (empty when unknown or off).
    pub theme: String,
    /// How the medium scales (the default while there is no config).
    pub fit: LockFitView,
    /// True when the sound is off.
    pub mute: bool,
    /// True when the lock screen follows the desktop's theme at every Apply.
    pub sync: bool,
    /// True while an Apply runs.
    pub applying: bool,
    /// Whether live playback is offered here.
    pub live: LiveSupportView,
    /// This Windows build number (0 where there is none).
    pub build: u32,
    /// The update build revision of this Windows (0 where there is none).
    pub ubr: u32,
    /// Which kind of lock screen is on. Live wins when the provider is registered and enabled.
    pub mode: LockModeView,
    /// True when the person's own picture, saved before the first still picture, is still held (so Off can set it back). In
    /// [`LockModeView::Picture`] with this false, Off leaves the theme's picture and the dialog tells the person to choose their own
    /// again in Windows Settings.
    pub previous_picture_kept: bool,
}

/// Where an Apply waits.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockProgressView {
    /// The OS's permission prompt is up or about to be.
    Waiting,
    /// The elevated helper has connected and the medium is being sent and checked.
    Applying,
}

/// How an Apply ended.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockApplyOutcome {
    /// The lock screen is as asked (a changed Apply or one that needed no change).
    Applied,
    /// The person refused the OS's prompt; nothing changed.
    Refused,
    /// The helper or the medium failed; nothing changed (the helper writes the registration last).
    Failed,
    /// The theme has no playable medium file (an empty Source, a missing or empty file, a name that is not one library folder).
    MediumMissing,
    /// Another Apply is running.
    Busy,
}

/// The stage of an update (Round E, SVC-03). The enum is appended whole in protocol 18 so the Update window can draw every
/// state; the service enters only the stages its build has reached.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStage {
    /// The release list is being read.
    Checking,
    /// Nothing newer is installable.
    UpToDate,
    /// A newer release with a package for this computer exists.
    Found,
    /// The package is being downloaded.
    Downloading,
    /// The package is being checked (size, hash, signature, version, architecture).
    Verifying,
    /// The installer is being started.
    Installing,
    /// The check or the update ended in an error: see [`UpdateView::failure`].
    Failed,
}

/// Why an update check or an update failed (the error cases of the UI-SPEC "Updater" copy). Appended whole in protocol 18.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateFailure {
    /// The update server could not be reached.
    NoConnection,
    /// The release list could not be read.
    ReleasesUnreadable,
    /// The release has no installer for this computer's architecture.
    NoInstallerForArch,
    /// The download failed or stalled.
    DownloadFailed,
    /// The person stopped the download.
    Stopped,
    /// The package did not pass the security check and was deleted.
    VerificationFailed,
    /// The installer could not be started.
    InstallerNotStarted,
    /// The temporary folder could not be prepared.
    TemporaryFolder,
}

/// What the Portal shows of an update check or an update (Round E, SVC-03).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct UpdateView {
    /// Where the check or the update is.
    pub stage: UpdateStage,
    /// The version the stage is about, in the legacy four-number text: the version this build runs for
    /// [`UpdateStage::UpToDate`], the release for [`UpdateStage::Found`] and the stages after it; `None` while checking and for a
    /// check that failed.
    pub version: Option<String>,
    /// Bytes downloaded so far (0 outside [`UpdateStage::Downloading`]).
    pub done: u64,
    /// Bytes the download will have (0 when unknown).
    pub total: u64,
    /// Why it failed; `Some` exactly for [`UpdateStage::Failed`].
    pub failure: Option<UpdateFailure>,
    /// Whether the person asked for it (a check of their own) rather than the start-time check.
    pub manual: bool,
}

/// What the System page shows of the folders it can clear (SVC-08): measured on the system worker without following links.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SystemSizesView {
    /// The bytes of the `Log` folder.
    pub log_bytes: u64,
    /// The bytes Clear Logs would delete now: the log files that no running Sucrose process writes.
    pub log_clearable_bytes: u64,
    /// The bytes of the `Cache` folder (the store cache is part of it).
    pub cache_bytes: u64,
    /// The bytes of `Cache/Store`.
    pub store_bytes: u64,
    /// The bytes of the library folder.
    pub library_bytes: u64,
    /// How many themes the library holds.
    pub library_themes: u32,
}

/// The most folder names of [`PortalSettings::cycling_exclusion`] the view carries, so the Welcome stays far below
/// [`crate::frame::MAX_FRAME`] (the service never writes more than it holds: the file keeps every name).
pub const MAX_CYCLING_EXCLUSION: usize = 200;

/// The longest folder name, in bytes, of [`PortalSettings::cycling_exclusion`]: a name above it is kept in the file and left
/// out of the view.
pub const MAX_CYCLING_FOLDER: usize = 100;

/// What the Portal shows of wallpaper cycling besides its settings (SVC-01, D-21).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CyclingView {
    /// Milliseconds until the next change, from the moment the event was sent; `None` while cycling is off. While a rule holds
    /// the wallpaper it is the time that is left, frozen.
    pub next_in_ms: Option<u32>,
    /// The condition whose rule pauses or closes the wallpaper, and with it the cycling clock; `None` while none does.
    pub paused_by: Option<RuleCondition>,
    /// Fewer than two themes could be cycled (not excluded, compatible and playable): the Portal asks for another theme.
    pub too_few: bool,
    /// The wallpaper is one theme on every screen (Span or Duplicate), so the screens choice has no meaning.
    pub single_wallpaper: bool,
}

/// What a [`PortalEvent::System`] answers.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemActionView {
    /// A [`PortalRequest::CreateLogBundle`] (or the tray's Create Log File).
    LogBundle,
    /// A [`PortalRequest::ClearLogs`].
    ClearLogs,
    /// A [`PortalRequest::BackUpSettings`] (Round D, SVC-08). Appended after [`SystemActionView::ClearLogs`].
    Backup,
    /// A [`PortalRequest::RestoreSettings`]. Appended after [`SystemActionView::Backup`].
    Restore,
    /// A [`PortalRequest::ResetSettings`]. Appended after [`SystemActionView::Restore`].
    Reset,
    /// A [`PortalRequest::ClearCache`] (Round D, SVC-08): `bytes` of the answer is what was freed. Appended after
    /// [`SystemActionView::Reset`].
    ClearCache,
    /// A [`PortalRequest::ClearStore`]: `bytes` is what was freed. Appended after [`SystemActionView::ClearCache`].
    ClearStore,
    /// A [`PortalRequest::ClearLibrary`]: `bytes` is the number of themes moved to the recycle bin. Appended after
    /// [`SystemActionView::ClearStore`].
    ClearLibrary,
}

/// How a system job ended.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum SystemOutcomeView {
    /// The job is done: `bytes` is the size of the zip written, or the size of the files deleted; `path` is where the zip is (none
    /// for a job that writes no file).
    Done {
        /// The size in bytes.
        bytes: u64,
        /// The zip's path, when the job wrote one.
        path: Option<String>,
    },
    /// The job did not complete; nothing is left half done.
    Failed(SystemFailureView),
}

/// Why a system job failed.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum SystemFailureView {
    /// The destination (or a file to delete) cannot be written: no permission, a locked folder, a full disk.
    Access,
    /// Another operation holds what the job needs.
    Busy,
    /// Anything else, a refused path included.
    Other,
    /// A restore was refused: the backup's settings file is from a newer build (Round D, SVC-08, 05-RESEARCH Pitfall 14). Nothing
    /// changed. Appended after [`SystemFailureView::Other`].
    Newer,
    /// A restore was refused: the zip or the folder is not a usable backup. The text is one short English sentence of the service
    /// (never a path) for the log and the Portal's detail line. Nothing changed. Appended after [`SystemFailureView::Newer`].
    Unusable(String),
}

/// The answer of a system job: which one and how it ended.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SystemResultView {
    /// The job.
    pub action: SystemActionView,
    /// How it ended.
    pub outcome: SystemOutcomeView,
}

/// How a [`PortalRequest::ExportTheme`] ended.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum ExportOutcome {
    /// The archive is written at `path` (the destination the request named).
    Exported {
        /// Where the archive is.
        path: String,
    },
    /// The theme was installed from the premium store and is not exported: nothing was written.
    Premium,
    /// Nothing was written: the folder is not a theme of the library, the destination is not usable, or the archive could not be
    /// written (the partial file is removed).
    Failed,
}

/// Where a theme that is being published is, and how the publish ended (the lines of the legacy Theme Sharing dialog). The stages up to
/// [`PublishStageView::Uploading`] are steps; the rest end the publish.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum PublishStageView {
    /// The service took the request.
    Preparing,
    /// The daily upload limit is being checked.
    Checking,
    /// The theme is being compressed into the temporary archive.
    Compressing,
    /// The size of the archive is being measured (90 MiB at most).
    Measuring,
    /// The archive is being checked with the legacy rules (the same as an import).
    Verifying,
    /// The archive is being uploaded; `percent` is 0 to 100.
    Uploading {
        /// How much of the archive the server has received.
        percent: u8,
    },
    /// The archive was uploaded and is published after the server checked it.
    Done,
    /// The server refuses the identity or its daily limit (3 uploads a day): nothing was uploaded.
    LimitReached,
    /// The host cannot be reached (no connection, or the secure connection fails): nothing was uploaded.
    Offline,
    /// The limit check failed for a reason other than a refusal.
    CheckFailed,
    /// The archive could not be written.
    CompressFailed,
    /// The archive is larger than the 90 MiB the store takes: nothing was uploaded.
    TooLarge,
    /// The archive does not pass the legacy check; the code says which rule it breaks.
    VerifyFailed(CompatibilityType),
    /// The upload failed or was answered with an error; `status` is the HTTP status when the server answered one.
    Failed {
        /// The status the server answered, when it did.
        status: Option<u16>,
    },
    /// The publish was stopped by [`PortalRequest::CancelPublish`]: nothing is published and the temporary archive is gone.
    Cancelled,
    /// The theme was installed from a store and is not published; `premium` tells which one.
    Blocked {
        /// `true` for `SucrosePremium.json`, `false` for `SucroseStore.json`.
        premium: bool,
    },
}

/// How a [`PortalRequest::SaveTheme`] ended.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    /// `SucroseInfo.json` is written; the theme's version is the one given.
    Saved {
        /// The version the save wrote, in its legacy text form (`1.0.0.1`). Text, because `LegacyVersion` reads itself through
        /// `deserialize_any`, which the postcard wire format cannot do.
        version: String,
    },
    /// The service refused a field and wrote nothing.
    Invalid(FieldError),
    /// The folder is not a theme of the library (it is gone, or the name is not a library folder): nothing was touched.
    Missing,
    /// The file could not be read or written: the theme keeps its old file.
    Failed,
}

/// Where a theme that is being created is.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum CreateStageView {
    /// The fields passed and the staging folder is made.
    Copying,
    /// The preview is being written (the picked file or the default).
    Preview,
    /// The cover is being written (the picked file or the default).
    Cover,
    /// `SucroseInfo.json` is being written and the theme checked.
    Writing,
    /// The theme is in the library.
    Done {
        /// The name of the theme's folder in the library.
        folder: String,
    },
    /// The theme is in the library and Auto Start (`Engine.LibraryStart`) applied it where Use would put it (D-38). A theme that
    /// was created but not applied ends as [`CreateStageView::Done`].
    Started {
        /// The name of the theme's folder in the library.
        folder: String,
    },
    /// Nothing was created.
    Failed(CreateFailure),
    /// The create was stopped by [`PortalRequest::CancelCreate`]: nothing was created and the staging folder is gone. Appended
    /// after [`CreateStageView::Failed`].
    Cancelled,
}

/// Why a theme could not be created.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateFailure {
    /// The service refused a field.
    Invalid(FieldError),
    /// A picked file is in use by another program.
    Locked,
    /// A picked file is not a regular file with an accepted extension, or cannot be read.
    Access,
    /// The library folder could not take the theme, or the theme worker is not available.
    Library,
    /// The folder of the picked file of a Web or Application theme is refused by the folder guard (D-25). Appended after
    /// [CreateFailure::Library].
    Guard(GuardRefusal),
}

/// Where one archive of an import is.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum ImportOutcome {
    /// The archive is being checked and extracted.
    Running,
    /// The archive is a theme of the library now.
    Imported {
        /// The name of the theme's folder in the library.
        folder: String,
        /// A theme with the same title and author was in the library already.
        duplicate: bool,
    },
    /// The archive is not a theme: the legacy code of the check (or `InvalidFile` for an extraction the service refused).
    Refused(CompatibilityType),
    /// The library folder could not be written, so the archive was not imported.
    LocationError,
}
/// How a [`PortalRequest::DeleteTheme`] ended.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteOutcome {
    /// The folder is in the recycle bin or trash and the theme's property files are deleted.
    Deleted,
    /// The theme is selected and running: nothing was touched.
    Playing,
    /// The folder is not in the library (it is gone already, or the name is not a library folder): nothing was touched.
    Missing,
    /// The bin refused the folder: it stays where it is.
    Failed,
}

/// Where a store install is.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum StoreInstallView {
    /// The files are being downloaded.
    Downloading {
        /// How far, from 0 to 99.
        percent: u8,
    },
    /// The theme is in the library.
    Done {
        /// The name of the theme's folder in the library.
        folder: String,
    },
    /// The install failed and left nothing behind.
    Failed(StoreInstallFailure),
    /// The theme is in the library and Auto Start (`Engine.StoreStart`) applied it where Use would put it (D-38). Appended
    /// after [`StoreInstallView::Failed`]; a theme that was installed but not applied ends as [`StoreInstallView::Done`].
    Started {
        /// The name of the theme's folder in the library.
        folder: String,
    },
}

/// Why a store install failed.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreInstallFailure {
    /// The network or the Soferity host cannot be reached.
    Offline,
    /// A request failed or a download broke off.
    Download,
    /// The store's answer was refused (an entry that is not allowed, a file of another size than listed) or the downloaded
    /// theme is not a usable theme.
    Integrity,
    /// The library folder could not take the theme (copying, marking or renaming failed).
    Library,
    /// The theme needs a newer Sucrose than this one.
    Incompatible,
}

/// The most cards one [`PortalRequest::StoreCards`] is taken for; a page of the store shows fewer.
pub const MAX_STORE_CARDS: usize = 100;

/// The longest category or wallpaper key, in bytes, the service accepts in a [`StoreCardRef`]; with [`MAX_STORE_CARDS`] it
/// keeps the largest [`PortalRequest::StoreCards`] under [`crate::frame::MAX_FRAME`].
pub const MAX_STORE_NAME: usize = 256;

/// A store card as the Portal and the service name it: the category key and the wallpaper key of the index.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StoreCardRef {
    /// The category key.
    pub category: String,
    /// The wallpaper key.
    pub key: String,
}

/// How the store page looks (D-37).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreStageView {
    /// The index is there.
    Full,
    /// The Soferity host does not resolve or the network cannot be reached.
    Broken,
    /// The server answered with an error or something that is not an index.
    Unknown,
}

/// Which index file the Portal reads.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreIndexSource {
    /// `Cache/Store/Store.json`.
    Store,
    /// `Cache/Store/Pattern.json`, which is shown when it is valid.
    Pattern,
}

/// The answer to a store refresh.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreIndexView {
    /// The stage.
    pub stage: StoreStageView,
    /// The file to read; `None` unless the stage is Full.
    pub source: Option<StoreIndexSource>,
}

/// The most adapter names one [`PortalEvent::Adapters`] carries per list; a machine has a handful.
pub const MAX_ADAPTERS: usize = 64;

/// How an add or a delete of a filedropdown's file ended.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyFileOutcome {
    /// The file was copied into the theme's folder and is the control's value now.
    Added,
    /// The file was removed from the theme's folder.
    Deleted,
    /// The chosen file is being used by another process (the legacy "File in Use" dialog).
    InUse,
    /// The chosen file cannot be read or written by the user (the legacy "Access Warning" dialog).
    AccessDenied,
    /// The request was refused: not a filedropdown, a folder or name that leaves the theme, a file the filter does not
    /// accept, or a file the control does not list.
    Refused,
}

/// The longest control text, in bytes, a [`PortalRequest::ChangeProperty`] may carry. It stays under
/// [`crate::frame::MAX_FRAME`] together with the folder and key texts, so one change is one frame.
pub const MAX_PROPERTY_CONTROL: usize = 60 * 1024;

/// The longest folder name or property key, in bytes, the service accepts in a property request.
pub const MAX_PROPERTY_NAME: usize = 512;

/// What the editor needs to know about the document that follows as blob chunks.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PropertiesView {
    /// Folder name of the theme inside the library.
    pub folder: String,
    /// Which property file this is (`Base` for a web theme's own file; the engine sets come later).
    pub kind: String,
    /// The blob that carries the document, the working copy as its JSON text.
    pub blob_id: u32,
    /// The culture the user's language picks from the file's localization tables, when the file has one.
    pub culture: Option<String>,
    /// The device names of the monitors whose renderer plays this folder now: the editor shows a live badge for them.
    pub live_on: Vec<String>,
    /// The engine that plays the theme now, when one does.
    pub engine: Option<EngineType>,
}

/// Why a theme's properties could not be opened.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertiesFailure {
    /// The folder is not a theme of the library.
    NotFound,
    /// The theme has no properties.
    NoProperties,
    /// The file or the working copy could not be read, or is bigger than a document may be.
    Unreadable,
}

/// A part of the machine the service can install for an engine (D-15).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrerequisiteView {
    /// The Visual C++ Redistributable CEF needs.
    VcRedist,
    /// The WebView2 Runtime (installable from Round B on).
    WebView2Runtime,
}

/// Why an install did not finish, as the Portal words it.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallFailureView {
    /// The installer could not be downloaded.
    Download,
    /// The installer is not signed by Microsoft; it was not run and nothing was installed.
    Signature,
    /// The installer did not finish, or the part is still missing afterwards.
    Installer,
}

/// Where an install is, as the Portal shows it.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStageView {
    /// The installer is being downloaded.
    Downloading {
        /// Bytes received so far.
        received: u64,
        /// Bytes expected, when the server said.
        total: Option<u64>,
    },
    /// The signature is being checked.
    Verifying,
    /// The installer runs; Windows may ask for permission.
    Installing,
    /// The part is being looked for again.
    Rechecking,
    /// Installed.
    Done,
    /// Stopped with this reason.
    Failed(InstallFailureView),
    /// The user stopped the download.
    Cancelled,
}

/// One command line switch of a web engine as the Portal shows it: a name without leading dashes and, optionally, a
/// value. The rules for names and the storage format are the service's (D-17); the Portal links no engine crate.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct SwitchView {
    /// The name without leading dashes, as in `autoplay-policy`.
    pub name: String,
    /// The value after the equals sign; `None` for a switch that stands alone.
    pub value: Option<String>,
}

/// The most switches the service accepts in one list from a Portal. With the two limits below it keeps the largest
/// [`PortalEvent::Arguments`] under [`crate::frame::MAX_FRAME`].
pub const MAX_SWITCHES: usize = 64;

/// The longest switch name, in bytes, the service accepts.
pub const MAX_SWITCH_NAME: usize = 64;

/// The longest switch value, in bytes, the service accepts (the legacy default `disable-features` is the longest known
/// value, at under 300 bytes).
pub const MAX_SWITCH_VALUE: usize = 512;

/// What the user can do about an engine that is not usable (ENG-06), as the Portal shows it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum HintView {
    /// The engine's files are not next to the executable: reinstall or repair Sucrose.
    FilesMissing,
    /// The Visual C++ Redistributable is missing or too old; `needed` is the version to install.
    VcRedistMissing {
        /// The version the engine needs.
        needed: String,
    },
    /// A user-installed runtime (WebView2) is not installed.
    RuntimeMissing,
    /// A user-installed runtime is older than the engine needs.
    RuntimeOutdated {
        /// The version found.
        found: String,
        /// The version needed.
        needed: String,
    },
}

/// What the machine can run of one engine.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum EngineState {
    /// Present and ready.
    Ready {
        /// The version, when the engine reports one without being loaded.
        version: Option<String>,
    },
    /// Not present.
    Missing {
        /// How to get it.
        hint: HintView,
        /// Whether Sucrose can install the missing part itself (a prerequisite) rather than only advise a repair.
        installable: bool,
    },
    /// Present but it cannot be loaded.
    NotLoadable {
        /// The loader's reason.
        reason: String,
        /// How to repair it.
        hint: HintView,
    },
    /// No build exists for this machine or this Sucrose build.
    Unsupported {
        /// `true` when the cause is the processor architecture, `false` when this build does not include the engine.
        architecture: bool,
    },
}

/// One engine and its state, named by the legacy engine name Sucrose writes for it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct EngineStateView {
    /// The engine.
    pub engine: EngineType,
    /// What the machine can run of it.
    pub state: EngineState,
}

/// Why the configured engine does not play a wallpaper type (06-CONTEXT D-57 (2)).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackCauseView {
    /// It cannot be used on this machine or in this build.
    Unavailable,
    /// It is here and cannot decode the file of the wallpaper.
    Codec,
}

/// A wallpaper type that plays with another engine than the configured one, for this run only (D-11).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallbackView {
    /// The wallpaper type.
    pub kind: WallpaperType,
    /// The engine the settings ask for.
    pub configured: EngineType,
    /// The engine that plays instead.
    pub playing: EngineType,
    /// Whether the Portal raises its warning toast for this fallback: false while the one-day snooze of the configured
    /// engine runs (D-16). The row alert ignores it, it is never snoozed.
    pub notify: bool,
    /// Whether the engine or the file is the reason: it decides what the Portal says.
    pub cause: FallbackCauseView,
}

/// The engines the Portal offers for one wallpaper type: the ones whose slice is part of this build, installed or not.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct OfferedView {
    /// The wallpaper type.
    pub kind: WallpaperType,
    /// The engines that can play it in this build, in the order of the service's list.
    pub engines: Vec<EngineType>,
}

/// What the service detected about the engines (ENG-06, ENG-07): sent after the Welcome, on request and when a
/// fallback starts or ends.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct EngineReportView {
    /// Every engine with its state.
    pub engines: Vec<EngineStateView>,
    /// The wallpaper types this build plays once an engine for them is installed.
    pub supported: Vec<WallpaperType>,
    /// The wallpaper types some available engine can play now (a subset of `supported`).
    pub playable: Vec<WallpaperType>,
    /// Per supported type, the engines the settings may offer (D-26): the Portal never decides which engines exist.
    pub offered: Vec<OfferedView>,
    /// The fallbacks that run now.
    pub fallbacks: Vec<FallbackView>,
}

/// One setting the Portal can change, with its new value.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum SettingChange {
    /// Light, dark or follow the system.
    ThemeMode(ThemeMode),
    /// The material behind the window.
    Backdrop(Backdrop),
    /// Path of the window background image, empty for none.
    BackgroundImage(String),
    /// How the background image is fitted.
    BackgroundStretch(Stretch),
    /// Opacity of the window background, 0..=100.
    BackgroundOpacity(u8),
    /// Themes per library page, 1..=100.
    LibraryPagination(u8),
    /// How strongly the library grid adapts to the window width, 0..=100.
    AdaptiveLayout(u8),
    /// Margin of the adaptive grid, 5..=25.
    AdaptiveMargin(u8),
    /// Whether library cards preview the theme.
    LibraryPreview(bool),
    /// Whether library cards hide their details.
    LibraryPreviewHide(bool),
    /// What the library is sorted by.
    LibrarySortMode(SortMode),
    /// Direction of the library sort.
    LibrarySortKind(SortKind),
    /// Whether themes that fail the compatibility check are deleted.
    DeleteCorrupt(bool),
    /// Whether changing the library location moves the themes along.
    LibraryMove(bool),
    /// Whether the tray icon and the app window are shown.
    AppVisible(bool),
    /// Whether closing the Portal exits it instead of hiding it.
    AppExit(bool),
    /// Whether the hint about the notification area icon is still shown.
    HintTrayIcon(bool),
    /// The engine that plays Gif wallpapers.
    GifEngine(EngineType),
    /// The engine that plays Url wallpapers.
    UrlEngine(EngineType),
    /// The engine that plays Web wallpapers.
    WebEngine(EngineType),
    /// The engine that plays Video wallpapers.
    VideoEngine(EngineType),
    /// The engine that plays YouTube wallpapers.
    YouTubeEngine(EngineType),
    /// The engine that plays Application wallpapers.
    ApplicationEngine(EngineType),
    /// Whether wallpapers loop; running wallpapers follow at once (PLAY-01).
    WallpaperLoop(bool),
    /// Whether the `ShuffleMode` call of web wallpapers says shuffle; running pages follow at once (PLAY-01).
    WallpaperShuffle(bool),
    /// Whether the engines may use the GPU; applies the next time a wallpaper starts.
    HardwareAcceleration(bool),
    /// Which input is forwarded to web wallpapers; applies the next time a wallpaper starts.
    InputType(InputType),
    /// How input is read; applies the next time a wallpaper starts.
    InputModuleType(InputModuleType),
    /// Whether input is processed only while the desktop is focused; applies the next time a wallpaper starts.
    InputDesktop(bool),
    /// Whether the web engines accept invalid TLS certificates (D-12); applies the next time a web wallpaper starts.
    AllowInvalidCertificates(bool),
    /// The user's switches of the CEF engine, stored by the service in the legacy dictionary (D-17); applies the next
    /// time a CEF wallpaper starts. Unlike the other changes it has no field in [`PortalSettings`]: the Portal asks
    /// for the list with [`PortalRequest::GetArguments`].
    CefArguments(Vec<SwitchView>),
    /// Whether developer mode is on: the wallpaper's context menu has Inspect and F12 opens the developer tools (D-13);
    /// applies the next time a web wallpaper starts.
    DeveloperMode(bool),
    /// The debugging port of the web engines, 0..=65535, 0 for none; each renderer listens on this port plus its slot.
    /// Applies the next time a web wallpaper starts.
    DeveloperPort(u16),
    /// The user's switches of the WebView2 engine, stored by the service in the legacy list (`"--name"` or
    /// `"--name=value"`, D-17); applies the next time a WebView2 wallpaper starts. Like [`SettingChange::CefArguments`] it
    /// has no field in [`PortalSettings`]: the Portal asks for the list with [`PortalRequest::GetArguments`].
    WebArguments(Vec<SwitchView>),
    /// Whether WebView2 wallpapers run with Edge SmartScreen (D-041, `Engine.WebViewSmartScreen`); applies the next time
    /// a WebView2 wallpaper starts. Appended after [`SettingChange::WebArguments`].
    WebViewSmartScreen(bool),
    /// The monitor the next Use in Per display goes to (D-02, `Engine.ScreenDevice`): the device name of a connected
    /// monitor, or empty for the first one. It changes no renderer. Appended after [`SettingChange::WebViewSmartScreen`].
    ScreenDevice(String),
    /// How wallpapers are spread over the monitors (`Engine.DisplayScreenType`, D-04, D-09): the service saves it and
    /// applies it at once, so the renderers whose monitor or theme changes restart and the others play on. Appended
    /// after [`SettingChange::ScreenDevice`].
    DisplayScreenType(DisplayScreenType),
    /// Which part of each monitor a wallpaper covers (`Engine.ScreenType`, DESK-04): the service saves it and moves
    /// every surface onto the new area at once, with no restart. Appended after [`SettingChange::DisplayScreenType`].
    ScreenType(ScreenArea),
    /// How the wallpaper is fitted to its surface (`Engine.StretchType`, DESK-05): the service saves it and sends it to
    /// every renderer at once, with no restart. Appended after [`SettingChange::ScreenType`].
    StretchType(Stretch),
    /// Whether the performance rules run at all (`Backgroundog.PerformanceCounter`, PERF-01): the service saves it and
    /// applies it at once. Off, it releases what a rule holds and no rule is evaluated; on, the rules start again.
    /// Appended after [`SettingChange::StretchType`].
    PerformanceCounter(bool),
    /// What `condition` does to the wallpaper (`Backgroundog.*Performance`, PERF-01): Close, Pause or Resume. The service
    /// saves it and applies it at once: a new action applies, Resume releases the wallpaper after the recovery
    /// debounce. Appended after [`SettingChange::PerformanceCounter`].
    PerformanceAction {
        /// The rule that is changed.
        condition: RuleCondition,
        /// What the rule does while it holds.
        action: FullScreenAction,
    },
    /// How a pause is carried out (`Backgroundog.PausePerformanceType`, PLAY-05): the service saves it and sends it to
    /// every renderer, which uses it from its next pause. Appended after [`SettingChange::PerformanceAction`].
    PausePerformanceType(PauseKind),
    /// Which monitors a fullscreen application affects (`Backgroundog.FullScreenScope`); read by the rules at once.
    FullScreenScope(FullScreenScope),
    /// The processor load that triggers the processor rule, 0..=100 percent (`Backgroundog.ProcessorUsage`).
    ProcessorUsage(u8),
    /// The graphics load that triggers the graphics rule, 0..=100 percent (`Backgroundog.GraphicUsage`).
    GraphicUsage(u8),
    /// The memory load that triggers the memory rule, 0..=100 percent (`Backgroundog.MemoryUsage`).
    MemoryUsage(u8),
    /// The battery charge at or below which the battery rule triggers, 0..=100 percent (`Backgroundog.BatteryUsage`).
    BatteryUsage(u8),
    /// The ping that triggers the network rule, 0..=1000 milliseconds (`Backgroundog.PingValue`).
    PingValue(u16),
    /// The host the ping goes to, one of the [`PING_HOSTS`] (`Backgroundog.PingType`).
    PingType(String),
    /// The upload speed that triggers the network rule, 0..=99999999 in the unit of [`SettingChange::UploadType`].
    UploadValue(u32),
    /// The unit of the upload speed, one of the [`STORAGE_UNITS`] (`Backgroundog.UploadType`).
    UploadType(String),
    /// The download speed that triggers the network rule, 0..=99999999 in the unit of [`SettingChange::DownloadType`].
    DownloadValue(u32),
    /// The unit of the download speed, one of the [`STORAGE_UNITS`] (`Backgroundog.DownloadType`).
    DownloadType(String),
    /// The graphics adapter that is measured, empty for the default (`Backgroundog.GraphicAdapter`).
    GraphicAdapter(String),
    /// The network adapter that is measured, empty for the default (`Backgroundog.NetworkAdapter`).
    NetworkAdapter(String),
    /// The Engine Volume, 0..=100 (`Engine.WallpaperVolume`, PLAY-02): the service clamps and saves it and every running
    /// wallpaper follows at once, multiplied with the volume of its own set. Appended after [`SettingChange::NetworkAdapter`].
    WallpaperVolume(u8),
    /// Whether the wallpaper plays sound only while the desktop is the foreground window (`Engine.VolumeDesktop`,
    /// PLAY-03): saved and applied at once. Appended after [`SettingChange::WallpaperVolume`].
    VolumeDesktop(bool),
    /// Whether the wallpaper plays sound only while no other application plays sound (`Engine.VolumeSilent`, PLAY-04):
    /// saved and applied at once. Appended after [`SettingChange::VolumeDesktop`].
    VolumeSilent(bool),
    /// How often, in seconds, the others-silent rule looks for another application's sound, 1..=10
    /// (`Engine.VolumeSilentSensitivity`, PLAY-04). Appended after [`SettingChange::VolumeSilent`].
    VolumeSilentSensitivity(u8),
    /// The language of the Portal and the service (`General.Culture`, UI-06): `None` follows the OS language, `Some` holds
    /// one of the 25 two-letter codes. The service accepts only those, stores the code in capitals as the legacy file does
    /// and tells every Portal; each Portal applies it at once. Appended after [`SettingChange::VolumeSilentSensitivity`].
    Culture(Option<String>),
    /// Whether the system is kept awake while a wallpaper plays (`Engine.StayAwake`, DESK-11): saved and applied at once
    /// by the keep-awake module, which exists only while this is on. Appended after [`SettingChange::Culture`].
    StayAwake(bool),
    /// Whether the Windows desktop picture follows the theme's thumbnail (`Engine.BackgroundImage`, DESK-09). Appended
    /// after [`SettingChange::StayAwake`].
    WallpaperBackgroundImage(bool),
    /// Whether turning the picture on also turns the Windows slideshow off (`Engine.DisableSlideshow`, DESK-09): the
    /// footer checkbox of Background Image, a key of its own. Appended after [`SettingChange::WallpaperBackgroundImage`].
    DisableSlideshow(bool),
    /// Whether applying a wallpaper turns the Windows slideshow off (`Engine.DisableSlideshowLive`, DESK-09). Turning it
    /// on while a wallpaper is applied and the slideshow is active turns the slideshow off first; when that fails the
    /// change is answered with [`PortalEvent::Rejected`]. Appended after [`SettingChange::DisableSlideshow`].
    DisableSlideshowLive(bool),
    /// Hours the store listing and its cards stay cached, 1..=24 (`Portal.StoreDuration`, Store Refresh). Appended after
    /// [`SettingChange::DisableSlideshowLive`]; the service reads it at the next index or card fetch.
    StoreDuration(u8),
    /// Whether a finished store install becomes the wallpaper where Use would put it (`Engine.StoreStart`, Auto Start of the
    /// store). Appended after [`SettingChange::StoreDuration`]; the service reads it when an install finishes.
    StoreStart(bool),
    /// Whether adult wallpapers of the store are shown (`Portal.StoreAdult`, Unsafe Content). Appended after
    /// [`SettingChange::StoreStart`].
    StoreAdult(bool),
    /// Whether a store card the pointer rests on plays its preview (`Portal.StorePreview`). Appended after
    /// [`SettingChange::StoreAdult`].
    StorePreview(bool),
    /// Whether the title strip of a store card hides while its preview plays (`Portal.StorePreviewHide`, Hide Details of Store
    /// Preview). Appended after [`SettingChange::StorePreview`].
    StorePreviewHide(bool),
    /// How many cards a page of the store shows, 1..=100 (`Portal.StorePagination`). Appended after
    /// [`SettingChange::StorePreviewHide`].
    StorePagination(u8),
    /// Whether deleting a theme asks first (`Library.DeleteConfirm`, Deletion Confirmation; Round C, THEM-03): saved at once.
    /// Appended after [`SettingChange::StorePagination`].
    DeleteConfirm(bool),
    /// Whether a created theme becomes the wallpaper where Use would put it (`Engine.LibraryStart`, Auto Start of the
    /// created theme; Round C, THEM-01): read when a create finishes. Appended after [`SettingChange::DeleteConfirm`].
    LibraryStart(bool),
    /// The person's answer to the data consent question (Round D, D-42): the two data switches and the answer in one write, so
    /// there is no moment with one of them stored and not the other. `telemetry` is `General.TelemetryData` (Share Usage
    /// Statistics) and `exception` is `General.ExceptionData` (Share Error Reports); `General.ConsentAnswered` becomes true. Appended
    /// after [`SettingChange::LibraryStart`].
    DataConsent {
        /// Whether usage statistics may be posted.
        telemetry: bool,
        /// Whether crash reports may be written and sent.
        exception: bool,
    },
    /// Cycling on or off (`Cycling.Active`, Round D, SVC-01): the module and its timer start or stop at once. Appended after
    /// [`SettingChange::DataConsent`].
    CyclingActive(bool),
    /// Seconds between two wallpapers (`Cycling.TransitionTime`), clamped to 10..=99999. Appended after
    /// [`SettingChange::CyclingActive`].
    CyclingTime(u32),
    /// Random or Sequential (`Cycling.TransitionType`). Appended after [`SettingChange::CyclingTime`].
    CyclingMode(TransitionCycleType),
    /// How several monitors are treated (`Cycling.MonitorType`, D-20). Appended after [`SettingChange::CyclingMode`].
    CyclingMonitors(CycleMonitorType),
    /// Add to Cycle or Remove from Cycle for the theme in `folder` (`Cycling.Exclusion`): `excluded` is whether the theme is
    /// skipped afterwards. A folder that is already in the wanted state changes and writes nothing. Appended after
    /// [`SettingChange::CyclingMonitors`].
    CyclingExclude {
        /// The theme's folder name in the library: one plain name, never a path.
        folder: String,
        /// Whether cycling skips the theme afterwards.
        excluded: bool,
    },
    /// Reset Cycle List: nothing is excluded any more (an empty list writes nothing). Appended after
    /// [`SettingChange::CyclingExclude`].
    CyclingResetList,
    /// Discord Rich Presence on or off (`Hook.DiscordConnect`, Round D, SVC-02): the Discord module starts or stops at once.
    /// Appended after [`SettingChange::CyclingResetList`].
    DiscordConnect(bool),
    /// Connection Refresh on or off (`Hook.DiscordRefreshConnect`): the presence is sent again every interval. Appended after
    /// [`SettingChange::DiscordConnect`].
    DiscordRefresh(bool),
    /// Seconds between two refreshes (`Hook.DiscordRefreshDelay`), clamped to 60..=3600. Appended after
    /// [`SettingChange::DiscordRefresh`].
    DiscordDelay(u32),
    /// Update Channel (`Update.ChannelType`; Round E, SVC-03): Default is `Release`, Developer is `PreRelease`. Appended after
    /// [`SettingChange::DiscordDelay`].
    UpdateChannel(UpdateChannelType),
    /// Update Method (`Update.ExtensionType`): the package kind a download fetches. Appended after
    /// [`SettingChange::UpdateChannel`].
    UpdateExtension(UpdateExtensionType),
    /// Download Bandwidth Limit (`Update.LimitValue` and `Update.LimitType`), sent together: `value` is clamped to
    /// 0..=99999999 (0 means no limit) and `unit` is Kilobyte, Megabyte or Gigabyte, or the unit already stored (a larger unit
    /// a legacy file holds is kept until the user picks one). Appended after [`SettingChange::UpdateExtension`].
    UpdateLimit {
        /// The limit per second in `unit`; 0 is no limit.
        value: u32,
        /// One of the [`STORAGE_UNITS`] names.
        unit: String,
    },
    /// Automatic Update on or off (`Update.Auto`). Appended after [`SettingChange::UpdateLimit`].
    UpdateAuto(bool),
    /// How the Check Will be Performed (`Update.AutoType`). Appended after [`SettingChange::UpdateAuto`].
    UpdateAutoType(UpdateAutoType),
}

/// The hosts the ping of the network rule can go to, as the legacy `PingType` keys.
pub const PING_HOSTS: [&str; 8] = [
    "Bing",
    "Baidu",
    "Yahoo",
    "Google",
    "Yandex",
    "Microsoft",
    "Cloudflare",
    "DuckDuckGo",
];

/// The units of the upload and download thresholds, as the legacy `StorageType` names, smallest first.
pub const STORAGE_UNITS: [&str; 10] = [
    "Bit",
    "Byte",
    "Kilobyte",
    "Megabyte",
    "Gigabyte",
    "Terabyte",
    "Petabyte",
    "Exabyte",
    "Zetabyte",
    "Yottabyte",
];

/// The longest adapter text, in characters, the service accepts.
pub const MAX_ADAPTER_TEXT: usize = 256;

/// The performance keys the Portal shows (PERF-01, D-26): the service is their only writer.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct PerformanceView {
    /// Whether the performance rules run at all.
    pub counter: bool,
    /// How a pause is carried out.
    pub pause: PauseKind,
    /// Which monitors a fullscreen application affects.
    pub scope: FullScreenScope,
    /// What every condition does, in [`RuleCondition::ORDER`].
    pub actions: Vec<(RuleCondition, FullScreenAction)>,
    /// The processor load threshold in percent.
    pub processor_usage: u8,
    /// The graphics load threshold in percent.
    pub graphic_usage: u8,
    /// The memory load threshold in percent.
    pub memory_usage: u8,
    /// The battery charge threshold in percent.
    pub battery_usage: u8,
    /// The ping threshold in milliseconds.
    pub ping_value: u16,
    /// The host the ping goes to.
    pub ping_type: String,
    /// The upload threshold in the unit of `upload_type`.
    pub upload_value: u32,
    /// The unit of the upload threshold.
    pub upload_type: String,
    /// The download threshold in the unit of `download_type`.
    pub download_value: u32,
    /// The unit of the download threshold.
    pub download_type: String,
    /// The graphics adapter that is measured, empty for the default.
    pub graphic_adapter: String,
    /// The network adapter that is measured, empty for the default.
    pub network_adapter: String,
}

impl PerformanceView {
    /// Applies `change` when it is a performance key; every other change leaves the view as it is.
    pub fn apply(&mut self, change: &SettingChange) {
        match change {
            SettingChange::PerformanceCounter(value) => self.counter = *value,
            SettingChange::PerformanceAction { condition, action } => {
                match self.actions.iter_mut().find(|(known, _)| known == condition) {
                    Some((_, current)) => *current = *action,
                    None => self.actions.push((*condition, *action)),
                }
            }
            SettingChange::PausePerformanceType(value) => self.pause = *value,
            SettingChange::FullScreenScope(value) => self.scope = *value,
            SettingChange::ProcessorUsage(value) => self.processor_usage = *value,
            SettingChange::GraphicUsage(value) => self.graphic_usage = *value,
            SettingChange::MemoryUsage(value) => self.memory_usage = *value,
            SettingChange::BatteryUsage(value) => self.battery_usage = *value,
            SettingChange::PingValue(value) => self.ping_value = *value,
            SettingChange::PingType(value) => self.ping_type.clone_from(value),
            SettingChange::UploadValue(value) => self.upload_value = *value,
            SettingChange::UploadType(value) => self.upload_type.clone_from(value),
            SettingChange::DownloadValue(value) => self.download_value = *value,
            SettingChange::DownloadType(value) => self.download_type.clone_from(value),
            SettingChange::GraphicAdapter(value) => self.graphic_adapter.clone_from(value),
            SettingChange::NetworkAdapter(value) => self.network_adapter.clone_from(value),
            _ => {}
        }
    }
}

/// The sound keys the Portal shows (PLAY-02..04): the service is their only writer.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct SoundView {
    /// The Engine Volume, 0..=100.
    pub volume: u8,
    /// Whether sound plays only while the desktop is the foreground window.
    pub desktop: bool,
    /// Whether sound plays only while no other application plays sound.
    pub silent: bool,
    /// The scan period of the others-silent rule in seconds, 1..=10.
    pub sensitivity: u8,
}

impl SoundView {
    /// Applies `change` when it is a sound key; every other change leaves the view as it is.
    pub fn apply(&mut self, change: &SettingChange) {
        match change {
            SettingChange::WallpaperVolume(value) => self.volume = *value,
            SettingChange::VolumeDesktop(value) => self.desktop = *value,
            SettingChange::VolumeSilent(value) => self.silent = *value,
            SettingChange::VolumeSilentSensitivity(value) => self.sensitivity = *value,
            _ => {}
        }
    }
}

/// The settings the Portal shows: a view of the service's settings, never the file (D-11).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct PortalSettings {
    /// Whether the tray icon and the app window are shown.
    pub app_visible: bool,
    /// Whether closing the Portal exits it instead of hiding it.
    pub app_exit: bool,
    /// How Sucrose starts with the OS, 0..=10 (see [`StartupMode::from_run_startup`]).
    pub run_startup: u8,
    /// Light, dark or follow the system.
    pub theme_mode: ThemeMode,
    /// The material behind the window.
    pub backdrop: Backdrop,
    /// Path of the window background image, empty for none.
    pub background_image: String,
    /// How the background image is fitted.
    pub background_stretch: Stretch,
    /// Opacity of the window background, 0..=100.
    pub background_opacity: u8,
    /// Themes per library page.
    pub library_pagination: u8,
    /// How strongly the library grid adapts to the window width.
    pub adaptive_layout: u8,
    /// Margin of the adaptive grid.
    pub adaptive_margin: u8,
    /// Whether library cards preview the theme.
    pub library_preview: bool,
    /// Whether library cards hide their details.
    pub library_preview_hide: bool,
    /// What the library is sorted by.
    pub library_sort_mode: SortMode,
    /// Direction of the library sort.
    pub library_sort_kind: SortKind,
    /// The library folder as configured; empty means the default folder.
    pub library_location: String,
    /// Whether changing the library location moves the themes along.
    pub library_move: bool,
    /// Whether themes that fail the compatibility check are deleted.
    pub delete_corrupt: bool,
    /// Whether the hint about the notification area icon is still shown.
    pub hint_tray_icon: bool,
    /// The engine that plays Gif wallpapers.
    pub gif_engine: EngineType,
    /// The engine that plays Url wallpapers.
    pub url_engine: EngineType,
    /// The engine that plays Web wallpapers.
    pub web_engine: EngineType,
    /// The engine that plays Video wallpapers.
    pub video_engine: EngineType,
    /// The engine that plays YouTube wallpapers.
    pub youtube_engine: EngineType,
    /// The engine that plays Application wallpapers.
    pub application_engine: EngineType,
    /// Whether wallpapers loop.
    pub wallpaper_loop: bool,
    /// Whether the `ShuffleMode` call of web wallpapers says shuffle.
    pub wallpaper_shuffle: bool,
    /// Whether the engines may use the GPU.
    pub hardware_acceleration: bool,
    /// Which input is forwarded to web wallpapers.
    pub input_type: InputType,
    /// How input is read.
    pub input_module_type: InputModuleType,
    /// Whether input is processed only while the desktop is focused.
    pub input_desktop: bool,
    /// Whether the web engines accept invalid TLS certificates.
    pub allow_invalid_certificates: bool,
    /// Whether developer mode is on.
    pub developer_mode: bool,
    /// The debugging port, 0 for none.
    pub developer_port: u16,
    /// Whether WebView2 wallpapers run with Edge SmartScreen.
    pub webview_smartscreen: bool,
    /// The device name of the monitor the next Use in Per display goes to; empty for the first monitor.
    pub screen_device: String,
    /// How wallpapers are spread over the monitors: one per monitor, the same one on every monitor or one across all.
    pub display_screen_type: DisplayScreenType,
    /// Which part of each monitor a wallpaper covers: the working area or the whole display.
    pub screen_type: ScreenArea,
    /// How the wallpaper is fitted to its surface.
    pub stretch: Stretch,
    /// The performance rules and their thresholds (PERF-01); boxed so that the Welcome event stays small.
    pub performance: Box<PerformanceView>,
    /// The volume and the two sound rules (PLAY-02..04).
    pub sound: SoundView,
    /// The stored language code (`General.Culture`, two capital letters), `None` when the OS language is followed (UI-06).
    pub culture: Option<String>,
    /// Whether the system is kept awake while a wallpaper plays (DESK-11).
    pub stay_awake: bool,
    /// Whether the Windows desktop picture follows the theme's thumbnail (`Engine.BackgroundImage`, DESK-09).
    pub wallpaper_background_image: bool,
    /// Whether turning that picture on also turns the Windows slideshow off (`Engine.DisableSlideshow`, DESK-09).
    pub disable_slideshow: bool,
    /// Whether applying a wallpaper turns the Windows slideshow off (`Engine.DisableSlideshowLive`, DESK-09).
    pub disable_slideshow_live: bool,
    /// The `User-Agent` of Sucrose's own HTTP requests: `General.UserAgent` when it matches the pattern the server checks,
    /// else the legacy default (UI-04, 05-05). Web wallpapers are given `General.UserAgent` as it is, so for a hand-edited
    /// value outside the pattern this field and what the web engines send differ. Read-only: no `SettingChange` names it.
    /// Empty only in a default value nothing was reported to.
    pub user_agent: String,
    /// Whether adult wallpapers of the store are shown (`Portal.StoreAdult`, Unsafe Content; Round B, the store page reads it).
    /// Appended after `user_agent`; `SettingChange::StoreAdult` changes it.
    pub store_adult: bool,
    /// How many cards a page of the store shows, 1..=100 (`Portal.StorePagination`). Appended after `store_adult`.
    pub store_pagination: u8,
    /// Whether a store card the pointer rests on plays its preview (`Portal.StorePreview`). Appended after `store_pagination`.
    pub store_preview: bool,
    /// Whether the title strip of a store card hides while its preview plays (`Portal.StorePreviewHide`). Appended after
    /// `store_preview`.
    pub store_preview_hide: bool,
    /// Hours the store listing and its cards stay cached, 1..=24 (`Portal.StoreDuration`, Store Refresh). Appended after
    /// `store_preview_hide`.
    pub store_duration: u8,
    /// Whether a finished store install becomes the wallpaper where Use would put it (`Engine.StoreStart`). Appended after
    /// `store_duration`.
    pub store_start: bool,
    /// Whether deleting a theme asks first (`Library.DeleteConfirm`). Appended after `store_start`; `SettingChange::DeleteConfirm`
    /// changes it.
    pub delete_confirm: bool,
    /// Whether a created theme becomes the wallpaper where Use would put it (`Engine.LibraryStart`). Appended after
    /// `delete_confirm`; `SettingChange::LibraryStart` changes it.
    pub library_start: bool,
    /// Whether usage statistics may be posted (`General.TelemetryData`, Share Usage Statistics; D-42). Appended after
    /// `library_start`; `SettingChange::DataConsent` changes it.
    pub telemetry_data: bool,
    /// Whether crash reports may be written and sent (`General.ExceptionData`, Share Error Reports; D-42). Appended after
    /// `telemetry_data`; `SettingChange::DataConsent` changes it.
    pub exception_data: bool,
    /// Whether the person has answered the data consent question (`General.ConsentAnswered`; D-42). Appended after
    /// `exception_data`; `SettingChange::DataConsent` sets it.
    pub consent_answered: bool,
    /// The random installation ID the posts carry (`General.InstallationId`; D-43), shown on the Other page and copied on
    /// request. Appended after `consent_answered`; `PortalRequest::NewInstallationId` changes it.
    pub installation_id: String,
    /// Whether wallpaper cycling is on (`Cycling.Active`; Round D, SVC-01). Appended after `installation_id`.
    pub cycling_active: bool,
    /// Seconds between two wallpapers (`Cycling.TransitionTime`), 10..=99999. Appended after `cycling_active`.
    pub cycling_time: u32,
    /// Random or Sequential (`Cycling.TransitionType`). Appended after `cycling_time`.
    pub cycling_mode: TransitionCycleType,
    /// How several monitors are treated (`Cycling.MonitorType`, D-20). Appended after `cycling_mode`.
    pub cycling_monitors: CycleMonitorType,
    /// The folders cycling skips (`Cycling.Exclusion`), at most [`MAX_CYCLING_EXCLUSION`] names of at most
    /// [`MAX_CYCLING_FOLDER`] bytes. Appended after `cycling_monitors`.
    pub cycling_exclusion: Vec<String>,
    /// Whether the Discord presence is on (`Hook.DiscordConnect`; Round D, SVC-02). Appended after `cycling_exclusion`.
    pub discord_connect: bool,
    /// Whether the presence is sent again every interval (`Hook.DiscordRefreshConnect`). Appended after `discord_connect`.
    pub discord_refresh: bool,
    /// Seconds between two refreshes (`Hook.DiscordRefreshDelay`), 60..=3600. Appended after `discord_refresh`.
    pub discord_delay: u32,
    /// When updates were last checked, as the settings keep the text (`Update.Time`; Round E, SVC-03): the local date and time of
    /// the check, or [`LEGACY_MIN_TIME`] when none was made. Read-only: no `SettingChange` names it. Appended after `discord_delay`.
    pub update_time: String,
    /// The release channel updates come from (`Update.ChannelType`; Round E, SVC-03). Appended after `update_time`.
    pub update_channel: UpdateChannelType,
    /// The package kind an update downloads (`Update.ExtensionType`). Appended after `update_channel`.
    pub update_extension: UpdateExtensionType,
    /// The download limit in `update_limit_type` units per second, 0..=99999999 (`Update.LimitValue`); 0 is no limit. Appended
    /// after `update_extension`.
    pub update_limit_value: u32,
    /// The unit of the download limit as the legacy storage type name (`Update.LimitType`); a legacy file can hold a larger
    /// unit than the Portal offers. Appended after `update_limit_value`.
    pub update_limit_type: String,
    /// Whether updates are checked automatically (`Update.Auto`). Appended after `update_limit_type`.
    pub update_auto: bool,
    /// How visible an automatic check is (`Update.AutoType`). Appended after `update_auto`.
    pub update_auto_type: UpdateAutoType,
}

/// The `Update.Time` text of a settings file that never saw a check: the legacy minimum date and time.
pub const LEGACY_MIN_TIME: &str = "0001-01-01T00:00:00";

impl Default for PortalSettings {
    /// The legacy defaults of every shown setting, for a view that nothing has been reported to yet and for tests.
    fn default() -> Self {
        Self {
            app_visible: true,
            app_exit: true,
            run_startup: 0,
            theme_mode: ThemeMode::default(),
            backdrop: Backdrop::default(),
            background_image: String::new(),
            background_stretch: Stretch::default(),
            background_opacity: 100,
            library_pagination: 30,
            adaptive_layout: 0,
            adaptive_margin: 5,
            library_preview: false,
            library_preview_hide: false,
            library_sort_mode: SortMode::default(),
            library_sort_kind: SortKind::default(),
            library_location: String::new(),
            library_move: true,
            delete_corrupt: false,
            hint_tray_icon: true,
            gif_engine: EngineType::MpvPlayerLive,
            url_engine: EngineType::CefSharpLive,
            web_engine: EngineType::CefSharpLive,
            video_engine: EngineType::MpvPlayerLive,
            youtube_engine: EngineType::CefSharpLive,
            application_engine: EngineType::AuroraLive,
            wallpaper_loop: true,
            wallpaper_shuffle: true,
            hardware_acceleration: true,
            input_type: InputType::MouseKeyboard,
            input_module_type: InputModuleType::RawInput,
            input_desktop: false,
            allow_invalid_certificates: false,
            developer_mode: false,
            developer_port: 0,
            webview_smartscreen: false,
            screen_device: String::new(),
            display_screen_type: DisplayScreenType::PerDisplay,
            screen_type: ScreenArea::default(),
            stretch: Stretch::default(),
            performance: Box::default(),
            sound: SoundView::default(),
            culture: None,
            stay_awake: false,
            wallpaper_background_image: false,
            disable_slideshow: false,
            disable_slideshow_live: false,
            user_agent: String::new(),
            store_adult: true,
            store_pagination: 30,
            store_preview: false,
            store_preview_hide: false,
            store_duration: 3,
            store_start: true,
            delete_confirm: true,
            library_start: true,
            telemetry_data: false,
            exception_data: false,
            consent_answered: false,
            installation_id: String::new(),
            cycling_active: false,
            cycling_time: 1800,
            cycling_mode: TransitionCycleType::default(),
            cycling_monitors: CycleMonitorType::default(),
            cycling_exclusion: Vec::new(),
            discord_connect: true,
            discord_refresh: true,
            discord_delay: 60,
            update_time: LEGACY_MIN_TIME.to_owned(),
            update_channel: UpdateChannelType::default(),
            update_extension: UpdateExtensionType::default(),
            update_limit_value: 500,
            update_limit_type: "Megabyte".to_owned(),
            update_auto: true,
            update_auto_type: UpdateAutoType::default(),
        }
    }
}

impl PortalSettings {
    /// Applies `change`: sets exactly the field it names.
    pub fn apply(&mut self, change: &SettingChange) {
        match change {
            SettingChange::ThemeMode(value) => self.theme_mode = *value,
            SettingChange::Backdrop(value) => self.backdrop = *value,
            SettingChange::BackgroundImage(value) => self.background_image.clone_from(value),
            SettingChange::BackgroundStretch(value) => self.background_stretch = *value,
            SettingChange::BackgroundOpacity(value) => self.background_opacity = *value,
            SettingChange::LibraryPagination(value) => self.library_pagination = *value,
            SettingChange::AdaptiveLayout(value) => self.adaptive_layout = *value,
            SettingChange::AdaptiveMargin(value) => self.adaptive_margin = *value,
            SettingChange::LibraryPreview(value) => self.library_preview = *value,
            SettingChange::LibraryPreviewHide(value) => self.library_preview_hide = *value,
            SettingChange::LibrarySortMode(value) => self.library_sort_mode = *value,
            SettingChange::LibrarySortKind(value) => self.library_sort_kind = *value,
            SettingChange::DeleteCorrupt(value) => self.delete_corrupt = *value,
            SettingChange::LibraryMove(value) => self.library_move = *value,
            SettingChange::AppVisible(value) => self.app_visible = *value,
            SettingChange::AppExit(value) => self.app_exit = *value,
            SettingChange::HintTrayIcon(value) => self.hint_tray_icon = *value,
            SettingChange::GifEngine(value) => self.gif_engine = *value,
            SettingChange::UrlEngine(value) => self.url_engine = *value,
            SettingChange::WebEngine(value) => self.web_engine = *value,
            SettingChange::VideoEngine(value) => self.video_engine = *value,
            SettingChange::YouTubeEngine(value) => self.youtube_engine = *value,
            SettingChange::ApplicationEngine(value) => self.application_engine = *value,
            SettingChange::WallpaperLoop(value) => self.wallpaper_loop = *value,
            SettingChange::WallpaperShuffle(value) => self.wallpaper_shuffle = *value,
            SettingChange::HardwareAcceleration(value) => self.hardware_acceleration = *value,
            SettingChange::InputType(value) => self.input_type = *value,
            SettingChange::InputModuleType(value) => self.input_module_type = *value,
            SettingChange::InputDesktop(value) => self.input_desktop = *value,
            SettingChange::AllowInvalidCertificates(value) => self.allow_invalid_certificates = *value,
            // The switches are not part of the view: the Portal asks for them.
            SettingChange::CefArguments(_) | SettingChange::WebArguments(_) => {}
            SettingChange::DeveloperMode(value) => self.developer_mode = *value,
            SettingChange::DeveloperPort(value) => self.developer_port = *value,
            SettingChange::WebViewSmartScreen(value) => self.webview_smartscreen = *value,
            SettingChange::ScreenDevice(value) => self.screen_device.clone_from(value),
            SettingChange::DisplayScreenType(value) => self.display_screen_type = *value,
            SettingChange::ScreenType(value) => self.screen_type = *value,
            SettingChange::StretchType(value) => self.stretch = *value,
            SettingChange::Culture(value) => self.culture.clone_from(value),
            SettingChange::StayAwake(value) => self.stay_awake = *value,
            SettingChange::WallpaperBackgroundImage(value) => self.wallpaper_background_image = *value,
            SettingChange::DisableSlideshow(value) => self.disable_slideshow = *value,
            SettingChange::DisableSlideshowLive(value) => self.disable_slideshow_live = *value,
            SettingChange::StoreDuration(value) => self.store_duration = *value,
            SettingChange::StoreStart(value) => self.store_start = *value,
            SettingChange::StoreAdult(value) => self.store_adult = *value,
            SettingChange::StorePreview(value) => self.store_preview = *value,
            SettingChange::StorePreviewHide(value) => self.store_preview_hide = *value,
            SettingChange::StorePagination(value) => self.store_pagination = *value,
            SettingChange::DeleteConfirm(value) => self.delete_confirm = *value,
            SettingChange::LibraryStart(value) => self.library_start = *value,
            SettingChange::DataConsent { telemetry, exception } => {
                self.telemetry_data = *telemetry;
                self.exception_data = *exception;
                self.consent_answered = true;
            }
            SettingChange::CyclingActive(value) => self.cycling_active = *value,
            SettingChange::CyclingTime(value) => self.cycling_time = *value,
            SettingChange::CyclingMode(value) => self.cycling_mode = *value,
            SettingChange::CyclingMonitors(value) => self.cycling_monitors = *value,
            SettingChange::CyclingExclude { folder, excluded } => {
                let listed = self.cycling_exclusion.iter().any(|name| name == folder);
                if *excluded && !listed {
                    self.cycling_exclusion.push(folder.clone());
                } else if !*excluded {
                    self.cycling_exclusion.retain(|name| name != folder);
                }
            }
            SettingChange::CyclingResetList => self.cycling_exclusion.clear(),
            SettingChange::DiscordConnect(value) => self.discord_connect = *value,
            SettingChange::DiscordRefresh(value) => self.discord_refresh = *value,
            SettingChange::DiscordDelay(value) => self.discord_delay = *value,
            SettingChange::UpdateChannel(value) => self.update_channel = *value,
            SettingChange::UpdateExtension(value) => self.update_extension = *value,
            SettingChange::UpdateLimit { value, unit } => {
                self.update_limit_value = *value;
                self.update_limit_type.clone_from(unit);
            }
            SettingChange::UpdateAuto(value) => self.update_auto = *value,
            SettingChange::UpdateAutoType(value) => self.update_auto_type = *value,
            sound @ (SettingChange::WallpaperVolume(_)
            | SettingChange::VolumeDesktop(_)
            | SettingChange::VolumeSilent(_)
            | SettingChange::VolumeSilentSensitivity(_)) => self.sound.apply(sound),
            performance => self.performance.apply(performance),
        }
    }
}

/// What the service is doing, for the Portal's status.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct RuntimeState {
    /// Folder name of the selected theme, if any.
    pub selected: Option<String>,
    /// Whether a wallpaper renderer runs.
    pub running: bool,
    /// What a performance rule does to the wallpaper now.
    pub rule: RuleState,
    /// The condition that holds the wallpaper while `rule` is not `None`: every surface names the same first match
    /// (D-25, D-27).
    pub rule_condition: Option<RuleCondition>,
    /// Whether the library is being moved.
    pub library_moving: bool,
    /// Whether the tray icon exists.
    pub tray_visible: bool,
    /// The monitor and the engine of each wallpaper that runs now, by monitor in the service's slot order. The Portal
    /// reads it to decide whether a changed setting needs the restart prompt (D-17).
    pub running_engines: Vec<(String, EngineType)>,
    /// What every monitor shows (D-02, D-07, D-08): the connected monitors from left to right, then the stored
    /// assignments of monitors that are not connected; at most [`MAX_DISPLAYS`].
    pub displays: Vec<DisplayView>,
}

/// One monitor, or the stored assignment of a monitor that is not connected, as the Portal shows it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct DisplayView {
    /// The stable id the assignment is stored under (the device path, else the device name).
    pub monitor_id: String,
    /// The device name (`\\.\DISPLAY9`); the name stored with the assignment for a monitor that is not connected.
    pub device_name: String,
    /// The number shown on the monitor: the trailing number of the device name, else its 1-based position from the left.
    pub number: u8,
    /// The monitor rectangle `[left, top, right, bottom]` in virtual-desktop pixels; zeros when not connected.
    pub rect: [i32; 4],
    /// Whether this is the primary monitor.
    pub primary: bool,
    /// Whether the monitor is connected now.
    pub connected: bool,
    /// The folder name of the theme assigned to it, if any.
    pub theme: Option<String>,
    /// Whether a renderer plays on it now.
    pub running: bool,
    /// The engine that plays there, when one does.
    pub engine: Option<EngineType>,
}

/// What a performance rule does to the wallpaper.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleState {
    /// No rule acts.
    None,
    /// A rule paused the wallpaper.
    Paused,
    /// A rule closed the wallpaper.
    Closed,
}

/// The outcome of a [`PortalRequest::Use`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum UseOutcome {
    /// The theme is the wallpaper now.
    Applied,
    /// The theme was not applied, for a reason the Portal can explain.
    Refused(UseRefusal),
    /// Applying failed unexpectedly.
    Failed {
        /// One sentence saying what went wrong.
        reason: String,
    },
}

/// Why a theme cannot be used.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseRefusal {
    /// No such theme folder.
    NotFound,
    /// The theme's files are damaged.
    Corrupt,
    /// The theme's type is one this build does not play yet.
    TypeNotPlayable,
    /// The theme needs a newer Sucrose.
    NewerVersion,
    /// A performance rule paused the wallpaper.
    RulePaused,
    /// A performance rule closed the wallpaper.
    RuleClosed,
    /// The library is being moved.
    Moving,
    /// The wallpaper cannot be shown now (no monitor, no player).
    Unavailable,
    /// No installed engine can play the theme's type (D-11).
    NoEngine,
}

/// What the library maintenance did.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaintainReport {
    /// Showcase themes copied into the library.
    pub showcase_copied: u32,
    /// Corrupt themes moved out of the library.
    pub corrupt_moved: u32,
    /// Corrupt themes left where they are.
    pub corrupt_skipped: u32,
}

/// The outcome of a [`PortalRequest::MoveLibrary`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum MoveOutcome {
    /// The themes moved to the new folder.
    Moved,
    /// Only the location changed; the themes stayed.
    Changed,
    /// The move was refused.
    Refused(MoveRefusal),
    /// The move failed unexpectedly.
    Failed {
        /// One sentence saying what went wrong.
        reason: String,
    },
}

/// Why the library cannot be moved there.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveRefusal {
    /// The destination holds files already.
    NotEmpty,
    /// The destination cannot be written.
    NotWritable,
    /// The destination lies inside the library or the library inside it.
    Nested,
    /// Another move or a theme change is running.
    Busy,
    /// The destination is the current library.
    Same,
    /// The destination does not exist.
    Missing,
    /// macOS keeps the destination from Sucrose (06-71, D-18): nothing was moved, or everything was put back.
    Denied,
}

/// Memory use of the Sucrose processes, in bytes.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct MemoryReport {
    /// The service.
    pub service: u64,
    /// Each renderer.
    pub renderers: Vec<u64>,
    /// The Portal itself, as it measured it.
    pub portal: u64,
}

/// How Sucrose starts with the OS, as found now.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupInfo {
    /// The mode the settings ask for.
    pub mode: StartupMode,
    /// Whether the OS entry for that mode exists.
    pub entry_present: bool,
    /// Whether the OS turned the entry off (for example in Task Manager).
    pub disabled_by_os: bool,
    /// Whether an entry of the C# app exists.
    pub legacy_entry: bool,
    /// Why the last `SetStartup` request did not end in the mode it asked for, when the service knows; `None` for every
    /// answer that is not the answer to such a request. Appended under protocol 14 (D-033).
    pub refusal: Option<StartupRefusal>,
}

/// Why a `SetStartup` request did not take effect, so the Portal can say so. Appended under protocol 14: `StartupInfo`
/// is postcard and a value of this type is only ever sent after the fields before it.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupRefusal {
    /// The user refused the Windows administrator prompt of Priority startup (sent from the Priority plan on).
    UacRefused,
    /// The scheduled task of Scheduler startup could not be created or updated.
    SchedulerFailed,
    /// The OS did not keep the new entry when it was read back, so the previous setting was restored.
    EntryNotKept,
}

/// How Sucrose starts with the OS.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupMode {
    /// Not at all.
    None,
    /// A startup entry.
    Normal,
    /// An elevated startup entry.
    Priority,
    /// A scheduler task.
    Scheduler,
}

impl StartupMode {
    /// The mode of a stored `RunStartup` value: 1, 2 and 3 are the entries, 0 and everything above (the legacy range
    /// goes to 10) is off.
    pub fn from_run_startup(value: u8) -> Self {
        match value {
            1 => Self::Normal,
            2 => Self::Priority,
            3 => Self::Scheduler,
            _ => Self::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::version::LegacyVersion;

    use super::*;
    use crate::frame::MAX_FRAME;

    /// The wire index of a value: postcard's first byte for an enum with fewer than 128 variants.
    fn index<T: Serialize>(value: &T) -> u8 {
        postcard::to_stdvec(value).expect("encode")[0]
    }

    fn view() -> PortalSettings {
        PortalSettings::default()
    }

    fn engine_report() -> EngineReportView {
        EngineReportView {
            engines: vec![EngineStateView {
                engine: EngineType::MpvPlayerLive,
                state: EngineState::Ready { version: None },
            }],
            supported: vec![WallpaperType::Video, WallpaperType::Web],
            playable: vec![WallpaperType::Video],
            offered: vec![OfferedView {
                kind: WallpaperType::Video,
                engines: vec![EngineType::MpvPlayerLive],
            }],
            fallbacks: vec![FallbackView {
                kind: WallpaperType::Web,
                configured: EngineType::WebViewLive,
                playing: EngineType::CefSharpLive,
                notify: true,
                cause: FallbackCauseView::Unavailable,
            }],
        }
    }

    fn runtime() -> RuntimeState {
        RuntimeState {
            selected: None,
            running: false,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: false,
            running_engines: Vec::new(),
            displays: Vec::new(),
        }
    }

    #[test]
    fn input_and_focus_causes_and_the_requests_about_them_round_trip() {
        for (request, kind) in [
            (PortalRequest::ReadPermissions, "ReadPermissions"),
            (PortalRequest::AskAccessibility, "AskAccessibility"),
        ] {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
            assert_eq!(request.kind(), kind);
        }
        let every = [
            PermissionCause::SystemAudioDenied,
            PermissionCause::InputMonitoringNotAsked,
            PermissionCause::InputMonitoringDenied,
            PermissionCause::AccessibilityMissing,
            PermissionCause::AccessibilityGranted,
            PermissionCause::RevealDesktop,
        ];
        let each = every.map(|cause| vec![cause]);
        for causes in [Vec::new(), every.to_vec()].into_iter().chain(each) {
            let event = PortalEvent::Permissions(PermissionsView { causes });
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn the_portal_protocol_version_is_23_because_a_blocked_network_and_a_refused_folder_are_told() {
        assert_eq!(PORTAL_PROTOCOL_VERSION, 23);
        let bytes = postcard::to_stdvec(&PortalEvent::LocalNetworkBlocked).expect("encode");
        assert_eq!(
            postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"),
            PortalEvent::LocalNetworkBlocked
        );
        // The last variant: the one before it keeps its place.
        let before = postcard::to_stdvec(&PortalEvent::Permissions(PermissionsView::default())).expect("encode");
        assert_eq!(bytes, [before[0] + 1]);
    }

    #[test]
    fn a_fallback_view_round_trips_with_its_cause() {
        for cause in [FallbackCauseView::Unavailable, FallbackCauseView::Codec] {
            let view = FallbackView {
                kind: WallpaperType::Video,
                configured: EngineType::NebulaLive,
                playing: EngineType::MpvPlayerLive,
                notify: true,
                cause,
            };
            let sent = postcard::to_stdvec(&view).expect("encode");
            assert_eq!(postcard::from_bytes::<FallbackView>(&sent).expect("decode"), view);
        }
    }

    #[test]
    fn the_lock_screen_messages_round_trip_under_protocol_19() {
        let choice = LockScreenChoice {
            theme: "Theme One".to_owned(),
            enable: true,
            fit: LockFitView::Fill,
            mute: true,
            sync: false,
        };
        for request in [PortalRequest::GetLockScreen, PortalRequest::ApplyLockScreen(choice)] {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
        assert_eq!(PortalRequest::GetLockScreen.kind(), "GetLockScreen");
        let view = LockScreenView {
            enabled: true,
            theme: "Theme One".to_owned(),
            fit: LockFitView::Center,
            mute: false,
            sync: true,
            applying: false,
            live: LiveSupportView::StillImageOnly,
            build: 26100,
            ubr: 1,
            mode: LockModeView::Picture,
            previous_picture_kept: true,
        };
        let mut events = vec![PortalEvent::LockScreen(view)];
        events.extend([LockProgressView::Waiting, LockProgressView::Applying].map(PortalEvent::LockScreenProgress));
        events.extend(
            [
                LockApplyOutcome::Applied,
                LockApplyOutcome::Refused,
                LockApplyOutcome::Failed,
                LockApplyOutcome::MediumMissing,
                LockApplyOutcome::Busy,
            ]
            .map(PortalEvent::LockScreenApplied),
        );
        for event in events {
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn update_requests_and_events_round_trip() {
        let request = PortalRequest::CheckForUpdates;
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "CheckForUpdates");
        let stop = PortalRequest::StopUpdate;
        let bytes = postcard::to_stdvec(&stop).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), stop);
        assert_eq!(stop.kind(), "StopUpdate");

        let stages = [
            UpdateStage::Checking,
            UpdateStage::UpToDate,
            UpdateStage::Found,
            UpdateStage::Downloading,
            UpdateStage::Verifying,
            UpdateStage::Installing,
            UpdateStage::Failed,
        ];
        let failures = [
            UpdateFailure::NoConnection,
            UpdateFailure::ReleasesUnreadable,
            UpdateFailure::NoInstallerForArch,
            UpdateFailure::DownloadFailed,
            UpdateFailure::Stopped,
            UpdateFailure::VerificationFailed,
            UpdateFailure::InstallerNotStarted,
            UpdateFailure::TemporaryFolder,
        ];
        let mut views: Vec<UpdateView> = stages
            .into_iter()
            .map(|stage| UpdateView {
                stage,
                version: Some("26.11.22.1".to_owned()),
                done: 1024,
                total: 4096,
                failure: None,
                manual: true,
            })
            .collect();
        views.extend(failures.into_iter().map(|failure| UpdateView {
            stage: UpdateStage::Failed,
            version: None,
            done: 0,
            total: 0,
            failure: Some(failure),
            manual: false,
        }));
        for view in views {
            let event = PortalEvent::UpdateState(view);
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn a_culture_change_round_trips_and_changes_only_the_culture_of_the_view() {
        for culture in [Some("DE".to_owned()), None] {
            let change = SettingChange::Culture(culture.clone());
            let bytes = postcard::to_stdvec(&change).expect("encode");
            assert_eq!(postcard::from_bytes::<SettingChange>(&bytes).expect("decode"), change);
            let mut shown = PortalSettings {
                culture: Some("TR".to_owned()),
                ..view()
            };
            shown.apply(&change);
            assert_eq!(shown, PortalSettings { culture, ..view() });
        }
    }

    #[test]
    fn a_stay_awake_change_round_trips_and_changes_only_that_field_of_the_view() {
        for on in [true, false] {
            let change = SettingChange::StayAwake(on);
            let bytes = postcard::to_stdvec(&change).expect("encode");
            assert_eq!(postcard::from_bytes::<SettingChange>(&bytes).expect("decode"), change);
            let mut shown = PortalSettings {
                stay_awake: !on,
                ..view()
            };
            shown.apply(&change);
            assert_eq!(
                shown,
                PortalSettings {
                    stay_awake: on,
                    ..view()
                }
            );
        }
        assert!(!view().stay_awake, "Stay Awake is off until the user turns it on");
    }

    #[test]
    fn the_six_store_changes_round_trip_and_change_only_their_own_field() {
        let from = PortalSettings {
            store_duration: 5,
            store_start: false,
            store_adult: false,
            store_preview: false,
            store_preview_hide: false,
            store_pagination: 12,
            ..view()
        };
        let cases = [
            (
                SettingChange::StoreDuration(9),
                PortalSettings {
                    store_duration: 9,
                    ..from.clone()
                },
            ),
            (
                SettingChange::StoreStart(true),
                PortalSettings {
                    store_start: true,
                    ..from.clone()
                },
            ),
            (
                SettingChange::StoreAdult(true),
                PortalSettings {
                    store_adult: true,
                    ..from.clone()
                },
            ),
            (
                SettingChange::StorePreview(true),
                PortalSettings {
                    store_preview: true,
                    ..from.clone()
                },
            ),
            (
                SettingChange::StorePreviewHide(true),
                PortalSettings {
                    store_preview_hide: true,
                    ..from.clone()
                },
            ),
            (
                SettingChange::StorePagination(40),
                PortalSettings {
                    store_pagination: 40,
                    ..from.clone()
                },
            ),
        ];
        for (change, expected) in cases {
            let bytes = postcard::to_stdvec(&change).expect("encode");
            assert_eq!(postcard::from_bytes::<SettingChange>(&bytes).expect("decode"), change);
            let mut shown = from.clone();
            shown.apply(&change);
            assert_eq!(shown, expected, "{change:?} changes only its own field");
        }
        let defaults = PortalSettings::default();
        assert_eq!(
            (defaults.store_duration, defaults.store_start),
            (3, true),
            "the legacy defaults"
        );
    }

    #[test]
    fn the_two_library_changes_round_trip_and_change_only_their_own_field() {
        let from = PortalSettings {
            delete_confirm: false,
            library_start: false,
            ..view()
        };
        let cases = [
            (
                SettingChange::DeleteConfirm(true),
                PortalSettings {
                    delete_confirm: true,
                    ..from.clone()
                },
            ),
            (
                SettingChange::LibraryStart(true),
                PortalSettings {
                    library_start: true,
                    ..from.clone()
                },
            ),
        ];
        for (change, expected) in cases {
            let bytes = postcard::to_stdvec(&change).expect("encode");
            assert_eq!(postcard::from_bytes::<SettingChange>(&bytes).expect("decode"), change);
            let mut shown = from.clone();
            shown.apply(&change);
            assert_eq!(shown, expected, "{change:?} changes only its own field");
        }
        let defaults = PortalSettings::default();
        assert_eq!(
            (defaults.delete_confirm, defaults.library_start),
            (true, true),
            "the legacy defaults"
        );
    }

    #[test]
    fn the_three_slideshow_and_background_changes_round_trip_and_change_only_their_own_field() {
        for on in [true, false] {
            let from = PortalSettings {
                wallpaper_background_image: !on,
                disable_slideshow: !on,
                disable_slideshow_live: !on,
                ..view()
            };
            let cases = [
                (
                    SettingChange::WallpaperBackgroundImage(on),
                    PortalSettings {
                        wallpaper_background_image: on,
                        ..from.clone()
                    },
                ),
                (
                    SettingChange::DisableSlideshow(on),
                    PortalSettings {
                        disable_slideshow: on,
                        ..from.clone()
                    },
                ),
                (
                    SettingChange::DisableSlideshowLive(on),
                    PortalSettings {
                        disable_slideshow_live: on,
                        ..from.clone()
                    },
                ),
            ];
            for (change, expected) in cases {
                let bytes = postcard::to_stdvec(&change).expect("encode");
                assert_eq!(postcard::from_bytes::<SettingChange>(&bytes).expect("decode"), change);
                let mut shown = from.clone();
                shown.apply(&change);
                assert_eq!(shown, expected, "{change:?} changes only its own field");
            }
        }
        let event = PortalEvent::BackgroundImageFailed;
        let bytes = postcard::to_stdvec(&event).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        let fresh = view();
        assert!(!fresh.wallpaper_background_image && !fresh.disable_slideshow && !fresh.disable_slideshow_live);
    }

    #[test]
    fn the_desktop_icon_messages_round_trip() {
        for request in [PortalRequest::GetDesktopIcons, PortalRequest::SetDesktopIcons(false)] {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
        for visible in [Some(true), Some(false), None] {
            let event = PortalEvent::DesktopIcons { visible, failed: true };
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn every_sound_change_round_trips_and_changes_only_the_sound_view() {
        let mut shown = view();
        for change in [
            SettingChange::WallpaperVolume(42),
            SettingChange::VolumeDesktop(true),
            SettingChange::VolumeSilent(true),
            SettingChange::VolumeSilentSensitivity(7),
        ] {
            let bytes = postcard::to_stdvec(&change).expect("encode");
            assert_eq!(postcard::from_bytes::<SettingChange>(&bytes).expect("decode"), change);
            let before = shown.clone();

            shown.apply(&change);

            assert_ne!(shown.sound, before.sound, "{change:?} changed nothing");
            let outside = PortalSettings {
                sound: before.sound.clone(),
                ..shown.clone()
            };
            assert_eq!(outside, before, "{change:?} touched a field outside the sound view");
        }
        assert_eq!(
            shown.sound,
            SoundView {
                volume: 42,
                desktop: true,
                silent: true,
                sensitivity: 7
            }
        );
    }

    fn performance_changes() -> Vec<SettingChange> {
        vec![
            SettingChange::PerformanceCounter(true),
            SettingChange::PerformanceAction {
                condition: RuleCondition::Memory,
                action: FullScreenAction::Close,
            },
            SettingChange::PausePerformanceType(PauseKind::Heavy),
            SettingChange::FullScreenScope(FullScreenScope::AffectedMonitor),
            SettingChange::ProcessorUsage(55),
            SettingChange::GraphicUsage(56),
            SettingChange::MemoryUsage(57),
            SettingChange::BatteryUsage(58),
            SettingChange::PingValue(321),
            SettingChange::PingType("Google".to_owned()),
            SettingChange::UploadValue(12),
            SettingChange::UploadType("Megabyte".to_owned()),
            SettingChange::DownloadValue(34),
            SettingChange::DownloadType("Gigabyte".to_owned()),
            SettingChange::GraphicAdapter("Adapter A".to_owned()),
            SettingChange::NetworkAdapter("Ethernet".to_owned()),
        ]
    }

    #[test]
    fn every_performance_change_round_trips_and_changes_only_the_performance_view() {
        let mut shown = view();
        for change in performance_changes() {
            let bytes = postcard::to_stdvec(&change).expect("encode");
            assert_eq!(postcard::from_bytes::<SettingChange>(&bytes).expect("decode"), change);
            let before = shown.clone();

            shown.apply(&change);

            assert_ne!(shown.performance, before.performance, "{change:?} changed nothing");
            let outside = PortalSettings {
                performance: before.performance.clone(),
                ..shown.clone()
            };
            assert_eq!(
                outside, before,
                "{change:?} touched a field outside the performance view"
            );
        }
        let performance = shown.performance;
        assert!(performance.counter);
        assert_eq!(
            performance.actions,
            vec![(RuleCondition::Memory, FullScreenAction::Close)]
        );
        assert_eq!(performance.pause, PauseKind::Heavy);
        assert_eq!(
            [
                performance.processor_usage,
                performance.graphic_usage,
                performance.memory_usage,
                performance.battery_usage
            ],
            [55, 56, 57, 58]
        );
        assert_eq!(performance.ping_value, 321);
        assert_eq!(performance.ping_type, "Google");
        assert_eq!(
            (performance.upload_value, performance.upload_type.as_str()),
            (12, "Megabyte")
        );
        assert_eq!(
            (performance.download_value, performance.download_type.as_str()),
            (34, "Gigabyte")
        );
        assert_eq!(performance.graphic_adapter, "Adapter A");
        assert_eq!(performance.network_adapter, "Ethernet");
    }

    #[test]
    fn a_changed_action_replaces_the_one_in_the_view_and_a_missing_one_is_added() {
        let mut performance = PerformanceView {
            actions: vec![(RuleCondition::Lock, FullScreenAction::Close)],
            ..PerformanceView::default()
        };

        performance.apply(&SettingChange::PerformanceAction {
            condition: RuleCondition::Lock,
            action: FullScreenAction::Resume,
        });
        performance.apply(&SettingChange::PerformanceAction {
            condition: RuleCondition::Focus,
            action: FullScreenAction::Pause,
        });

        assert_eq!(
            performance.actions,
            vec![
                (RuleCondition::Lock, FullScreenAction::Resume),
                (RuleCondition::Focus, FullScreenAction::Pause)
            ]
        );
    }

    #[test]
    fn the_runtime_state_names_the_condition_that_holds_the_wallpaper() {
        let state = RuntimeState {
            rule: RuleState::Paused,
            rule_condition: Some(RuleCondition::Memory),
            ..runtime()
        };

        let bytes = postcard::to_stdvec(&state).expect("encode");

        assert_eq!(postcard::from_bytes::<RuntimeState>(&bytes).expect("decode"), state);
    }

    #[test]
    fn the_ping_hosts_and_storage_units_are_the_legacy_lists() {
        assert_eq!(PING_HOSTS.len(), 8);
        assert_eq!(STORAGE_UNITS[0], "Bit");
        assert_eq!(STORAGE_UNITS[9], "Yottabyte");
    }

    #[test]
    fn portal_request_variants_keep_their_wire_index() {
        let folder = String::new();
        let requests = [
            PortalRequest::Use { folder: folder.clone() },
            PortalRequest::Change(SettingChange::AppExit(true)),
            PortalRequest::SetStartup(StartupMode::None),
            PortalRequest::RefreshStartup,
            PortalRequest::MaintainLibrary,
            PortalRequest::MoveLibrary { destination: folder },
            PortalRequest::DetectEngines,
            PortalRequest::SnoozeFallback {
                engine: EngineType::WebViewLive,
            },
            PortalRequest::GetArguments {
                engine: EngineType::CefSharpLive,
            },
            PortalRequest::RestartWallpapers {
                engines: vec![EngineType::CefSharpLive],
            },
            PortalRequest::OpenDevTools { monitor: String::new() },
            PortalRequest::InstallPrerequisite {
                prerequisite: PrerequisiteView::VcRedist,
            },
            PortalRequest::CancelInstall,
            PortalRequest::RemoveWallpaper { monitor_id: None },
            PortalRequest::OpenProperties { folder: String::new() },
            PortalRequest::ChangeProperty {
                folder: String::new(),
                key: String::new(),
                control: String::new(),
            },
            PortalRequest::CloseProperties { folder: String::new() },
            PortalRequest::RestoreProperties { folder: String::new() },
            PortalRequest::DeletePropertyCopy { folder: String::new() },
            PortalRequest::AddPropertyFile {
                folder: String::new(),
                key: String::new(),
                path: String::new(),
            },
            PortalRequest::DeletePropertyFile {
                folder: String::new(),
                key: String::new(),
                file: String::new(),
            },
            PortalRequest::EditorClosed,
            PortalRequest::GetAdapters,
            PortalRequest::GetDesktopIcons,
            PortalRequest::SetDesktopIcons(true),
            PortalRequest::StoreRefresh,
            PortalRequest::StoreCards { cards: Vec::new() },
            PortalRequest::StorePreview {
                card: StoreCardRef {
                    category: String::new(),
                    key: String::new(),
                },
            },
            PortalRequest::StoreInstall {
                card: StoreCardRef {
                    category: String::new(),
                    key: String::new(),
                },
            },
            PortalRequest::Searched {
                page: SearchPageView::Library,
                query: String::new(),
            },
            PortalRequest::ReportTheme {
                card: StoreCardRef {
                    category: String::new(),
                    key: String::new(),
                },
                reason: ReportReasonView::Spam,
                email: String::new(),
                notes: String::new(),
            },
            PortalRequest::DeleteTheme { folder: String::new() },
            PortalRequest::ImportThemes { paths: Vec::new() },
            PortalRequest::CreateTheme(create_view()),
            PortalRequest::CancelCreate,
            PortalRequest::SaveTheme {
                folder: String::new(),
                edit: edit_view(),
            },
            PortalRequest::ExportTheme {
                folder: String::new(),
                destination: String::new(),
            },
            PortalRequest::PublishTheme {
                folder: String::new(),
                category: String::new(),
            },
            PortalRequest::CancelPublish,
            PortalRequest::NewInstallationId,
        ];
        for (expected, request) in requests.iter().enumerate() {
            assert_eq!(usize::from(index(request)), expected, "{request:?}");
        }
    }

    #[test]
    fn background_image_previous_unknown_keeps_its_wire_index() {
        let event = PortalEvent::BackgroundImagePreviousUnknown;

        assert_eq!(index(&event), 47, "appended after LockScreenApplied");
        assert_eq!(
            index(&PortalEvent::LockScreenApplied(LockApplyOutcome::Applied)),
            index(&event) - 1
        );
        let bytes = postcard::to_stdvec(&event).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
    }

    #[test]
    fn portal_event_variants_keep_their_wire_index() {
        let change = SettingChange::AppExit(true);
        let events = [
            PortalEvent::Welcome {
                settings: view(),
                runtime: runtime(),
            },
            PortalEvent::AlreadyOpen { existing_pid: 1 },
            PortalEvent::Refused { reason: String::new() },
            PortalEvent::Changed(change.clone()),
            PortalEvent::Rejected {
                change,
                reason: String::new(),
            },
            PortalEvent::Runtime(runtime()),
            PortalEvent::UseResult {
                folder: String::new(),
                outcome: UseOutcome::Applied,
            },
            PortalEvent::LibraryMaintained(MaintainReport {
                showcase_copied: 0,
                corrupt_moved: 0,
                corrupt_skipped: 0,
            }),
            PortalEvent::MoveResult(MoveOutcome::Moved),
            PortalEvent::Memory(MemoryReport {
                service: 0,
                renderers: Vec::new(),
                portal: 0,
            }),
            PortalEvent::Startup(StartupInfo {
                mode: StartupMode::None,
                entry_present: false,
                disabled_by_os: false,
                legacy_entry: false,
                refusal: None,
            }),
            PortalEvent::Focus { page: None },
            PortalEvent::Close,
            PortalEvent::Engines(engine_report()),
            PortalEvent::Arguments {
                engine: EngineType::CefSharpLive,
                user: Vec::new(),
                sucrose: Vec::new(),
                defaults: Vec::new(),
            },
            PortalEvent::RestartFailed { reason: String::new() },
            PortalEvent::DevToolsResult { opened: true },
            PortalEvent::InstallProgress(InstallStageView::Verifying),
            PortalEvent::Properties(PropertiesView {
                folder: String::new(),
                kind: "Base".to_owned(),
                blob_id: 1,
                culture: None,
                live_on: Vec::new(),
                engine: None,
            }),
            PortalEvent::PropertiesBlob {
                id: 1,
                seq: 0,
                total: 1,
                bytes: Vec::new(),
            },
            PortalEvent::PropertiesFailed {
                folder: String::new(),
                reason: PropertiesFailure::NotFound,
            },
            PortalEvent::PropertyFileResult {
                folder: String::new(),
                key: String::new(),
                outcome: PropertyFileOutcome::Added,
            },
            PortalEvent::Adapters {
                graphics: Vec::new(),
                network: Vec::new(),
                graphic_selected: String::new(),
                network_selected: String::new(),
            },
            PortalEvent::OpenEditor {
                monitor_id: String::new(),
            },
            PortalEvent::DesktopIcons {
                visible: None,
                failed: false,
            },
            PortalEvent::BackgroundImageFailed,
            PortalEvent::StoreIndex(StoreIndexView {
                stage: StoreStageView::Full,
                source: None,
            }),
            PortalEvent::StoreCard {
                card: StoreCardRef {
                    category: String::new(),
                    key: String::new(),
                },
                ready: false,
            },
            PortalEvent::StorePreview {
                card: StoreCardRef {
                    category: String::new(),
                    key: String::new(),
                },
                ready: false,
            },
            PortalEvent::StoreInstall {
                card: StoreCardRef {
                    category: String::new(),
                    key: String::new(),
                },
                stage: StoreInstallView::Downloading { percent: 0 },
            },
            PortalEvent::Report(ReportStateView::Checking),
            PortalEvent::ThemeDeleted {
                folder: String::new(),
                outcome: DeleteOutcome::Deleted,
            },
            PortalEvent::ImportRow {
                index: 0,
                total: 0,
                file: String::new(),
                outcome: ImportOutcome::Running,
            },
            PortalEvent::ImportDone { imported: 0, total: 0 },
            PortalEvent::CreateProgress(CreateStageView::Copying),
            PortalEvent::ThemeSaved {
                folder: String::new(),
                outcome: SaveOutcome::Missing,
            },
            PortalEvent::ExportResult {
                folder: String::new(),
                outcome: ExportOutcome::Premium,
            },
            PortalEvent::Publish(PublishStageView::Preparing),
            PortalEvent::Settings(view()),
        ];
        for (expected, event) in events.iter().enumerate() {
            assert_eq!(usize::from(index(event)), expected, "{event:?}");
        }
    }

    #[test]
    fn the_adapter_lists_survive_the_wire_and_fit_one_frame() {
        let longest = "N".repeat(255);
        let event = PortalEvent::Adapters {
            graphics: vec!["NVIDIA GeForce RTX 3050".to_owned()],
            network: vec![
                "Intel[R] Wi-Fi 6 AX201 160MHz".to_owned(),
                "Realtek Gaming 2.5GbE".to_owned(),
            ],
            graphic_selected: "NVIDIA GeForce RTX 3050".to_owned(),
            network_selected: "Intel[R] Wi-Fi 6 AX201 160MHz".to_owned(),
        };
        let bytes = postcard::to_stdvec(&event).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        let request = postcard::to_stdvec(&PortalRequest::GetAdapters).expect("encode");
        assert_eq!(
            postcard::from_bytes::<PortalRequest>(&request).expect("decode"),
            PortalRequest::GetAdapters
        );
        // The most a service sends: both lists full of long names.
        let full = PortalEvent::Adapters {
            graphics: vec![longest.clone(); MAX_ADAPTERS],
            network: vec![longest.clone(); MAX_ADAPTERS],
            graphic_selected: longest.clone(),
            network_selected: longest,
        };
        let bytes = postcard::to_stdvec(&full).expect("encode");
        assert!(
            u32::try_from(bytes.len()).is_ok_and(|size| size < crate::frame::MAX_FRAME),
            "{} bytes",
            bytes.len()
        );
    }

    #[test]
    fn properties_failures_keep_their_wire_index_and_survive_the_wire() {
        let reasons = [
            PropertiesFailure::NotFound,
            PropertiesFailure::NoProperties,
            PropertiesFailure::Unreadable,
        ];
        for (expected, reason) in reasons.iter().enumerate() {
            assert_eq!(usize::from(index(reason)), expected, "{reason:?}");
            let event = PortalEvent::PropertiesFailed {
                folder: "calls".to_owned(),
                reason: *reason,
            };
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn property_file_outcomes_keep_their_wire_index_and_survive_the_wire() {
        let outcomes = [
            PropertyFileOutcome::Added,
            PropertyFileOutcome::Deleted,
            PropertyFileOutcome::InUse,
            PropertyFileOutcome::AccessDenied,
            PropertyFileOutcome::Refused,
        ];
        for (expected, outcome) in outcomes.iter().enumerate() {
            assert_eq!(usize::from(index(outcome)), expected, "{outcome:?}");
            let event = PortalEvent::PropertyFileResult {
                folder: "calls".to_owned(),
                key: "picture".to_owned(),
                outcome: *outcome,
            };
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn an_add_file_request_with_the_longest_path_fits_a_frame() {
        let request = PortalRequest::AddPropertyFile {
            folder: "x".repeat(MAX_PROPERTY_NAME),
            key: "k".repeat(MAX_PROPERTY_NAME),
            path: "p".repeat(MAX_PATH_TEXT),
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");

        assert!(bytes.len() < MAX_FRAME as usize, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
    }

    #[test]
    fn a_change_property_request_fits_a_frame_at_the_control_limit() {
        let request = PortalRequest::ChangeProperty {
            folder: "x".repeat(MAX_PROPERTY_NAME),
            key: "k".repeat(MAX_PROPERTY_NAME),
            control: "c".repeat(MAX_PROPERTY_CONTROL),
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");

        assert!(bytes.len() < MAX_FRAME as usize, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
    }

    #[test]
    fn engine_states_and_hints_keep_their_wire_index() {
        let hint = HintView::FilesMissing;
        let states = [
            EngineState::Ready { version: None },
            EngineState::Missing {
                hint: hint.clone(),
                installable: false,
            },
            EngineState::NotLoadable {
                reason: String::new(),
                hint,
            },
            EngineState::Unsupported { architecture: true },
        ];
        for (expected, state) in states.iter().enumerate() {
            assert_eq!(usize::from(index(state)), expected, "{state:?}");
        }
        let hints = [
            HintView::FilesMissing,
            HintView::VcRedistMissing { needed: String::new() },
            HintView::RuntimeMissing,
            HintView::RuntimeOutdated {
                found: String::new(),
                needed: String::new(),
            },
        ];
        for (expected, hint) in hints.iter().enumerate() {
            assert_eq!(usize::from(index(hint)), expected, "{hint:?}");
        }
    }

    #[test]
    fn an_engine_report_survives_the_wire() {
        let event = PortalEvent::Engines(EngineReportView {
            engines: vec![EngineStateView {
                engine: EngineType::CefSharpLive,
                state: EngineState::Missing {
                    hint: HintView::VcRedistMissing {
                        needed: "14.40.33816.0".to_owned(),
                    },
                    installable: true,
                },
            }],
            ..engine_report()
        });

        let bytes = postcard::to_stdvec(&event).expect("encode");

        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
    }

    #[test]
    fn setting_change_variants_keep_their_wire_index() {
        let changes = [
            SettingChange::ThemeMode(ThemeMode::default()),
            SettingChange::Backdrop(Backdrop::default()),
            SettingChange::BackgroundImage(String::new()),
            SettingChange::BackgroundStretch(Stretch::default()),
            SettingChange::BackgroundOpacity(0),
            SettingChange::LibraryPagination(0),
            SettingChange::AdaptiveLayout(0),
            SettingChange::AdaptiveMargin(0),
            SettingChange::LibraryPreview(false),
            SettingChange::LibraryPreviewHide(false),
            SettingChange::LibrarySortMode(SortMode::default()),
            SettingChange::LibrarySortKind(SortKind::default()),
            SettingChange::DeleteCorrupt(false),
            SettingChange::LibraryMove(false),
            SettingChange::AppVisible(false),
            SettingChange::AppExit(false),
            SettingChange::HintTrayIcon(false),
            SettingChange::GifEngine(EngineType::default()),
            SettingChange::UrlEngine(EngineType::default()),
            SettingChange::WebEngine(EngineType::default()),
            SettingChange::VideoEngine(EngineType::default()),
            SettingChange::YouTubeEngine(EngineType::default()),
            SettingChange::ApplicationEngine(EngineType::default()),
            SettingChange::WallpaperLoop(false),
            SettingChange::WallpaperShuffle(false),
            SettingChange::HardwareAcceleration(false),
            SettingChange::InputType(InputType::default()),
            SettingChange::InputModuleType(InputModuleType::default()),
            SettingChange::InputDesktop(false),
            SettingChange::AllowInvalidCertificates(false),
            SettingChange::CefArguments(Vec::new()),
            SettingChange::DeveloperMode(false),
            SettingChange::DeveloperPort(0),
            SettingChange::WebArguments(Vec::new()),
            SettingChange::WebViewSmartScreen(false),
            SettingChange::ScreenDevice(String::new()),
            SettingChange::DisplayScreenType(DisplayScreenType::PerDisplay),
            SettingChange::ScreenType(ScreenArea::default()),
            SettingChange::StretchType(Stretch::default()),
            SettingChange::PerformanceCounter(false),
            SettingChange::PerformanceAction {
                condition: RuleCondition::Lock,
                action: FullScreenAction::default(),
            },
            SettingChange::PausePerformanceType(PauseKind::default()),
            SettingChange::FullScreenScope(FullScreenScope::default()),
            SettingChange::ProcessorUsage(0),
            SettingChange::GraphicUsage(0),
            SettingChange::MemoryUsage(0),
            SettingChange::BatteryUsage(0),
            SettingChange::PingValue(0),
            SettingChange::PingType(String::new()),
            SettingChange::UploadValue(0),
            SettingChange::UploadType(String::new()),
            SettingChange::DownloadValue(0),
            SettingChange::DownloadType(String::new()),
            SettingChange::GraphicAdapter(String::new()),
            SettingChange::NetworkAdapter(String::new()),
            SettingChange::WallpaperVolume(0),
            SettingChange::VolumeDesktop(false),
            SettingChange::VolumeSilent(false),
            SettingChange::VolumeSilentSensitivity(0),
            SettingChange::Culture(None),
            SettingChange::StayAwake(false),
            SettingChange::WallpaperBackgroundImage(false),
            SettingChange::DisableSlideshow(false),
            SettingChange::DisableSlideshowLive(false),
            SettingChange::StoreDuration(0),
            SettingChange::StoreStart(false),
            SettingChange::StoreAdult(false),
            SettingChange::StorePreview(false),
            SettingChange::StorePreviewHide(false),
            SettingChange::StorePagination(0),
            SettingChange::DeleteConfirm(false),
            SettingChange::LibraryStart(false),
            SettingChange::DataConsent {
                telemetry: false,
                exception: false,
            },
        ];
        for (expected, change) in changes.iter().enumerate() {
            assert_eq!(usize::from(index(change)), expected, "{change:?}");
        }
    }

    #[test]
    fn launch_and_its_reply_keep_their_wire_index() {
        assert_eq!(index(&Launch::OpenPortal { page: None }), 0);
        assert_eq!(index(&Launch::ForegroundGranted { page: None }), 1);
        assert_eq!(index(&Launch::CloseForUpdate), 2);
        assert_eq!(index(&Launch::LoginStart), 3);
        assert_eq!(index(&LaunchReply::Opened), 0);
        assert_eq!(index(&LaunchReply::PortalRunning { pid: 1 }), 1);
        assert_eq!(index(&LaunchReply::Refused { reason: String::new() }), 2);
        assert_eq!(index(&LaunchReply::Closing), 3);
    }

    #[test]
    fn portal_page_and_rule_state_keep_their_wire_index() {
        assert_eq!(
            [
                PortalPage::Library,
                PortalPage::General,
                PortalPage::Personal,
                PortalPage::Wallpaper,
                PortalPage::Other,
                PortalPage::Performance,
                PortalPage::System,
                PortalPage::Update
            ]
            .map(|page| index(&page)),
            [0, 1, 2, 3, 4, 5, 6, 7]
        );
        assert_eq!(
            [RuleState::None, RuleState::Paused, RuleState::Closed].map(|state| index(&state)),
            [0, 1, 2]
        );
    }

    #[test]
    fn store_install_stages_keep_their_wire_index() {
        assert_eq!(index(&StoreInstallView::Downloading { percent: 0 }), 0);
        assert_eq!(index(&StoreInstallView::Done { folder: String::new() }), 1);
        assert_eq!(index(&StoreInstallView::Failed(StoreInstallFailure::Offline)), 2);
        assert_eq!(index(&StoreInstallView::Started { folder: String::new() }), 3);
    }

    #[test]
    fn use_outcomes_and_refusals_keep_their_wire_index() {
        assert_eq!(index(&UseOutcome::Applied), 0);
        assert_eq!(index(&UseOutcome::Refused(UseRefusal::NotFound)), 1);
        assert_eq!(index(&UseOutcome::Failed { reason: String::new() }), 2);
        let refusals = [
            UseRefusal::NotFound,
            UseRefusal::Corrupt,
            UseRefusal::TypeNotPlayable,
            UseRefusal::NewerVersion,
            UseRefusal::RulePaused,
            UseRefusal::RuleClosed,
            UseRefusal::Moving,
            UseRefusal::Unavailable,
            UseRefusal::NoEngine,
        ];
        for (expected, refusal) in refusals.iter().enumerate() {
            assert_eq!(usize::from(index(refusal)), expected, "{refusal:?}");
        }
    }

    #[test]
    fn move_outcomes_and_refusals_keep_their_wire_index() {
        assert_eq!(index(&MoveOutcome::Moved), 0);
        assert_eq!(index(&MoveOutcome::Changed), 1);
        assert_eq!(index(&MoveOutcome::Refused(MoveRefusal::Same)), 2);
        assert_eq!(index(&MoveOutcome::Failed { reason: String::new() }), 3);
        let refusals = [
            MoveRefusal::NotEmpty,
            MoveRefusal::NotWritable,
            MoveRefusal::Nested,
            MoveRefusal::Busy,
            MoveRefusal::Same,
            MoveRefusal::Missing,
            MoveRefusal::Denied,
        ];
        assert_eq!(index(&MoveRefusal::Denied), 6, "the seventh");
        for (expected, refusal) in refusals.iter().enumerate() {
            assert_eq!(usize::from(index(refusal)), expected, "{refusal:?}");
        }
    }

    #[test]
    fn startup_refusals_keep_their_wire_index_and_the_info_carries_one_after_its_other_fields() {
        assert_eq!(
            [
                StartupRefusal::UacRefused,
                StartupRefusal::SchedulerFailed,
                StartupRefusal::EntryNotKept
            ]
            .map(|refusal| index(&refusal)),
            [0, 1, 2]
        );
        let info = StartupInfo {
            mode: StartupMode::Scheduler,
            entry_present: false,
            disabled_by_os: false,
            legacy_entry: true,
            refusal: Some(StartupRefusal::SchedulerFailed),
        };
        let bytes = postcard::to_stdvec(&info).expect("encode");
        // The refusal is the last field: an option tag of 1, then the variant index.
        assert_eq!(&bytes[bytes.len() - 2..], [1, 1]);
        assert_eq!(postcard::from_bytes::<StartupInfo>(&bytes).expect("decode"), info);
    }

    #[test]
    fn startup_modes_keep_their_wire_index() {
        assert_eq!(
            [
                StartupMode::None,
                StartupMode::Normal,
                StartupMode::Priority,
                StartupMode::Scheduler
            ]
            .map(|mode| index(&mode)),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn the_largest_welcome_encodes_far_below_the_frame_limit() {
        // A 3-byte character repeated up to the cap: the worst case for text that is limited in bytes.
        let path = "\u{20ac}".repeat(MAX_PATH_TEXT / 3);
        assert!(path.len() <= MAX_PATH_TEXT);
        let mut settings = view();
        settings.background_image = path.clone();
        settings.library_location = path.clone();
        let mut runtime = runtime();
        runtime.selected = Some(path);
        let welcome = PortalEvent::Welcome { settings, runtime };

        let bytes = postcard::to_stdvec(&welcome).expect("encode");

        let limit = usize::try_from(MAX_FRAME / 4).expect("the limit fits");
        assert!(bytes.len() < limit, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), welcome);
    }

    #[test]
    fn the_largest_runtime_state_encodes_below_the_frame_limit() {
        // 64 displays whose device paths, names and themes are as long as the service lets them be.
        let long = "\u{20ac}".repeat(MAX_DISPLAY_TEXT / 3);
        assert!(long.len() <= MAX_DISPLAY_TEXT);
        let display = DisplayView {
            monitor_id: long.clone(),
            device_name: long.clone(),
            number: u8::MAX,
            rect: [i32::MIN, i32::MIN, i32::MAX, i32::MAX],
            primary: true,
            connected: true,
            theme: Some(long.clone()),
            running: true,
            engine: Some(EngineType::CefSharpLive),
        };
        let mut runtime = runtime();
        runtime.selected = Some(long);
        runtime.running_engines = vec![("\\\\.\\DISPLAY9".to_owned(), EngineType::CefSharpLive); MAX_DISPLAYS];
        runtime.displays = vec![display; MAX_DISPLAYS];
        let event = PortalEvent::Runtime(runtime);

        let bytes = postcard::to_stdvec(&event).expect("encode");

        let limit = usize::try_from(MAX_FRAME / 2).expect("the limit fits");
        assert!(bytes.len() < limit, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
    }

    #[test]
    fn remove_wallpaper_and_the_display_views_survive_the_wire() {
        for monitor_id in [None, Some("PATH#\\\\.\\DISPLAY9".to_owned())] {
            let request = PortalRequest::RemoveWallpaper { monitor_id };
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
    }

    #[test]
    fn apply_sets_exactly_the_field_a_change_names() {
        let base = view();
        let cases: [(SettingChange, PortalSettings); 25] = [
            (
                SettingChange::GifEngine(EngineType::VlcPlayerLive),
                PortalSettings {
                    gif_engine: EngineType::VlcPlayerLive,
                    ..view()
                },
            ),
            (
                SettingChange::UrlEngine(EngineType::WebViewLive),
                PortalSettings {
                    url_engine: EngineType::WebViewLive,
                    ..view()
                },
            ),
            (
                SettingChange::WebEngine(EngineType::WebViewLive),
                PortalSettings {
                    web_engine: EngineType::WebViewLive,
                    ..view()
                },
            ),
            (
                SettingChange::VideoEngine(EngineType::NebulaLive),
                PortalSettings {
                    video_engine: EngineType::NebulaLive,
                    ..view()
                },
            ),
            (
                SettingChange::YouTubeEngine(EngineType::WebViewLive),
                PortalSettings {
                    youtube_engine: EngineType::WebViewLive,
                    ..view()
                },
            ),
            (
                SettingChange::ApplicationEngine(EngineType::AuroraLive),
                PortalSettings {
                    application_engine: EngineType::AuroraLive,
                    ..view()
                },
            ),
            (
                SettingChange::LibraryPagination(17),
                PortalSettings {
                    library_pagination: 17,
                    ..view()
                },
            ),
            (
                SettingChange::BackgroundImage("x.png".to_owned()),
                PortalSettings {
                    background_image: "x.png".to_owned(),
                    ..view()
                },
            ),
            (
                SettingChange::AppVisible(false),
                PortalSettings {
                    app_visible: false,
                    ..view()
                },
            ),
            (
                SettingChange::LibraryMove(false),
                PortalSettings {
                    library_move: false,
                    ..view()
                },
            ),
            (
                SettingChange::HintTrayIcon(false),
                PortalSettings {
                    hint_tray_icon: false,
                    ..view()
                },
            ),
            (
                SettingChange::AdaptiveMargin(25),
                PortalSettings {
                    adaptive_margin: 25,
                    ..view()
                },
            ),
            (
                SettingChange::WallpaperLoop(false),
                PortalSettings {
                    wallpaper_loop: false,
                    ..view()
                },
            ),
            (
                SettingChange::WallpaperShuffle(false),
                PortalSettings {
                    wallpaper_shuffle: false,
                    ..view()
                },
            ),
            (
                SettingChange::HardwareAcceleration(false),
                PortalSettings {
                    hardware_acceleration: false,
                    ..view()
                },
            ),
            (
                SettingChange::InputType(InputType::OnlyMouse),
                PortalSettings {
                    input_type: InputType::OnlyMouse,
                    ..view()
                },
            ),
            (
                SettingChange::InputDesktop(true),
                PortalSettings {
                    input_desktop: true,
                    ..view()
                },
            ),
            (
                SettingChange::AllowInvalidCertificates(true),
                PortalSettings {
                    allow_invalid_certificates: true,
                    ..view()
                },
            ),
            (
                SettingChange::DeveloperMode(true),
                PortalSettings {
                    developer_mode: true,
                    ..view()
                },
            ),
            (
                SettingChange::DeveloperPort(9222),
                PortalSettings {
                    developer_port: 9222,
                    ..view()
                },
            ),
            (
                SettingChange::WebViewSmartScreen(true),
                PortalSettings {
                    webview_smartscreen: true,
                    ..view()
                },
            ),
            (
                SettingChange::ScreenDevice("\\\\.\\DISPLAY9".to_owned()),
                PortalSettings {
                    screen_device: "\\\\.\\DISPLAY9".to_owned(),
                    ..view()
                },
            ),
            (
                SettingChange::DisplayScreenType(DisplayScreenType::SpanAcross),
                PortalSettings {
                    display_screen_type: DisplayScreenType::SpanAcross,
                    ..view()
                },
            ),
            (
                SettingChange::ScreenType(ScreenArea::DisplayBound),
                PortalSettings {
                    screen_type: ScreenArea::DisplayBound,
                    ..view()
                },
            ),
            (
                SettingChange::StretchType(Stretch::Fill),
                PortalSettings {
                    stretch: Stretch::Fill,
                    ..view()
                },
            ),
        ];
        for (change, expected) in cases {
            let mut settings = base.clone();
            settings.apply(&change);
            assert_eq!(settings, expected, "{change:?}");
        }
    }

    #[test]
    fn apply_covers_every_change_without_touching_the_startup_or_location() {
        let mut settings = view();
        settings.run_startup = 2;
        settings.library_location = "L".to_owned();

        for change in [
            SettingChange::ThemeMode(ThemeMode::default()),
            SettingChange::BackgroundOpacity(5),
            SettingChange::AdaptiveLayout(9),
            SettingChange::LibraryPreview(true),
            SettingChange::LibraryPreviewHide(true),
            SettingChange::DeleteCorrupt(true),
            SettingChange::AppExit(false),
            SettingChange::WebViewSmartScreen(true),
        ] {
            settings.apply(&change);
        }

        assert_eq!(settings.run_startup, 2);
        assert_eq!(settings.library_location, "L");
        assert_eq!(settings.background_opacity, 5);
        assert_eq!(settings.adaptive_layout, 9);
        assert!(settings.library_preview && settings.library_preview_hide && settings.delete_corrupt);
        assert!(!settings.app_exit);
        assert!(settings.webview_smartscreen);
    }

    #[test]
    fn from_run_startup_maps_the_legacy_range() {
        assert_eq!(StartupMode::from_run_startup(0), StartupMode::None);
        assert_eq!(StartupMode::from_run_startup(1), StartupMode::Normal);
        assert_eq!(StartupMode::from_run_startup(2), StartupMode::Priority);
        assert_eq!(StartupMode::from_run_startup(3), StartupMode::Scheduler);
        for value in 4..=10 {
            assert_eq!(StartupMode::from_run_startup(value), StartupMode::None, "{value}");
        }
    }

    #[test]
    fn the_arguments_of_an_engine_and_a_cef_change_survive_the_wire() {
        let switch = |name: &str, value: Option<&str>| SwitchView {
            name: name.to_owned(),
            value: value.map(str::to_owned),
        };
        let event = PortalEvent::Arguments {
            engine: EngineType::CefSharpLive,
            user: vec![
                switch("disable-gpu-compositing", None),
                switch("autoplay-policy", Some("a")),
            ],
            sucrose: vec![switch("enable-gpu", Some("1"))],
            defaults: vec![switch("no-sandbox", None)],
        };
        let change = PortalRequest::Change(SettingChange::CefArguments(vec![switch("x", Some("y"))]));

        let bytes = postcard::to_stdvec(&event).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        let bytes = postcard::to_stdvec(&change).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), change);
    }

    #[test]
    fn a_web_argument_change_leaves_the_settings_view_alone_and_round_trips() {
        let list = vec![SwitchView {
            name: "x".to_owned(),
            value: Some("y".to_owned()),
        }];
        let mut settings = view();
        settings.apply(&SettingChange::WebArguments(list.clone()));
        assert_eq!(settings, view());

        let change = PortalRequest::Change(SettingChange::WebArguments(list));
        let bytes = postcard::to_stdvec(&change).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), change);
    }

    #[test]
    fn a_cef_argument_change_leaves_the_settings_view_alone() {
        let mut settings = view();
        settings.apply(&SettingChange::CefArguments(vec![SwitchView {
            name: "x".to_owned(),
            value: None,
        }]));
        assert_eq!(settings, view());
    }

    #[test]
    fn the_largest_arguments_answer_encodes_below_the_frame_limit() {
        let switch = SwitchView {
            name: "n".repeat(MAX_SWITCH_NAME),
            value: Some("v".repeat(MAX_SWITCH_VALUE)),
        };
        let event = PortalEvent::Arguments {
            engine: EngineType::CefSharpLive,
            user: vec![switch.clone(); MAX_SWITCHES],
            sucrose: vec![switch.clone(); 4],
            // The legacy defaults are 35 short switches and one long list.
            defaults: vec![switch; 4],
        };

        let bytes = postcard::to_stdvec(&event).expect("encode");

        // Room is left for the real defaults, about 2 KiB.
        let limit = usize::try_from(MAX_FRAME).expect("the limit fits") - 4096;
        assert!(bytes.len() < limit, "{} bytes", bytes.len());
    }

    #[test]
    fn install_messages_survive_the_wire() {
        let request = PortalRequest::InstallPrerequisite {
            prerequisite: PrerequisiteView::VcRedist,
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        let bytes = postcard::to_stdvec(&PortalRequest::CancelInstall).expect("encode");
        assert_eq!(
            postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"),
            PortalRequest::CancelInstall
        );

        for stage in [
            InstallStageView::Downloading {
                received: 1_234_567,
                total: Some(25_000_000),
            },
            InstallStageView::Downloading {
                received: 0,
                total: None,
            },
            InstallStageView::Verifying,
            InstallStageView::Installing,
            InstallStageView::Rechecking,
            InstallStageView::Done,
            InstallStageView::Failed(InstallFailureView::Download),
            InstallStageView::Failed(InstallFailureView::Signature),
            InstallStageView::Failed(InstallFailureView::Installer),
            InstallStageView::Cancelled,
        ] {
            let event = PortalEvent::InstallProgress(stage);
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn store_messages_survive_the_wire() {
        let cards = vec![
            StoreCardRef {
                category: "Nature Scenes".to_owned(),
                key: "Key 1".to_owned(),
            },
            StoreCardRef {
                category: "Anime".to_owned(),
                key: "Ünïcode-2".to_owned(),
            },
        ];
        for request in [
            PortalRequest::StoreRefresh,
            PortalRequest::StoreCards { cards: cards.clone() },
            PortalRequest::StorePreview { card: cards[1].clone() },
            PortalRequest::StoreInstall { card: cards[0].clone() },
        ] {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
        assert_eq!(
            PortalRequest::StorePreview { card: cards[1].clone() }.kind(),
            "StorePreview"
        );
        assert_eq!(PortalRequest::StoreRefresh.kind(), "StoreRefresh");
        assert_eq!(PortalRequest::StoreCards { cards: cards.clone() }.kind(), "StoreCards");
        assert_eq!(
            PortalRequest::StoreInstall { card: cards[0].clone() }.kind(),
            "StoreInstall"
        );
        for reason in ReportReasonView::ALL {
            let report = PortalRequest::ReportTheme {
                card: cards[0].clone(),
                reason,
                email: "someone@example.com".to_owned(),
                notes: "\u{fc}n notes".to_owned(),
            };
            let bytes = postcard::to_stdvec(&report).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), report);
            assert_eq!(report.kind(), "ReportTheme");
        }
        let delete = PortalRequest::DeleteTheme {
            folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
        };
        let bytes = postcard::to_stdvec(&delete).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), delete);
        assert_eq!(delete.kind(), "DeleteTheme");
        for page in [SearchPageView::Library, SearchPageView::Store] {
            let searched = PortalRequest::Searched {
                page,
                query: "\u{fc}n rain".to_owned(),
            };
            let bytes = postcard::to_stdvec(&searched).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), searched);
            assert_eq!(searched.kind(), "Searched");
        }
        let mut events = vec![
            PortalEvent::StoreCard {
                card: cards[0].clone(),
                ready: true,
            },
            PortalEvent::Report(ReportStateView::Checking),
            PortalEvent::Report(ReportStateView::Sending),
            PortalEvent::Report(ReportStateView::Sent),
            PortalEvent::Report(ReportStateView::LimitReached),
            PortalEvent::Report(ReportStateView::CheckFailed),
            PortalEvent::Report(ReportStateView::Failed { status: None }),
            PortalEvent::Report(ReportStateView::Failed { status: Some(500) }),
            PortalEvent::Report(ReportStateView::Offline),
            PortalEvent::StorePreview {
                card: cards[1].clone(),
                ready: true,
            },
        ];
        for stage in [
            StoreInstallView::Downloading { percent: 42 },
            StoreInstallView::Done {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            },
            StoreInstallView::Failed(StoreInstallFailure::Offline),
            StoreInstallView::Failed(StoreInstallFailure::Download),
            StoreInstallView::Failed(StoreInstallFailure::Integrity),
            StoreInstallView::Failed(StoreInstallFailure::Library),
            StoreInstallView::Failed(StoreInstallFailure::Incompatible),
            StoreInstallView::Started {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            },
        ] {
            events.push(PortalEvent::StoreInstall {
                card: cards[0].clone(),
                stage,
            });
        }
        for outcome in [
            DeleteOutcome::Deleted,
            DeleteOutcome::Playing,
            DeleteOutcome::Missing,
            DeleteOutcome::Failed,
        ] {
            events.push(PortalEvent::ThemeDeleted {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
                outcome,
            });
        }
        for stage in [StoreStageView::Full, StoreStageView::Broken, StoreStageView::Unknown] {
            for source in [None, Some(StoreIndexSource::Store), Some(StoreIndexSource::Pattern)] {
                events.push(PortalEvent::StoreIndex(StoreIndexView { stage, source }));
            }
        }
        for event in events {
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn import_messages_round_trip_and_keep_their_kinds() {
        let request = PortalRequest::ImportThemes {
            paths: vec!["C:\\Themes\\One.zip".to_owned(), "/home/someone/Two.zip".to_owned()],
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "ImportThemes");

        let mut outcomes = vec![
            ImportOutcome::Running,
            ImportOutcome::Imported {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
                duplicate: false,
            },
            ImportOutcome::Imported {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
                duplicate: true,
            },
            ImportOutcome::LocationError,
        ];
        outcomes.extend(CompatibilityType::ALL.into_iter().map(ImportOutcome::Refused));
        for (index, outcome) in outcomes.into_iter().enumerate() {
            let row = PortalEvent::ImportRow {
                index: u32::try_from(index).expect("small"),
                total: 60,
                file: "Theme \u{fc}.zip".to_owned(),
                outcome,
            };
            let bytes = postcard::to_stdvec(&row).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), row);
        }
        let done = PortalEvent::ImportDone { imported: 3, total: 4 };
        let bytes = postcard::to_stdvec(&done).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), done);
    }

    fn create_view() -> CreateThemeView {
        CreateThemeView {
            kind: WallpaperType::Url,
            source: "https://example.com/".to_owned(),
            thumbnail: Some("C:\\Pictures\\Cover.png".to_owned()),
            preview: None,
            title: "Title \u{fc}".to_owned(),
            description: "Description".to_owned(),
            author: "Author".to_owned(),
            contact: "someone@example.com".to_owned(),
            tags: vec!["one".to_owned(), "two".to_owned()],
            arguments: None,
        }
    }

    #[test]
    fn create_messages_round_trip_and_keep_their_kinds() {
        let request = PortalRequest::CreateTheme(create_view());
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "CreateTheme");

        let folder = "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned();
        let mut stages = vec![
            CreateStageView::Copying,
            CreateStageView::Preview,
            CreateStageView::Cover,
            CreateStageView::Writing,
            CreateStageView::Done { folder: folder.clone() },
            CreateStageView::Started { folder },
            CreateStageView::Failed(CreateFailure::Locked),
            CreateStageView::Failed(CreateFailure::Access),
            CreateStageView::Failed(CreateFailure::Library),
        ];
        for refusal in [
            GuardRefusal::Drive,
            GuardRefusal::Profile,
            GuardRefusal::Desktop,
            GuardRefusal::Documents,
            GuardRefusal::Downloads,
            GuardRefusal::ProgramFiles,
            GuardRefusal::Windows,
            GuardRefusal::TooLarge { bytes: 2_147_483_649 },
            GuardRefusal::TooMany { files: 20_001 },
        ] {
            stages.push(CreateStageView::Failed(CreateFailure::Guard(refusal)));
        }
        for field in [
            FieldError::Title,
            FieldError::Description,
            FieldError::Author,
            FieldError::Contact,
            FieldError::Tags,
            FieldError::Arguments,
            FieldError::Url,
            FieldError::YouTube,
            FieldError::Source,
        ] {
            stages.push(CreateStageView::Failed(CreateFailure::Invalid(field)));
        }
        for stage in stages {
            let event = PortalEvent::CreateProgress(stage);
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    fn edit_view() -> ThemeEditView {
        ThemeEditView {
            title: "Title \u{fc}".to_owned(),
            description: "Description".to_owned(),
            author: "Author".to_owned(),
            contact: "someone@example.com".to_owned(),
            tags: Some(vec!["one".to_owned()]),
            arguments: None,
            localization: Some(BTreeMap::from([(
                "TR".to_owned(),
                LocalizedText {
                    title: "Ba\u{15f}l\u{131}k".to_owned(),
                    description: "A\u{e7}\u{131}klama".to_owned(),
                },
            )])),
        }
    }

    #[test]
    fn save_messages_round_trip_and_keep_their_kinds() {
        let request = PortalRequest::SaveTheme {
            folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            edit: edit_view(),
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "SaveTheme");
        for outcome in [
            SaveOutcome::Saved {
                version: LegacyVersion::new(1, 0, 0, 1).to_string(),
            },
            SaveOutcome::Invalid(FieldError::Tags),
            SaveOutcome::Missing,
            SaveOutcome::Failed,
        ] {
            let event = PortalEvent::ThemeSaved {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
                outcome,
            };
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn export_messages_round_trip_and_keep_their_kinds() {
        let request = PortalRequest::ExportTheme {
            folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            destination: "C:\\Users\\Someone\\Desktop\\Rain at Night.zip".to_owned(),
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "ExportTheme");
        for outcome in [
            ExportOutcome::Exported {
                path: "C:\\Users\\Someone\\Desktop\\Rain at Night.zip".to_owned(),
            },
            ExportOutcome::Premium,
            ExportOutcome::Failed,
        ] {
            let event = PortalEvent::ExportResult {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
                outcome,
            };
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn publish_requests_round_trip() {
        let request = PortalRequest::PublishTheme {
            folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            category: "Line Art".to_owned(),
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "PublishTheme");
        let stop = PortalRequest::CancelPublish;
        let bytes = postcard::to_stdvec(&stop).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), stop);
        assert_eq!(stop.kind(), "CancelPublish");
        // The longest request: a folder name and a category of the most characters of three bytes each.
        let longest = PortalRequest::PublishTheme {
            folder: "A".repeat(255),
            category: "\u{20ac}".repeat(100),
        };
        let bytes = postcard::to_stdvec(&longest).expect("encode");
        assert!(bytes.len() < MAX_FRAME as usize, "{} bytes", bytes.len());
    }

    #[test]
    fn publish_stages_round_trip() {
        for stage in [
            PublishStageView::Preparing,
            PublishStageView::Checking,
            PublishStageView::Compressing,
            PublishStageView::Measuring,
            PublishStageView::Verifying,
            PublishStageView::Uploading { percent: 0 },
            PublishStageView::Uploading { percent: 100 },
            PublishStageView::Done,
            PublishStageView::LimitReached,
            PublishStageView::Offline,
            PublishStageView::CheckFailed,
            PublishStageView::CompressFailed,
            PublishStageView::TooLarge,
            PublishStageView::VerifyFailed(CompatibilityType::InvalidFile),
            PublishStageView::Failed { status: None },
            PublishStageView::Failed { status: Some(422) },
            PublishStageView::Cancelled,
            PublishStageView::Blocked { premium: false },
            PublishStageView::Blocked { premium: true },
        ] {
            let event = PortalEvent::Publish(stage);
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
        // Appended: the stages before the new ones keep their index.
        assert_eq!(index(&PublishStageView::Preparing), 0);
        assert_eq!(index(&PublishStageView::Blocked { premium: false }), 15);
    }

    #[test]
    fn the_longest_export_request_fits_a_frame() {
        // The longest destination of three-byte characters the service accepts, and the longest folder name.
        let request = PortalRequest::ExportTheme {
            folder: "A".repeat(255),
            destination: "\u{20ac}".repeat(MAX_PATH_TEXT / 3),
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert!(bytes.len() < MAX_FRAME as usize, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
    }

    #[test]
    fn the_largest_edit_request_fits_a_frame() {
        // Every language with the longest title and description of three-byte characters, and every other field full.
        let text = |units: usize| "\u{4e2d}".repeat(units);
        let localization = sucrose_core::language::ALL
            .iter()
            .map(|language| {
                (
                    language.code().to_owned(),
                    LocalizedText {
                        title: text(sucrose_core::author::TITLE_MAX),
                        description: text(sucrose_core::author::DESCRIPTION_MAX),
                    },
                )
            })
            .collect();
        let request = PortalRequest::SaveTheme {
            folder: "A".repeat(255),
            edit: ThemeEditView {
                title: text(sucrose_core::author::TITLE_MAX),
                description: text(sucrose_core::author::DESCRIPTION_MAX),
                author: text(sucrose_core::author::AUTHOR_MAX),
                contact: text(sucrose_core::author::CONTACT_MAX),
                tags: Some(vec![
                    text(sucrose_core::author::TAG_MAX);
                    sucrose_core::author::TAGS_MAX
                ]),
                arguments: Some(text(sucrose_core::author::ARGUMENTS_MAX)),
                localization: Some(localization),
            },
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert!(bytes.len() < MAX_FRAME as usize, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
    }

    #[test]
    fn cancel_create_round_trips() {
        let request = PortalRequest::CancelCreate;
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "CancelCreate");
    }

    #[test]
    fn create_stage_cancelled_round_trips() {
        let event = PortalEvent::CreateProgress(CreateStageView::Cancelled);
        let bytes = postcard::to_stdvec(&event).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        // Appended after Failed: the stages before it keep their index.
        assert_eq!(index(&CreateStageView::Failed(CreateFailure::Library)), 6);
        assert_eq!(index(&CreateStageView::Cancelled), 7);
    }

    #[test]
    fn an_import_request_of_the_most_files_fits_a_frame_with_ordinary_paths() {
        assert_eq!(MAX_IMPORT_FILES, 100);
        let paths = vec![format!("C:\\{}", "p".repeat(600)); MAX_IMPORT_FILES];
        let request = PortalRequest::ImportThemes { paths };
        let bytes = postcard::to_stdvec(&request).expect("encode");

        assert!(bytes.len() < MAX_FRAME as usize, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
    }

    #[test]
    fn the_report_reasons_keep_the_legacy_order_and_tags() {
        let tags: Vec<&str> = ReportReasonView::ALL.iter().map(|reason| reason.tag()).collect();

        assert_eq!(
            tags,
            [
                "Spam",
                "Other",
                "Nudity",
                "Harmful",
                "Violence",
                "Malicious",
                "CopyrightViolation",
                "MisleadingInformation"
            ]
        );
        for (expected, reason) in ReportReasonView::ALL.iter().enumerate() {
            assert_eq!(usize::from(index(reason)), expected, "{reason:?}");
        }
    }

    #[test]
    fn round_d_privacy_messages_round_trip() {
        let id = "4f2a9c1e-7b3d-4a68-8e15-0c9d2b7a6f31";
        let answer = SettingChange::DataConsent {
            telemetry: true,
            exception: false,
        };
        let request = PortalRequest::Change(answer.clone());
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        assert_eq!(request.kind(), "Change");
        let new_id = PortalRequest::NewInstallationId;
        let bytes = postcard::to_stdvec(&new_id).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), new_id);
        assert_eq!(new_id.kind(), "NewInstallationId");

        // The answer changes the two switches and the answer of the view and nothing else.
        let mut shown = PortalSettings {
            installation_id: id.to_owned(),
            ..PortalSettings::default()
        };
        assert!(!shown.consent_answered && !shown.telemetry_data && !shown.exception_data);
        shown.apply(&answer);
        assert_eq!(
            shown,
            PortalSettings {
                telemetry_data: true,
                exception_data: false,
                consent_answered: true,
                installation_id: id.to_owned(),
                ..PortalSettings::default()
            }
        );
        // The settings view with the new fields survives the wire.
        let bytes = postcard::to_stdvec(&shown).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalSettings>(&bytes).expect("decode"), shown);
    }

    #[test]
    fn the_largest_store_cards_request_fits_one_frame() {
        let card = StoreCardRef {
            category: "C".repeat(MAX_STORE_NAME),
            key: "K".repeat(MAX_STORE_NAME),
        };
        let request = PortalRequest::StoreCards {
            cards: vec![card; MAX_STORE_CARDS],
        };
        let bytes = postcard::to_stdvec(&request).expect("encode");
        assert!(
            u32::try_from(bytes.len()).is_ok_and(|size| size < crate::frame::MAX_FRAME),
            "{} bytes",
            bytes.len()
        );
    }

    #[test]
    fn a_portal_request_survives_the_wire() {
        let request = PortalRequest::Change(SettingChange::BackgroundImage("C:\\pics\\a.png".to_owned()));

        let bytes = postcard::to_stdvec(&request).expect("encode");

        assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
    }
    #[test]
    fn round_d_log_messages_round_trip() {
        let requests = [
            PortalRequest::CreateLogBundle {
                path: "C:\\Users\\x\\Desktop\\sucrose_log_20261209_120000.zip".to_owned(),
            },
            PortalRequest::ClearLogs,
        ];
        for request in requests {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
        assert_eq!(
            PortalRequest::CreateLogBundle { path: String::new() }.kind(),
            "CreateLogBundle"
        );
        assert_eq!(PortalRequest::ClearLogs.kind(), "ClearLogs");

        let events = [
            PortalEvent::System(SystemResultView {
                action: SystemActionView::LogBundle,
                outcome: SystemOutcomeView::Done {
                    bytes: 1234,
                    path: Some("C:\\a.zip".to_owned()),
                },
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::ClearLogs,
                outcome: SystemOutcomeView::Done { bytes: 0, path: None },
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::LogBundle,
                outcome: SystemOutcomeView::Failed(SystemFailureView::Access),
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::ClearLogs,
                outcome: SystemOutcomeView::Failed(SystemFailureView::Busy),
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::LogBundle,
                outcome: SystemOutcomeView::Failed(SystemFailureView::Other),
            }),
        ];
        for event in events {
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn round_d_backup_messages_round_trip() {
        let requests = [
            PortalRequest::BackUpSettings {
                path: "C:\\Users\\x\\Desktop\\sucrose_backup.zip".to_owned(),
            },
            PortalRequest::RestoreSettings(RestoreSourceView::Zip("C:\\b\\sucrose_backup.zip".to_owned())),
            PortalRequest::RestoreSettings(RestoreSourceView::ClassicFolder("C:\\b\\Setting".to_owned())),
            PortalRequest::ResetSettings,
        ];
        for request in requests {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
        assert_eq!(
            PortalRequest::BackUpSettings { path: String::new() }.kind(),
            "BackUpSettings"
        );
        assert_eq!(
            PortalRequest::RestoreSettings(RestoreSourceView::Zip(String::new())).kind(),
            "RestoreSettings"
        );
        assert_eq!(PortalRequest::ResetSettings.kind(), "ResetSettings");

        let events = [
            PortalEvent::System(SystemResultView {
                action: SystemActionView::Backup,
                outcome: SystemOutcomeView::Done {
                    bytes: 4321,
                    path: Some("C:\\a.zip".to_owned()),
                },
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::Restore,
                outcome: SystemOutcomeView::Done { bytes: 0, path: None },
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::Reset,
                outcome: SystemOutcomeView::Failed(SystemFailureView::Busy),
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::Restore,
                outcome: SystemOutcomeView::Failed(SystemFailureView::Newer),
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::Restore,
                outcome: SystemOutcomeView::Failed(SystemFailureView::Unusable(
                    "The backup has no settings file.".to_owned(),
                )),
            }),
            PortalEvent::Settings(PortalSettings::default()),
        ];
        for event in events {
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn round_d_system_page_round_trip() {
        let launch = Launch::OpenPortal {
            page: Some(PortalPage::System),
        };
        let bytes = postcard::to_stdvec(&launch).expect("encode");
        assert_eq!(postcard::from_bytes::<Launch>(&bytes).expect("decode"), launch);
        let bytes = postcard::to_stdvec(&PortalPage::System).expect("encode");
        assert_eq!(
            postcard::from_bytes::<PortalPage>(&bytes).expect("decode"),
            PortalPage::System
        );
        assert_eq!(index(&PortalPage::System), 6, "appended after Performance");
    }

    #[test]
    fn the_update_page_and_update_time_round_trip() {
        // The page is appended after System and asked for in a hello or a launch like any other.
        assert_eq!(index(&PortalPage::Update), 7, "appended after System");
        for launch in [
            Launch::OpenPortal {
                page: Some(PortalPage::Update),
            },
            Launch::ForegroundGranted {
                page: Some(PortalPage::Update),
            },
        ] {
            let bytes = postcard::to_stdvec(&launch).expect("encode");
            assert_eq!(postcard::from_bytes::<Launch>(&bytes).expect("decode"), launch);
        }
        // The check time is the legacy minimum until a check was made, and it crosses the wire as it is.
        assert_eq!(PortalSettings::default().update_time, "0001-01-01T00:00:00");
        let settings = PortalSettings {
            update_time: "12/15/2026 3:11:00 AM".to_owned(),
            ..PortalSettings::default()
        };
        let event = PortalEvent::Settings(settings.clone());
        let bytes = postcard::to_stdvec(&event).expect("encode");
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        assert_eq!(settings.update_time, "12/15/2026 3:11:00 AM");
    }

    #[test]
    fn round_d_clean_messages_round_trip() {
        let requests = [
            PortalRequest::ClearCache,
            PortalRequest::ClearStore,
            PortalRequest::ClearLibrary,
            PortalRequest::GetSystemSizes,
        ];
        for request in requests {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
        assert_eq!(PortalRequest::ClearCache.kind(), "ClearCache");
        assert_eq!(PortalRequest::ClearStore.kind(), "ClearStore");
        assert_eq!(PortalRequest::ClearLibrary.kind(), "ClearLibrary");
        assert_eq!(PortalRequest::GetSystemSizes.kind(), "GetSystemSizes");

        let events = [
            PortalEvent::System(SystemResultView {
                action: SystemActionView::ClearCache,
                outcome: SystemOutcomeView::Done {
                    bytes: 12_345,
                    path: None,
                },
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::ClearStore,
                outcome: SystemOutcomeView::Done { bytes: 0, path: None },
            }),
            PortalEvent::System(SystemResultView {
                action: SystemActionView::ClearLibrary,
                outcome: SystemOutcomeView::Failed(SystemFailureView::Busy),
            }),
            PortalEvent::SystemSizes(SystemSizesView {
                log_bytes: 10,
                log_clearable_bytes: 4,
                cache_bytes: u64::MAX,
                store_bytes: 7,
                library_bytes: 1 << 40,
                library_themes: 321,
            }),
            PortalEvent::SystemSizes(SystemSizesView::default()),
        ];
        for event in events {
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn round_d_cycling_messages_round_trip() {
        let changes = [
            SettingChange::CyclingActive(true),
            SettingChange::CyclingTime(99_999),
            SettingChange::CyclingMode(TransitionCycleType::Sequential),
            SettingChange::CyclingMonitors(CycleMonitorType::Target),
            SettingChange::CyclingExclude {
                folder: "ab.cd".to_owned(),
                excluded: true,
            },
            SettingChange::CyclingResetList,
        ];
        for change in &changes {
            let request = PortalRequest::Change(change.clone());
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
            assert_eq!(request.kind(), "Change");
            let event = PortalEvent::Changed(change.clone());
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }

        // Each change sets exactly its own field of the view; an exclusion is added once and removed by name.
        let mut shown = PortalSettings::default();
        for change in &changes[..4] {
            shown.apply(change);
        }
        assert_eq!(
            shown,
            PortalSettings {
                cycling_active: true,
                cycling_time: 99_999,
                cycling_mode: TransitionCycleType::Sequential,
                cycling_monitors: CycleMonitorType::Target,
                ..PortalSettings::default()
            }
        );
        let exclude = |folder: &str, excluded| SettingChange::CyclingExclude {
            folder: folder.to_owned(),
            excluded,
        };
        shown.apply(&exclude("a", true));
        shown.apply(&exclude("a", true));
        shown.apply(&exclude("b", true));
        assert_eq!(shown.cycling_exclusion, ["a", "b"]);
        shown.apply(&exclude("a", false));
        shown.apply(&exclude("zz", false));
        assert_eq!(shown.cycling_exclusion, ["b"]);
        shown.apply(&SettingChange::CyclingResetList);
        assert!(shown.cycling_exclusion.is_empty());

        let views = [
            CyclingView::default(),
            CyclingView {
                next_in_ms: Some(1_800_000),
                paused_by: Some(RuleCondition::Lock),
                too_few: true,
                single_wallpaper: true,
            },
        ];
        for view in views {
            let event = PortalEvent::Cycling(view);
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }

    #[test]
    fn the_largest_cycling_exclusion_fits_one_frame() {
        let mut settings = view();
        settings.cycling_exclusion = (0..MAX_CYCLING_EXCLUSION)
            .map(|index| format!("{index:0>width$}", width = MAX_CYCLING_FOLDER))
            .collect();
        let welcome = PortalEvent::Welcome {
            settings,
            runtime: runtime(),
        };
        let bytes = postcard::to_stdvec(&welcome).expect("encode");
        let limit = usize::try_from(MAX_FRAME / 2).expect("the limit fits");
        assert!(bytes.len() < limit, "{} bytes", bytes.len());
        assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), welcome);
    }

    #[test]
    fn round_d_discord_messages_round_trip() {
        let changes = [
            SettingChange::DiscordConnect(false),
            SettingChange::DiscordRefresh(false),
            SettingChange::DiscordDelay(3600),
        ];
        for change in &changes {
            let request = PortalRequest::Change(change.clone());
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
            assert_eq!(request.kind(), "Change");
            let event = PortalEvent::Changed(change.clone());
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }

        // The view starts with the legacy defaults, and each change sets exactly its own field.
        let mut shown = PortalSettings::default();
        assert!(shown.discord_connect && shown.discord_refresh && shown.discord_delay == 60);
        for change in &changes {
            shown.apply(change);
        }
        assert_eq!(
            shown,
            PortalSettings {
                discord_connect: false,
                discord_refresh: false,
                discord_delay: 3600,
                ..PortalSettings::default()
            }
        );
    }

    #[test]
    fn the_update_setting_changes_round_trip() {
        let changes = [
            SettingChange::UpdateChannel(UpdateChannelType::PreRelease),
            SettingChange::UpdateExtension(UpdateExtensionType::Compressed),
            SettingChange::UpdateLimit {
                value: 99_999_999,
                unit: "Gigabyte".to_owned(),
            },
            SettingChange::UpdateAuto(false),
            SettingChange::UpdateAutoType(UpdateAutoType::CompleteSilent),
        ];
        for change in &changes {
            let request = PortalRequest::Change(change.clone());
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
            assert_eq!(request.kind(), "Change");
            let event = PortalEvent::Changed(change.clone());
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }

        // The view starts with the legacy defaults (the legacy page showed Default, Executable, 500 Megabyte, on and Sometimes
        // Visible), and each change sets exactly its own fields.
        let mut shown = PortalSettings::default();
        assert_eq!(shown.update_channel, UpdateChannelType::Release);
        assert_eq!(shown.update_extension, UpdateExtensionType::Executable);
        assert_eq!(
            (shown.update_limit_value, shown.update_limit_type.as_str()),
            (500, "Megabyte")
        );
        assert!(shown.update_auto);
        assert_eq!(shown.update_auto_type, UpdateAutoType::SemiSilent);
        for change in &changes {
            shown.apply(change);
        }
        assert_eq!(
            shown,
            PortalSettings {
                update_channel: UpdateChannelType::PreRelease,
                update_extension: UpdateExtensionType::Compressed,
                update_limit_value: 99_999_999,
                update_limit_type: "Gigabyte".to_owned(),
                update_auto: false,
                update_auto_type: UpdateAutoType::CompleteSilent,
                ..PortalSettings::default()
            }
        );
        // The limit changes value and unit together and leaves every other field alone.
        let mut limit = PortalSettings::default();
        limit.apply(&SettingChange::UpdateLimit {
            value: 0,
            unit: "Kilobyte".to_owned(),
        });
        assert_eq!(
            limit,
            PortalSettings {
                update_limit_value: 0,
                update_limit_type: "Kilobyte".to_owned(),
                ..PortalSettings::default()
            }
        );
    }

    #[test]
    fn round_d_notice_messages_round_trip() {
        let requests = [
            PortalRequest::DismissNotice(NoticeKindView::Service),
            PortalRequest::DismissNotice(NoticeKindView::Renderer),
            PortalRequest::StartWallpaperAgain,
        ];
        for request in requests {
            let bytes = postcard::to_stdvec(&request).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalRequest>(&bytes).expect("decode"), request);
        }
        assert_eq!(
            PortalRequest::DismissNotice(NoticeKindView::Service).kind(),
            "DismissNotice"
        );
        assert_eq!(PortalRequest::StartWallpaperAgain.kind(), "StartWallpaperAgain");

        let events = [
            PortalEvent::Notices(NoticesView::default()),
            PortalEvent::Notices(NoticesView {
                service: Some(ServiceNoticeView { report_saved: true }),
                monitors: vec!["DISPLAY1".to_owned(), "DISPLAY2".to_owned()],
            }),
            PortalEvent::Notices(NoticesView {
                service: Some(ServiceNoticeView { report_saved: false }),
                monitors: Vec::new(),
            }),
        ];
        for event in events {
            let bytes = postcard::to_stdvec(&event).expect("encode");
            assert_eq!(postcard::from_bytes::<PortalEvent>(&bytes).expect("decode"), event);
        }
    }
}

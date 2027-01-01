//! The library page (LIB-04, UI-07): the library folder is scanned on a background thread, sorted like the legacy app and
//! shown one page at a time as theme cards. Thumbnails are decoded at card size on the background executor into a bounded
//! cache; what the cache pushes out is dropped from GPUI's image atlas.

pub(crate) mod card;
pub(crate) mod drop;
pub(crate) mod grid;
pub mod layout;
pub(crate) mod menu;
pub(crate) mod pagination;
pub mod preview;
pub mod thumbs;

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime},
};

use gpui_kit::component::{
    WindowExt as _,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::{
    library::{self, LibraryTheme},
    paths,
    settings::{DisplayScreenType, SortKind, SortMode},
    theme::WallpaperType,
    version::app_version,
};
use sucrose_ipc::portal::{
    DeleteOutcome, EngineReportView, ExportOutcome, LiveSupportView, LockApplyOutcome, LockModeView, LockProgressView,
    LockScreenView, MaintainReport, PortalRequest, PortalSettings, PublishStageView, RuntimeState, SettingChange,
    StoreIndexView, UseOutcome,
};
use sucrose_platform::SettingsPane;

use card::{CardData, Thumb};
pub use card::{EngineChoices, customizable};
use menu::{ActionHandler, CycleItem, LockItem, MenuActions};
use preview::{Finish, HOVER_DWELL, PreviewState, load_preview};

use crate::atlas;
use crate::dialogs::{
    create,
    edit::EditData,
    import,
    lock_screen::{self, LockScreenDialog, LockTheme},
    review::{self, ReviewData, ReviewView, ShareView},
};
use crate::i18n::{applied_locale, tr, tr_with};
use crate::ipc::ServiceLink;
use crate::settings::row::NoteButton;
use crate::theme::own_direction;
use crate::toast;
use thumbs::{Bucket, CACHE_BYTES, CACHE_IMAGES, DECODE_SLOTS, DecodeQueue, ThumbCache, ThumbKey, decode_thumbnail};

/// How long a scan may take before the skeleton grid shows (UI-SPEC E1 loading row).
const SKELETON_DELAY: Duration = Duration::from_millis(150);
/// How many rows above and below the rows in view get their thumbnails too, so a slow scroll finds them ready.
const LOOKAHEAD_ROWS: usize = 1;

/// The settings the page reads, taken from what the service reported.
#[derive(Debug, Clone, PartialEq)]
struct LibrarySettings {
    /// The folder that holds the theme folders.
    location: PathBuf,
    /// Themes per page, 1..=100.
    pagination: usize,
    /// The most columns, 0 for no cap.
    adaptive_layout: usize,
    /// The gap between cards.
    margin: f32,
    sort_mode: SortMode,
    sort_kind: SortKind,
    /// Whether a hovered card plays its preview (LIB-06).
    preview: bool,
    /// Whether the title strip hides while a preview plays.
    preview_hide: bool,
    /// How wallpapers spread over the monitors: decides whether a card shows one badge per monitor or "All".
    display_screen_type: DisplayScreenType,
    /// The engines the settings choose: with the engine report they decide which cards offer Customize.
    engines: EngineChoices,
    /// Whether Delete Theme asks first (Deletion Confirmation, `Library.DeleteConfirm`).
    delete_confirm: bool,
    /// Whether wallpaper cycling is on: the card menu offers Add to Cycle and Remove from Cycle only then.
    cycling_active: bool,
    /// The folders cycling skips, as the service broadcast them: the menu item of a card follows this list.
    cycling_exclusion: Vec<String>,
}

/// What the OS calls the place deleted items wait in, in the language of the texts (UI-SPEC: "Recycle Bin" on Windows,
/// "Trash" on macOS and Linux in English; each language names it as the OS does in that language).
pub fn bin_name() -> String {
    crate::i18n::tr_plain(bin_key_for(std::env::consts::OS))
}

/// The key of [`bin_name`] for the OS named like `std::env::consts::OS`.
fn bin_key_for(os: &str) -> &'static str {
    if os == "windows" {
        "Portal.Bin.RecycleBin"
    } else {
        "Portal.Bin.Trash"
    }
}

/// A sentence of the Delete Theme dialog or its toasts about the theme `title`, with the name of the bin of this OS.
fn delete_text(key: &str, title: &str) -> SharedString {
    tr_with(key, &[("title", title), ("bin", &bin_name())])
}

/// The library folder the service reported: its configured location, or the default folder when none is set.
pub fn location_of(settings: &PortalSettings) -> PathBuf {
    LibrarySettings::from_portal(settings).location
}

impl LibrarySettings {
    fn from_portal(settings: &PortalSettings) -> Self {
        // An empty location is the `Library` folder of the data folder (`SUCROSE_DATA_DIR` when set), as the service resolves it.
        let location = if settings.library_location.is_empty() {
            paths::data_dir().map(|root| root.join("Library")).unwrap_or_default()
        } else {
            PathBuf::from(&settings.library_location)
        };
        Self {
            location,
            pagination: usize::from(settings.library_pagination).clamp(1, 100),
            adaptive_layout: usize::from(settings.adaptive_layout),
            margin: f32::from(settings.adaptive_margin),
            sort_mode: settings.library_sort_mode,
            sort_kind: settings.library_sort_kind,
            preview: settings.library_preview,
            preview_hide: settings.library_preview_hide,
            display_screen_type: settings.display_screen_type,
            engines: EngineChoices::from_portal(settings),
            delete_confirm: settings.delete_confirm,
            cycling_active: settings.cycling_active,
            cycling_exclusion: settings.cycling_exclusion.clone(),
        }
    }
}

/// A preview decode that waits for a free decode slot.
struct PreviewJob {
    folder: String,
    path: PathBuf,
}

/// Where the scan stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The service has not reported the settings yet.
    Idle,
    /// A scan runs; `skeleton` is set once it took longer than [`SKELETON_DELAY`].
    Scanning { skeleton: bool },
    /// The themes are shown.
    Ready,
    /// The library folder cannot be read.
    Failed,
}

/// Whether a card of `kind` offers the Lock Screen item: Video and Gif themes only, and only where the platform has a lock screen. The
/// service's answer decides once it is there (`Unsupported` hides the item); before it, what this computer's platform says does.
fn lock_offered(kind: sucrose_core::theme::WallpaperType, view: Option<&LockScreenView>, local: bool) -> bool {
    use sucrose_core::theme::WallpaperType;
    matches!(kind, WallpaperType::Video | WallpaperType::Gif)
        && view.map_or(local, |view| view.live != LiveSupportView::Unsupported)
}

/// Whether the theme in `folder` is the medium of the lock screen now, live or as a picture (the suffix Selected).
fn lock_is_selected(view: Option<&LockScreenView>, folder: &str) -> bool {
    view.is_some_and(|view| view.mode != LockModeView::Off && view.theme == folder)
}

/// What the background scan returns.
#[derive(Default)]
struct Scanned {
    themes: Vec<LibraryTheme>,
    corrupt: usize,
    ignored: usize,
    /// Last write of every thumbnail, for the cache keys (read here so the GPUI thread never touches the disk).
    thumb_times: HashMap<PathBuf, Option<SystemTime>>,
}

/// Why the background scan failed.
enum ScanFailure {
    /// The library folder does not exist ([`library::folder_missing`]).
    Missing(io::Error),
    /// The location exists but cannot be listed.
    Unreadable(io::Error),
    /// macOS keeps the location from Sucrose (06-71, D-18).
    Refused(io::Error),
}

/// What a finished scan means for the page.
enum ScanVerdict {
    /// The folder was read.
    Loaded(Scanned),
    /// The folder does not exist yet and the service's library maintenance has not reported: the library is empty.
    NotCreatedYet,
    /// The folder cannot be read.
    Unreadable,
    /// macOS keeps the folder from Sucrose.
    Refused,
}

/// Decides what `result` means and logs it. Until this connection's library maintenance has reported (`maintained`), a
/// missing folder is one the service has not created yet (legacy: the C# library page created it and showed the empty
/// page, `LibraryPage.xaml.cs` `InitializeThemes`); afterwards it is a real failure (a drive that is gone, a maintenance
/// that could not create it, which logs its own warning in the service). The location is never logged.
fn judge_scan(result: Result<Scanned, ScanFailure>, maintained: bool) -> ScanVerdict {
    match result {
        Ok(scanned) => ScanVerdict::Loaded(scanned),
        Err(ScanFailure::Missing(error)) if !maintained => {
            tracing::debug!(
                %error,
                "the library folder does not exist yet, the library is empty until the service creates it"
            );
            ScanVerdict::NotCreatedYet
        }
        Err(ScanFailure::Missing(error) | ScanFailure::Unreadable(error)) => {
            tracing::warn!(%error, "the library folder cannot be read");
            ScanVerdict::Unreadable
        }
        // Whatever the maintenance said: a refusal is never a folder that is still to be created. The error ends with
        // the OS's number, which a real Mac is asked to confirm.
        Err(ScanFailure::Refused(error)) => {
            tracing::warn!(%error, "macOS didn't let Sucrose open the library folder");
            ScanVerdict::Refused
        }
    }
}

/// Scans `location` and sorts the themes in the alphabetical order of `language` (a locale code); runs on the background
/// executor.
fn scan_library(
    location: &Path,
    mode: SortMode,
    kind: SortKind,
    language: &str,
    refused: fn(&io::Error) -> bool,
) -> Result<Scanned, ScanFailure> {
    let mut scan = library::scan(location, &app_version()).map_err(|error| {
        if refused(&error) {
            ScanFailure::Refused(error)
        } else if library::folder_missing(location, &error) {
            ScanFailure::Missing(error)
        } else {
            ScanFailure::Unreadable(error)
        }
    })?;
    library::sort(&mut scan.themes, mode, kind, language);
    let thumb_times = scan
        .themes
        .iter()
        .map(|theme| {
            let modified = std::fs::metadata(&theme.thumbnail).and_then(|m| m.modified()).ok();
            (theme.thumbnail.clone(), modified)
        })
        .collect();
    Ok(Scanned {
        themes: scan.themes,
        corrupt: scan.corrupt.len(),
        ignored: scan.ignored,
        thumb_times,
    })
}

/// The cache key of `theme`'s thumbnail.
fn thumb_key(times: &HashMap<PathBuf, Option<SystemTime>>, theme: &LibraryTheme, bucket: Bucket) -> ThumbKey {
    ThumbKey {
        path: theme.thumbnail.clone(),
        modified: times.get(&theme.thumbnail).copied().flatten(),
        bucket,
    }
}

/// What Display Preferences shows of a theme: its title and its thumbnail file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeBrief {
    /// The title as the cards show it.
    pub title: String,
    /// The wallpaper type, which decides whether Customize is offered.
    pub kind: WallpaperType,
    /// The thumbnail file, verified to exist inside the theme folder.
    pub thumbnail: PathBuf,
}

/// What opens a folder in the OS file manager.
type Opener = Rc<dyn Fn(&Path, &mut App)>;

/// The user asked, from an empty or unreadable library, to change where Sucrose looks for themes: the window opens
/// Settings > General.
pub struct ChangeLocation;

impl EventEmitter<ChangeLocation> for LibraryView {}

/// The Customize icon of the card of this folder was clicked: the app opens the properties editor for it.
pub struct Customize(pub String);

impl EventEmitter<Customize> for LibraryView {}

/// A scan of the library folder ended, with the themes or with the folder unreadable: what waited for the titles of the
/// themes can go on.
pub struct ScanFinished;

impl EventEmitter<ScanFinished> for LibraryView {}
/// Open System Settings on the page of a folder the OS keeps from Sucrose.
impl EventEmitter<NoteButton> for LibraryView {}

/// The library page: owned by the Portal's root entity, which feeds it the settings the service reports.
pub struct LibraryView {
    settings: Option<LibrarySettings>,
    phase: Phase,
    /// The scanned themes in display order.
    themes: Vec<LibraryTheme>,
    /// The normalized search text; empty shows the whole library.
    query: String,
    /// Indexes into `themes` of what the search lets through, in the order shown across the pages.
    visible: Vec<usize>,
    thumb_times: HashMap<PathBuf, Option<SystemTime>>,
    /// The page shown, counted from 1.
    page: usize,
    cache: ThumbCache<Arc<RenderImage>>,
    queue: DecodeQueue,
    /// Thumbnails that could not be decoded.
    failed: HashSet<ThumbKey>,
    /// The thumbnails of the cards in view and the rows next to them: the cache never evicts these.
    wanted: HashSet<ThumbKey>,
    /// The page positions `wanted` was computed for; `None` after a page, sort, search or scan change, so the next render
    /// requests again.
    requested: Option<Vec<usize>>,
    /// The single live hover preview; its frames never enter `cache` (they are not thumbnails).
    preview: PreviewState<Arc<RenderImage>>,
    /// The dwell timer of the card the pointer rests on; dropping it cancels the wait.
    preview_timer: Option<Task<()>>,
    /// The preview decode that waits for a decode slot.
    preview_job: Option<PreviewJob>,
    /// Preview files that could not be decoded, so a card is not tried (and logged) again.
    preview_failed: HashSet<PathBuf>,
    bucket: Bucket,
    scroll: ScrollHandle,
    /// Bumped by every scan so an older result is ignored.
    generation: u64,
    scan_task: Option<Task<()>>,
    skeleton_task: Option<Task<()>>,
    /// Sends Use requests to the service.
    link: ServiceLink,
    /// What the service is doing, as it last reported.
    runtime: Option<RuntimeState>,
    /// What the service detected about the engines, as it last reported: which types a card can play.
    engines: Option<EngineReportView>,
    /// Whether the Portal is registered with the service.
    connected: bool,
    /// Whether this connection already asked the service to maintain the library (once per connection, after the first
    /// scan).
    maintain_sent: bool,
    /// Whether this connection's library maintenance has reported; until then a missing library folder is one the service
    /// has not created yet.
    maintained: bool,
    /// The last scan found no library folder before the maintenance reported; the maintenance's report scans again.
    folder_missing: bool,
    /// Whether the service is maintaining the library and has not reported yet: first run, showcase copy.
    preparing: bool,
    /// The folder of the last Use click that the service has not answered yet; its card shows the spinner.
    pending_use: Option<String>,
    /// One focus handle per card position of the page, kept between renders so focus survives a re-render.
    focus: Vec<FocusHandle>,
    /// What Show in Folder hands the theme's folder to: the OS file manager (tests record the path instead).
    opener: Opener,
    /// The last scan failed because the OS keeps the folder from Sucrose: the error page says so.
    refused: bool,
    /// Whether an error of the scan is the OS keeping the folder from Sucrose (tests hand in another answer).
    refused_rule: fn(&io::Error) -> bool,
    /// The Delete Theme dialog that is open, with the folder it is for: it learns when that theme starts or stops playing.
    delete_dialog: Option<(String, WeakEntity<ReviewView>)>,
    /// The deletes the service has not answered yet, with the title each theme had when it was asked: the toast names it
    /// after the theme has left the library.
    deleting: Vec<(String, String)>,
    /// The Theme Sharing dialog that is open, with the folder it is for: it learns when its export is taken and answered.
    share_dialog: Option<(String, WeakEntity<ShareView>)>,
    /// What the service last said about the lock screen (DESK-10): the Lock Screen item follows it (hidden where there is no lock
    /// screen, the suffix Selected for the current medium).
    lock_view: Option<LockScreenView>,
    /// The Lock Screen dialog that is open: it follows the service's events.
    lock_dialog: Option<WeakEntity<LockScreenDialog>>,
    /// The exports the service has not answered yet, with the title each theme had when it was asked.
    exporting: Vec<(String, String)>,
    /// The file drag over the window and the overlay it shows (LIB-07).
    drop: drop::DropOverlay,
    /// The read of a dropped `.url` file that has not finished.
    _shortcut_task: Option<Task<()>>,
    /// The jump field of the pagination bar.
    jump: Entity<InputState>,
    /// The page count the jump field limits its digits by.
    jump_total: Rc<Cell<usize>>,
    /// The page the jump field was last set to; the field shows the page that is shown until the user types.
    jump_synced: usize,
    _jump_subscription: Subscription,
    _visibility: Subscription,
}

impl LibraryView {
    /// An empty page; the window's scale factor picks the thumbnail bucket.
    pub fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let jump_total = Rc::new(Cell::new(1));
        let jump = pagination::jump_state(&jump_total, window, cx);
        // Enter in the jump field is Jump.
        let jump_subscription = cx.subscribe_in(&jump, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.jump_to_typed(window, cx);
            }
        });
        // A window that is no longer visible shows no preview.
        let this = cx.weak_entity();
        let visibility = window.observe_window_visibility(move |visibility, _, cx| {
            if !visibility.is_visible() {
                this.update(cx, |this, cx| this.stop_preview(cx)).ok();
            }
        });
        Self {
            settings: None,
            phase: Phase::Idle,
            themes: Vec::new(),
            query: String::new(),
            visible: Vec::new(),
            thumb_times: HashMap::new(),
            page: 1,
            cache: ThumbCache::new(CACHE_IMAGES, CACHE_BYTES),
            queue: DecodeQueue::new(DECODE_SLOTS),
            failed: HashSet::new(),
            wanted: HashSet::new(),
            requested: None,
            preview: PreviewState::Idle,
            preview_timer: None,
            preview_job: None,
            preview_failed: HashSet::new(),
            bucket: Bucket::for_scale(window.scale_factor()),
            scroll: ScrollHandle::new(),
            generation: 0,
            scan_task: None,
            skeleton_task: None,
            link,
            runtime: None,
            engines: None,
            connected: false,
            maintain_sent: false,
            maintained: false,
            folder_missing: false,
            preparing: false,
            pending_use: None,
            focus: Vec::new(),
            opener: Rc::new(|path, cx| cx.open_with_system(path)),
            refused: false,
            refused_rule: sucrose_platform::folder_refused,
            delete_dialog: None,
            deleting: Vec::new(),
            share_dialog: None,
            lock_view: None,
            lock_dialog: None,
            exporting: Vec::new(),
            drop: drop::DropOverlay::default(),
            _shortcut_task: None,
            jump,
            jump_total,
            jump_synced: 0,
            _jump_subscription: jump_subscription,
            _visibility: visibility,
        }
    }

    /// The service said what the lock screen is (DESK-10): the card menu's Lock Screen item follows it and an open dialog shows it.
    pub fn set_lock_screen(&mut self, view: LockScreenView, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.lock_dialog
            && dialog
                .update(cx, |dialog, cx| dialog.on_view(view.clone(), window, cx))
                .is_err()
        {
            self.lock_dialog = None;
        }
        self.lock_view = Some(view);
        cx.notify();
    }

    /// Where an Apply is: the open Lock Screen dialog shows it.
    pub fn on_lock_progress(&mut self, progress: LockProgressView, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.lock_dialog
            && dialog
                .update(cx, |dialog, cx| dialog.on_progress(progress, window, cx))
                .is_err()
        {
            self.lock_dialog = None;
        }
    }

    /// How an Apply ended: the open Lock Screen dialog shows it (the toast and the close, or its line).
    pub fn on_lock_applied(&mut self, outcome: LockApplyOutcome, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = &self.lock_dialog
            && dialog
                .update(cx, |dialog, cx| dialog.on_applied(outcome, window, cx))
                .is_err()
        {
            self.lock_dialog = None;
        }
    }

    /// Lock Screen was chosen on the card of `folder`: opens the Lock Screen dialog of that theme. The dialog asks the service for the
    /// lock screen and sends nothing else until Apply to Lock Screen is pressed.
    fn lock_screen_theme(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(theme) = self.themes.iter().find(|theme| theme.folder == folder) else {
            return;
        };
        let data = ReviewData::from_theme(theme, &applied_locale());
        let info = LockTheme {
            folder: theme.folder.clone(),
            title: data.title,
            description: data.description,
            kind: data.kind,
            thumbnail: self.cache.peek(&thumb_key(&self.thumb_times, theme, self.bucket)),
            medium_missing: theme.info.source.trim().is_empty(),
        };
        let dialog = lock_screen::open_lock_screen(
            info,
            self.lock_view.clone(),
            self.link.clone(),
            self.connected,
            window,
            cx,
        );
        self.lock_dialog = Some(dialog.downgrade());
    }

    /// The title and the thumbnail of the theme in `folder`, when the scanned library has it.
    pub fn theme_brief(&self, folder: &str) -> Option<ThemeBrief> {
        let theme = self.themes.iter().find(|theme| theme.folder == folder).or_else(|| {
            self.themes
                .iter()
                .find(|theme| theme.folder.eq_ignore_ascii_case(folder))
        })?;
        Some(ThemeBrief {
            title: library::display_title(&theme.info, &theme.folder, &applied_locale()).to_owned(),
            kind: theme.info.kind,
            thumbnail: theme.thumbnail.clone(),
        })
    }

    /// The service reported what it is doing: the Selected pill and the disabled reasons follow it, never the clicks.
    pub fn set_runtime(&mut self, runtime: RuntimeState, cx: &mut Context<Self>) {
        self.runtime = Some(runtime);
        // An open Delete Theme dialog follows whether its theme plays now.
        if let Some((folder, dialog)) = self.delete_dialog.clone() {
            let playing = self.is_playing(&folder);
            if dialog.update(cx, |view, cx| view.set_playing(playing, cx)).is_err() {
                self.delete_dialog = None;
            }
        }
        cx.notify();
    }

    /// Whether the theme in `folder` plays now: it is the selected wallpaper and runs, or a connected monitor plays it. A
    /// theme that plays cannot be deleted (D-27); the service decides again when the request arrives.
    fn is_playing(&self, folder: &str) -> bool {
        self.runtime.as_ref().is_some_and(|runtime| {
            (runtime.running && runtime.selected.as_deref() == Some(folder))
                || runtime
                    .displays
                    .iter()
                    .any(|display| display.connected && display.running && display.theme.as_deref() == Some(folder))
        })
    }

    /// The service reported the engines: the cards enable or disable Use by what it says plays.
    pub fn set_engines(&mut self, engines: EngineReportView, cx: &mut Context<Self>) {
        self.engines = Some(engines);
        cx.notify();
    }

    /// The connection to the service came up or went down. A request that was in flight is lost with the connection.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected == connected {
            return;
        }
        self.connected = connected;
        if !connected {
            // The next connection brings a new report.
            self.engines = None;
            self.pending_use = None;
            // The next connection asks again; a report that was on its way is lost with this one.
            self.maintain_sent = false;
            // A new connection brings a new maintenance; `folder_missing` stays, so its report scans again.
            self.maintained = false;
            self.preparing = false;
            // An export that was on its way is lost with the connection: the dialog's button is free again.
            self.exporting.clear();
        }
        if let Some(dialog) = &self.lock_dialog
            && dialog
                .update(cx, |dialog, cx| dialog.set_connected(connected, cx))
                .is_err()
        {
            self.lock_dialog = None;
        }
        if let Some((_, dialog)) = &self.share_dialog {
            dialog
                .update(cx, |view, cx| {
                    if !connected {
                        view.set_exporting(false, cx);
                    }
                    view.set_connected(connected, cx);
                })
                .ok();
        }
        cx.notify();
    }

    /// Asks the service to maintain the library (showcase copy, corrupt themes), once per connection. The service decides
    /// everything itself; the request carries nothing (D-11).
    fn request_maintenance(&mut self) {
        if self.connected && !self.maintain_sent {
            self.maintain_sent = true;
            self.preparing = true;
            self.link.send(PortalRequest::MaintainLibrary);
        }
    }

    /// The service finished maintaining the library: the preparing line goes, and the folder is scanned again when the
    /// maintenance changed it (themes copied or moved), when the first scan found no folder (the maintenance creates it, as
    /// the legacy library page did) or when the first scan failed (the folder may exist now). A folder still missing on that
    /// scan is judged unreadable: the warning and the unreadable page with Try Again and Change Library Location.
    pub fn on_maintained(&mut self, report: &MaintainReport, cx: &mut Context<Self>) {
        self.maintained = true;
        self.preparing = false;
        if report.showcase_copied > 0 || report.corrupt_moved > 0 || self.phase == Phase::Failed || self.folder_missing
        {
            self.reload(cx);
        }
        cx.notify();
    }

    /// Use was clicked on the card of `folder`: ask the service, show the spinner, and wait for what it broadcasts.
    fn use_theme(&mut self, folder: &str, cx: &mut Context<Self>) {
        let Some(theme) = self.themes.iter().find(|theme| theme.folder == folder) else {
            return;
        };
        if !card::use_state(theme, self.runtime.as_ref(), self.engines.as_ref(), self.connected).is_enabled() {
            return;
        }
        // The request of this folder is in flight already; a click on another card replaces it (the last click wins).
        if self.pending_use.as_deref() == Some(folder) {
            return;
        }
        tracing::debug!("use requested");
        self.pending_use = Some(folder.to_owned());
        card::send_use(&self.link, folder);
        cx.notify();
    }

    /// Review Theme was chosen on the card of `folder`: opens the Theme Review dialog of that theme.
    fn review_theme(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(theme) = self.themes.iter().find(|theme| theme.folder == folder) else {
            return;
        };
        let data = ReviewData::from_theme(theme, &applied_locale());
        // The cover the card shows, when the cache still holds it.
        let thumbnail = self.cache.peek(&thumb_key(&self.thumb_times, theme, self.bucket));
        review::open_review(data, thumbnail, window, cx);
    }

    /// Share Theme was chosen on the card of `folder`: opens the Theme Sharing dialog of that theme. The archive is written by the
    /// service, to the path the save dialog gave ([`Self::export_theme`]).
    fn share_theme(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(theme) = self.themes.iter().find(|theme| theme.folder == folder) else {
            return;
        };
        let data = ReviewData::from_theme(theme, &applied_locale());
        let thumbnail = self.cache.peek(&thumb_key(&self.thumb_times, theme, self.bucket));
        let (this, asked_folder, title) = (cx.weak_entity(), folder.to_owned(), data.title.clone());
        let setup = review::PublishSetup {
            link: self.link.clone(),
            layout: sucrose_store::CacheLayout::new(&sucrose_core::paths::cache_dir().unwrap_or_default()),
            connected: self.connected,
            folder: folder.to_owned(),
        };
        let view = review::open_share(
            data,
            thumbnail,
            setup,
            move |destination, window, cx| {
                this.update(cx, |view, cx| {
                    view.export_theme(&asked_folder, &title, destination, window, cx);
                })
                .ok();
            },
            window,
            cx,
        );
        self.share_dialog = Some((folder.to_owned(), view.downgrade()));
    }

    /// The service answered a `StoreRefresh`: the open Theme Sharing dialog, when it waits for the store index, reads its categories.
    /// Returns whether the dialog was waiting, so the app does not hand an answer nobody on the store page asked for to that page.
    pub fn on_store_index(&mut self, view: &StoreIndexView, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((_, dialog)) = &self.share_dialog else {
            return false;
        };
        dialog
            .update(cx, |dialog, cx| dialog.on_index(view, window, cx))
            .unwrap_or(false)
    }

    /// The service reported a stage of a publish: the open Theme Sharing dialog follows it.
    pub fn on_publish(&mut self, stage: PublishStageView, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, dialog)) = &self.share_dialog {
            dialog
                .update(cx, |dialog, cx| dialog.on_publish(stage, window, cx))
                .ok();
        }
    }

    /// The person chose where the archive of the theme in `folder` (whose title is `title`) goes: asks the service to write it.
    /// Without a connection nothing can be asked, which the user is told as a failure.
    fn export_theme(
        &mut self,
        folder: &str,
        title: &str,
        destination: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.connected {
            toast::show_error(tr("Portal.ThemeShare.ExportFailed"), window, cx);
            return;
        }
        tracing::debug!("export requested");
        self.exporting.push((folder.to_owned(), title.to_owned()));
        if let Some((open, dialog)) = &self.share_dialog
            && open == folder
        {
            dialog.update(cx, |view, cx| view.set_exporting(true, cx)).ok();
        }
        self.link.send(PortalRequest::ExportTheme {
            folder: folder.to_owned(),
            destination,
        });
    }

    /// The service answered an Export request (THEM-05): the dialog is free again and the user hears how it ended. A premium theme
    /// that reached the service shows the same warning as the dialog's own check.
    pub fn on_export_result(
        &mut self,
        folder: &str,
        outcome: ExportOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = self.exporting.iter().position(|(asked, _)| asked == folder);
        let title = asked.map_or_else(|| folder.to_owned(), |at| self.exporting.remove(at).1);
        if let Some((open, dialog)) = &self.share_dialog
            && open == folder
        {
            dialog.update(cx, |view, cx| view.set_exporting(false, cx)).ok();
        }
        tracing::debug!(?outcome, "export answered");
        match outcome {
            ExportOutcome::Exported { path } => toast::show_info(
                tr_with(
                    "Portal.ThemeShare.ExportDone",
                    &[("title", &own_direction(&title)), ("path", &own_direction(&path))],
                ),
                window,
                cx,
            ),
            ExportOutcome::Premium => review::open_export_blocked(window, cx),
            ExportOutcome::Failed => toast::show_error(tr("Portal.ThemeShare.ExportFailed"), window, cx),
        }
    }

    /// Edit Theme was chosen on the card of `folder`: opens the Edit Theme dialog with what the scan read of that theme. Saving is the
    /// service's job (the Portal writes no file of a theme); the dialog hears the answer through the app, which scans the library again.
    fn edit_theme(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(theme) = self.themes.iter().find(|theme| theme.folder == folder) else {
            return;
        };
        let data = EditData::from_theme(theme, &applied_locale());
        create::open_edit(data, self.link.clone(), self.connected, window, cx);
    }

    /// Delete Theme was chosen on the card of `folder`: opens the confirmation. Moving the folder is asked of the service only when
    /// Move to the bin is pressed there. With Deletion Confirmation off the request is sent at once, with the same toasts after.
    fn delete_theme(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(theme) = self.themes.iter().find(|theme| theme.folder == folder) else {
            return;
        };
        let data = ReviewData::from_theme(theme, &applied_locale());
        if self.settings.as_ref().is_some_and(|settings| !settings.delete_confirm) {
            self.confirm_delete(folder, &data.title, window, cx);
            return;
        }
        let thumbnail = self.cache.peek(&thumb_key(&self.thumb_times, theme, self.bucket));
        let (this, confirm_folder, title) = (cx.weak_entity(), folder.to_owned(), data.title.clone());
        let view = review::open_delete(
            data,
            thumbnail,
            self.is_playing(folder),
            move |window, cx| {
                this.update(cx, |view, cx| view.confirm_delete(&confirm_folder, &title, window, cx))
                    .ok();
            },
            window,
            cx,
        );
        self.delete_dialog = Some((folder.to_owned(), view.downgrade()));
    }

    /// Move to the bin was pressed for the theme in `folder` (whose title was `title`): asks the service. Without a connection
    /// nothing can be asked, which the user is told as a failure.
    fn confirm_delete(&mut self, folder: &str, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_dialog = None;
        if !self.connected {
            toast::show_error(delete_text("Portal.ThemeDelete.Failed", title), window, cx);
            return;
        }
        tracing::debug!("delete requested");
        self.deleting.push((folder.to_owned(), title.to_owned()));
        self.link.send(PortalRequest::DeleteTheme {
            folder: folder.to_owned(),
        });
    }

    /// The service answered a Delete request (D-27): the library is scanned again, and the user hears how it ended. A page that
    /// the delete left empty shows the previous one (the scan clamps the page).
    pub fn on_theme_deleted(
        &mut self,
        folder: &str,
        outcome: DeleteOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = self.deleting.iter().position(|(asked, _)| asked == folder);
        let title = asked.map_or_else(|| folder.to_owned(), |at| self.deleting.remove(at).1);
        tracing::debug!(?outcome, "delete answered");
        match outcome {
            DeleteOutcome::Deleted => {
                toast::show_info(delete_text("Portal.ThemeDelete.Done", &title), window, cx);
                self.reload(cx);
            }
            // The folder is gone already (or was never a theme of this library): nothing else happens but a fresh scan.
            DeleteOutcome::Missing => self.reload(cx),
            DeleteOutcome::Playing => toast::show_error(tr("Portal.ThemeDelete.Playing"), window, cx),
            DeleteOutcome::Failed => toast::show_error(delete_text("Portal.ThemeDelete.Failed", &title), window, cx),
        }
    }

    /// Replaces what Show in Folder opens the folder with, so a test sees the path that would be handed to the OS.
    #[cfg(test)]
    pub fn set_opener(&mut self, opener: impl Fn(&Path, &mut App) + 'static) {
        self.opener = Rc::new(opener);
    }

    /// Whether the library has been scanned: its titles are known, or its folder cannot be read. False until the first
    /// scan ends and while the scan that follows a failed one runs; a [`ScanFinished`] follows then.
    pub fn scanned(&self) -> bool {
        matches!(self.phase, Phase::Ready | Phase::Failed)
    }

    /// Whether a drop is refused for a dialog: they are modal, so while one is open nothing is dropped on the library (a Theme Import
    /// dialog that waits for the service takes drops on its own box, see `dialogs::import`).
    fn drops_blocked(&self, window: &mut Window, cx: &mut App) -> bool {
        window.has_active_dialog(cx)
    }

    /// Files were dropped on the library page (LIB-07): the drop follows the legacy `GridLibrary_Drop`. It does nothing while the
    /// service is not connected (the overlay said so) or a modal dialog is open. Nothing dropped is opened or run.
    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        self.drop.end();
        cx.notify();
        if !self.connected || self.drops_blocked(window, cx) {
            return;
        }
        let paths: Vec<PathBuf> = paths.paths().to_vec();
        if paths.is_empty() {
            return;
        }
        match drop::classify(&paths) {
            drop::DropPlan::CreateFile { kind, path } => {
                create::prefill_file(kind, &path, self.link.clone(), window, cx);
            }
            drop::DropPlan::ReadShortcut(path) => {
                // The file is read on a background thread; no address in it sends the file to the import like any other file.
                let read = cx.background_executor().spawn({
                    let path = path.clone();
                    async move { drop::read_shortcut(&path) }
                });
                self._shortcut_task = Some(cx.spawn_in(window, async move |this, cx| {
                    let address = read.await;
                    this.update_in(cx, |this, window, cx| {
                        // The link or the dialogs may have changed while the file was read.
                        if !this.connected || this.drops_blocked(window, cx) {
                            return;
                        }
                        match address {
                            Some(address) => {
                                create::prefill(drop::address_kind(&address), address, this.link.clone(), window, cx);
                            }
                            None => import::open_import(vec![path], this.link.clone(), window, cx),
                        }
                    })
                    .ok();
                }));
            }
            drop::DropPlan::CreateAddress { kind, address } => {
                create::prefill(kind, address, self.link.clone(), window, cx)
            }
            // An address among other entries (or one the legacy check refuses) is no file: nothing opens.
            drop::DropPlan::Ignore => {}
            drop::DropPlan::Import(paths) => import::open_import(paths, self.link.clone(), window, cx),
        }
    }

    /// The title the card of `folder` shows, when the library has that theme.
    pub fn title_of(&self, folder: &str) -> Option<String> {
        self.themes
            .iter()
            .find(|theme| theme.folder == folder)
            .map(|theme| library::display_title(&theme.info, &theme.folder, &applied_locale()).to_owned())
    }

    /// The service answered a Use request: only the spinner of the folder it names goes away.
    pub fn on_use_result(&mut self, folder: &str, outcome: &UseOutcome, cx: &mut Context<Self>) {
        if self.pending_use.as_deref() == Some(folder) {
            self.pending_use = None;
        }
        match outcome {
            UseOutcome::Applied => tracing::debug!("use applied"),
            UseOutcome::Refused(refusal) => tracing::warn!(?refusal, "the service refused to use the theme"),
            UseOutcome::Failed { reason } => tracing::warn!(%reason, "the service could not apply the theme"),
        }
        cx.notify();
    }

    /// The service reported its settings (Welcome): remember them and scan the library.
    pub fn load(&mut self, settings: &PortalSettings, cx: &mut Context<Self>) {
        self.settings = Some(LibrarySettings::from_portal(settings));
        self.reload(cx);
    }

    /// The service reported a change: apply what concerns the library.
    pub fn update_settings(&mut self, settings: &PortalSettings, cx: &mut Context<Self>) {
        let new = LibrarySettings::from_portal(settings);
        let Some(old) = self.settings.replace(new.clone()) else {
            return;
        };
        // Turning Library Preview off ends a playing preview at once; Hide Details is read when the card is drawn, so it
        // applies to the current preview and to the next ones.
        if preview_stopped_by(&old, &new) {
            self.stop_preview(cx);
        }
        if old.location != new.location {
            self.reload(cx);
            return;
        }
        let resorted = (old.sort_mode, old.sort_kind) != (new.sort_mode, new.sort_kind);
        if resorted {
            library::sort(&mut self.themes, new.sort_mode, new.sort_kind, &applied_locale());
            self.refilter();
        }
        let page = page_after_settings_change(&old, &new, self.page, self.visible.len());
        let paged_again = resorted || old.pagination != new.pagination;
        if paged_again {
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        if paged_again || page != self.page {
            self.stop_preview(cx);
            self.page = page;
            self.request_page(cx);
        }
        cx.notify();
    }

    /// The search text changed (already trimmed, lowercased and cut to its length by the header): show what matches, from
    /// page 1. An empty text shows the whole library again.
    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }
        self.query = query.to_owned();
        self.stop_preview(cx);
        self.refilter();
        self.page = 1;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.request_page(cx);
        cx.notify();
    }

    /// The search text the library lists by, for the header tests.
    #[cfg(test)]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Lists what the search lets through: the whole library, or the matches in match-count order.
    fn refilter(&mut self) {
        self.visible = library::search(&self.themes, &self.query);
    }

    /// The number of pages the visible themes fill.
    fn pages(&self) -> usize {
        self.settings.as_ref().map_or(0, |settings| {
            layout::page_count(self.visible.len(), settings.pagination)
        })
    }

    /// The jump field was confirmed (Jump or Enter): go to the page it holds. An empty field does nothing.
    fn jump_to_typed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let text = self.jump.read(cx).value();
        let Some(page) = pagination::clamp_jump(&text, self.pages()) else {
            return;
        };
        // Whatever was typed, the field shows the page that is shown afterwards.
        self.jump_synced = 0;
        self.set_page(page, cx);
        cx.notify();
    }

    /// The rule about a folder the OS keeps from Sucrose, replaced so that a test shows its page on every machine.
    #[cfg(test)]
    pub(crate) fn set_refused_rule(&mut self, rule: fn(&io::Error) -> bool) {
        self.refused_rule = rule;
    }

    /// Scans the library folder again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = self.settings.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.stop_preview(cx);
        if self.phase != Phase::Ready {
            self.phase = Phase::Scanning { skeleton: false };
        }
        let (location, mode, kind) = (settings.location, settings.sort_mode, settings.sort_kind);
        let language = applied_locale();
        let refused_rule = self.refused_rule;
        let scan = cx
            .background_executor()
            .spawn(async move { scan_library(&location, mode, kind, &language, refused_rule) });
        self.scan_task = Some(cx.spawn(async move |this, cx| {
            let result = scan.await;
            this.update(cx, |this, cx| this.on_scanned(generation, (mode, kind), result, cx))
                .ok();
        }));
        let timer = cx.background_executor().timer(SKELETON_DELAY);
        self.skeleton_task = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| {
                if this.generation == generation
                    && let Phase::Scanning { skeleton } = &mut this.phase
                {
                    *skeleton = true;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn on_scanned(
        &mut self,
        generation: u64,
        sorted_by: (SortMode, SortKind),
        result: Result<Scanned, ScanFailure>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.generation {
            return;
        }
        self.skeleton_task = None;
        match judge_scan(result, self.maintained) {
            ScanVerdict::Loaded(scanned) => {
                tracing::info!(
                    themes = scanned.themes.len(),
                    corrupt = scanned.corrupt,
                    ignored = scanned.ignored,
                    "library loaded"
                );
                self.folder_missing = false;
                self.show_scanned(scanned, sorted_by, cx);
            }
            ScanVerdict::NotCreatedYet => {
                self.folder_missing = true;
                self.show_scanned(Scanned::default(), sorted_by, cx);
            }
            verdict @ (ScanVerdict::Unreadable | ScanVerdict::Refused) => {
                self.refused = matches!(verdict, ScanVerdict::Refused);
                self.folder_missing = false;
                self.themes.clear();
                self.refilter();
                self.phase = Phase::Failed;
            }
        }
        self.request_maintenance();
        cx.emit(ScanFinished);
        cx.notify();
    }

    /// Shows the themes of a scan (an empty one gives the Empty page).
    fn show_scanned(&mut self, scanned: Scanned, sorted_by: (SortMode, SortKind), cx: &mut Context<Self>) {
        // The cards below are new; whatever plays belongs to the old list.
        self.stop_preview(cx);
        self.themes = scanned.themes;
        self.thumb_times = scanned.thumb_times;
        self.preview_failed.clear();
        // A thumbnail that failed once (a lock on a fresh file, a share that was away) gets another chance at every scan.
        self.failed.clear();
        if let Some(settings) = &self.settings
            && (settings.sort_mode, settings.sort_kind) != sorted_by
        {
            // The sort settings changed while the scan ran.
            library::sort(
                &mut self.themes,
                settings.sort_mode,
                settings.sort_kind,
                &applied_locale(),
            );
        }
        self.refilter();
        self.page = self.page.clamp(1, self.pages().max(1));
        self.phase = Phase::Ready;
        self.request_page(cx);
    }

    /// Shows page `page` (counted from 1; out of range values are clamped) and scrolls to its top.
    pub fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let page = page.clamp(1, self.pages().max(1));
        if page == self.page {
            return;
        }
        self.stop_preview(cx);
        self.page = page;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.request_page(cx);
        cx.notify();
    }

    /// A new page is shown (or the cards changed under it): logs it and forgets the previous request. The thumbnails are
    /// requested by the next render, from the rows in view ([`Self::request_visible`]).
    fn request_page(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else {
            return;
        };
        // The memory reading costs a heap walk and a DXGI query, so only a run that logs it pays (UI-07 diagnosis).
        let memory = if tracing::enabled!(tracing::Level::DEBUG) {
            sucrose_platform::memory_detail()
        } else {
            sucrose_platform::MemoryDetail::default()
        };
        let mib = |bytes: Option<u64>| bytes.map(|bytes| bytes / (1024 * 1024));
        tracing::debug!(
            page = self.page,
            pages = layout::page_count(self.visible.len(), settings.pagination),
            thumbs = self.cache.len(),
            thumb_bytes = self.cache.total_bytes(),
            preview_playing = matches!(self.preview, PreviewState::Playing { .. }),
            heap_allocated_mb = mib(memory.heap_allocated),
            heap_committed_mb = mib(memory.heap_committed),
            gpu_local_mb = mib(memory.gpu_local),
            gpu_non_local_mb = mib(memory.gpu_non_local),
            "page shown"
        );
        self.wanted.clear();
        self.requested = None;
        self.queue.set_wanted(Vec::new());
        self.pump(cx);
    }

    /// Requests the thumbnails of the cards in view and the rows next to them when those changed since the last request.
    /// The rows in view come from `grid::visible_rows`, read at render: a wheel step notifies this view and a scrollbar drag
    /// redraws the window, and `visible_rows` clamps the stale offset and notifies once more after a resize (WR-16).
    fn request_visible(&mut self, settings: &LibrarySettings, columns: usize, window: &Window, cx: &mut Context<Self>) {
        let count = layout::page_slice(self.visible.len(), self.page, settings.pagination).len();
        let rows = count.div_ceil(columns.max(1));
        let in_view = grid::visible_rows(&self.scroll, settings.margin, rows, window, cx);
        let positions = layout::cards_to_request(in_view, rows, columns, count, LOOKAHEAD_ROWS);
        if self.requested.as_ref() != Some(&positions) {
            self.request_in_view(positions, cx);
        }
    }

    /// Wants the thumbnails at page `positions` (nearest the view first): they are kept in the cache, the ones not decoded
    /// yet are queued in that order, and whatever else exceeds the cache caps is dropped from the atlas.
    fn request_in_view(&mut self, positions: Vec<usize>, cx: &mut Context<Self>) {
        let Some(pagination) = self.settings.as_ref().map(|settings| settings.pagination) else {
            return;
        };
        let range = layout::page_slice(self.visible.len(), self.page, pagination);
        let page = &self.visible[range];
        let keys: Vec<ThumbKey> = positions
            .iter()
            .filter_map(|&position| page.get(position))
            .map(|&index| thumb_key(&self.thumb_times, &self.themes[index], self.bucket))
            .collect();
        self.wanted = keys.iter().cloned().collect();
        for key in &keys {
            self.cache.touch(key);
        }
        let queued: Vec<ThumbKey> = keys
            .into_iter()
            .filter(|key| !self.cache.contains(key) && !self.failed.contains(key))
            .collect();
        let wanted = &self.wanted;
        let evicted = self.cache.trim(|key| wanted.contains(key));
        atlas::release_images(cx, evicted);
        // Numbers only: no path, folder or title reaches the log (T-03-63).
        tracing::debug!(
            first = positions.iter().min().copied().unwrap_or_default(),
            last = positions.iter().max().copied().unwrap_or_default(),
            wanted = self.wanted.len(),
            queued = queued.len(),
            "thumbnails requested"
        );
        self.queue.set_wanted(queued);
        self.requested = Some(positions);
        self.pump(cx);
    }

    /// The pointer entered (`true`) or left (`false`) the card of `folder`: with Library Preview on, a card the pointer
    /// rests on for [`HOVER_DWELL`] plays its preview; leaving releases it.
    fn hover_card(&mut self, folder: &str, hovered: bool, cx: &mut Context<Self>) {
        if !hovered {
            let released = self.preview.leave(folder);
            self.after_preview_change(released, cx);
            return;
        }
        // Values only in these lines: no folder name, title or path reaches the log (T-03-63).
        if !self.settings.as_ref().is_some_and(|settings| settings.preview) {
            tracing::debug!(reason = "preview switched off", "hover preview not started");
            return;
        }
        if self.preview.folder() == Some(folder) {
            tracing::debug!(reason = "already this card", "hover preview not started");
            return;
        }
        let Some(theme) = self.themes.iter().find(|theme| theme.folder == folder) else {
            tracing::debug!(reason = "theme not in the list", "hover preview not started");
            return;
        };
        if theme.preview.as_os_str().is_empty() {
            tracing::debug!(reason = "no preview file", "hover preview not started");
            return;
        }
        if self.preview_failed.contains(&theme.preview) {
            tracing::debug!(reason = "preview failed before", "hover preview not started");
            return;
        }
        // Another card's preview is released before this one starts.
        let released = self.preview.hover(folder);
        let timer = cx.background_executor().timer(HOVER_DWELL);
        let folder = folder.to_owned();
        self.preview_timer = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| this.on_dwell(&folder, cx)).ok();
        }));
        self.after_preview_change(released, cx);
    }

    /// The Portal leaves the library for the settings: a hovered card cannot report that the pointer left, so the preview
    /// stops here. The page, the scroll position and the search text stay as they are.
    pub fn suspend(&mut self, cx: &mut Context<Self>) {
        self.stop_preview(cx);
    }

    /// Stops the preview wherever it stands (waiting, decoding or playing) and releases its frames from GPUI's atlas. A
    /// decode that is still running ends as a stale result and is released too.
    fn stop_preview(&mut self, cx: &mut Context<Self>) {
        let released = self.preview.stop();
        self.after_preview_change(released, cx);
    }

    /// Releases `released` from GPUI's atlas, drops a decode request nothing waits for any more and redraws.
    fn after_preview_change(&mut self, released: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        if let Some(image) = released {
            atlas::release_image(cx, image);
        }
        if !matches!(self.preview, PreviewState::Waiting { .. }) {
            self.preview_timer = None;
        }
        if !matches!(self.preview, PreviewState::Decoding { .. }) {
            self.preview_job = None;
        }
        cx.notify();
    }

    /// The pointer rested on the card of `folder` for the whole dwell: decode its preview when a slot is free.
    fn on_dwell(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.preview.dwell_elapsed(folder) {
            tracing::debug!(reason = "pointer left during the dwell", "hover preview not started");
            return;
        }
        match self.themes.iter().find(|theme| theme.folder == folder) {
            Some(theme) => {
                self.preview_job = Some(PreviewJob {
                    folder: folder.to_owned(),
                    path: theme.preview.clone(),
                });
                self.pump(cx);
            }
            // The theme went away during the dwell.
            None => {
                tracing::debug!(reason = "theme left during the dwell", "hover preview not started");
                let released = self.preview.leave(folder);
                self.after_preview_change(released, cx);
            }
        }
    }

    /// The preview decode of `folder` ended. A result the pointer has moved away from is released at once.
    fn on_preview_decoded(
        &mut self,
        folder: &str,
        path: PathBuf,
        result: anyhow::Result<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        self.queue.unreserve();
        let image = match result {
            Ok(image) => Some(image),
            Err(error) => {
                // The card keeps its thumbnail and shows no message (UI-SPEC E2 error row); the path stays out of info.
                tracing::warn!(%error, "a preview could not be decoded");
                tracing::debug!(path = %path.display(), "preview not decoded");
                self.preview_failed.insert(path);
                None
            }
        };
        let frames = image.as_ref().map(|image| image.frame_count());
        let stale = match self.preview.finished(folder, image) {
            Finish::Stale(image) => {
                tracing::debug!("preview decoded for a card the pointer left");
                image
            }
            Finish::Playing => {
                tracing::debug!(
                    frames = frames.unwrap_or_default(),
                    reduce_motion = cx.reduce_motion(),
                    "preview playing"
                );
                None
            }
            Finish::Failed => None,
        };
        self.after_preview_change(stale, cx);
        self.pump(cx);
    }

    /// Starts decodes while a slot is free: the preview of the hovered card first, then the thumbnails.
    fn pump(&mut self, cx: &mut Context<Self>) {
        if self.preview_job.is_some()
            && self.queue.reserve()
            && let Some(PreviewJob { folder, path }) = self.preview_job.take()
        {
            let bucket = self.bucket;
            let decode_path = path.clone();
            let task = cx
                .background_executor()
                .spawn(async move { load_preview(&decode_path, bucket) });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| this.on_preview_decoded(&folder, path, result, cx))
                    .ok();
            })
            .detach();
        }
        while let Some(key) = self.queue.next() {
            let (path, bucket) = (key.path.clone(), key.bucket);
            let task = cx
                .background_executor()
                .spawn(async move { decode_thumbnail(&path, bucket) });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                this.update(cx, |this, cx| this.on_decoded(key, result, cx)).ok();
            })
            .detach();
        }
    }

    fn on_decoded(&mut self, key: ThumbKey, result: anyhow::Result<Arc<RenderImage>>, cx: &mut Context<Self>) {
        self.queue.finish(&key);
        match result {
            Ok(image) => {
                // What is in view stays, whatever the caps say; the rest goes least recently shown first.
                let wanted = &self.wanted;
                let evicted = self.cache.insert_keeping(key, image, |key| wanted.contains(key));
                atlas::release_images(cx, evicted);
            }
            Err(error) => {
                tracing::warn!(%error, "a thumbnail could not be decoded");
                tracing::debug!(path = %key.path.display(), "thumbnail not decoded");
                self.failed.insert(key);
            }
        }
        if self.queue.is_idle() {
            tracing::debug!(
                images = self.cache.len(),
                bytes = self.cache.total_bytes(),
                "thumbnail cache"
            );
        }
        self.pump(cx);
        cx.notify();
    }

    /// The cards of the page that is shown.
    fn cards(&mut self, settings: &LibrarySettings, columns: usize, cx: &mut Context<Self>) -> Vec<CardData> {
        let this = cx.entity().downgrade();
        let range = layout::page_slice(self.visible.len(), self.page, settings.pagination);
        while self.focus.len() < range.len() {
            self.focus.push(cx.focus_handle().tab_stop(true));
        }
        let handles: Rc<[FocusHandle]> = self.focus[..range.len()].iter().cloned().collect();
        let count = range.len();
        // The theme texts follow the language of the Portal at every frame, as the texts of the Portal itself do.
        let language = applied_locale();
        let local_lock = {
            let capabilities = sucrose_platform::current().capabilities();
            capabilities.lock_screen_live || capabilities.lock_screen_picture
        };
        let mut cards = Vec::with_capacity(count);
        for (position, slot) in range.enumerate() {
            let index = self.visible[slot];
            let theme = &self.themes[index];
            let key = thumb_key(&self.thumb_times, theme, self.bucket);
            let thumb = thumb_for(
                self.cache.peek(&key),
                self.failed.contains(&key),
                self.wanted.contains(&key),
            );
            let folder = theme.folder.clone();
            let hover_folder = theme.folder.clone();
            let on_hover_view = this.clone();
            let on_hover: card::HoverHandler = Rc::new(move |hovered, _, cx| {
                on_hover_view
                    .update(cx, |view, cx| view.hover_card(&hover_folder, hovered, cx))
                    .ok();
            });
            let on_use_view = this.clone();
            let on_use: card::UseHandler = Rc::new(move |_, cx| {
                on_use_view.update(cx, |view, cx| view.use_theme(&folder, cx)).ok();
            });
            // The card menu's own items: Review Theme and Show in Folder (the folder is the one the scan listed, T-05-81).
            let review_view = this.clone();
            let review_folder = theme.folder.clone();
            let on_review: ActionHandler = Rc::new(move |window, cx| {
                review_view
                    .update(cx, |view, cx| view.review_theme(&review_folder, window, cx))
                    .ok();
            });
            let (opener, theme_dir) = (Rc::clone(&self.opener), theme.dir.clone());
            let on_folder: ActionHandler = Rc::new(move |_, cx| opener(&theme_dir, cx));
            let (share_view, share_folder) = (this.clone(), theme.folder.clone());
            let on_share: ActionHandler = Rc::new(move |window, cx| {
                share_view
                    .update(cx, |view, cx| view.share_theme(&share_folder, window, cx))
                    .ok();
            });
            let (edit_view, edit_folder) = (this.clone(), theme.folder.clone());
            let on_edit: ActionHandler = Rc::new(move |window, cx| {
                edit_view
                    .update(cx, |view, cx| view.edit_theme(&edit_folder, window, cx))
                    .ok();
            });
            let (delete_view, delete_folder) = (this.clone(), theme.folder.clone());
            let on_delete: ActionHandler = Rc::new(move |window, cx| {
                delete_view
                    .update(cx, |view, cx| view.delete_theme(&delete_folder, window, cx))
                    .ok();
            });
            // Add to Cycle or Remove from Cycle: only while cycling is on; the label follows the list the service broadcast and the
            // choice sends the opposite of it (no confirmation: it is reversible, UI-SPEC).
            let cycle = settings.cycling_active.then(|| {
                let skipped = settings.cycling_exclusion.contains(&theme.folder);
                let (link, folder) = (self.link.clone(), theme.folder.clone());
                CycleItem {
                    skipped,
                    on_toggle: Rc::new(move |_, _| {
                        link.send(PortalRequest::Change(SettingChange::CyclingExclude {
                            folder: folder.clone(),
                            excluded: !skipped,
                        }));
                    }),
                }
            });
            // Lock Screen: Video and Gif themes, where the platform has a lock screen; the suffix Selected for the current medium.
            let lock = lock_offered(theme.info.kind, self.lock_view.as_ref(), local_lock).then(|| {
                let (lock_view, lock_folder) = (this.clone(), theme.folder.clone());
                LockItem {
                    selected: lock_is_selected(self.lock_view.as_ref(), &theme.folder),
                    connected: self.connected,
                    on_open: Rc::new(move |window, cx| {
                        lock_view
                            .update(cx, |view, cx| view.lock_screen_theme(&lock_folder, window, cx))
                            .ok();
                    }),
                }
            });
            let needs_newer_app = matches!(theme.compatibility, library::Compatibility::NeedsNewerApp { .. });
            // Customize follows the D-19 rule: the types and engines that have a property set (the service still decides
            // which set applies and answers a theme without one with the empty state).
            let customize: Option<card::CustomizeHandler> = (!needs_newer_app
                && customizable(theme.info.kind, &settings.engines, self.engines.as_ref()))
            .then(|| {
                let customize_view = this.clone();
                let customize_folder = theme.folder.clone();
                Rc::new(move |_: &mut Window, cx: &mut App| {
                    customize_view
                        .update(cx, |_, cx| cx.emit(Customize(customize_folder.clone())))
                        .ok();
                }) as card::CustomizeHandler
            });
            let on_arrow: card::ArrowHandler = {
                let handles = Rc::clone(&handles);
                Rc::new(move |arrow, window, cx| {
                    let arrow = arrow.along_row(crate::theme::direction().is_rtl());
                    if let Some(next) = layout::neighbor(position, count, columns, arrow) {
                        window.focus(&handles[next], cx);
                    }
                })
            };
            let displays = self
                .runtime
                .as_ref()
                .map_or(&[][..], |runtime| runtime.displays.as_slice());
            let selected = self
                .runtime
                .as_ref()
                .is_some_and(|runtime| runtime.running && runtime.selected.as_deref() == Some(&theme.folder));
            cards.push(CardData {
                index,
                title: SharedString::from(library::display_title(&theme.info, &theme.folder, &language).to_owned()),
                description: library::display_description(&theme.info, &language)
                    .map(|text| SharedString::from(text.to_owned())),
                thumb,
                needs_newer_app: matches!(theme.compatibility, library::Compatibility::NeedsNewerApp { .. }),
                selected,
                badges: card::monitor_badges(&theme.folder, displays, settings.display_screen_type),
                pending: self.pending_use.as_deref() == Some(&theme.folder),
                state: card::use_state(theme, self.runtime.as_ref(), self.engines.as_ref(), self.connected),
                focus: handles[position].clone(),
                on_use,
                on_arrow,
                preview: self.preview.image_of(&theme.folder).cloned(),
                preview_hide: settings.preview_hide,
                on_hover,
                customize,
                menu: Some(MenuActions {
                    on_review,
                    on_folder,
                    on_share,
                    on_edit,
                    on_delete,
                    cycle,
                    playing: self.is_playing(&theme.folder),
                    lock,
                }),
            });
        }
        cards
    }
}

impl Render for LibraryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bucket = Bucket::for_scale(window.scale_factor());
        if bucket != self.bucket {
            self.bucket = bucket;
            self.request_page(cx);
        }
        let blocked = self.drops_blocked(window, cx);
        let layer = self
            .drop
            .showing(blocked, cx)
            .then(|| self.drop.element(self.connected, cx));
        let Some(settings) = self.settings.clone() else {
            // Before the service's first answer the page is empty; a drag still gets its line (the service is not connected).
            return div()
                .relative()
                .size_full()
                .when_some(layer, |page, layer| page.child(layer))
                .into_any_element();
        };
        let content_width = (f32::from(window.viewport_size().width) - 2.0 * grid::CONTENT_PADDING).max(0.0);
        // While the service prepares a library that shows nothing yet, the skeleton grid and the preparing line stand in for
        // the empty and error states; with themes on screen the maintenance stays unseen.
        let preparing = self.preparing
            && self.themes.is_empty()
            && matches!(
                self.phase,
                Phase::Ready | Phase::Failed | Phase::Scanning { skeleton: true }
            );
        let content = match self.phase {
            _ if preparing => grid::skeleton(content_width, settings.margin, settings.adaptive_layout, &self.scroll),
            Phase::Scanning { skeleton: true } => {
                grid::skeleton(content_width, settings.margin, settings.adaptive_layout, &self.scroll)
            }
            Phase::Ready | Phase::Failed => {
                let state = grid::library_state(
                    self.phase == Phase::Failed,
                    self.themes.len(),
                    &self.query,
                    self.visible.len(),
                );
                match state {
                    grid::LibraryState::LoadError => {
                        let this = cx.entity().downgrade();
                        let change = cx.entity().downgrade();
                        let retry = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            this.update(cx, |view, cx| view.reload(cx)).ok();
                        };
                        let relocate = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            change.update(cx, |_, cx| cx.emit(ChangeLocation)).ok();
                        };
                        if self.refused {
                            let settings = cx.entity().downgrade();
                            let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                let pane = NoteButton(SettingsPane::FilesAndFolders);
                                settings.update(cx, |_, cx| cx.emit(pane)).ok();
                            };
                            grid::folder_refused_error(retry, open, relocate)
                        } else {
                            grid::load_error(retry, relocate)
                        }
                    }
                    grid::LibraryState::Empty => {
                        let change = cx.entity().downgrade();
                        grid::empty(move |_, _, cx| {
                            change.update(cx, |_, cx| cx.emit(ChangeLocation)).ok();
                        })
                    }
                    grid::LibraryState::SearchEmpty => grid::search_empty(),
                    grid::LibraryState::Grid => {
                        let columns = layout::columns(content_width, settings.margin, settings.adaptive_layout);
                        self.request_visible(&settings, columns, window, cx);
                        let cards = self.cards(&settings, columns, cx);
                        grid::page(
                            cards,
                            content_width,
                            settings.margin,
                            settings.adaptive_layout,
                            &self.scroll,
                            cx,
                        )
                    }
                }
            }
            Phase::Idle | Phase::Scanning { skeleton: false } => div().size_full().into_any_element(),
        };

        // The pagination bar sits under the scrolling grid and shows from two pages on.
        let pages = self.pages();
        self.jump_total.set(pages.max(1));
        let bar = (self.phase == Phase::Ready && pages > 1).then(|| {
            if self.jump_synced != self.page {
                self.jump_synced = self.page;
                let text = SharedString::from(self.page.to_string());
                self.jump.update(cx, |state, cx| state.set_value(text, window, cx));
            }
            let this = cx.entity().downgrade();
            let on_page: pagination::PageHandler = Rc::new({
                let this = this.clone();
                move |page, _, cx| {
                    this.update(cx, |view, cx| view.set_page(page, cx)).ok();
                }
            });
            let on_jump: pagination::JumpHandler = Rc::new(move |window, cx| {
                this.update(cx, |view, cx| view.jump_to_typed(window, cx)).ok();
            });
            pagination::bar(self.page, pages, &self.jump, on_page, on_jump)
        });
        v_flex()
            .relative()
            .size_full()
            // A drag with files moves over the window: the layer shows while it does (UI-SPEC "Drop overlay"), and a drop ends it.
            .on_drag_move::<ExternalPaths>(cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                if this.drop.moved(event.bounds.contains(&event.event.position)) {
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.dropped(paths, window, cx)))
            .child(div().flex_1().min_h_0().w_full().child(content))
            .when(preparing, |column| column.child(grid::preparing(cx)))
            .when_some(bar, |column, bar| column.child(bar))
            .when_some(layer, |column, layer| column.child(layer))
            .into_any_element()
    }
}

/// What a card shows for its thumbnail: the image when it is cached, the failure when it could not be decoded, the
/// animated skeleton while a wanted thumbnail waits for its decode, and a static fill for a card nothing was requested for.
pub(crate) fn thumb_for(cached: Option<Arc<RenderImage>>, failed: bool, wanted: bool) -> Thumb {
    match cached {
        Some(image) => Thumb::Ready(image),
        None if failed => Thumb::Failed,
        None if wanted => Thumb::Loading,
        None => Thumb::Idle,
    }
}

/// Whether the settings change from `old` to `new` ends the live preview: `Changed(LibraryPreview(false))`. `LibraryPreviewHide`
/// only changes how the strip is drawn.
fn preview_stopped_by(old: &LibrarySettings, new: &LibrarySettings) -> bool {
    old.preview && !new.preview
}

/// The page to show after the settings changed from `old` to `new` with `count` themes loaded: page 1 when the order or the
/// page size changed, otherwise the current page kept inside the page range.
fn page_after_settings_change(old: &LibrarySettings, new: &LibrarySettings, page: usize, count: usize) -> usize {
    let reordered = (old.sort_mode, old.sort_kind) != (new.sort_mode, new.sort_kind);
    if reordered || old.pagination != new.pagination {
        return 1;
    }
    page.clamp(1, layout::page_count(count, new.pagination).max(1))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::bin_key_for;

    #[test]
    fn the_bin_is_the_recycle_bin_on_windows_and_the_trash_elsewhere() {
        assert_eq!(bin_key_for("windows"), "Portal.Bin.RecycleBin");
        assert_eq!(bin_key_for("macos"), "Portal.Bin.Trash");
        assert_eq!(bin_key_for("linux"), "Portal.Bin.Trash");
        let english = |os: &str| rust_i18n::t!(bin_key_for(os), locale = "en").into_owned();
        assert_eq!(english("windows"), "Recycle Bin");
        assert_eq!(english("linux"), "Trash");
    }

    use sucrose_core::settings::{DisplayScreenType, SortKind, SortMode};

    use super::{EngineChoices, LibrarySettings, layout, page_after_settings_change, preview_stopped_by, thumb_for};
    use crate::library::card::Thumb;
    use gpui_kit::RenderImage;
    use std::sync::Arc;
    use sucrose_core::settings::EngineType;

    fn image() -> Arc<RenderImage> {
        let frame = image::Frame::new(image::ImageBuffer::from_pixel(2, 2, image::Rgba([1, 2, 3, 255])));
        Arc::new(RenderImage::new(vec![frame]))
    }

    /// Marks the child run of [`an_empty_location_is_the_library_of_the_data_folder`]; its value is the data folder it was given.
    const LOCATION_CHILD: &str = "SUCROSE_LIBRARY_LOCATION_TEST_CHILD";

    /// The child half of [`an_empty_location_is_the_library_of_the_data_folder`]: started with `SUCROSE_DATA_DIR` set, an empty
    /// location is that folder's `Library`; without the marker (every normal run) it does nothing.
    #[test]
    fn child_entry_of_the_library_location_test() {
        let Ok(data) = std::env::var(LOCATION_CHILD) else {
            return;
        };
        let settings = sucrose_ipc::portal::PortalSettings::default();
        assert_eq!(settings.library_location, "");
        assert_eq!(super::location_of(&settings), PathBuf::from(data).join("Library"));
    }

    /// Debug classic-restore-library-empty: the Portal resolves an empty location as the service does, against the data folder
    /// (`SUCROSE_DATA_DIR` when set), never the real C# folder. The variable is process-wide, so a child run of this binary has it.
    #[test]
    fn an_empty_location_is_the_library_of_the_data_folder() {
        let exe = std::env::current_exe().expect("the test binary");
        // Never created or read: `location_of` only builds the path.
        let data = std::env::temp_dir().join("sucrose-library-location-child");
        let output = std::process::Command::new(&exe)
            .args([
                "--exact",
                "library::tests::child_entry_of_the_library_location_test",
                "--test-threads=1",
            ])
            .env(LOCATION_CHILD, &data)
            .env(sucrose_core::paths::DATA_DIR_ENV, &data)
            .output()
            .expect("the child runs");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{stdout}");
        assert!(stdout.contains("1 passed"), "the child test ran: {stdout}");
    }

    #[test]
    fn library_thumb_for_picks_ready_failed_loading_or_idle() {
        assert!(matches!(thumb_for(Some(image()), false, false), Thumb::Ready(_)));
        assert!(
            matches!(thumb_for(Some(image()), true, true), Thumb::Ready(_)),
            "a cached image wins"
        );
        assert!(matches!(thumb_for(None, true, false), Thumb::Failed));
        assert!(matches!(thumb_for(None, true, true), Thumb::Failed));
        assert!(matches!(thumb_for(None, false, true), Thumb::Loading));
        assert!(matches!(thumb_for(None, false, false), Thumb::Idle));
    }

    fn settings() -> LibrarySettings {
        LibrarySettings {
            location: PathBuf::from("Library"),
            pagination: 30,
            adaptive_layout: 0,
            margin: 10.0,
            sort_mode: SortMode::Creation,
            sort_kind: SortKind::Descending,
            preview: false,
            preview_hide: false,
            display_screen_type: DisplayScreenType::PerDisplay,
            engines: EngineChoices {
                gif: EngineType::MpvPlayerLive,
                url: EngineType::CefSharpLive,
                web: EngineType::CefSharpLive,
                video: EngineType::MpvPlayerLive,
                youtube: EngineType::CefSharpLive,
            },
            delete_confirm: true,
            cycling_active: false,
            cycling_exclusion: Vec::new(),
        }
    }

    /// A thumbnail that could not be decoded is tried again after a scan (Try Again, a move, an import, a delete): only a
    /// file written again used to give it a second chance.
    #[gpui_kit::test]
    fn a_new_scan_gives_a_failed_thumbnail_another_chance(cx: &mut gpui_kit::TestAppContext) {
        use crate::library::thumbs::{Bucket, ThumbKey};
        use gpui_kit::AppContext as _;

        cx.update(gpui_kit::init);
        let (link, _requests) = crate::ipc::ServiceLink::recording();
        let slot: std::rc::Rc<std::cell::RefCell<Option<gpui_kit::Entity<super::LibraryView>>>> = Default::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let view = cx.new(|cx| super::LibraryView::new(link, window, cx));
            *handed.borrow_mut() = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let view = slot.borrow().clone().expect("the view was built with the window");
        let key = ThumbKey {
            path: PathBuf::from("Library/theme/Thumbnail.png"),
            modified: None,
            bucket: Bucket::for_scale(1.0),
        };
        view.update(window, |view, cx| {
            view.failed.insert(key.clone());
            assert!(view.failed.contains(&key));
            view.show_scanned(
                super::Scanned::default(),
                (SortMode::Creation, SortKind::Descending),
                cx,
            );
            assert!(view.failed.is_empty(), "the scan forgot the failed thumbnail");
        });
    }

    #[test]
    fn preview_turned_off_stops_the_live_preview_and_hide_details_does_not() {
        let on = LibrarySettings {
            preview: true,
            ..settings()
        };
        let off = settings();
        assert!(preview_stopped_by(&on, &off));
        assert!(!preview_stopped_by(&off, &on), "turning it on stops nothing");
        assert!(!preview_stopped_by(&on, &on));
        let hidden = LibrarySettings {
            preview_hide: true,
            ..on.clone()
        };
        assert!(!preview_stopped_by(&on, &hidden));
        assert_ne!(
            on, hidden,
            "a Hide Details change is still a settings change the cards redraw for"
        );
    }

    #[test]
    fn a_new_page_size_returns_to_page_one_with_the_new_page_count() {
        let old = settings();
        let new = LibrarySettings {
            pagination: 10,
            ..settings()
        };
        assert_eq!(layout::page_count(40, old.pagination), 2);
        assert_eq!(layout::page_count(40, new.pagination), 4);
        assert_eq!(page_after_settings_change(&old, &new, 2, 40), 1);
    }

    #[test]
    fn a_new_sort_order_returns_to_page_one() {
        let old = settings();
        for new in [
            LibrarySettings {
                sort_mode: SortMode::Name,
                ..settings()
            },
            LibrarySettings {
                sort_kind: SortKind::Ascending,
                ..settings()
            },
        ] {
            assert_eq!(page_after_settings_change(&old, &new, 2, 40), 1);
        }
    }

    #[test]
    fn a_new_layout_keeps_the_page() {
        let old = settings();
        for new in [
            LibrarySettings {
                adaptive_layout: 3,
                ..settings()
            },
            LibrarySettings {
                margin: 25.0,
                ..settings()
            },
        ] {
            assert_eq!(page_after_settings_change(&old, &new, 2, 40), 2);
        }
    }

    #[test]
    fn an_unchanged_page_is_clamped_into_the_range() {
        let settings = settings();
        assert_eq!(page_after_settings_change(&settings, &settings, 5, 40), 2);
        assert_eq!(page_after_settings_change(&settings, &settings, 1, 0), 1);
    }

    /// A log writer that appends to a shared buffer.
    #[derive(Clone, Default)]
    struct LogBuffer(Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for LogBuffer {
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

    /// Everything `run` logs on this thread, one line per event that names its level.
    fn captured<T>(run: impl FnOnce() -> T) -> (T, String) {
        let buffer = LogBuffer::default();
        let writer = buffer.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .without_time()
            .with_max_level(tracing::Level::TRACE)
            .finish();
        let value = tracing::subscriber::with_default(subscriber, run);
        let bytes = buffer
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        (value, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A per-process scratch folder that does not exist yet.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sucrose-portal-library-missing-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn scan_of(location: &std::path::Path) -> Result<super::Scanned, super::ScanFailure> {
        super::scan_library(
            location,
            SortMode::Name,
            SortKind::Ascending,
            "en",
            sucrose_platform::folder_refused,
        )
    }

    /// macOS's refusal, a folder that is missing and one that cannot be read for another reason end differently, also
    /// before the service has reported its maintenance (06-71, D-18).
    #[test]
    fn a_scan_refused_by_macos_is_told_from_a_missing_folder() {
        use std::io;

        fn as_on_macos(error: &io::Error) -> bool {
            sucrose_platform::refused_by_macos("macos", error.raw_os_error())
        }
        let root = scratch("refused");
        std::fs::create_dir_all(&root).expect("create scratch folder");
        // A file where the library folder belongs: listing it fails.
        let file = root.join("Library");
        std::fs::write(&file, b"").expect("the file can be written");
        let of = |location: &std::path::Path, refused: fn(&io::Error) -> bool| {
            super::scan_library(location, SortMode::Name, SortKind::Ascending, "en", refused)
        };

        for maintained in [false, true] {
            let (verdict, log) = captured(|| super::judge_scan(of(&file, |_| true), maintained));
            assert!(
                matches!(verdict, super::ScanVerdict::Refused),
                "maintained {maintained}"
            );
            let warnings: Vec<&str> = log.lines().filter(|line| line.contains("WARN")).collect();
            assert_eq!(warnings.len(), 1, "{log}");
            assert!(
                warnings[0].contains("macOS didn't let Sucrose open the library folder"),
                "{log}"
            );
            assert!(warnings[0].contains("os error"), "the number is there: {log}");
            assert!(!log.contains("sucrose-portal-library"), "the folder is not: {log}");

            let (verdict, log) = captured(|| super::judge_scan(of(&file, as_on_macos), maintained));
            assert!(matches!(verdict, super::ScanVerdict::Unreadable));
            assert!(log.contains("os error"), "{log}");

            let (verdict, _) = captured(|| super::judge_scan(of(&root.join("Gone"), as_on_macos), maintained));
            if maintained {
                assert!(matches!(verdict, super::ScanVerdict::Unreadable));
            } else {
                assert!(matches!(verdict, super::ScanVerdict::NotCreatedYet));
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_library_folder_before_the_maintenance_is_an_empty_library_without_a_warning() {
        let location = scratch("before").join("Library");
        let result = scan_of(&location);
        assert!(matches!(result, Err(super::ScanFailure::Missing(_))));
        let (verdict, log) = captured(|| super::judge_scan(result, false));
        assert!(matches!(verdict, super::ScanVerdict::NotCreatedYet));
        assert!(!log.contains("WARN") && !log.contains("ERROR"), "{log}");
        assert!(log.contains("the library folder does not exist yet"), "{log}");
    }

    #[test]
    fn missing_library_folder_after_the_maintenance_is_unreadable_with_a_warning() {
        let location = scratch("after").join("Library");
        let result = scan_of(&location);
        assert!(matches!(result, Err(super::ScanFailure::Missing(_))));
        let (verdict, log) = captured(|| super::judge_scan(result, true));
        assert!(matches!(verdict, super::ScanVerdict::Unreadable));
        let warnings: Vec<&str> = log.lines().filter(|line| line.contains("WARN")).collect();
        assert_eq!(warnings.len(), 1, "{log}");
        assert!(warnings[0].contains("the library folder cannot be read"), "{log}");
    }

    #[test]
    fn missing_library_folder_rule_keeps_the_warning_for_a_location_that_is_a_file() {
        let root = scratch("file");
        std::fs::create_dir_all(&root).expect("create scratch folder");
        let file = root.join("Library");
        std::fs::write(&file, b"").expect("a file where the library folder belongs");
        let result = scan_of(&file);
        assert!(matches!(result, Err(super::ScanFailure::Unreadable(_))));
        let (verdict, log) = captured(|| super::judge_scan(result, false));
        assert!(matches!(verdict, super::ScanVerdict::Unreadable));
        assert_eq!(log.lines().filter(|line| line.contains("WARN")).count(), 1, "{log}");

        // An existing empty folder is a loaded, empty library and logs nothing here.
        let empty = root.join("Empty");
        std::fs::create_dir_all(&empty).expect("create empty library");
        let (verdict, log) = captured(|| super::judge_scan(scan_of(&empty), false));
        assert!(matches!(verdict, super::ScanVerdict::Loaded(scanned) if scanned.themes.is_empty()));
        assert!(!log.contains("WARN"), "{log}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

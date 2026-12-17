//! The store page (STOR-02, STOR-03, UI-SPEC "Store page (Round B)"): the category sidebar and the card grid of the index that
//! the service downloaded into the legacy `Cache/Store` folder. The Portal makes no network request: it sends
//! `StoreRefresh` and `StoreCards` to the service and reads the files the service names, on the background executor
//! (the index is parsed there, each card's `SucroseInfo.json` is read there and each cover is decoded there at card size).
//!
//! The memory of the page is bounded (05-CONTEXT D-01 "Planner confirmations" item 4): the Portal holds one parsed index, replaced and
//! not added to by a refresh; the covers go through the library's thumbnail cache (64 images, 48 MiB) and leave GPUI's image atlas
//! through [`atlas::release_image`] whenever the page, the category or the whole store page changes; the details of a page's cards
//! are at most one page of short texts (a title and a description in each UI language a theme carries, see [`card_texts`]).

mod browse;
mod card;
mod sidebar;

pub use sidebar::category_name;

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    fs::File,
    io::Read as _,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::SystemTime,
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    button::Button,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::library::{display_description, display_title};
use sucrose_core::theme::{LocalizedText, SucroseInfo};
use sucrose_ipc::portal::{
    PortalRequest, PortalSettings, StoreCardRef, StoreIndexSource, StoreIndexView, StoreInstallFailure,
    StoreInstallView, StoreStageView,
};
use sucrose_store::{CacheLayout, IndexKind, StoreError, StoreIndex, WallpaperEntry};

use crate::{
    atlas,
    dialogs::report::open_report,
    i18n::{applied_locale, tr, tr_with},
    ipc::ServiceLink,
    library::{
        card::{HoverHandler, Thumb},
        grid, layout, pagination,
        preview::{Finish, HOVER_DWELL, PreviewState, load_preview},
        thumb_for,
        thumbs::{
            Bucket, CACHE_BYTES, CACHE_IMAGES, DECODE_SLOTS, DecodeQueue, ThumbCache, ThumbKey, decode_thumbnail,
        },
    },
    theme, toast,
};

use card::{Body, InstallControl, InstallHandler, ReportHandler, StoreCardData, Text};

/// Binds the keys the store page adds to gpui-kit's own (the Menu key opens a card's menu). Call once after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    card::init(cx);
}

/// How many rows above and below the rows in view get their covers too, so a slow scroll finds them ready.
const LOOKAHEAD_ROWS: usize = 1;
/// The most bytes a card's `SucroseInfo.json` may have (the service caps its download at the same size).
const INFO_CAP: u64 = 1 << 20;
/// The most characters of a title and of a description the page keeps; the card draws one line of each anyway.
const TITLE_CHARS: usize = 200;
const DESCRIPTION_CHARS: usize = 500;
/// The file of a card's details in its cache folder.
const INFO_FILE: &str = "SucroseInfo.json";
/// How long the install control shows that an install ended, added or failed, before the card is idle again.
const INSTALL_RESULT_SHOWN: std::time::Duration = std::time::Duration::from_secs(3);

/// The settings the page reads, from what the service reported.
#[derive(Debug, Clone, PartialEq)]
struct StoreSettings {
    /// Whether adult wallpapers show (`StoreAdult`, Unsafe Content).
    adult: bool,
    /// Cards per page, 1..=100 (`StorePagination`).
    pagination: usize,
    /// The most columns, 0 for no cap.
    adaptive_layout: usize,
    /// The gap between cards.
    margin: f32,
    /// Whether a card the pointer rests on plays its preview (`StorePreview`).
    preview: bool,
    /// Whether the title strip hides while a preview plays (`StorePreviewHide`).
    preview_hide: bool,
}

impl StoreSettings {
    fn from_portal(settings: &PortalSettings) -> Self {
        Self {
            adult: settings.store_adult,
            pagination: usize::from(settings.store_pagination).clamp(1, 100),
            adaptive_layout: usize::from(settings.adaptive_layout),
            margin: f32::from(settings.adaptive_margin),
            preview: settings.store_preview,
            preview_hide: settings.store_preview_hide,
        }
    }
}

impl Default for StoreSettings {
    fn default() -> Self {
        Self::from_portal(&PortalSettings::default())
    }
}

/// Where the page stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The store page was never opened: nothing was asked.
    Idle,
    /// The first index was asked for and has not arrived: the skeleton.
    Loading,
    /// An index is held (also while a refresh runs: the previous grid stays until the new index arrives).
    Ready,
    /// The Soferity host cannot be reached (D-37).
    Broken,
    /// The server answered with something that is not an index (D-37), or the file could not be read.
    Unknown,
}

/// The details of a card, read from its cache folder.
#[derive(Debug, Clone, PartialEq)]
struct Details {
    /// The texts of its `SucroseInfo.json` (see [`card_texts`]). The language they are shown in is chosen when the card is
    /// drawn, as the legacy card converted them for the UI culture (`LocalizationConverter`), so a language change shows on
    /// the cards at once.
    texts: Box<SucroseInfo>,
    /// The key of the card, the title of a theme that has none.
    key: String,
    cover: PathBuf,
    modified: Option<SystemTime>,
    /// Whether the theme needs a newer Sucrose than this one (`AppVersion` of its `SucroseInfo.json`).
    incompatible: bool,
}

impl Details {
    /// The title the card shows in the UI language `language` (a locale code such as `tr`): the theme's text of that
    /// language, else its base title, else the key of the card.
    fn title(&self, language: &str) -> String {
        display_title(&self.texts, &self.key, language).to_owned()
    }

    /// The description the card shows in the UI language `language`, when the theme has one.
    fn description(&self, language: &str) -> Option<String> {
        display_description(&self.texts, language).map(str::to_owned)
    }
}

/// A preview decode that waits for a free decode slot.
struct PreviewJob {
    folder: String,
    path: PathBuf,
}

/// The name a card's preview state is keyed by: `<category>/<key>` (a category never holds a separator).
fn folder_of(category: &str, key: &str) -> String {
    format!("{category}/{key}")
}

/// What the page knows of one card.
#[derive(Debug, Clone, PartialEq)]
enum CardState {
    /// Asked for, no answer yet.
    Waiting,
    /// The service could not load the details (or the name is one it refuses).
    Missing,
    /// The details are read.
    Ready(Details),
}

/// The error toast of a failed install, by cause: the store cannot be reached, the theme could not be installed (a request or a
/// download failed, the answer was refused, the theme needs a newer Sucrose) or the library folder could not be written.
fn failure_toast(failure: StoreInstallFailure, title: &str) -> String {
    match failure {
        StoreInstallFailure::Offline => tr("Portal.StorePage.OfflineToast").to_string(),
        StoreInstallFailure::Download | StoreInstallFailure::Integrity | StoreInstallFailure::Incompatible => {
            tr_with("Portal.StorePage.InstallFailedToast", &[("title", title)]).to_string()
        }
        StoreInstallFailure::Library => tr_with("Portal.StorePage.SaveFailedToast", &[("title", title)]).to_string(),
    }
}

/// The install of one card, from its click to the end of the 3 s that show how it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InstallEntry {
    control: InstallControl,
    /// The title the toasts and the tooltip name, as it was when the card was clicked.
    title: String,
}

/// One card of the page that is shown.
#[derive(Debug, Clone)]
struct PageCard {
    category: String,
    key: String,
    cover: String,
    /// What the service is asked for; `None` for a name it refuses.
    request: Option<StoreCardRef>,
    state: CardState,
}

/// Reads a card's details from its cache folder: the title and the description of its `SucroseInfo.json` and the cover.
/// `None` when the file is not there, is too large, is not a `SucroseInfo.json` or the cover name could leave the folder.
fn read_details(dir: &Path, cover: &str, fallback_title: &str) -> Option<Details> {
    if !sucrose_store::cache::is_plain_name(cover) {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(dir.join(INFO_FILE))
        .ok()?
        .take(INFO_CAP + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > INFO_CAP {
        return None;
    }
    let info = sucrose_core::theme::parse_info(&String::from_utf8(bytes).ok()?).ok()?;
    let cover = dir.join(cover);
    let modified = std::fs::metadata(&cover).and_then(|metadata| metadata.modified()).ok();
    let incompatible = info.app_version > sucrose_core::version::app_version();
    Some(Details {
        texts: Box::new(card_texts(info)),
        key: cut(fallback_title.to_owned(), TITLE_CHARS),
        cover,
        modified,
        incompatible,
    })
}

/// What a card keeps of its `SucroseInfo.json`: the title, the description and the entries of `Localization` whose key is
/// one of the 25 UI languages, each text cut to what the strip shows; every other field is left empty, so the details of a
/// page stay a few short texts per card whatever the file holds.
fn card_texts(info: SucroseInfo) -> SucroseInfo {
    let localization = info.localization.map(|texts| {
        texts
            .into_iter()
            .filter(|(code, _)| {
                sucrose_core::language::ALL
                    .iter()
                    .any(|language| language.code().eq_ignore_ascii_case(code))
            })
            .map(|(code, text)| {
                let text = LocalizedText {
                    title: cut(text.title, TITLE_CHARS),
                    description: cut(text.description, DESCRIPTION_CHARS),
                };
                (code, text)
            })
            .collect()
    });
    SucroseInfo {
        title: cut(info.title, TITLE_CHARS),
        description: cut(info.description, DESCRIPTION_CHARS),
        localization,
        thumbnail: String::new(),
        preview: String::new(),
        author: String::new(),
        license: None,
        contact: String::new(),
        source: String::new(),
        tags: None,
        extra: Default::default(),
        ..info
    }
}

/// `text` cut to its first `chars` characters.
fn cut(mut text: String, chars: usize) -> String {
    if let Some((end, _)) = text.char_indices().nth(chars) {
        text.truncate(end);
    }
    text
}

/// The store page: owned by the Portal's root entity, which feeds it the service's answers and the settings.
pub struct StoreView {
    link: ServiceLink,
    layout: CacheLayout,
    settings: StoreSettings,
    phase: Phase,
    /// Whether the store page is the one on screen.
    shown: bool,
    /// The parsed index; replaced, never added to, by a refresh.
    index: Option<Arc<StoreIndex>>,
    /// The sidebar rows and the locale they were built in.
    rows: Vec<sidebar::Item>,
    rows_locale: String,
    /// The category on show; `None` is All.
    category: Option<String>,
    /// The search text as the header gave it (trimmed, lowercased, at most 20 characters), and its words.
    query: String,
    words: Vec<String>,
    /// What the search lists, as (category key, wallpaper key) in result order; `None` while no word is searched.
    hits: Option<Vec<(String, String)>>,
    /// Bumped whenever what is listed is asked for again, so a search result for an older query or category is dropped.
    search_generation: u64,
    search_task: Option<Task<()>>,
    /// The single live hover preview; its frames never enter `cache` (they are not covers).
    preview: PreviewState<Arc<RenderImage>>,
    /// The dwell timer of the card the pointer rests on; dropping it cancels the wait.
    preview_timer: Option<Task<()>>,
    /// The preview decode that waits for a decode slot.
    preview_job: Option<PreviewJob>,
    /// Cards whose preview could not be fetched or decoded, so the page does not try (and log) them again.
    preview_failed: HashSet<String>,
    /// The installs that run or ended a moment ago, by `<category>/<key>`: a card that is built again (another page, another
    /// category, the other tab) finds its install here and shows the ring where the install is.
    installs: HashMap<String, InstallEntry>,
    /// The 3 s timers that end the show of an install's result; dropping one cancels it.
    install_timers: HashMap<String, Task<()>>,
    /// Whether the link to the service is up, as the app last said ([`StoreView::set_connected`]).
    connected: bool,
    /// The keyboard focus of each card of the page, by position: Shift+F10 and the Menu key open the menu of the one that has it.
    card_focus: Vec<FocusHandle>,
    _visibility: Subscription,
    /// The focus of the category sidebar, which is one tab stop, and the row its keyboard cursor is on while it has the focus.
    sidebar_focus: FocusHandle,
    sidebar_cursor: Option<usize>,
    /// How many wallpapers the category shows with the adult setting.
    count: usize,
    /// The page shown, counted from 1.
    page: usize,
    /// The cards of that page, in the order of the index.
    cards: Vec<PageCard>,
    /// Bumped whenever the cards of the page are replaced, so an answer for an older page is ignored.
    epoch: u64,
    cache: ThumbCache<Arc<RenderImage>>,
    queue: DecodeQueue,
    failed: HashSet<ThumbKey>,
    wanted: HashSet<ThumbKey>,
    requested: Option<Vec<usize>>,
    bucket: Bucket,
    scroll: ScrollHandle,
    /// Bumped by every parse so an older result is ignored.
    generation: u64,
    parse_task: Option<Task<()>>,
    jump: Entity<InputState>,
    jump_total: Rc<Cell<usize>>,
    jump_synced: usize,
    _jump_subscription: Subscription,
}

impl StoreView {
    /// An empty page that reads the store cache of `layout`; the window's scale factor picks the cover bucket.
    pub fn new(link: ServiceLink, layout: CacheLayout, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let jump_total = Rc::new(Cell::new(1));
        let jump = pagination::jump_state(&jump_total, window, cx);
        let jump_subscription = cx.subscribe_in(&jump, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.jump_to_typed(window, cx);
            }
        });
        // A window that is no longer visible shows no preview.
        let weak = cx.weak_entity();
        let visibility = window.observe_window_visibility(move |visibility, _, cx| {
            if !visibility.is_visible() {
                weak.update(cx, |this, cx| this.stop_preview(cx)).ok();
            }
        });
        Self {
            link,
            layout,
            settings: StoreSettings::default(),
            phase: Phase::Idle,
            shown: false,
            index: None,
            rows: Vec::new(),
            rows_locale: String::new(),
            category: None,
            query: String::new(),
            words: Vec::new(),
            hits: None,
            search_generation: 0,
            search_task: None,
            preview: PreviewState::Idle,
            preview_timer: None,
            preview_job: None,
            preview_failed: HashSet::new(),
            installs: HashMap::new(),
            install_timers: HashMap::new(),
            connected: false,
            card_focus: Vec::new(),
            _visibility: visibility,
            sidebar_focus: cx.focus_handle(),
            sidebar_cursor: None,
            count: 0,
            page: 1,
            cards: Vec::new(),
            epoch: 0,
            cache: ThumbCache::new(CACHE_IMAGES, CACHE_BYTES),
            queue: DecodeQueue::new(DECODE_SLOTS),
            failed: HashSet::new(),
            wanted: HashSet::new(),
            requested: None,
            bucket: Bucket::for_scale(window.scale_factor()),
            scroll: ScrollHandle::new(),
            generation: 0,
            parse_task: None,
            jump,
            jump_total,
            jump_synced: 0,
            _jump_subscription: jump_subscription,
        }
    }

    /// The store page was chosen (`true`) or left (`false`, for the library or for the settings). Choosing it asks the
    /// service for the index; the service reads it again only when the cache is older than `StoreDuration`. Leaving it releases
    /// every cover from the image atlas; the parsed index stays, so coming back shows the page at once.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        if shown {
            if self.phase == Phase::Idle {
                self.phase = Phase::Loading;
            }
            self.refresh();
        } else {
            self.release_covers(cx);
        }
        cx.notify();
    }

    /// Whether the store page is the one on screen.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// The connection to the service came up or went down. A refresh that was in flight is lost with the connection, so a
    /// page that is on screen asks again when the next one is up. The app reports every link event, so only a change of
    /// the state counts: a repeated "up" must not send the refresh again while the first index loads.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected == connected {
            return;
        }
        self.connected = connected;
        // The reports of a running install were lost with the connection that was up when it started: each one ends as
        // failed, which shows for 3 s and then lets the card install again. This runs in both directions of the change, so
        // a request the writer dropped never leaves a card on the ring.
        let running: Vec<String> = self
            .installs
            .iter()
            .filter(|(_, entry)| matches!(entry.control, InstallControl::Running { .. }))
            .map(|(folder, _)| folder.clone())
            .collect();
        for folder in running {
            self.end_install(&folder, InstallControl::Failed, String::new(), cx);
        }
        if connected && self.shown {
            if matches!(self.phase, Phase::Loading) {
                self.refresh();
            }
            // The answer for a card that was asked for before the link dropped never comes.
            self.ask_waiting_cards();
        }
    }

    /// Asks the service for the index. The Portal sends nothing else to the network.
    fn refresh(&self) {
        self.link.send(PortalRequest::StoreRefresh);
    }

    /// The Reload Store button of the Broken and Unknown pages: the skeleton shows and the service is asked again.
    fn reload(&mut self, cx: &mut Context<Self>) {
        if matches!(self.phase, Phase::Broken | Phase::Unknown) {
            self.phase = Phase::Loading;
        }
        self.refresh();
        cx.notify();
    }

    /// The service answered a refresh: its stage and the file to read.
    pub fn on_index(&mut self, view: &StoreIndexView, cx: &mut Context<Self>) {
        match (view.stage, view.source) {
            (StoreStageView::Full, Some(source)) => self.parse(source, cx),
            (StoreStageView::Broken, _) => self.fail(Phase::Broken, cx),
            // A Full answer without a file names nothing to read.
            (StoreStageView::Unknown | StoreStageView::Full, _) => self.fail(Phase::Unknown, cx),
        }
    }

    /// The page cannot show an index: the index, the sidebar and the cards of the page go, and the covers leave the atlas.
    fn fail(&mut self, phase: Phase, cx: &mut Context<Self>) {
        self.generation += 1;
        self.parse_task = None;
        self.index = None;
        self.rows.clear();
        self.category = None;
        self.search_generation += 1;
        self.search_task = None;
        self.hits = None;
        self.count = 0;
        self.cards.clear();
        self.epoch += 1;
        self.release_covers(cx);
        self.phase = phase;
        cx.notify();
    }

    /// Reads the index file the service named, on the background executor.
    fn parse(&mut self, source: StoreIndexSource, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let kind = match source {
            StoreIndexSource::Store => IndexKind::Store,
            StoreIndexSource::Pattern => IndexKind::Pattern,
        };
        let path = self.layout.index_file(kind);
        let parsed = cx
            .background_executor()
            .spawn(async move { sucrose_store::read_index(&path) });
        self.parse_task = Some(cx.spawn(async move |this, cx| {
            let result = parsed.await;
            this.update(cx, |this, cx| this.on_parsed(generation, result, cx)).ok();
        }));
    }

    fn on_parsed(&mut self, generation: u64, result: Result<StoreIndex, StoreError>, cx: &mut Context<Self>) {
        if generation != self.generation {
            return;
        }
        self.parse_task = None;
        match result {
            Ok(index) => self.set_index(index, cx),
            Err(error) => {
                tracing::warn!(%error, "the store index could not be read");
                self.fail(Phase::Unknown, cx);
            }
        }
    }

    /// The parsed index replaces the one held. When the cards of the page are the same, they stay as they are and are asked for
    /// again; otherwise the page starts over.
    fn set_index(&mut self, index: StoreIndex, cx: &mut Context<Self>) {
        tracing::info!(
            categories = index.categories.len(),
            wallpapers = index
                .categories
                .iter()
                .map(|category| category.wallpapers.len())
                .sum::<usize>(),
            "store index loaded"
        );
        self.index = Some(Arc::new(index));
        self.phase = Phase::Ready;
        self.preview_failed.clear();
        self.rebuild_rows();
        self.relist(true, cx);
        cx.notify();
    }

    /// The cards of the page are the ones of the current listing. When they are the same as the ones shown, what the page
    /// already knows stays on screen until the service answers again; otherwise the page starts over.
    fn place(&mut self, cx: &mut Context<Self>) {
        let old = std::mem::take(&mut self.cards);
        let fresh = self.build_page();
        let same = old.len() == fresh.len()
            && old
                .iter()
                .zip(&fresh)
                .all(|(old, new)| old.category == new.category && old.key == new.key && old.cover == new.cover);
        if same {
            self.cards = old;
            self.ask_cards();
        } else {
            self.cards = fresh;
            self.reset_page(cx);
        }
    }

    /// The sidebar rows for the index, the adult setting and the language of the texts.
    fn rebuild_rows(&mut self) {
        self.rows_locale = applied_locale();
        self.rows = match &self.index {
            Some(index) => sidebar::items(index, self.settings.adult),
            None => Vec::new(),
        };
    }

    /// What is listed changed (the index, the category, the adult setting or the search): keeps the category on show when the
    /// sidebar still lists it (else All) and lists again. Without search words the list is the plain one and the page follows
    /// at once; with words the search runs on the background executor and its result is used only when no newer listing was
    /// asked for in the meantime. `keep` leaves the page as it is when its cards did not change.
    fn relist(&mut self, keep: bool, cx: &mut Context<Self>) {
        self.search_generation += 1;
        self.search_task = None;
        let Some(index) = self.index.clone() else {
            self.hits = None;
            self.count = 0;
            return;
        };
        self.category = browse::effective_category(&index, self.category.as_deref(), self.settings.adult);
        if self.words.is_empty() {
            self.hits = None;
            self.settle(keep, cx);
            return;
        }
        let generation = self.search_generation;
        let (words, category, adult) = (self.words.clone(), self.category.clone(), self.settings.adult);
        let searched = cx.background_executor().spawn(async move {
            browse::search(&index, &words, category.as_deref(), adult)
                .into_iter()
                .map(|(category, wallpaper)| (category.to_owned(), wallpaper.key.clone()))
                .collect::<Vec<_>>()
        });
        self.search_task = Some(cx.spawn(async move |this, cx| {
            let hits = searched.await;
            this.update(cx, |this, cx| this.on_searched(generation, keep, hits, cx))
                .ok();
        }));
    }

    /// A search finished. The result of an older listing is dropped, so the grid shows the last query typed.
    fn on_searched(&mut self, generation: u64, keep: bool, hits: Vec<(String, String)>, cx: &mut Context<Self>) {
        if generation != self.search_generation {
            return;
        }
        self.search_task = None;
        self.hits = Some(hits);
        self.settle(keep, cx);
    }

    /// Counts what the listing shows, keeps the page inside it and shows its cards.
    fn settle(&mut self, keep: bool, cx: &mut Context<Self>) {
        self.count = match (&self.index, &self.hits) {
            (None, _) => 0,
            (Some(_), Some(hits)) => hits.len(),
            (Some(index), None) => {
                browse::visible_wallpapers(index, self.category.as_deref(), self.settings.adult).len()
            }
        };
        self.page = self.page.clamp(1, self.pages().max(1));
        if keep {
            self.place(cx);
        } else {
            self.show_page(cx);
        }
        cx.notify();
    }

    /// The search text changed (the header's box, after its debounce): the store lists what matches, from page 1 of the
    /// category on show. An empty text lists the category again. The text stays in the Portal.
    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }
        self.query = query.to_owned();
        self.words = browse::search_words(query);
        self.page = 1;
        self.relist(false, cx);
        cx.notify();
    }

    /// The number of pages the category fills.
    fn pages(&self) -> usize {
        layout::page_count(self.count, self.settings.pagination)
    }

    /// The cards of the page that is shown, none of them answered yet.
    fn build_page(&self) -> Vec<PageCard> {
        let Some(index) = &self.index else {
            return Vec::new();
        };
        let range = layout::page_slice(self.count, self.page, self.settings.pagination);
        let listed: Vec<(&str, &WallpaperEntry)> = match &self.hits {
            Some(hits) => hits
                .get(range)
                .unwrap_or_default()
                .iter()
                .filter_map(|(category, key)| browse::find(index, category, key))
                .collect(),
            None => browse::visible_wallpapers(index, self.category.as_deref(), self.settings.adult)
                .into_iter()
                .skip(range.start)
                .take(range.len())
                .collect(),
        };
        listed
            .into_iter()
            .map(|(category, wallpaper)| {
                let request = browse::card_ref(category, wallpaper);
                PageCard {
                    category: category.to_owned(),
                    key: wallpaper.key.clone(),
                    cover: wallpaper.cover.clone(),
                    state: if request.is_some() {
                        CardState::Waiting
                    } else {
                        CardState::Missing
                    },
                    request,
                }
            })
            .collect()
    }

    /// Replaces the cards of the page with the ones of the current page number and category.
    fn show_page(&mut self, cx: &mut Context<Self>) {
        self.cards = self.build_page();
        self.reset_page(cx);
    }

    /// The cards of the page changed: the covers of the old ones leave the atlas, the view returns to the top and the service
    /// is asked for the new cards (and only those).
    fn reset_page(&mut self, cx: &mut Context<Self>) {
        self.epoch += 1;
        self.failed.clear();
        self.release_covers(cx);
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.ask_cards();
        if self.shown {
            self.log_page();
        }
    }

    /// Sends the cards of the page in one request.
    fn ask_cards(&self) {
        self.send_cards(|_| true);
    }

    /// Asks again for the cards of the page that have no answer yet.
    fn ask_waiting_cards(&self) {
        self.send_cards(|card| matches!(card.state, CardState::Waiting));
    }

    /// Sends the cards of the page for which `wanted` holds in one request.
    fn send_cards(&self, wanted: impl Fn(&PageCard) -> bool) {
        let cards: Vec<StoreCardRef> = self
            .cards
            .iter()
            .filter(|card| wanted(card))
            .filter_map(|card| card.request.clone())
            .collect();
        if !self.shown || cards.is_empty() {
            return;
        }
        self.link.send(PortalRequest::StoreCards { cards });
    }

    /// Drops every cover from the cache and from GPUI's image atlas, and forgets what was wanted.
    fn release_covers(&mut self, cx: &mut Context<Self>) {
        // The preview belongs to a card of the page that goes: its frames leave the atlas with the covers.
        self.stop_preview(cx);
        let images = self.cache.drain();
        atlas::release_images(cx, images);
        self.wanted.clear();
        self.requested = None;
        self.queue.set_wanted(Vec::new());
    }

    /// A category was chosen in the sidebar (`None` is All): page 1 of it.
    fn select_category(&mut self, category: Option<String>, cx: &mut Context<Self>) {
        if self.category == category {
            return;
        }
        self.category = category;
        self.page = 1;
        self.relist(false, cx);
        cx.notify();
    }

    /// The row of the sidebar that shows the category on show.
    fn selected_row(&self) -> usize {
        self.rows
            .iter()
            .position(|row| row.key.as_deref() == self.category.as_deref())
            .unwrap_or(0)
    }

    /// A key reached the sidebar: Up, Down, Home and End move the keyboard cursor, Enter selects the row it is on.
    fn on_sidebar_key(&mut self, key: sidebar::Key, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let current = self.sidebar_cursor.unwrap_or_else(|| self.selected_row());
        let next = sidebar::step(key, current, self.rows.len());
        self.sidebar_cursor = Some(next);
        if key == sidebar::Key::Enter {
            let category = self.rows[next].key.clone();
            self.select_category(category, cx);
        }
        cx.notify();
    }

    /// Shows page `page` (counted from 1; out of range values are clamped).
    fn set_page(&mut self, page: usize, cx: &mut Context<Self>) {
        let page = page.clamp(1, self.pages().max(1));
        if page == self.page {
            return;
        }
        self.page = page;
        self.show_page(cx);
        cx.notify();
    }

    /// The jump field was confirmed: go to the page it holds. An empty field does nothing.
    fn jump_to_typed(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let text = self.jump.read(cx).value();
        let Some(page) = pagination::clamp_jump(&text, self.pages()) else {
            return;
        };
        self.jump_synced = 0;
        self.set_page(page, cx);
        cx.notify();
    }

    /// The service reported the settings (Welcome) or one changed: what concerns the store page is applied.
    pub fn update_settings(&mut self, settings: &PortalSettings, cx: &mut Context<Self>) {
        let new = StoreSettings::from_portal(settings);
        if self.settings == new {
            return;
        }
        let old = std::mem::replace(&mut self.settings, new.clone());
        // Turning Store Preview off ends a playing preview at once; Hide Details is read when the card is drawn.
        if old.preview && !new.preview {
            self.stop_preview(cx);
        }
        if self.index.is_some() && (old.adult != new.adult || old.pagination != new.pagination) {
            if old.adult != new.adult {
                self.rebuild_rows();
            }
            self.page = if old.pagination == new.pagination { self.page } else { 1 };
            self.relist(false, cx);
        }
        cx.notify();
    }

    /// The service answered a card of the page: ready, its files are in the cache; otherwise the card shows its details missing.
    pub fn on_card(&mut self, card: &StoreCardRef, ready: bool, cx: &mut Context<Self>) {
        let Some(position) = self.cards.iter().position(|entry| entry.request.as_ref() == Some(card)) else {
            // A card of an earlier page.
            return;
        };
        let dir = self.layout.card_dir(&card.category, &card.key);
        let Some(dir) = dir.filter(|_| ready) else {
            self.cards[position].state = CardState::Missing;
            self.requested = None;
            cx.notify();
            return;
        };
        let (epoch, cover, fallback) = (self.epoch, self.cards[position].cover.clone(), card.key.clone());
        let card = card.clone();
        let task = cx
            .background_executor()
            .spawn(async move { read_details(&dir, &cover, &fallback) });
        cx.spawn(async move |this, cx| {
            let details = task.await;
            this.update(cx, |this, cx| this.on_details(epoch, &card, details, cx))
                .ok();
        })
        .detach();
    }

    /// The details of a card were read (or could not be).
    fn on_details(&mut self, epoch: u64, card: &StoreCardRef, details: Option<Details>, cx: &mut Context<Self>) {
        if epoch != self.epoch {
            return;
        }
        let Some(entry) = self.cards.iter_mut().find(|entry| entry.request.as_ref() == Some(card)) else {
            return;
        };
        entry.state = details.map_or(CardState::Missing, CardState::Ready);
        // The cover of this card is wanted at the next render.
        self.requested = None;
        cx.notify();
    }

    /// The key of the cover of a card with these details.
    fn thumb_key(&self, details: &Details) -> ThumbKey {
        ThumbKey {
            path: details.cover.clone(),
            modified: details.modified,
            bucket: self.bucket,
        }
    }

    /// Requests the covers of the cards in view and the rows next to them when those changed since the last request.
    fn request_visible(&mut self, columns: usize, window: &Window, cx: &mut Context<Self>) {
        let count = self.cards.len();
        let rows = count.div_ceil(columns.max(1));
        let in_view = grid::visible_rows(&self.scroll, self.settings.margin, rows, window, cx);
        let positions = layout::cards_to_request(in_view, rows, columns, count, LOOKAHEAD_ROWS);
        if self.requested.as_ref() != Some(&positions) {
            self.request_in_view(positions, cx);
        }
    }

    /// Wants the covers at page `positions`: they are kept in the cache, the ones not decoded yet are queued in that
    /// order, and whatever else exceeds the cache caps leaves the atlas.
    fn request_in_view(&mut self, positions: Vec<usize>, cx: &mut Context<Self>) {
        let keys: Vec<ThumbKey> = positions
            .iter()
            .filter_map(|&position| match &self.cards.get(position)?.state {
                CardState::Ready(details) => Some(self.thumb_key(details)),
                CardState::Waiting | CardState::Missing => None,
            })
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
        // Numbers only: no path, key or title reaches the log (T-03-63).
        tracing::debug!(
            wanted = self.wanted.len(),
            queued = queued.len(),
            "store covers requested"
        );
        self.queue.set_wanted(queued);
        self.requested = Some(positions);
        self.pump(cx);
    }

    /// Starts decodes while a slot is free: the preview of the hovered card first, then the covers.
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
                this.update(cx, |this, cx| this.on_preview_decoded(&folder, &path, result, cx))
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
            // A cover of a page that is gone is not kept: it never entered the atlas, and nothing wants it.
            Ok(image) if !self.wanted.contains(&key) => atlas::release_image(cx, image),
            Ok(image) => {
                let wanted = &self.wanted;
                let evicted = self.cache.insert_keeping(key, image, |key| wanted.contains(key));
                atlas::release_images(cx, evicted);
            }
            Err(error) => {
                tracing::warn!(%error, "a store cover could not be decoded");
                tracing::debug!(path = %key.path.display(), "store cover not decoded");
                self.failed.insert(key);
            }
        }
        self.pump(cx);
        cx.notify();
    }

    /// The pointer entered (`true`) or left (`false`) the card `category`/`key`: with Store Preview on, a card the pointer rests on
    /// for [`HOVER_DWELL`] asks the service for its preview and plays it; leaving releases it.
    fn hover_card(&mut self, category: &str, key: &str, hovered: bool, cx: &mut Context<Self>) {
        let folder = folder_of(category, key);
        if !hovered {
            let released = self.preview.leave(&folder);
            self.after_preview_change(released, cx);
            return;
        }
        // Values only in these lines: no category, key, title or path reaches the log (T-03-63).
        if !self.settings.preview {
            tracing::debug!(reason = "preview switched off", "store hover preview not started");
            return;
        }
        if !self.shown || self.phase != Phase::Ready {
            tracing::debug!(reason = "store page not ready", "store hover preview not started");
            return;
        }
        if self.preview.folder() == Some(folder.as_str()) {
            tracing::debug!(reason = "already this card", "store hover preview not started");
            return;
        }
        let known = self.cards.iter().any(|entry| {
            entry.category == category
                && entry.key == key
                && entry.request.is_some()
                && matches!(entry.state, CardState::Ready(_))
        });
        if !known {
            tracing::debug!(reason = "card not ready", "store hover preview not started");
            return;
        }
        if self.preview_failed.contains(&folder) {
            tracing::debug!(reason = "preview failed before", "store hover preview not started");
            return;
        }
        // Another card's preview is released before this one starts.
        let released = self.preview.hover(&folder);
        let timer = cx.background_executor().timer(HOVER_DWELL);
        self.preview_timer = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| this.on_dwell(&folder, cx)).ok();
        }));
        self.after_preview_change(released, cx);
    }

    /// A click on the card `category`/`key` or on its cloud button: the service is asked to install the theme. A card that is
    /// installing, or that shows how its last install ended, ignores the click, and so does a card whose details are not
    /// there.
    fn install_card(&mut self, category: &str, key: &str, cx: &mut Context<Self>) {
        // The writer drops a request while the service is not connected and no report would ever come, so the card would
        // stay on the ring: the card stays as it was.
        if !self.connected {
            tracing::debug!(reason = "link down", "store install not asked for");
            return;
        }
        let folder = folder_of(category, key);
        if self.installs.contains_key(&folder) {
            tracing::debug!(reason = "already installing", "store install not asked for");
            return;
        }
        let Some(entry) = self
            .cards
            .iter()
            .find(|entry| entry.category == category && entry.key == key)
        else {
            return;
        };
        let (CardState::Ready(details), Some(request)) = (&entry.state, &entry.request) else {
            tracing::debug!(reason = "card not ready", "store install not asked for");
            return;
        };
        if details.incompatible {
            tracing::debug!(reason = "needs a newer Sucrose", "store install not asked for");
            return;
        }
        self.installs.insert(
            folder,
            InstallEntry {
                control: InstallControl::Running { percent: 0 },
                title: details.title(&applied_locale()),
            },
        );
        self.link.send(PortalRequest::StoreInstall { card: request.clone() });
        tracing::debug!("store install asked for");
        cx.notify();
    }

    /// The service reported where an install of `card` is. A percent moves the ring; the end shows `CloudCheck` or `CloudOff`
    /// for 3 s with a toast. Returns whether the library changed (the theme was added), so the Portal scans it again.
    pub fn on_install(
        &mut self,
        card: &StoreCardRef,
        stage: &StoreInstallView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let folder = folder_of(&card.category, &card.key);
        let known_title = self
            .cards
            .iter()
            .find_map(|entry| match &entry.state {
                CardState::Ready(details) if entry.category == card.category && entry.key == card.key => {
                    Some(details.title(&applied_locale()))
                }
                _ => None,
            })
            .unwrap_or_else(|| card.key.clone());
        match stage {
            StoreInstallView::Downloading { percent } => {
                let entry = self.installs.entry(folder).or_insert_with(|| InstallEntry {
                    control: InstallControl::Running { percent: 0 },
                    title: known_title,
                });
                // A percent that comes after the end of the install is stale.
                if matches!(entry.control, InstallControl::Running { .. }) {
                    entry.control = InstallControl::Running { percent: *percent };
                    cx.notify();
                }
                false
            }
            StoreInstallView::Done { .. } | StoreInstallView::Started { .. } => {
                let title = self.end_install(&folder, InstallControl::Added, known_title, cx);
                // The wallpaper is announced only when the service applied it; its Selected pill moves when it broadcasts.
                let key = if matches!(stage, StoreInstallView::Started { .. }) {
                    "Portal.StorePage.InstalledStarted"
                } else {
                    "Portal.StorePage.Installed"
                };
                toast::show_info(tr_with(key, &[("title", &title)]), window, cx);
                tracing::debug!(
                    started = matches!(stage, StoreInstallView::Started { .. }),
                    "store install shown as added"
                );
                true
            }
            StoreInstallView::Failed(failure) => {
                let title = self.end_install(&folder, InstallControl::Failed, known_title, cx);
                toast::show_error(failure_toast(*failure, &title), window, cx);
                tracing::debug!(?failure, "store install shown as failed");
                false
            }
        }
    }

    /// Shows how an install ended for [`INSTALL_RESULT_SHOWN`] and then forgets it. Returns the title the install had.
    fn end_install(
        &mut self,
        folder: &str,
        control: InstallControl,
        fallback_title: String,
        cx: &mut Context<Self>,
    ) -> String {
        let entry = self.installs.entry(folder.to_owned()).or_insert_with(|| InstallEntry {
            control,
            title: fallback_title,
        });
        entry.control = control;
        let title = entry.title.clone();
        let timer = cx.background_executor().timer(INSTALL_RESULT_SHOWN);
        let ended = folder.to_owned();
        self.install_timers.insert(
            folder.to_owned(),
            cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |this, cx| {
                    this.installs.remove(&ended);
                    this.install_timers.remove(&ended);
                    cx.notify();
                })
                .ok();
            }),
        );
        cx.notify();
        title
    }

    /// Stops the preview wherever it stands (waiting, fetching, decoding or playing) and releases its frames from GPUI's atlas.
    /// A result that is still on its way ends as a stale one and is released too.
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

    /// The pointer rested on the card of `folder` for the whole dwell: the service is asked for its preview file.
    fn on_dwell(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.preview.dwell_elapsed(folder) {
            tracing::debug!(
                reason = "pointer left during the dwell",
                "store hover preview not started"
            );
            return;
        }
        let card = self
            .cards
            .iter()
            .find(|entry| folder_of(&entry.category, &entry.key) == folder)
            .and_then(|entry| entry.request.clone());
        match card {
            Some(card) => self.link.send(PortalRequest::StorePreview { card }),
            // The card went away during the dwell.
            None => {
                tracing::debug!(reason = "card left during the dwell", "store hover preview not started");
                let released = self.preview.leave(folder);
                self.after_preview_change(released, cx);
            }
        }
    }

    /// The service answered a preview request: with `ready` the file is in the cache and is decoded, otherwise the card keeps its
    /// cover. An answer for a card the pointer has left is ignored.
    pub fn on_preview(&mut self, card: &StoreCardRef, ready: bool, cx: &mut Context<Self>) {
        let folder = folder_of(&card.category, &card.key);
        if !matches!(&self.preview, PreviewState::Decoding { folder: waiting } if *waiting == folder) {
            tracing::debug!("a store preview answer for a card the pointer left");
            return;
        }
        let path = self
            .index
            .as_ref()
            .and_then(|index| index.find(&card.category, &card.key))
            .and_then(|wallpaper| self.layout.preview_file(&card.category, &card.key, &wallpaper.live))
            .filter(|_| ready);
        match path {
            Some(path) => {
                self.preview_job = Some(PreviewJob { folder, path });
                self.pump(cx);
            }
            None => {
                tracing::debug!(reason = "service has no preview", "store hover preview not started");
                self.preview_failed.insert(folder.clone());
                let released = match self.preview.finished(&folder, None) {
                    Finish::Stale(image) => image,
                    Finish::Playing | Finish::Failed => None,
                };
                self.after_preview_change(released, cx);
            }
        }
    }

    /// The preview decode of `folder` ended. A result the pointer has moved away from is released at once.
    fn on_preview_decoded(
        &mut self,
        folder: &str,
        path: &Path,
        result: anyhow::Result<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        self.queue.unreserve();
        let image = match result {
            Ok(image) => Some(image),
            Err(error) => {
                // The card keeps its cover and shows no message; the path stays out of info.
                tracing::warn!(%error, "a store preview could not be decoded");
                tracing::debug!(path = %path.display(), "store preview not decoded");
                self.preview_failed.insert(folder.to_owned());
                None
            }
        };
        let frames = image.as_ref().map(|image| image.frame_count());
        let stale = match self.preview.finished(folder, image) {
            Finish::Stale(image) => {
                tracing::debug!("store preview decoded for a card the pointer left");
                image
            }
            Finish::Playing => {
                tracing::debug!(
                    frames = frames.unwrap_or_default(),
                    reduce_motion = cx.reduce_motion(),
                    "store preview playing"
                );
                None
            }
            Finish::Failed => None,
        };
        self.after_preview_change(stale, cx);
        self.pump(cx);
    }

    /// The page shown and what the Portal holds for it, at debug level: the lines `cargo xtask measure --portal-log` splits a
    /// store browsing series into rounds by (the library logs the same fields).
    fn log_page(&self) {
        // The memory reading costs a heap walk and a DXGI query, so only a run that logs it pays (UI-07 diagnosis).
        let memory = if tracing::enabled!(tracing::Level::DEBUG) {
            sucrose_platform::memory_detail()
        } else {
            sucrose_platform::MemoryDetail::default()
        };
        let mib = |bytes: Option<u64>| bytes.map(|bytes| bytes / (1024 * 1024));
        tracing::debug!(
            page = self.page,
            pages = self.pages(),
            thumbs = self.cache.len(),
            thumb_bytes = self.cache.total_bytes(),
            preview_playing = matches!(self.preview, PreviewState::Playing { .. }),
            heap_allocated_mb = mib(memory.heap_allocated),
            heap_committed_mb = mib(memory.heap_committed),
            gpu_local_mb = mib(memory.gpu_local),
            gpu_non_local_mb = mib(memory.gpu_non_local),
            "page shown"
        );
    }

    /// What the menu item Report Theme of `entry` does: the report dialog opens with the theme's title and the cover the page shows. A
    /// card whose details are not loaded has no title to show and does nothing (its menu item is disabled too).
    fn report_handler(&self, entry: &PageCard, language: &str) -> ReportHandler {
        let (CardState::Ready(details), Some(request)) = (&entry.state, &entry.request) else {
            return Rc::new(|_, _| {});
        };
        let key = self.thumb_key(details);
        let thumbnail = self.cache.peek(&key);
        let title = SharedString::from(details.title(language));
        let request = request.clone();
        let link = self.link.clone();
        Rc::new(move |window, cx| {
            open_report(
                request.clone(),
                title.clone(),
                thumbnail.clone(),
                link.clone(),
                window,
                cx,
            );
        })
    }

    /// The cards of the page, ready to draw. `this` is the page the pointer events go back to.
    fn card_data(&self, this: &WeakEntity<Self>) -> Vec<StoreCardData> {
        // The theme texts follow the language of the Portal at every frame, as the texts of the Portal itself do.
        let language = applied_locale();
        self.cards
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let (category, key) = (entry.category.clone(), entry.key.clone());
                let view = this.clone();
                let on_hover: HoverHandler = {
                    let (category, key) = (category.clone(), key.clone());
                    Rc::new(move |hovered, _, cx| {
                        view.update(cx, |view, cx| view.hover_card(&category, &key, hovered, cx))
                            .ok();
                    })
                };
                let view = this.clone();
                let on_install: InstallHandler = Rc::new(move |_, cx| {
                    view.update(cx, |view, cx| view.install_card(&category, &key, cx)).ok();
                });
                let folder = folder_of(&entry.category, &entry.key);
                let on_report = self.report_handler(entry, &language);
                let preview = self.preview.image_of(&folder).cloned();
                let install = self
                    .installs
                    .get(&folder)
                    .map_or(InstallControl::Idle, |install| install.control);
                let focus = self.card_focus[index].clone();
                (index, entry, on_hover, preview, install, on_install, on_report, focus)
            })
            .map(
                |(index, entry, on_hover, preview, install, on_install, on_report, focus)| match &entry.state {
                    CardState::Waiting => StoreCardData {
                        index,
                        body: Body::Waiting,
                        thumb: Thumb::Loading,
                        preview,
                        preview_hide: self.settings.preview_hide,
                        on_hover,
                        install,
                        on_install,
                        on_report,
                        incompatible: false,
                        focus,
                    },
                    CardState::Missing => StoreCardData {
                        index,
                        body: Body::DetailsMissing,
                        thumb: Thumb::Idle,
                        preview,
                        preview_hide: self.settings.preview_hide,
                        on_hover,
                        install,
                        on_install,
                        on_report,
                        incompatible: false,
                        focus,
                    },
                    CardState::Ready(details) => {
                        let key = self.thumb_key(details);
                        StoreCardData {
                            index,
                            preview,
                            preview_hide: self.settings.preview_hide,
                            on_hover,
                            install,
                            on_install,
                            on_report,
                            incompatible: details.incompatible,
                            focus,
                            body: Body::Ready(Text {
                                title: SharedString::from(details.title(&language)),
                                description: details.description(&language).map(SharedString::from),
                            }),
                            thumb: thumb_for(
                                self.cache.peek(&key),
                                self.failed.contains(&key),
                                self.wanted.contains(&key),
                            ),
                        }
                    }
                },
            )
            .collect()
    }

    /// The search text the page lists by, for the view tests.
    #[cfg(test)]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The images the cache holds, for the view tests.
    #[cfg(test)]
    fn cached_covers(&self) -> Vec<Arc<RenderImage>> {
        self.cache.values()
    }

    /// The Broken and Unknown pages: an icon, the legacy title and text, and Reload Store.
    fn failure(&self, phase: Phase, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let reload = Button::new("store-reload")
            .label(tr("Portal.StorePage.Reload"))
            .on_click(move |_, _, cx| {
                this.update(cx, |view, cx| view.reload(cx)).ok();
            })
            .into_any_element();
        // The wrappers give the view tests the page and the button.
        let reload = div().debug_selector(|| "store-reload".to_string()).child(reload);
        if phase == Phase::Broken {
            div()
                .size_full()
                .debug_selector(|| "store-broken".to_string())
                .child(grid::state(
                    IconName::WifiOff,
                    tr("Portal.BrokenStorePage.TitleText"),
                    tr("Portal.BrokenStorePage.DescriptionText"),
                    Some(reload.into_any_element()),
                ))
                .into_any_element()
        } else {
            div()
                .size_full()
                .debug_selector(|| "store-unknown".to_string())
                .child(grid::state(
                    IconName::CircleAlert,
                    tr("Portal.UnknownStorePage.TitleText"),
                    tr("Portal.UnknownStorePage.DescriptionText"),
                    Some(reload.into_any_element()),
                ))
                .into_any_element()
        }
    }

    /// The first load: a skeleton sidebar and a skeleton grid of `columns x 3` cards, no text.
    fn loading(&self, content_width: f32, side: f32, cx: &App) -> AnyElement {
        theme::row()
            .size_full()
            .debug_selector(|| "store-loading".to_string())
            .child(sidebar::skeleton(side, cx))
            .child(div().flex_1().min_w_0().h_full().child(grid::skeleton(
                content_width,
                self.settings.margin,
                self.settings.adaptive_layout,
                &self.scroll,
            )))
            .into_any_element()
    }
}

/// The scroll area with the cards of a page in rows of `plan.columns`.
fn page_grid(
    cards: Vec<StoreCardData>,
    content_width: f32,
    gap: f32,
    max_per_row: usize,
    scroll: &ScrollHandle,
    cx: &App,
) -> AnyElement {
    let plan = grid::plan(content_width, gap, max_per_row);
    let mut block = v_flex().gap(px(gap)).w(px(plan.block_width));
    let mut cards = cards.into_iter();
    loop {
        let row: Vec<StoreCardData> = cards.by_ref().take(plan.columns).collect();
        if row.is_empty() {
            break;
        }
        block = block.child(
            theme::row().gap(px(gap)).children(
                row.into_iter()
                    .map(|data| card::render_store_card(data, px(plan.card_width), cx)),
            ),
        );
    }
    grid::scroll_area(scroll, block)
}

impl Render for StoreView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bucket = Bucket::for_scale(window.scale_factor());
        if bucket != self.bucket {
            self.bucket = bucket;
            self.release_covers(cx);
        }
        if self.rows_locale != applied_locale() {
            self.rebuild_rows();
        }
        // A page that is not on screen draws nothing and requests nothing.
        if !self.shown {
            return div().size_full();
        }
        let window_width = f32::from(window.viewport_size().width);
        let side = sidebar::width_for(window_width);
        let content_width = (window_width - side - 2.0 * grid::CONTENT_PADDING).max(0.0);
        let body = match self.phase {
            Phase::Idle => div().size_full().into_any_element(),
            Phase::Loading => self.loading(content_width, side, cx),
            Phase::Broken => self.failure(Phase::Broken, cx),
            Phase::Unknown => self.failure(Phase::Unknown, cx),
            Phase::Ready => self.ready(window, window_width, side, content_width, cx),
        };
        div().size_full().child(body)
    }
}

impl StoreView {
    /// The page of a parsed index: the Unknown page for an index without wallpapers, the search-empty page when Unsafe Content hides
    /// them all, else the sidebar with the grid and the pagination bar.
    fn ready(
        &mut self,
        window: &mut Window,
        window_width: f32,
        side: f32,
        content_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = match &self.index {
            Some(index) => browse::index_state(index, self.settings.adult),
            None => browse::IndexState::Empty,
        };
        match state {
            browse::IndexState::Empty => return self.failure(Phase::Unknown, cx),
            browse::IndexState::AllHidden => {
                return div()
                    .size_full()
                    .debug_selector(|| "store-search-empty".to_string())
                    .child(grid::state(
                        IconName::SearchX,
                        tr("Portal.SearchStorePage.TitleText"),
                        tr("Portal.SearchStorePage.DescriptionText"),
                        None,
                    ))
                    .into_any_element();
            }
            browse::IndexState::Grid => {}
        }
        let settings = self.settings.clone();
        // A search that lists nothing shows the legacy SearchStorePage state in place of the grid; while its result is
        // still being computed the grid of the previous listing stays.
        let no_results = self.count == 0 && self.search_task.is_none();
        let cards = if no_results {
            div()
                .size_full()
                .debug_selector(|| "store-search-empty".to_string())
                .child(grid::state(
                    IconName::SearchX,
                    tr("Portal.SearchStorePage.TitleText"),
                    tr("Portal.SearchStorePage.DescriptionText"),
                    None,
                ))
                .into_any_element()
        } else {
            let columns = layout::columns(content_width, settings.margin, settings.adaptive_layout);
            self.request_visible(columns, window, cx);
            while self.card_focus.len() < self.cards.len() {
                self.card_focus.push(cx.focus_handle().tab_stop(true));
            }
            page_grid(
                self.card_data(&cx.entity().downgrade()),
                content_width,
                settings.margin,
                settings.adaptive_layout,
                &self.scroll,
                cx,
            )
        };
        let this = cx.entity().downgrade();
        let on_select: sidebar::SelectHandler = Rc::new(move |category, _, cx| {
            this.update(cx, |view, cx| view.select_category(category, cx)).ok();
        });
        let on_key: sidebar::KeyHandler = {
            let this = cx.entity().downgrade();
            Rc::new(move |key, _, cx| {
                this.update(cx, |view, cx| view.on_sidebar_key(key, cx)).ok();
            })
        };
        // The keyboard cursor shows only while the sidebar has the focus, starting on the row of the category on show.
        let focused = self.sidebar_focus.is_focused(window);
        if !focused {
            self.sidebar_cursor = None;
        }
        let cursor = focused.then(|| self.sidebar_cursor.unwrap_or_else(|| self.selected_row()));
        let sidebar = sidebar::render(
            &self.rows,
            self.category.as_deref(),
            sidebar::collapsed(window_width),
            side,
            &on_select,
            sidebar::Keyboard {
                focus: &self.sidebar_focus,
                cursor,
                on_key: &on_key,
            },
            cx,
        );
        let pages = self.pages();
        self.jump_total.set(pages.max(1));
        let bar = (pages > 1).then(|| {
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
        theme::row()
            .size_full()
            .child(sidebar)
            .child(
                v_flex()
                    .debug_selector(|| "store-content".to_string())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(div().flex_1().min_h_0().w_full().child(cards))
                    .when_some(bar, |column, bar| column.child(bar)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        fs,
        path::{Path, PathBuf},
        rc::Rc,
        sync::Arc,
    };

    use crossbeam_channel::Receiver;
    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Bounds, Entity, Modifiers, MouseButton, Pixels, RenderImage, TestAppContext,
        VisualTestContext, px, size,
    };
    use sucrose_core::language::{Language, Source};
    use sucrose_ipc::portal::{
        PortalRequest, PortalSettings, SettingChange, StoreCardRef, StoreIndexSource, StoreIndexView,
        StoreInstallFailure, StoreInstallView, StoreStageView,
    };
    use sucrose_store::{CacheLayout, IndexKind};

    use super::{CardState, HOVER_DWELL, InstallControl, Phase, StoreView, read_details};
    use crate::{i18n, ipc::ServiceLink, library::thumbs::CACHE_IMAGES, settings::personal::PersonalPage, theme};

    /// A scratch folder of this test process that starts empty and is removed on drop: two runs at the same time never touch
    /// each other's files, and none leaves a folder behind.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-store-view-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The 05-22 fixture of the store crate: Abstract, Ambience and Animals with three wallpapers each, and Tavern with
    /// three adult ones.
    fn fixture() -> Vec<u8> {
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/sucrose-store/tests/fixtures/Pattern.json"))
            .expect("the fixture of the store crate")
    }

    /// An index file with \`categories\` (key and wallpapers as key and adult flag), as the service would have written it.
    fn index_json(categories: &[(&str, &[(&str, bool)])]) -> Vec<u8> {
        let mut text = String::from("{\"Categories\":{");
        for (position, (category, wallpapers)) in categories.iter().enumerate() {
            if position > 0 {
                text.push(',');
            }
            text.push_str(&format!("\"{category}\":{{\"Wallpapers\":{{"));
            for (place, (key, adult)) in wallpapers.iter().enumerate() {
                if place > 0 {
                    text.push(',');
                }
                text.push_str(&format!(
                    "\"{key}\":{{\"Size\":1,\"Adult\":{adult},\"Live\":\"preview.gif\",\"Cover\":\"thumbnail.jpg\",\"Source\":\"src/{category}\"}}"
                ));
            }
            text.push_str("}}");
        }
        text.push_str("}}");
        text.into_bytes()
    }

    fn write_index(layout: &CacheLayout, bytes: &[u8]) {
        fs::create_dir_all(layout.store_dir()).expect("the store folder");
        fs::write(layout.index_file(IndexKind::Pattern), bytes).expect("the index file");
    }

    /// The cache folder of a card as the service leaves it: its \`SucroseInfo.json\` and a cover (a PNG under the name the index
    /// gives).
    fn write_card(layout: &CacheLayout, category: &str, key: &str, title: &str) {
        write_card_for(layout, category, key, title, "26.10.19.0");
    }

    /// A card whose theme needs the app version `app_version`.
    fn write_card_for(layout: &CacheLayout, category: &str, key: &str, title: &str, app_version: &str) {
        let dir = layout.card_dir(category, key).expect("a plain card folder");
        fs::create_dir_all(&dir).expect("the card folder");
        fs::write(
            dir.join("SucroseInfo.json"),
            format!(
                "{{\"AppVersion\":\"{app_version}\",\"Version\":\"1.0.0.0\",\"Title\":\"{title}\",\"Thumbnail\":\"thumbnail.jpg\",\"Preview\":\"preview.gif\",\"Description\":\"About {title}\",\"Author\":\"A\",\"Contact\":\"\",\"Type\":3,\"Source\":\"video.mp4\"}}"
            ),
        )
        .expect("the info file");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([40, 90, 160, 255]))
            .save_with_format(dir.join("thumbnail.jpg"), image::ImageFormat::Png)
            .expect("the cover");
    }

    type Requests = Receiver<PortalRequest>;

    /// A window of \`width\` px holding a store view over \`layout\`, in English, with the requests the view sends.
    fn store_window(
        cx: &mut TestAppContext,
        layout: CacheLayout,
        width: f32,
    ) -> (Entity<StoreView>, &mut VisualTestContext, Requests) {
        cx.update(gpui_kit::init);
        cx.update(super::init);
        cx.update(theme::install);
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        let (link, requests) = ServiceLink::recording();
        let slot: Rc<RefCell<Option<Entity<StoreView>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let view = cx.new(|cx| StoreView::new(link, layout, window, cx));
            *handed.borrow_mut() = Some(view.clone());
            Root::new(view, window, cx)
        });
        let view = slot.borrow().clone().expect("the view was built with the window");
        window.simulate_resize(size(px(width), px(700.)));
        draw(window);
        (view, window, requests)
    }

    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    fn requests_so_far(requests: &Requests) -> Vec<PortalRequest> {
        requests.try_iter().collect()
    }

    /// The cards of the last StoreCards request among \`requests\`, as (category, key).
    fn last_cards(requests: &[PortalRequest]) -> Vec<(String, String)> {
        requests
            .iter()
            .rev()
            .find_map(|request| match request {
                PortalRequest::StoreCards { cards } => Some(
                    cards
                        .iter()
                        .map(|card| (card.category.clone(), card.key.clone()))
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .expect("a StoreCards request")
    }

    fn full(source: StoreIndexSource) -> StoreIndexView {
        StoreIndexView {
            stage: StoreStageView::Full,
            source: Some(source),
        }
    }

    fn settings(adult: bool, pagination: u8) -> PortalSettings {
        PortalSettings {
            store_adult: adult,
            store_pagination: pagination,
            ..PortalSettings::default()
        }
    }

    /// Opens the page, answers its refresh with the Pattern file and lets the parse finish.
    fn open_with_index(view: &Entity<StoreView>, window: &mut VisualTestContext) {
        view.update(window, |view, cx| view.set_shown(true, cx));
        view.update(window, |view, cx| view.on_index(&full(StoreIndexSource::Pattern), cx));
        draw(window);
    }

    fn has(window: &mut VisualTestContext, name: &'static str) -> bool {
        window.debug_bounds(name).is_some()
    }

    fn bounds(window: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
        window
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("the window has {name}"))
    }

    fn names(view: &Entity<StoreView>, window: &mut VisualTestContext) -> Vec<String> {
        view.read_with(window, |view, _| {
            view.rows.iter().map(|row| row.plain.clone()).collect()
        })
    }

    #[gpui_kit::test]
    fn store_page_lists_all_first_then_categories_by_name(cx: &mut TestAppContext) {
        let scratch = Scratch::new("names");
        let layout = CacheLayout::new(&scratch.0);
        write_index(
            &layout,
            &index_json(&[
                ("Sky", &[("a", false)]),
                ("Anime", &[("b", false)]),
                ("Abstract", &[("c", false)]),
                ("Line Art", &[("d", false)]),
            ]),
        );
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        open_with_index(&view, window);

        assert_eq!(names(&view, window), ["All", "Abstract", "Anime", "Line Art", "Sky"]);
        assert!(has(window, "store-sidebar"), "the sidebar is on screen");
        assert!(has(window, "store-category-selected"), "All is the selected row");
    }

    #[gpui_kit::test]
    fn store_cards_request_only_the_page_shown(cx: &mut TestAppContext) {
        let scratch = Scratch::new("request");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);

        let sent = requests_so_far(&requests);
        assert!(
            matches!(sent.first(), Some(PortalRequest::StoreRefresh)),
            "choosing the store asks for the index first"
        );
        assert_eq!(
            sent.iter()
                .filter(|request| matches!(request, PortalRequest::StoreCards { .. }))
                .count(),
            1,
            "one request for the page"
        );
        assert_eq!(
            last_cards(&sent),
            [
                ("Abstract".to_owned(), "Firewatch Tower-1".to_owned()),
                ("Abstract".to_owned(), "Tetra Time-1".to_owned())
            ],
            "the two cards of page 1 and no others"
        );

        view.update(window, |view, cx| view.set_page(2, cx));
        draw(window);
        assert_eq!(
            last_cards(&requests_so_far(&requests)),
            [
                ("Abstract".to_owned(), "Flames-1".to_owned()),
                ("Ambience".to_owned(), "Wind Chimes-1".to_owned())
            ],
            "page 2 runs across the categories in index order"
        );

        view.update(window, |view, cx| view.select_category(Some("Animals".to_owned()), cx));
        draw(window);
        assert_eq!(
            last_cards(&requests_so_far(&requests)),
            [
                ("Animals".to_owned(), "Cosmic Orcas-1".to_owned()),
                ("Animals".to_owned(), "Jellyfish Abyss-1".to_owned())
            ],
            "a category starts at its first page"
        );
        assert_eq!(view.read_with(window, |view, _| view.page), 1);
    }

    #[gpui_kit::test]
    fn store_adult_off_hides_adult_cards_and_categories_made_only_of_them(cx: &mut TestAppContext) {
        let scratch = Scratch::new("adult");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(false, 100), cx));
        open_with_index(&view, window);

        assert_eq!(
            names(&view, window),
            ["All", "Abstract", "Ambience", "Animals"],
            "Tavern is only adult wallpapers"
        );
        let cards = last_cards(&requests_so_far(&requests));
        assert_eq!(cards.len(), 9);
        assert!(cards.iter().all(|(category, _)| category != "Tavern"));

        view.update(window, |view, cx| view.update_settings(&settings(true, 100), cx));
        draw(window);
        assert_eq!(names(&view, window).len(), 5, "Tavern is listed again");
        assert_eq!(last_cards(&requests_so_far(&requests)).len(), 12);
    }

    /// Unsafe Content on the Personal page: the switch sends the change and keeps showing the broadcast value; when the service
    /// broadcast the change, the page shows it and the store page hides the adult cards and their categories without a reload.
    #[gpui_kit::test]
    fn personal_unsafe_content_refilters_the_store(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        // The Personal page, as the service's broadcast reaches it.
        let broadcast = {
            let (link, queue) = ServiceLink::recording();
            let (page, window) = cx.add_window_view(move |window, cx| PersonalPage::new(link, window, cx));
            page.update_in(window, |page, window, cx| {
                page.set_connected(true, cx);
                page.load(&PortalSettings::default(), window, cx);
            });
            draw(window);
            let at = bounds(window, "store-adult").center();
            window.simulate_click(at, Modifiers::none());
            window.run_until_parked();
            assert_eq!(
                requests_so_far(&queue),
                [PortalRequest::Change(SettingChange::StoreAdult(false))],
                "the switch sends the opposite of what it shows"
            );
            let shown = page
                .read_with(window, |page, _| page.shown_settings())
                .expect("settings");
            assert!(
                shown.store_adult,
                "until the service answers the switch keeps the broadcast value"
            );

            // The service stores the change and tells the Portal.
            let mut settings = PortalSettings::default();
            settings.apply(&SettingChange::StoreAdult(false));
            page.update_in(window, |page, window, cx| {
                page.on_setting(&settings, &SettingChange::StoreAdult(false), window, cx);
            });
            assert!(
                !page
                    .read_with(window, |page, _| page.shown_settings())
                    .expect("settings")
                    .store_adult
            );
            settings
        };

        let scratch = Scratch::new("personal-adult");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 100), cx));
        open_with_index(&view, window);
        assert_eq!(
            names(&view, window).len(),
            5,
            "Tavern is listed while Unsafe Content is on"
        );
        assert_eq!(last_cards(&requests_so_far(&requests)).len(), 12);

        view.update(window, |view, cx| view.update_settings(&broadcast, cx));
        draw(window);

        assert_eq!(names(&view, window), ["All", "Abstract", "Ambience", "Animals"]);
        let cards = last_cards(&requests_so_far(&requests));
        assert_eq!(cards.len(), 9);
        assert!(cards.iter().all(|(category, _)| category != "Tavern"));
    }

    /// Store Pagination: a new page size re-pages the open listing from page 1 and asks for the cards of that page only.
    #[gpui_kit::test]
    fn store_pagination_change_repages(cx: &mut TestAppContext) {
        let scratch = Scratch::new("repage");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);
        view.update(window, |view, cx| view.set_page(3, cx));
        draw(window);
        assert_eq!(view.read_with(window, |view, _| (view.page, view.pages())), (3, 6));
        let _ = requests_so_far(&requests);

        // Five cards a page leave three pages: page 3 still exists, the view starts again from page 1 all the same.
        view.update(window, |view, cx| view.update_settings(&settings(true, 5), cx));
        draw(window);
        assert_eq!(view.read_with(window, |view, _| (view.page, view.pages())), (1, 3));
        assert_eq!(last_cards(&requests_so_far(&requests)).len(), 5);

        // A page size that holds everything leaves one page, so a later page no longer exists.
        view.update(window, |view, cx| view.set_page(3, cx));
        view.update(window, |view, cx| view.update_settings(&settings(true, 100), cx));
        draw(window);
        assert_eq!(view.read_with(window, |view, _| (view.page, view.pages())), (1, 1));
        assert_eq!(last_cards(&requests_so_far(&requests)).len(), 12);

        // The same size again changes nothing.
        let _ = requests_so_far(&requests);
        view.update(window, |view, cx| view.update_settings(&settings(true, 100), cx));
        draw(window);
        assert!(requests_so_far(&requests).is_empty());
    }

    #[gpui_kit::test]
    fn store_a_selected_category_the_adult_setting_hides_returns_to_all(cx: &mut TestAppContext) {
        let scratch = Scratch::new("fallback");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 100), cx));
        open_with_index(&view, window);
        view.update(window, |view, cx| view.select_category(Some("Tavern".to_owned()), cx));
        assert_eq!(
            view.read_with(window, |view, _| view.category.clone()).as_deref(),
            Some("Tavern")
        );

        view.update(window, |view, cx| view.update_settings(&settings(false, 100), cx));

        assert_eq!(view.read_with(window, |view, _| view.category.clone()), None);
    }

    #[gpui_kit::test]
    fn store_page_shows_broken_and_unknown_with_reload_store(cx: &mut TestAppContext) {
        let scratch = Scratch::new("states");
        let (view, window, requests) = store_window(cx, CacheLayout::new(&scratch.0), 1200.);
        view.update(window, |view, cx| view.set_shown(true, cx));
        draw(window);
        assert!(has(window, "store-loading"), "the first load shows the skeleton");
        let _ = requests_so_far(&requests);

        view.update(window, |view, cx| {
            view.on_index(
                &StoreIndexView {
                    stage: StoreStageView::Broken,
                    source: None,
                },
                cx,
            );
        });
        draw(window);
        assert!(has(window, "store-broken") && !has(window, "store-unknown"));
        let button = bounds(window, "store-reload");

        window.simulate_click(button.center(), Modifiers::none());
        draw(window);
        assert!(
            matches!(requests_so_far(&requests).as_slice(), [PortalRequest::StoreRefresh]),
            "Reload Store asks for the index again"
        );
        assert!(has(window, "store-loading"), "and the skeleton shows while it waits");

        view.update(window, |view, cx| {
            view.on_index(
                &StoreIndexView {
                    stage: StoreStageView::Unknown,
                    source: None,
                },
                cx,
            );
        });
        draw(window);
        assert!(has(window, "store-unknown") && !has(window, "store-broken"));
        let button = bounds(window, "store-reload");
        window.simulate_click(button.center(), Modifiers::none());
        draw(window);
        assert!(matches!(
            requests_so_far(&requests).as_slice(),
            [PortalRequest::StoreRefresh]
        ));
    }

    /// Every link event reaches the page as "connected": only the change of the state asks for the index again, so a first load
    /// that takes long does not turn into one request per event.
    #[gpui_kit::test]
    fn store_a_repeated_connected_report_asks_for_the_index_once(cx: &mut TestAppContext) {
        let scratch = Scratch::new("connected-once");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.set_shown(true, cx));
        let refreshes = |requests: &Requests| {
            requests_so_far(requests)
                .iter()
                .filter(|request| matches!(request, PortalRequest::StoreRefresh))
                .count()
        };
        assert_eq!(refreshes(&requests), 1, "choosing the page asks once");

        view.update(window, |view, cx| view.set_connected(true, cx));
        assert_eq!(refreshes(&requests), 1, "the link coming up asks again, once");
        for _ in 0..5 {
            view.update(window, |view, cx| view.set_connected(true, cx));
        }
        assert_eq!(refreshes(&requests), 0, "events of a link that is up ask for nothing");

        // The link drops and returns while the first index has not arrived: one more ask.
        view.update(window, |view, cx| view.set_connected(false, cx));
        view.update(window, |view, cx| view.set_connected(true, cx));
        assert_eq!(refreshes(&requests), 1);
    }

    /// The service goes away while a theme installs: its reports never come, so the ring ends as a failure for 3 s and the card
    /// installs again afterwards. The cards that waited for their answer are asked for again when the link returns.
    #[gpui_kit::test]
    fn store_an_install_in_flight_ends_as_failed_when_the_link_drops(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-link-drop");
        view.update(window, |view, cx| view.set_connected(true, cx));
        let _ = requests_so_far(&requests);
        click_on(window, "store-card-0");
        assert!(has(window, "store-install-ring-0"));
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);

        view.update(window, |view, cx| view.set_connected(false, cx));
        draw(window);
        assert!(!has(window, "store-install-ring-0"), "the ring stops");
        assert!(has(window, "store-install-failed-0"), "the card shows the failure");
        // The failure is shown for 3 s, like any other, and the card is free again.
        pass(window, std::time::Duration::from_millis(3100));
        view.read_with(window, |view, _| {
            assert!(view.installs.is_empty() && view.install_timers.is_empty());
        });
        assert!(has(window, "store-install-idle-0"));
        view.update(window, |view, cx| view.set_connected(true, cx));
        click_on(window, "store-card-0");
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);
    }

    /// A click while the link is down must not start an install: the request would be dropped and no report would come. The
    /// card stays as it was. An install that is somehow Running when the link comes up ends too.
    #[gpui_kit::test]
    fn store_an_install_is_refused_while_the_link_is_down_and_a_stale_one_ends_on_the_way_up(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-link-down");
        view.update(window, |view, cx| view.set_connected(false, cx));
        draw(window);
        let _ = requests_so_far(&requests);

        click_on(window, "store-card-0");
        assert!(!has(window, "store-install-ring-0"), "no ring while the link is down");
        assert!(has(window, "store-install-idle-0"), "the card stays as it was");
        assert!(asked_installs(&requests_so_far(&requests)).is_empty());
        view.read_with(window, |view, _| assert!(view.installs.is_empty()));

        // An install that runs when the link comes up belongs to the old connection.
        view.update(window, |view, cx| {
            view.installs.insert(
                super::folder_of("Abstract", "Firewatch Tower-1"),
                super::InstallEntry {
                    control: InstallControl::Running { percent: 40 },
                    title: String::new(),
                },
            );
            view.set_connected(true, cx)
        });
        draw(window);
        assert!(!has(window, "store-install-ring-0"), "the ring stops");
        assert!(has(window, "store-install-failed-0"), "the card shows the failure");
        pass(window, std::time::Duration::from_millis(3100));
        assert!(has(window, "store-install-idle-0"));

        // The card installs again once the link is up.
        click_on(window, "store-card-0");
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);
    }

    #[gpui_kit::test]
    fn store_cards_without_an_answer_are_asked_for_again_when_the_link_returns(cx: &mut TestAppContext) {
        let scratch = Scratch::new("cards-link-drop");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        write_card(&layout, "Abstract", "Firewatch Tower-1", "Tower");
        write_card(&layout, "Abstract", "Tetra Time-1", "Tetra");
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);
        // One of the two asked cards was answered before the service went away.
        view.update(window, |view, cx| {
            view.on_card(&card_ref("Abstract", "Firewatch Tower-1"), true, cx)
        });
        draw(window);
        let _ = requests_so_far(&requests);

        view.update(window, |view, cx| view.set_connected(true, cx));
        view.update(window, |view, cx| view.set_connected(false, cx));
        let _ = requests_so_far(&requests);
        view.update(window, |view, cx| view.set_connected(true, cx));

        let sent = requests_so_far(&requests);
        assert!(
            !sent
                .iter()
                .any(|request| matches!(request, PortalRequest::StoreRefresh)),
            "a page that holds its index does not ask for it again"
        );
        assert_eq!(
            last_cards(&sent),
            [("Abstract".to_owned(), "Tetra Time-1".to_owned())],
            "only the card without an answer is asked for"
        );
    }

    #[gpui_kit::test]
    fn store_empty_index_is_unknown_and_all_adult_hidden_is_search_empty(cx: &mut TestAppContext) {
        let scratch = Scratch::new("empty");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, b"{\"Categories\":{}}");
        let (view, window, _requests) = store_window(cx, layout.clone(), 1200.);
        open_with_index(&view, window);
        assert!(
            has(window, "store-unknown"),
            "an index with no category is the Unknown page"
        );

        write_index(&layout, &index_json(&[("Night", &[("x", true), ("y", true)])]));
        view.update(window, |view, cx| view.update_settings(&settings(false, 30), cx));
        view.update(window, |view, cx| view.on_index(&full(StoreIndexSource::Pattern), cx));
        draw(window);
        assert!(
            has(window, "store-search-empty") && !has(window, "store-unknown"),
            "wallpapers that Unsafe Content hides all show the search-empty page"
        );

        view.update(window, |view, cx| view.update_settings(&settings(true, 30), cx));
        draw(window);
        assert!(
            has(window, "store-sidebar"),
            "with Unsafe Content on the cards are back"
        );
    }

    #[gpui_kit::test]
    fn store_search_resets_to_page_one_and_keeps_the_category(cx: &mut TestAppContext) {
        let scratch = Scratch::new("search-page");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);
        view.update(window, |view, cx| view.select_category(Some("Abstract".to_owned()), cx));
        view.update(window, |view, cx| view.set_page(2, cx));
        draw(window);
        assert_eq!(view.read_with(window, |view, _| view.page), 2);

        view.update(window, |view, cx| view.set_query("live", cx));
        draw(window);

        assert_eq!(
            view.read_with(window, |view, _| view.page),
            1,
            "a new query starts at page 1"
        );
        assert_eq!(
            view.read_with(window, |view, _| view.category.clone()).as_deref(),
            Some("Abstract"),
            "the category stays"
        );
        assert_eq!(
            last_cards(&requests_so_far(&requests)),
            [
                ("Abstract".to_owned(), "Firewatch Tower-1".to_owned()),
                ("Abstract".to_owned(), "Tetra Time-1".to_owned())
            ],
            "the first two matches of the category"
        );
        assert_eq!(
            view.read_with(window, |view, _| view.count),
            3,
            "three Abstract wallpapers match"
        );

        // Searching all categories lists the matches across them, and a category change starts at page 1 again.
        view.update(window, |view, cx| view.select_category(None, cx));
        draw(window);
        assert!(view.read_with(window, |view, _| view.count) > 3);
        // Clearing the box lists the category again.
        view.update(window, |view, cx| view.set_query("", cx));
        draw(window);
        assert_eq!(view.read_with(window, |view, _| view.count), 12);
        assert!(!has(window, "store-search-empty"));
    }

    #[gpui_kit::test]
    fn store_search_empty_shows_the_sky_text(cx: &mut TestAppContext) {
        let scratch = Scratch::new("search-empty");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        open_with_index(&view, window);
        assert!(!has(window, "store-search-empty"));

        view.update(window, |view, cx| view.set_query("zzzzqqq", cx));
        draw(window);

        assert!(
            has(window, "store-search-empty"),
            "no match shows the SearchStorePage state"
        );
        assert!(has(window, "store-sidebar"), "the categories stay beside it");
        assert!(!has(window, "store-card-0"));

        view.update(window, |view, cx| view.set_query("", cx));
        draw(window);
        assert!(!has(window, "store-search-empty"), "clearing the box returns the list");
        assert!(has(window, "store-card-0") || has(window, "store-loading") || has(window, "store-content"));
    }

    #[gpui_kit::test]
    fn store_search_drops_an_older_result(cx: &mut TestAppContext) {
        let scratch = Scratch::new("search-stale");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        open_with_index(&view, window);

        // Two queries before either has been answered: only the last one counts.
        view.update(window, |view, cx| view.set_query("flames", cx));
        view.update(window, |view, cx| view.set_query("tavern", cx));
        draw(window);
        let listed: Vec<String> = last_cards(&requests_so_far(&requests))
            .into_iter()
            .map(|(_, key)| key)
            .collect();
        assert!(
            listed.iter().all(|key| key != "Flames-1") && !listed.is_empty(),
            "the grid shows the last query typed: {listed:?}"
        );
        let before = view.read_with(window, |view, _| view.count);

        // A result that was computed for an older listing arrives late.
        view.update(window, |view, cx| {
            let older = view.search_generation - 1;
            view.on_searched(older, false, vec![("Abstract".to_owned(), "Flames-1".to_owned())], cx);
        });
        draw(window);
        assert_eq!(view.read_with(window, |view, _| view.count), before, "it was dropped");
    }

    #[gpui_kit::test]
    fn store_a_query_given_before_the_index_arrives_is_applied_to_it(cx: &mut TestAppContext) {
        let scratch = Scratch::new("search-early");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.set_query("tavern", cx));
        open_with_index(&view, window);
        assert_eq!(view.read_with(window, |view, _| view.count), 3);
        assert_eq!(view.read_with(window, |view, _| view.query().to_owned()), "tavern");
    }

    /// A three-frame GIF under the name the service leaves a card's preview with.
    fn write_preview(layout: &CacheLayout, category: &str, key: &str) {
        let path = layout
            .preview_file(category, key, "preview.gif")
            .expect("a plain preview name");
        fs::create_dir_all(path.parent().expect("the Temporary folder")).expect("the Temporary folder");
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for step in 0..3u8 {
                let frame = image::RgbaImage::from_pixel(8, 8, image::Rgba([200, step * 50, 0, 255]));
                encoder
                    .encode_frame(image::Frame::from_parts(
                        frame,
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(100, 1),
                    ))
                    .expect("a frame");
            }
        }
        fs::write(path, bytes).expect("the preview file");
    }

    fn preview_settings(hide: bool) -> PortalSettings {
        PortalSettings {
            store_preview: true,
            store_preview_hide: hide,
            ..settings(true, 2)
        }
    }

    /// A store of the fixture whose first two wallpapers have details and a preview, page size 2, with the covers and the
    /// details of page 1 already read.
    fn previewing<'a>(
        cx: &'a mut TestAppContext,
        tag: &str,
        settings: PortalSettings,
    ) -> (Scratch, Entity<StoreView>, &'a mut VisualTestContext, Requests) {
        let scratch = Scratch::new(tag);
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        for key in ["Firewatch Tower-1", "Tetra Time-1"] {
            write_card(&layout, "Abstract", key, key);
            write_preview(&layout, "Abstract", key);
        }
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings, cx));
        open_with_index(&view, window);
        answer_and_draw(&view, window, &requests);
        (scratch, view, window, requests)
    }

    fn hover(view: &Entity<StoreView>, window: &mut VisualTestContext, key: &str, hovered: bool) {
        view.update(window, |view, cx| view.hover_card("Abstract", key, hovered, cx));
    }

    /// Lets the dwell pass.
    fn dwell(window: &mut VisualTestContext) {
        window
            .executor()
            .advance_clock(HOVER_DWELL + std::time::Duration::from_millis(20));
        window.run_until_parked();
    }

    /// The previews the page asked the service for, as keys.
    fn asked_previews(requests: &[PortalRequest]) -> Vec<String> {
        requests
            .iter()
            .filter_map(|request| match request {
                PortalRequest::StorePreview { card } => Some(card.key.clone()),
                _ => None,
            })
            .collect()
    }

    /// Hovers `key`, lets the dwell pass, answers the preview request as ready and lets the frames be decoded and drawn.
    fn play(view: &Entity<StoreView>, window: &mut VisualTestContext, key: &str) {
        hover(view, window, key, true);
        dwell(window);
        view.update(window, |view, cx| view.on_preview(&card_ref("Abstract", key), true, cx));
        for _ in 0..3 {
            draw(window);
        }
    }

    fn playing(view: &Entity<StoreView>, window: &mut VisualTestContext) -> Option<String> {
        view.read_with(window, |view, _| view.preview.playing().map(str::to_owned))
    }

    #[gpui_kit::test]
    fn store_preview_plays_only_the_hovered_card_and_releases_on_leave(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = previewing(cx, "preview-play", preview_settings(false));
        let _ = requests_so_far(&requests);

        // Leaving before the dwell has passed asks for nothing.
        hover(&view, window, "Firewatch Tower-1", true);
        hover(&view, window, "Firewatch Tower-1", false);
        dwell(window);
        assert!(
            asked_previews(&requests_so_far(&requests)).is_empty(),
            "a sweep across the card asks for nothing"
        );

        play(&view, window, "Firewatch Tower-1");
        assert_eq!(
            asked_previews(&requests_so_far(&requests)),
            ["Firewatch Tower-1"],
            "the card the pointer rested on asked for its preview, and only that card"
        );
        assert_eq!(playing(&view, window).as_deref(), Some("Abstract/Firewatch Tower-1"));
        assert!(
            has(window, "store-card-preview-0"),
            "the hovered card shows its preview"
        );
        assert!(!has(window, "store-card-preview-1"), "the other card keeps its cover");

        // Another card takes over: the first one's frames are released.
        let first = view.read_with(window, |view, _| {
            view.preview.image_of("Abstract/Firewatch Tower-1").cloned()
        });
        play(&view, window, "Tetra Time-1");
        assert_eq!(playing(&view, window).as_deref(), Some("Abstract/Tetra Time-1"));
        assert!(has(window, "store-card-preview-1") && !has(window, "store-card-preview-0"));
        assert!(!some_frame_in_atlas(window, &first.into_iter().collect::<Vec<_>>()));

        hover(&view, window, "Tetra Time-1", false);
        draw(window);
        assert_eq!(playing(&view, window), None);
        assert!(!has(window, "store-card-preview-0") && !has(window, "store-card-preview-1"));
    }

    #[gpui_kit::test]
    fn store_preview_is_not_asked_for_when_it_is_off_or_the_store_is_broken(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = previewing(cx, "preview-off", settings(true, 2));
        let _ = requests_so_far(&requests);
        hover(&view, window, "Firewatch Tower-1", true);
        dwell(window);
        assert!(
            asked_previews(&requests_so_far(&requests)).is_empty(),
            "Store Preview is off"
        );
        assert_eq!(
            view.read_with(window, |view, _| view.preview.folder().map(str::to_owned)),
            None
        );

        view.update(window, |view, cx| view.update_settings(&preview_settings(false), cx));
        view.update(window, |view, cx| {
            view.on_index(
                &StoreIndexView {
                    stage: StoreStageView::Broken,
                    source: None,
                },
                cx,
            )
        });
        draw(window);
        let _ = requests_so_far(&requests);
        hover(&view, window, "Firewatch Tower-1", true);
        dwell(window);
        assert!(
            asked_previews(&requests_so_far(&requests)).is_empty(),
            "nothing is asked while the store is Broken"
        );
    }

    #[gpui_kit::test]
    fn store_preview_a_late_answer_for_a_card_the_pointer_left_is_dropped(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = previewing(cx, "preview-late", preview_settings(false));
        let _ = requests_so_far(&requests);
        hover(&view, window, "Firewatch Tower-1", true);
        dwell(window);
        hover(&view, window, "Firewatch Tower-1", false);
        view.update(window, |view, cx| {
            view.on_preview(&card_ref("Abstract", "Firewatch Tower-1"), true, cx);
        });
        for _ in 0..3 {
            draw(window);
        }
        assert_eq!(playing(&view, window), None);
        assert!(view.read_with(window, |view, _| view.preview_job.is_none()));
    }

    #[gpui_kit::test]
    fn store_preview_hide_details_hides_the_strip(cx: &mut TestAppContext) {
        let (_scratch, view, window, _requests) = previewing(cx, "preview-hide", preview_settings(true));
        assert!(
            has(window, "store-card-strip-0"),
            "the strip shows before a preview plays"
        );
        play(&view, window, "Firewatch Tower-1");
        assert!(has(window, "store-card-preview-0"));
        assert!(
            !has(window, "store-card-strip-0"),
            "Hide Details hides the strip of the playing card"
        );
        assert!(has(window, "store-card-strip-1"), "the other card keeps its strip");
        hover(&view, window, "Firewatch Tower-1", false);
        draw(window);
        assert!(
            has(window, "store-card-strip-0"),
            "the strip returns when the preview ends"
        );

        // With Hide Details off the strip stays while the preview plays.
        view.update(window, |view, cx| view.update_settings(&preview_settings(false), cx));
        play(&view, window, "Firewatch Tower-1");
        assert!(has(window, "store-card-preview-0") && has(window, "store-card-strip-0"));
    }

    #[gpui_kit::test]
    fn store_preview_frames_leave_the_atlas_on_leave_and_page_change(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = previewing(cx, "preview-atlas", preview_settings(false));
        let _ = requests_so_far(&requests);
        let frames = |view: &Entity<StoreView>, window: &mut VisualTestContext| -> Vec<Arc<RenderImage>> {
            view.read_with(window, |view, _| {
                view.preview
                    .image_of("Abstract/Firewatch Tower-1")
                    .cloned()
                    .into_iter()
                    .collect()
            })
        };

        play(&view, window, "Firewatch Tower-1");
        let shown = frames(&view, window);
        assert_eq!(shown.len(), 1);
        assert!(shown[0].frame_count() > 1, "a multi-frame image");
        assert!(
            some_frame_in_atlas(window, &shown),
            "the playing preview is in the atlas"
        );
        hover(&view, window, "Firewatch Tower-1", false);
        for _ in 0..3 {
            draw(window);
        }
        assert!(
            !some_frame_in_atlas(window, &shown),
            "after the hover ends no frame is left"
        );

        play(&view, window, "Firewatch Tower-1");
        let shown = frames(&view, window);
        assert!(some_frame_in_atlas(window, &shown));
        view.update(window, |view, cx| view.set_page(2, cx));
        for _ in 0..3 {
            draw(window);
        }
        assert!(
            !some_frame_in_atlas(window, &shown),
            "a page change releases the frames"
        );
        assert_eq!(playing(&view, window), None);

        view.update(window, |view, cx| view.set_page(1, cx));
        answer_and_draw(&view, window, &requests);
        play(&view, window, "Firewatch Tower-1");
        let shown = frames(&view, window);
        assert!(some_frame_in_atlas(window, &shown));
        view.update(window, |view, cx| view.select_category(Some("Ambience".to_owned()), cx));
        for _ in 0..3 {
            draw(window);
        }
        assert!(
            !some_frame_in_atlas(window, &shown),
            "a category change releases the frames"
        );

        view.update(window, |view, cx| view.select_category(None, cx));
        answer_and_draw(&view, window, &requests);
        play(&view, window, "Firewatch Tower-1");
        let shown = frames(&view, window);
        assert!(some_frame_in_atlas(window, &shown));
        view.update(window, |view, cx| view.set_shown(false, cx));
        for _ in 0..3 {
            draw(window);
        }
        assert!(
            !some_frame_in_atlas(window, &shown),
            "leaving the store page releases the frames"
        );
    }

    #[gpui_kit::test]
    fn store_state_survives_a_switch_to_library_and_back(cx: &mut TestAppContext) {
        let scratch = Scratch::new("survive");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);
        view.update(window, |view, cx| view.select_category(Some("Abstract".to_owned()), cx));
        view.update(window, |view, cx| view.set_query("live", cx));
        draw(window);
        view.update(window, |view, cx| view.set_page(2, cx));
        draw(window);
        // Paging scrolls the grid back to the top.
        view.read_with(window, |view, _| {
            view.scroll.set_offset(gpui_kit::point(px(0.), px(-40.)))
        });
        view.update(window, |view, cx| view.set_page(1, cx));
        assert_eq!(view.read_with(window, |view, _| view.scroll.offset().y), px(0.));
        view.update(window, |view, cx| view.set_page(2, cx));
        draw(window);
        let before = view.read_with(window, |view, _| (view.category.clone(), view.query.clone(), view.page));
        assert_eq!(before, (Some("Abstract".to_owned()), "live".to_owned(), 2));

        // The Library tab: the page is left. The Store tab: it is shown again and the service answers the refresh.
        view.update(window, |view, cx| view.set_shown(false, cx));
        draw(window);
        let _ = requests_so_far(&requests);
        view.update(window, |view, cx| view.set_shown(true, cx));
        view.update(window, |view, cx| view.on_index(&full(StoreIndexSource::Pattern), cx));
        draw(window);

        let after = view.read_with(window, |view, _| (view.category.clone(), view.query.clone(), view.page));
        assert_eq!(
            after, before,
            "the category, the query and the page are where they were left"
        );
    }

    #[gpui_kit::test]
    fn store_sidebar_arrow_keys_move_and_enter_selects(cx: &mut TestAppContext) {
        let scratch = Scratch::new("keys");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        open_with_index(&view, window);
        let rows: Vec<Option<String>> =
            view.read_with(window, |view, _| view.rows.iter().map(|row| row.key.clone()).collect());
        assert!(rows.len() >= 4, "All and the categories: {rows:?}");
        let handle = view.read_with(window, |view, _| view.sidebar_focus.clone());
        window.update(|window, cx| window.focus(&handle, cx));
        draw(window);
        let category = |view: &Entity<StoreView>, window: &mut VisualTestContext| {
            view.read_with(window, |view, _| view.category.clone())
        };

        window.simulate_keystrokes("down down");
        draw(window);
        assert_eq!(category(&view, window), None, "moving the cursor selects nothing yet");
        assert_eq!(view.read_with(window, |view, _| view.sidebar_cursor), Some(2));
        window.simulate_keystrokes("enter");
        draw(window);
        assert_eq!(
            category(&view, window),
            rows[2],
            "Enter selects the row the cursor is on"
        );

        window.simulate_keystrokes("end enter");
        draw(window);
        assert_eq!(
            category(&view, window),
            rows[rows.len() - 1],
            "End jumps to the last row"
        );
        window.simulate_keystrokes("home enter");
        draw(window);
        assert_eq!(category(&view, window), None, "Home jumps to All");
        window.simulate_keystrokes("up");
        assert_eq!(
            view.read_with(window, |view, _| view.sidebar_cursor),
            Some(0),
            "Up stops at the first row"
        );
    }

    #[gpui_kit::test]
    fn store_a_broken_answer_drops_the_index_and_its_sidebar(cx: &mut TestAppContext) {
        let scratch = Scratch::new("drop");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        open_with_index(&view, window);
        assert!(view.read_with(window, |view, _| view.index.is_some()));

        view.update(window, |view, cx| {
            view.on_index(
                &StoreIndexView {
                    stage: StoreStageView::Broken,
                    source: None,
                },
                cx,
            );
        });

        view.read_with(window, |view, _| {
            assert!(view.index.is_none() && view.rows.is_empty() && view.cards.is_empty());
            assert_eq!(view.phase, Phase::Broken);
        });
    }

    #[gpui_kit::test]
    fn store_page_keeps_the_grid_while_it_reloads(cx: &mut TestAppContext) {
        let scratch = Scratch::new("reload");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, requests) = store_window(cx, layout, 1200.);
        open_with_index(&view, window);
        assert!(has(window, "store-sidebar") && !has(window, "store-loading"));
        let first_epoch = view.read_with(window, |view, _| view.epoch);
        let _ = requests_so_far(&requests);

        // The user leaves for the library and comes back: the index is asked for again and the grid stays meanwhile.
        view.update(window, |view, cx| view.set_shown(false, cx));
        view.update(window, |view, cx| view.set_shown(true, cx));
        draw(window);
        assert!(matches!(
            requests_so_far(&requests).as_slice(),
            [PortalRequest::StoreRefresh]
        ));
        assert!(
            has(window, "store-sidebar") && !has(window, "store-loading"),
            "the previous grid shows until the new index arrives"
        );

        // The new index lists the same cards: nothing is reset, the service is asked for the cards again.
        view.update(window, |view, cx| view.on_index(&full(StoreIndexSource::Pattern), cx));
        draw(window);
        assert_eq!(
            view.read_with(window, |view, _| view.epoch),
            first_epoch,
            "the same page is not started over"
        );
        assert!(
            requests_so_far(&requests)
                .iter()
                .any(|request| matches!(request, PortalRequest::StoreCards { .. }))
        );
    }

    fn card_ref(category: &str, key: &str) -> StoreCardRef {
        StoreCardRef {
            category: category.to_owned(),
            key: key.to_owned(),
        }
    }

    #[gpui_kit::test]
    fn store_card_without_details_shows_the_ring(cx: &mut TestAppContext) {
        let scratch = Scratch::new("ring");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        write_card(&layout, "Abstract", "Firewatch Tower-1", "Tower");
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);

        // The first card has details, the second does not.
        view.update(window, |view, cx| {
            view.on_card(&card_ref("Abstract", "Firewatch Tower-1"), true, cx)
        });
        view.update(window, |view, cx| {
            view.on_card(&card_ref("Abstract", "Tetra Time-1"), false, cx)
        });
        draw(window);

        assert!(has(window, "store-card-0") && has(window, "store-card-1"));
        assert!(
            !has(window, "store-card-warning-0"),
            "a card with details has no warning"
        );
        assert!(
            has(window, "store-card-warning-1"),
            "a card the service answered not ready has the glyph"
        );
        view.read_with(window, |view, _| {
            assert!(matches!(view.cards[0].state, CardState::Ready(_)));
            assert_eq!(view.cards[1].state, CardState::Missing);
        });
    }

    // ---- install (STOR-04) ----

    /// A store of the fixture whose first card has details and whose second has none, page size 2, with page 1 drawn.
    fn installing_store<'a>(
        cx: &'a mut TestAppContext,
        tag: &str,
    ) -> (Scratch, Entity<StoreView>, &'a mut VisualTestContext, Requests) {
        store_needing(cx, tag, "26.10.19.0")
    }

    /// [`installing_store`] whose first theme needs the app version `app_version`.
    fn store_needing<'a>(
        cx: &'a mut TestAppContext,
        tag: &str,
        app_version: &str,
    ) -> (Scratch, Entity<StoreView>, &'a mut VisualTestContext, Requests) {
        let scratch = Scratch::new(tag);
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        write_card_for(&layout, "Abstract", "Firewatch Tower-1", "Tower", app_version);
        write_card(&layout, "Abstract", "Tetra Time-1", "Tetra");
        let (view, window, requests) = store_window(cx, layout, 1200.);
        // The link is up; the page is not shown yet, so this sends nothing.
        view.update(window, |view, cx| view.set_connected(true, cx));
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);
        view.update(window, |view, cx| {
            view.on_card(&card_ref("Abstract", "Firewatch Tower-1"), true, cx)
        });
        view.update(window, |view, cx| {
            view.on_card(&card_ref("Abstract", "Tetra Time-1"), false, cx)
        });
        for _ in 0..3 {
            draw(window);
        }
        (scratch, view, window, requests)
    }

    fn click_on(window: &mut VisualTestContext, name: &'static str) {
        let at = bounds(window, name).center();
        window.simulate_click(at, Modifiers::none());
        draw(window);
    }

    /// The cards the page asked the service to install, as keys.
    fn asked_installs(requests: &[PortalRequest]) -> Vec<String> {
        requests
            .iter()
            .filter_map(|request| match request {
                PortalRequest::StoreInstall { card } => Some(card.key.clone()),
                _ => None,
            })
            .collect()
    }

    /// Delivers a stage of the install of the first card, as the Portal's event handler does.
    fn report(view: &Entity<StoreView>, window: &mut VisualTestContext, stage: &StoreInstallView) -> bool {
        let card = card_ref("Abstract", "Firewatch Tower-1");
        let added = window.update(|window, cx| view.update(cx, |view, cx| view.on_install(&card, stage, window, cx)));
        draw(window);
        added
    }

    fn pass(window: &mut VisualTestContext, time: std::time::Duration) {
        window.executor().advance_clock(time);
        window.run_until_parked();
        draw(window);
    }

    #[gpui_kit::test]
    fn store_a_click_on_a_ready_card_asks_for_the_install_once(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-click");
        let _ = requests_so_far(&requests);
        assert!(has(window, "store-install-idle-0"), "an idle card has the cloud button");

        click_on(window, "store-card-0");
        // The ring shows at once, before the service has said anything.
        assert!(has(window, "store-install-ring-0"));
        assert!(!has(window, "store-install-idle-0"));
        // Further clicks while it installs are ignored.
        click_on(window, "store-card-0");
        click_on(window, "store-install-ring-0");

        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);
        view.read_with(window, |view, _| assert_eq!(view.installs.len(), 1));
    }

    #[gpui_kit::test]
    fn store_a_click_on_the_cloud_button_installs(cx: &mut TestAppContext) {
        let (_scratch, _view, window, requests) = installing_store(cx, "install-button");
        let _ = requests_so_far(&requests);

        click_on(window, "store-install-idle-0");

        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);
        assert!(has(window, "store-install-ring-0"));
    }

    #[gpui_kit::test]
    fn store_a_card_without_details_does_not_install(cx: &mut TestAppContext) {
        let (_scratch, _view, window, requests) = installing_store(cx, "install-missing");
        let _ = requests_so_far(&requests);

        assert!(
            !has(window, "store-install-idle-1"),
            "a card without details has no cloud button"
        );
        click_on(window, "store-card-1");

        assert!(asked_installs(&requests_so_far(&requests)).is_empty());
        assert!(!has(window, "store-install-ring-1"));
    }

    #[gpui_kit::test]
    fn store_the_ring_follows_the_percent_and_a_late_percent_is_dropped(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-percent");
        let _ = requests_so_far(&requests);
        click_on(window, "store-card-0");
        let control = |view: &Entity<StoreView>, window: &mut VisualTestContext| {
            view.read_with(window, |view, _| {
                view.installs
                    .get("Abstract/Firewatch Tower-1")
                    .map(|entry| entry.control)
            })
        };
        assert_eq!(control(&view, window), Some(InstallControl::Running { percent: 0 }));

        assert!(!report(&view, window, &StoreInstallView::Downloading { percent: 40 }));
        assert_eq!(control(&view, window), Some(InstallControl::Running { percent: 40 }));
        assert!(has(window, "store-install-ring-0"));

        assert!(report(
            &view,
            window,
            &StoreInstallView::Done {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned()
            }
        ));
        assert!(!report(&view, window, &StoreInstallView::Downloading { percent: 90 }));
        assert_eq!(
            control(&view, window),
            Some(InstallControl::Added),
            "a late percent changes nothing"
        );
    }

    #[gpui_kit::test]
    fn store_done_shows_the_check_for_three_seconds_and_the_library_is_to_be_scanned(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-done");
        let _ = requests_so_far(&requests);
        click_on(window, "store-card-0");

        let added = report(
            &view,
            window,
            &StoreInstallView::Done {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            },
        );

        assert!(added, "the library has a new theme");
        assert!(has(window, "store-install-added-0"));
        assert!(!has(window, "store-install-ring-0"));
        // A click while the check shows does not install again.
        click_on(window, "store-card-0");
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);

        pass(window, std::time::Duration::from_millis(2900));
        assert!(has(window, "store-install-added-0"), "still shown before three seconds");
        pass(window, std::time::Duration::from_millis(200));
        assert!(!has(window, "store-install-added-0"));
        assert!(has(window, "store-install-idle-0"), "idle again");
        view.read_with(window, |view, _| {
            assert!(view.installs.is_empty() && view.install_timers.is_empty())
        });

        // And a click installs again.
        click_on(window, "store-card-0");
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);
    }

    #[gpui_kit::test]
    fn store_a_started_install_shows_the_check_and_asks_for_a_new_scan(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-started");
        let _ = requests_so_far(&requests);
        click_on(window, "store-card-0");

        let added = report(
            &view,
            window,
            &StoreInstallView::Started {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            },
        );

        assert!(added, "the library has a new theme");
        assert!(has(window, "store-install-added-0"));
        assert!(!has(window, "store-install-ring-0"));
        view.read_with(window, |view, _| assert_eq!(view.installs.len(), 1));
    }

    fn right_click_on(window: &mut VisualTestContext, name: &'static str) {
        let at = bounds(window, name).center();
        window.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        window.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        draw(window);
    }

    fn focus_card(view: &Entity<StoreView>, window: &mut VisualTestContext, index: usize) {
        let handle = view.read_with(window, |view, _| view.card_focus[index].clone());
        window.update(|window, cx| handle.focus(window, cx));
        draw(window);
    }

    #[gpui_kit::test]
    fn store_card_menu_opens_on_a_right_click_and_installs(cx: &mut TestAppContext) {
        let (_scratch, _view, window, requests) = installing_store(cx, "menu-right");
        let _ = requests_so_far(&requests);
        assert!(!has(window, "store-menu-install-0"), "no menu before it is asked for");

        right_click_on(window, "store-card-0");

        assert!(has(window, "store-menu-install-0"), "the right click opened the menu");
        click_on(window, "store-menu-install-0");
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);
        assert!(has(window, "store-install-ring-0"));
        assert!(
            !has(window, "store-menu-install-0"),
            "choosing the item closes the menu"
        );
    }

    #[gpui_kit::test]
    fn store_card_menu_report_theme_opens_the_report_dialog_and_sends_nothing(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let (_scratch, _view, window, requests) = installing_store(cx, "menu-report");
        let _ = requests_so_far(&requests);

        right_click_on(window, "store-card-0");
        assert!(
            has(window, "store-menu-report-0"),
            "the menu has Report Theme next to Install Theme"
        );
        assert!(!window.update(|window, cx| window.has_active_dialog(cx)));
        click_on(window, "store-menu-report-0");
        window.run_until_parked();
        draw(window);

        assert!(
            window.update(|window, cx| window.has_active_dialog(cx)),
            "Report Theme opened the dialog"
        );
        assert!(
            requests_so_far(&requests).is_empty(),
            "opening the dialog asks the service for nothing: only Send Report does"
        );
        assert!(!has(window, "store-menu-report-0"), "choosing the item closed the menu");
    }

    #[gpui_kit::test]
    fn store_card_menu_opens_from_the_more_button(cx: &mut TestAppContext) {
        let (_scratch, _view, window, requests) = installing_store(cx, "menu-more");
        let _ = requests_so_far(&requests);
        assert!(has(window, "store-more-0"), "a card with details has the More button");

        click_on(window, "store-more-0");

        assert!(has(window, "store-menu-install-0"), "the More button opened the menu");
        click_on(window, "store-menu-install-0");
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);
    }

    #[gpui_kit::test]
    fn store_card_menu_opens_with_shift_f10_and_the_menu_key(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "menu-keys");
        let _ = requests_so_far(&requests);
        focus_card(&view, window, 0);

        window.simulate_keystrokes("shift-f10");
        draw(window);
        assert!(
            has(window, "store-menu-install-0"),
            "Shift+F10 opened the menu of the focused card"
        );
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(!has(window, "store-menu-install-0"), "Escape closed it");

        focus_card(&view, window, 0);
        window.simulate_keystrokes("menu");
        draw(window);
        assert!(has(window, "store-menu-install-0"), "the Menu key opened it too");
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(
            asked_installs(&requests_so_far(&requests)).is_empty(),
            "opening a menu installs nothing"
        );
    }

    #[gpui_kit::test]
    fn store_card_menu_install_is_disabled_while_installing(cx: &mut TestAppContext) {
        let (_scratch, _view, window, requests) = installing_store(cx, "menu-disabled");
        let _ = requests_so_far(&requests);
        click_on(window, "store-card-0");
        assert_eq!(asked_installs(&requests_so_far(&requests)), ["Firewatch Tower-1"]);

        right_click_on(window, "store-card-0");

        assert!(
            has(window, "store-menu-install-0"),
            "the menu opens on an installing card"
        );
        click_on(window, "store-menu-install-0");
        assert!(
            asked_installs(&requests_so_far(&requests)).is_empty(),
            "Install Theme does nothing while the card installs"
        );
        window.simulate_keystrokes("escape");
        draw(window);

        // A card whose details are missing has the menu with the item disabled too.
        right_click_on(window, "store-card-1");
        assert!(has(window, "store-menu-install-1"));
        click_on(window, "store-menu-install-1");
        assert!(asked_installs(&requests_so_far(&requests)).is_empty());
    }

    #[test]
    fn store_card_menu_install_states() {
        use super::card::{Body, MenuInstall, Text};
        let ready = Body::Ready(Text {
            title: "T".into(),
            description: None,
        });
        let running = InstallControl::Running { percent: 3 };
        assert_eq!(
            MenuInstall::of(&ready, InstallControl::Idle, false),
            MenuInstall::Enabled
        );
        assert_eq!(MenuInstall::of(&ready, running, false), MenuInstall::Disabled);
        assert_eq!(
            MenuInstall::of(&ready, InstallControl::Added, false),
            MenuInstall::Disabled
        );
        assert_eq!(
            MenuInstall::of(&ready, InstallControl::Failed, false),
            MenuInstall::Disabled
        );
        assert_eq!(
            MenuInstall::of(&ready, InstallControl::Idle, true),
            MenuInstall::Incompatible
        );
        assert_eq!(
            MenuInstall::of(&Body::DetailsMissing, InstallControl::Idle, false),
            MenuInstall::Disabled
        );
        assert_eq!(
            MenuInstall::of(&Body::Waiting, InstallControl::Idle, false),
            MenuInstall::Disabled
        );
        assert!(MenuInstall::Enabled.enabled());
        assert!(!MenuInstall::Disabled.enabled() && !MenuInstall::Incompatible.enabled());
    }

    #[gpui_kit::test]
    fn store_card_menu_item_reads_install_theme_and_its_incompatible_form(cx: &mut TestAppContext) {
        use super::card::MenuInstall;
        let _ = installing_store(cx, "menu-labels");
        assert_eq!(&*MenuInstall::Enabled.label(), "Install Theme");
        assert_eq!(&*MenuInstall::Disabled.label(), "Install Theme");
        assert_eq!(&*MenuInstall::Incompatible.label(), "Install Theme (Incompatible)");
    }

    #[gpui_kit::test]
    fn store_incompatible_card_has_the_pill_and_no_install(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = store_needing(cx, "incompatible", "99.0.0.0");
        let _ = requests_so_far(&requests);

        assert!(has(window, "store-incompatible-0"), "the red pill shows");
        assert!(!has(window, "store-install-idle-0"), "no install control");
        assert!(
            !has(window, "store-incompatible-1"),
            "a card whose details are missing is not marked"
        );
        click_on(window, "store-card-0");
        assert!(
            asked_installs(&requests_so_far(&requests)).is_empty(),
            "a click installs nothing"
        );
        view.read_with(window, |view, _| assert!(view.installs.is_empty()));

        // The menu still opens, with the item disabled.
        right_click_on(window, "store-card-0");
        assert!(has(window, "store-menu-install-0"));
        click_on(window, "store-menu-install-0");
        assert!(asked_installs(&requests_so_far(&requests)).is_empty());

        // A card for this version or older has no pill.
        let (_scratch, _view, window, _requests) = installing_store(cx, "compatible");
        assert!(!has(window, "store-incompatible-0"));
        assert!(has(window, "store-install-idle-0"));
    }

    #[gpui_kit::test]
    fn store_install_failure_toasts_name_the_cause(cx: &mut TestAppContext) {
        let _ = installing_store(cx, "toasts");
        let text = |failure| super::failure_toast(failure, "Tower");
        assert_eq!(
            text(StoreInstallFailure::Offline),
            "Sucrose can't reach the store. Check your connection and try again."
        );
        let not_installed = "Tower couldn't be installed. Check your connection and try again.";
        assert_eq!(text(StoreInstallFailure::Download), not_installed);
        assert_eq!(text(StoreInstallFailure::Integrity), not_installed);
        assert_eq!(text(StoreInstallFailure::Incompatible), not_installed);
        assert_eq!(
            text(StoreInstallFailure::Library),
            "Sucrose couldn't save Tower to your library folder. Check that the folder exists and has free space, then try again."
        );
    }

    #[gpui_kit::test]
    fn store_a_failed_install_shows_cloud_off_for_three_seconds(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-failed");
        let _ = requests_so_far(&requests);
        click_on(window, "store-card-0");

        let added = report(&view, window, &StoreInstallView::Failed(StoreInstallFailure::Offline));

        assert!(!added, "the library did not change");
        assert!(has(window, "store-install-failed-0"));
        pass(window, std::time::Duration::from_millis(3100));
        assert!(!has(window, "store-install-failed-0"));
        assert!(has(window, "store-install-idle-0"));
    }

    #[gpui_kit::test]
    fn store_the_ring_is_found_again_when_the_page_is_built_again(cx: &mut TestAppContext) {
        let (_scratch, view, window, requests) = installing_store(cx, "install-resume");
        let _ = requests_so_far(&requests);
        click_on(window, "store-card-0");
        report(&view, window, &StoreInstallView::Downloading { percent: 55 });

        // Another page and back: the cards are built again from the index.
        view.update(window, |view, cx| view.set_page(2, cx));
        draw(window);
        view.update(window, |view, cx| view.set_page(1, cx));
        draw(window);
        answer_and_draw(&view, window, &requests);

        assert!(
            has(window, "store-install-ring-0"),
            "the card finds its running install"
        );
        view.read_with(window, |view, _| {
            assert_eq!(
                view.installs
                    .get("Abstract/Firewatch Tower-1")
                    .map(|entry| entry.control),
                Some(InstallControl::Running { percent: 55 })
            );
        });
    }

    #[gpui_kit::test]
    fn store_an_answer_for_a_card_of_an_earlier_page_is_ignored(cx: &mut TestAppContext) {
        let scratch = Scratch::new("stale");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        write_card(&layout, "Abstract", "Firewatch Tower-1", "Tower");
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 1), cx));
        open_with_index(&view, window);
        view.update(window, |view, cx| view.set_page(2, cx));

        view.update(window, |view, cx| {
            view.on_card(&card_ref("Abstract", "Firewatch Tower-1"), true, cx)
        });
        draw(window);

        view.read_with(window, |view, _| {
            assert_eq!(view.cards.len(), 1);
            assert_eq!(
                view.cards[0].state,
                CardState::Waiting,
                "page 2 is still waiting for its own card"
            );
        });
    }

    /// The bounds of the first and last rows of the sidebar and the content, in the language of \`code\`.
    fn layout_in(
        code: &str,
        cx: &mut TestAppContext,
    ) -> (Bounds<Pixels>, Bounds<Pixels>, Bounds<Pixels>, Bounds<Pixels>) {
        let scratch = Scratch::new(&format!("dir-{code}"));
        let layout = CacheLayout::new(&scratch.0);
        write_index(
            &layout,
            &index_json(&[("Sky", &[("a", false)]), ("Anime", &[("b", false)])]),
        );
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        window
            .update(|_, cx| i18n::apply_language(Language::from_code(code).expect("a language"), Source::Settings, cx));
        open_with_index(&view, window);
        draw(window);
        (
            bounds(window, "store-sidebar"),
            bounds(window, "store-content"),
            bounds(window, "store-category-selected"),
            bounds(window, "store-indicator"),
        )
    }

    #[gpui_kit::test]
    fn store_rtl_puts_the_sidebar_at_the_start_edge(cx: &mut TestAppContext) {
        let (sidebar, content, row, indicator) = layout_in("EN", cx);
        assert!(
            sidebar.right() <= content.left(),
            "English: the sidebar {sidebar:?} is left of {content:?}"
        );
        assert!(
            (indicator.left() - row.left()).abs() < px(1.),
            "English: the indicator {indicator:?} is at the left edge of its row {row:?}"
        );
        for code in ["AR", "HE"] {
            let (sidebar, content, row, indicator) = layout_in(code, cx);
            assert!(
                content.right() <= sidebar.left(),
                "{code}: the sidebar {sidebar:?} is right of {content:?}"
            );
            assert!(
                (indicator.right() - row.right()).abs() < px(1.),
                "{code}: the indicator {indicator:?} is at the right edge of its row {row:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn store_sidebar_collapses_to_icons_below_one_thousand_pixels(cx: &mut TestAppContext) {
        let scratch = Scratch::new("collapse");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        let (view, window, _requests) = store_window(cx, layout, 900.);
        open_with_index(&view, window);
        assert_eq!(
            bounds(window, "store-sidebar").size.width,
            px(super::sidebar::COLLAPSED)
        );

        window.simulate_resize(size(px(1000.), px(700.)));
        draw(window);
        assert_eq!(bounds(window, "store-sidebar").size.width, px(super::sidebar::WIDE));
    }

    /// Whether any of \`images\` is in the atlas of the window.
    fn in_atlas(window: &mut VisualTestContext, images: &[Arc<RenderImage>]) -> bool {
        window.update(|window, _| images.iter().any(|image| window.has_image_atlas_entry(image)))
    }

    /// Whether any frame of any of `images` is in the atlas of the window: a playing preview has only the frames it painted so
    /// far there, so the check of one whole image (`has_image_atlas_entry`) is not the right question for it.
    fn some_frame_in_atlas(window: &mut VisualTestContext, images: &[Arc<RenderImage>]) -> bool {
        window.update(|window, _| {
            images
                .iter()
                .any(|image| (0..image.frame_count()).any(|frame| window.has_image_frame_atlas_entry(image.id, frame)))
        })
    }

    /// Answers every card of the last request as ready and lets the details be read, the covers be decoded and drawn.
    fn answer_and_draw(view: &Entity<StoreView>, window: &mut VisualTestContext, requests: &Requests) {
        for (category, key) in last_cards(&requests_so_far(requests)) {
            view.update(window, |view, cx| view.on_card(&card_ref(&category, &key), true, cx));
        }
        for _ in 0..3 {
            draw(window);
        }
    }

    #[gpui_kit::test]
    fn store_covers_leave_the_atlas_when_the_page_changes(cx: &mut TestAppContext) {
        let scratch = Scratch::new("atlas");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        for (category, key) in [
            ("Abstract", "Firewatch Tower-1"),
            ("Abstract", "Tetra Time-1"),
            ("Abstract", "Flames-1"),
            ("Ambience", "Wind Chimes-1"),
        ] {
            write_card(&layout, category, key, key);
        }
        let (view, window, requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);
        answer_and_draw(&view, window, &requests);

        let page_one: Vec<Arc<RenderImage>> = view.read_with(window, |view, _| view.cached_covers());
        assert_eq!(page_one.len(), 2, "both covers of page 1 are decoded");
        assert!(in_atlas(window, &page_one), "and drawn into the atlas");

        view.update(window, |view, cx| view.set_page(2, cx));
        for _ in 0..3 {
            draw(window);
        }
        assert!(
            !in_atlas(window, &page_one),
            "after a page change no cover of the previous page is left"
        );
        assert!(view.read_with(window, |view, _| view.cached_covers().len()) <= CACHE_IMAGES);

        answer_and_draw(&view, window, &requests);
        let page_two: Vec<Arc<RenderImage>> = view.read_with(window, |view, _| view.cached_covers());
        assert_eq!(page_two.len(), 2);
        assert!(in_atlas(window, &page_two));

        view.update(window, |view, cx| view.select_category(Some("Ambience".to_owned()), cx));
        for _ in 0..3 {
            draw(window);
        }
        assert!(
            !in_atlas(window, &page_two),
            "a category change releases the covers too"
        );

        answer_and_draw(&view, window, &requests);
        let shown: Vec<Arc<RenderImage>> = view.read_with(window, |view, _| view.cached_covers());
        assert!(!shown.is_empty() && in_atlas(window, &shown));
        view.update(window, |view, cx| view.set_shown(false, cx));
        for _ in 0..3 {
            draw(window);
        }
        assert!(!in_atlas(window, &shown), "leaving the store page releases every cover");
        assert!(view.read_with(window, |view, _| view.cached_covers().is_empty()));
    }

    #[test]
    fn store_details_come_from_the_info_file_and_the_cover_of_the_card_folder() {
        let scratch = Scratch::new("details");
        let layout = CacheLayout::new(&scratch.0);
        write_card(&layout, "Sky", "Rain", "Rain Title");
        let dir = layout.card_dir("Sky", "Rain").expect("a folder");

        let details = read_details(&dir, "thumbnail.jpg", "fallback").expect("details");

        assert_eq!(details.title("en"), "Rain Title");
        assert_eq!(details.description("en").as_deref(), Some("About Rain Title"));
        assert_eq!(details.cover, dir.join("thumbnail.jpg"));
        assert!(details.modified.is_some());
        // A cover name that could leave the folder, a folder without info and an info that is no theme file have no details.
        assert!(read_details(&dir, "../thumbnail.jpg", "fallback").is_none());
        assert!(read_details(&dir, "..", "fallback").is_none());
        assert!(read_details(&scratch.0.join("nowhere"), "thumbnail.jpg", "fallback").is_none());
        fs::write(dir.join("SucroseInfo.json"), "not json").expect("a broken info");
        assert!(read_details(&dir, "thumbnail.jpg", "fallback").is_none());
    }

    #[test]
    fn store_details_of_a_file_over_the_cap_are_refused_and_long_texts_are_cut() {
        let scratch = Scratch::new("cap");
        let layout = CacheLayout::new(&scratch.0);
        write_card(&layout, "Sky", "Rain", "T");
        let dir = layout.card_dir("Sky", "Rain").expect("a folder");
        let long = "x".repeat(super::TITLE_CHARS * 3);
        fs::write(
            dir.join("SucroseInfo.json"),
            format!("{{\"Title\":\"{long}\",\"Description\":\"{long}\",\"Type\":3,\"Source\":\"v.mp4\"}}"),
        )
        .expect("an info file");
        let details = read_details(&dir, "thumbnail.jpg", "fallback").expect("details");
        assert_eq!(details.title("en").chars().count(), super::TITLE_CHARS);
        assert_eq!(
            details.description("en").expect("a description").chars().count(),
            super::DESCRIPTION_CHARS
        );

        let padding = "y".repeat(usize::try_from(super::INFO_CAP).expect("a size") + 1);
        fs::write(dir.join("SucroseInfo.json"), format!("{{\"Title\":\"{padding}\"}}")).expect("a large file");
        assert!(read_details(&dir, "thumbnail.jpg", "fallback").is_none());
    }

    // ---- theme texts in the UI language (05-33 finding D2) ----

    /// Writes the `SucroseInfo.json` of a store theme with Turkish and German texts, as Soferity's store files carry them.
    fn write_localized_info(dir: &std::path::Path, extra: &str) {
        fs::write(
            dir.join("SucroseInfo.json"),
            format!(
                "{{\"AppVersion\":\"26.10.19.0\",\"Version\":\"1.0.0.0\",\"Title\":\"Zen Garden\",\"Thumbnail\":\"thumbnail.jpg\",\"Preview\":\"preview.gif\",\"Description\":\"Raked sand and mossy stones.\",\"Author\":\"A\",\"Contact\":\"\",\"Type\":3,\"Source\":\"video.mp4\",\"Tags\":[\"zen\"],\"Localization\":{{\"TR\":{{\"Title\":\"Zen Bahçesi\",\"Description\":\"Tırmıklanmış kum ve yosunlu taşlar.\"}},\"de\":{{\"Title\":\"Zengarten\",\"Description\":\"Geharkter Sand.\"}}{extra}}}}}"
            ),
        )
        .expect("the info file");
    }

    #[test]
    fn store_details_keep_the_texts_of_the_ui_languages_and_show_the_one_asked_for() {
        let scratch = Scratch::new("languages");
        let layout = CacheLayout::new(&scratch.0);
        write_card(&layout, "Sky", "Zen", "Zen");
        let dir = layout.card_dir("Sky", "Zen").expect("a folder");
        let long = "x".repeat(super::TITLE_CHARS * 3);
        write_localized_info(
            &dir,
            &format!(
                ",\"XX\":{{\"Title\":\"Unknown\",\"Description\":\"d\"}},\"RU\":{{\"Title\":\"{long}\",\"Description\":\"{long}\"}}"
            ),
        );

        let details = read_details(&dir, "thumbnail.jpg", "fallback").expect("details");

        // The text of the UI language, whatever the letter case of its key or of the locale.
        assert_eq!(details.title("tr"), "Zen Bahçesi");
        assert_eq!(
            details.description("tr").as_deref(),
            Some("Tırmıklanmış kum ve yosunlu taşlar.")
        );
        assert_eq!(details.title("DE"), "Zengarten");
        // A language the theme has no text for shows the base texts.
        assert_eq!(details.title("en"), "Zen Garden");
        assert_eq!(details.title("fr"), "Zen Garden");
        assert_eq!(
            details.description("fr").as_deref(),
            Some("Raked sand and mossy stones.")
        );
        // Only the UI languages are kept, each text cut like the base ones; the fields the card does not show are dropped.
        let kept: Vec<&str> = details
            .texts
            .localization
            .as_ref()
            .expect("the localized texts")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(kept, ["RU", "TR", "de"]);
        assert_eq!(details.title("ru").chars().count(), super::TITLE_CHARS);
        assert_eq!(
            details.description("ru").expect("a description").chars().count(),
            super::DESCRIPTION_CHARS
        );
        assert!(details.texts.tags.is_none() && details.texts.extra.is_empty() && details.texts.author.is_empty());
    }

    /// The (title, description) of each card of the page as the page draws it now.
    fn drawn_texts(view: &Entity<StoreView>, window: &mut VisualTestContext) -> Vec<Option<(String, Option<String>)>> {
        use super::card::Body;
        view.update(window, |view, cx| {
            view.card_data(&cx.entity().downgrade())
                .into_iter()
                .map(|card| match card.body {
                    Body::Ready(text) => Some((text.title.to_string(), text.description.map(|text| text.to_string()))),
                    Body::Waiting | Body::DetailsMissing => None,
                })
                .collect()
        })
    }

    #[gpui_kit::test]
    fn store_card_shows_the_theme_texts_of_the_ui_language_and_follows_a_switch(cx: &mut TestAppContext) {
        // 05-33 finding D2: in a Turkish Portal every store card showed the English texts of its theme.
        let scratch = Scratch::new("card-language");
        let layout = CacheLayout::new(&scratch.0);
        write_index(&layout, &fixture());
        write_card(&layout, "Abstract", "Firewatch Tower-1", "Tower");
        write_localized_info(&layout.card_dir("Abstract", "Firewatch Tower-1").expect("a folder"), "");
        let (view, window, _requests) = store_window(cx, layout, 1200.);
        view.update(window, |view, cx| view.update_settings(&settings(true, 2), cx));
        open_with_index(&view, window);
        view.update(window, |view, cx| {
            view.on_card(&card_ref("Abstract", "Firewatch Tower-1"), true, cx)
        });
        draw(window);
        let english = Some(("Zen Garden".to_owned(), Some("Raked sand and mossy stones.".to_owned())));
        assert_eq!(drawn_texts(&view, window)[0], english);

        // The language changes while the card is on the page: its texts follow at the next frame, no new read needed.
        window.update(|_, cx| {
            i18n::apply_language(Language::from_code("TR").expect("Turkish"), Source::Settings, cx);
        });
        draw(window);
        assert_eq!(
            drawn_texts(&view, window)[0],
            Some((
                "Zen Bahçesi".to_owned(),
                Some("Tırmıklanmış kum ve yosunlu taşlar.".to_owned())
            ))
        );

        // A language the theme has no text for shows its base texts.
        window.update(|_, cx| {
            i18n::apply_language(Language::from_code("FR").expect("French"), Source::Settings, cx);
        });
        draw(window);
        assert_eq!(drawn_texts(&view, window)[0], english);
    }
}

//! The generated pages of the web engines (WAPI-08, D-14): the legacy `VideoContent.html`, `GifContent.html` and
//! `YouTubeContent.html` that play a Video, a Gif or a YouTube theme inside a web engine. The pages are embedded in the
//! binary, written into `<cache_dir>/Content` when they are missing or differ (the folder the virtual origin serves
//! after the theme folder), and loaded as `https://sucrose.wallpaper.engine/<Name>Content.html?src=<media path relative
//! to the theme folder>` (in WKWebView from `sucrose-wallpaper://`, see [`Origin`]; its YouTube page is the one
//! exception, see [`youtube_document`]). The page reads the path from `location.search` and requests the media from the same origin,
//! so a video seeks through `Range` like any other theme file. The YouTube page takes the ids of the video and the
//! playlist instead (`?v=<id>&list=<id>`) and loads only the public IFrame API. No OS code and no unsafe: every web
//! engine calls these functions.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sucrose_core::{
    properties::{ControlKind, SucroseProperties, parse_properties},
    settings::Stretch,
    theme::{WallpaperType, youtube_ids},
};

use crate::{args::WebEngine, origin::Origin};

/// Everything but the unreserved characters is escaped, so the `/` of a relative path travels as `%2F` inside the query.
const QUERY: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// A page Sucrose generates for a wallpaper type that has no page of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedPage {
    /// `VideoContent.html`: one `<video>` that fills the surface.
    Video,
    /// `GifContent.html`: the legacy canvas player with its embedded GIF decoder.
    Gif,
    /// `YouTubeContent.html`: the legacy IFrame API page; it gets the video and playlist ids in its query.
    YouTube,
}

impl GeneratedPage {
    /// Every generated page, in the order they are written.
    pub const ALL: &'static [Self] = &[Self::Video, Self::Gif, Self::YouTube];

    /// The page that plays a wallpaper of `kind`; `None` for a type that is not a generated page.
    #[must_use]
    pub fn for_kind(kind: WallpaperType) -> Option<Self> {
        match kind {
            WallpaperType::Video => Some(Self::Video),
            WallpaperType::Gif => Some(Self::Gif),
            WallpaperType::YouTube => Some(Self::YouTube),
            _ => None,
        }
    }

    /// The file name in the content folder and in the page address.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Video => "VideoContent.html",
            Self::Gif => "GifContent.html",
            Self::YouTube => "YouTubeContent.html",
        }
    }

    /// The page text embedded in this binary.
    #[must_use]
    pub const fn html(self) -> &'static str {
        match self {
            Self::Video => include_str!("pages/VideoContent.html"),
            Self::Gif => include_str!("pages/GifContent.html"),
            Self::YouTube => include_str!("pages/YouTubeContent.html"),
        }
    }
}

/// Why a generated page could not be prepared.
#[derive(Debug, thiserror::Error)]
pub enum PageError {
    /// The source names no file.
    #[error("the media source is empty")]
    Empty,
    /// The source is not inside the theme folder.
    #[error("the media source is not inside the theme folder")]
    OutsideTheme,
    /// The YouTube address has no usable video or playlist id.
    #[error("the YouTube address has no usable video or playlist id")]
    NoYouTubeId,
    /// There is no cache folder to write the pages into.
    #[error("there is no cache folder for the generated pages")]
    NoCacheFolder,
    /// A page file could not be written.
    #[error("cannot write {file} into the content folder: {source}")]
    Write {
        /// The page file name.
        file: &'static str,
        /// The reason.
        source: io::Error,
    },
}

/// A path with forward slashes and without the verbatim prefix, for comparing and encoding.
fn slashes(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.strip_prefix("//?/").map_or(path.clone(), str::to_owned)
}

/// Whether a slash-separated path is rooted or names a drive.
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('/') || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// The path of `source` relative to `theme_dir`, with forward slashes. A source that is already relative is taken as it
/// is; an absolute one must be inside the theme folder. A `..` segment is refused in both.
fn relative_source(theme_dir: &Path, source: &str) -> Result<String, PageError> {
    let source = slashes(source);
    let theme = slashes(&theme_dir.to_string_lossy());
    let theme = theme.trim_end_matches('/');
    let relative = if is_absolute(&source) {
        match source.get(..theme.len()) {
            Some(head)
                if !theme.is_empty() && head.eq_ignore_ascii_case(theme) && source[theme.len()..].starts_with('/') =>
            {
                &source[theme.len()..]
            }
            _ => return Err(PageError::OutsideTheme),
        }
    } else {
        source.as_str()
    };
    let mut segments = Vec::new();
    for segment in relative
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
    {
        if segment == ".." {
            return Err(PageError::OutsideTheme);
        }
        segments.push(segment);
    }
    if segments.is_empty() {
        return Err(PageError::Empty);
    }
    Ok(segments.join("/"))
}

/// The address of the YouTube page for the YouTube `address` of a theme: the origin, the page and the `v` and `list` ids
/// the address carries (`?v=<id>&list=<id>`, either one alone too). The ids are limited to `[A-Za-z0-9_-]` and 64
/// characters by [`youtube_ids`], so they need no escaping (T-04-74).
fn youtube_url(origin: Origin, address: &str) -> Result<String, PageError> {
    let ids = youtube_ids(address).ok_or(PageError::NoYouTubeId)?;
    let mut parameters = Vec::new();
    if let Some(video) = ids.video {
        parameters.push(format!("v={video}"));
    }
    if let Some(list) = ids.list {
        parameters.push(format!("list={list}"));
    }
    Ok(format!(
        "{}{}?{}",
        origin.as_str(),
        GeneratedPage::YouTube.file_name(),
        parameters.join("&")
    ))
}

/// The https address CEF and WebView2 load for `page` to play `source`: the origin, the page and the media path relative
/// to the theme folder, percent-encoded as one query value; for the YouTube page the `source` is the theme's YouTube
/// address and the query carries its ids.
///
/// # Errors
/// [`PageError::OutsideTheme`] for a source outside `theme_dir` (or with a `..` segment), [`PageError::Empty`] for
/// a source with no file in it and [`PageError::NoYouTubeId`] for a YouTube address without a usable id.
pub fn generated_url(page: GeneratedPage, theme_dir: &Path, source: &str) -> Result<String, PageError> {
    generated_url_on(Origin::Https, page, theme_dir, source)
}

/// [`generated_url`] on `origin`.
///
/// # Errors
/// See [`generated_url`].
pub fn generated_url_on(
    origin: Origin,
    page: GeneratedPage,
    theme_dir: &Path,
    source: &str,
) -> Result<String, PageError> {
    if page == GeneratedPage::YouTube {
        return youtube_url(origin, source);
    }
    let relative = relative_source(theme_dir, source)?;
    let mut url = format!("{}{}?src=", origin.as_str(), page.file_name());
    url.extend(utf8_percent_encode(&relative, QUERY));
    Ok(url)
}

/// Sucrose's own YouTube page with the https address it is loaded as, without a server and without a port: what WKWebView
/// loads for a YouTube theme, because YouTube refuses to play in a page of `sucrose-wallpaper://` (06-CONTEXT D-57 (4),
/// 06-PROBE.md `c_webkit_youtube`). The page asks nothing of its own origin. Only [`youtube_document`] makes one, so no
/// other page, and no theme page, can be loaded this way (T-06-81).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YouTubeDocument {
    html: &'static str,
    url: String,
}

impl YouTubeDocument {
    /// The text of the page.
    #[must_use]
    pub fn html(&self) -> &'static str {
        self.html
    }

    /// The address the page is loaded as.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }
}

/// The YouTube page as a document for the theme's YouTube address `source`, with its ids in the query of its address.
///
/// # Errors
/// [`PageError::NoYouTubeId`] for an address without a usable id.
pub fn youtube_document(source: &str) -> Result<YouTubeDocument, PageError> {
    Ok(YouTubeDocument {
        html: GeneratedPage::YouTube.html(),
        url: youtube_url(Origin::Https, source)?,
    })
}

/// Makes sure `path` holds exactly `bytes`, with `rename` as the way a finished temporary file replaces it. An identical
/// file is not touched (`Ok(false)`). A different or missing one is written to a temporary file next to it and renamed
/// over it (`Ok(true)`), so a reader never sees half a page. When the rename is refused (another renderer has the
/// page open) the temporary file is removed, and if the file now holds the same bytes that is success too: two renderers
/// writing the same page at once is normal.
///
/// # Errors
/// The I/O error of the folder, the temporary file or a rename that left the file different.
pub fn ensure_file_with(
    path: &Path,
    bytes: &[u8],
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<bool> {
    if fs::read(path).is_ok_and(|current| current == bytes) {
        return Ok(false);
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, bytes)?;
    match rename(&temporary, path) {
        Ok(()) => Ok(true),
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            if fs::read(path).is_ok_and(|current| current == bytes) {
                Ok(false)
            } else {
                Err(error)
            }
        }
    }
}

/// [`ensure_file_with`] with `std::fs::rename`.
///
/// # Errors
/// See [`ensure_file_with`].
pub fn ensure_file(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    ensure_file_with(path, bytes, &|from, to| fs::rename(from, to))
}

/// Writes every generated page into `content_dir` that is missing or differs from the embedded text, and returns the
/// pages it wrote (empty when the folder was up to date). Only the embedded bytes are ever written (T-04-71).
///
/// # Errors
/// [`PageError::Write`] for the first page that could not be written.
pub fn ensure_written(content_dir: &Path) -> Result<Vec<GeneratedPage>, PageError> {
    let mut written = Vec::new();
    for page in GeneratedPage::ALL {
        let file = page.file_name();
        match ensure_file(&content_dir.join(file), page.html().as_bytes()) {
            Ok(true) => written.push(*page),
            Ok(false) => {}
            Err(source) => return Err(PageError::Write { file, source }),
        }
    }
    Ok(written)
}

/// What a web engine loads for a wallpaper of `kind` playing `source`, with the pages written into `content_dir` first:
/// the address of the generated page, or `None` when `kind` is not a generated page (the engine then loads the
/// theme's own page).
///
/// # Errors
/// A page that cannot be written or a source that is not usable.
pub fn prepare_in(
    content_dir: &Path,
    kind: WallpaperType,
    theme_dir: &Path,
    source: &str,
) -> Result<Option<String>, PageError> {
    prepare_in_on(Origin::Https, content_dir, kind, theme_dir, source)
}

/// [`prepare_in`] with the address of `origin`.
fn prepare_in_on(
    origin: Origin,
    content_dir: &Path,
    kind: WallpaperType,
    theme_dir: &Path,
    source: &str,
) -> Result<Option<String>, PageError> {
    let Some(page) = GeneratedPage::for_kind(kind) else {
        return Ok(None);
    };
    let url = generated_url_on(origin, page, theme_dir, source)?;
    ensure_written(content_dir)?;
    Ok(Some(url))
}

/// [`prepare_in`] with the content folder of this installation (`<cache_dir>/Content`, the folder the engines serve).
///
/// # Errors
/// [`PageError::NoCacheFolder`] when there is no cache folder, otherwise see [`prepare_in`].
pub fn prepare(kind: WallpaperType, theme_dir: &Path, source: &str) -> Result<Option<String>, PageError> {
    prepare_on(Origin::Https, kind, theme_dir, source)
}

/// [`prepare`] with the address of `origin`.
///
/// # Errors
/// See [`prepare`].
pub fn prepare_on(
    origin: Origin,
    kind: WallpaperType,
    theme_dir: &Path,
    source: &str,
) -> Result<Option<String>, PageError> {
    if GeneratedPage::for_kind(kind).is_none() {
        return Ok(None);
    }
    let content = sucrose_core::paths::cache_dir()
        .ok_or(PageError::NoCacheFolder)?
        .join("Content");
    prepare_in_on(origin, &content, kind, theme_dir, source)
}

/// The built-in property set the generated pages of `engine` use (PROP-05): the legacy CEF or WebView set decoded from
/// `SE/Manage/Internal.cs`, with the D-06 `volume` slider right after `muted`. A Gif or Video theme on a web engine
/// always gets this set and never its own `SucroseProperties.json`, as in the legacy app.
///
/// # Panics
/// Never for the files in this build: a test parses both, so an invalid set cannot ship.
#[must_use]
pub fn builtin_set(engine: WebEngine) -> &'static SucroseProperties {
    static CEF: OnceLock<SucroseProperties> = OnceLock::new();
    static WEBVIEW: OnceLock<SucroseProperties> = OnceLock::new();
    let (slot, text) = match engine {
        WebEngine::Cef => (&CEF, include_str!("pages/properties-cef.json")),
        WebEngine::WebView2 => (&WEBVIEW, include_str!("pages/properties-webview.json")),
    };
    slot.get_or_init(|| {
        parse_properties(text).expect("the embedded built-in property set is valid JSON (a test parses it)")
    })
}

/// The Sucrose set (PROP-05, D-06): the mute and the volume every URL wallpaper and every Web theme without its own
/// `SucroseProperties.json` gets. It is never written into the theme folder and never told to the page: the renderer applies
/// it to its own audio sessions.
///
/// # Panics
/// Never for the file in this build: a test parses it, so an invalid set cannot ship.
#[must_use]
pub fn sucrose_set() -> &'static SucroseProperties {
    static SET: OnceLock<SucroseProperties> = OnceLock::new();
    SET.get_or_init(|| {
        parse_properties(include_str!("pages/properties-sucrose.json"))
            .expect("the embedded Sucrose property set is valid JSON (a test parses it)")
    })
}

/// The values of the Sucrose set a renderer applies: the volume of the set (0 to 100) and whether it is muted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SucroseLevels {
    /// The `volume` slider, 0 to 100.
    pub volume: f64,
    /// The `muted` checkbox.
    pub muted: bool,
}

impl Default for SucroseLevels {
    /// The values of the set as shipped: full volume, not muted.
    fn default() -> Self {
        Self {
            volume: 100.0,
            muted: false,
        }
    }
}

/// The levels a Sucrose working copy (or the set itself) holds; a missing or wrongly typed control keeps its default.
#[must_use]
pub fn sucrose_levels(set: &SucroseProperties) -> SucroseLevels {
    let mut levels = SucroseLevels::default();
    for (key, control) in &set.list {
        match (key.as_str(), &control.kind) {
            ("volume", ControlKind::Slider { value, .. }) if value.is_finite() => {
                levels.volume = value.clamp(0.0, 100.0)
            }
            ("muted", ControlKind::Checkbox { value }) => levels.muted = *value,
            _ => {}
        }
    }
    levels
}

/// Takes one change of the editor (`key` and the control as JSON, as `ToRenderer::ApplyProperty` carries them) into
/// `levels`. Returns whether the key is one of the set and its value was understood; anything else changes nothing.
#[must_use]
pub fn apply_sucrose_change(levels: &mut SucroseLevels, key: &str, control_json: &str) -> bool {
    let Ok(control) = serde_json::from_str::<serde_json::Value>(control_json) else {
        return false;
    };
    let value = control.get("value");
    match key {
        "volume" => match value.and_then(serde_json::Value::as_f64) {
            Some(volume) if volume.is_finite() => {
                levels.volume = volume.clamp(0.0, 100.0);
                true
            }
            _ => false,
        },
        "muted" => match value.and_then(serde_json::Value::as_bool) {
            Some(muted) => {
                levels.muted = muted;
                true
            }
            None => false,
        },
        _ => false,
    }
}

/// The level `SucroseVolume` is told: the wallpaper volume (0..=100) while this renderer plays the sound, 0 when it does
/// not (a follower, D-02, or any renderer told `set_audio(false)`).
#[must_use]
pub fn engine_volume_level(volume: u8, audio: bool) -> u8 {
    if audio { volume.min(100) } else { 0 }
}

/// The script that hands a generated page the engine's volume level (0..=100).
#[must_use]
pub fn volume_script(level: u8) -> String {
    format!("SucroseVolume({});", level.min(100))
}

/// The page script of a WebView2 theme page (Web or URL) that applies the wallpaper volume inside the page and in every
/// frame (D-045, FLAG-04-51): its sessions belong to the shared WebView2 Runtime executable and stay at full level. Use
/// [`page_volume_shim`] for the text with a starting level.
pub const PAGE_VOLUME_SHIM: &str = include_str!("pages/PageVolume.js");

/// The placeholder of [`PAGE_VOLUME_SHIM`] that holds the starting factor.
const PAGE_VOLUME_FACTOR: &str = "__SUCROSE_PAGE_VOLUME_FACTOR__";

/// The factor (0..=1) of a level (0..=100), as the text the page scripts carry; a level above 100 counts as 100.
fn page_volume_factor(level: u8) -> String {
    let factor = f64::from(level.min(100)) / 100.0;
    format!("{factor}")
}

/// [`PAGE_VOLUME_SHIM`] with `level` (0..=100) as its starting factor: the script a document-created registration runs
/// in every new document and frame, so one that starts later begins at the current level.
#[must_use]
pub fn page_volume_shim(level: u8) -> String {
    PAGE_VOLUME_SHIM.replace(PAGE_VOLUME_FACTOR, &page_volume_factor(level))
}

/// The script that sets the page factor to `level` (0..=100) in the documents that exist; the shim passes it to every
/// child frame. A page without the shim is left alone.
#[must_use]
pub fn page_volume_script(level: u8) -> String {
    format!(
        "try{{window.__SucrosePageVolume&&window.__SucrosePageVolume.set({});}}catch(e){{}}",
        page_volume_factor(level)
    )
}

/// The script that sets whether the media loops. The Gif and Video pages answer `SucroseLoopMode(<bool>)`, as the legacy GIF
/// page does; the YouTube page answers the legacy `setLoop(<bool>)`, which it forces to false for a single video.
#[must_use]
pub fn loop_script(page: GeneratedPage, on: bool) -> String {
    match page {
        GeneratedPage::YouTube => format!("setLoop({on});"),
        GeneratedPage::Gif | GeneratedPage::Video => format!("SucroseLoopMode({on});"),
    }
}

/// The script that sets whether a playlist plays in random order: only the YouTube page has a shuffle (the legacy
/// `setShuffle(<bool>)`), so every other page gets none.
#[must_use]
pub fn shuffle_script(page: GeneratedPage, on: bool) -> Option<String> {
    matches!(page, GeneratedPage::YouTube).then(|| format!("setShuffle({on});"))
}

/// The script that fits the media to the surface by the legacy stretch name. Every page answers
/// `SucroseStretchMode('<Name>')`, as the legacy GIF page does (the YouTube page ignores it: its player fills the surface).
#[must_use]
pub fn stretch_script(_page: GeneratedPage, stretch: Stretch) -> String {
    format!("SucroseStretchMode('{}');", stretch.legacy_name())
}

/// The volume a generated page plays at, as a fraction of full scale (D-06): the engine's level (0..=100) times the
/// property's (0..=100) over 10 000, and 0 when the property `muted` is on. The pages compute the same product in
/// `SucroseApplyVolume`; this is the rule written once where it can be tested.
#[must_use]
pub fn effective_volume(engine_level: u8, property: f64, muted: bool) -> f64 {
    if muted || !property.is_finite() {
        return 0.0;
    }
    (f64::from(engine_level.min(100)) / 100.0) * (property.clamp(0.0, 100.0) / 100.0)
}

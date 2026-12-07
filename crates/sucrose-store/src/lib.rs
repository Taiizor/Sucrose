//! The Sucrose store protocol: reads of the store index, the Pattern list and each card's details from Soferity into
//! the legacy `Cache\Store` layout (STOR-01, STOR-02, FMT-05).
//!
//! The crate is platform-neutral and reads only: every request is a GET through [`sucrose_http::Client`] (platform
//! roots, https only, byte caps, SEC-01). The server address is an argument, so production passes [`SOFERITY`] and a
//! test passes its own fixture server (D-03); no setting, flag or environment variable reaches it.
//!
//! The cache files are the server's bytes under the legacy names, written to a part file and renamed, so a C# app that
//! reads the same folder sees a whole file or the previous one (FMT-05). Freshness is the legacy rule: the file's
//! modified time for the index, the folder's for a card, against the `Portal.StoreDuration` hours.

pub mod cache;
pub mod install;

use std::{
    collections::HashMap,
    fmt, fs,
    io::Read,
    net::ToSocketAddrs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, mpsc},
    thread,
    time::{Duration, SystemTime},
};

use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use sucrose_http::{Client, ErrorKind, HttpError};

pub use cache::{CacheLayout, IndexKind, sanitize_file_name};

/// The Soferity server every store read goes to in production (D-022).
pub const SOFERITY: &str = "https://sucrose.soferity.com";

/// The most bytes an index file may have (Store.json and Pattern.json are far smaller; this bounds memory).
pub const INDEX_CAP: u64 = 16 << 20;

/// The most bytes a card's `SucroseInfo.json` may have.
const INFO_CAP: u64 = 1 << 20;

/// The most bytes a card's cover may have.
const COVER_CAP: u64 = 16 << 20;

/// The most bytes a hover preview may have (the Portal's decoder reads at most the same).
pub const PREVIEW_CAP: u64 = 64 << 20;

/// How long the name lookup of the host may take before the host counts as not found.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);

/// The file name of a card's details.
const INFO_FILE: &str = "SucroseInfo.json";

/// Why an index could not be read.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The text is not an index: not JSON, no `Categories`, or a wallpaper without `Live`, `Cover` or `Source`.
    #[error("the store index is not valid: {0}")]
    Invalid(String),
    /// The file is larger than [`INDEX_CAP`].
    #[error("the store index is larger than the allowed {INDEX_CAP} bytes")]
    TooLarge,
    /// The file could not be read.
    #[error("the store index could not be read: {0}")]
    Io(#[from] std::io::Error),
}

/// The store index: categories in the order of the file (`Categories` of Store.json and Pattern.json).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreIndex {
    /// The categories, in file order.
    pub categories: Vec<CategoryEntry>,
}

/// One category of the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryEntry {
    /// The category key (also its folder name in the cache).
    pub key: String,
    /// Its wallpapers, in file order.
    pub wallpapers: Vec<WallpaperEntry>,
}

/// One wallpaper of the index, with the legacy field names `Size`, `Adult`, `Live`, `Cover`, `Source` and `Pattern`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallpaperEntry {
    /// The wallpaper key (the theme lives at `<Source>/<key>` on the server).
    pub key: String,
    /// The size of the theme in bytes; 0 when the file does not say.
    pub size: u64,
    /// Whether the theme is adult content.
    pub adult: bool,
    /// The animated preview file name.
    pub live: String,
    /// The cover image file name.
    pub cover: String,
    /// The store sub-path the theme lives under.
    pub source: String,
    /// The search keywords, when the file has them.
    pub pattern: Option<String>,
}

/// The entries of a JSON object in file order; a repeated key keeps the last value at the place of the first (as the
/// legacy dictionary read does).
struct Entries<T>(Vec<(String, T)>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Entries<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Collect<T>(std::marker::PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Collect<T> {
            type Value = Entries<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries: Vec<(String, T)> = Vec::new();
                let mut places: HashMap<String, usize> = HashMap::new();
                while let Some((key, value)) = map.next_entry::<String, T>()? {
                    match places.get(&key) {
                        Some(&place) => entries[place].1 = value,
                        None => {
                            places.insert(key.clone(), entries.len());
                            entries.push((key, value));
                        }
                    }
                }
                Ok(Entries(entries))
            }
        }

        deserializer.deserialize_map(Collect(std::marker::PhantomData))
    }
}

#[derive(Deserialize)]
struct RawStore {
    #[serde(rename = "Categories")]
    categories: Entries<RawCategory>,
}

#[derive(Deserialize)]
struct RawCategory {
    #[serde(rename = "Wallpapers", default)]
    wallpapers: Option<Entries<RawWallpaper>>,
}

#[derive(Deserialize)]
struct RawWallpaper {
    #[serde(rename = "Size", default)]
    size: Option<i64>,
    #[serde(rename = "Adult", default)]
    adult: Option<bool>,
    #[serde(rename = "Live")]
    live: String,
    #[serde(rename = "Cover")]
    cover: String,
    #[serde(rename = "Source")]
    source: String,
    #[serde(rename = "Pattern", default)]
    pattern: Option<String>,
}

/// Reads an index from its JSON text. The order of the file is kept; `Size` and `Adult` are optional (0, false); a document
/// without `Categories`, or a wallpaper without `Live`, `Cover` or `Source`, is refused (the legacy `Required` fields).
///
/// # Errors
///
/// [`StoreError::Invalid`] when the text is not an index.
pub fn parse_index(bytes: &[u8]) -> Result<StoreIndex, StoreError> {
    let raw: RawStore = serde_json::from_slice(bytes).map_err(|error| StoreError::Invalid(error.to_string()))?;
    let categories = raw
        .categories
        .0
        .into_iter()
        .map(|(key, category)| CategoryEntry {
            key,
            wallpapers: category
                .wallpapers
                .map(|wallpapers| {
                    wallpapers
                        .0
                        .into_iter()
                        .map(|(key, raw)| WallpaperEntry {
                            key,
                            size: raw.size.and_then(|size| u64::try_from(size).ok()).unwrap_or(0),
                            adult: raw.adult.unwrap_or(false),
                            live: raw.live,
                            cover: raw.cover,
                            source: raw.source,
                            pattern: raw.pattern,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    Ok(StoreIndex { categories })
}

impl StoreIndex {
    /// The wallpaper `key` of the category `category`, when the index lists it.
    #[must_use]
    pub fn find(&self, category: &str, key: &str) -> Option<&WallpaperEntry> {
        self.categories
            .iter()
            .find(|entry| entry.key == category)?
            .wallpapers
            .iter()
            .find(|wallpaper| wallpaper.key == key)
    }
}

/// Reads and parses the index file at `path`; a file of more than [`INDEX_CAP`] bytes is refused before it is read whole.
///
/// # Errors
///
/// A [`StoreError`].
pub fn read_index(path: &Path) -> Result<StoreIndex, StoreError> {
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(INDEX_CAP + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > INDEX_CAP {
        return Err(StoreError::TooLarge);
    }
    parse_index(&bytes)
}

/// How the store page is to look (D-37): the index is there, the Soferity host cannot be reached, or the read failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The index was read.
    Full,
    /// The Soferity host name does not resolve or the network cannot be reached.
    Broken,
    /// The server answered with an error or its answer was not an index.
    Unknown,
}

/// The stage a failed request means: an unreachable host is [`Stage::Broken`], anything else [`Stage::Unknown`] (D-37).
#[must_use]
pub fn classify(error: &HttpError) -> Stage {
    match error.kind() {
        ErrorKind::Unreachable => Stage::Broken,
        _ => Stage::Unknown,
    }
}

/// What [`fetch_index`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexOutcome {
    /// The stage the store page shows.
    pub stage: Stage,
    /// The index file to read: Pattern when it is valid, else Store; `None` unless the stage is Full.
    pub shown: Option<IndexKind>,
    /// Whether any request was made (also one that failed).
    pub fetched: bool,
}

/// What [`fetch_card`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardOutcome {
    /// Whether the card's files were requested (false: the folder was fresh and used as it is).
    pub fetched: bool,
}

/// Whether the host of `base` resolves to an address. Nothing is sent to it. The lookup runs on a thread of its own and
/// is given up after [`RESOLVE_TIMEOUT`], which counts as not found.
fn host_resolves(base: &str) -> bool {
    let (secure, rest) = match base.strip_prefix("https://") {
        Some(rest) => (true, rest),
        None => (false, base.strip_prefix("http://").unwrap_or(base)),
    };
    let authority = rest.split('/').next().unwrap_or_default().to_owned();
    if authority.is_empty() {
        return false;
    }
    // A port is given after the last colon of a host name, or after the closing bracket of an IPv6 literal.
    let has_port = if authority.starts_with('[') {
        authority.contains("]:")
    } else {
        authority.contains(':')
    };
    let address = if has_port {
        authority
    } else {
        format!("{authority}:{}", if secure { 443 } else { 80 })
    };
    let (sender, receiver) = mpsc::sync_channel(1);
    let spawned = thread::Builder::new().name("store-resolve".to_owned()).spawn(move || {
        let found = address
            .to_socket_addrs()
            .is_ok_and(|mut addresses| addresses.next().is_some());
        let _ = sender.send(found);
    });
    if spawned.is_err() {
        return false;
    }
    receiver.recv_timeout(RESOLVE_TIMEOUT).unwrap_or(false)
}

/// Spaces in a store path are sent as `%20` and nothing else is encoded (the legacy `EncodeSpacesOnly`).
fn encode_spaces(path: &str) -> String {
    path.replace(' ', "%20")
}

/// Whether a part of an address is plain: no `..` segment, no backslash and no control character, so it cannot step out
/// of the folder the store gives it.
fn plain_url_part(part: &str) -> bool {
    !part.is_empty()
        && !part.contains('\\')
        && !part.chars().any(char::is_control)
        && part.split('/').all(|segment| segment != "..")
}

/// Reads one index through the cache: a fresh, valid file is used with no request; anything else is deleted and
/// downloaded again. An unparsable download is deleted.
fn ensure_index(
    client: &Client,
    base: &str,
    layout: &CacheLayout,
    kind: IndexKind,
    hours: u8,
    now: SystemTime,
    fetched: &mut bool,
) -> Result<(), Stage> {
    let file = layout.index_file(kind);
    if let Ok(metadata) = fs::metadata(&file) {
        let fresh = metadata
            .modified()
            .is_ok_and(|modified| cache::is_fresh(modified, now, hours));
        if fresh && read_index(&file).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&file);
    }
    let url = match kind {
        IndexKind::Store => format!("{base}/Store/src/Store.json"),
        IndexKind::Pattern => format!("{base}/v8/Kernel/Pattern"),
    };
    *fetched = true;
    let never = AtomicBool::new(false);
    client
        .download_to(&url, &file, INDEX_CAP, &never, &mut |_, _| {})
        .map_err(|error| {
            tracing::debug!(%error, ?kind, "the store index could not be downloaded");
            classify(&error)
        })?;
    if let Err(error) = read_index(&file) {
        tracing::debug!(%error, ?kind, "the downloaded store index is not valid");
        let _ = fs::remove_file(&file);
        return Err(Stage::Unknown);
    }
    Ok(())
}

/// The legacy store page's stage: the Soferity host name is resolved first (nothing is sent; a name that does not
/// resolve is Broken even with a fresh cache), then `Store.json` is read through the cache and, when that works,
/// `Pattern.json`, which is shown instead when it is valid. `hours` is `Portal.StoreDuration`.
#[must_use]
pub fn fetch_index(client: &Client, base: &str, layout: &CacheLayout, hours: u8, now: SystemTime) -> IndexOutcome {
    if !host_resolves(base) {
        return IndexOutcome {
            stage: Stage::Broken,
            shown: None,
            fetched: false,
        };
    }
    let mut fetched = false;
    if fs::create_dir_all(layout.store_dir()).is_err() {
        return IndexOutcome {
            stage: Stage::Unknown,
            shown: None,
            fetched,
        };
    }
    if let Err(stage) = ensure_index(client, base, layout, IndexKind::Store, hours, now, &mut fetched) {
        return IndexOutcome {
            stage,
            shown: None,
            fetched,
        };
    }
    let shown = match ensure_index(client, base, layout, IndexKind::Pattern, hours, now, &mut fetched) {
        Ok(()) => IndexKind::Pattern,
        Err(_) => IndexKind::Store,
    };
    IndexOutcome {
        stage: Stage::Full,
        shown: Some(shown),
        fetched,
    }
}

/// Fills one card's folder (`SucroseInfo.json` and the cover, from `<base>/Store/<Source>/<Key>/`) unless the folder is
/// fresh and holds both: then it is used as it is. A name that could leave the store cache, or a cover name with a
/// separator or `..`, is refused before any request ([`Stage::Unknown`]). When a file cannot be fetched neither stays, so
/// a card is whole or absent.
///
/// # Errors
///
/// The [`Stage`] a failed card means.
pub fn fetch_card(
    client: &Client,
    base: &str,
    layout: &CacheLayout,
    category: &str,
    wallpaper: &WallpaperEntry,
    hours: u8,
    now: SystemTime,
) -> Result<CardOutcome, Stage> {
    let dir = layout.card_dir(category, &wallpaper.key).ok_or(Stage::Unknown)?;
    if !cache::is_plain_name(&wallpaper.cover) || !plain_url_part(&wallpaper.source) || !plain_url_part(&wallpaper.key)
    {
        tracing::debug!("a store card names a path it must not, so it is not fetched");
        return Err(Stage::Unknown);
    }
    let info = dir.join(INFO_FILE);
    let cover = dir.join(&wallpaper.cover);
    if dir.is_dir() {
        if info.is_file() && cover.is_file() {
            let fresh = fs::metadata(&dir)
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|modified| cache::is_fresh(modified, now, hours));
            if fresh {
                return Ok(CardOutcome { fetched: false });
            }
        }
        let _ = fs::remove_file(&info);
        let _ = fs::remove_file(&cover);
    } else if fs::create_dir_all(&dir).is_err() {
        return Err(Stage::Unknown);
    }
    let root = format!("{base}/Store/{}/{}", wallpaper.source, wallpaper.key);
    let never = AtomicBool::new(false);
    let get = |name: &str, dest: &Path, cap: u64| {
        let url = encode_spaces(&format!("{root}/{name}"));
        client
            .download_to(&url, dest, cap, &never, &mut |_, _| {})
            .map_err(|error| {
                tracing::debug!(%error, "a store card file could not be downloaded");
                classify(&error)
            })
    };
    let result = get(INFO_FILE, &info, INFO_CAP).and_then(|()| get(&wallpaper.cover, &cover, COVER_CAP));
    if let Err(stage) = result {
        let _ = fs::remove_file(&info);
        let _ = fs::remove_file(&cover);
        return Err(stage);
    }
    Ok(CardOutcome { fetched: true })
}

/// Makes the hover preview of one wallpaper available (`<base>/Store/<Source>/<Key>/<Live>`) as the file
/// `Temporary/Preview-<category>-<key>-<live>` of the store cache, each part with the characters of a file name that are not
/// allowed removed. A file that is younger than `hours` is used as it is, without a request; an older one is fetched again. A
/// body over [`PREVIEW_CAP`] is refused and leaves no file. Names that could leave the cache or the server folder (a category,
/// key, source or `Live` with a separator or `..`) are refused before any request ([`Stage::Unknown`]).
///
/// # Errors
///
/// The [`Stage`] a failed preview means.
pub fn fetch_preview(
    client: &Client,
    base: &str,
    layout: &CacheLayout,
    category: &str,
    wallpaper: &WallpaperEntry,
    hours: u8,
    now: SystemTime,
) -> Result<PathBuf, Stage> {
    if !cache::is_plain_name(category)
        || !cache::is_plain_name(&wallpaper.live)
        || !plain_url_part(&wallpaper.source)
        || !plain_url_part(&wallpaper.key)
    {
        tracing::debug!("a store preview names a path it must not, so it is not fetched");
        return Err(Stage::Unknown);
    }
    let file = layout
        .preview_file(category, &wallpaper.key, &wallpaper.live)
        .ok_or(Stage::Unknown)?;
    let temporary = layout.temporary_dir();
    if let Ok(metadata) = fs::metadata(&file) {
        let fresh = metadata.is_file()
            && metadata
                .modified()
                .is_ok_and(|modified| cache::is_fresh(modified, now, hours));
        if fresh {
            return Ok(file);
        }
        let _ = fs::remove_file(&file);
    }
    fs::create_dir_all(&temporary).map_err(|_| Stage::Unknown)?;
    let url = encode_spaces(&format!(
        "{base}/Store/{}/{}/{}",
        wallpaper.source, wallpaper.key, wallpaper.live
    ));
    let never = AtomicBool::new(false);
    client
        .download_to(&url, &file, PREVIEW_CAP, &never, &mut |_, _| {})
        .map_err(|error| {
            tracing::debug!(%error, "a store preview could not be downloaded");
            classify(&error)
        })?;
    Ok(file)
}

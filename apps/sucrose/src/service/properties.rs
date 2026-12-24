//! The service's property host: the only writer of property files (Pattern 6, PROP-02, D-20).
//!
//! The Portal's editor asks to open a theme's properties and sends one change at a time; the host keeps the document in
//! memory, checks every change against it and saves it as the Rust-owned working copy
//! (`<data_dir>/Properties/<Theme><Type>`). The theme folder's own file and the C# app's
//! `Cache\Properties` are never written (D-20). The host does no process or socket work, so every rule
//! here is tested without a renderer: the service only passes the clock and routes the answers.

use std::{
    collections::HashMap,
    fs,
    io::{self, Write as _},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use sucrose_core::{
    properties::{
        Control, ControlKind, PROPERTIES_FILE, PropertiesError, SucroseProperties, parse_properties, properties_text,
        read_properties,
    },
    theme::WallpaperType,
};
use sucrose_engine::EngineId;
use sucrose_engine_web::{args::WebEngine, js::filedropdown_files, pages};
use sucrose_ipc::{
    blob::BLOB_MAX,
    portal::{MAX_PROPERTY_CONTROL, PropertyFileOutcome},
};

/// The most often a working copy is written while the user keeps changing it (a drag sends a change every 50 ms).
pub const WRITE_INTERVAL: Duration = Duration::from_millis(300);

/// The kind of a web theme's own property file: the working copy is `<Theme>Base`.
pub const BASE: &str = "Base";

/// Which property set a wallpaper has, named as the legacy app names its caches (`<Theme><Type>`, D-20, engines.md §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertiesKind {
    /// A Web theme's own `SucroseProperties.json`.
    Base,
    /// The built-in set of the generated pages on WebView2 (Gif, Video and YouTube themes).
    WebView,
    /// The built-in set of the generated pages on CEF (Gif, Video and YouTube themes).
    CefSharp,
    /// The set of a Gif or Video theme on mpv: the theme's own file, else the built-in mpv set (raw mpv property names).
    MpvPlayer,
    /// The set of a Gif or Video theme on libVLC: the theme's own file, else the built-in VLC set (PROP-05, D-06).
    VlcPlayer,
    /// Sucrose's own mute and volume (D-06) for a URL wallpaper and a Web theme without its own file: the renderer applies it
    /// to its audio sessions, the page is never told.
    Sucrose,
}

impl PropertiesKind {
    /// Every kind, for what has to find all the working copies of a theme.
    pub const ALL: [Self; 6] = [
        Self::Base,
        Self::WebView,
        Self::CefSharp,
        Self::MpvPlayer,
        Self::VlcPlayer,
        Self::Sucrose,
    ];

    /// The legacy type name that ends the working copy's file name.
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Base => BASE,
            Self::WebView => "WebView",
            Self::CefSharp => "CefSharp",
            Self::MpvPlayer => "MpvPlayer",
            Self::VlcPlayer => "VlcPlayer",
            Self::Sucrose => "Sucrose",
        }
    }
}

/// Which working copy a wallpaper of `wallpaper` on `engine` has (engines.md §7, services.md §6): a Web theme with its own
/// file uses `Base` on either web engine; a Gif, Video or YouTube theme uses `WebView` on WebView2 and `CefSharp` on CEF,
/// from that engine's built-in set (the theme's own file is ignored for them, as in the legacy app); a Gif or Video theme on
/// mpv uses `MpvPlayer` and one on libVLC `VlcPlayer`. A Web theme without its file and a URL wallpaper on a web engine have Sucrose's own mute and
/// volume (`Sucrose`, D-06); the built-in GIF renderer and every other engine have none here.
#[must_use]
pub fn kind_for(wallpaper: WallpaperType, engine: EngineId, theme_dir: &Path) -> Option<PropertiesKind> {
    match (wallpaper, engine) {
        (WallpaperType::Web, EngineId::Cef | EngineId::OsWebView) => {
            Some(if theme_dir.join(PROPERTIES_FILE).is_file() {
                PropertiesKind::Base
            } else {
                PropertiesKind::Sucrose
            })
        }
        (WallpaperType::Url, EngineId::Cef | EngineId::OsWebView) => Some(PropertiesKind::Sucrose),
        (WallpaperType::Gif | WallpaperType::Video, EngineId::Mpv) => Some(PropertiesKind::MpvPlayer),
        (WallpaperType::Gif | WallpaperType::Video, EngineId::Vlc) => Some(PropertiesKind::VlcPlayer),
        (WallpaperType::Gif | WallpaperType::Video | WallpaperType::YouTube, EngineId::Cef) => {
            Some(PropertiesKind::CefSharp)
        }
        (WallpaperType::Gif | WallpaperType::Video | WallpaperType::YouTube, EngineId::OsWebView) => {
            Some(PropertiesKind::WebView)
        }
        _ => None,
    }
}

/// The set a working copy of `kind` starts from: the theme's own file for `Base`, the engine's built-in set for the web
/// engines, and for mpv and libVLC the theme's own file when it has one (it overrides the built-in set, D-06) else the
/// engine's built-in set.
///
/// # Errors
/// The read error of a `Base` theme's file.
pub fn source_for(kind: PropertiesKind, theme_dir: &Path) -> Result<SucroseProperties, PropertiesError> {
    match kind {
        PropertiesKind::Base => read_properties(&theme_dir.join(PROPERTIES_FILE)),
        PropertiesKind::WebView => Ok(pages::builtin_set(WebEngine::WebView2).clone()),
        PropertiesKind::CefSharp => Ok(pages::builtin_set(WebEngine::Cef).clone()),
        PropertiesKind::Sucrose => Ok(pages::sucrose_set().clone()),
        PropertiesKind::MpvPlayer => match read_properties(&theme_dir.join(PROPERTIES_FILE)) {
            Err(PropertiesError::Missing(_)) => Ok(sucrose_engine_mpv::properties::builtin_set().clone()),
            other => other,
        },
        PropertiesKind::VlcPlayer => match read_properties(&theme_dir.join(PROPERTIES_FILE)) {
            Err(PropertiesError::Missing(_)) => Ok(sucrose_engine_vlc::properties::builtin_set().clone()),
            other => other,
        },
    }
}

/// The bytes a working copy of `kind` starts from: the theme's own file as it is (a copy is the same bytes), or the text of
/// the engine's built-in set. A file that cannot be read or parsed is an error; the file is only read.
fn source_bytes(kind: PropertiesKind, theme_dir: &Path) -> Result<Vec<u8>, OpenError> {
    let own_file = || -> Result<Vec<u8>, PropertiesError> {
        let path = theme_dir.join(PROPERTIES_FILE);
        read_properties(&path)?;
        fs::read(&path).map_err(|source| PropertiesError::Unreadable { path, source })
    };
    let from_file = match kind {
        PropertiesKind::Base => Some(own_file()),
        PropertiesKind::MpvPlayer | PropertiesKind::VlcPlayer => match own_file() {
            Err(PropertiesError::Missing(_)) => None,
            other => Some(other),
        },
        _ => None,
    };
    match from_file {
        Some(Ok(bytes)) => Ok(bytes),
        Some(Err(PropertiesError::Missing(_))) => Err(OpenError::NoProperties),
        Some(Err(_)) => Err(OpenError::Unreadable),
        None => {
            let set = source_for(kind, theme_dir).map_err(|_| OpenError::Unreadable)?;
            properties_text(&set)
                .map(String::into_bytes)
                .map_err(|_| OpenError::Unreadable)
        }
    }
}

/// A document made again from its source (Restore Default, Delete Copy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recreated {
    /// The new document for the editor.
    pub opened: Opened,
    /// Every control that has a value, as `(key, control JSON)`: a running wallpaper gets each as a live change.
    pub controls: Vec<(String, String)>,
}

/// Where a filedropdown's files live and which files it accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTarget {
    theme_dir: PathBuf,
    /// The control's `folder`: a relative path inside the theme folder.
    folder: String,
    /// The control's `filter` (`*.a|*.b`; `*` is every file).
    filter: String,
}

impl FileTarget {
    /// The files the control lists now.
    #[must_use]
    pub fn list(&self) -> Vec<String> {
        filedropdown_files(&self.theme_dir, &self.folder, &self.filter)
    }

    /// Whether the control accepts a file of this name.
    #[must_use]
    pub fn accepts(&self, name: &str) -> bool {
        let patterns: Vec<&str> = self
            .filter
            .split('|')
            .map(str::trim)
            .filter(|pattern| !pattern.is_empty())
            .collect();
        if patterns.iter().any(|pattern| matches!(*pattern, "*" | "*.*")) {
            return true;
        }
        let lower = name.to_lowercase();
        patterns
            .iter()
            .map(|pattern| pattern.replace('*', "").to_lowercase())
            .filter(|extension| !extension.is_empty())
            .any(|extension| lower.ends_with(&extension))
    }

    /// The folder inside the theme, created when it is missing; it must stay inside the theme folder after links are
    /// resolved (T-04-117).
    fn directory(&self) -> Option<PathBuf> {
        let wanted = self.theme_dir.join(&self.folder);
        fs::create_dir_all(&wanted).ok()?;
        let root = fs::canonicalize(&self.theme_dir).ok()?;
        let dir = fs::canonicalize(&wanted).ok()?;
        dir.starts_with(&root).then_some(dir)
    }
}

/// How a failed file operation is told to the user: a lock is "in use", anything else the user cannot do is "access".
fn failure(error: &io::Error) -> PropertyFileOutcome {
    if sucrose_platform::file_in_use(error) {
        PropertyFileOutcome::InUse
    } else {
        PropertyFileOutcome::AccessDenied
    }
}

/// Copies the file the user picked into the control's folder, as the legacy editor does: the file must exist and be
/// readable and writable (access), and no other process may hold it (lock). An existing file of the same name is
/// replaced; a file picked from the folder itself is already in place. Returns the file's name.
///
/// # Errors
/// The outcome to tell the user; nothing is changed then.
pub fn add_file(target: &FileTarget, source: &Path) -> Result<String, PropertyFileOutcome> {
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| plain_name(name) && target.accepts(name))
        .ok_or(PropertyFileOutcome::Refused)?;
    let metadata = fs::metadata(source).map_err(|error| failure(&error))?;
    if !metadata.is_file() {
        return Err(PropertyFileOutcome::AccessDenied);
    }
    fs::File::open(source).map_err(|error| failure(&error))?;
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(source)
        .map_err(|error| failure(&error))?;
    let dir = target.directory().ok_or(PropertyFileOutcome::Refused)?;
    let destination = dir.join(name);
    if destination.is_dir() {
        return Err(PropertyFileOutcome::Refused);
    }
    if fs::canonicalize(&destination).ok() == fs::canonicalize(source).ok() && destination.exists() {
        return Ok(name.to_owned());
    }
    let temporary = temporary_path(&destination, "sucrose-copy");
    let copied = fs::copy(source, &temporary).and_then(|_| rename_over(&temporary, &destination));
    if let Err(error) = copied {
        let _ = fs::remove_file(&temporary);
        return Err(failure(&error));
    }
    Ok(name.to_owned())
}

/// Removes `name` from the control's folder; only a file the control lists can be removed.
///
/// # Errors
/// The outcome to tell the user.
pub fn delete_file(target: &FileTarget, name: &str) -> Result<(), PropertyFileOutcome> {
    if !plain_name(name) || !target.list().iter().any(|listed| listed == name) {
        return Err(PropertyFileOutcome::Refused);
    }
    let dir = target.directory().ok_or(PropertyFileOutcome::Refused)?;
    match fs::remove_file(dir.join(name)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failure(&error)),
    }
}

/// The value a filedropdown holds after `deleted` left its list: the value stays unless it was the deleted file, then the
/// file before it in the list `before` (the first when it was the first), as the legacy editor selects; an empty list
/// leaves an empty value.
#[must_use]
pub fn value_after_delete(current: &str, deleted: &str, before: &[String], after: &[String]) -> String {
    if current != deleted {
        return current.to_owned();
    }
    let index = before.iter().position(|name| name == deleted).unwrap_or(0);
    after
        .get(index.saturating_sub(1))
        .or_else(|| after.first())
        .cloned()
        .unwrap_or_default()
}

/// Where the working copy of theme folder `folder` of `kind` is in `dir` (`<data_dir>/Properties`); `None` for a folder
/// name that is not one plain name.
#[must_use]
pub fn copy_path(dir: &Path, folder: &str, kind: PropertiesKind) -> Option<PathBuf> {
    plain_name(folder).then(|| dir.join(working_copy_name(folder, kind.suffix())))
}

/// The name of a working copy: the theme folder and the kind, as the C# app names its caches.
#[must_use]
pub fn working_copy_name(folder: &str, kind: &str) -> String {
    format!("{folder}{kind}")
}

/// Whether `folder` is one plain name that cannot leave the Properties folder: no separator, no drive
/// prefix, no `.`/`..`, not empty.
fn plain_name(folder: &str) -> bool {
    let mut parts = Path::new(folder).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None))
        && !folder.contains(['/', '\\', ':'])
        && folder.len() <= sucrose_ipc::portal::MAX_PROPERTY_NAME
}

/// Whether a file of the C# cache is a delta (`<guid>.<Theme><Type>`: the per-library overrides), which D-20 does not
/// import.
#[must_use]
pub fn is_delta(name: &str) -> bool {
    let Some((head, _)) = name.split_once('.') else {
        return false;
    };
    head.len() == 36
        && head.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// D-20: copies every file of the C# cache `from` that is not a delta into `to`, with the same name, once. Nothing
/// happens when `to` exists already (the import ran, or the user has working copies) or when `from` does not exist.
/// `from` is only read. The files are copied into a staging folder that is renamed to `to` at the end, so a
/// crash in the middle leaves no half import behind. Returns how many files were copied.
///
/// # Errors
/// The I/O error that stopped the copy; the staging folder is removed then.
pub fn ensure_imported(from: Option<&Path>, to: &Path) -> io::Result<usize> {
    // The service imports once before its first wallpaper and the property worker asks again: one at a time, so the
    // second finds the folder renamed into place and does nothing.
    static IMPORTING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one_at_a_time = IMPORTING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(from) = from.filter(|from| from.is_dir()) else {
        return Ok(0);
    };
    if to.exists() {
        return Ok(0);
    }
    let mut staging = to.as_os_str().to_owned();
    staging.push(".importing");
    let staging = PathBuf::from(staging);
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    let copy = || -> io::Result<usize> {
        let mut copied = 0;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(text) = name.to_str() else {
                continue;
            };
            if is_delta(text) || !entry.file_type()?.is_file() {
                continue;
            }
            fs::copy(entry.path(), staging.join(&name))?;
            copied += 1;
        }
        fs::rename(&staging, to)?;
        Ok(copied)
    };
    copy().inspect_err(|_| {
        let _ = fs::remove_dir_all(&staging);
    })
}

/// A temporary sibling of `path` that no earlier write used: on Windows a scanner or indexer can still hold the name of
/// a file that was just renamed away, so reusing it makes the next create fail with a sharing violation.
fn temporary_path(path: &Path, extension: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(
        ".{}-{}.{extension}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(temporary)
}

/// Renames `from` over `to`, trying again for a moment when another process holds `to` open (an access denied, sharing
/// or lock violation on Windows) so a scanner that looks at the file does not fail the write.
fn rename_over(from: &Path, to: &Path) -> io::Result<()> {
    const TRIES: u32 = 8;
    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Err(error) if attempt < TRIES && is_transient_lock(&error) => {
                thread::sleep(Duration::from_millis(10 * u64::from(attempt)));
                attempt += 1;
            }
            result => return result,
        }
    }
}

/// Whether `error` is a lock another process releases soon: Windows access denied (5), sharing violation (32) or lock
/// violation (33). Other systems never report these as transient.
fn is_transient_lock(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Writes `text` to `path` through a temporary file in the same folder: written, synced, then renamed over the target, so
/// a crash leaves the old file or the new one, never half of one.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = temporary_path(path, "tmp");
    let written = (|| -> io::Result<()> {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        rename_over(&temporary, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// Why a theme's properties could not be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// The theme has no properties file, or its list is empty.
    NoProperties,
    /// The file or the working copy cannot be read, or the document is bigger than a blob.
    Unreadable,
}

/// A document the editor can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// The working copy as its JSON text.
    pub bytes: Vec<u8>,
    /// The id of the blob that carries it.
    pub blob_id: u32,
}

/// Why a change was refused; nothing changes then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The theme's properties are not open.
    NotOpen,
    /// A request text is too long, or the folder is not a plain name.
    TooLong,
    /// The control is not a JSON object of a control.
    Malformed,
    /// The working copy has no such key.
    UnknownKey,
    /// The control has another type than the one in the working copy.
    WrongType,
    /// A label, a button or a type this build does not know has no value to change.
    NotEditable,
    /// The value cannot be a value of this control (a dropdown index outside its list).
    OutOfRange,
}

struct Open {
    kind: PropertiesKind,
    copy: PathBuf,
    /// The theme's folder: a filedropdown lists its files from here.
    theme_dir: PathBuf,
    properties: SucroseProperties,
    /// The instant the next write is due; set by the first change after a write and not moved by later ones, so a
    /// drag writes every [`WRITE_INTERVAL`].
    due: Option<Instant>,
    /// Whether the document has changes the working copy does not hold yet.
    dirty: bool,
}

/// The property documents the Portal has open, and the working copies they save to.
pub struct PropertiesHost {
    /// `<data_dir>/Properties`, or `None` when the OS reports no data folder.
    dir: Option<PathBuf>,
    open: HashMap<String, Open>,
    next_blob: u32,
}

impl PropertiesHost {
    /// A host that saves into `dir`.
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            open: HashMap::new(),
            next_blob: 0,
        }
    }

    /// Opens the properties of the theme in library folder `folder` as `kind`, whose source is [`source_for`].
    /// The working copy is read when there is one (the user's values, also a C# copy imported by D-20), its source
    /// otherwise; opening writes nothing. A document that is open already is returned as it is in memory.
    ///
    /// # Errors
    /// [`OpenError`] when there is nothing to edit or it cannot be read.
    pub fn open(&mut self, folder: &str, kind: PropertiesKind, theme_dir: &Path) -> Result<Opened, OpenError> {
        let dir = self.dir.clone().ok_or(OpenError::Unreadable)?;
        let copy = copy_path(&dir, folder, kind).ok_or(OpenError::Unreadable)?;
        // The theme's engine changed since it was opened (another set): the old document is saved and left.
        if self.open.get(folder).is_some_and(|document| document.kind != kind) {
            let _ = self.close(folder);
        }
        if !self.open.contains_key(folder) {
            let properties = match read_properties(&copy) {
                Ok(properties) => properties,
                Err(PropertiesError::Missing(_)) => source_for(kind, theme_dir).map_err(|error| match error {
                    PropertiesError::Missing(_) => OpenError::NoProperties,
                    _ => OpenError::Unreadable,
                })?,
                // An unreadable copy is never replaced by the theme's file: it may be the user's, and the next save
                // would overwrite it.
                Err(_) => return Err(OpenError::Unreadable),
            };
            if properties.list.is_empty() {
                return Err(OpenError::NoProperties);
            }
            self.open.insert(
                folder.to_owned(),
                Open {
                    kind,
                    copy,
                    theme_dir: theme_dir.to_owned(),
                    properties,
                    due: None,
                    dirty: false,
                },
            );
        }
        self.serve(folder)
    }

    /// The document of the open `folder` as the editor gets it, in a new blob.
    fn serve(&mut self, folder: &str) -> Result<Opened, OpenError> {
        let document = self.open.get(folder).ok_or(OpenError::Unreadable)?;
        let bytes = properties_text(&with_listed_files(&document.properties, &document.theme_dir))
            .map_err(|_| OpenError::Unreadable)?
            .into_bytes();
        if bytes.len() > BLOB_MAX {
            self.open.remove(folder);
            return Err(OpenError::Unreadable);
        }
        self.next_blob = self.next_blob.wrapping_add(1);
        Ok(Opened {
            bytes,
            blob_id: self.next_blob,
        })
    }

    /// Refresh Interface: what changed is written, then the working copy is read again and served, so the editor shows
    /// what the file holds (also what another writer put there). A write that fails keeps the document in memory.
    ///
    /// # Errors
    /// [`OpenError`] as for [`Self::open`].
    pub fn refresh(&mut self, folder: &str, kind: PropertiesKind, theme_dir: &Path) -> Result<Opened, OpenError> {
        if self.open.get(folder).is_some_and(|document| document.kind == kind) && self.write(folder).is_ok() {
            self.open.remove(folder);
        }
        self.open(folder, kind, theme_dir)
    }

    /// Restore Default: the working copy is replaced at once by its source (the theme's own file byte for byte, or the
    /// built-in set of its kind), whatever the user changed is gone, and the document is served again. Doing it twice
    /// leaves the same bytes as once. Only the Rust working copy is written (D-20).
    ///
    /// # Errors
    /// [`OpenError`]; the working copy is left as it was when its source cannot be read.
    pub fn restore(&mut self, folder: &str, kind: PropertiesKind, theme_dir: &Path) -> Result<Recreated, OpenError> {
        self.create_copy(folder, kind, theme_dir)
    }

    /// Delete Copy: the document is forgotten without a write, the working copy file is deleted and created again from
    /// its source, and the new document is served. A theme that has no copy only gets one. The source file and the C#
    /// copy are never touched.
    ///
    /// # Errors
    /// [`OpenError`]; `Unreadable` also when the old copy cannot be deleted.
    pub fn delete_copy(
        &mut self,
        folder: &str,
        kind: PropertiesKind,
        theme_dir: &Path,
    ) -> Result<Recreated, OpenError> {
        let dir = self.dir.clone().ok_or(OpenError::Unreadable)?;
        let copy = copy_path(&dir, folder, kind).ok_or(OpenError::Unreadable)?;
        // The source is read first: a theme whose source is unreadable keeps the user's copy.
        source_bytes(kind, theme_dir)?;
        self.open.remove(folder);
        match fs::remove_file(&copy) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(OpenError::Unreadable),
        }
        self.create_copy(folder, kind, theme_dir)
    }

    /// Writes the source of `kind` as the working copy of `folder`, makes it the open document and serves it.
    fn create_copy(&mut self, folder: &str, kind: PropertiesKind, theme_dir: &Path) -> Result<Recreated, OpenError> {
        let dir = self.dir.clone().ok_or(OpenError::Unreadable)?;
        let copy = copy_path(&dir, folder, kind).ok_or(OpenError::Unreadable)?;
        let bytes = source_bytes(kind, theme_dir)?;
        write_atomic(&copy, &bytes).map_err(|_| OpenError::Unreadable)?;
        let properties = read_properties(&copy).map_err(|_| OpenError::Unreadable)?;
        if properties.list.is_empty() {
            return Err(OpenError::NoProperties);
        }
        let controls = properties
            .list
            .iter()
            .filter(|(_, control)| {
                !matches!(
                    control.kind,
                    ControlKind::Label { .. } | ControlKind::Button { .. } | ControlKind::Unknown { .. }
                )
            })
            .filter_map(|(key, control)| {
                serde_json::to_string(&control.to_json_value())
                    .ok()
                    .map(|text| (key.clone(), text))
            })
            .collect();
        self.open.insert(
            folder.to_owned(),
            Open {
                kind,
                copy,
                theme_dir: theme_dir.to_owned(),
                properties,
                due: None,
                dirty: false,
            },
        );
        Ok(Recreated {
            opened: self.serve(folder)?,
            controls,
        })
    }

    /// Where the files of the filedropdown `key` of the open `folder` live, or `None` when the properties are not open,
    /// the key is no filedropdown or its folder is not a relative path inside the theme folder.
    #[must_use]
    pub fn file_target(&self, folder: &str, key: &str) -> Option<FileTarget> {
        let document = self.open.get(folder)?;
        let (_, control) = document.properties.list.iter().find(|(name, _)| name == key)?;
        let ControlKind::Filedropdown {
            folder: files_folder,
            filter,
            ..
        } = &control.kind
        else {
            return None;
        };
        let relative = Path::new(files_folder);
        let inside = !files_folder.trim().is_empty()
            && relative
                .components()
                .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        inside.then(|| FileTarget {
            theme_dir: document.theme_dir.clone(),
            folder: files_folder.clone(),
            filter: filter.clone(),
        })
    }

    /// The filedropdown `key` holds `name` as its value now (a file was added or the old value was deleted): the working
    /// copy is written by the timer as for any change. Returns the control as the renderers get it.
    pub fn file_chosen(&mut self, folder: &str, key: &str, name: &str, now: Instant) -> Option<String> {
        let document = self.open.get_mut(folder)?;
        let (_, control) = document.properties.list.iter_mut().find(|(stored, _)| stored == key)?;
        let ControlKind::Filedropdown { value, .. } = &mut control.kind else {
            return None;
        };
        name.clone_into(value);
        let text = serde_json::to_string(&control.to_json_value()).ok()?;
        document.dirty = true;
        document.due.get_or_insert(now + WRITE_INTERVAL);
        Some(text)
    }

    /// The value of the filedropdown `key`, if it is one.
    #[must_use]
    pub fn file_value(&self, folder: &str, key: &str) -> Option<String> {
        let document = self.open.get(folder)?;
        document
            .properties
            .list
            .iter()
            .find_map(|(name, control)| match &control.kind {
                ControlKind::Filedropdown { value, .. } if name == key => Some(value.clone()),
                _ => None,
            })
    }

    /// Whether the properties of `folder` are open.
    #[cfg(test)]
    fn is_open(&self, folder: &str) -> bool {
        self.open.contains_key(folder)
    }

    /// Applies one change of the editor: `control_json` is the control object as the editor holds it. Only its value is
    /// taken: the type, the bounds, the texts and the items stay what the working copy says, and a number is held
    /// inside its bounds. Returns the control as it is now (the legacy JSON object text), which is what the renderers
    /// get. The write is due `WRITE_INTERVAL` after the first change that follows a write.
    ///
    /// # Errors
    /// [`Refusal`]; the document is untouched then.
    pub fn change(&mut self, folder: &str, key: &str, control_json: &str, now: Instant) -> Result<String, Refusal> {
        if control_json.len() > MAX_PROPERTY_CONTROL
            || key.len() > sucrose_ipc::portal::MAX_PROPERTY_NAME
            || !plain_name(folder)
        {
            return Err(Refusal::TooLong);
        }
        let document = self.open.get_mut(folder).ok_or(Refusal::NotOpen)?;
        let incoming = parse_control(key, control_json)?;
        let position = document
            .properties
            .list
            .iter()
            .position(|(name, _)| name == key)
            .ok_or(Refusal::UnknownKey)?;
        let stored = &document.properties.list[position].1;
        // A button has no value: its press is passed to the renderers as the control stands and nothing is written.
        if matches!(
            (&stored.kind, &incoming.kind),
            (ControlKind::Button { .. }, ControlKind::Button { .. })
        ) {
            return serde_json::to_string(&stored.to_json_value()).map_err(|_| Refusal::Malformed);
        }
        let kind = merged(&stored.kind, &incoming.kind, &document.theme_dir)?;
        let applied = Control { kind, ..stored.clone() };
        let text = serde_json::to_string(&applied.to_json_value()).map_err(|_| Refusal::Malformed)?;
        document.properties.list[position].1 = applied;
        document.dirty = true;
        document.due.get_or_insert(now + WRITE_INTERVAL);
        Ok(text)
    }

    /// The instant the earliest due write falls, if a write is waiting.
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        self.open.values().filter_map(|document| document.due).min()
    }

    /// Writes the documents whose write is due at `now`. Returns each folder that was tried with its result; a document
    /// that failed stays dirty and is tried again when it closes.
    pub fn flush_due(&mut self, now: Instant) -> Vec<(String, io::Result<()>)> {
        let due: Vec<String> = self
            .open
            .iter()
            .filter(|(_, document)| document.due.is_some_and(|due| due <= now))
            .map(|(folder, _)| folder.clone())
            .collect();
        due.into_iter()
            .map(|folder| {
                let result = self.write(&folder);
                (folder, result)
            })
            .collect()
    }

    /// Writes `folder`'s document now when it has changes, and forgets it: the editor closed.
    pub fn close(&mut self, folder: &str) -> Option<io::Result<()>> {
        let result = self.open.contains_key(folder).then(|| self.write(folder));
        self.open.remove(folder);
        result
    }

    /// Closes every document: the Portal left or the service stops.
    pub fn close_all(&mut self) -> Vec<(String, io::Result<()>)> {
        let folders: Vec<String> = self.open.keys().cloned().collect();
        folders
            .into_iter()
            .filter_map(|folder| self.close(&folder).map(|result| (folder, result)))
            .collect()
    }

    /// Writes the working copy of `folder` when it is dirty.
    fn write(&mut self, folder: &str) -> io::Result<()> {
        let Some(document) = self.open.get_mut(folder) else {
            return Ok(());
        };
        document.due = None;
        if !document.dirty {
            return Ok(());
        }
        let text = properties_text(&document.properties)?;
        write_atomic(&document.copy, text.as_bytes())?;
        document.dirty = false;
        Ok(())
    }
}

/// Reads the control of a change as a one-entry property list, so it takes the same rules as a file.
fn parse_control(key: &str, control_json: &str) -> Result<Control, Refusal> {
    let value: serde_json::Value = serde_json::from_str(control_json).map_err(|_| Refusal::Malformed)?;
    if !value.is_object() {
        return Err(Refusal::Malformed);
    }
    let document = serde_json::json!({ "PropertyList": { key: value } });
    let mut properties = parse_properties(&document.to_string()).map_err(|_| Refusal::Malformed)?;
    properties
        .list
        .pop()
        .map(|(_, control)| control)
        .ok_or(Refusal::Malformed)
}

/// A number held inside its bounds; bounds in the wrong order leave it alone.
fn held(value: f64, min: f64, max: f64) -> f64 {
    if min <= max { value.clamp(min, max) } else { value }
}

/// A copy of the document for the editor: every filedropdown carries the files its folder lists now (the file lists are run
/// time data, never part of the working copy).
fn with_listed_files(properties: &SucroseProperties, theme_dir: &Path) -> SucroseProperties {
    let mut served = properties.clone();
    for (_, control) in &mut served.list {
        if let ControlKind::Filedropdown {
            folder, filter, files, ..
        } = &mut control.kind
        {
            *files = Some(filedropdown_files(theme_dir, folder, filter));
        }
    }
    served
}

/// The most characters a textbox or passwordbox holds.
pub const MAX_TEXT_CHARS: usize = 4096;

/// The text itself when it is at most [`MAX_TEXT_CHARS`] characters (not bytes), else a refusal.
fn short_text(text: &str) -> Result<String, Refusal> {
    if text.chars().take(MAX_TEXT_CHARS + 1).count() > MAX_TEXT_CHARS {
        Err(Refusal::TooLong)
    } else {
        Ok(text.to_owned())
    }
}

/// `value` rounded to `places` decimal places (0 to 15).
fn rounded(value: f64, places: i64) -> f64 {
    let places = i32::try_from(places.clamp(0, 15)).unwrap_or(0);
    let factor = 10f64.powi(places);
    (value * factor).round() / factor
}

/// `#RRGGBB` or `#AARRGGBB`, hexadecimal digits in any letter case.
fn is_hex_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|digits| matches!(digits.len(), 6 | 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// The stored kind with the value of `incoming`: nothing but the value comes from the editor.
fn merged(stored: &ControlKind, incoming: &ControlKind, theme_dir: &Path) -> Result<ControlKind, Refusal> {
    match (stored, incoming) {
        (ControlKind::Slider { min, max, step, .. }, ControlKind::Slider { value, .. }) => Ok(ControlKind::Slider {
            min: *min,
            max: *max,
            step: *step,
            value: held(*value, *min, *max),
        }),
        (ControlKind::Numberbox { min, max, places, .. }, ControlKind::Numberbox { value, .. }) => {
            Ok(ControlKind::Numberbox {
                min: *min,
                max: *max,
                places: *places,
                value: rounded(held(*value, *min, *max), *places),
            })
        }
        (ControlKind::Textbox { .. }, ControlKind::Textbox { value }) => Ok(ControlKind::Textbox {
            value: short_text(value)?,
        }),
        (ControlKind::Passwordbox { .. }, ControlKind::Passwordbox { value }) => Ok(ControlKind::Passwordbox {
            value: short_text(value)?,
        }),
        (ControlKind::Colorpicker { .. }, ControlKind::Colorpicker { value }) => {
            if is_hex_color(value) {
                Ok(ControlKind::Colorpicker { value: value.clone() })
            } else {
                Err(Refusal::OutOfRange)
            }
        }
        (ControlKind::Checkbox { .. }, ControlKind::Checkbox { value }) => Ok(ControlKind::Checkbox { value: *value }),
        (ControlKind::Dropdown { items, .. }, ControlKind::Dropdown { value, .. }) => {
            let in_list = usize::try_from(*value).is_ok_and(|index| index < items.len());
            if in_list {
                Ok(ControlKind::dropdown(*value, items.clone()))
            } else {
                Err(Refusal::OutOfRange)
            }
        }
        (
            ControlKind::Filedropdown {
                desc,
                title,
                folder,
                filter,
                files,
                ..
            },
            ControlKind::Filedropdown { value, .. },
        ) => {
            // The value is a file the folder lists now; a path, a name the filter hides or a removed file is refused.
            if !filedropdown_files(theme_dir, folder, filter)
                .iter()
                .any(|name| name == value)
            {
                return Err(Refusal::OutOfRange);
            }
            Ok(ControlKind::Filedropdown {
                desc: desc.clone(),
                value: value.clone(),
                title: title.clone(),
                folder: folder.clone(),
                filter: filter.clone(),
                files: files.clone(),
            })
        }
        (ControlKind::Label { .. } | ControlKind::Button { .. } | ControlKind::Unknown { .. }, _) => {
            Err(Refusal::NotEditable)
        }
        _ => Err(Refusal::WrongType),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// A scratch folder under the temp folder, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "sucrose-properties-{name}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("scratch folder");
            Self(dir)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const THEME_FILE: &str = r#"{
  "PropertyListener": "L('{0}', {1});",
  "PropertyList": {
    "amount": { "type": "slider", "text": "Amount", "min": -5, "max": 5, "step": 0.5, "value": 0 },
    "name": { "type": "textbox", "text": "Name", "value": "Sucrose" },
    "mode": { "type": "dropdown", "text": "Mode", "value": 1, "items": ["Flat", "Vertical", "Horizontal"] },
    "title": { "type": "label", "text": "Title", "value": "T" }
  }
}"#;

    const GUID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

    /// A host over a scratch data folder and a theme folder that has its own properties file.
    fn setup(name: &str) -> (Scratch, PropertiesHost, PathBuf) {
        let scratch = Scratch::new(name);
        let theme = scratch.path("Library").join("calls");
        fs::create_dir_all(&theme).expect("theme folder");
        fs::write(theme.join(PROPERTIES_FILE), THEME_FILE).expect("theme file");
        let host = PropertiesHost::new(Some(scratch.path("Properties")));
        (scratch, host, theme)
    }

    fn slider(value: f64) -> String {
        format!(r#"{{"type":"slider","text":"x","min":0,"max":100,"step":1,"value":{value}}}"#)
    }

    fn working_copy(scratch: &Scratch) -> String {
        fs::read_to_string(scratch.path("Properties").join("callsBase")).expect("working copy")
    }

    #[test]
    fn the_working_copy_is_named_after_the_theme_and_the_kind() {
        assert_eq!(working_copy_name("calls", BASE), "callsBase");
        assert_eq!(working_copy_name("My Theme", "MpvPlayer"), "My ThemeMpvPlayer");
    }

    #[test]
    fn a_delta_is_a_guid_a_dot_and_a_name() {
        assert!(is_delta(&format!("{GUID}.callsBase")));
        assert!(!is_delta("callsBase"));
        assert!(!is_delta("a.b"));
        assert!(
            !is_delta("0f8fad5b-d9cb-469f-a165-70867728950.callsBase"),
            "a short guid"
        );
        assert!(
            !is_delta("0f8fad5bxd9cb-469f-a165-70867728950e.callsBase"),
            "a dash is missing"
        );
    }

    #[test]
    fn the_import_copies_every_file_but_the_deltas_and_never_touches_the_source() {
        let scratch = Scratch::new("import");
        let from = scratch.path("legacy");
        fs::create_dir_all(&from).expect("legacy folder");
        fs::write(from.join("aBase"), b"base").expect("write");
        fs::write(from.join("bMpvPlayer"), b"mpv").expect("write");
        fs::write(from.join(format!("{GUID}.aBase")), b"delta").expect("write");
        let before: Vec<_> = fs::read_dir(&from)
            .expect("read")
            .map(|e| e.expect("entry").file_name())
            .collect();
        let to = scratch.path("Properties");

        let copied = ensure_imported(Some(&from), &to).expect("import");

        assert_eq!(copied, 2);
        assert_eq!(fs::read(to.join("aBase")).expect("copy"), b"base");
        assert_eq!(fs::read(to.join("bMpvPlayer")).expect("copy"), b"mpv");
        assert!(!to.join(format!("{GUID}.aBase")).exists());
        let after: Vec<_> = fs::read_dir(&from)
            .expect("read")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(
            before.len(),
            after.len(),
            "nothing was written, renamed or removed in the source"
        );
        assert_eq!(fs::read(from.join("aBase")).expect("source"), b"base");
        assert!(
            !scratch.path("Properties.importing").exists(),
            "no staging folder is left"
        );
    }

    #[test]
    fn the_import_runs_once_and_leaves_an_existing_folder_alone() {
        let scratch = Scratch::new("once");
        let from = scratch.path("legacy");
        fs::create_dir_all(&from).expect("legacy folder");
        fs::write(from.join("aBase"), b"base").expect("write");
        let to = scratch.path("Properties");
        assert_eq!(ensure_imported(Some(&from), &to).expect("import"), 1);
        fs::write(from.join("cBase"), b"later").expect("write");
        fs::write(to.join("aBase"), b"edited").expect("edit the copy");

        assert_eq!(ensure_imported(Some(&from), &to).expect("second call"), 0);

        assert!(!to.join("cBase").exists());
        assert_eq!(fs::read(to.join("aBase")).expect("copy"), b"edited");
        // A folder that exists but is empty counts as existing: the user's own choice is never overwritten.
        let empty = scratch.path("Empty");
        fs::create_dir_all(&empty).expect("folder");
        assert_eq!(ensure_imported(Some(&from), &empty).expect("empty"), 0);
    }

    #[test]
    fn a_missing_legacy_folder_copies_nothing() {
        let scratch = Scratch::new("missing");
        let to = scratch.path("Properties");

        assert_eq!(ensure_imported(Some(&scratch.path("nope")), &to).expect("import"), 0);
        assert_eq!(ensure_imported(None, &to).expect("import"), 0);
        assert!(!to.exists());
    }

    #[test]
    fn opening_reads_the_theme_file_and_writes_nothing() {
        let (scratch, mut host, theme) = setup("open");

        let opened = host.open("calls", PropertiesKind::Base, &theme).expect("open");

        let text = String::from_utf8(opened.bytes).expect("utf8");
        assert!(text.contains("\"amount\""));
        assert!(!scratch.path("Properties").exists(), "opening writes nothing");
        assert!(host.is_open("calls"));
    }

    #[test]
    fn opening_prefers_the_working_copy_and_refuses_an_unreadable_one() {
        let (scratch, mut host, theme) = setup("copy");
        fs::create_dir_all(scratch.path("Properties")).expect("folder");
        fs::write(
            scratch.path("Properties").join("callsBase"),
            THEME_FILE.replace("\"value\": 0 }", "\"value\": 3 }"),
        )
        .expect("copy");

        let opened = host.open("calls", PropertiesKind::Base, &theme).expect("open");

        assert!(String::from_utf8(opened.bytes).expect("utf8").contains("\"value\": 3"));
        let (scratch, mut host, theme) = setup("broken");
        fs::create_dir_all(scratch.path("Properties")).expect("folder");
        fs::write(scratch.path("Properties").join("callsBase"), "{ not json").expect("copy");
        assert_eq!(
            host.open("calls", PropertiesKind::Base, &theme),
            Err(OpenError::Unreadable)
        );
        assert_eq!(
            fs::read_to_string(scratch.path("Properties").join("callsBase")).expect("copy"),
            "{ not json",
            "the unreadable copy stays as it was"
        );
    }

    #[test]
    fn a_theme_with_no_properties_or_an_unreadable_file_fails_with_its_reason() {
        let (_scratch, mut host, theme) = setup("none");
        fs::remove_file(theme.join(PROPERTIES_FILE)).expect("remove");
        assert_eq!(
            host.open("calls", PropertiesKind::Base, &theme),
            Err(OpenError::NoProperties)
        );
        fs::write(theme.join(PROPERTIES_FILE), "{ not json").expect("write");
        assert_eq!(
            host.open("calls", PropertiesKind::Base, &theme),
            Err(OpenError::Unreadable)
        );
        fs::write(theme.join(PROPERTIES_FILE), r#"{"PropertyList":{}}"#).expect("write");
        assert_eq!(
            host.open("calls", PropertiesKind::Base, &theme),
            Err(OpenError::NoProperties)
        );
        assert_eq!(
            host.open("../x", PropertiesKind::Base, &theme),
            Err(OpenError::Unreadable),
            "not a plain name"
        );
    }

    #[test]
    fn a_change_is_held_inside_its_bounds_and_written_after_the_interval() {
        let (scratch, mut host, theme) = setup("change");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let now = Instant::now();

        let applied = host.change("calls", "amount", &slider(2.5), now).expect("change");

        assert!(applied.contains("\"value\":2.5"), "{applied}");
        assert!(
            applied.contains("\"min\":-5.0"),
            "the bounds stay the working copy's: {applied}"
        );
        assert!(host.flush_due(now).is_empty(), "not due yet");
        assert!(!scratch.path("Properties").exists());
        let written = host.flush_due(now + WRITE_INTERVAL);
        assert_eq!(written.len(), 1);
        assert!(written[0].1.is_ok());
        assert!(working_copy(&scratch).contains("\"value\": 2.5"));
        let clamped = host.change("calls", "amount", &slider(900.0), now).expect("change");
        assert!(clamped.contains("\"value\":5.0"), "{clamped}");
        assert!(
            fs::read_to_string(theme.join(PROPERTIES_FILE)).expect("theme file") == THEME_FILE,
            "the theme's own file is never written"
        );
    }

    #[test]
    fn the_same_change_twice_leaves_the_same_bytes() {
        let (scratch, mut host, theme) = setup("twice");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let now = Instant::now();
        let first = host.change("calls", "amount", &slider(2.5), now).expect("change");
        host.flush_due(now + WRITE_INTERVAL);
        let bytes = working_copy(&scratch);

        let second = host
            .change("calls", "amount", &slider(2.5), now + WRITE_INTERVAL)
            .expect("change");
        host.flush_due(now + WRITE_INTERVAL * 2);

        assert_eq!(first, second);
        assert_eq!(working_copy(&scratch), bytes);
    }

    #[test]
    fn a_change_of_an_unknown_key_or_another_type_is_refused_and_changes_nothing() {
        let (scratch, mut host, theme) = setup("refused");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let now = Instant::now();

        assert_eq!(
            host.change("calls", "nope", &slider(1.0), now),
            Err(Refusal::UnknownKey)
        );
        assert_eq!(
            host.change("calls", "amount", r#"{"type":"checkbox","value":true}"#, now),
            Err(Refusal::WrongType)
        );
        assert_eq!(
            host.change("calls", "title", r#"{"type":"label","value":"x"}"#, now),
            Err(Refusal::NotEditable)
        );
        assert_eq!(
            host.change("calls", "mode", r#"{"type":"dropdown","value":7,"items":[]}"#, now),
            Err(Refusal::OutOfRange)
        );
        assert_eq!(host.change("calls", "amount", "[1]", now), Err(Refusal::Malformed));
        assert_eq!(host.change("calls", "amount", "nope", now), Err(Refusal::Malformed));
        assert_eq!(host.change("other", "amount", &slider(1.0), now), Err(Refusal::NotOpen));
        assert_eq!(
            host.change("calls", "amount", &" ".repeat(MAX_PROPERTY_CONTROL + 1), now),
            Err(Refusal::TooLong)
        );
        assert_eq!(host.next_due(), None, "no write is waiting");
        assert!(host.flush_due(now + WRITE_INTERVAL).is_empty());
        assert!(!scratch.path("Properties").exists());
    }

    /// A host with the all-types theme: every type the service checks, and a folder of files for the filedropdown.
    fn typed_setup(name: &str) -> (Scratch, PropertiesHost) {
        let scratch = Scratch::new(name);
        let theme = scratch.path("Library").join("typed");
        fs::create_dir_all(theme.join("media")).expect("media folder");
        for file in ["a.png", "b.JPG", "notes.txt"] {
            fs::write(theme.join("media").join(file), b"x").expect("media file");
        }
        let file = r##"{
  "PropertyListener": "L('{0}', {1});",
  "PropertyList": {
    "name": { "type": "textbox", "text": "Name", "value": "x" },
    "secret": { "type": "passwordbox", "text": "Secret", "value": "" },
    "enabled": { "type": "checkbox", "text": "On", "value": false },
    "mode": { "type": "dropdown", "text": "Mode", "value": 0, "items": ["Flat", "Vertical", "Horizontal"] },
    "count": { "type": "numberbox", "text": "Count", "min": 0, "max": 5, "places": 2, "value": 1 },
    "amount": { "type": "slider", "text": "Amount", "min": 0, "max": 10, "step": 0.5, "value": 1 },
    "picture": { "type": "filedropdown", "text": "Pic", "desc": "d", "value": "", "title": "t", "folder": "media", "filter": "*.png|*.jpg" },
    "tint": { "type": "colorpicker", "text": "Tint", "value": "#FF000000" }
  }
}"##;
        fs::write(theme.join(PROPERTIES_FILE), file).expect("theme file");
        let mut host = PropertiesHost::new(Some(scratch.path("Properties")));
        host.open("typed", PropertiesKind::Base, &theme).expect("open");
        (scratch, host)
    }

    #[test]
    fn a_text_of_at_most_4096_characters_is_accepted_and_a_longer_one_refused() {
        let (_scratch, mut host) = typed_setup("text-limit");
        let now = Instant::now();
        // 4096 characters of two bytes each: the limit counts characters, not bytes.
        let longest = "ı".repeat(4096);
        for (key, kind) in [("name", "textbox"), ("secret", "passwordbox")] {
            let control = |text: &str| serde_json::json!({"type": kind, "value": text}).to_string();
            let applied = host
                .change("typed", key, &control(&longest), now)
                .expect("4096 characters");
            assert!(applied.contains(&longest));
            assert_eq!(
                host.change("typed", key, &control(&"ı".repeat(4097)), now),
                Err(Refusal::TooLong),
                "{key}"
            );
        }
    }

    #[test]
    fn a_colorpicker_takes_rrggbb_and_aarrggbb_only() {
        let (_scratch, mut host) = typed_setup("color");
        let now = Instant::now();
        let color = |value: &str| serde_json::json!({"type": "colorpicker", "value": value}).to_string();
        for good in ["#80FF0000", "#FF0000", "#ff00aa", "#00000000"] {
            assert!(host.change("typed", "tint", &color(good), now).is_ok(), "{good}");
        }
        for bad in [
            "red",
            "",
            "#",
            "#FFF",
            "#GG0000",
            "FF0000",
            "#FF00000",
            "#1234567890",
            "#ÇÇÇÇÇÇ",
            "#FF0000 ",
        ] {
            assert_eq!(
                host.change("typed", "tint", &color(bad), now),
                Err(Refusal::OutOfRange),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_numberbox_and_a_slider_are_held_in_their_bounds_and_the_numberbox_keeps_its_places() {
        let (_scratch, mut host) = typed_setup("numbers");
        let now = Instant::now();
        let number = |value: f64| serde_json::json!({"type": "numberbox", "value": value}).to_string();
        let applied = host.change("typed", "count", &number(7.456), now).expect("clamped");
        assert!(applied.contains("\"value\":5.0"), "{applied}");
        let applied = host.change("typed", "count", &number(2.456), now).expect("rounded");
        assert!(applied.contains("\"value\":2.46"), "{applied}");
        let applied = host.change("typed", "count", &number(-3.0), now).expect("clamped");
        assert!(applied.contains("\"value\":0.0"), "{applied}");
        let slider = serde_json::json!({"type": "slider", "value": 99.0}).to_string();
        let applied = host.change("typed", "amount", &slider, now).expect("clamped");
        assert!(applied.contains("\"value\":10.0"), "{applied}");
    }

    #[test]
    fn a_checkbox_and_a_dropdown_take_their_own_kind_of_value_only() {
        let (_scratch, mut host) = typed_setup("flag-and-index");
        let now = Instant::now();
        let dropdown = |index: i64| serde_json::json!({"type": "dropdown", "value": index}).to_string();
        assert!(host.change("typed", "mode", &dropdown(2), now).is_ok());
        assert_eq!(
            host.change("typed", "mode", &dropdown(3), now),
            Err(Refusal::OutOfRange)
        );
        assert_eq!(
            host.change("typed", "mode", &dropdown(-1), now),
            Err(Refusal::OutOfRange)
        );
        assert!(
            host.change("typed", "enabled", r#"{"type":"checkbox","value":true}"#, now)
                .is_ok()
        );
        assert_eq!(
            host.change("typed", "enabled", r#"{"type":"textbox","value":"true"}"#, now),
            Err(Refusal::WrongType)
        );
    }

    #[test]
    fn a_button_press_is_passed_on_as_the_control_stands_and_writes_nothing() {
        let scratch = Scratch::new("button");
        let theme = scratch.path("Library").join("pressed");
        fs::create_dir_all(&theme).expect("theme folder");
        let file =
            r#"{"PropertyListener":"L('{0}', {1});","PropertyList":{"go":{"type":"button","text":"Go","value":"Go"}}}"#;
        fs::write(theme.join(PROPERTIES_FILE), file).expect("theme file");
        let mut host = PropertiesHost::new(Some(scratch.path("Properties")));
        host.open("pressed", PropertiesKind::Base, &theme).expect("open");
        let now = Instant::now();

        let applied = host
            .change("pressed", "go", r#"{"type":"button","value":"Hacked"}"#, now)
            .expect("a press");

        assert!(applied.contains("\"value\":\"Go\""), "{applied}");
        assert_eq!(host.next_due(), None, "no write is waiting");
        assert_eq!(
            host.change("pressed", "go", r#"{"type":"checkbox","value":true}"#, now),
            Err(Refusal::NotEditable)
        );
    }

    #[test]
    fn the_editor_gets_the_listed_files_of_a_filedropdown_and_the_working_copy_never_holds_them() {
        let (scratch, mut host) = typed_setup("listed");
        let theme = scratch.path("Library").join("typed");
        let opened = host.open("typed", PropertiesKind::Base, &theme).expect("open");
        let served = parse_properties(&String::from_utf8(opened.bytes).expect("UTF-8")).expect("parse");
        let listed = served
            .list
            .iter()
            .find_map(|(_, control)| match &control.kind {
                ControlKind::Filedropdown { files, .. } => files.clone(),
                _ => None,
            })
            .expect("a file list");
        assert_eq!(listed, ["a.png", "b.JPG"]);

        let now = Instant::now();
        host.change("typed", "name", r#"{"type":"textbox","value":"y"}"#, now)
            .expect("change");
        host.close("typed");
        let saved = fs::read_to_string(scratch.path("Properties").join("typedBase")).expect("working copy");
        assert!(!saved.contains("\"files\""), "{saved}");
    }

    #[test]
    fn a_filedropdown_value_must_be_one_of_the_files_its_folder_lists() {
        let (_scratch, mut host) = typed_setup("files");
        let now = Instant::now();
        let file = |value: &str| serde_json::json!({"type": "filedropdown", "value": value}).to_string();
        assert!(host.change("typed", "picture", &file("a.png"), now).is_ok());
        assert!(
            host.change("typed", "picture", &file("b.JPG"), now).is_ok(),
            "the filter ignores letter case"
        );
        for bad in ["notes.txt", "c.png", "../a.png", "media/a.png", "", "A.PNG "] {
            assert_eq!(
                host.change("typed", "picture", &file(bad), now),
                Err(Refusal::OutOfRange),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn only_the_value_comes_from_the_editor() {
        let (scratch, mut host, theme) = setup("value-only");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let now = Instant::now();
        let hostile = r#"{"type":"slider","text":"Hacked","min":-1000,"max":1000,"step":1,"value":4,"x":1}"#;

        let applied = host.change("calls", "amount", hostile, now).expect("change");

        assert!(applied.contains("\"text\":\"Amount\""), "{applied}");
        assert!(applied.contains("\"max\":5.0"), "{applied}");
        assert!(applied.contains("\"value\":4.0"), "{applied}");
        host.close("calls");
        assert!(!working_copy(&scratch).contains("Hacked"));
    }

    #[test]
    fn a_fast_drag_ends_on_its_last_value_and_writes_at_most_every_interval() {
        let (scratch, mut host, theme) = setup("drag");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let start = Instant::now();
        let mut writes = 0;

        for step in 0..30_u32 {
            let now = start + Duration::from_millis(u64::from(step) * 50);
            host.change("calls", "amount", &slider(f64::from(step)), now)
                .expect("change");
            writes += host.flush_due(now).len();
        }
        let end = start + Duration::from_millis(30 * 50);
        writes += host.flush_due(end + WRITE_INTERVAL).len();

        assert!(writes <= 6, "30 changes in 1.5 s wrote {writes} times");
        assert!(
            working_copy(&scratch).contains("\"value\": 5"),
            "the last value was clamped to 5"
        );
        let last = host.change("calls", "amount", &slider(3.0), end).expect("change");
        assert!(last.contains("\"value\":3.0"));
        host.flush_due(end + WRITE_INTERVAL);
        assert!(working_copy(&scratch).contains("\"value\": 3"));
    }

    #[test]
    fn closing_writes_a_waiting_change_at_once_and_forgets_the_document() {
        let (scratch, mut host, theme) = setup("close");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "name", r#"{"type":"textbox","value":"Rust"}"#, Instant::now())
            .expect("change");

        let result = host.close("calls").expect("it was open");

        assert!(result.is_ok());
        assert!(working_copy(&scratch).contains("\"value\": \"Rust\""));
        assert!(!host.is_open("calls"));
        assert!(host.close("calls").is_none());
        assert!(
            !left_over(&scratch.path("Properties"), ".tmp"),
            "no temporary file is left"
        );
    }

    #[test]
    fn a_working_copy_keeps_the_legacy_text_form() {
        let (scratch, mut host, theme) = setup("form");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(1.0), Instant::now())
            .expect("change");
        host.close("calls");

        let text = working_copy(&scratch);

        assert!(text.contains("\r\n"), "CRLF line ends like the C# app");
        assert!(!text.ends_with('\n'));
        assert!(read_properties(&scratch.path("Properties").join("callsBase")).is_ok());
    }

    #[test]
    fn the_kind_of_a_working_copy_follows_the_wallpaper_type_and_the_engine() {
        let (_scratch, _host, theme) = setup("kinds");
        let bare = theme.parent().expect("library").join("bare");
        fs::create_dir_all(&bare).expect("theme without a file");

        let kind = |wallpaper, engine, dir: &Path| kind_for(wallpaper, engine, dir);

        assert_eq!(
            kind(WallpaperType::Web, EngineId::Cef, &theme),
            Some(PropertiesKind::Base)
        );
        assert_eq!(
            kind(WallpaperType::Web, EngineId::OsWebView, &theme),
            Some(PropertiesKind::Base)
        );
        for engine in [EngineId::Cef, EngineId::OsWebView] {
            assert_eq!(
                kind(WallpaperType::Web, engine, &bare),
                Some(PropertiesKind::Sucrose),
                "no file of its own: the Sucrose set (04-51)"
            );
            assert_eq!(
                kind(WallpaperType::Url, engine, &theme),
                Some(PropertiesKind::Sucrose),
                "a URL wallpaper never has a file of its own"
            );
        }
        for wallpaper in [WallpaperType::Gif, WallpaperType::Video, WallpaperType::YouTube] {
            assert_eq!(
                kind(wallpaper, EngineId::OsWebView, &theme),
                Some(PropertiesKind::WebView)
            );
            assert_eq!(kind(wallpaper, EngineId::Cef, &theme), Some(PropertiesKind::CefSharp));
            assert_eq!(
                kind(wallpaper, EngineId::OsWebView, &bare),
                Some(PropertiesKind::WebView),
                "a theme's own file is ignored for the generated pages"
            );
        }
        assert_eq!(
            kind(WallpaperType::Url, EngineId::Mpv, &theme),
            None,
            "mpv plays no page"
        );
        assert_eq!(
            kind(WallpaperType::Gif, EngineId::BuiltInGif, &theme),
            None,
            "the built-in GIF renderer has none"
        );
        for wallpaper in [WallpaperType::Gif, WallpaperType::Video] {
            assert_eq!(kind(wallpaper, EngineId::Mpv, &theme), Some(PropertiesKind::MpvPlayer));
            assert_eq!(
                kind(wallpaper, EngineId::Mpv, &bare),
                Some(PropertiesKind::MpvPlayer),
                "the built-in set serves a theme without a file"
            );
        }
        assert_eq!(
            kind(WallpaperType::YouTube, EngineId::Mpv, &theme),
            None,
            "mpv plays no YouTube"
        );
        assert_eq!(PropertiesKind::Base.suffix(), "Base");
        assert_eq!(PropertiesKind::WebView.suffix(), "WebView");
        assert_eq!(PropertiesKind::CefSharp.suffix(), "CefSharp");
        assert_eq!(PropertiesKind::MpvPlayer.suffix(), "MpvPlayer");
        assert_eq!(PropertiesKind::VlcPlayer.suffix(), "VlcPlayer");
        for wallpaper in [WallpaperType::Gif, WallpaperType::Video] {
            assert_eq!(kind(wallpaper, EngineId::Vlc, &theme), Some(PropertiesKind::VlcPlayer));
            assert_eq!(
                kind(wallpaper, EngineId::Vlc, &bare),
                Some(PropertiesKind::VlcPlayer),
                "the built-in set serves a theme without a file"
            );
        }
        assert_eq!(
            kind(WallpaperType::Url, EngineId::Vlc, &theme),
            None,
            "libVLC plays no page"
        );
        assert_eq!(
            kind(WallpaperType::YouTube, EngineId::Vlc, &theme),
            None,
            "libVLC plays no YouTube"
        );
        assert_eq!(PropertiesKind::Sucrose.suffix(), "Sucrose");
    }

    #[test]
    fn the_sucrose_set_opens_from_the_built_in_set_and_its_changes_stay_in_its_own_copy() {
        let (scratch, mut host, theme) = setup("sucrose-set");
        let bare = theme.parent().expect("library").join("tone");
        fs::create_dir_all(&bare).expect("theme without a file");

        let opened = host.open("tone", PropertiesKind::Sucrose, &bare).expect("open");

        let text = String::from_utf8(opened.bytes).expect("utf8");
        let (muted, volume) = (text.find("\"muted\""), text.find("\"volume\""));
        assert!(
            muted.is_some() && volume.is_some() && muted < volume,
            "muted then volume: {text}"
        );
        assert!(!scratch.path("Properties").exists(), "opening writes nothing");
        let now = Instant::now();
        host.change("tone", "volume", &slider(50.0), now).expect("change");
        host.flush_due(now + WRITE_INTERVAL);
        let copy = read_properties(&scratch.path("Properties").join("toneSucrose")).expect("the copy");
        assert_eq!(pages::sucrose_levels(&copy).volume, 50.0);
        assert!(
            !bare.join(PROPERTIES_FILE).exists(),
            "nothing is written into the theme folder"
        );
    }

    #[test]
    fn the_mpv_set_is_the_themes_own_file_else_the_built_in_set_with_the_volume_after_mute() {
        let (_scratch, _host, theme) = setup("mpv-source");
        let bare = theme.parent().expect("library").join("bare-mpv");
        fs::create_dir_all(&bare).expect("theme without a file");

        let own = source_for(PropertiesKind::MpvPlayer, &theme).expect("the theme's file");
        let built_in = source_for(PropertiesKind::MpvPlayer, &bare).expect("the built-in set");

        assert_eq!(
            own,
            read_properties(&theme.join(PROPERTIES_FILE)).expect("the fixture's file")
        );
        let keys: Vec<&str> = built_in.list.iter().map(|(key, _)| key.as_str()).collect();
        let mute = keys.iter().position(|key| *key == "mute").expect("mute");
        assert_eq!(keys.get(mute + 1), Some(&"volume"), "{keys:?}");
        assert_eq!(keys.first(), Some(&"onlyMpv"));
    }

    #[test]
    fn the_vlc_set_is_the_themes_own_file_else_the_built_in_set_with_the_volume_after_mute() {
        let (_scratch, _host, theme) = setup("vlc-source");
        let bare = theme.parent().expect("library").join("bare-vlc");
        fs::create_dir_all(&bare).expect("theme without a file");

        let own = source_for(PropertiesKind::VlcPlayer, &theme).expect("the theme's file");
        let built_in = source_for(PropertiesKind::VlcPlayer, &bare).expect("the built-in set");

        assert_eq!(
            own,
            read_properties(&theme.join(PROPERTIES_FILE)).expect("the fixture's file")
        );
        let keys: Vec<&str> = built_in.list.iter().map(|(key, _)| key.as_str()).collect();
        let mute = keys.iter().position(|key| *key == "mute").expect("mute");
        assert_eq!(keys.get(mute + 1), Some(&"volume"), "{keys:?}");
        assert_eq!(keys.first(), Some(&"onlyVlc"));
        assert_eq!(
            source_bytes(PropertiesKind::VlcPlayer, &theme).expect("bytes"),
            fs::read(theme.join(PROPERTIES_FILE)).expect("file")
        );
        let text =
            String::from_utf8(source_bytes(PropertiesKind::VlcPlayer, &bare).expect("built-in bytes")).expect("utf8");
        assert!(text.contains("\"onlyVlc\""), "{text}");
    }

    #[test]
    fn the_copy_path_is_inside_the_properties_folder_and_refuses_a_folder_that_is_no_plain_name() {
        let dir = Path::new("C:/data/Properties");

        assert_eq!(
            copy_path(dir, "gif-anim", PropertiesKind::CefSharp),
            Some(dir.join("gif-animCefSharp"))
        );
        assert_eq!(copy_path(dir, "..", PropertiesKind::Base), None);
        assert_eq!(copy_path(dir, "a/b", PropertiesKind::WebView), None);
        assert_eq!(copy_path(dir, "", PropertiesKind::Base), None);
    }

    #[test]
    fn a_copy_created_from_a_built_in_set_keeps_the_legacy_order_with_the_volume_right_after_muted() {
        for (kind, name) in [
            (PropertiesKind::WebView, "gifWebView"),
            (PropertiesKind::CefSharp, "gifCefSharp"),
        ] {
            let (scratch, mut host, _) = setup("builtin-order");
            let gif = scratch.path("Library").join("gif");
            fs::create_dir_all(&gif).expect("theme folder");
            host.open("gif", kind, &gif).expect("a built-in set opens");
            assert!(!scratch.path("Properties").exists(), "opening writes nothing");

            let volume = r#"{"type":"slider","text":"x","min":0,"max":100,"step":1,"value":40}"#;
            host.change("gif", "volume", volume, Instant::now()).expect("change");
            host.close("gif");

            let copy = read_properties(&scratch.path("Properties").join(name)).expect("the created copy reads");
            let keys: Vec<&str> = copy.list.iter().map(|(key, _)| key.as_str()).collect();
            let muted = keys.iter().position(|key| *key == "muted").expect("muted");
            assert_eq!(keys.get(muted + 1), Some(&"volume"), "{kind:?}: {keys:?}");
            let source = source_for(kind, &gif).expect("the built-in set");
            let source_keys: Vec<&str> = source.list.iter().map(|(key, _)| key.as_str()).collect();
            assert_eq!(keys, source_keys, "{kind:?}: the order of the set is kept");
            assert_eq!(copy.listener, source.listener);
        }
    }

    #[test]
    fn a_working_copy_that_exists_is_used_as_it_is_also_for_a_built_in_set() {
        let (scratch, mut host, _) = setup("imported-builtin");
        let gif = scratch.path("Library").join("gif");
        fs::create_dir_all(&gif).expect("theme folder");
        fs::create_dir_all(scratch.path("Properties")).expect("folder");
        let imported = THEME_FILE.replace("\"value\": 0 }", "\"value\": 4 }");
        fs::write(scratch.path("Properties").join("gifWebView"), &imported).expect("a C# copy");

        let opened = host.open("gif", PropertiesKind::WebView, &gif).expect("open");

        let text = String::from_utf8(opened.bytes).expect("utf8");
        assert!(
            text.contains("\"value\": 4"),
            "the imported customization applies: {text}"
        );
        assert!(!text.contains("muted"), "the built-in set is not mixed in");
    }

    #[test]
    fn opening_another_kind_of_the_same_theme_saves_and_replaces_the_open_document() {
        let (scratch, mut host, theme) = setup("kind-switch");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(1.0), Instant::now())
            .expect("change");

        host.open("calls", PropertiesKind::CefSharp, &theme)
            .expect("open as a generated page");

        assert!(
            working_copy(&scratch).contains("\"value\": 1"),
            "the first document was saved"
        );
        assert!(
            host.change("calls", "amount", &slider(2.0), Instant::now()).is_err(),
            "the built-in set has no amount"
        );
    }
    const FILES_THEME: &str = r#"{
  "PropertyListener": "L('{0}', {1});",
  "PropertyList": {
    "amount": { "type": "slider", "text": "Amount", "min": 0, "max": 100, "step": 1, "value": 5 },
    "picture": { "type": "filedropdown", "text": "Media", "value": "one.txt", "folder": "media", "filter": "*.txt|*.png" }
  }
}"#;

    /// A theme with a filedropdown over a media folder that holds two files, and a host over it.
    fn files_setup(name: &str) -> (Scratch, PropertiesHost, PathBuf) {
        let (scratch, host, theme) = setup(name);
        fs::write(theme.join(PROPERTIES_FILE), FILES_THEME).expect("theme file");
        fs::create_dir_all(theme.join("media")).expect("media");
        fs::write(theme.join("media").join("one.txt"), "1").expect("one");
        fs::write(theme.join("media").join("two.png"), "2").expect("two");
        (scratch, host, theme)
    }

    fn picked(scratch: &Scratch, name: &str, bytes: &str) -> PathBuf {
        let path = scratch.path("Picked").join(name);
        fs::create_dir_all(scratch.path("Picked")).expect("picked folder");
        fs::write(&path, bytes).expect("picked file");
        path
    }

    #[test]
    fn restore_default_makes_the_copy_the_source_bytes_and_twice_is_the_same_as_once() {
        let (scratch, mut host, theme) = setup("restore");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(3.0), Instant::now())
            .expect("change");
        host.close("calls");
        assert!(
            working_copy(&scratch).contains("\"value\": 3"),
            "the user's copy exists"
        );

        let first = host.restore("calls", PropertiesKind::Base, &theme).expect("restore");
        let after_first = fs::read(scratch.path("Properties").join("callsBase")).expect("copy");
        let second = host
            .restore("calls", PropertiesKind::Base, &theme)
            .expect("restore again");
        let after_second = fs::read(scratch.path("Properties").join("callsBase")).expect("copy");

        assert_eq!(
            after_first,
            THEME_FILE.as_bytes(),
            "the copy is the source byte for byte"
        );
        assert_eq!(after_first, after_second);
        assert_eq!(first.controls, second.controls);
        let keys: Vec<&str> = first.controls.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, ["amount", "name", "mode"], "the label has no value to push");
        assert!(first.opened.bytes.windows(8).any(|window| window == b"\"amount\""));
    }

    #[test]
    fn restore_default_drops_a_change_that_was_not_written_yet() {
        let (scratch, mut host, theme) = setup("restore-dirty");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(4.0), Instant::now())
            .expect("change");

        host.restore("calls", PropertiesKind::Base, &theme).expect("restore");
        assert!(
            host.flush_due(Instant::now() + Duration::from_secs(5)).is_empty(),
            "no write is due"
        );
        host.close("calls");

        assert_eq!(working_copy(&scratch), THEME_FILE);
    }

    #[test]
    fn refresh_reads_the_copy_again_and_twice_changes_nothing() {
        let (scratch, mut host, theme) = setup("refresh");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(2.0), Instant::now())
            .expect("change");

        let first = host.refresh("calls", PropertiesKind::Base, &theme).expect("refresh");
        let second = host
            .refresh("calls", PropertiesKind::Base, &theme)
            .expect("refresh again");

        assert_eq!(first.bytes, second.bytes);
        assert!(String::from_utf8(first.bytes).expect("utf8").contains("\"value\": 2"));
        assert!(
            working_copy(&scratch).contains("\"value\": 2"),
            "what changed was written first"
        );
        assert_ne!(first.blob_id, second.blob_id, "every document is a new blob");
    }

    /// Whether `dir` holds a file whose name ends in `suffix`.
    fn left_over(dir: &Path, suffix: &str) -> bool {
        fs::read_dir(dir)
            .expect("the folder exists")
            .any(|entry| entry.is_ok_and(|entry| entry.file_name().to_string_lossy().ends_with(suffix)))
    }

    #[test]
    fn delete_copy_removes_only_the_working_copy_and_makes_it_again_from_the_source() {
        let (scratch, mut host, theme) = setup("delete-copy");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(3.0), Instant::now())
            .expect("change");
        host.close("calls");
        let imported = scratch.path("Cache").join("callsBase");
        fs::create_dir_all(scratch.path("Cache")).expect("cache");
        fs::write(&imported, "the C# copy").expect("the C# copy");

        host.delete_copy("calls", PropertiesKind::Base, &theme)
            .expect("delete copy");

        assert_eq!(working_copy(&scratch), THEME_FILE, "a new copy from the source");
        assert_eq!(
            fs::read_to_string(theme.join(PROPERTIES_FILE)).expect("source"),
            THEME_FILE
        );
        assert_eq!(fs::read_to_string(imported).expect("C# copy"), "the C# copy");
    }

    #[test]
    fn delete_copy_of_a_theme_without_a_copy_only_creates_it() {
        let (scratch, mut host, theme) = setup("delete-no-copy");
        assert!(!scratch.path("Properties").exists());

        host.delete_copy("calls", PropertiesKind::Base, &theme)
            .expect("delete copy");
        host.delete_copy("calls", PropertiesKind::Base, &theme)
            .expect("and again");

        assert_eq!(working_copy(&scratch), THEME_FILE);
    }

    #[test]
    fn delete_copy_keeps_the_users_copy_when_the_source_cannot_be_read() {
        let (scratch, mut host, theme) = setup("delete-bad-source");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(3.0), Instant::now())
            .expect("change");
        host.close("calls");
        fs::write(theme.join(PROPERTIES_FILE), "not json").expect("break the source");

        let result = host.delete_copy("calls", PropertiesKind::Base, &theme);

        assert_eq!(result.expect_err("refused"), OpenError::Unreadable);
        assert!(working_copy(&scratch).contains("\"value\": 3"));
    }

    #[test]
    fn a_change_after_delete_copy_goes_into_the_new_copy_and_the_old_write_never_lands() {
        let (scratch, mut host, theme) = setup("delete-concurrent");
        let start = Instant::now();
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        host.change("calls", "amount", &slider(1.0), start).expect("before");

        host.delete_copy("calls", PropertiesKind::Base, &theme)
            .expect("delete copy");
        assert!(
            host.next_due().is_none(),
            "the write that was due for the old document is gone"
        );
        host.change("calls", "amount", &slider(2.0), start).expect("after");
        for (_, result) in host.flush_due(start + Duration::from_secs(1)) {
            result.expect("written");
        }

        let copy = working_copy(&scratch);
        assert!(copy.contains("\"value\": 2.0"), "{copy}");
        assert!(!copy.contains("\"value\": 1.0"), "{copy}");
    }

    #[test]
    fn a_filedropdown_target_exists_only_for_a_filedropdown_with_a_folder_inside_the_theme() {
        let (scratch, mut host, theme) = files_setup("file-target");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");

        assert!(host.file_target("calls", "picture").is_some());
        assert!(host.file_target("calls", "amount").is_none(), "a slider has no files");
        assert!(host.file_target("calls", "nothing").is_none());
        assert!(host.file_target("other", "picture").is_none(), "not open");
        // A drive prefix only escapes on Windows; "C:\x" is an ordinary file name on Linux and macOS.
        let folders = ["../x", "..", "/abs", "C:\\x", ""];
        for (index, folder) in folders
            .into_iter()
            .filter(|folder| cfg!(windows) || *folder != "C:\\x")
            .enumerate()
        {
            let escaping = FILES_THEME.replace("\"media\"", &format!("{folder:?}").replace('\\', "\\\\"));
            fs::write(theme.join(PROPERTIES_FILE), &escaping).expect("theme file");
            let mut fresh = PropertiesHost::new(Some(scratch.path(&format!("Properties-{index}"))));
            fresh.open("calls", PropertiesKind::Base, &theme).expect("open");
            assert!(fresh.file_target("calls", "picture").is_none(), "{folder:?} is refused");
        }
    }

    #[test]
    fn a_picked_file_is_copied_into_the_folder_and_an_old_file_of_that_name_is_replaced() {
        let (scratch, mut host, theme) = files_setup("add-file");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let target = host.file_target("calls", "picture").expect("target");

        let name = add_file(&target, &picked(&scratch, "three.png", "3")).expect("added");
        assert_eq!(name, "three.png");
        assert_eq!(
            fs::read_to_string(theme.join("media").join("three.png")).expect("copied"),
            "3"
        );
        assert_eq!(target.list(), ["one.txt", "three.png", "two.png"]);

        add_file(&target, &picked(&scratch, "one.txt", "new")).expect("replaced");
        assert_eq!(
            fs::read_to_string(theme.join("media").join("one.txt")).expect("replaced"),
            "new"
        );
        assert!(
            !left_over(&theme.join("media"), ".sucrose-copy"),
            "no temporary file stays"
        );
    }

    #[test]
    fn a_file_picked_from_the_folder_itself_is_already_in_place() {
        let (_scratch, mut host, theme) = files_setup("add-in-place");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let target = host.file_target("calls", "picture").expect("target");

        let name = add_file(&target, &theme.join("media").join("two.png")).expect("in place");

        assert_eq!(name, "two.png");
        assert_eq!(
            fs::read_to_string(theme.join("media").join("two.png")).expect("kept"),
            "2"
        );
    }

    #[test]
    fn a_file_the_filter_does_not_accept_a_missing_file_and_a_folder_are_refused_before_anything_is_copied() {
        let (scratch, mut host, theme) = files_setup("add-refused");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let target = host.file_target("calls", "picture").expect("target");

        assert_eq!(
            add_file(&target, &picked(&scratch, "movie.mp4", "x")),
            Err(PropertyFileOutcome::Refused)
        );
        assert_eq!(
            add_file(&target, &scratch.path("Picked").join("missing.png")),
            Err(PropertyFileOutcome::AccessDenied)
        );
        let folder = scratch.path("Picked").join("folder.png");
        fs::create_dir_all(&folder).expect("folder");
        assert_eq!(add_file(&target, &folder), Err(PropertyFileOutcome::AccessDenied));
        assert!(!theme.join("media").join("movie.mp4").exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_another_process_holds_open_is_in_use() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let (scratch, mut host, theme) = files_setup("add-locked");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let target = host.file_target("calls", "picture").expect("target");
        let path = picked(&scratch, "locked.png", "x");
        let _held = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&path)
            .expect("hold the file");

        assert_eq!(add_file(&target, &path), Err(PropertyFileOutcome::InUse));
        assert!(!theme.join("media").join("locked.png").exists());
    }

    #[test]
    fn only_a_listed_file_is_deleted_and_never_a_path() {
        let (scratch, mut host, theme) = files_setup("delete-file");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");
        let target = host.file_target("calls", "picture").expect("target");
        fs::write(theme.join("secret.txt"), "keep").expect("outside the folder");
        fs::write(theme.join("media").join("other.mp4"), "keep").expect("not listed");

        for name in [
            "../secret.txt",
            "..\\secret.txt",
            "other.mp4",
            "missing.txt",
            "",
            "media/one.txt",
        ] {
            assert_eq!(
                delete_file(&target, name),
                Err(PropertyFileOutcome::Refused),
                "{name:?}"
            );
        }
        assert!(theme.join("secret.txt").exists() && theme.join("media").join("other.mp4").exists());
        delete_file(&target, "two.png").expect("deleted");

        assert_eq!(target.list(), ["one.txt"]);
        drop(scratch);
    }

    #[test]
    fn after_a_delete_the_value_moves_to_the_file_before_it_and_stays_when_it_was_another_file() {
        let before = ["a.png".to_owned(), "b.png".to_owned(), "c.png".to_owned()];
        let without = |name: &str| -> Vec<String> { before.iter().filter(|file| *file != name).cloned().collect() };

        assert_eq!(
            value_after_delete("b.png", "b.png", &before, &without("b.png")),
            "a.png"
        );
        assert_eq!(
            value_after_delete("a.png", "a.png", &before, &without("a.png")),
            "b.png"
        );
        assert_eq!(
            value_after_delete("c.png", "a.png", &before, &without("a.png")),
            "c.png"
        );
        assert_eq!(value_after_delete("a.png", "a.png", &["a.png".to_owned()], &[]), "");
    }

    #[test]
    fn choosing_a_file_changes_the_value_and_the_write_is_due() {
        let (scratch, mut host, theme) = files_setup("file-chosen");
        host.open("calls", PropertiesKind::Base, &theme).expect("open");

        let control = host
            .file_chosen("calls", "picture", "two.png", Instant::now())
            .expect("the control");

        assert!(control.contains("\"two.png\""), "{control}");
        assert_eq!(host.file_value("calls", "picture").as_deref(), Some("two.png"));
        assert!(host.next_due().is_some());
        host.close("calls");
        assert!(working_copy(&scratch).contains("two.png"));
        assert!(host.file_chosen("calls", "amount", "x", Instant::now()).is_none());
    }
}

//! Installing a store theme (STOR-04, FMT-05): the listing of the theme's folder on Soferity, the checks of every entry
//! before anything is written, and the download of every file into a folder the caller names.
//!
//! Everything the store sends is untrusted (05-RESEARCH Pitfalls 9 and 10): a name or a path never holds a separator or
//! `..`, a path stays under `Store/<Source>/<Key>`, a download address is on the origin of the base address, and each file
//! must be exactly as long as the listing says (the listing's `sha` is a hash of the size text, not of the content, so it
//! is not used). The crate only reads: every request is a GET through [`sucrose_http::Client`].

use std::{
    collections::hash_map::RandomState,
    fs,
    hash::{BuildHasher as _, Hasher as _},
    io,
    path::Path,
    sync::atomic::AtomicBool,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;
use sucrose_http::{Client, ErrorKind, HttpError};

use crate::{cache::is_plain_name, encode_spaces, plain_url_part};

/// The most files one theme may have.
pub const MAX_FILES: usize = 2_000;

/// The most folder levels below the theme folder.
pub const MAX_DEPTH: usize = 8;

/// The most distinct folders (and so folder listing requests) one theme may have, apart from its top folder.
pub const MAX_FOLDERS: usize = 200;

/// The most bytes one file of a theme may have.
pub const MAX_FILE_BYTES: u64 = 2 << 30;

/// The most bytes all files of a theme may have together.
pub const MAX_TOTAL_BYTES: u64 = 4 << 30;

/// The most bytes a folder listing may have.
const LISTING_CAP: u64 = 4 << 20;

/// The length of the key a theme gets in the library (the legacy `GenerateString(Chars, 25)`).
pub const KEY_LENGTH: usize = 25;

/// The characters of a library key (the legacy `SMMVA.Chars`: A-Z, a-z and 0-9).
const KEY_CHARS: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// The folder the server's file paths start with.
const STORE_FOLDER: &str = "Store";

/// What an entry of a listing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A file (`"type": "file"`).
    File,
    /// A folder (`"type": "dir"`), listed again.
    Dir,
    /// Anything else; it is not downloaded.
    Other,
}

/// One entry of a folder listing, with the fields the legacy `Contents` class reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingEntry {
    /// The file or folder name.
    pub name: String,
    /// The path on the server, `Store/<Source>/<Key>/...`.
    pub path: String,
    /// The size in bytes the listing gives (0 for a folder).
    pub size: u64,
    /// File, folder or something else.
    pub kind: EntryKind,
    /// Where a file is downloaded from.
    pub download_url: String,
}

/// Why a theme could not be downloaded.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// A request failed.
    #[error("a store request failed: {0}")]
    Http(#[from] HttpError),
    /// The listing or a downloaded file is not what the store promised; nothing from it is kept.
    #[error("the store theme was refused: {0}")]
    Refused(String),
    /// A file or folder of the download could not be written.
    #[error("a downloaded file could not be written: {0}")]
    Io(#[from] io::Error),
}

impl InstallError {
    /// Whether the cause is that the network or the host cannot be reached.
    #[must_use]
    pub fn is_unreachable(&self) -> bool {
        matches!(self, Self::Http(error) if error.kind() == ErrorKind::Unreachable)
    }
}

#[derive(Deserialize)]
struct RawEntry {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    size: Option<i64>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    download_url: Option<String>,
}

/// Reads a folder listing: a JSON array of entries. An entry whose `type` is neither `file` nor `dir` is kept as
/// [`EntryKind::Other`]; a negative size is refused.
///
/// # Errors
///
/// [`InstallError::Refused`] when the text is not a listing.
pub fn parse_listing(bytes: &[u8]) -> Result<Vec<ListingEntry>, InstallError> {
    let raw: Vec<RawEntry> = serde_json::from_slice(bytes)
        .map_err(|error| InstallError::Refused(format!("the listing is not valid: {error}")))?;
    raw.into_iter()
        .map(|entry| {
            let size = match entry.size {
                None => 0,
                Some(size) => {
                    u64::try_from(size).map_err(|_| InstallError::Refused("an entry has a negative size".to_owned()))?
                }
            };
            Ok(ListingEntry {
                name: entry.name.unwrap_or_default(),
                path: entry.path.unwrap_or_default(),
                size,
                kind: match entry.kind.as_deref() {
                    Some("file") => EntryKind::File,
                    Some("dir") => EntryKind::Dir,
                    _ => EntryKind::Other,
                },
                download_url: entry.download_url.unwrap_or_default(),
            })
        })
        .collect()
}

/// The scheme and authority of `base` (`https://sucrose.soferity.com`), without a trailing slash.
fn origin_of(base: &str) -> &str {
    let base = base.trim_end_matches('/');
    let after_scheme = base.find("://").map_or(0, |at| at + 3);
    let end = base[after_scheme..]
        .find('/')
        .map_or(base.len(), |at| after_scheme + at);
    &base[..end]
}

/// Whether `name` is one name that is safe to create on every system: a plain name (no separator, not only dots, none of the
/// characters a Windows file name cannot hold), no trailing dot or space, and not a Windows device name (`CON`, `NUL`,
/// `COM1`, ... with or without an extension), which would write to a device instead of a file.
fn is_safe_name(name: &str) -> bool {
    if !is_plain_name(name) || name.ends_with(['.', ' ']) {
        return false;
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|number| number.len() == 1 && number.as_bytes()[0].is_ascii_digit() && number != "0")
        });
    !device
}

/// Whether `part` (a source or a key of the index) can be put into an address as it is: plain, and without the characters
/// that start a query or a fragment.
fn plain_theme_name(part: &str) -> bool {
    plain_url_part(part) && !part.contains(['?', '#'])
}

/// The path of `entry` below the theme folder (`sub/file.txt`), after the entry has been checked.
fn relative_path<'a>(entry: &'a ListingEntry, source: &str, key: &str) -> Option<&'a str> {
    entry.path.strip_prefix(&format!("{STORE_FOLDER}/{source}/{key}/"))
}

/// Checks one entry of a listing before anything is written: a safe name; a path under `Store/<Source>/<Key>` whose parts
/// are safe names and whose last part is the name; for a file a download address on the origin of `base`, with no control
/// character, backslash or `..` part, and a size within [`MAX_FILE_BYTES`]. An entry of another kind is not checked, it is
/// not used.
///
/// # Errors
///
/// [`InstallError::Refused`] with what is wrong.
pub fn check_entry(entry: &ListingEntry, base: &str, source: &str, key: &str) -> Result<(), InstallError> {
    let refuse = |what: &str| Err(InstallError::Refused(format!("an entry {what}")));
    if entry.kind == EntryKind::Other {
        return Ok(());
    }
    if !plain_theme_name(source) || !plain_theme_name(key) {
        return refuse("is listed for a theme with a name that is not allowed");
    }
    if !is_safe_name(&entry.name) {
        return refuse("has a name that is not allowed");
    }
    let Some(relative) = relative_path(entry, source, key) else {
        return refuse("is outside the theme folder");
    };
    let mut last = "";
    for part in relative.split('/') {
        if !is_safe_name(part) {
            return refuse("has a path that is not allowed");
        }
        last = part;
    }
    if last != entry.name {
        return refuse("has a name that is not the end of its path");
    }
    if entry.kind == EntryKind::File {
        let origin = origin_of(base);
        let on_origin = entry
            .download_url
            .strip_prefix(origin)
            .is_some_and(|rest| rest.starts_with('/') && !rest.starts_with("//"));
        if !on_origin || !plain_url_part(&entry.download_url) {
            return refuse("has a download address outside the store");
        }
        if entry.size > MAX_FILE_BYTES {
            return refuse("is larger than the allowed size");
        }
    }
    Ok(())
}

/// One file to download: where it goes below the theme folder and the entry that names it.
struct Planned {
    /// The path below the theme folder, parts separated by `/`.
    relative: String,
    entry: ListingEntry,
}

fn list_folder(
    client: &Client,
    base: &str,
    source: &str,
    key: &str,
    sub: &str,
) -> Result<Vec<ListingEntry>, InstallError> {
    let mut url = format!(
        "{}/v8/Kernel/File/{STORE_FOLDER}/{source}/{key}",
        base.trim_end_matches('/')
    );
    if !sub.is_empty() {
        url.push('/');
        url.push_str(sub);
    }
    let bytes = client
        .get_bytes(&encode_spaces(&url), LISTING_CAP)
        .map_err(|error| match error {
            HttpError::TooLarge { .. } => InstallError::Refused("a listing is too large".to_owned()),
            other => InstallError::Http(other),
        })?;
    parse_listing(&bytes)
}

/// Lists the whole theme, folders included, and checks every entry; nothing is written.
fn plan(client: &Client, base: &str, source: &str, key: &str) -> Result<Vec<Planned>, InstallError> {
    plan_with(
        &mut |sub| list_folder(client, base, source, key, sub),
        base,
        source,
        key,
    )
}

/// The walk of [`plan`] over any lister (the listing of the folder `sub` below the theme folder, empty for the top).
/// The store answer is untrusted, so the walk is bounded in requests as well as in files and bytes: a folder is listed
/// once (a name that comes again, in any letter case, is skipped, which also ends a folder that names itself) and at most
/// [`MAX_FOLDERS`] folders are accepted.
fn plan_with(
    list: &mut dyn FnMut(&str) -> Result<Vec<ListingEntry>, InstallError>,
    base: &str,
    source: &str,
    key: &str,
) -> Result<Vec<Planned>, InstallError> {
    let mut files: Vec<Planned> = Vec::new();
    let mut total = 0_u64;
    // Folders already queued, by lower-case path: a Windows folder name is not case sensitive.
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    // Folders still to list, each with its path below the theme folder and its depth.
    let mut pending: Vec<(String, usize)> = vec![(String::new(), 0)];
    while let Some((sub, depth)) = pending.pop() {
        for entry in list(&sub)? {
            check_entry(&entry, base, source, key)?;
            let Some(relative) = relative_path(&entry, source, key).map(str::to_owned) else {
                continue;
            };
            match entry.kind {
                EntryKind::File => {
                    total = total.saturating_add(entry.size);
                    if files.len() >= MAX_FILES || total > MAX_TOTAL_BYTES {
                        return Err(InstallError::Refused(
                            "the theme is larger than the allowed size".to_owned(),
                        ));
                    }
                    files.push(Planned { relative, entry });
                }
                EntryKind::Dir => {
                    if depth + 1 > MAX_DEPTH {
                        return Err(InstallError::Refused("the theme has too many folder levels".to_owned()));
                    }
                    if !seen.insert(relative.to_ascii_lowercase()) {
                        continue;
                    }
                    if seen.len() > MAX_FOLDERS {
                        return Err(InstallError::Refused("the theme has too many folders".to_owned()));
                    }
                    pending.push((relative, depth + 1));
                }
                EntryKind::Other => {}
            }
        }
    }
    if files.is_empty() {
        return Err(InstallError::Refused("the theme has no files".to_owned()));
    }
    // The order of the listing, folders after the files of their parent, is not a promise; sort for a stable walk.
    files.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(files)
}

/// The percent the progress shows: bytes against the size of the wallpaper in the index when that is above 0, else files
/// against files; never 100, which is for the finished install.
fn percent(total_size: u64, done_bytes: u64, done_files: usize, files: usize) -> u8 {
    let value = if total_size > 0 {
        u128::from(done_bytes) * 100 / u128::from(total_size)
    } else {
        done_files as u128 * 100 / files.max(1) as u128
    };
    u8::try_from(value.min(99)).unwrap_or(99)
}

/// Downloads the theme `<source>/<key>` into `dir` (created): the folder is listed (also its folders), every entry is
/// checked, and only then are files written, each through [`Client::download_to`] with its listed size as the cap and an
/// exact size check afterwards. `total_size` is the wallpaper's `Size` from the index: above 0 the progress is in bytes,
/// else per file. `progress` gets a percent between 0 and 99 whenever it changes. Returns the bytes written. On an error
/// what was written stays; the caller removes `dir`.
///
/// # Errors
///
/// An [`InstallError`].
pub fn download_theme(
    client: &Client,
    base: &str,
    source: &str,
    key: &str,
    dir: &Path,
    total_size: u64,
    progress: &mut dyn FnMut(u8),
) -> Result<u64, InstallError> {
    if !plain_theme_name(source) || !plain_theme_name(key) {
        return Err(InstallError::Refused(
            "the theme has a name that is not allowed".to_owned(),
        ));
    }
    let files = plan(client, base, source, key)?;
    fs::create_dir_all(dir)?;
    // An install is not cancelled in this round: a flag nothing sets.
    let never = AtomicBool::new(false);
    let mut done_bytes = 0_u64;
    let mut reported = u8::MAX;
    let mut report = |value: u8, progress: &mut dyn FnMut(u8)| {
        if value != reported {
            reported = value;
            progress(value);
        }
    };
    report(0, progress);
    for (number, file) in files.iter().enumerate() {
        let mut destination = dir.to_path_buf();
        destination.extend(file.relative.split('/'));
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let before = done_bytes;
        let files_before = number;
        let count = files.len();
        let url = encode_spaces(&file.entry.download_url);
        client
            .download_to(&url, &destination, file.entry.size, &never, &mut |received, _| {
                report(percent(total_size, before + received, files_before, count), progress);
            })
            .map_err(|error| match error {
                HttpError::TooLarge { .. } => InstallError::Refused(format!(
                    "a file is longer than the {} bytes the listing gives",
                    file.entry.size
                )),
                other => InstallError::Http(other),
            })?;
        let written = fs::metadata(&destination)?.len();
        if written != file.entry.size {
            return Err(InstallError::Refused(format!(
                "a file has {written} bytes and the listing gives {}",
                file.entry.size
            )));
        }
        done_bytes += written;
        report(percent(total_size, done_bytes, number + 1, count), progress);
    }
    Ok(done_bytes)
}

/// A library key that `exists` says nobody uses: [`KEY_LENGTH`] characters from A-Z, a-z and 0-9. The caller's closure
/// answers for the library folder, the staging folder (`<key>.tmp`) and the download folder.
pub fn install_key(exists: impl Fn(&str) -> bool) -> String {
    let hasher = RandomState::new();
    let mut counter = 0_u64;
    loop {
        let key: String = (0..KEY_LENGTH)
            .map(|_| {
                counter += 1;
                let mut state = hasher.build_hasher();
                state.write_u64(counter);
                state.write_u128(
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |elapsed| elapsed.as_nanos()),
                );
                state.write_u32(std::process::id());
                let value = state.finish();
                // The high bits of the hash are the best mixed.
                char::from(KEY_CHARS[usize::try_from(value >> 40).unwrap_or(0) % KEY_CHARS.len()])
            })
            .collect();
        if !exists(&key) {
            return key;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://sucrose.soferity.com";

    fn file(name: &str, path: &str, url: &str) -> ListingEntry {
        ListingEntry {
            name: name.to_owned(),
            path: path.to_owned(),
            size: 10,
            kind: EntryKind::File,
            download_url: url.to_owned(),
        }
    }

    fn good() -> ListingEntry {
        file(
            "a b.txt",
            "Store/src/Nature/Key 1/a b.txt",
            "https://sucrose.soferity.com/Store/src/Nature/Key 1/a b.txt",
        )
    }

    fn check(entry: &ListingEntry) -> Result<(), InstallError> {
        check_entry(entry, BASE, "src/Nature", "Key 1")
    }

    #[test]
    fn store_install_a_listed_file_under_the_theme_is_accepted() {
        assert!(check(&good()).is_ok());
        let nested = file(
            "x.png",
            "Store/src/Nature/Key 1/sub/deep/x.png",
            "https://sucrose.soferity.com/Store/src/Nature/Key 1/sub/deep/x.png",
        );
        assert!(check(&nested).is_ok());
        let folder = ListingEntry {
            kind: EntryKind::Dir,
            download_url: String::new(),
            ..file("sub", "Store/src/Nature/Key 1/sub", "")
        };
        assert!(check(&folder).is_ok());
    }

    fn folder(path: &str) -> ListingEntry {
        let name = path.rsplit('/').next().unwrap_or(path);
        ListingEntry {
            kind: EntryKind::Dir,
            download_url: String::new(),
            ..file(name, &format!("Store/src/Nature/Key 1/{path}"), "")
        }
    }

    fn walk(
        list: &mut dyn FnMut(&str) -> Result<Vec<ListingEntry>, InstallError>,
    ) -> Result<Vec<Planned>, InstallError> {
        plan_with(list, BASE, "src/Nature", "Key 1")
    }

    #[test]
    fn store_install_a_folder_that_names_itself_or_twice_is_listed_once() {
        let mut requests = Vec::new();
        let result = walk(&mut |sub| {
            requests.push(sub.to_owned());
            Ok(match sub {
                "" => vec![good(), folder("sub"), folder("sub"), folder("SUB")],
                // A listing that names its own folder.
                _ => vec![folder("sub")],
            })
        });
        assert_eq!(result.expect("the walk ends").len(), 1);
        assert_eq!(requests, vec![String::new(), "sub".to_owned()]);
    }

    #[test]
    fn store_install_a_listing_with_too_many_folders_is_refused() {
        let mut requests = 0_usize;
        let result = walk(&mut |sub| {
            requests += 1;
            Ok(if sub.is_empty() {
                (0..=MAX_FOLDERS).map(|n| folder(&format!("d{n}"))).collect()
            } else {
                Vec::new()
            })
        });
        assert!(matches!(result, Err(InstallError::Refused(_))));
        // Refused while reading the top listing: no folder was requested.
        assert_eq!(requests, 1);
        // Exactly MAX_FOLDERS folders are fine.
        let result = walk(&mut |sub| {
            Ok(if sub.is_empty() {
                let mut all: Vec<ListingEntry> = (0..MAX_FOLDERS).map(|n| folder(&format!("d{n}"))).collect();
                all.push(good());
                all
            } else {
                Vec::new()
            })
        });
        assert_eq!(result.expect("within the cap").len(), 1);
    }

    #[test]
    fn store_install_names_with_a_separator_dots_or_nothing_are_refused() {
        for name in [
            "", ".", "..", "...", "a/b", "a\\b", "..\\x", "../x", "a:b", "a*b", "a?b", "a\"b", "a|b", "con", "NUL.txt",
            "Com1", "lpt9.x", "dot.", "space ",
        ] {
            let mut entry = good();
            entry.name = name.to_owned();
            entry.path = format!("Store/src/Nature/Key 1/{name}");
            assert!(check(&entry).is_err(), "name {name:?}");
        }
        // The names of ordinary files that only look like device names are fine.
        for name in ["console.js", "com10.txt", "com0", "auxiliary", "nul-1"] {
            let mut entry = good();
            entry.name = name.to_owned();
            entry.path = format!("Store/src/Nature/Key 1/{name}");
            assert!(check(&entry).is_ok(), "name {name:?}");
        }
    }

    #[test]
    fn store_install_paths_outside_the_theme_folder_are_refused() {
        for path in [
            "",
            "a b.txt",
            "Store/src/Nature/Other/a b.txt",
            "Store/src/Nature/Key 1/../a b.txt",
            "Store/src/Nature/Key 1/sub/../a b.txt",
            "Store/src/Nature/Key 1//a b.txt",
            "Store/src/Nature/Key 1/a b.txt/",
            "Store/src/Nature/Key 1/sub\\a b.txt",
            "Store/src/Nature/Key 10/a b.txt",
            "/Store/src/Nature/Key 1/a b.txt",
            "Store/src/Nature/Key 1/other.txt",
        ] {
            let mut entry = good();
            entry.path = path.to_owned();
            assert!(check(&entry).is_err(), "path {path:?}");
        }
    }

    #[test]
    fn store_install_a_download_address_off_the_origin_is_refused() {
        for url in [
            "",
            "http://sucrose.soferity.com/Store/src/Nature/Key 1/a b.txt",
            "https://evil.example/Store/src/Nature/Key 1/a b.txt",
            "https://sucrose.soferity.com.evil.example/a",
            "https://sucrose.soferity.com@evil.example/a",
            "https://sucrose.soferity.com",
            "https://sucrose.soferity.com//evil.example/a",
            "https://sucrose.soferity.com/Store/../../a",
            "https://sucrose.soferity.com/a\\b",
            "https://sucrose.soferity.com/a\nb",
            "/Store/src/Nature/Key 1/a b.txt",
            "file:///C:/a",
        ] {
            let mut entry = good();
            entry.download_url = url.to_owned();
            assert!(check(&entry).is_err(), "address {url:?}");
        }
    }

    #[test]
    fn store_install_a_theme_name_that_could_climb_is_refused() {
        assert!(check_entry(&good(), BASE, "src/../x", "Key 1").is_err());
        assert!(check_entry(&good(), BASE, "src/Nature", "..").is_err());
        assert!(check_entry(&good(), BASE, "src/Nature", "").is_err());
    }

    #[test]
    fn store_install_an_oversized_file_is_refused() {
        let mut entry = good();
        entry.size = MAX_FILE_BYTES + 1;
        assert!(check(&entry).is_err());
        entry.size = MAX_FILE_BYTES;
        assert!(check(&entry).is_ok());
    }

    #[test]
    fn store_install_the_listing_is_read_with_the_legacy_fields() {
        let listing = br#"[
            {"name":"a.txt","path":"Store/s/k/a.txt","sha":"x","size":3,"url":"u","download_url":"https://h/a","type":"file"},
            {"name":"sub","path":"Store/s/k/sub","type":"dir"},
            {"name":"odd","path":"Store/s/k/odd","type":"symlink"}
        ]"#;
        let entries = parse_listing(listing).expect("a listing");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].kind, EntryKind::File);
        assert_eq!((entries[0].size, entries[0].download_url.as_str()), (3, "https://h/a"));
        assert_eq!(entries[1].kind, EntryKind::Dir);
        assert_eq!(entries[2].kind, EntryKind::Other);
        assert!(parse_listing(b"{}").is_err());
        assert!(parse_listing(b"not json").is_err());
        assert!(parse_listing(br#"[{"name":"a","size":-1,"type":"file"}]"#).is_err());
    }

    #[test]
    fn store_install_a_key_is_25_characters_of_letters_and_digits_and_never_a_used_one() {
        let key = install_key(|_| false);
        assert_eq!(key.len(), KEY_LENGTH);
        assert!(key.bytes().all(|byte| byte.is_ascii_alphanumeric()), "{key}");
        let again = install_key(|_| false);
        assert_ne!(key, again, "two keys are not the same");

        // The first nine answers say "used"; the key that is returned is the tenth.
        let asked = std::cell::RefCell::new(Vec::new());
        let picked = install_key(|key| {
            let mut asked = asked.borrow_mut();
            asked.push(key.to_owned());
            asked.len() < 10
        });
        let asked = asked.into_inner();
        assert_eq!(asked.len(), 10);
        assert_eq!(asked.last(), Some(&picked));
        assert!(asked[..9].iter().all(|used| *used != picked));
    }

    #[test]
    fn store_install_the_origin_is_scheme_and_authority() {
        assert_eq!(
            origin_of("https://sucrose.soferity.com"),
            "https://sucrose.soferity.com"
        );
        assert_eq!(
            origin_of("https://sucrose.soferity.com/"),
            "https://sucrose.soferity.com"
        );
        assert_eq!(origin_of("http://127.0.0.1:5000/x/y"), "http://127.0.0.1:5000");
    }

    #[test]
    fn store_install_the_percent_is_bytes_when_the_size_is_known_else_files_and_never_100() {
        assert_eq!(percent(200, 50, 0, 4), 25);
        assert_eq!(percent(200, 400, 0, 4), 99);
        assert_eq!(percent(0, 0, 1, 4), 25);
        assert_eq!(percent(0, 0, 4, 4), 99);
        assert_eq!(percent(0, 0, 0, 0), 0);
    }
}

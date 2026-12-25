//! The virtual origin of web wallpapers (D-14) and the one function that maps a request path to a file (SEC-02).
//!
//! Every theme page is served from [`ORIGIN`], in WKWebView from [`WEBKIT_ORIGIN`] (06-CONTEXT D-41, see [`Origin`]):
//! one host and one set of rules under two schemes, and each engine reads the addresses of its own only. A request is answered from the theme folder first and the
//! generated-content folder second (the legacy lookup order). [`resolve`] is pure in the sense that matters for
//! security: it holds no state and opens no file, so parallel requests resolve independently.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

use crate::mime;

/// What a path segment keeps unescaped: the unreserved characters.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// The origin CEF and WebView2 serve every web wallpaper from; its storage (localStorage, IndexedDB, cookies) is bound
/// to it.
pub const ORIGIN: &str = "https://sucrose.wallpaper.engine/";
/// The host of both origins: the only host Sucrose handles; every other address keeps the engine's own networking.
pub const HOST: &str = "sucrose.wallpaper.engine";
/// The longest URL path (bytes, before decoding) the resolver looks at; a longer one is refused.
pub const MAX_PATH_BYTES: usize = 2048;

/// The custom scheme of [`WEBKIT_ORIGIN`].
pub const WEBKIT_SCHEME: &str = "sucrose-wallpaper";
/// The origin of the pages in WKWebView, which takes no handler of its own for https (06-CONTEXT D-41); the storage of
/// those pages is bound to it.
pub const WEBKIT_ORIGIN: &str = "sucrose-wallpaper://sucrose.wallpaper.engine/";

/// The origin a web engine serves theme pages from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// [`ORIGIN`].
    Https,
    /// [`WEBKIT_ORIGIN`].
    WebKit,
}

impl Origin {
    /// The address of the origin.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Https => ORIGIN,
            Self::WebKit => WEBKIT_ORIGIN,
        }
    }

    /// The scheme of the origin.
    #[must_use]
    pub const fn scheme(self) -> &'static str {
        match self {
            Self::Https => "https",
            Self::WebKit => WEBKIT_SCHEME,
        }
    }
}

/// Why a request path was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Reject {
    /// No file name at all (the root).
    #[error("empty path")]
    Empty,
    /// A NUL character (also encoded as %00).
    #[error("NUL in path")]
    Nul,
    /// A backslash (also encoded as %5c).
    #[error("backslash in path")]
    Backslash,
    /// A drive letter, a stream name or any other colon.
    #[error("drive letter or colon in path")]
    DriveOrColon,
    /// A leading double slash (UNC).
    #[error("UNC path")]
    Unc,
    /// A `..` segment.
    #[error("parent directory segment")]
    Dots,
    /// An escape that decodes to another escape (%252e): never decoded twice, so refused.
    #[error("double-encoded path")]
    DoubleEncoded,
    /// The path decodes to bytes that are not UTF-8.
    #[error("path is not valid UTF-8")]
    BadUtf8,
    /// The path is longer than [`MAX_PATH_BYTES`].
    #[error("path is too long")]
    TooLong,
    /// The file lies outside the root (a junction or link leads out).
    #[error("outside the served folders")]
    Outside,
    /// Nothing there, or a folder.
    #[error("not a file")]
    NotAFile,
    /// The file system refused the lookup.
    #[error("file system error")]
    Io,
}

impl Reject {
    /// Whether the reason is a traversal attempt rather than a page asking for a file that is not there.
    #[must_use]
    pub fn is_traversal(self) -> bool {
        !matches!(self, Self::Empty | Self::NotAFile | Self::Io)
    }
}

/// A file the origin serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedFile {
    /// The canonical path of the file.
    pub path: PathBuf,
    /// Its length in bytes.
    pub len: u64,
    /// Its MIME type.
    pub mime: &'static str,
    /// The index in the roots slice of the folder it was found in.
    pub root: usize,
}

/// What a `Range` header asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    /// The whole file (no range, several ranges, or a header that cannot be read).
    Full,
    /// Bytes `start..=end`.
    Partial {
        /// First byte.
        start: u64,
        /// Last byte (inclusive).
        end: u64,
    },
    /// The range starts past the end of the file.
    Unsatisfiable,
}

/// Maps a request path to a file under one of `roots` (the theme folder, then the generated-content folder).
///
/// Only the URL path counts: the query and fragment are dropped, the rest is decoded once. A NUL, backslash, colon,
/// leading `//` or `..` segment is refused, and so is an escape that decodes to another escape. The candidate is
/// then canonicalized and must lie under the canonical root, so a junction or link that leads out is refused, and a
/// folder is not a file. The function holds no state and never opens a file.
pub fn resolve(url_path: &str, roots: &[&Path]) -> Result<ResolvedFile, Reject> {
    let path = url_path.split(['?', '#']).next().unwrap_or_default();
    if path.is_empty() {
        return Err(Reject::Empty);
    }
    if path.len() > MAX_PATH_BYTES {
        return Err(Reject::TooLong);
    }
    let decoded = percent_decode_str(path).decode_utf8().map_err(|_| Reject::BadUtf8)?;
    // A second decode that changes the text means the escape was itself escaped: refuse, never decode twice.
    if percent_decode_str(&decoded).decode_utf8_lossy() != decoded {
        return Err(Reject::DoubleEncoded);
    }
    if decoded.contains('\0') {
        return Err(Reject::Nul);
    }
    if decoded.contains('\\') {
        return Err(Reject::Backslash);
    }
    if decoded.starts_with("//") {
        return Err(Reject::Unc);
    }
    let relative = decoded.trim_start_matches('/');
    if relative.is_empty() {
        return Err(Reject::Empty);
    }
    if relative.contains(':') {
        return Err(Reject::DriveOrColon);
    }
    if relative.split('/').any(is_dots_segment) {
        return Err(Reject::Dots);
    }

    let mut outside = false;
    let mut failed = false;
    for (index, root) in roots.iter().enumerate() {
        let Ok(root) = root.canonicalize() else {
            // A root that does not exist (no generated content yet) serves nothing.
            continue;
        };
        let canonical = match root.join(relative).canonicalize() {
            Ok(canonical) => canonical,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                failed = true;
                continue;
            }
        };
        if !canonical.starts_with(&root) {
            outside = true;
            continue;
        }
        let Ok(metadata) = fs::metadata(&canonical) else {
            failed = true;
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let mime = canonical
            .extension()
            .and_then(|ext| ext.to_str())
            .map_or(mime::DEFAULT, mime::mime_for);
        return Ok(ResolvedFile {
            path: canonical,
            len: metadata.len(),
            mime,
            root: index,
        });
    }
    Err(if outside {
        Reject::Outside
    } else if failed {
        Reject::Io
    } else {
        Reject::NotAFile
    })
}

/// A `..` segment, or one that Windows would treat as such because it is only dots and spaces.
fn is_dots_segment(segment: &str) -> bool {
    segment == ".." || (segment.len() >= 2 && segment.chars().all(|c| c == '.' || c == ' '))
}

/// The path (with query and fragment) of an https address on the virtual host, or `None` for any other address.
#[must_use]
pub fn url_path(url: &str) -> Option<&str> {
    url_path_on(Origin::Https, url)
}

/// The path (with query and fragment) of an address of `origin` (its scheme and the virtual host, without a port or a
/// user name), or `None` for any other address, the other origin's included.
#[must_use]
pub fn url_path_on(origin: Origin, url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(origin.scheme()) {
        return None;
    }
    let host = rest.get(..HOST.len())?;
    if !host.eq_ignore_ascii_case(HOST) {
        return None;
    }
    let tail = &rest[HOST.len()..];
    // The host must end here: `sucrose.wallpaper.engine.evil.example` is another host.
    match tail.chars().next() {
        None | Some('/' | '?' | '#') => Some(tail),
        Some(_) => None,
    }
}

/// The https address of a theme's page: the origin plus the path of `source` (absolute under `theme_dir`, or already
/// relative) with every segment percent-encoded.
#[must_use]
pub fn page_url(theme_dir: &Path, source: &str) -> String {
    page_url_on(Origin::Https, theme_dir, source)
}

/// [`page_url`] on `origin`.
#[must_use]
pub fn page_url_on(origin: Origin, theme_dir: &Path, source: &str) -> String {
    let source = slashes(source);
    let theme = slashes(&theme_dir.to_string_lossy());
    let relative = match source.get(..theme.len()) {
        Some(head)
            if !theme.is_empty() && head.eq_ignore_ascii_case(&theme) && source[theme.len()..].starts_with('/') =>
        {
            &source[theme.len()..]
        }
        _ => &source,
    };
    let origin = origin.as_str();
    let mut url = String::from(origin.trim_end_matches('/'));
    for segment in relative
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
    {
        url.push('/');
        url.extend(utf8_percent_encode(segment, SEGMENT));
    }
    if url.len() == origin.len() - 1 {
        url.push('/');
    }
    url
}

/// A path with forward slashes and without the verbatim prefix, for comparing and encoding.
fn slashes(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.strip_prefix("//?/").map_or(path.clone(), str::to_owned)
}

/// Reads a `Range` request header against a file of `len` bytes.
#[must_use]
pub fn byte_range(header: &str, len: u64) -> ByteRange {
    let Some(spec) = header.trim().strip_prefix("bytes=") else {
        return ByteRange::Full;
    };
    // One range only: several ranges are answered with the whole file, which a client always has to accept.
    let spec = spec.trim();
    let Some((first, last)) = spec.split_once('-') else {
        return ByteRange::Full;
    };
    let (first, last) = (first.trim(), last.trim());
    let number = |text: &str| -> Option<u64> {
        if text.bytes().all(|byte| byte.is_ascii_digit()) {
            text.parse().ok()
        } else {
            None
        }
    };
    let Some(last_byte) = len.checked_sub(1) else {
        // An empty file has no byte to ask for, but only a readable range may be refused.
        let readable = (!first.is_empty() && number(first).is_some()) || (first.is_empty() && number(last).is_some());
        return if readable {
            ByteRange::Unsatisfiable
        } else {
            ByteRange::Full
        };
    };
    match (first.is_empty(), last.is_empty()) {
        (true, true) => ByteRange::Full,
        // `-n`: the last n bytes.
        (true, false) => match number(last) {
            None => ByteRange::Full,
            Some(0) => ByteRange::Unsatisfiable,
            Some(count) => ByteRange::Partial {
                start: len.saturating_sub(count),
                end: last_byte,
            },
        },
        // `a-` and `a-b`.
        (false, _) => {
            let Some(start) = number(first) else {
                return ByteRange::Full;
            };
            let end = if last.is_empty() {
                last_byte
            } else {
                match number(last) {
                    Some(end) if end >= start => end.min(last_byte),
                    _ => return ByteRange::Full,
                }
            };
            if start > last_byte {
                ByteRange::Unsatisfiable
            } else {
                ByteRange::Partial { start, end }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicU32, Ordering},
    };

    use super::*;

    /// A scratch folder under the temp folder, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "sucrose-origin-{name}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create scratch folder");
            Self(dir)
        }

        fn file(&self, rel: &str, body: &str) {
            let path = self.0.join(rel);
            fs::create_dir_all(path.parent().expect("parent")).expect("create folders");
            fs::write(path, body).expect("write file");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn origin_finds_a_theme_file() {
        let theme = Scratch::new("theme");
        let content = Scratch::new("content");
        theme.file("index.html", "<html>");

        let file = resolve("/index.html", &[&theme.0, &content.0]).expect("resolves");

        assert_eq!(file.len, 6);
        assert_eq!(file.mime, "text/html");
        assert_eq!(file.root, 0);
        assert!(file.path.ends_with("index.html"));
    }

    #[test]
    fn origin_finds_a_name_present_only_in_content() {
        let theme = Scratch::new("theme");
        let content = Scratch::new("content");
        content.file("generated.html", "<p>");

        let file = resolve("/generated.html", &[&theme.0, &content.0]).expect("resolves");

        assert_eq!(file.root, 1);
    }

    #[test]
    fn origin_prefers_the_theme_when_both_have_the_name() {
        let theme = Scratch::new("theme");
        let content = Scratch::new("content");
        theme.file("page.html", "theme");
        content.file("page.html", "content!");

        let file = resolve("/page.html", &[&theme.0, &content.0]).expect("resolves");

        assert_eq!(file.root, 0);
        assert_eq!(file.len, 5);
    }

    #[test]
    fn origin_ignores_query_and_fragment() {
        let theme = Scratch::new("theme");
        theme.file("sub/page.html", "x");

        assert!(resolve("/sub/page.html?x=1#y", &[&theme.0]).is_ok());
        assert!(resolve("/sub/page.html#y", &[&theme.0]).is_ok());
    }

    #[test]
    fn origin_decodes_a_name_once() {
        let theme = Scratch::new("theme");
        theme.file("my page.html", "x");
        theme.file("100%.txt", "x");

        assert!(resolve("/my%20page.html", &[&theme.0]).is_ok());
        assert!(resolve("/100%25.txt", &[&theme.0]).is_ok());
    }

    #[test]
    fn origin_skips_a_root_that_does_not_exist() {
        let theme = Scratch::new("theme");
        theme.file("a.js", "x");
        let missing = theme.0.join("no-such-folder");

        assert!(resolve("/a.js", &[&missing, &theme.0]).is_ok());
        assert_eq!(resolve("/b.js", &[&missing]), Err(Reject::NotAFile));
    }

    #[test]
    fn origin_url_path_takes_only_the_virtual_host() {
        assert_eq!(url_path("https://sucrose.wallpaper.engine/a/b?x=1"), Some("/a/b?x=1"));
        assert_eq!(url_path("https://sucrose.wallpaper.engine"), Some(""));
        assert_eq!(url_path("HTTPS://Sucrose.Wallpaper.Engine/x"), Some("/x"));
        assert_eq!(url_path("https://sucrose.wallpaper.engine.evil.example/x"), None);
        assert_eq!(url_path("https://other.example/x"), None);
        assert_eq!(url_path("http://sucrose.wallpaper.engine/x"), None);
        assert_eq!(url_path("sucrose.wallpaper.engine/x"), None);
    }

    #[test]
    fn origin_byte_range_reads_the_three_single_forms() {
        let partial = |start, end| ByteRange::Partial { start, end };
        assert_eq!(byte_range("bytes=0-99", 1000), partial(0, 99));
        assert_eq!(byte_range("bytes=900-", 1000), partial(900, 999));
        assert_eq!(byte_range("bytes=-100", 1000), partial(900, 999));
    }

    #[test]
    fn origin_byte_range_clamps_to_the_file() {
        let partial = |start, end| ByteRange::Partial { start, end };
        assert_eq!(byte_range("bytes=990-5000", 1000), partial(990, 999));
        assert_eq!(byte_range("bytes=-5000", 1000), partial(0, 999));
        assert_eq!(byte_range("bytes=0-0", 1000), partial(0, 0));
        assert_eq!(byte_range(" bytes=5-6 ", 10), partial(5, 6));
    }

    #[test]
    fn origin_byte_range_past_the_end_is_unsatisfiable() {
        assert_eq!(byte_range("bytes=1000-", 1000), ByteRange::Unsatisfiable);
        assert_eq!(byte_range("bytes=1000-1005", 1000), ByteRange::Unsatisfiable);
        assert_eq!(byte_range("bytes=-0", 1000), ByteRange::Unsatisfiable);
        assert_eq!(byte_range("bytes=0-", 0), ByteRange::Unsatisfiable);
    }

    #[test]
    fn origin_byte_range_ignores_what_it_cannot_serve_as_one_range() {
        assert_eq!(byte_range("bytes=0-9,20-29", 1000), ByteRange::Full);
        for malformed in [
            "",
            "bytes=",
            "bytes=a-b",
            "bytes=5-2",
            "items=0-9",
            "0-9",
            "bytes=-",
            "bytes=--1",
            "bytes=1-2-3",
        ] {
            assert_eq!(byte_range(malformed, 1000), ByteRange::Full, "{malformed}");
        }
    }

    #[test]
    fn origin_page_url_encodes_each_segment() {
        let theme = Path::new("C:\\t\\a b");
        assert_eq!(
            page_url(theme, "pages/start.html"),
            "https://sucrose.wallpaper.engine/pages/start.html"
        );
        assert_eq!(
            page_url(theme, "C:\\t\\a b\\pages\\x y.html"),
            "https://sucrose.wallpaper.engine/pages/x%20y.html"
        );
        assert_eq!(
            page_url(theme, "\\\\?\\c:\\T\\A B\\\u{fc}#.html"),
            "https://sucrose.wallpaper.engine/%C3%BC%23.html"
        );
    }
}

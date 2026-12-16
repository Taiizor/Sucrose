//! The account's lock screen picture (DESK-10, D-16, D-055): the still-image fallback where live playback cannot run. The service
//! saves the person's current picture once before the first still picture it sets, sets the theme's picture through
//! `LockScreen.SetImageFileAsync` (unpackaged, no administrator) and sets the saved picture back on Off.
//!
//! D-055 found that `LockScreen.OriginalImageFile` fails on some accounts, so the current picture is read in two steps
//! ([`choose_previous`]): the original file when it names a readable local file, else the picture stream
//! (`LockScreen.GetImageStream`). The two readers are the Windows calls ([`read_current`]); the choice between them is pure and
//! tested everywhere. Nothing here runs unless the service asks; no test calls the real functions ([`read_current`], [`set_picture`]).

use std::path::{Path, PathBuf};

use crate::PlatformError;

/// The most bytes of a picture that is read (a lock screen picture is a few megabytes; a larger "picture" is not read at all).
pub const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;

/// Where the current picture was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureSource {
    /// `LockScreen.OriginalImageFile` named a readable local file.
    OriginalFile,
    /// `LockScreen.GetImageStream` (the original file was not available).
    ImageStream,
}

/// The picture on the lock screen now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentPicture {
    /// The picture file's bytes.
    pub bytes: Vec<u8>,
    /// Which reader gave them.
    pub source: PictureSource,
}

/// The current picture from the first reader that gives bytes: `original` first, `stream` only when the first gave nothing. A
/// reader that returns empty bytes counts as nothing; `None` is the unknown picture (Windows spotlight, or no picture set).
pub fn choose_previous(
    original: impl FnOnce() -> Option<Vec<u8>>,
    stream: impl FnOnce() -> Option<Vec<u8>>,
) -> Option<(Vec<u8>, PictureSource)> {
    if let Some(bytes) = original().filter(|bytes| !bytes.is_empty()) {
        return Some((bytes, PictureSource::OriginalFile));
    }
    stream()
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| (bytes, PictureSource::ImageStream))
}

/// The local path a `file:` URI names (`file:///C:/Users/a%20b/c.jpg` is `C:/Users/a b/c.jpg`); `None` for another scheme, a
/// URI with a host (a network share), an escape that is not valid UTF-8 or a path with a NUL.
#[must_use]
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.get(..8).filter(|scheme| scheme.eq_ignore_ascii_case("file:///"))?;
    let rest = &uri[rest.len()..];
    let mut bytes = Vec::with_capacity(rest.len());
    let mut chars = rest.bytes();
    while let Some(byte) = chars.next() {
        if byte == b'%' {
            let high = chars.next()?;
            let low = chars.next()?;
            let pair = [high, low];
            let text = std::str::from_utf8(&pair).ok()?;
            bytes.push(u8::from_str_radix(text, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    if text.is_empty() || text.contains('\0') {
        return None;
    }
    Some(PathBuf::from(text))
}

/// Reads the picture on the lock screen now (read only). `Ok(None)` is the unknown picture: neither reader gave one.
///
/// # Errors
/// [`PlatformError::Unsupported`] where the OS has no lock screen picture API; an OS error when the call could not be made.
pub fn read_current() -> Result<Option<CurrentPicture>, PlatformError> {
    crate::imp::read_current_picture()
}

/// Sets the lock screen picture of the signed-in account to the file `path` (a PNG, JPEG or BMP).
///
/// # Errors
/// [`PlatformError::Unsupported`] where the OS has no lock screen picture API; an OS error when the file or the call failed.
pub fn set_picture(path: &Path) -> Result<(), PlatformError> {
    crate::imp::set_lock_picture(path)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn the_previous_picture_comes_from_the_original_file_then_the_stream_then_unknown() {
        let stream_calls = Cell::new(0);
        let stream = |bytes: Option<Vec<u8>>| {
            let stream_calls = &stream_calls;
            move || {
                stream_calls.set(stream_calls.get() + 1);
                bytes
            }
        };

        let original_wins = choose_previous(|| Some(vec![1, 2, 3]), stream(Some(vec![9])));
        assert_eq!(original_wins, Some((vec![1, 2, 3], PictureSource::OriginalFile)));
        assert_eq!(
            stream_calls.get(),
            0,
            "the stream is not read when the original file gave bytes"
        );

        let empty_original = choose_previous(|| Some(Vec::new()), stream(Some(vec![9, 9])));
        assert_eq!(
            empty_original,
            Some((vec![9, 9], PictureSource::ImageStream)),
            "empty bytes are nothing"
        );
        assert_eq!(stream_calls.get(), 1);

        let no_original = choose_previous(|| None, stream(Some(vec![7])));
        assert_eq!(no_original, Some((vec![7], PictureSource::ImageStream)));

        assert_eq!(
            choose_previous(|| None, stream(None)),
            None,
            "neither gave a picture: unknown"
        );
        assert_eq!(
            choose_previous(|| Some(Vec::new()), stream(Some(Vec::new()))),
            None,
            "two empty readers: unknown"
        );
    }

    #[test]
    fn a_file_uri_names_a_local_path_and_nothing_else_does() {
        assert_eq!(
            file_uri_to_path("file:///C:/Users/a%20b/c.jpg"),
            Some(PathBuf::from("C:/Users/a b/c.jpg"))
        );
        assert_eq!(file_uri_to_path("FILE:///D:/x.png"), Some(PathBuf::from("D:/x.png")));
        assert_eq!(
            file_uri_to_path("file://server/share/x.png"),
            None,
            "a host is a network share"
        );
        assert_eq!(file_uri_to_path("ms-appdata:///local/x.png"), None);
        assert_eq!(file_uri_to_path("file:///"), None);
        assert_eq!(file_uri_to_path("file:///C:/a%2"), None, "a cut escape");
        assert_eq!(file_uri_to_path("file:///C:/a%00b"), None, "a NUL");
        assert_eq!(file_uri_to_path("file:///C:/a%ffb"), None, "not UTF-8");
    }
}

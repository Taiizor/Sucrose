//! The Windows lock screen picture (DESK-10, D-16): the WinRT `LockScreen` class of an unpackaged app. Setting the picture needs no
//! administrator (S0 of D-055). Every call runs on a thread of its own that has its own multithreaded WinRT apartment, so the
//! caller's thread (which may be a single-threaded COM apartment) is not touched.
//!
//! This file only wires the real readers into the pure [`crate::lock_picture::choose_previous`]; the order of the readers and the
//! meaning of "unknown" live there, and no test calls the functions below (the maintainer's picture is a personal setting).

use std::{fs::File, io::Read as _, path::Path, thread};

use windows::{
    Storage::{StorageFile, Streams::DataReader},
    System::UserProfile::LockScreen,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};

use crate::{
    PlatformError,
    lock_picture::{CurrentPicture, MAX_PICTURE_BYTES, choose_previous, file_uri_to_path},
};

/// Runs `work` on a new thread inside its own multithreaded WinRT apartment and returns its result.
fn on_winrt_thread<T: Send + 'static>(
    context: &'static str,
    work: impl FnOnce() -> Result<T, PlatformError> + Send + 'static,
) -> Result<T, PlatformError> {
    let thread = thread::Builder::new()
        .name("lock-picture".to_owned())
        .spawn(move || {
            // SAFETY: no pointer is passed; a success is paired with the RoUninitialize below on this same thread.
            let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
            let result = work();
            if initialized {
                // SAFETY: pairs the successful RoInitialize above; every WinRT object of `work` was dropped when it returned.
                unsafe { RoUninitialize() };
            }
            result
        })
        .map_err(|error| PlatformError::Failed {
            context,
            message: error.to_string(),
        })?;
    thread.join().unwrap_or_else(|_| {
        Err(PlatformError::Failed {
            context,
            message: "the thread panicked".to_owned(),
        })
    })
}

fn os_error(context: &'static str) -> impl Fn(windows::core::Error) -> PlatformError {
    move |error| PlatformError::Os {
        context,
        code: error.code().0,
    }
}

/// The bytes of the file `path`, or `None` when it cannot be read or is over [`MAX_PICTURE_BYTES`].
fn read_capped(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_PICTURE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_PICTURE_BYTES).then_some(bytes)
}

/// `LockScreen.OriginalImageFile` when it names a readable local file (it fails on some accounts, D-055).
fn read_original() -> Option<Vec<u8>> {
    let uri = LockScreen::OriginalImageFile().ok()?;
    let text = uri.AbsoluteUri().ok()?.to_string();
    read_capped(&file_uri_to_path(&text)?)
}

/// `LockScreen.GetImageStream`, read to the end.
fn read_stream() -> Option<Vec<u8>> {
    let stream = LockScreen::GetImageStream().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_PICTURE_BYTES {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let loaded = reader.LoadAsync(u32::try_from(size).ok()?).ok()?.join().ok()?;
    let mut bytes = vec![0_u8; usize::try_from(loaded).ok()?];
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

/// The picture on the lock screen now (read only): the original file first, the picture stream when that gave nothing.
pub(crate) fn read_current_picture() -> Result<Option<CurrentPicture>, PlatformError> {
    on_winrt_thread("reading the lock screen picture", || {
        Ok(choose_previous(read_original, read_stream).map(|(bytes, source)| CurrentPicture { bytes, source }))
    })
}

/// Sets the lock screen picture to the file `path` (`StorageFile` then `LockScreen.SetImageFileAsync`).
pub(crate) fn set_lock_picture(path: &Path) -> Result<(), PlatformError> {
    let full = std::fs::canonicalize(path).map_err(|error| PlatformError::Failed {
        context: "setting the lock screen picture",
        message: error.to_string(),
    })?;
    let text = full.to_string_lossy().into_owned();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned();
    on_winrt_thread("setting the lock screen picture", move || {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(text.as_str()))
            .and_then(|operation| operation.join())
            .map_err(os_error("opening the lock screen picture file"))?;
        LockScreen::SetImageFileAsync(&file)
            .and_then(|action| action.join())
            .map_err(os_error("setting the lock screen picture"))
    })
}

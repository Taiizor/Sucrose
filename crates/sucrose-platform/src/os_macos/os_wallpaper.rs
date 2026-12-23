//! The desktop picture of each display (D-24, D-25), through the public calls of NSWorkspace, which are made on the main
//! thread. They read and change only the Space that is open on a display, and the private store of the system's wallpapers
//! is not touched (D-51). From macOS 14 the lock screen shows the desktop picture, so it has no call of its own.

use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use dispatch2::DispatchQueue;
use objc2::{MainThreadMarker, rc::autoreleasepool, runtime::AnyObject};
use objc2_app_kit::{
    NSImageScaling, NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey, NSWorkspaceDesktopImageScalingKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};

use super::display::screens_by_uuid;
use crate::{OsWallpaper, PlatformError, SpacePicture, picture_mac};

/// How long the main thread is waited for.
const MAIN_WAIT: Duration = Duration::from_secs(10);

/// How long a picture that was set is waited for in what macOS answers.
const READ_BACK_WAIT: Duration = Duration::from_secs(5);

/// How often macOS is asked while waiting.
const POLL: Duration = Duration::from_millis(100);

const SETTING: &str = "setting the desktop picture";

fn failed(message: &str) -> PlatformError {
    PlatformError::Failed {
        context: SETTING,
        message: message.to_owned(),
    }
}

/// Runs `work` on the main thread: at once when this is it, else through the main queue, which the running loop empties.
/// A job that does not start within [`MAIN_WAIT`] is given up and never runs.
fn on_main<T: Send + 'static>(work: impl FnOnce(MainThreadMarker) -> T + Send + 'static) -> Result<T, PlatformError> {
    if let Some(mtm) = MainThreadMarker::new() {
        return Ok(autoreleasepool(|_| work(mtm)));
    }
    picture_mac::run_posted(
        |job| DispatchQueue::main().exec_async(job),
        MAIN_WAIT,
        move || MainThreadMarker::new().map(|mtm| autoreleasepool(|_| work(mtm))),
    )
    .flatten()
    .ok_or_else(|| PlatformError::Failed {
        context: "reaching the desktop picture",
        message: "the main thread did not answer".to_owned(),
    })
}

/// The picture macOS answers for `screen`, `None` without an answer or for one that is no file.
fn shown(workspace: &NSWorkspace, screen: &NSScreen) -> Option<PathBuf> {
    let url = workspace.desktopImageURLForScreen(screen)?;
    if !url.isFileURL() {
        return None;
    }
    url.path().map(|path| PathBuf::from(path.to_string()))
}

/// Every display, named by its UUID, with the picture of the Space open on it.
pub(super) fn wallpapers() -> Result<Vec<OsWallpaper>, PlatformError> {
    on_main(|mtm| {
        let workspace = NSWorkspace::sharedWorkspace();
        screens_by_uuid(mtm)
            .into_iter()
            .map(|(uuid, screen)| OsWallpaper {
                monitor_path: uuid,
                file: shown(&workspace, &screen).unwrap_or_default(),
            })
            .collect()
    })
}

/// Whether the public call can bring back what every display shows now ([`picture_mac::restorable`]): false too when
/// there is no display or the main thread does not answer.
pub(super) fn restorable() -> bool {
    on_main(|mtm| {
        let workspace = NSWorkspace::sharedWorkspace();
        let screens = screens_by_uuid(mtm);
        !screens.is_empty()
            && screens.iter().all(|(_, screen)| {
                let picture = shown(&workspace, screen);
                let is_folder = picture.as_deref().is_some_and(Path::is_dir);
                picture_mac::restorable(picture.as_deref(), is_folder)
            })
    })
    .unwrap_or(false)
}

/// What [`ask`] did.
enum Asked {
    /// The displays macOS was asked for.
    Displays(Vec<String>),
    /// The Space open on the display shows another picture than the expected one: nothing was asked.
    OtherSpace,
}

/// Asks macOS to show `file` on the display `named`, or on every one, filled to the display. With `expected`, a display
/// is asked only while it shows that picture: this runs in one job on the main thread, so no other Space comes up between
/// the look and the write.
fn ask(
    mtm: MainThreadMarker,
    named: Option<&str>,
    file: &str,
    expected: Option<&Path>,
) -> Result<Asked, PlatformError> {
    let workspace = NSWorkspace::sharedWorkspace();
    let url = NSURL::fileURLWithPath(&NSString::from_str(file));
    let scaling = NSNumber::numberWithUnsignedInteger(NSImageScaling::ScaleProportionallyUpOrDown.0);
    let clipping = NSNumber::numberWithBool(true);
    // SAFETY: constants of AppKit, set before any code of the process runs and never written again.
    let (scaling_key, clipping_key) = unsafe {
        (
            NSWorkspaceDesktopImageScalingKey,
            NSWorkspaceDesktopImageAllowClippingKey,
        )
    };
    let values: [&AnyObject; 2] = [&scaling, &clipping];
    let options = NSDictionary::from_slices(&[scaling_key, clipping_key], &values);
    let mut asked = Vec::new();
    let mut refused = None;
    for (uuid, screen) in screens_by_uuid(mtm) {
        if named.is_some_and(|named| !named.eq_ignore_ascii_case(&uuid)) {
            continue;
        }
        if let Some(expected) = expected
            && !same_file(&shown(&workspace, &screen).unwrap_or_default(), expected)
        {
            return Ok(Asked::OtherSpace);
        }
        // SAFETY: the options hold the types AppKit documents for their keys, numbers for the scaling and the clipping.
        let set = unsafe { workspace.setDesktopImageURL_forScreen_options_error(&url, &screen, &options) };
        match set {
            Ok(()) => asked.push(uuid),
            // The error's text can name the file, so only its code is kept (T-06-47).
            Err(error) => {
                refused.get_or_insert(PlatformError::Os {
                    context: SETTING,
                    code: i32::try_from(error.code()).unwrap_or(-1),
                });
            }
        }
    }
    match refused {
        Some(error) => Err(error),
        None if asked.is_empty() => Err(failed("the display is not there")),
        None => Ok(Asked::Displays(asked)),
    }
}

/// Whether both paths name one file.
fn same_file(one: &Path, other: &Path) -> bool {
    one == other || matches!((fs::canonicalize(one), fs::canonicalize(other)), (Ok(a), Ok(b)) if a == b)
}

/// Asks for `file` on the display `named`, or on every one, and reads it back: macOS can answer success and keep the
/// picture it showed (06-PROBE.md `b_desktop_picture`). Off the main thread the answer is waited for, at most
/// [`READ_BACK_WAIT`]; on it, where a wait would stop the loop, it is read once.
///
/// An error means that no display was asked: the job did not run, or macOS refused the picture. Once macOS took the call,
/// a picture that is not seen is [`SpacePicture::Unconfirmed`].
fn set(named: Option<&str>, file: &Path, expected: Option<&Path>) -> Result<SpacePicture, PlatformError> {
    let path = file
        .to_str()
        .ok_or_else(|| failed("the file name is not text"))?
        .to_owned();
    let named = named.map(str::to_owned);
    let expected = expected.map(Path::to_path_buf);
    let asked = on_main(move |mtm| ask(mtm, named.as_deref(), &path, expected.as_deref()))??;
    let Asked::Displays(asked) = asked else {
        return Ok(SpacePicture::OtherSpace);
    };
    let wait = if MainThreadMarker::new().is_some() {
        Duration::ZERO
    } else {
        READ_BACK_WAIT
    };
    let started = Instant::now();
    loop {
        let kept = wallpapers().is_ok_and(|now| {
            asked.iter().all(|uuid| {
                now.iter()
                    .any(|display| display.monitor_path == *uuid && same_file(&display.file, file))
            })
        });
        if kept {
            return Ok(SpacePicture::Shown);
        }
        if started.elapsed() >= wait {
            return Ok(SpacePicture::Unconfirmed);
        }
        thread::sleep(POLL);
    }
}

/// [`set`] on the display `monitor_path`, or on every one; a picture that is not seen is a failure.
pub(super) fn set_wallpaper(monitor_path: Option<&str>, file: &Path) -> Result<(), PlatformError> {
    match set(monitor_path, file, None)? {
        SpacePicture::Shown => Ok(()),
        SpacePicture::Unconfirmed | SpacePicture::OtherSpace => Err(failed("macOS kept another picture")),
    }
}

/// [`set`] on one display, only while the Space open on it shows `expected`.
pub(super) fn set_wallpaper_over(
    monitor_path: &str,
    file: &Path,
    expected: &Path,
) -> Result<SpacePicture, PlatformError> {
    set(Some(monitor_path), file, Some(expected))
}

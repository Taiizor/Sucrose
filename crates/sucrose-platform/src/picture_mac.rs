//! The pure parts of the macOS desktop picture (D-24, D-25): which picture the public call cannot bring back (one rule
//! for the question before the setting is turned on, a narrower one for giving a picture back), and the wait for a job of
//! the main thread that may be given up. Built on every OS for its tests.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    time::Duration,
};

/// The extensions of the format Apple keeps a changing picture in, which a camera also writes its photos in.
const HEIF: [&str; 2] = ["heic", "heif"];

/// The extension of a description of a changing picture.
const DESKTOP_DESCRIPTION: &str = "madesktop";

/// The folder of the system, whose `.heic` and `.heif` pictures change with the time or the appearance.
const SYSTEM_LIBRARY: &str = "/System/Library";

/// The folder of the system that holds the default desktop picture, `DefaultDesktop` with an extension: what macOS
/// answers when the user never chose a picture and when it cannot tell (Aerial, dynamic, shuffle).
const CORE_SERVICES: &str = "/System/Library/CoreServices";

/// The folder of the downloaded Aerial pictures and videos, wherever it lies.
const IDLE_ASSETS: &str = "com.apple.idleassetsd";

fn has_extension(picture: &Path, known: &[&str]) -> bool {
    picture
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| known.iter().any(|known| extension.eq_ignore_ascii_case(known)))
}

/// Whether `picture` is one that no path brings back: no path at all, a folder (a picture that rotates), a description of
/// a changing picture, the system's default desktop file or an Aerial.
fn never_by_path(picture: &Path, is_folder: bool) -> bool {
    let default_desktop = picture.parent() == Some(Path::new(CORE_SERVICES))
        && picture.file_stem().is_some_and(|name| name == "DefaultDesktop");
    let idle_asset = picture.components().any(|part| part.as_os_str() == IDLE_ASSETS);
    is_folder
        || picture.as_os_str().is_empty()
        || has_extension(picture, &[DESKTOP_DESCRIPTION])
        || default_desktop
        || idle_asset
}

/// Whether setting `picture`, the path macOS answers for a display's desktop picture, is sure to bring back what the
/// display shows now. `is_folder` says that the path is a folder. The rule errs towards "no", which only makes Sucrose
/// ask before it sets its own picture (D-25): every `.heic` and `.heif` counts as one that may change with the day.
pub(crate) fn restorable(picture: Option<&Path>, is_folder: bool) -> bool {
    picture.is_some_and(|picture| !never_by_path(picture, is_folder) && !has_extension(picture, &HEIF))
}

/// Whether setting `picture` again gives back what a display showed with it: the rule of the give-back, which refuses
/// less than [`restorable`], because a refusal there keeps Sucrose's picture on the desktop. A `.heic` or `.heif` outside
/// the system's folder is the person's own, a photo as a rule, and its path brings it back.
pub(crate) fn comes_back(picture: &Path, is_folder: bool) -> bool {
    !never_by_path(picture, is_folder) && !(has_extension(picture, &HEIF) && picture.starts_with(SYSTEM_LIBRARY))
}

const WAITING: u8 = 0;
const STARTED: u8 = 1;
const GIVEN_UP: u8 = 2;

/// Hands `work` to `post`, which runs it on another thread, and waits for its answer. A job that did not start within
/// `wait` is given up: `None`, and it does nothing when it runs later, so nothing changes after a failure was answered. A
/// job that started in time is waited for however long it takes. `None` also for a job that is dropped or panics.
pub(crate) fn run_posted<T: Send + 'static>(
    post: impl FnOnce(Box<dyn FnOnce() + Send>),
    wait: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let state = Arc::new(AtomicU8::new(WAITING));
    let (answer, answered) = mpsc::sync_channel(1);
    let job_state = Arc::clone(&state);
    post(Box::new(move || {
        if job_state
            .compare_exchange(WAITING, STARTED, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            // The waiter is there: it gives up only a job that has not started.
            let _ = answer.send(work());
        }
    }));
    match answered.recv_timeout(wait) {
        Ok(value) => Some(value),
        Err(_) => match state.compare_exchange(WAITING, GIVEN_UP, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => None,
            Err(_) => answered.recv().ok(),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::atomic::AtomicBool, thread};

    use super::*;

    fn can(picture: &str) -> bool {
        restorable(Some(Path::new(picture)), false)
    }

    #[test]
    fn aerial_dynamic_and_folder_pictures_cannot_be_restored() {
        assert!(!restorable(None, false), "no answer");
        assert!(!can(""), "an empty answer");
        assert!(
            !restorable(Some(Path::new("/Library/Desktop Pictures")), true),
            "a folder"
        );
        for picture in [
            "/System/Library/Desktop Pictures/Sonoma.heic",
            "/Users/someone/Pictures/day.HEIF",
            "/System/Library/Desktop Pictures/Sonoma.madesktop",
            "/System/Library/CoreServices/DefaultDesktop.heic",
            "/System/Library/CoreServices/DefaultDesktop.jpg",
            "/Library/Application Support/com.apple.idleassetsd/Customer/sea.jpg",
        ] {
            assert!(!can(picture), "{picture}");
        }
    }

    #[test]
    fn a_plain_picture_file_can_be_restored() {
        for picture in [
            "/Users/someone/Pictures/holiday.jpg",
            "/Users/someone/Pictures/drawing.PNG",
            "/System/Library/Desktop Pictures/Solid Colors/Black.png",
            "/Users/someone/DefaultDesktop.jpg",
        ] {
            assert!(can(picture), "{picture}");
        }
    }

    #[test]
    fn a_photo_of_the_persons_own_is_given_back_whatever_its_format() {
        for picture in [
            "/Users/someone/Pictures/IMG_0001.HEIC",
            "/Users/someone/Pictures/day.heif",
            "/Library/Desktop Pictures/own.heic",
            "/Users/someone/Pictures/holiday.jpg",
            "/System/Library/Desktop Pictures/Solid Colors/Black.png",
        ] {
            assert!(comes_back(Path::new(picture), false), "{picture}");
        }
        // The question before the setting is turned on stays careful about the same photo.
        assert!(!can("/Users/someone/Pictures/IMG_0001.HEIC"));
    }

    #[test]
    fn what_no_path_brings_back_is_not_given_back() {
        assert!(!comes_back(Path::new(""), false), "an empty answer");
        assert!(!comes_back(Path::new("/Users/someone/Pictures"), true), "a folder");
        for picture in [
            "/System/Library/Desktop Pictures/Sonoma.heic",
            "/System/Library/Desktop Pictures/Ventura Graphic.HEIF",
            "/System/Library/Desktop Pictures/Sonoma.madesktop",
            "/Users/someone/Pictures/own.madesktop",
            "/System/Library/CoreServices/DefaultDesktop.heic",
            "/System/Library/CoreServices/DefaultDesktop.jpg",
            "/Library/Application Support/com.apple.idleassetsd/Customer/sea.jpg",
        ] {
            assert!(!comes_back(Path::new(picture), false), "{picture}");
        }
    }

    #[test]
    fn a_job_that_never_starts_is_given_up_and_does_nothing_later() {
        let ran = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&ran);
        let mut held = None;
        let answer = run_posted(
            |job| held = Some(job),
            Duration::from_millis(10),
            move || flag.store(true, Ordering::SeqCst),
        );
        assert_eq!(answer, None);
        held.expect("the job was posted")();
        assert!(!ran.load(Ordering::SeqCst), "a given up job does nothing");
    }

    #[test]
    fn a_job_that_started_in_time_is_waited_for() {
        let (started, has_started) = mpsc::channel();
        let answer = run_posted(
            |job| {
                thread::spawn(job);
                // The wait begins only once the job runs, so that the job takes longer than the wait on any machine.
                has_started.recv().expect("the job starts");
            },
            Duration::from_millis(1),
            move || {
                started.send(()).expect("the poster listens");
                thread::sleep(Duration::from_millis(50));
                7
            },
        );
        assert_eq!(answer, Some(7));
    }

    #[test]
    fn a_job_that_is_dropped_is_answered_at_once() {
        assert_eq!(run_posted(drop, Duration::from_secs(60), || 1), None);
    }
}

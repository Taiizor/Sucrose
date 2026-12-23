//! The pure parts of the macOS desktop picture (D-24, D-25): which picture the public call cannot bring back, and the wait
//! for a job of the main thread that may be given up. Built on every OS for its tests.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    time::Duration,
};

/// The extensions of pictures that change with the time or the appearance, which a path alone does not bring back.
const DYNAMIC: [&str; 3] = ["heic", "heif", "madesktop"];

/// The folder of the system that holds the default desktop picture, `DefaultDesktop` with an extension: what macOS
/// answers when the user never chose a picture and when it cannot tell (Aerial, dynamic, shuffle).
const CORE_SERVICES: &str = "/System/Library/CoreServices";

/// The folder of the downloaded Aerial pictures and videos, wherever it lies.
const IDLE_ASSETS: &str = "com.apple.idleassetsd";

/// Whether setting `picture`, the path macOS answers for a display's desktop picture, brings back what the display shows
/// now. `is_folder` says that the path is a folder, which macOS answers for a picture that rotates. The rule errs towards
/// "no", which only makes Sucrose warn (D-25).
pub(crate) fn restorable(picture: Option<&Path>, is_folder: bool) -> bool {
    let Some(picture) = picture else {
        return false;
    };
    if is_folder || picture.as_os_str().is_empty() {
        return false;
    }
    let dynamic = picture
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| DYNAMIC.iter().any(|known| extension.eq_ignore_ascii_case(known)));
    let default_desktop = picture.parent() == Some(Path::new(CORE_SERVICES))
        && picture.file_stem().is_some_and(|name| name == "DefaultDesktop");
    let idle_asset = picture.components().any(|part| part.as_os_str() == IDLE_ASSETS);
    !(dynamic || default_desktop || idle_asset)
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

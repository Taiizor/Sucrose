//! The window in front, read for the fullscreen and focus rules: the frontmost application and the window server's list
//! of windows on screen. Only the application's bundle identifier and pid and each window's owner, level, bounds and
//! opacity are read, never a window's title, which can hold private text (T-02-28). No permission is needed for that.
//! Where macOS allows Accessibility, the Finder in front is also asked whether its desktop has the focus (D-13).

use std::{
    sync::{Mutex, PoisonError},
    time::Instant,
};

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CFPreferencesAppSynchronize, CFPreferencesCopyAppValue, CFString};

use super::{accessibility, desktop_icons, display};
use crate::{
    ForegroundWindow,
    foreground_mac::{FinderAnswer, FinderFocus, FinderWatch, Front, Listed, finder_to_ask, foreground_of, reveals},
    geometry::mac::DisplayGeom,
};

/// The domain of the preference about a click on the wallpaper, and its key ("Click wallpaper to reveal desktop").
const WINDOW_MANAGER: &str = "com.apple.WindowManager";
const REVEAL_KEY: &str = "EnableStandardClickToShowDesktop";

/// Whether macOS moves the windows aside at a click on the wallpaper. Its preference is read and never written (D-26).
pub(super) fn click_reveals_desktop() -> bool {
    let application = CFString::from_static_str(WINDOW_MANAGER);
    // Takes over what System Settings wrote since this process last read the domain.
    CFPreferencesAppSynchronize(&application);
    let value = CFPreferencesCopyAppValue(&CFString::from_static_str(REVEAL_KEY), &application);
    reveals(value.as_deref().map(desktop_icons::preference_value))
}

/// The watch over the Finder, one for the process: every reader holds a `Platform` value of its own, and they share the
/// one question a second and the one rest.
struct Finder {
    watch: FinderWatch,
    /// What the last question gave, to log a change alone; `None` before the first one.
    said: Option<Option<FinderFocus>>,
}

static FINDER: Mutex<Finder> = Mutex::new(Finder {
    watch: FinderWatch::new(),
    said: None,
});

/// The Finder's own answer about its focus, where it is in front without a window that covers a display and macOS allows
/// asking; `None` else, and while it gives none. The lock is held while the Finder is asked, which takes a quarter
/// second at the most; all readers of the service are on its main thread.
fn finder_says(front: &Front, windows: &[Listed], displays: &[DisplayGeom]) -> Option<FinderFocus> {
    let pid = finder_to_ask(Some(front), windows, displays)
        .filter(|_| accessibility::trusted())
        .and_then(|pid| libc::pid_t::try_from(pid).ok());
    let mut finder = FINDER.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(pid) = pid else {
        finder.watch.elsewhere();
        return None;
    };
    let mut asked = None;
    let focus = finder.watch.look(Instant::now, || {
        let started = Instant::now();
        let answer = accessibility::focused_window(pid);
        asked = Some((answer.clone(), started.elapsed()));
        answer
    });
    if let Some((answer, took)) = asked {
        if finder.said != Some(focus) {
            finder.said = Some(focus);
            let (role, subrole) = match &answer {
                FinderAnswer::Focused { role, subrole } => (role.clone(), subrole.clone()),
                FinderAnswer::Error(code) => (format!("error {code}"), None),
                FinderAnswer::TooLate => ("no answer".to_owned(), None),
            };
            let said = match focus {
                Some(FinderFocus::Desktop) => "desktop",
                Some(FinderFocus::Window) => "window",
                None => "nothing",
            };
            let subrole = subrole.as_deref().unwrap_or("none");
            tracing::debug!(%role, subrole, "the Finder says {said} after {} ms", took.as_millis());
        }
        if answer == FinderAnswer::TooLate {
            tracing::debug!("the Finder did not answer in time, it is not asked for ten seconds");
        }
    }
    focus
}

/// The window of the application in front; `None` when the desktop is in front.
pub(super) fn foreground_window() -> Option<ForegroundWindow> {
    // Once a second while a rule is armed: the pool releases whatever AppKit hands out before the next read.
    autoreleasepool(|_| {
        let front = front()?;
        let (windows, displays) = (display::on_screen_windows(), display::displays());
        let finder = finder_says(&front, &windows, &displays);
        foreground_of(Some(&front), &windows, &displays, finder)
    })
}

/// What [`foreground_window`] reads now, as text for the runner test: the application in front and each window on
/// screen with its owner, level, bounds and opacity. No title is in it, and the service never asks (T-06-34).
pub fn foreground_description() -> String {
    autoreleasepool(|_| {
        format!(
            "front {:?}; on screen, front first: {:?}",
            front(),
            display::on_screen_windows()
        )
    })
}

/// The frontmost application. NSWorkspace updates it only while the main run loop runs; the service asks from its
/// governor tick on the main thread, where it is current.
fn front() -> Option<Front> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(Front {
        pid: u32::try_from(app.processIdentifier()).ok()?,
        bundle_id: app.bundleIdentifier().map(|id| id.to_string()),
    })
}

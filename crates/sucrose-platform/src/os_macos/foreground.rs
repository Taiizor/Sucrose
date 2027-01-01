//! The window in front, read for the fullscreen and focus rules: the frontmost application and the window server's list
//! of windows on screen. Only the application's bundle identifier and pid and each window's owner, level, bounds and
//! opacity are read, never a window's title, which can hold private text (T-02-28). No permission is needed.

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CFPreferencesAppSynchronize, CFPreferencesCopyAppValue, CFString};

use super::{desktop_icons, display};
use crate::{
    ForegroundWindow,
    foreground_mac::{Front, foreground_of, reveals},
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

/// The window of the application in front; `None` when the desktop is in front.
pub(super) fn foreground_window() -> Option<ForegroundWindow> {
    // Once a second while a rule is armed: the pool releases whatever AppKit hands out before the next read.
    autoreleasepool(|_| {
        let front = front()?;
        foreground_of(Some(&front), &display::on_screen_windows(), &display::displays(), None)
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

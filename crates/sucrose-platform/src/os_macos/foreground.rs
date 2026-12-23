//! The window in front, read for the fullscreen and focus rules: the frontmost application and the window server's list
//! of windows on screen. Only the application's bundle identifier and pid and each window's owner, level, bounds and
//! opacity are read, never a window's title, which can hold private text (T-02-28). No permission is needed.

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;

use super::display;
use crate::{
    ForegroundWindow,
    foreground_mac::{Front, foreground_of},
};

/// The window of the application in front; `None` when the desktop is in front.
pub(super) fn foreground_window() -> Option<ForegroundWindow> {
    // Once a second while a rule is armed: the pool releases whatever AppKit hands out before the next read.
    autoreleasepool(|_| {
        let front = front()?;
        foreground_of(Some(&front), &display::on_screen_windows(), &display::displays())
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

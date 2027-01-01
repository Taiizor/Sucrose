//! A window of this process that another library made (GPUI's, in the Portal).

use objc2::{MainThreadMarker, runtime::NSObjectProtocol as _, sel};
use objc2_app_kit::{NSView, NSWindowDelegate as _, NSWindowDidChangeOcclusionStateNotification};
use objc2_foundation::NSNotification;
use raw_window_handle::RawWindowHandle;

use crate::PlatformError;

/// See [`crate::Platform::restart_drawing`].
pub(super) fn restart_drawing(window: RawWindowHandle) -> Result<(), PlatformError> {
    let failed = |message: &str| PlatformError::Failed {
        context: "starting a window's drawing again",
        message: message.to_owned(),
    };
    let RawWindowHandle::AppKit(handle) = window else {
        return Err(failed("no AppKit window"));
    };
    if MainThreadMarker::new().is_none() {
        return Err(failed("not the main thread"));
    }
    // SAFETY: an AppKit handle names the live NSView of the window it was taken from, and the caller holds that window on
    // this thread, the main one (checked above).
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let window = view.window().ok_or_else(|| failed("the view has no window"))?;
    let delegate = window.delegate().ok_or_else(|| failed("the window has no delegate"))?;
    if !delegate.respondsToSelector(sel!(windowDidChangeOcclusionState:)) {
        return Err(failed("the delegate does not hear of the window's visibility"));
    }
    // SAFETY: the name is a constant of AppKit, and the object of this notification is the window, as AppKit sends it.
    let notification = unsafe {
        NSNotification::notificationWithName_object(NSWindowDidChangeOcclusionStateNotification, Some(&window))
    };
    delegate.windowDidChangeOcclusionState(&notification);
    Ok(())
}

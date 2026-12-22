//! The connected displays: CoreGraphics for everything that works on any thread, NSScreen on the main thread for the
//! work area and the name.

use std::ptr::NonNull;

use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFRetained, CFUUID, CGRect};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGError, CGGetActiveDisplayList,
    CGMainDisplayID,
};
use objc2_foundation::{NSNumber, NSString};

use crate::{
    MonitorInfo,
    geometry::mac::{DisplayGeom, PointRect, cocoa_frame, monitors_from},
};

/// More displays than any Mac drives.
const MAX_DISPLAYS: usize = 32;

// objc2-core-graphics does not bind it: the function lives in ColorSync, which ApplicationServices re-exports.
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    /// The caller owns the result (Create rule); null for an unknown display.
    fn CGDisplayCreateUUIDFromDisplayID(display: CGDirectDisplayID) -> Option<NonNull<CFUUID>>;
}

/// What only AppKit knows about a display.
struct ScreenDetails {
    id: CGDirectDisplayID,
    /// The visible frame, converted to CoreGraphics points.
    work: PointRect,
    name: String,
}

/// The connected monitors, the main one first. Works on any thread and without NSApplication; the work area and the
/// name are read from NSScreen, so off the main thread the work area equals the monitor's rectangle and there is no
/// name.
pub(crate) fn monitors() -> Vec<MonitorInfo> {
    monitors_from(&displays())
}

/// The active displays; empty when the process has no window server session.
pub(super) fn displays() -> Vec<DisplayGeom> {
    autoreleasepool(|_| {
        let main = CGMainDisplayID();
        let screens = MainThreadMarker::new().map_or_else(Vec::new, |mtm| screen_details(mtm, main_height()));
        active_displays()
            .into_iter()
            .map(|id| {
                let screen = screens.iter().find(|screen| screen.id == id);
                DisplayGeom {
                    id,
                    uuid: display_uuid(id),
                    name: screen.map(|screen| screen.name.clone()),
                    bounds: point_rect(CGDisplayBounds(id)),
                    work: screen.map(|screen| screen.work),
                    scale: backing_scale(id),
                    main: id == main,
                }
            })
            .collect()
    })
}

/// The height of the main display in points, which separates the CoreGraphics origin from the Cocoa one. It is the
/// display with the menu bar, not the screen that has the key window.
pub(super) fn main_height() -> f64 {
    CGDisplayBounds(CGMainDisplayID()).size.height
}

/// A CoreGraphics or Cocoa rectangle as a [`PointRect`], in the space it came in.
pub(super) fn point_rect(rect: CGRect) -> PointRect {
    PointRect {
        x: rect.origin.x,
        y: rect.origin.y,
        w: rect.size.width,
        h: rect.size.height,
    }
}

fn active_displays() -> Vec<CGDirectDisplayID> {
    let mut ids = [0; MAX_DISPLAYS];
    let mut count = 0;
    // SAFETY: `ids` has room for the MAX_DISPLAYS entries asked for, and both pointers are valid during the call.
    let error = unsafe { CGGetActiveDisplayList(MAX_DISPLAYS as u32, ids.as_mut_ptr(), &mut count) };
    if error != CGError::Success {
        tracing::warn!(error = error.0, "cannot list the displays");
        return Vec::new();
    }
    ids.into_iter().take(count as usize).collect()
}

/// Physical pixels per point of the display's current mode; 1 when the mode cannot be read.
fn backing_scale(id: CGDirectDisplayID) -> f64 {
    let Some(mode) = CGDisplayCopyDisplayMode(id) else {
        return 1.0;
    };
    let points = CGDisplayMode::width(Some(&mode));
    let pixels = CGDisplayMode::pixel_width(Some(&mode));
    if points == 0 || pixels < points {
        1.0
    } else {
        pixels as f64 / points as f64
    }
}

fn display_uuid(id: CGDirectDisplayID) -> Option<String> {
    // SAFETY: the function takes any display id and returns null for one it does not know.
    let uuid = unsafe { CGDisplayCreateUUIDFromDisplayID(id) }?;
    // SAFETY: a non-null result is a CFUUID the caller owns (Create rule), released when this is dropped.
    let uuid = unsafe { CFRetained::from_raw(uuid) };
    CFUUID::new_string(None, Some(&uuid)).map(|text| text.to_string())
}

/// The work area and name of every screen AppKit lists, matched to CoreGraphics by the screen number.
fn screen_details(mtm: MainThreadMarker, main_height: f64) -> Vec<ScreenDetails> {
    let number_key = NSString::from_str("NSScreenNumber");
    NSScreen::screens(mtm)
        .to_vec()
        .into_iter()
        .filter_map(|screen| {
            let number = screen.deviceDescription().objectForKey(&number_key)?;
            let id = number.downcast_ref::<NSNumber>()?.unsignedIntValue();
            Some(ScreenDetails {
                id,
                work: cocoa_frame(point_rect(screen.visibleFrame()), main_height),
                name: screen.localizedName().to_string(),
            })
        })
        .collect()
}

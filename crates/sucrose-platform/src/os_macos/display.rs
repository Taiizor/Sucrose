//! The connected displays and the window server's list of windows: CoreGraphics for everything that works on any
//! thread, NSScreen on the main thread for a display's work area and name.

use std::ptr::NonNull;

use objc2::{
    MainThreadMarker, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::{NSDeviceDescriptionKey, NSScreen};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CFUUID, CGRect};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMirrorsDisplay, CGDisplayMode, CGError,
    CGGetActiveDisplayList, CGMainDisplayID, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo,
    CGWindowListOption, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer,
    kCGWindowNumber, kCGWindowOwnerPID,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

use crate::{
    MonitorInfo,
    foreground_mac::Listed,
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
    name: Option<String>,
}

/// The connected monitors, the main one first. Works on any thread and without NSApplication; the work area and the
/// name are read from NSScreen, so off the main thread the work area equals the monitor's rectangle and there is no
/// name.
pub(crate) fn monitors() -> Vec<MonitorInfo> {
    monitors_from(&displays())
}

/// The active displays; empty when the process has no window server session. A display that mirrors another one shows
/// that one's picture and is not listed: a mirrored pair is one monitor.
pub(super) fn displays() -> Vec<DisplayGeom> {
    autoreleasepool(|_| {
        let main = CGMainDisplayID();
        let screens = MainThreadMarker::new().map_or_else(Vec::new, |mtm| screen_details(mtm, main_height()));
        active_displays()
            .into_iter()
            // The display that is mirrored mirrors none (the null display, 0), so one of each set stays.
            .filter(|&id| CGDisplayMirrorsDisplay(id) == 0)
            .map(|id| {
                let screen = screens.iter().find(|screen| screen.id == id);
                DisplayGeom {
                    id,
                    uuid: display_uuid(id),
                    name: screen.and_then(|screen| screen.name.clone()),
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

/// False while "Displays have separate Spaces" is on, which confines a window to one display (06-PROBE.md
/// `b_span_one_window`). The setting changes only with a log out. True off the main thread, where NSScreen cannot be
/// asked.
pub(super) fn one_window_spans_monitors() -> bool {
    MainThreadMarker::new().is_none_or(|mtm| !NSScreen::screensHaveSeparateSpaces(mtm))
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

/// Every screen AppKit lists with the UUID of its display, which names a monitor everywhere (D-073); a screen without
/// either is left out.
pub(super) fn screens_by_uuid(mtm: MainThreadMarker) -> Vec<(String, Retained<NSScreen>)> {
    NSScreen::screens(mtm)
        .to_vec()
        .into_iter()
        .filter_map(|screen| Some((display_uuid(screen_number(&screen)?)?, screen)))
        .collect()
}

/// The CoreGraphics number of `screen`'s display.
fn screen_number(screen: &NSScreen) -> Option<CGDirectDisplayID> {
    // AppKit does not declare the description as optional, and the binding would panic on nil. A screen the window
    // server takes away while it is read is not worth the process, which this may run a callback of.
    // SAFETY: a property of NSScreen without arguments, which returns a dictionary or nil.
    let description: Option<Retained<NSDictionary<NSDeviceDescriptionKey, AnyObject>>> =
        unsafe { msg_send![screen, deviceDescription] };
    let number = description?.objectForKey(&NSString::from_str("NSScreenNumber"))?;
    Some(number.downcast_ref::<NSNumber>()?.unsignedIntValue())
}

/// The work area and name of every screen AppKit lists, matched to CoreGraphics by the screen number.
fn screen_details(mtm: MainThreadMarker, main_height: f64) -> Vec<ScreenDetails> {
    NSScreen::screens(mtm)
        .to_vec()
        .into_iter()
        .filter_map(|screen| {
            let id = screen_number(&screen)?;
            // SAFETY: a property of NSScreen without arguments, which returns a string or nil; the binding would panic
            // on nil, as for the description above.
            let name: Option<Retained<NSString>> = unsafe { msg_send![&*screen, localizedName] };
            Some(ScreenDetails {
                id,
                work: cocoa_frame(point_rect(screen.visibleFrame()), main_height),
                name: name.map(|name| name.to_string()),
            })
        })
        .collect()
}

/// One window as the window server lists it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowEntry {
    /// The window number (`NSWindow.windowNumber`).
    pub number: u32,
    /// The process that owns the window.
    pub owner_pid: u32,
    /// The window level.
    pub layer: i32,
    /// x, y, width and height in CoreGraphics points (origin at the top-left corner of the main display).
    pub bounds: [f64; 4],
    /// Whether the window is on screen now.
    pub onscreen: bool,
}

/// The windows of the process `owner_pid`, on screen or not. Numbers, levels and bounds need no permission.
pub fn window_server_windows(owner_pid: u32) -> Vec<WindowEntry> {
    autoreleasepool(|_| {
        let mut windows = window_list(CGWindowListOption::OptionAll, kCGNullWindowID, window_entry);
        windows.retain(|window| window.owner_pid == owner_pid);
        windows
    })
}

/// The windows on screen, the front one first, without the desktop's own (its icons and picture): who owns each, its
/// level, its bounds and its opacity, and nothing else (T-06-34). Needs no permission.
pub(super) fn on_screen_windows() -> Vec<Listed> {
    let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    window_list(options, kCGNullWindowID, listed)
}

/// The level of the window `number`, from the window server's description of that one window; `None` when it gives
/// none. Unlike [`on_screen_windows`] this also answers for the desktop's own windows. Needs no permission.
pub(super) fn window_level(number: u32) -> Option<i32> {
    window_list(CGWindowListOption::OptionIncludingWindow, number, window_entry)
        .into_iter()
        .find(|window| window.number == number)
        .map(|window| window.layer)
}

/// What `read` makes of each window description of the window server's list, in the list's order; a window it makes
/// nothing of is left out. `window` is the one `option` is about, `kCGNullWindowID` for none.
fn window_list<T>(option: CGWindowListOption, window: u32, read: fn(&CFDictionary) -> Option<T>) -> Vec<T> {
    let Some(list) = CGWindowListCopyWindowInfo(option, window) else {
        return Vec::new();
    };
    // SAFETY: the list holds Core Foundation objects; the type of each one is checked before it is used.
    let list = unsafe { list.cast_unchecked::<CFType>() };
    (0..list.len())
        .filter_map(|index| list.get(index))
        .filter_map(|window| read(window.downcast_ref::<CFDictionary>()?))
        .collect()
}

/// A window's description as a [`Listed`]; `None` when a value every window has is missing or of another type.
fn listed(window: &CFDictionary) -> Option<Listed> {
    // SAFETY: constants of CoreGraphics, set before any code of the process runs and never written again.
    let (owner_key, layer_key, bounds_key, alpha_key) =
        unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds, kCGWindowAlpha) };
    let [x, y, w, h] = rectangle(window, bounds_key)?;
    Some(Listed {
        owner_pid: u32::try_from(number(window, owner_key)?).ok()?,
        layer: i32::try_from(number(window, layer_key)?).ok()?,
        bounds: PointRect { x, y, w, h },
        alpha: value(window, alpha_key)?.downcast_ref::<CFNumber>()?.as_f64()?,
    })
}

/// A window's description as a [`WindowEntry`]; `None` when a value every window has is missing or of another type.
fn window_entry(window: &CFDictionary) -> Option<WindowEntry> {
    // SAFETY: constants of CoreGraphics, set before any code of the process runs and never written again.
    let (number_key, owner_key, layer_key, bounds_key, onscreen_key) = unsafe {
        (
            kCGWindowNumber,
            kCGWindowOwnerPID,
            kCGWindowLayer,
            kCGWindowBounds,
            kCGWindowIsOnscreen,
        )
    };
    Some(WindowEntry {
        number: u32::try_from(number(window, number_key)?).ok()?,
        owner_pid: u32::try_from(number(window, owner_key)?).ok()?,
        layer: i32::try_from(number(window, layer_key)?).ok()?,
        bounds: rectangle(window, bounds_key)?,
        // The key is absent for a window that is not on screen.
        onscreen: value(window, onscreen_key)
            .is_some_and(|flag| flag.downcast_ref::<CFBoolean>().is_some_and(CFBoolean::as_bool)),
    })
}

fn value(window: &CFDictionary, key: &CFString) -> Option<CFRetained<CFType>> {
    // SAFETY: a window's description has CFString keys and Core Foundation objects as values, and is only read.
    let window = unsafe { window.cast_unchecked::<CFString, CFType>() };
    window.get(key)
}

fn number(window: &CFDictionary, key: &CFString) -> Option<i64> {
    value(window, key)?.downcast_ref::<CFNumber>()?.as_i64()
}

fn rectangle(window: &CFDictionary, key: &CFString) -> Option<[f64; 4]> {
    let value = value(window, key)?;
    let dictionary = value.downcast_ref::<CFDictionary>()?;
    let mut rect = CGRect::default();
    // SAFETY: `dictionary` is a CFDictionary, which the function only reads, and `rect` is writable.
    let read = unsafe { CGRectMakeWithDictionaryRepresentation(Some(dictionary), &mut rect) };
    read.then(|| {
        let rect = point_rect(rect);
        [rect.x, rect.y, rect.w, rect.h]
    })
}

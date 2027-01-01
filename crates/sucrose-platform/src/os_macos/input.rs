//! The mouse of macOS for a web wallpaper (06-CONTEXT D-11): global monitors of NSEvent, which need no permission and
//! only read. macOS hands them a copy of what goes to other programs, and nothing here can change or hold back an event.
//! What they hear becomes [`InputEvent`](crate::input::InputEvent)s through `input_mac.rs`. Also here: the pointer, the
//! window that would get a press, and the two values an engine needs to hand an event to its page. No key is read, and
//! nothing of an event is ever logged (T-04-45).

use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
};

use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSWindow};
use objc2_core_graphics::{
    CGDisplayBounds, CGEvent, CGEventFlags, CGMainDisplayID, CGScrollEventUnit, CGWindowLevelForKey, CGWindowLevelKey,
};
use objc2_foundation::{NSPoint, NSProcessInfo};

use super::{display, event_loop};
use crate::{
    LoopEvent,
    geometry::mac::virtual_factor,
    input_mac::{MouseKind, MouseReader, UnderPointer, button_of, desktop_press, pixel_of, point_of},
};

/// What turns a point of AppKit's screen into a pixel of the virtual screen (see `input_mac::pixel_of`).
#[derive(Debug, Clone, Copy)]
struct Space {
    main_height: f64,
    factor: f64,
}

thread_local! {
    /// The main thread's [`Space`], read once and again after a display change, so that a move costs no display query.
    static SPACE: Cell<Option<Space>> = const { Cell::new(None) };
}

fn space() -> Space {
    let read = || Space {
        main_height: display::main_height(),
        factor: virtual_factor(&display::displays()),
    };
    // Only the main thread hears of a display change (the loop's observer), so only there the answer is kept.
    if MainThreadMarker::new().is_none() {
        return read();
    }
    SPACE.get().unwrap_or_else(|| {
        let space = read();
        SPACE.set(Some(space));
        space
    })
}

/// Reads the displays again at the next event: they changed.
pub(super) fn forget_space() {
    SPACE.set(None);
}

/// The pixel of the virtual screen the pointer is on now.
fn pointer() -> (i32, i32) {
    let space = space();
    let at = NSEvent::mouseLocation();
    pixel_of((at.x, at.y), space.main_height, space.factor)
}

/// The cursor position in pixels of the virtual screen.
pub(crate) fn cursor_position() -> Option<(i32, i32)> {
    Some(autoreleasepool(|_| pointer()))
}

/// The point of the screen, as AppKit counts it (points from the bottom-left corner of the main display, y upwards), in
/// the middle of the pixel `at` of the virtual screen: what an engine converts into its own view.
#[must_use]
pub fn screen_point(at: (i32, i32)) -> (f64, f64) {
    autoreleasepool(|_| {
        let space = space();
        point_of(at, space.main_height, space.factor)
    })
}

/// The longest time in seconds between the two presses of a double click, as the person set it.
#[must_use]
pub fn double_click_interval() -> f64 {
    NSEvent::doubleClickInterval()
}

/// Where a CoreGraphics event has to lie so that the NSEvent made of it, which has no window, has `place`, a point of
/// one of our windows, as its location: macOS gives such an event its place on the screen, counted from the bottom of
/// the main display, and WebKit and Chromium take that location for one in the window of their view.
#[must_use]
pub fn unwindowed(place: NSPoint) -> NSPoint {
    NSPoint::new(place.x, CGDisplayBounds(CGMainDisplayID()).size.height - place.y)
}

/// A turn of the wheel by `delta` whole pixels, positive away from the user, for a view to scroll with: at `place`, a
/// point of the view's window, now and with no key held. NSEvent has no constructor for the wheel. `None` when macOS
/// makes no event.
#[must_use]
pub fn wheel_event(place: NSPoint, delta: i32) -> Option<Retained<NSEvent>> {
    let scroll = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 1, delta, 0, 0)?;
    CGEvent::set_location(Some(&scroll), unwindowed(place));
    // Else the keys held at the moment (Chromium's cocoa_test_event_utils.mm).
    CGEvent::set_flags(Some(&scroll), CGEventFlags::empty());
    // Nanoseconds since the start of the system. `as` saturates.
    let now = NSProcessInfo::processInfo().systemUptime() * 1e9;
    CGEvent::set_timestamp(Some(&scroll), now as u64);
    NSEvent::eventWithCGEvent(&scroll)
}

/// Whether a press at the pixel `at` goes to the desktop: the window that would get it, and not the front one of the
/// window list, because the Dock keeps a window over the whole display that takes no press (runner images). False off
/// the main thread, the only one that can ask.
pub(crate) fn press_lands_on_desktop(at: (i32, i32)) -> bool {
    let icon_level = CGWindowLevelForKey(CGWindowLevelKey::DesktopIconWindowLevelKey);
    desktop_press(under_pointer(at), icon_level)
}

fn under_pointer(at: (i32, i32)) -> UnderPointer {
    let Some(mtm) = MainThreadMarker::new() else {
        return UnderPointer::Unknown;
    };
    autoreleasepool(|_| {
        let (x, y) = screen_point(at);
        // 0 for "leave no window out": windows of every program, without those that let the mouse through.
        let number = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSPoint::new(x, y), 0, mtm);
        match u32::try_from(number) {
            Ok(0) => UnderPointer::Nothing,
            Ok(number) => display::window_level(number).map_or(UnderPointer::Unknown, UnderPointer::Level),
            Err(_) => UnderPointer::Unknown,
        }
    })
}

/// What the reader is told of `event`; `None` for what no page hears.
fn kind_of(event: &NSEvent) -> Option<MouseKind> {
    let button = || button_of(event.buttonNumber());
    Some(match event.r#type() {
        NSEventType::MouseMoved => MouseKind::Moved,
        NSEventType::LeftMouseDragged | NSEventType::RightMouseDragged | NSEventType::OtherMouseDragged => {
            MouseKind::Dragged
        }
        NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown => {
            MouseKind::Down(button()?)
        }
        NSEventType::LeftMouseUp | NSEventType::RightMouseUp | NSEventType::OtherMouseUp => MouseKind::Up(button()?),
        // Sideways scrolling is not passed on (06-CONTEXT D-65 (9)).
        NSEventType::ScrollWheel => MouseKind::Wheel {
            delta: event.scrollingDeltaY(),
            precise: event.hasPreciseScrollingDeltas(),
        },
        _ => return None,
    })
}

/// The global monitor of the mouse, for as long as this lives. Made and dropped on the main thread, which is where
/// AppKit calls it; what it hears goes to the loop's handler as [`LoopEvent::Input`].
#[derive(Debug)]
pub(super) struct MouseMonitors(Retained<AnyObject>);

impl MouseMonitors {
    /// `None` when macOS gives no monitor.
    pub(super) fn new() -> Option<Self> {
        forget_space();
        let mask = NSEventMask::MouseMoved
            | NSEventMask::LeftMouseDragged
            | NSEventMask::RightMouseDragged
            | NSEventMask::OtherMouseDragged
            | NSEventMask::LeftMouseDown
            | NSEventMask::LeftMouseUp
            | NSEventMask::RightMouseDown
            | NSEventMask::RightMouseUp
            | NSEventMask::OtherMouseDown
            | NSEventMask::OtherMouseUp
            | NSEventMask::ScrollWheel;
        let reader = RefCell::new(MouseReader::default());
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| {
            autoreleasepool(|_| {
                // SAFETY: AppKit hands the monitor a live event, which is only read and not kept beyond this call.
                let event = unsafe { event.as_ref() };
                let Some(kind) = kind_of(event) else {
                    return;
                };
                // Read first, then delivered: the reader is not borrowed while the loop's handler runs.
                let events = reader.borrow_mut().read(kind, pointer());
                for event in events {
                    event_loop::deliver(LoopEvent::Input(event));
                }
            });
        });
        autoreleasepool(|_| NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &handler)).map(Self)
    }
}

impl Drop for MouseMonitors {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            // SAFETY: the object `addGlobalMonitorForEventsMatchingMask:handler:` returned, removed once, here.
            unsafe { NSEvent::removeMonitor(&self.0) };
        });
    }
}

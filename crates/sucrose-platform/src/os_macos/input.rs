//! The mouse and the keys of macOS for a web wallpaper (06-CONTEXT D-11). The mouse comes from global monitors of
//! NSEvent, which need no permission; the keys from an event tap that only listens, and only where the person allowed
//! Input Monitoring. Both get a copy of what goes to other programs, and nothing here can change or hold back an event.
//! What they hear becomes [`InputEvent`](crate::input::InputEvent)s through `input_mac.rs` and `keys_mac.rs`. Also here:
//! the pointer, the window that would get a press, and what an engine needs to hand an event to its page.
//! Nothing of an event is ever logged or kept (T-04-45, T-06-143).

use std::{
    cell::{Cell, OnceCell, RefCell},
    ffi::c_void,
    ptr::NonNull,
};

use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::AnyObject,
};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSWindow};
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGDisplayBounds, CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType, CGMainDisplayID, CGScrollEventUnit, CGWindowLevelForKey, CGWindowLevelKey,
};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};

use super::{display, event_loop};
use crate::{
    LoopEvent,
    geometry::mac::virtual_factor,
    input::{InputEvent, KeyModifiers, KeyStroke, StrokeKind},
    input_mac::{MouseKind, MouseReader, UnderPointer, button_of, desktop_press, pixel_of, point_of},
    keys_mac::{Heard, KeyReader},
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

/// A key as an event of the window of number `window`, for the view of a page to take with `keyDown:`, `keyUp:` or
/// `flagsChanged:`, now: both web engines read `key`, `code` and `keyCode` from the event itself. A held key comes as
/// repeated presses, none of them marked as a repeat, as a page gets it on Windows. `None` when macOS makes no event.
/// Nothing of the key is logged (T-06-143).
#[must_use]
pub fn key_event(window: isize, stroke: &KeyStroke) -> Option<Retained<NSEvent>> {
    let kind = match stroke.kind {
        StrokeKind::Down => NSEventType::KeyDown,
        StrokeKind::Up => NSEventType::KeyUp,
        StrokeKind::Modifier { .. } => NSEventType::FlagsChanged,
    };
    let text = |unit: u16| match unit {
        0 => NSString::new(),
        unit => NSString::from_str(&String::from_utf16_lossy(&[unit])),
    };
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::new(0.0, 0.0),
        key_flags(stroke.modifiers),
        NSProcessInfo::processInfo().systemUptime(),
        window,
        None,
        &text(stroke.character),
        &text(stroke.unmodified),
        false,
        stroke.code,
    )
}

/// The flags of an NSEvent that say which modifiers are held.
fn key_flags(held: KeyModifiers) -> NSEventModifierFlags {
    let mut flags = NSEventModifierFlags::empty();
    for (down, flag) in [
        (held.shift, NSEventModifierFlags::Shift),
        (held.control, NSEventModifierFlags::Control),
        (held.option, NSEventModifierFlags::Option),
        (held.command, NSEventModifierFlags::Command),
        (held.caps_lock, NSEventModifierFlags::CapsLock),
        (held.numeric_pad, NSEventModifierFlags::NumericPad),
        (held.function, NSEventModifierFlags::Function),
    ] {
        flags.set(flag, down);
    }
    flags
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

/// What the callback of the key tap works with.
#[derive(Default)]
struct TapState {
    /// The tap's port, to turn it on again when macOS turned it off.
    port: OnceCell<CFRetained<CFMachPort>>,
    reader: RefCell<KeyReader>,
}

impl TapState {
    /// What `event` of the kind `kind` is for a page.
    fn read(&self, kind: CGEventType, event: &CGEvent) -> Option<KeyStroke> {
        let heard = match kind {
            CGEventType::KeyDown => Heard::Down,
            CGEventType::KeyUp => Heard::Up,
            CGEventType::FlagsChanged => Heard::Flags,
            _ => return None,
        };
        let code = CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventKeycode);
        let code = u16::try_from(code).ok()?;
        let flags = CGEvent::flags(Some(event)).0;
        let (characters, unmodified) = if heard == Heard::Flags {
            // NSEvent raises an exception when a change of the flags is asked for its characters.
            (String::new(), String::new())
        } else {
            let key = NSEvent::eventWithCGEvent(event)?;
            let text = |text: Option<Retained<NSString>>| text.map(|text| text.to_string()).unwrap_or_default();
            (text(key.characters()), text(key.charactersIgnoringModifiers()))
        };
        self.reader
            .borrow_mut()
            .read(heard, code, flags, &characters, &unmodified)
    }
}

/// Called on the main run loop for each key of the session, and when macOS turned the tap off. It is kept short: macOS
/// turns a tap off whose callback takes long. The event goes on unchanged, and a listening tap could not change it.
unsafe extern "C-unwind" fn tapped(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    info: *mut c_void,
) -> *mut CGEvent {
    // A pool of its own: the run loop calls this outside any event of AppKit, so nothing else would drain the NSEvent
    // and the strings of each key.
    autoreleasepool(|_| {
        // SAFETY: `info` is the TapState of the KeyTap that made this tap. It is freed only after the tap is
        // invalidated, and both that and this call happen on the main thread.
        let state = unsafe { &*info.cast::<TapState>() };
        if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
            if let Some(port) = state.port.get() {
                CGEvent::tap_enable(port, true);
            }
            tracing::debug!("macOS turned the key tap off, it is on again");
            return;
        }
        // SAFETY: the event macOS passes with a key is live for the length of the call, and only read.
        let Some(stroke) = state.read(kind, unsafe { event.as_ref() }) else {
            return;
        };
        // Last: nothing of the state is used after the handler ran, which may drop the tap.
        hand_on(stroke);
    });
    event.as_ptr()
}

/// `extern "C"`: a panic of the loop's handler ends the process here instead of unwinding through CoreFoundation, as
/// for the loop's timers.
#[expect(
    improper_ctypes_definitions,
    reason = "called from Rust alone; the ABI is what ends a panic here"
)]
extern "C" fn hand_on(stroke: KeyStroke) {
    event_loop::deliver(LoopEvent::Input(InputEvent::KeyStroke(stroke)));
}

/// An event tap that only listens to the keys of the session, for as long as this lives. Made and dropped on the main
/// thread, whose run loop calls it in every common mode; what it hears goes to the loop's handler as
/// [`LoopEvent::Input`]. While any program has macOS's secure event input on (a password field), it hears nothing.
#[derive(Debug)]
pub(super) struct KeyTap {
    port: CFRetained<CFMachPort>,
    source: CFRetained<CFRunLoopSource>,
    /// Owned by this and lent to the callback.
    state: NonNull<TapState>,
}

impl KeyTap {
    /// `None` when macOS gives no tap. Whether macOS allows the keys is the caller's question, not this one: a tap it
    /// does not allow is made all the same and hears nothing.
    pub(super) fn new() -> Option<Self> {
        let mask = [CGEventType::KeyDown, CGEventType::KeyUp, CGEventType::FlagsChanged]
            .into_iter()
            .fold(0_u64, |mask, kind| mask | (1 << kind.0));
        let state: NonNull<TapState> = NonNull::from(Box::leak(Box::default()));
        // SAFETY: `tapped` has the signature of CGEventTapCallBack, and `state` stays valid until the port is
        // invalidated, here on a failure or in Drop.
        let port = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                mask,
                Some(tapped),
                state.as_ptr().cast::<c_void>(),
            )
        };
        let source = port
            .as_ref()
            .and_then(|port| CFMachPort::new_run_loop_source(None, Some(port), 0));
        let run_loop = CFRunLoop::main();
        let (Some(port), Some(source), Some(run_loop)) = (port.as_ref(), source, run_loop) else {
            if let Some(port) = port {
                port.invalidate();
            }
            // SAFETY: the box leaked above; no tap calls with it any more, or none was made.
            drop(unsafe { Box::from_raw(state.as_ptr()) });
            return None;
        };
        // SAFETY: the callback is on this thread and does not run before the run loop does.
        let _ = unsafe { state.as_ref() }.port.set(port.clone());
        // SAFETY: a constant of CoreFoundation, set before any code of the process runs and never written again.
        let modes = unsafe { kCFRunLoopCommonModes };
        run_loop.add_source(Some(&source), modes);
        CGEvent::tap_enable(port, true);
        Some(Self {
            port: port.clone(),
            source,
            state,
        })
    }
}

impl Drop for KeyTap {
    fn drop(&mut self) {
        CGEvent::tap_enable(&self.port, false);
        if let Some(run_loop) = CFRunLoop::main() {
            // SAFETY: a constant of CoreFoundation, as above.
            let modes = unsafe { kCFRunLoopCommonModes };
            run_loop.remove_source(Some(&self.source), modes);
        }
        self.port.invalidate();
        // SAFETY: the box leaked in `new`, freed once, here. The port is invalid, so no callback comes after this; one
        // that is running dropped this itself, as the last thing it does.
        drop(unsafe { Box::from_raw(self.state.as_ptr()) });
    }
}

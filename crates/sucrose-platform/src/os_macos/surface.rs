//! The desktop surface on macOS: one borderless window at the desktop level on one display. It lies under every
//! application window and under the Finder's icons, ignores the mouse (clicks reach the Finder, D-27) and never takes
//! the key focus or activates the process.

use std::{mem::ManuallyDrop, time::Duration};

use objc2::{
    MainThreadMarker, MainThreadOnly,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSColor, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_graphics::{CGWindowLevelForKey, CGWindowLevelKey};
use objc2_foundation::{NSInteger, NSPoint, NSRect, NSSize};

use super::display;
use crate::{
    Placement, PlatformError, RectPx,
    geometry::{
        mac::{PointRect, cocoa_frame, display_for, pixel_rect, points_of, virtual_factor},
        placement_verdict,
    },
    input::{MouseButton, ShellPress},
};

/// The window level of the surface: the desktop window level (-2147483623), the lowest of the three the probe tried
/// that was on screen and visible on all four hosted images (06-PROBE.md, probe run 51064149715, `level: desktop`).
/// Open for the session on a real Mac: 06-RESEARCH Pitfall 2 (a window at this level may sit behind Apple's wallpaper;
/// the hosted desktops are plain black) and macOS 14.x, which no image has. Change the level here and nowhere else.
const SURFACE_LEVEL_KEY: CGWindowLevelKey = CGWindowLevelKey::DesktopWindowLevelKey;

/// The window level of the desktop surface, as the window server lists it.
pub fn surface_level() -> i32 {
    CGWindowLevelForKey(SURFACE_LEVEL_KEY)
}

/// A window behind the desktop icons of one display. It lives on the main thread (AppKit's windows are not `Send`).
#[derive(Debug)]
pub struct DesktopSurface {
    /// Released by `drop` inside its autorelease pool, as `view` is.
    window: ManuallyDrop<Retained<NSWindow>>,
    /// The window's content view, which an engine draws into.
    view: ManuallyDrop<Retained<NSView>>,
}

/// Where a [`RectPx`] lies on the connected displays.
struct Target {
    /// The window frame in Cocoa's points (origin at the bottom-left corner of the main display).
    frame: NSRect,
    factor: f64,
    main_height: f64,
    /// The display that holds the centre of the rectangle, and its backing scale.
    display: RectPx,
    scale: f64,
    /// The box around all displays.
    virtual_screen: RectPx,
}

fn cannot_attach(message: impl Into<String>) -> PlatformError {
    PlatformError::Failed {
        context: "attach the desktop surface",
        message: message.into(),
    }
}

fn union(a: RectPx, b: RectPx) -> RectPx {
    RectPx {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

fn target(rect: RectPx) -> Result<Target, PlatformError> {
    let displays = display::displays();
    let factor = virtual_factor(&displays);
    let Some(holder) = display_for(rect, &displays, factor).and_then(|index| displays.get(index)) else {
        return Err(cannot_attach(format!("no display holds the rectangle {rect:?}")));
    };
    let main_height = display::main_height();
    let points = cocoa_frame(points_of(rect, factor), main_height);
    let on_display = pixel_rect(holder.bounds, factor);
    Ok(Target {
        frame: NSRect::new(NSPoint::new(points.x, points.y), NSSize::new(points.w, points.h)),
        factor,
        main_height,
        display: on_display,
        scale: holder.scale,
        virtual_screen: displays
            .iter()
            .map(|display| pixel_rect(display.bounds, factor))
            .fold(on_display, union),
    })
}

/// The window's frame read back, in CoreGraphics points (the space of the window server's bounds).
fn frame_points(window: &NSWindow, main_height: f64) -> PointRect {
    cocoa_frame(display::point_rect(window.frame()), main_height)
}

impl DesktopSurface {
    /// Shows a black window behind the desktop icons, covering `rect` (see [`RectPx`]), on the display that holds the
    /// centre of the rectangle. Only the process main thread can, and the window appears as its run loop runs.
    ///
    /// # Errors
    /// Off the main thread, and for a rectangle on no display.
    pub fn attach(rect: RectPx) -> Result<Self, PlatformError> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(cannot_attach("AppKit runs only on the process main thread"));
        };
        autoreleasepool(|_| {
            let target = target(rect)?;
            // AppKit needs its application object before it makes a window.
            NSApplication::sharedApplication(mtm);
            // SAFETY: on the main thread. What AppKit asks of a window made in code is that it is not also released
            // by `close`, which is turned off right below.
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    target.frame,
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            // SAFETY: the `Retained` owns the window, so closing it must not release it a second time.
            unsafe { window.setReleasedWhenClosed(false) };
            let Some(view) = window.contentView() else {
                return Err(cannot_attach("the window has no content view"));
            };
            window.setFrame_display(target.frame, true);
            window.setLevel(surface_level() as NSInteger);
            // On every Space, unmoved by Mission Control and left out of the window cycle.
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            window.setIgnoresMouseEvents(true);
            // "Hide Others" must not take the wallpaper away.
            window.setCanHide(false);
            window.setOpaque(true);
            window.setBackgroundColor(Some(&NSColor::blackColor()));
            window.setHasShadow(false);
            // Ordered in without activating the process or making the window key.
            window.orderFrontRegardless();
            tracing::info!(
                window = window.windowNumber(),
                level = window.level(),
                frame_points = ?frame_points(&window, target.main_height),
                scale = target.scale,
                rect = ?rect,
                "desktop surface attached"
            );
            Ok(Self {
                window: ManuallyDrop::new(window),
                view: ManuallyDrop::new(view),
            })
        })
    }

    /// The content view (`NSView *`) an engine draws into.
    pub fn native_handle(&self) -> u64 {
        Retained::as_ptr(&self.view).expose_provenance() as u64
    }

    /// The window's number in the window server's list; 0 while the window has none.
    pub fn window_number(&self) -> u32 {
        u32::try_from(self.window.windowNumber()).unwrap_or(0)
    }

    /// Never true: a borderless window cannot become key.
    pub fn has_keyboard_focus(&self) -> bool {
        false
    }

    /// Returns at once: clicks on the desktop go to the Finder alone.
    pub fn wait_for_shell_press(&self, _button: MouseButton, _at: (i32, i32), _limit: Duration) -> ShellPress {
        ShellPress::NotShared
    }

    /// Moves the same window onto `rect` and reports where it really is.
    ///
    /// # Errors
    /// For a rectangle on no display; the window stays where it was.
    pub fn set_rect(&self, rect: RectPx) -> Result<Placement, PlatformError> {
        autoreleasepool(|_| {
            let target = target(rect)?;
            self.window.setFrame_display(target.frame, true);
            let actual = pixel_rect(frame_points(&self.window, target.main_height), target.factor);
            Ok(Placement {
                target: rect,
                local: rect,
                parent: target.display,
                actual,
                virtual_screen: target.virtual_screen,
                verdict: placement_verdict(rect, actual, target.display),
            })
        })
    }

    /// Not available on macOS yet.
    ///
    /// # Errors
    /// Always.
    pub fn hold_frame(&self) -> Result<f32, PlatformError> {
        Err(PlatformError::Unsupported("holding a frame"))
    }

    /// Never true: no frame is held.
    pub fn raise_held_frame(&self) -> bool {
        false
    }

    /// Does nothing: no frame is ever held.
    pub fn release_frame(&self) {}

    /// Never true: no frame is held.
    pub fn holds_frame(&self) -> bool {
        false
    }

    /// Never true: no other process can destroy the window.
    pub fn destroyed_externally(&self) -> bool {
        false
    }
}

impl Drop for DesktopSurface {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            self.window.orderOut(None);
            self.window.close();
            // Released here and not after `drop` returns: what AppKit autoreleases while it frees a window needs a pool,
            // and the main thread of a renderer has none of its own.
            // SAFETY: `drop` runs once and neither field is read after this.
            unsafe {
                ManuallyDrop::drop(&mut self.window);
                ManuallyDrop::drop(&mut self.view);
            }
        });
    }
}

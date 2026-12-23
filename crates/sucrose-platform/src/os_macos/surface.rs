//! The desktop surface on macOS: one borderless window at the desktop level on one display. It lies under every
//! application window and under the Finder's icons, ignores the mouse (clicks reach the Finder, D-27) and never takes
//! the key focus or activates the process.
//!
//! AppKit moves a window whose display goes away, and a change of the displays or of the Space must not leave the
//! wallpaper somewhere else, so the surface watches for both and puts itself back. The held frame of a Heavy pause is a
//! second window above it (hold.rs), which moves with it.
//!
//! An engine draws into a view of the surface's own, a subview of the window's content view, which clips it. Mostly it
//! fills the window. With separate Spaces a window is shown on one display only, so a Span is one surface per display,
//! each with a view as large as the whole picture, placed so that the window shows its display's part (D-075); the view
//! stays the same one when a surface gains or loses its picture.

use std::{
    cell::{Cell, RefCell},
    mem::ManuallyDrop,
    rc::{Rc, Weak},
    time::Duration,
};

use objc2::{
    MainThreadMarker, MainThreadOnly,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{
    NSApplication, NSApplicationDidChangeScreenParametersNotification, NSAutoresizingMaskOptions, NSBackingStoreType,
    NSColor, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode, NSWindowStyleMask,
    NSWorkspaceActiveSpaceDidChangeNotification,
};
use objc2_core_graphics::{CGWindowLevelForKey, CGWindowLevelKey};
use objc2_foundation::{NSInteger, NSPoint, NSRect, NSSize};

use super::{
    display,
    hold::{self, Held},
    observers::{Center, Observer},
};
use crate::{
    Placement, PlatformError, RectPx,
    geometry::{
        mac::{PointRect, cocoa_frame, display_for, part_frame, pixel_rect, points_of, virtual_factor},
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

/// How far, in points, a window may sit from its place before it is moved back.
const FRAME_TOLERANCE: f64 = 0.5;

/// A window behind the desktop icons of one display. It lives on the main thread (AppKit's windows are not `Send`).
#[derive(Debug)]
pub struct DesktopSurface {
    /// The observers of display and Space changes; they go before the window does.
    observers: ManuallyDrop<[Observer; 2]>,
    /// Released by `drop` inside its autorelease pool, as the other fields are.
    state: ManuallyDrop<Rc<State>>,
}

/// What the surface and its observers share, on the main thread.
#[derive(Debug)]
struct State {
    window: Retained<NSWindow>,
    /// The view an engine draws into, a subview of the window's content view.
    view: Retained<NSView>,
    /// The rectangle of the window as last asked for, in CoreGraphics points: it stays what it is when the factor
    /// between points and [`RectPx`] changes with the displays.
    points: Cell<PointRect>,
    /// The picture the window shows a part of, in CoreGraphics points; `None` while the view fills the window.
    picture: Cell<Option<PointRect>>,
    /// Set while the window is being put back: setting a frame can post a notification that comes back here.
    busy: Cell<bool>,
    /// The held frame of a Heavy pause. Never borrowed while AppKit is called, which can call back.
    held: RefCell<Option<Held>>,
}

/// Where a [`RectPx`] lies on the connected displays.
struct Target {
    /// The window frame in Cocoa's points (origin at the bottom-left corner of the main display).
    frame: NSRect,
    /// The same rectangle in CoreGraphics points (origin at the top-left corner of the main display).
    points: PointRect,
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
    let points = points_of(rect, factor);
    let on_display = pixel_rect(holder.bounds, factor);
    Ok(Target {
        frame: ns_rect(cocoa_frame(points, main_height)),
        points,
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

fn ns_rect(rect: PointRect) -> NSRect {
    NSRect::new(NSPoint::new(rect.x, rect.y), NSSize::new(rect.w, rect.h))
}

/// The window's frame read back, in CoreGraphics points (the space of the window server's bounds).
fn frame_points(window: &NSWindow, main_height: f64) -> PointRect {
    cocoa_frame(display::point_rect(window.frame()), main_height)
}

/// Whether an edge or a size of `got` is more than [`FRAME_TOLERANCE`] away from `want`.
fn differs(got: PointRect, want: PointRect) -> bool {
    [got.x - want.x, got.y - want.y, got.w - want.w, got.h - want.h]
        .iter()
        .any(|difference| difference.abs() > FRAME_TOLERANCE)
}

/// On every Space, unmoved by Mission Control and left out of the window cycle.
fn collection_behavior() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::IgnoresCycle
}

/// A black borderless window at the surface's level with the frame `frame`, which ignores the mouse and cannot become
/// key. It is not on screen yet.
pub(super) fn wallpaper_window(mtm: MainThreadMarker, frame: NSRect) -> Retained<NSWindow> {
    // SAFETY: on the main thread. What AppKit asks of a window made in code is that it is not also released by
    // `close`, which is turned off right below.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: the `Retained` owns the window, so closing it must not release it a second time.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setFrame_display(frame, true);
    window.setLevel(surface_level() as NSInteger);
    window.setCollectionBehavior(collection_behavior());
    window.setIgnoresMouseEvents(true);
    // "Hide Others" must not take the wallpaper away.
    window.setCanHide(false);
    window.setOpaque(true);
    window.setBackgroundColor(Some(&NSColor::blackColor()));
    window.setHasShadow(false);
    window
}

impl State {
    /// The window's number in the window server's list; 0 while the window has none.
    fn number(&self) -> u32 {
        u32::try_from(self.window.windowNumber()).unwrap_or(0)
    }

    /// The window of the held frame, if one is held; the borrow ends before the caller touches it.
    fn held_window(&self) -> Option<Retained<NSWindow>> {
        self.held.borrow().as_ref().map(Held::window)
    }

    /// Gives the view its place: over the whole window, which it then follows, or the frame of its picture, which the
    /// window shows a part of. `true` when the frame changed; an engine hears of that from the view's own notification.
    fn place_view(&self) -> bool {
        let (frame, mask) = match self.picture.get() {
            None => (
                NSRect::new(NSPoint::new(0.0, 0.0), self.window.frame().size),
                NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
            ),
            Some(picture) => (
                ns_rect(part_frame(self.points.get(), picture)),
                NSAutoresizingMaskOptions::ViewNotSizable,
            ),
        };
        if self.view.autoresizingMask() != mask {
            self.view.setAutoresizingMask(mask);
        }
        let changed = differs(display::point_rect(self.view.frame()), display::point_rect(frame));
        if changed {
            self.view.setFrame(frame);
        }
        changed
    }

    /// Puts the window and its view back as `attach`, `set_rect` or their part forms left them, after a display or a
    /// Space change (D-27). While no display holds the window's rectangle it stays where the OS put it, and goes back
    /// when the display returns.
    fn reassert(&self) {
        if self.busy.replace(true) {
            return;
        }
        autoreleasepool(|_| self.put_back());
        self.busy.set(false);
    }

    fn put_back(&self) {
        let displays = display::displays();
        let factor = virtual_factor(&displays);
        let points = self.points.get();
        if display_for(pixel_rect(points, factor), &displays, factor).is_none() {
            tracing::debug!(frame_points = ?points, "no display holds the desktop surface now");
            return;
        }
        let main_height = display::main_height();
        let wanted = cocoa_frame(points, main_height);
        let window = &self.window;
        // Only what differs is set, so that nothing done here can post its way back into a loop.
        let mut changed = false;
        if window.level() != surface_level() as NSInteger {
            window.setLevel(surface_level() as NSInteger);
            changed = true;
        }
        if window.collectionBehavior() != collection_behavior() {
            window.setCollectionBehavior(collection_behavior());
            changed = true;
        }
        if !window.ignoresMouseEvents() {
            window.setIgnoresMouseEvents(true);
            changed = true;
        }
        if differs(display::point_rect(window.frame()), wanted) {
            window.setFrame_display(ns_rect(wanted), true);
            changed = true;
        }
        if self.place_view() {
            changed = true;
        }
        if let Some(held) = self.held_window() {
            if differs(display::point_rect(held.frame()), wanted) {
                held.setFrame_display(ns_rect(wanted), true);
            }
            // The held frame first and the surface right below it: ordered in front, the surface would cover the
            // picture for a moment, and it is black while the engine has let go of its own.
            held.orderFrontRegardless();
            window.orderWindow_relativeTo(NSWindowOrderingMode::Below, held.windowNumber());
        } else {
            window.orderFrontRegardless();
        }
        if changed {
            tracing::info!(
                window = window.windowNumber(),
                level = window.level(),
                frame_points = ?frame_points(window, main_height),
                wanted_points = ?points,
                "desktop surface put back"
            );
        }
    }
}

/// Calls [`State::reassert`] when the displays or the active Space change, for as long as the surface lives.
fn watch(state: &Rc<State>) -> [Observer; 2] {
    let handler = || {
        let state: Weak<State> = Rc::downgrade(state);
        move || {
            if let Some(state) = state.upgrade() {
                state.reassert();
            }
        }
    };
    // SAFETY: constants of AppKit that are never written.
    let (displays, space) = unsafe {
        (
            NSApplicationDidChangeScreenParametersNotification,
            NSWorkspaceActiveSpaceDidChangeNotification,
        )
    };
    [
        Observer::new(Center::Default, displays, handler()),
        Observer::new(Center::Workspace, space, handler()),
    ]
}

impl DesktopSurface {
    /// Shows a black window behind the desktop icons, covering `rect` (see [`RectPx`]), on the display that holds the
    /// centre of the rectangle, else on the one it covers most. Only the process main thread can, and the window appears
    /// as its run loop runs.
    ///
    /// # Errors
    /// Off the main thread, and for a rectangle on no display.
    pub fn attach(rect: RectPx) -> Result<Self, PlatformError> {
        Self::show(rect, None)
    }

    /// As [`DesktopSurface::attach`], with a view as large as `picture` placed so that the window over `rect` shows the
    /// part of the picture lying there. The window stays the size of `rect`.
    ///
    /// # Errors
    /// Off the main thread, and for a rectangle on no display.
    pub(crate) fn attach_part(rect: RectPx, picture: RectPx) -> Result<Self, PlatformError> {
        Self::show(rect, Some(picture))
    }

    fn show(rect: RectPx, picture: Option<RectPx>) -> Result<Self, PlatformError> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(cannot_attach("AppKit runs only on the process main thread"));
        };
        autoreleasepool(|_| {
            let target = target(rect)?;
            // AppKit needs its application object before it makes a window.
            NSApplication::sharedApplication(mtm);
            let window = wallpaper_window(mtm, target.frame);
            let Some(content) = window.contentView() else {
                return Err(cannot_attach("the window has no content view"));
            };
            // As the probe showed a part of a larger view (06-PROBE.md `b_span_slices`): a layer-backed content view
            // that clips to its bounds, with the view an engine draws into inside it.
            content.setWantsLayer(true);
            if let Some(layer) = content.layer() {
                layer.setMasksToBounds(true);
            }
            let view = NSView::initWithFrame(NSView::alloc(mtm), content.bounds());
            content.addSubview(&view);
            let state = Rc::new(State {
                window,
                view,
                points: Cell::new(target.points),
                picture: Cell::new(picture.map(|picture| points_of(picture, target.factor))),
                busy: Cell::new(false),
                held: RefCell::new(None),
            });
            state.place_view();
            // Ordered in without activating the process or making the window key.
            state.window.orderFrontRegardless();
            tracing::info!(
                window = state.window.windowNumber(),
                level = state.window.level(),
                frame_points = ?frame_points(&state.window, target.main_height),
                view_points = ?display::point_rect(state.view.frame()),
                scale = target.scale,
                rect = ?rect,
                picture = ?picture,
                "desktop surface attached"
            );
            Ok(Self {
                observers: ManuallyDrop::new(watch(&state)),
                state: ManuallyDrop::new(state),
            })
        })
    }

    /// The view (`NSView *`) an engine draws into: it fills the window, or is as large as the picture of a part.
    pub fn native_handle(&self) -> u64 {
        Retained::as_ptr(&self.state.view).expose_provenance() as u64
    }

    /// The window's number in the window server's list; 0 while the window has none.
    pub fn window_number(&self) -> u32 {
        self.state.number()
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
        self.place(rect, None)
    }

    /// Moves the same window onto `rect` and its view over `picture`, as [`DesktopSurface::attach_part`] places them,
    /// whether or not the surface showed a part before. The placement reported is the window's.
    ///
    /// # Errors
    /// For a rectangle on no display; the window and its view stay where they were.
    pub(crate) fn set_part(&self, rect: RectPx, picture: RectPx) -> Result<Placement, PlatformError> {
        self.place(rect, Some(picture))
    }

    fn place(&self, rect: RectPx, picture: Option<RectPx>) -> Result<Placement, PlatformError> {
        autoreleasepool(|_| {
            let target = target(rect)?;
            // Before the window moves: what a notification of the move puts back is the new rectangle.
            self.state.points.set(target.points);
            self.state
                .picture
                .set(picture.map(|picture| points_of(picture, target.factor)));
            // A part's view must not stretch with the window; the view gets its place right after.
            if picture.is_some() {
                self.state
                    .view
                    .setAutoresizingMask(NSAutoresizingMaskOptions::ViewNotSizable);
            }
            self.state.window.setFrame_display(target.frame, true);
            self.state.place_view();
            let view = display::point_rect(self.state.view.frame());
            tracing::info!(
                view_x = view.x,
                view_y = view.y,
                view_width = view.w,
                view_height = view.h,
                picture = ?picture,
                "the view of the desktop surface placed"
            );
            if let Some(held) = self.state.held_window() {
                held.setFrame_display(target.frame, true);
            }
            let actual = pixel_rect(frame_points(&self.state.window, target.main_height), target.factor);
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

    /// Copies the picture the window server shows for the surface and returns the share of its pixels that are not
    /// black. When that share is at least 0.01 the surface shows the copy in a window right above itself, until
    /// [`DesktopSurface::release_frame`]; a lower share keeps nothing, so the caller leaves the engine's own picture
    /// alone and the desktop never turns black (D-044).
    ///
    /// # Errors
    /// [`PlatformError::Unsupported`] on a macOS that no longer has the call that copies a window, and
    /// [`PlatformError::Failed`] when the window server gives no picture or one that cannot be read.
    pub fn hold_frame(&self) -> Result<f32, PlatformError> {
        autoreleasepool(|_| {
            // A copy held before goes first: the new one is of what the surface shows now.
            self.release_frame();
            let window = &self.state.window;
            let (share, held) = hold::hold(self.state.number(), window.frame(), window.backingScaleFactor())?;
            *self.state.held.borrow_mut() = held;
            Ok(share)
        })
    }

    /// Puts the held frame above the surface, where it is from the start: it is above whatever an engine draws into
    /// the surface. `false` when no frame is held.
    pub fn raise_held_frame(&self) -> bool {
        let Some(held) = self.state.held_window() else {
            return false;
        };
        hold::raise(&held, self.state.number());
        true
    }

    /// Removes the window of the held frame and frees the picture; nothing happens when none is held.
    pub fn release_frame(&self) {
        // Taken out first: closing its window must find the cell free.
        let held = self.state.held.borrow_mut().take();
        drop(held);
    }

    /// Whether the surface holds a frame now.
    pub fn holds_frame(&self) -> bool {
        self.state.held.borrow().is_some()
    }

    /// Never true: no other process can destroy the window.
    pub fn destroyed_externally(&self) -> bool {
        false
    }
}

impl Drop for DesktopSurface {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            // SAFETY: `drop` runs once and the observers are not read after this. No handler runs now: they run on
            // this thread, from its run loop.
            unsafe { ManuallyDrop::drop(&mut self.observers) };
            self.release_frame();
            self.state.window.orderOut(None);
            self.state.window.close();
            // Released here and not after `drop` returns: what AppKit autoreleases while it frees a window needs a pool,
            // and the main thread of a renderer has none of its own.
            // SAFETY: `drop` runs once and the field is not read after this.
            unsafe { ManuallyDrop::drop(&mut self.state) };
        });
    }
}

//! Closing a Portal window. The X button, Alt+F4, the taskbar, Escape and the tray hint all end here.
//!
//! gpui-pre-windows 0.3.12 sets the rules (see `docs/GPUI.md`, closing windows on Windows):
//! - The OS never destroys a window: a should-close handler answers false. The drag-and-drop target is revoked only when
//!   GPUI drops the window; on a window the OS has destroyed first, the revoke fails, OLE keeps the window's state, and
//!   its renderer and sprite atlas are never released.
//! - A window is hidden while GPUI still has it. The hide deactivates the active window, and GPUI logs "window not found"
//!   when that reaches a window it has removed.
//! - The Portal's own window is not removed at all: closing it ends the process, and a window destroyed just before that
//!   is still listed by the vsync thread, whose `RedrawWindow` then logs "invalid window handle".

use std::time::Duration;

use gpui_kit::{App, AsyncWindowContext, Window};
use raw_window_handle::HasWindowHandle;
use sucrose_platform::PlatformError;

/// How long a window is hidden before it is closed: the time for what the hide sent to it to be handled. Nothing of the
/// window is on screen meanwhile.
pub(crate) const HIDDEN_BEFORE_CLOSE: Duration = Duration::from_millis(50);

/// Closes a window the Portal goes on without (the editor): hidden, then removed through GPUI.
pub fn close_window(window: &Window, cx: &App) {
    close_after(window, cx, hide_later(window), |cx| {
        cx.update(|window, _| window.remove_window()).ok();
    });
}

/// Closes the Portal's own window, which ends the Portal: hidden, then the app quits with the window still alive.
pub fn close_portal(window: &Window, cx: &App) {
    close_after(window, cx, hide_later(window), |cx| {
        cx.update(|_, cx| cx.quit()).ok();
    });
}

/// Calls `hide`, and `then` once the window has been hidden for [`HIDDEN_BEFORE_CLOSE`]. Both run from a task, where
/// nothing of the app is borrowed: hiding the active window activates another one, whose handlers borrow the app at once.
fn close_after(
    window: &Window,
    cx: &App,
    hide: impl FnOnce() + 'static,
    then: impl FnOnce(&mut AsyncWindowContext) + 'static,
) {
    window
        .spawn(cx, async move |cx| {
            hide();
            cx.background_executor().timer(HIDDEN_BEFORE_CLOSE).await;
            then(cx);
        })
        .detach();
}

/// The hide of `window`, to be called while the window is not borrowed. Does nothing where there is no native window
/// (GPUI's test platform) or the OS cannot hide one; the window then closes while it is still shown.
fn hide_later(window: &Window) -> impl FnOnce() + 'static {
    // Not `window.window_handle()`: that is GPUI's own handle.
    let handle = HasWindowHandle::window_handle(window)
        .ok()
        .map(|handle| handle.as_raw());
    move || {
        let Some(handle) = handle else { return };
        match sucrose_platform::current().hide_window(handle) {
            Ok(()) | Err(PlatformError::Unsupported(_)) => {}
            Err(error) => tracing::warn!(%error, "the window cannot be hidden before it closes"),
        }
    }
}

#[cfg(test)]
mod tests {
    // Not `use super::*`: the crate root glob-imports GPUI, whose `test` attribute would shadow the built-in one.
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::{Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, div};

    use super::{HIDDEN_BEFORE_CLOSE, close_after, close_window};

    /// A view that records what it hears about its window being active.
    struct ActivationLog(Rc<RefCell<Vec<bool>>>);

    impl ActivationLog {
        fn new(seen: Rc<RefCell<Vec<bool>>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
            cx.observe_window_activation(window, |log, window, _| {
                log.0.borrow_mut().push(window.is_window_active())
            })
            .detach();
            Self(seen)
        }
    }

    impl Render for ActivationLog {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn settle(window: &mut VisualTestContext) {
        window.executor().advance_clock(HIDDEN_BEFORE_CLOSE);
        window.run_until_parked();
    }

    #[gpui_kit::test]
    fn a_window_is_hidden_first_and_closed_a_moment_later(cx: &mut TestAppContext) {
        let window = cx.add_empty_window();
        let steps = Rc::new(RefCell::new(Vec::new()));
        let (hidden, closed) = (Rc::clone(&steps), Rc::clone(&steps));

        window.update(|window, cx| {
            close_after(
                window,
                cx,
                move || hidden.borrow_mut().push("hidden"),
                move |_| closed.borrow_mut().push("closed"),
            );
        });
        assert!(steps.borrow().is_empty(), "not while the app is borrowed");
        window.run_until_parked();
        assert_eq!(*steps.borrow(), ["hidden"]);
        settle(window);

        assert_eq!(*steps.borrow(), ["hidden", "closed"]);
    }

    #[gpui_kit::test]
    fn the_deactivation_the_hide_causes_reaches_a_window_gpui_still_has(cx: &mut TestAppContext) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let (_, window) = cx.add_window_view(|window, cx| ActivationLog::new(log, window, cx));
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        assert_eq!(*seen.borrow(), [true]);

        window.update(|window, cx| close_window(window, cx));
        window.run_until_parked();
        // What the OS sends because of the hide, which the test platform has no native window for.
        window.deactivate_window();
        assert_eq!(*seen.borrow(), [true, false], "GPUI still had the window");
        settle(window);

        assert!(window.windows().is_empty(), "GPUI removed the window");
    }

    #[gpui_kit::test]
    fn a_second_close_before_the_window_is_gone_is_harmless(cx: &mut TestAppContext) {
        let window = cx.add_empty_window();

        window.update(|window, cx| {
            close_window(window, cx);
            close_window(window, cx);
        });
        window.run_until_parked();
        settle(window);

        assert!(window.windows().is_empty());
    }
}

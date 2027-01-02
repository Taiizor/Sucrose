//! Whether the window still draws. On macOS a display link of the window paces GPUI's drawing, and on a hosted Mac (CI run
//! 53189167584, macos-26-intel) nothing was drawn: the service asked for another page, the Portal changed it and answered,
//! and the screen went on showing the old one, with the window in full view. A page the service asks for is therefore
//! watched: when no frame came, the log gets GPUI's own account of the window, and where the window counts as in view its
//! drawing is started again.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui_kit::{App, Window, WindowVisibility};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use sucrose_platform::PlatformError;

/// How long a frame may take after a page was asked for. A busy Mac draws one within a fraction of it.
const LONGEST: Duration = Duration::from_secs(2);

/// Looks whether `window` draws a frame within [`LONGEST`], and starts its drawing again when it does not.
pub fn watch(window: &Window, cx: &mut App) {
    let handle = HasWindowHandle::window_handle(window)
        .ok()
        .map(|handle| handle.as_raw());
    watch_with(window, cx, move || restart(handle));
}

fn watch_with(window: &Window, cx: &mut App, restart: impl FnOnce() -> bool + 'static) {
    let drawn = frame_mark(window);
    let id = window.window_handle();
    // From the app and not from the window: GPUI describes a window only while nothing borrows it, and the restart reaches
    // handlers that borrow it.
    cx.spawn(async move |cx| {
        cx.background_executor().timer(LONGEST).await;
        if drawn.get() {
            return;
        }
        let Ok(visibility) = id.update(cx, |_, window, _| window.visibility()) else {
            return;
        };
        let state = cx.update(|cx| cx.debug_state()["windows"].to_string());
        if visibility != WindowVisibility::Visible {
            // A window that is covered, minimized or hidden draws nothing until it comes back. The log says so, because
            // macOS has also counted a window in full view as covered (CI run 53209680868, macos-26-intel).
            tracing::info!(%state, "the window draws nothing, the OS counts it as not in view");
            return;
        }
        tracing::warn!(%state, "the window draws nothing although it is in view, its drawing is started again");
        if !restart() {
            return;
        }
        let Ok(drawn) = id.update(cx, |_, window, _| frame_mark(window)) else {
            return;
        };
        cx.background_executor().timer(LONGEST).await;
        if drawn.get() {
            tracing::info!("the window draws again");
        } else {
            tracing::warn!("the window still draws nothing");
        }
    })
    .detach();
}

/// Turns true with the next frame of `window`, which this asks for.
fn frame_mark(window: &Window) -> Rc<Cell<bool>> {
    let drawn = Rc::new(Cell::new(false));
    let mark = Rc::clone(&drawn);
    window.on_next_frame(move |_, _| mark.set(true));
    drawn
}

/// Starts the drawing of the window behind `handle` again. False where nothing was started.
fn restart(handle: Option<RawWindowHandle>) -> bool {
    let Some(handle) = handle else { return false };
    match sucrose_platform::current().restart_drawing(handle) {
        Ok(()) => true,
        Err(PlatformError::Unsupported(_)) => false,
        Err(error) => {
            tracing::warn!(%error, "the window's drawing cannot be started again");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    // Not `use super::*`: the crate root glob-imports GPUI, whose `test` attribute would shadow the built-in one.
    use std::{cell::Cell, rc::Rc};

    use gpui_kit::{Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, WindowVisibility, div};

    use super::{LONGEST, watch_with};

    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    /// Watches a window of GPUI's test platform, which draws only where `draws` asks for it, and answers how often its
    /// drawing was started again.
    fn restarts(cx: &mut TestAppContext, draws: bool, visibility: WindowVisibility) -> u32 {
        let (_, window): (_, &mut VisualTestContext) = cx.add_window_view(|_, _| Blank);
        window.simulate_visibility_change(visibility);
        window.run_until_parked();
        let count = Rc::new(Cell::new(0));
        let counted = Rc::clone(&count);
        window.update(|window, cx| {
            watch_with(window, cx, move || {
                counted.set(counted.get() + 1);
                true
            });
        });
        if draws {
            window.update(|window, cx| window.simulate_next_frame(cx));
        }
        for _ in 0..3 {
            window.executor().advance_clock(LONGEST);
            window.run_until_parked();
        }
        count.get()
    }

    #[gpui_kit::test]
    fn a_window_in_view_that_draws_nothing_is_started_again_once(cx: &mut TestAppContext) {
        assert_eq!(restarts(cx, false, WindowVisibility::Visible), 1);
    }

    #[gpui_kit::test]
    fn a_window_that_draws_is_left_alone(cx: &mut TestAppContext) {
        assert_eq!(restarts(cx, true, WindowVisibility::Visible), 0);
    }

    #[gpui_kit::test]
    fn a_hidden_window_is_left_alone(cx: &mut TestAppContext) {
        assert_eq!(restarts(cx, false, WindowVisibility::Hidden), 0);
    }
}

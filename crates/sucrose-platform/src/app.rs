//! The rules of an Application wallpaper that need no OS call (TYPE-06, D-28, D-29, D-30): how the theme's `Arguments` reach the
//! exe, which window of the started program is embedded, and how that window is restyled. They live here, apart from the
//! Windows code that starts the exe and moves the window, so they run and are tested on every OS.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{
    PlatformError,
    input::{InputEvent, focus_click_messages, key_message, mouse_lparam, mouse_message},
};

/// Whether this build can start an exe and embed its window: only Windows can (D-002); everywhere else the embedder is
/// reported as not in this build.
pub const EMBED_BUILT: bool = cfg!(windows);

/// How long the renderer waits for the started program to show a window before it gives up (a launcher that never
/// opens its game, an exe that shows nothing).
pub const APP_WINDOW_TIMEOUT: Duration = Duration::from_secs(15);

/// How long the first plain window waits for a window of class `Engine` to show up beside it before the plain one is
/// embedded (the legacy waited 3 s and then looked for the class once; a window that is already of class `Engine` is
/// embedded at once).
pub const ENGINE_GRACE: Duration = Duration::from_secs(1);

/// The window class the legacy Aurora engine looks for first (`Event/Application.cs`).
pub const ENGINE_CLASS: &str = "Engine";

/// The text of the launcher button the legacy clicks when no `Engine` window shows.
pub const PLAY_BUTTON_TEXT: &str = "Play!";

/// The theme's `Arguments` as the one argument the exe receives, wrapped as the legacy `Processor.Parse` wraps it: a
/// quote is put in front unless the text already starts with one and another at the end unless it already ends with one,
/// so the whole text is one argument whatever spaces it has (D-30; the legacy never splits it). A missing or empty text
/// passes no argument at all.
#[must_use]
pub fn argument_tail(arguments: Option<&str>) -> Option<String> {
    let text = arguments.filter(|text| !text.is_empty())?;
    let mut wrapped = String::with_capacity(text.len() + 2);
    if !text.starts_with('"') {
        wrapped.push('"');
    }
    wrapped.push_str(text);
    if !text.ends_with('"') {
        wrapped.push('"');
    }
    Some(wrapped)
}

/// A window the started program (or one of its children) showed, as the choice sees it. The Windows code fills it from
/// the window tree; here it is plain data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCandidate {
    /// The window handle as a number.
    pub hwnd: u64,
    /// The process that owns the window.
    pub pid: u32,
    /// The window class.
    pub class: String,
    /// Whether the window is visible.
    pub visible: bool,
    /// Whether the window has an owner (a dialog or tool window of another window).
    pub owned: bool,
    /// Whether the window is a top-level window (not a child of another window).
    pub top_level: bool,
    /// The handle of a button with the text `Play!` the window holds, when it holds one.
    pub play_button: Option<u64>,
}

/// What to do about the windows seen so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Embed this window.
    Embed(u64),
    /// Click this `Play!` button (a message to the program's own button), then look again.
    ClickPlay(u64),
    /// Nothing to embed yet.
    Wait,
}

/// Which window of the started program to embed (D-29), from `candidates` in the order they were first shown. `tree` is
/// the program's process tree (the process it was started as and every process below it); `since_first` is how long ago the
/// first window that could be embedded was seen (zero before there is one).
///
/// Only a visible, top-level window without an owner that belongs to `tree` counts: a window of any other process is never
/// taken, even one of class `Engine`. Among those, a window of class `Engine` is embedded at once; else a window that holds a
/// `Play!` button is a launcher and the button is clicked; else the first one shown is embedded once `since_first` has reached
/// [`ENGINE_GRACE`], so that an `Engine` window that follows it closely still wins.
#[must_use]
pub fn choose(candidates: &[WindowCandidate], tree: &[u32], since_first: Duration) -> Choice {
    let mut eligible = candidates
        .iter()
        .filter(|window| window.visible && !window.owned && window.top_level && tree.contains(&window.pid));
    if let Some(engine) = eligible
        .clone()
        .find(|window| window.class.eq_ignore_ascii_case(ENGINE_CLASS))
    {
        return Choice::Embed(engine.hwnd);
    }
    if let Some(button) = eligible.clone().find_map(|window| window.play_button) {
        return Choice::ClickPlay(button);
    }
    match eligible.next() {
        Some(first) if since_first >= ENGINE_GRACE => Choice::Embed(first.hwnd),
        _ => Choice::Wait,
    }
}

/// The legacy wheel message (`WM_MOUSEWHEEL`).
pub const WM_MOUSEWHEEL: u32 = 0x020A;

/// `point` (x, y on the virtual screen) as a position inside the surface whose rectangle on the virtual screen is `rect`
/// (left, top, right, bottom): the surface's origin is subtracted. In Per display and Duplicate the surface is the monitor,
/// in Span it is the union of the monitors. A point inside the rectangle is never negative.
#[must_use]
pub fn client_point(point: (i32, i32), rect: [i32; 4]) -> (i32, i32) {
    (point.0.saturating_sub(rect[0]), point.1.saturating_sub(rect[1]))
}

/// The windows an Application wallpaper's input is posted to, in this order: the embedded window, then its first child
/// when it has one (the legacy posted to the first child of the program's window and to the window itself). Never a
/// duplicate, never a null handle, and nothing outside the program's own windows: these two are handed in by the caller,
/// which took them from the embedded window, not from a process.
#[must_use]
pub fn input_targets(embedded: u64, first_child: Option<u64>) -> Vec<u64> {
    if embedded == 0 {
        return Vec::new();
    }
    let mut targets = vec![embedded];
    if let Some(child) = first_child.filter(|child| *child != 0 && *child != embedded) {
        targets.push(child);
    }
    targets
}

/// The legacy messages of one input event for a program embedded in the surface whose rectangle on the virtual screen is
/// `rect`, as `(message, wParam, lParam)` in the order they are posted: a mouse event with the position inside the surface,
/// the wheel with its amount in the high word of wParam and the screen position in lParam, a key with the legacy lParam, the
/// keyboard-only focus click as its two button messages. Nothing about the event is kept or logged.
#[must_use]
pub fn input_messages(event: &InputEvent, rect: [i32; 4]) -> Vec<(u32, usize, isize)> {
    match *event {
        InputEvent::Wheel { delta, x, y } => vec![(WM_MOUSEWHEEL, wheel_wparam(delta), mouse_lparam(x, y))],
        InputEvent::FocusClick => focus_click_messages().to_vec(),
        _ => mouse_message(event, client_origin(rect))
            .or_else(|| key_message(event))
            .into_iter()
            .collect(),
    }
}

/// The wParam of a wheel message: the amount as a signed 16-bit value in the high word, no key flags in the low word.
fn wheel_wparam(delta: i32) -> usize {
    usize::from(delta as i16 as u16) << 16
}

/// The origin of the surface on the virtual screen.
fn client_origin(rect: [i32; 4]) -> (i32, i32) {
    client_point((rect[0], rect[1]), [0, 0, 0, 0])
}

/// How many times a window that keeps moving itself is put back within [`CORRECTION_WINDOW`] before the renderer gives up on
/// it (04-RESEARCH Pitfall 13): a program that fights the embed forever is reported, never fought forever (T-04-169).
pub const MAX_CORRECTIONS: usize = 20;

/// The span of time [`MAX_CORRECTIONS`] is counted over.
pub const CORRECTION_WINDOW: Duration = Duration::from_secs(10);

/// How many times the embedded window was put back lately: it allows [`MAX_CORRECTIONS`] within [`CORRECTION_WINDOW`] and
/// refuses the next one, and it opens again as the oldest corrections leave the window.
#[derive(Debug, Default)]
pub struct CorrectionBudget {
    /// When the window was last put back, oldest first, only those within [`CORRECTION_WINDOW`].
    corrections: VecDeque<Instant>,
}

impl CorrectionBudget {
    /// Whether the window may be put back at `now`; an allowed correction is counted, a refused one is not.
    pub fn allow(&mut self, now: Instant) -> bool {
        while self
            .corrections
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) > CORRECTION_WINDOW)
        {
            self.corrections.pop_front();
        }
        if self.corrections.len() >= MAX_CORRECTIONS {
            return false;
        }
        self.corrections.push_back(now);
        true
    }
}

/// What the watch over an embedded window noticed since it was last asked (it never reports the same thing twice).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchEvent {
    /// Nothing that needs the renderer's attention.
    Quiet,
    /// The window keeps moving itself out of place and the corrections are used up.
    Fighting,
    /// The program and everything it started have ended.
    Exited,
    /// The embedded window was destroyed (the program may make a new main window).
    Destroyed,
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_MINIMIZE: u32 = 0x2000_0000;
const WS_MAXIMIZE: u32 = 0x0100_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_DLGFRAME: u32 = 0x0040_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;

/// The window style an embedded window gets: no caption, border, frame, system menu or popup, and a child of the surface.
/// The legacy mask removed `WS_EX_CLIENTEDGE` from this value too, where it has no meaning; here that flag belongs to
/// [`embedded_ex_style`].
#[must_use]
pub fn embedded_style(style: u32) -> u32 {
    let removed =
        WS_CAPTION | WS_THICKFRAME | WS_MINIMIZE | WS_MAXIMIZE | WS_SYSMENU | WS_DLGFRAME | WS_BORDER | WS_POPUP;
    (style & !removed) | WS_CHILD
}

/// The extended window style an embedded window gets: no client edge, window edge, modal frame or taskbar-button flag.
#[must_use]
pub fn embedded_ex_style(ex_style: u32) -> u32 {
    ex_style & !(WS_EX_CLIENTEDGE | WS_EX_WINDOWEDGE | WS_EX_DLGMODALFRAME | WS_EX_APPWINDOW)
}

/// A window of the started program, chosen to be embedded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppWindow {
    /// The window handle as a number.
    pub hwnd: u64,
    /// The process that owns the window.
    pub pid: u32,
    /// The window class.
    pub class: String,
}

/// Why no window of the started program could be embedded.
#[derive(Debug, thiserror::Error)]
pub enum AppWindowError {
    /// No window that could be embedded showed up within the time given.
    #[error("the program showed no window in time")]
    Timeout,
    /// The program and everything it started ended before a window showed up.
    #[error("the program ended before it showed a window")]
    Exited,
    /// An OS call failed, or the message loop was asked to quit while waiting.
    #[error(transparent)]
    Platform(#[from] PlatformError),
}

#[cfg(test)]
mod tests {
    use super::*;

    const TREE: [u32; 2] = [10, 11];

    fn window(hwnd: u64, pid: u32, class: &str) -> WindowCandidate {
        WindowCandidate {
            hwnd,
            pid,
            class: class.to_owned(),
            visible: true,
            owned: false,
            top_level: true,
            play_button: None,
        }
    }

    #[test]
    fn arguments_become_one_quoted_argument_and_nothing_stays_nothing() {
        assert_eq!(argument_tail(Some("a b")).as_deref(), Some("\"a b\""));
        assert_eq!(
            argument_tail(Some("engine-class sound")).as_deref(),
            Some("\"engine-class sound\"")
        );
        assert_eq!(argument_tail(Some("")), None);
        assert_eq!(argument_tail(None), None);
    }

    #[test]
    fn an_argument_that_is_already_quoted_is_not_quoted_again_as_the_legacy_does() {
        assert_eq!(argument_tail(Some("\"a b\"")).as_deref(), Some("\"a b\""));
        assert_eq!(argument_tail(Some("\"a")).as_deref(), Some("\"a\""));
        assert_eq!(argument_tail(Some("b\"")).as_deref(), Some("\"b\""));
    }

    #[test]
    fn an_engine_window_is_embedded_at_once_even_beside_an_earlier_plain_one() {
        let candidates = [window(1, 10, "Plain"), window(2, 11, "Engine")];

        assert_eq!(choose(&candidates, &TREE, Duration::ZERO), Choice::Embed(2));
        assert_eq!(
            choose(&[window(3, 10, "engine")], &TREE, Duration::ZERO),
            Choice::Embed(3)
        );
    }

    #[test]
    fn a_launcher_with_a_play_button_is_clicked_when_no_engine_window_shows() {
        let launcher = WindowCandidate {
            play_button: Some(99),
            ..window(1, 10, "Dialog")
        };

        assert_eq!(
            choose(std::slice::from_ref(&launcher), &TREE, Duration::ZERO),
            Choice::ClickPlay(99)
        );
        assert_eq!(
            choose(&[launcher, window(2, 10, "Engine")], &TREE, Duration::ZERO),
            Choice::Embed(2),
            "an Engine window wins over the launcher"
        );
    }

    #[test]
    fn the_first_plain_window_waits_for_the_grace_and_is_then_embedded() {
        let candidates = [window(1, 10, "Plain"), window(2, 10, "Other")];

        assert_eq!(choose(&candidates, &TREE, Duration::ZERO), Choice::Wait);
        assert_eq!(
            choose(&candidates, &TREE, ENGINE_GRACE - Duration::from_millis(1)),
            Choice::Wait
        );
        assert_eq!(
            choose(&candidates, &TREE, ENGINE_GRACE),
            Choice::Embed(1),
            "first shown wins"
        );
    }

    #[test]
    fn invisible_owned_child_and_foreign_windows_are_ignored_even_with_class_engine() {
        let hidden = WindowCandidate {
            visible: false,
            ..window(1, 10, "Engine")
        };
        let owned = WindowCandidate {
            owned: true,
            ..window(2, 10, "Engine")
        };
        let child = WindowCandidate {
            top_level: false,
            ..window(3, 10, "Engine")
        };
        let foreign = window(4, 99, "Engine");

        assert_eq!(
            choose(&[hidden, owned, child, foreign], &TREE, Duration::from_secs(60)),
            Choice::Wait
        );
        assert_eq!(choose(&[], &TREE, Duration::from_secs(60)), Choice::Wait);
        let kept = [window(4, 99, "Engine"), window(5, 11, "Plain")];
        assert_eq!(choose(&kept, &TREE, ENGINE_GRACE), Choice::Embed(5));
    }

    #[test]
    fn the_embedded_style_loses_every_legacy_flag_and_gains_child() {
        let everything = WS_POPUP | WS_MINIMIZE | WS_MAXIMIZE | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | 0x1000_0000;

        let style = embedded_style(everything);

        for flag in [
            WS_CAPTION,
            WS_THICKFRAME,
            WS_MINIMIZE,
            WS_MAXIMIZE,
            WS_SYSMENU,
            WS_DLGFRAME,
            WS_BORDER,
            WS_POPUP,
        ] {
            assert_eq!(style & flag, 0, "{flag:#x} must go");
        }
        assert_eq!(style & WS_CHILD, WS_CHILD);
        assert_eq!(style & 0x1000_0000, 0x1000_0000, "WS_VISIBLE stays");
    }

    #[test]
    fn the_client_edge_flag_belongs_to_the_extended_style_and_the_normal_style_keeps_that_bit() {
        assert_eq!(embedded_ex_style(WS_EX_CLIENTEDGE), 0);
        assert_eq!(embedded_style(WS_EX_CLIENTEDGE) & WS_EX_CLIENTEDGE, WS_EX_CLIENTEDGE);
        let kept = 0x0000_0008;
        let extended = WS_EX_CLIENTEDGE | WS_EX_WINDOWEDGE | WS_EX_DLGMODALFRAME | WS_EX_APPWINDOW | kept;
        assert_eq!(embedded_ex_style(extended), kept);
    }

    #[test]
    fn the_budget_allows_the_cap_within_the_window_and_refuses_the_next_correction() {
        let start = Instant::now();
        let mut budget = CorrectionBudget::default();

        for turn in 0..MAX_CORRECTIONS {
            let at = start + Duration::from_millis(100 * turn as u64);
            assert!(budget.allow(at), "correction {turn} is within the cap");
        }

        assert!(
            !budget.allow(start + Duration::from_secs(3)),
            "the next one within the window is refused"
        );
        assert!(
            !budget.allow(start + Duration::from_secs(4)),
            "and so is every one after it while the window holds them"
        );
    }

    #[test]
    fn corrections_spread_over_more_than_the_window_never_run_out() {
        let start = Instant::now();
        let mut budget = CorrectionBudget::default();

        for turn in 0..200_u64 {
            let at = start + Duration::from_millis(600 * turn);
            assert!(budget.allow(at), "one every 0.6 s stays below the cap (turn {turn})");
        }
    }

    #[test]
    fn a_refused_correction_is_not_counted_and_the_budget_opens_when_the_oldest_leave_the_window() {
        let start = Instant::now();
        let mut budget = CorrectionBudget::default();
        for turn in 0..MAX_CORRECTIONS {
            assert!(budget.allow(start + Duration::from_millis(turn as u64)));
        }
        for refused in 0..50_u64 {
            assert!(!budget.allow(start + Duration::from_millis(100 + refused)));
        }

        assert!(
            budget.allow(start + CORRECTION_WINDOW + Duration::from_millis(MAX_CORRECTIONS as u64)),
            "the window has passed, the refusals did not extend it"
        );
    }

    #[test]
    fn a_position_is_the_virtual_screen_position_minus_the_surface_origin() {
        assert_eq!(
            client_point((2000, 50), [1920, 0, 3840, 1080]),
            (80, 50),
            "a second monitor"
        );
        assert_eq!(
            client_point((1920, 0), [1920, 0, 3840, 1080]),
            (0, 0),
            "the corner is the origin"
        );
        assert_eq!(
            client_point((-1900, 10), [-1920, 0, 1920, 1080]),
            (20, 10),
            "a union that starts left of 0"
        );
        assert_eq!(
            client_point((5, 7), [0, 0, 1920, 1080]),
            (5, 7),
            "the primary monitor is the identity"
        );
        for (x, y) in [(1920, 0), (1921, 1), (3839, 1079)] {
            let (cx, cy) = client_point((x, y), [1920, 0, 3840, 1080]);
            assert!(cx >= 0 && cy >= 0, "inside the rectangle is never negative: {cx} {cy}");
        }
    }

    #[test]
    fn the_targets_are_the_embedded_window_then_its_first_child_without_duplicates_or_null_handles() {
        assert_eq!(input_targets(10, Some(11)), [10, 11]);
        assert_eq!(input_targets(10, None), [10]);
        assert_eq!(
            input_targets(10, Some(10)),
            [10],
            "a child that is the window itself is posted to once"
        );
        assert_eq!(input_targets(10, Some(0)), [10], "no child is a null handle");
        assert!(
            input_targets(0, Some(11)).is_empty(),
            "no embedded window, no target at all"
        );
        assert!(input_targets(0, None).is_empty());
    }

    #[test]
    fn mouse_events_are_the_legacy_messages_at_the_position_inside_the_surface() {
        use crate::input::MouseButton;
        let rect = [1920, 100, 3840, 1180];
        let at = mouse_lparam(80, 50);

        assert_eq!(
            input_messages(&InputEvent::MouseMove { x: 2000, y: 150 }, rect),
            [(0x0200, 0x20, at)]
        );
        for (button, down, message, wparam) in [
            (MouseButton::Left, true, 0x0201, 0x1),
            (MouseButton::Left, false, 0x0202, 0x1),
            (MouseButton::Right, true, 0x0204, 0x2),
            (MouseButton::Right, false, 0x0205, 0x2),
            (MouseButton::Middle, true, 0x0207, 0x10),
            (MouseButton::Middle, false, 0x0208, 0x10),
        ] {
            assert_eq!(
                input_messages(
                    &InputEvent::Button {
                        button,
                        down,
                        x: 2000,
                        y: 150
                    },
                    rect
                ),
                [(message, wparam, at)]
            );
        }
    }

    #[test]
    fn the_wheel_carries_its_amount_in_the_high_word_and_the_screen_position() {
        let rect = [1920, 0, 3840, 1080];
        let screen = mouse_lparam(2000, 50);

        assert_eq!(
            input_messages(
                &InputEvent::Wheel {
                    delta: 120,
                    x: 2000,
                    y: 50
                },
                rect
            ),
            [(WM_MOUSEWHEEL, 0x0078_0000, screen)]
        );
        assert_eq!(
            input_messages(
                &InputEvent::Wheel {
                    delta: -120,
                    x: 2000,
                    y: 50
                },
                rect
            ),
            [(WM_MOUSEWHEEL, 0xFF88_0000, screen)],
            "a turn toward the user is a negative 16-bit amount"
        );
    }

    #[test]
    fn keys_are_the_legacy_messages_dead_keys_never_become_events_and_the_focus_click_is_two_buttons() {
        let down = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: true,
            extended: false,
        };
        let up = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: false,
            extended: false,
        };

        assert_eq!(
            input_messages(&down, [0, 0, 100, 100]),
            [(0x0100, 0x41, 1 | (0x1E << 16) | (1 << 24))]
        );
        assert_eq!(
            input_messages(&up, [0, 0, 100, 100]),
            [(
                0x0101,
                0x41,
                ((1_u32 | (0x1E << 16) | (1 << 24) | (3 << 30)) as usize) as isize
            )]
        );
        let click = input_messages(&InputEvent::FocusClick, [0, 0, 100, 100]);
        assert_eq!(click.iter().map(|m| m.0).collect::<Vec<_>>(), [0x0201, 0x0202]);
        assert!(
            crate::input::key_event(0x41, 0x1E, 0, 0x8000_0041).is_none(),
            "a dead key is skipped before it gets here"
        );
    }

    #[test]
    fn the_embedder_is_built_exactly_where_windows_is() {
        assert_eq!(EMBED_BUILT, cfg!(windows));
    }
}

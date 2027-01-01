//! Which window of the frontmost application is "the window in front" on macOS, free of OS calls so that every build
//! host tests it. The OS side (`os_macos/foreground.rs`) reads the frontmost application, the window server's list of
//! windows on screen and the displays; the choice is made here, for the fullscreen and focus rules. So is the choice
//! between the Finder's own answer about its focus, where Accessibility allows asking (D-13), and the guess from the
//! window list, and how often the Finder is asked at all.

use std::time::{Duration, Instant};

use crate::{
    ForegroundWindow, RectPx,
    geometry::mac::{DisplayGeom, PointRect, pixel_rect, virtual_factor},
    icons_mac::{self, PreferenceValue},
};

/// Whether macOS moves the windows aside at a click on the wallpaper, as the value of its preference
/// `EnableStandardClickToShowDesktop` says ("Always"; false is "Only in Stage Manager"). An absent value is macOS's own
/// default, Always, and one that says neither yes nor no is read as absent.
pub(crate) fn reveals(value: Option<PreferenceValue>) -> bool {
    // The same words for yes and no as for Finder's preference.
    icons_mac::visible(icons_mac::setting_of(value))
}

/// One window on screen, as far as the choice needs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Listed {
    /// The process that owns the window.
    pub(crate) owner_pid: u32,
    /// The window level: 0 is an application's ordinary window.
    pub(crate) layer: i32,
    /// The window in CoreGraphics points.
    pub(crate) bounds: PointRect,
    /// How opaque the window is, 0 to 1.
    pub(crate) alpha: f64,
}

/// The application in front.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Front {
    pub(crate) pid: u32,
    /// `None` for a program that is not in a bundle.
    pub(crate) bundle_id: Option<String>,
}

/// The window level of the menu bar. The bar is not listed while a window is in native fullscreen on its display
/// (`b_menu_bar_window` and `b_fullscreen_native`, run 51208480858).
const MENU_BAR_LAYER: i32 = 24;

/// The most a native fullscreen window may start below the top of its display: a notched display keeps it below the
/// camera, about the height of the menu bar there. No hosted runner has a notch.
const TOP_INSET_MAX: f64 = 44.0;

/// How far apart two edges may be, in points, to count as the same edge.
const TOLERANCE: f64 = 1.0;

/// The application whose windowless presence in front means the desktop is in front.
const FINDER: &str = "com.apple.finder";

/// How long all calls of one look at the Finder may take together. The service asks on its main thread.
const LOOK_LIMIT: Duration = Duration::from_millis(250);

/// The least time a call is started with; macOS reads a limit of 0 as its own, of several seconds.
const CALL_LEAST: Duration = Duration::from_millis(20);

/// How long the Finder's answer is given again before it is asked anew.
const ANSWER_KEPT: Duration = Duration::from_secs(1);

/// How long the Finder is not asked after a look without an answer.
const REST: Duration = Duration::from_secs(10);

/// What the Finder answered about its focused window, asked through Accessibility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FinderAnswer {
    /// The role and subrole of what has the focus, and nothing else of it.
    Focused { role: String, subrole: Option<String> },
    /// An error of Accessibility, by its number.
    Error(i32),
    /// A call was not answered in time.
    TooLate,
}

/// What of the Finder has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FinderFocus {
    /// Its desktop.
    Desktop,
    /// One of its windows.
    Window,
}

/// What an answer of the Finder says, `None` where it says nothing and the guess decides. The roles are those the four
/// runner images answered (06-PROBE.md, `d_focus_desktop` and `d_focus_window`): the desktop with the focus is a scroll
/// area, a window is a window.
pub(crate) fn finder_focus(answer: &FinderAnswer) -> Option<FinderFocus> {
    match answer {
        FinderAnswer::Focused { role, .. } => match role.as_str() {
            "AXScrollArea" => Some(FinderFocus::Desktop),
            "AXWindow" => Some(FinderFocus::Window),
            _ => None,
        },
        FinderAnswer::Error(_) | FinderAnswer::TooLate => None,
    }
}

/// The time the next call of a look may take, `elapsed` after its first one began; `None` when too little is left for
/// one.
pub(crate) fn time_left(elapsed: Duration) -> Option<Duration> {
    LOOK_LIMIT.checked_sub(elapsed).filter(|left| *left >= CALL_LEAST)
}

/// The Finder's process when it may be asked about its focus: it is in front and none of its windows covers a display.
pub(crate) fn finder_to_ask(front: Option<&Front>, windows: &[Listed], displays: &[DisplayGeom]) -> Option<u32> {
    let front = front.filter(|front| front.bundle_id.as_deref() == Some(FINDER))?;
    covering_window(front.pid, windows, displays)
        .is_none()
        .then_some(front.pid)
}

/// How often the Finder is asked: one of these serves all readers of a process. The last answer is given again for a
/// second after it came, and a look that got none is followed by ten seconds without a question.
#[derive(Debug)]
pub(crate) struct FinderWatch {
    /// When the last answer came and what it said.
    answer: Option<(Instant, Option<FinderFocus>)>,
    /// Until when nobody asks.
    rest_until: Option<Instant>,
}

impl FinderWatch {
    pub(crate) const fn new() -> Self {
        Self {
            answer: None,
            rest_until: None,
        }
    }

    /// What the Finder says of its focus: the answer of the last second, else what `ask` brings, else `None`. `now` is
    /// read before and after `ask`.
    pub(crate) fn look(
        &mut self,
        now: impl Fn() -> Instant,
        ask: impl FnOnce() -> FinderAnswer,
    ) -> Option<FinderFocus> {
        let at = now();
        if self.rest_until.is_some_and(|until| at < until) {
            return None;
        }
        if let Some((came, focus)) = self.answer
            && at.saturating_duration_since(came) < ANSWER_KEPT
        {
            return focus;
        }
        let answer = ask();
        let came = now();
        let focus = finder_focus(&answer);
        self.answer = Some((came, focus));
        self.rest_until = (answer == FinderAnswer::TooLate).then(|| came + REST);
        focus
    }

    /// The Finder is not in front: its answer is forgotten. A rest goes on.
    pub(crate) fn elsewhere(&mut self) {
        self.answer = None;
    }
}

/// The window in front, one of the frontmost application's own windows that can be seen: the front-most of those that
/// cover a display, at the ordinary level (0) or above it, else the front-most one of level 0. A fullscreen game draws
/// above the menu bar at a level of its own (GLFW one above the menu bar, SDL and winit in exclusive mode at the
/// shielding level); a smaller window up there, a panel or a menu, is not the answer. The rectangle of a covering window
/// holds every display it covers whole. `windows` is the list on screen, front to back.
///
/// `None` when no application is in front, and when the desktop is: the Finder in front without a covering window, where
/// `finder` says that its desktop has the focus, also with its windows open, or, where `finder` says nothing, without a
/// window of level 0. Another application without one gives an invisible window with an empty rectangle, which is not
/// the desktop, and so does the Finder where `finder` says that a window has the focus and none is listed.
pub(crate) fn foreground_of(
    front: Option<&Front>,
    windows: &[Listed],
    displays: &[DisplayGeom],
    finder: Option<FinderFocus>,
) -> Option<ForegroundWindow> {
    let front = front?;
    let answer = |rect: RectPx, visible: bool| ForegroundWindow {
        rect,
        class_name: front.bundle_id.clone().unwrap_or_default(),
        process_id: front.pid,
        visible,
        minimized: false,
        cloaked: false,
    };
    let covered = covering_window(front.pid, windows, displays);
    let is_finder = front.bundle_id.as_deref() == Some(FINDER);
    // The Finder's own answer decides only where no window of it covers a display.
    let said = finder.filter(|_| is_finder && covered.is_none());
    if said == Some(FinderFocus::Desktop) {
        return None;
    }
    let ordinary = || {
        seen_windows(front.pid, windows)
            .find(|window| window.layer == 0)
            .map(|window| window.bounds)
    };
    let Some(chosen) = covered.or_else(ordinary) else {
        if is_finder && said.is_none() {
            return None;
        }
        return Some(answer(RectPx::default(), false));
    };
    Some(answer(pixel_rect(chosen, virtual_factor(displays)), true))
}

/// The windows of the process `pid` that can be seen, front to back. An application in native fullscreen also has a
/// window of alpha 0 above its display, in front of the one that is seen (run 51208480858), so what cannot be seen is
/// left out before anything is chosen.
fn seen_windows(pid: u32, windows: &[Listed]) -> impl Iterator<Item = &Listed> {
    windows
        .iter()
        .filter(move |window| window.owner_pid == pid && window.alpha > 0.0)
}

/// The front-most window of `pid` that covers a display, widened to the whole of every display it covers.
fn covering_window(pid: u32, windows: &[Listed], displays: &[DisplayGeom]) -> Option<PointRect> {
    // Below level 0 lies the desktop with its own windows, which cover every display without being in front.
    seen_windows(pid, windows)
        .filter(|window| window.layer >= 0)
        .find_map(|window| covering(window.bounds, windows, displays))
}

/// `window` widened to the whole of every display it covers; `None` when it covers none.
fn covering(window: PointRect, windows: &[Listed], displays: &[DisplayGeom]) -> Option<PointRect> {
    displays
        .iter()
        .map(|display| display.bounds)
        .filter(|display| covers(window, *display) || fills_below_the_notch(window, *display, windows))
        .fold(None, |whole, display| Some(union(whole.unwrap_or(window), display)))
}

/// Whether `window` holds all of `display`.
fn covers(window: PointRect, display: PointRect) -> bool {
    window.x <= display.x + TOLERANCE
        && window.y <= display.y + TOLERANCE
        && window.x + window.w >= display.x + display.w - TOLERANCE
        && window.y + window.h >= display.y + display.h - TOLERANCE
}

/// Whether `window` is a native fullscreen window that macOS draws below the notch: as wide as the display, down to its
/// bottom edge, a small gap at the top, and no menu bar on that display (a zoomed window lies under the menu bar).
fn fills_below_the_notch(window: PointRect, display: PointRect, windows: &[Listed]) -> bool {
    let same = |one: f64, other: f64| (one - other).abs() <= TOLERANCE;
    same(window.x, display.x)
        && same(window.w, display.w)
        && same(window.y + window.h, display.y + display.h)
        && (0.0..=TOP_INSET_MAX).contains(&(window.y - display.y))
        && !windows
            .iter()
            .any(|listed| listed.layer == MENU_BAR_LAYER && centre_within(listed.bounds, display))
}

fn centre_within(window: PointRect, display: PointRect) -> bool {
    let (x, y) = (window.x + window.w / 2.0, window.y + window.h / 2.0);
    (display.x..display.x + display.w).contains(&x) && (display.y..display.y + display.h).contains(&y)
}

/// The smallest rectangle that holds both.
fn union(one: PointRect, other: PointRect) -> PointRect {
    let (x, y) = (one.x.min(other.x), one.y.min(other.y));
    PointRect {
        x,
        y,
        w: (one.x + one.w).max(other.x + other.w) - x,
        h: (one.y + one.h).max(other.y + other.h) - y,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::geometry::mac::monitors_from;

    const APP: u32 = 700;
    const OTHER: u32 = 701;
    /// The window server, which owns the menu bar.
    const SERVER: u32 = 88;

    const fn points(x: f64, y: f64, w: f64, h: f64) -> PointRect {
        PointRect { x, y, w, h }
    }

    const fn pixels(left: i32, top: i32, right: i32, bottom: i32) -> RectPx {
        RectPx {
            left,
            top,
            right,
            bottom,
        }
    }

    fn display(id: u32, bounds: PointRect, scale: f64) -> DisplayGeom {
        DisplayGeom {
            id,
            uuid: None,
            name: None,
            bounds,
            work: None,
            scale,
            main: id == 1,
        }
    }

    fn window(owner_pid: u32, layer: i32, bounds: PointRect) -> Listed {
        Listed {
            owner_pid,
            layer,
            bounds,
            alpha: 1.0,
        }
    }

    fn menu_bar(width: f64, height: f64) -> Listed {
        window(SERVER, MENU_BAR_LAYER, points(0.0, 0.0, width, height))
    }

    fn front(bundle_id: &str) -> Front {
        Front {
            pid: APP,
            bundle_id: Some(bundle_id.to_owned()),
        }
    }

    fn seen(windows: &[Listed], displays: &[DisplayGeom]) -> ForegroundWindow {
        foreground_of(Some(&front("dev.test.app")), windows, displays, None).expect("an application is in front")
    }

    /// The display of the runners of run 51208480858.
    fn runner() -> [DisplayGeom; 1] {
        [display(1, points(0.0, 0.0, 1024.0, 768.0), 1.0)]
    }

    #[test]
    fn a_borderless_window_over_a_display_covers_it() {
        let displays = runner();
        let whole = points(0.0, 0.0, 1024.0, 768.0);
        // The menu bar stays listed above a borderless window (the Dock's layer 20 and the control items' 25 too).
        let windows = [
            window(SERVER, 25, points(858.0, 0.0, 166.0, 30.0)),
            menu_bar(1024.0, 30.0),
            window(SERVER, 20, whole),
            window(APP, 0, whole),
        ];
        assert_eq!(
            seen(&windows, &displays),
            ForegroundWindow {
                rect: pixels(0, 0, 1024, 768),
                class_name: "dev.test.app".to_owned(),
                process_id: APP,
                visible: true,
                minimized: false,
                cloaked: false,
            }
        );
        // Within a point of the edges counts, and the rectangle holds the whole display then.
        let short = [window(APP, 0, points(0.5, 0.5, 1023.0, 767.0))];
        assert_eq!(seen(&short, &displays).rect, pixels(0, 0, 1024, 768));
        let too_short = [window(APP, 0, points(0.0, 0.0, 1024.0, 766.0))];
        assert_eq!(seen(&too_short, &displays).rect, pixels(0, 0, 1024, 766));
    }

    #[test]
    fn a_native_fullscreen_window_below_the_notch_counts_as_the_whole_display() {
        // A notched display, as no runner has one: the window starts below the camera and no menu bar is listed.
        let notched = [display(1, points(0.0, 0.0, 1512.0, 982.0), 2.0)];
        let below = [window(APP, 0, points(0.0, 38.0, 1512.0, 944.0))];
        assert_eq!(seen(&below, &notched).rect, pixels(0, 0, 3024, 1964));
        let at_the_limit = [window(APP, 0, points(0.0, 44.0, 1512.0, 938.0))];
        assert_eq!(seen(&at_the_limit, &notched).rect, pixels(0, 0, 3024, 1964));
        let too_low = [window(APP, 0, points(0.0, 45.0, 1512.0, 937.0))];
        assert_eq!(seen(&too_low, &notched).rect, pixels(0, 90, 3024, 1964));
        let narrower = [window(APP, 0, points(0.0, 38.0, 1500.0, 944.0))];
        assert_eq!(seen(&narrower, &notched).rect, pixels(0, 76, 3000, 1964));

        // Native fullscreen as run 51208480858 listed it on macOS 26 and on macOS 15: the first window, front to back,
        // cannot be seen and lies above the display.
        for above in [32.0, 44.0] {
            let pair = [
                Listed {
                    alpha: 0.0,
                    ..window(APP, 0, points(0.0, -above, 1024.0, above))
                },
                window(APP, 0, points(0.0, 0.0, 1024.0, 768.0)),
            ];
            assert_eq!(seen(&pair, &runner()).rect, pixels(0, 0, 1024, 768));
        }
    }

    #[test]
    fn a_zoomed_window_under_the_menu_bar_does_not_cover_the_display() {
        let displays = runner();
        // As run 51208480858 listed a zoomed window on macOS 26: below the menu bar, above the Dock.
        let above_the_dock = [menu_bar(1024.0, 30.0), window(APP, 0, points(0.0, 31.0, 1024.0, 677.0))];
        assert_eq!(seen(&above_the_dock, &displays).rect, pixels(0, 31, 1024, 708));
        // With the Dock hidden it reaches the bottom edge, and only the menu bar tells it from a fullscreen window.
        let to_the_bottom = [menu_bar(1024.0, 30.0), window(APP, 0, points(0.0, 31.0, 1024.0, 737.0))];
        assert_eq!(seen(&to_the_bottom, &displays).rect, pixels(0, 31, 1024, 768));
        // The menu bar of another display says nothing about this one.
        let two = [
            display(1, points(0.0, 0.0, 1024.0, 768.0), 1.0),
            display(2, points(1024.0, 0.0, 1024.0, 768.0), 1.0),
        ];
        let on_the_second = [
            menu_bar(1024.0, 30.0),
            window(APP, 0, points(1024.0, 31.0, 1024.0, 737.0)),
        ];
        assert_eq!(seen(&on_the_second, &two).rect, pixels(1024, 0, 2048, 768));
    }

    #[test]
    fn a_covering_window_behind_a_small_panel_of_the_same_app_is_found() {
        let displays = runner();
        let panel = window(APP, 0, points(100.0, 100.0, 300.0, 200.0));
        let windows = [
            // Another application's window is not looked at, wherever it lies in the list.
            window(OTHER, 0, points(0.0, 0.0, 1024.0, 768.0)),
            panel,
            window(APP, 0, points(0.0, 0.0, 1024.0, 768.0)),
        ];
        assert_eq!(seen(&windows, &displays).rect, pixels(0, 0, 1024, 768));
        // Without a covering one the front-most window is the answer.
        let small = [panel, window(APP, 0, points(0.0, 0.0, 800.0, 600.0))];
        assert_eq!(seen(&small, &displays).rect, pixels(100, 100, 400, 300));
    }

    /// The level one above the menu bar, where GLFW puts a fullscreen window.
    const ABOVE_THE_MENU_BAR: i32 = MENU_BAR_LAYER + 1;
    /// `CGShieldingWindowLevel`, where SDL and winit put an exclusive fullscreen window.
    const SHIELDING: i32 = 2_147_483_628;

    #[test]
    fn a_covering_window_above_the_ordinary_level_counts() {
        let displays = runner();
        let whole = points(0.0, 0.0, 1024.0, 768.0);
        for layer in [ABOVE_THE_MENU_BAR, SHIELDING] {
            let game = [window(APP, layer, whole), menu_bar(1024.0, 30.0)];
            let front = seen(&game, &displays);
            assert_eq!((front.rect, front.visible), (pixels(0, 0, 1024, 768), true), "{layer}");
            // Also behind the application's own ordinary window, as a launcher behind its game would be listed.
            let behind = [
                window(APP, 0, points(100.0, 100.0, 300.0, 200.0)),
                window(APP, layer, whole),
            ];
            assert_eq!(seen(&behind, &displays).rect, pixels(0, 0, 1024, 768), "{layer}");
        }
        // Another application's window up there says nothing about the one in front.
        let other = [
            window(OTHER, SHIELDING, whole),
            window(APP, 0, points(100.0, 100.0, 300.0, 200.0)),
        ];
        assert_eq!(seen(&other, &displays).rect, pixels(100, 100, 400, 300));
    }

    #[test]
    fn a_small_window_above_the_ordinary_level_is_not_the_answer() {
        let displays = runner();
        let panel = window(APP, ABOVE_THE_MENU_BAR, points(10.0, 40.0, 200.0, 100.0));
        let ordinary = window(APP, 0, points(100.0, 100.0, 300.0, 200.0));
        assert_eq!(seen(&[panel, ordinary], &displays).rect, pixels(100, 100, 400, 300));
        // Alone it is no window in front: the application has none.
        let alone = seen(&[panel], &displays);
        assert_eq!((alone.rect, alone.visible), (RectPx::default(), false));
        assert_eq!(foreground_of(Some(&front(FINDER)), &[panel], &displays, None), None);
    }

    #[test]
    fn finder_without_a_window_is_the_desktop() {
        let displays = runner();
        let finder = front(FINDER);
        let whole = points(0.0, 0.0, 1024.0, 768.0);
        let windows = [
            menu_bar(1024.0, 30.0),
            window(OTHER, 0, whole),
            window(APP, -2_147_483_603, whole),
            Listed {
                alpha: 0.0,
                ..window(APP, 0, whole)
            },
        ];
        assert_eq!(foreground_of(Some(&finder), &windows, &displays, None), None);
        assert_eq!(foreground_of(None, &windows, &displays, None), None);
        let folder = [window(APP, 0, points(100.0, 100.0, 300.0, 200.0))];
        let open = foreground_of(Some(&finder), &folder, &displays, None).expect("a Finder window is in front");
        assert_eq!((open.class_name.as_str(), open.visible), (FINDER, true));
    }

    #[test]
    fn an_application_without_a_window_is_not_the_desktop() {
        let windows = [window(OTHER, 0, points(0.0, 0.0, 1024.0, 768.0))];
        assert_eq!(
            seen(&windows, &runner()),
            ForegroundWindow {
                rect: RectPx::default(),
                class_name: "dev.test.app".to_owned(),
                process_id: APP,
                visible: false,
                minimized: false,
                cloaked: false,
            }
        );
        let unbundled = Front {
            pid: APP,
            bundle_id: None,
        };
        let answer = foreground_of(Some(&unbundled), &windows, &runner(), None).expect("an application is in front");
        assert_eq!(answer.class_name, "");
    }

    /// A Finder window that is open on the display of the runners.
    fn folder() -> [Listed; 1] {
        [window(APP, 0, points(100.0, 100.0, 300.0, 200.0))]
    }

    /// The rectangle, visibility and class of what is in front.
    fn shown(window: Option<ForegroundWindow>) -> Option<(RectPx, bool, String)> {
        window.map(|window| (window.rect, window.visible, window.class_name))
    }

    #[test]
    fn finder_says_itself_whether_the_desktop_has_the_focus() {
        let displays = runner();
        let finder = front(FINDER);
        let its_window = Some((pixels(100, 100, 400, 300), true, FINDER.to_owned()));
        // With a window open: the desktop with the focus is the desktop, a window with it is that window.
        let said = |focus| shown(foreground_of(Some(&finder), &folder(), &displays, Some(focus)));
        assert_eq!(said(FinderFocus::Desktop), None);
        assert_eq!(said(FinderFocus::Window), its_window);
        // A window that has the focus and is not listed is still not the desktop.
        assert_eq!(
            shown(foreground_of(Some(&finder), &[], &displays, Some(FinderFocus::Window))),
            Some((RectPx::default(), false, FINDER.to_owned()))
        );
        assert_eq!(
            foreground_of(Some(&finder), &[], &displays, Some(FinderFocus::Desktop)),
            None
        );
        assert_eq!(finder_to_ask(Some(&finder), &folder(), &displays), Some(APP));
        assert_eq!(finder_to_ask(Some(&finder), &[], &displays), Some(APP));

        // A Finder window that covers a display is the window in front whatever the Finder would say, and is not asked
        // about; nor is another application, or none at all.
        let covering = [window(APP, 0, points(0.0, 0.0, 1024.0, 768.0))];
        assert_eq!(finder_to_ask(Some(&finder), &covering, &displays), None);
        assert_eq!(
            shown(foreground_of(
                Some(&finder),
                &covering,
                &displays,
                Some(FinderFocus::Desktop)
            )),
            Some((pixels(0, 0, 1024, 768), true, FINDER.to_owned()))
        );
        let other = front("dev.test.app");
        assert_eq!(finder_to_ask(Some(&other), &folder(), &displays), None);
        assert_eq!(finder_to_ask(None, &folder(), &displays), None);
        assert_eq!(
            shown(foreground_of(
                Some(&other),
                &folder(),
                &displays,
                Some(FinderFocus::Desktop)
            )),
            Some((pixels(100, 100, 400, 300), true, "dev.test.app".to_owned()))
        );
    }

    #[test]
    fn without_finders_answer_the_close_guess_stays() {
        let displays = runner();
        let finder = front(FINDER);
        let guess = |windows: &[Listed]| shown(foreground_of(Some(&finder), windows, &displays, None));
        assert_eq!(guess(&[]), None, "Finder without a window is the desktop");
        assert_eq!(
            guess(&folder()),
            Some((pixels(100, 100, 400, 300), true, FINDER.to_owned())),
            "with one it is a window, also where the desktop has the focus"
        );
        let below = [window(APP, -2_147_483_603, points(0.0, 0.0, 1024.0, 768.0))];
        assert_eq!(guess(&below), None, "the desktop's own windows do not count");
    }

    #[test]
    fn the_finders_answers_are_read_as_the_probe_saw_them() {
        let focused = |role: &str, subrole: Option<&str>| FinderAnswer::Focused {
            role: role.to_owned(),
            subrole: subrole.map(str::to_owned),
        };
        // d_focus_desktop and d_focus_window of 06-PROBE.md, the same on the four images.
        assert_eq!(finder_focus(&focused("AXScrollArea", None)), Some(FinderFocus::Desktop));
        assert_eq!(
            finder_focus(&focused("AXWindow", Some("AXStandardWindow"))),
            Some(FinderFocus::Window)
        );
        // A window of another kind is a window too.
        assert_eq!(
            finder_focus(&focused("AXWindow", Some("AXDialog"))),
            Some(FinderFocus::Window)
        );
        // What was not seen says nothing, so the guess stays.
        for unknown in [
            focused("AXGroup", None),
            focused("AXSheet", None),
            // A refusal (kAXErrorAPIDisabled), a missing attribute (kAXErrorNoValue) and a call that was not answered.
            FinderAnswer::Error(-25_211),
            FinderAnswer::Error(-25_212),
            FinderAnswer::TooLate,
        ] {
            assert_eq!(finder_focus(&unknown), None, "{unknown:?}");
        }
    }

    #[test]
    fn the_calls_of_one_look_share_a_quarter_second() {
        let left = |ms| time_left(Duration::from_millis(ms));
        assert_eq!(left(0), Some(Duration::from_millis(250)));
        assert_eq!(left(100), Some(Duration::from_millis(150)));
        assert_eq!(left(230), Some(Duration::from_millis(20)));
        assert_eq!(left(231), None);
        assert_eq!(left(250), None);
        assert_eq!(left(9_000), None);
        // Never 0, which macOS reads as its own limit of several seconds.
        for ms in 0..400 {
            assert!(left(ms).is_none_or(|left| left >= Duration::from_millis(20)), "{ms}");
        }
    }

    /// A clock that the test and the questions move on.
    struct Clock {
        start: Instant,
        passed: Cell<Duration>,
    }

    impl Clock {
        fn new() -> Self {
            Self {
                start: Instant::now(),
                passed: Cell::new(Duration::ZERO),
            }
        }

        fn now(&self) -> Instant {
            self.start + self.passed.get()
        }

        fn wait(&self, ms: u64) {
            self.passed.set(self.passed.get() + Duration::from_millis(ms));
        }

        /// Reads the watch once; a question it asks takes `takes` milliseconds. Returns the answer and whether it asked.
        fn look(&self, watch: &mut FinderWatch, takes: u64, answer: FinderAnswer) -> (Option<FinderFocus>, bool) {
            let mut asked = false;
            let focus = watch.look(
                || self.now(),
                || {
                    asked = true;
                    self.wait(takes);
                    answer
                },
            );
            (focus, asked)
        }
    }

    fn desktop() -> FinderAnswer {
        FinderAnswer::Focused {
            role: "AXScrollArea".to_owned(),
            subrole: None,
        }
    }

    #[test]
    fn a_finder_that_does_not_answer_is_left_alone_for_ten_seconds() {
        let clock = Clock::new();
        let mut watch = FinderWatch::new();
        assert_eq!(clock.look(&mut watch, 250, FinderAnswer::TooLate), (None, true));
        clock.wait(5_000);
        assert_eq!(clock.look(&mut watch, 0, desktop()), (None, false));
        // The Finder leaves the front and comes back: the rest goes on.
        watch.elsewhere();
        assert_eq!(clock.look(&mut watch, 0, desktop()), (None, false));
        clock.wait(4_999);
        assert_eq!(clock.look(&mut watch, 0, desktop()), (None, false));
        clock.wait(1);
        assert_eq!(clock.look(&mut watch, 0, desktop()), (Some(FinderFocus::Desktop), true));

        // An answer is given again for a second after it came, and forgotten when the Finder leaves the front.
        clock.wait(999);
        assert_eq!(
            clock.look(&mut watch, 0, FinderAnswer::TooLate),
            (Some(FinderFocus::Desktop), false)
        );
        clock.wait(1);
        assert_eq!(clock.look(&mut watch, 0, FinderAnswer::Error(-25_212)), (None, true));
        assert_eq!(
            clock.look(&mut watch, 0, desktop()),
            (None, false),
            "an error is an answer"
        );
        watch.elsewhere();
        assert_eq!(clock.look(&mut watch, 0, desktop()), (Some(FinderFocus::Desktop), true));
    }

    /// When each reader of a service reads within a minute, in milliseconds: the sound timer once a second, the
    /// governor tick 0.4 s after it and `follow_sound` three times within one second.
    fn readers() -> Vec<u64> {
        let mut at: Vec<u64> = (0..60)
            .flat_map(|second| [second * 1_000, second * 1_000 + 400])
            .collect();
        at.extend([5_100, 5_500, 5_900]);
        at.sort_unstable();
        at
    }

    /// Runs the three readers over a Finder that takes `takes` milliseconds and answers `answer`; returns each question
    /// as (start, end) in milliseconds and each answer a reader got.
    fn a_minute(takes: u64, answer: &FinderAnswer) -> (Vec<(u128, u128)>, Vec<Option<FinderFocus>>) {
        let clock = Clock::new();
        let mut watch = FinderWatch::new();
        let (mut questions, mut seen) = (Vec::new(), Vec::new());
        for at in readers() {
            // The readers run on one thread: one that comes while a question is out waits for it.
            clock.passed.set(clock.passed.get().max(Duration::from_millis(at)));
            let before = clock.passed.get().as_millis();
            let (focus, asked) = clock.look(&mut watch, takes, answer.clone());
            if asked {
                questions.push((before, clock.passed.get().as_millis()));
            }
            seen.push(focus);
        }
        (questions, seen)
    }

    #[test]
    fn three_readers_share_one_question_a_second_and_one_rest() {
        let (questions, seen) = a_minute(200, &desktop());
        // However the seconds are counted, no second holds more than a quarter second of waiting.
        for &(from, _) in &questions {
            for from in [from.saturating_sub(999), from, from + 199] {
                let waited: u128 = questions
                    .iter()
                    .map(|&(start, end)| end.min(from + 1_000).saturating_sub(start.max(from)))
                    .sum();
                assert!(
                    waited <= 250,
                    "{waited} ms within the second from {from}: {questions:?}"
                );
            }
        }
        assert!((30..=60).contains(&questions.len()), "{questions:?}");
        assert!(
            seen.iter().all(|focus| *focus == Some(FinderFocus::Desktop)),
            "the three see the same"
        );

        let (questions, seen) = a_minute(250, &FinderAnswer::TooLate);
        assert!(questions.len() <= 6, "{questions:?}");
        assert!(questions.iter().all(|&(start, end)| end - start == 250));
        assert!(seen.iter().all(Option::is_none));
    }

    #[test]
    fn a_missing_reveal_setting_counts_as_always() {
        let text = |value: &str| Some(PreferenceValue::Text(value.to_owned()));
        // Absent is macOS's own default, "Always"; a value that says neither yes nor no is read as absent.
        for always in [
            None,
            Some(PreferenceValue::Bool(true)),
            Some(PreferenceValue::Number(1.0)),
            text("yes"),
            text("maybe"),
            Some(PreferenceValue::Other),
        ] {
            assert!(reveals(always.clone()), "{always:?}");
        }
        for only_in_stage_manager in [
            Some(PreferenceValue::Bool(false)),
            Some(PreferenceValue::Number(0.0)),
            text("NO"),
            text("false"),
        ] {
            assert!(!reveals(only_in_stage_manager.clone()), "{only_in_stage_manager:?}");
        }
    }

    #[test]
    fn the_second_display_of_a_mixed_scale_pair_is_covered_in_rect_px() {
        let displays = [
            display(1, points(0.0, 0.0, 1512.0, 982.0), 2.0),
            display(2, points(1512.0, 0.0, 1920.0, 1080.0), 1.0),
        ];
        let windows = [window(APP, 0, points(1512.0, 0.0, 1920.0, 1080.0))];
        let rect = seen(&windows, &displays).rect;
        assert_eq!(rect, pixels(3024, 0, 6864, 2160));
        let monitors = monitors_from(&displays);
        assert!(rect.covers(&monitors[1].rect));
        assert!(!rect.covers(&monitors[0].rect));
    }
}

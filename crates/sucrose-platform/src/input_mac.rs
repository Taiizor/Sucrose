//! The mouse of macOS as far as it needs no Mac: the places, the events of the monitors and the answer to "would the
//! desktop get this press", free of OS calls so that every build host tests it. The OS side (`os_macos/input.rs`) asks
//! NSEvent for the events and the window server for the window under the pointer.

use crate::input::{HeldButtons, InputEvent, MouseButton};

/// The pixels of one line of a wheel that gives no pixels itself: one notch in Chromium is 40 of them.
const LINE_PIXELS: f64 = 40.0;

/// The pixel of the virtual screen ([`crate::RectPx`]) at `point`, a point of the screen as AppKit counts it: from the
/// bottom-left corner of the main display, y upwards. `main_height` is that display's height in points and `factor` the
/// one factor between points and pixels (`geometry::mac::virtual_factor`).
pub(crate) fn pixel_of(point: (f64, f64), main_height: f64, factor: f64) -> (i32, i32) {
    // `as` saturates, so an absurd value cannot wrap around.
    let pixel = |points: f64| (points * factor).floor() as i32;
    (pixel(point.0), pixel(main_height - point.1))
}

/// The inverse of [`pixel_of`]: the point of the screen in the middle of `pixel`, so that a pixel of the top or left
/// edge of a display is a point of that display.
pub(crate) fn point_of(pixel: (i32, i32), main_height: f64, factor: f64) -> (f64, f64) {
    let middle = |pixel: i32| (f64::from(pixel) + 0.5) / factor;
    (middle(pixel.0), main_height - middle(pixel.1))
}

/// The button of NSEvent's button number; `None` for one a page is not told.
pub(crate) fn button_of(number: isize) -> Option<MouseButton> {
    match number {
        0 => Some(MouseButton::Left),
        1 => Some(MouseButton::Right),
        2 => Some(MouseButton::Middle),
        _ => None,
    }
}

/// The pixels of one scroll: `delta` itself when it is precise (a trackpad), else lines.
pub(crate) fn wheel_pixels(delta: f64, precise: bool) -> f64 {
    if precise { delta } else { delta * LINE_PIXELS }
}

/// What a trackpad's small steps leave over.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct WheelRest(f64);

impl WheelRest {
    /// Adds `pixels` and takes the whole pixels there are now. What was left of the other direction is dropped.
    pub(crate) fn add(&mut self, pixels: f64) -> i32 {
        /// Less than this is the error of adding decimal fractions: ten steps of 0.3 are a hair under 3.
        const NOTHING: f64 = 1e-6;
        if !pixels.is_finite() {
            return 0;
        }
        if pixels * self.0 < 0.0 {
            self.0 = 0.0;
        }
        let sum = self.0 + pixels;
        let whole = (sum + NOTHING.copysign(sum)).trunc();
        self.0 = sum - whole;
        if self.0.abs() < NOTHING {
            self.0 = 0.0;
        }
        whole as i32
    }
}

/// One event of the monitors, as far as the page is told of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum MouseKind {
    /// The pointer moved with no button down: one still held has been released without a word.
    Moved,
    /// The pointer moved with a button down.
    Dragged,
    /// A button went down.
    Down(MouseButton),
    /// A button went up.
    Up(MouseButton),
    /// The wheel or the trackpad scrolled by `delta`, positive away from the user.
    Wheel { delta: f64, precise: bool },
}

/// Turns the events of the monitors into [`InputEvent`]s, and keeps what is held and what is left of a scroll.
#[derive(Debug, Default)]
pub(crate) struct MouseReader {
    held: HeldButtons,
    wheel: WheelRest,
}

impl MouseReader {
    /// The events of one event of the monitors at the pixel `at`. A move without a button releases what is still held
    /// first, so that no page keeps a button pressed for ever.
    pub(crate) fn read(&mut self, kind: MouseKind, (x, y): (i32, i32)) -> Vec<InputEvent> {
        let button = |button, down| InputEvent::Button { button, down, x, y };
        match kind {
            MouseKind::Moved => {
                let held = &mut self.held;
                let mut events: Vec<InputEvent> = [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
                    .into_iter()
                    .filter(|&which| held.release(which))
                    .map(|which| button(which, false))
                    .collect();
                events.push(InputEvent::MouseMove { x, y });
                events
            }
            MouseKind::Dragged => vec![InputEvent::MouseMove { x, y }],
            MouseKind::Down(which) => {
                self.held.press(which);
                vec![button(which, true)]
            }
            MouseKind::Up(which) => {
                // Passed on also without its press, which was before the monitors: whoever holds the page decides.
                self.held.release(which);
                vec![button(which, false)]
            }
            MouseKind::Wheel { delta, precise } => match self.wheel.add(wheel_pixels(delta, precise)) {
                0 => Vec::new(),
                delta => vec![InputEvent::Wheel { delta, x, y }],
            },
        }
    }
}

/// The window that would get a press at the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnderPointer {
    /// No window is there.
    Nothing,
    /// A window the window server gives no description of.
    Unknown,
    /// A window of this level.
    Level(i32),
}

/// Whether a press goes to the desktop: to no window, or to one at the level of the desktop's icons or below.
pub(crate) fn desktop_press(under: UnderPointer, icon_level: i32) -> bool {
    match under {
        UnderPointer::Nothing => true,
        UnderPointer::Unknown => false,
        UnderPointer::Level(level) => level <= icon_level,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        RectPx,
        geometry::mac::{DisplayGeom, PointRect, pixel_rect, virtual_factor},
    };

    fn display(id: u32, x: f64, y: f64, w: f64, h: f64, scale: f64) -> DisplayGeom {
        DisplayGeom {
            id,
            uuid: None,
            name: None,
            bounds: PointRect { x, y, w, h },
            work: None,
            scale,
            main: id == 1,
        }
    }

    #[test]
    fn a_cocoa_point_becomes_the_pixel_of_the_virtual_screen_and_back() {
        // A 1x main display with a 2x one left of it and higher; CoreGraphics points, y downwards.
        let main = display(1, 0.0, 0.0, 1920.0, 1080.0, 1.0);
        let left = display(2, -1440.0, -300.0, 1440.0, 900.0, 2.0);
        let displays = [main.clone(), left.clone()];
        let factor = virtual_factor(&displays);
        let height = main.bounds.h;

        for each in &displays {
            let RectPx {
                left: x0,
                top: y0,
                right,
                bottom,
            } = pixel_rect(each.bounds, factor);
            let (x1, y1) = (right - 1, bottom - 1);
            let middle = (x0 + (right - x0) / 2, y0 + (bottom - y0) / 2);
            for pixel in [(x0, y0), (x1, y0), (x0, y1), (x1, y1), middle, (x0 + 1, y0 + 1)] {
                let point = point_of(pixel, height, factor);
                // Inside its own display, in AppKit's count from the bottom of the main one.
                let bounds = each.bounds;
                assert!(
                    point.0 > bounds.x && point.0 < bounds.x + bounds.w,
                    "{pixel:?} {point:?}"
                );
                let down = height - point.1;
                assert!(down > bounds.y && down < bounds.y + bounds.h, "{pixel:?} {point:?}");
                assert_eq!(pixel_of(point, height, factor), pixel, "display {}", each.id);
            }
        }

        // The points as NSEvent gives them: the top edge of the main display is its height.
        assert_eq!(pixel_of((0.0, 1080.0), height, factor), (0, 0));
        assert_eq!(pixel_of((960.0, 540.0), height, factor), (1920, 1080));
        assert_eq!(pixel_of((-1440.0, 1380.0), height, factor), (-2880, -600));
        // One pixel of the 2x display is half a point, on the 1x one a point is two pixels.
        assert_eq!(pixel_of((-1439.5, 1379.5), height, factor), (-2879, -599));
        assert_eq!(pixel_of((1.0, 1079.0), height, factor), (2, 2));
        assert_eq!(point_of((0, 0), height, factor), (0.25, 1079.75));
    }

    #[test]
    fn a_press_on_the_dock_the_menu_bar_or_a_window_is_not_the_desktops() {
        // The levels of the window lists of run 51911142716, the same on every image: the Finder's icons.
        const ICONS: i32 = -2_147_483_603;
        // The Dock, the menu bar, its status items, an ordinary window.
        for level in [20, 24, 25, 0, ICONS + 1] {
            assert!(!desktop_press(UnderPointer::Level(level), ICONS), "{level}");
        }
        for level in [ICONS, ICONS - 20, i32::MIN] {
            assert!(desktop_press(UnderPointer::Level(level), ICONS), "{level}");
        }
        assert!(desktop_press(UnderPointer::Nothing, ICONS), "no window at all");
        assert!(
            !desktop_press(UnderPointer::Unknown, ICONS),
            "a window nothing is known of"
        );
    }

    const NONE: [i32; 0] = [];

    fn wheel(reader: &mut MouseReader, delta: f64, precise: bool) -> Vec<i32> {
        reader
            .read(MouseKind::Wheel { delta, precise }, (3, 4))
            .into_iter()
            .map(|event| match event {
                InputEvent::Wheel { delta, x: 3, y: 4 } => delta,
                other => panic!("not a wheel event at its place: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn slow_wheel_steps_add_up_to_whole_pixels() {
        let mut reader = MouseReader::default();
        let steps: Vec<i32> = (0..10).flat_map(|_| wheel(&mut reader, 0.3, true)).collect();
        assert_eq!(steps.iter().sum::<i32>(), 3, "{steps:?}");
        assert!(!steps.contains(&0), "{steps:?}");

        // A change of direction drops the rest: 0.9 away from the user does not count against the way back.
        let mut reader = MouseReader::default();
        assert_eq!(wheel(&mut reader, 0.9, true), NONE);
        assert_eq!(wheel(&mut reader, -0.6, true), NONE);
        assert_eq!(wheel(&mut reader, -0.6, true), [-1]);

        // A scroll of nothing (sideways only) keeps the rest.
        let mut reader = MouseReader::default();
        assert_eq!(wheel(&mut reader, 0.5, true), NONE);
        assert_eq!(wheel(&mut reader, 0.0, true), NONE);
        assert_eq!(wheel(&mut reader, 0.5, true), [1]);

        let mut reader = MouseReader::default();
        assert_eq!(wheel(&mut reader, 1.0, false), [40], "one line");
        assert_eq!(wheel(&mut reader, -3.0, false), [-120]);
        assert_eq!(wheel(&mut reader, 25.0, true), [25]);
        assert_eq!(wheel(&mut reader, f64::NAN, true), NONE);
        assert_eq!(wheel(&mut reader, 2.0, true), [2], "a value that is none does not stay");
    }

    #[test]
    fn a_move_without_a_button_releases_what_is_still_held() {
        let button = |button, down, x, y| InputEvent::Button { button, down, x, y };
        let moved = |x, y| InputEvent::MouseMove { x, y };
        let mut reader = MouseReader::default();

        assert_eq!(
            reader.read(MouseKind::Down(MouseButton::Left), (1, 1)),
            [button(MouseButton::Left, true, 1, 1)]
        );
        assert_eq!(reader.read(MouseKind::Dragged, (2, 2)), [moved(2, 2)]);
        assert_eq!(
            reader.read(MouseKind::Moved, (7, 8)),
            [button(MouseButton::Left, false, 7, 8), moved(7, 8)]
        );
        assert_eq!(reader.read(MouseKind::Moved, (9, 9)), [moved(9, 9)]);

        // A release macOS does tell is passed on, and the move after it only itself.
        let _ = reader.read(MouseKind::Down(MouseButton::Right), (1, 1));
        assert_eq!(
            reader.read(MouseKind::Up(MouseButton::Right), (2, 2)),
            [button(MouseButton::Right, false, 2, 2)]
        );
        assert_eq!(reader.read(MouseKind::Moved, (3, 3)), [moved(3, 3)]);

        assert_eq!(button_of(0), Some(MouseButton::Left));
        assert_eq!(button_of(1), Some(MouseButton::Right));
        assert_eq!(button_of(2), Some(MouseButton::Middle));
        assert_eq!(button_of(3), None);
        assert_eq!(button_of(-1), None);
    }
}

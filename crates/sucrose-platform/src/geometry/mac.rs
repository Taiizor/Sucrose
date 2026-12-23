//! The mapping between the macOS display space and [`RectPx`], free of OS calls so that every build host tests it.
//!
//! CoreGraphics places all displays in one space of points: the origin is the top-left corner of the main display and
//! y grows downwards, so a display left of or above the main one has negative coordinates. Each display has a backing
//! scale of its own. Multiplying every display by its own scale would make neighbours overlap (a 2x display left of a
//! 1x one) or leave gaps, so one factor applies to the whole space: the largest backing scale of the connected
//! displays. A [`RectPx`] is therefore in physical pixels when every display has the same scale; beside a 2x display, a
//! 1x display counts twice its physical pixels. Rectangles never overlap and map back to the same points.
//!
//! AppKit counts y upwards from the bottom-left corner of the same main display; [`cocoa_frame`] converts.

use super::{MonitorInfo, RectPx};

/// A rectangle in points; which space it is in is said where it is used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PointRect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
}

/// One active display as the OS reports it.
#[derive(Debug, Clone)]
pub(crate) struct DisplayGeom {
    /// The `CGDirectDisplayID`, which names the display until it is disconnected.
    pub(crate) id: u32,
    /// The display's UUID, which survives a reconnect.
    pub(crate) uuid: Option<String>,
    /// The name AppKit shows for the display.
    pub(crate) name: Option<String>,
    /// The whole display, in CoreGraphics points.
    pub(crate) bounds: PointRect,
    /// The display without the menu bar and the Dock, in CoreGraphics points.
    pub(crate) work: Option<PointRect>,
    /// Physical pixels per point.
    pub(crate) scale: f64,
    /// Whether this is the display with the menu bar, whose top-left corner is the origin.
    pub(crate) main: bool,
}

/// The one factor between points and [`RectPx`]: the largest backing scale, at least 1.
pub(crate) fn virtual_factor(displays: &[DisplayGeom]) -> f64 {
    displays.iter().map(|display| display.scale).fold(1.0, f64::max)
}

/// `bounds` (CoreGraphics points) as a [`RectPx`]. The edges are scaled and rounded one by one, so displays that touch
/// in points touch in pixels too.
pub(crate) fn pixel_rect(bounds: PointRect, factor: f64) -> RectPx {
    // `as` saturates, so an absurd value cannot wrap around.
    let edge = |points: f64| (points * factor).round() as i32;
    RectPx {
        left: edge(bounds.x),
        top: edge(bounds.y),
        right: edge(bounds.x + bounds.w),
        bottom: edge(bounds.y + bounds.h),
    }
}

/// The inverse of [`pixel_rect`]: `rect` in CoreGraphics points.
pub(crate) fn points_of(rect: RectPx, factor: f64) -> PointRect {
    PointRect {
        x: f64::from(rect.left) / factor,
        y: f64::from(rect.top) / factor,
        w: (f64::from(rect.right) - f64::from(rect.left)) / factor,
        h: (f64::from(rect.bottom) - f64::from(rect.top)) / factor,
    }
}

/// `points` with y counted from the other side: AppKit's origin is the bottom-left corner of the main display, which is
/// `main_height` points below CoreGraphics' top-left corner of it. The same call converts back.
pub(crate) fn cocoa_frame(points: PointRect, main_height: f64) -> PointRect {
    PointRect {
        y: main_height - (points.y + points.h),
        ..points
    }
}

/// Where the view that shows all of `picture` goes in a window that covers `window` (both in CoreGraphics points), so
/// that the window shows the part of the picture lying over it: AppKit's frame relative to the window's bottom-left
/// corner, y upwards. The picture's bottom edge counts, not the display's: displays of different heights that do not line
/// up each get their own offset. With `picture` equal to `window` the view fills the window.
pub(crate) fn part_frame(window: PointRect, picture: PointRect) -> PointRect {
    PointRect {
        x: picture.x - window.x,
        y: (window.y + window.h) - (picture.y + picture.h),
        w: picture.w,
        h: picture.h,
    }
}

/// The displays as [`MonitorInfo`], the main one first, the rest by id. A UUID already given to an earlier monitor is
/// not given again, so no two monitors share a stable id.
pub(crate) fn monitors_from(displays: &[DisplayGeom]) -> Vec<MonitorInfo> {
    let factor = virtual_factor(displays);
    let mut ordered: Vec<&DisplayGeom> = displays.iter().collect();
    ordered.sort_by_key(|display| (!display.main, display.id));
    let mut taken: Vec<&str> = Vec::new();
    ordered
        .into_iter()
        .map(|display| {
            let uuid = display
                .uuid
                .as_deref()
                .filter(|uuid| !uuid.is_empty() && !taken.contains(uuid));
            taken.extend(uuid);
            let rect = pixel_rect(display.bounds, factor);
            MonitorInfo {
                id: format!("CGDisplay{}", display.id),
                device_path: uuid.map(str::to_owned),
                edid: None,
                friendly: display.name.clone(),
                rect,
                work: display.work.map_or(rect, |work| pixel_rect(work, factor)),
                dpi: (96.0 * display.scale).round() as u32,
                primary: display.main,
            }
        })
        .collect()
}

/// The display that holds the centre of `rect`, else the one `rect` covers most: one window over the union of unevenly
/// arranged displays can have its centre on none of them. `None` for an empty rectangle and for one that overlaps no
/// display.
pub(crate) fn display_for(rect: RectPx, displays: &[DisplayGeom], factor: f64) -> Option<usize> {
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return None;
    }
    let middle = |from: i32, to: i32| (i64::from(from) + i64::from(to)).div_euclid(2);
    let (x, y) = (middle(rect.left, rect.right), middle(rect.top, rect.bottom));
    let bounds: Vec<RectPx> = displays
        .iter()
        .map(|display| pixel_rect(display.bounds, factor))
        .collect();
    let holds_centre = |bounds: &RectPx| {
        (i64::from(bounds.left)..i64::from(bounds.right)).contains(&x)
            && (i64::from(bounds.top)..i64::from(bounds.bottom)).contains(&y)
    };
    let covered = |bounds: &RectPx| {
        rect.intersection(bounds).map_or(0, |part| {
            // The edges come from the OS, so the area is computed without trusting their size.
            (i64::from(part.right) - i64::from(part.left)).saturating_mul(i64::from(part.bottom) - i64::from(part.top))
        })
    };
    bounds.iter().position(holds_centre).or_else(|| {
        // The first of equally covered displays: `max_by_key` keeps the last of them.
        (0..bounds.len())
            .rev()
            .filter(|&index| covered(&bounds[index]) > 0)
            .max_by_key(|&index| covered(&bounds[index]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn display(id: u32, bounds: PointRect, scale: f64, main: bool) -> DisplayGeom {
        DisplayGeom {
            id,
            uuid: Some(format!("00000000-0000-0000-0000-{id:012}")),
            name: None,
            bounds,
            work: None,
            scale,
            main,
        }
    }

    #[test]
    fn one_display_at_1x_is_its_own_pixels() {
        let mut only = display(1, points(0.0, 0.0, 1920.0, 1080.0), 1.0, true);
        only.name = Some("Display".to_owned());
        only.work = Some(points(0.0, 25.0, 1920.0, 985.0));
        let monitors = monitors_from(&[only]);

        assert_eq!(monitors.len(), 1);
        assert_eq!(monitors[0].id, "CGDisplay1");
        assert_eq!(monitors[0].friendly.as_deref(), Some("Display"));
        assert_eq!(monitors[0].edid, None);
        assert_eq!(monitors[0].rect, pixels(0, 0, 1920, 1080));
        assert_eq!(monitors[0].work, pixels(0, 25, 1920, 1010));
        assert_eq!(monitors[0].dpi, 96);
        assert!(monitors[0].primary);
    }

    #[test]
    fn a_retina_display_reports_physical_pixels_and_dpi_192() {
        let retina = display(1, points(0.0, 0.0, 1440.0, 900.0), 2.0, true);
        let monitors = monitors_from(&[retina]);

        assert_eq!(monitors[0].rect, pixels(0, 0, 2880, 1800));
        assert_eq!(monitors[0].work, monitors[0].rect, "no work area: the whole display");
        assert_eq!(monitors[0].dpi, 192);
    }

    #[test]
    fn a_2x_display_beside_a_1x_display_does_not_overlap() {
        // A 1x main display with a 2x display on its right, and one with the 2x display on its left.
        for x in [1920.0, -1440.0] {
            let displays = [
                display(1, points(0.0, 0.0, 1920.0, 1080.0), 1.0, true),
                display(2, points(x, 0.0, 1440.0, 900.0), 2.0, false),
            ];
            assert_eq!(virtual_factor(&displays), 2.0);
            let monitors = monitors_from(&displays);

            assert_eq!(monitors[0].rect, pixels(0, 0, 3840, 2160), "twice its physical pixels");
            assert_eq!(monitors[1].rect.width(), 2880);
            assert_eq!(monitors[0].rect.intersection(&monitors[1].rect), None);
            assert!(
                monitors[1].rect.left == monitors[0].rect.right || monitors[1].rect.right == monitors[0].rect.left,
                "neighbours stay neighbours: {monitors:?}"
            );
            assert_eq!((monitors[0].dpi, monitors[1].dpi), (96, 192));
        }
        // The other way round: a 2x main display with a 1x one on its right.
        let monitors = monitors_from(&[
            display(1, points(0.0, 0.0, 1440.0, 900.0), 2.0, true),
            display(2, points(1440.0, 0.0, 1920.0, 1080.0), 1.0, false),
        ]);
        assert_eq!(monitors[1].rect, pixels(2880, 0, 6720, 2160));
        assert_eq!(monitors[0].rect.intersection(&monitors[1].rect), None);
    }

    #[test]
    fn a_display_above_the_main_one_has_a_negative_top() {
        let displays = [
            display(7, points(-1280.0, 0.0, 1280.0, 720.0), 1.0, false),
            display(5, points(0.0, -1080.0, 1920.0, 1080.0), 1.0, false),
            display(9, points(0.0, 0.0, 1440.0, 900.0), 2.0, true),
        ];
        let monitors = monitors_from(&displays);
        let ids: Vec<&str> = monitors.iter().map(|monitor| monitor.id.as_str()).collect();

        assert_eq!(
            ids,
            ["CGDisplay9", "CGDisplay5", "CGDisplay7"],
            "main first, then by id"
        );
        assert_eq!(monitors[1].rect, pixels(0, -2160, 3840, 0));
        assert_eq!(monitors[2].rect, pixels(-2560, 0, 0, 1440));
        assert_eq!(display_for(monitors[1].rect, &displays, 2.0), Some(1));
        assert_eq!(display_for(monitors[2].rect, &displays, 2.0), Some(0));
    }

    #[test]
    fn a_rectangle_maps_back_to_the_same_points() {
        for factor in [1.0, 2.0, 3.0] {
            for bounds in [
                points(0.0, 0.0, 1440.0, 900.0),
                points(-1920.0, -181.0, 1920.0, 1080.0),
                points(1511.0, 327.0, 1365.0, 767.0),
            ] {
                assert_eq!(points_of(pixel_rect(bounds, factor), factor), bounds);
            }
        }
        // Half a point exists beside a 2x display.
        assert_eq!(points_of(pixels(1, 3, 6, 10), 2.0), points(0.5, 1.5, 2.5, 3.5));
    }

    #[test]
    fn the_display_uuid_is_the_stable_id_and_its_absence_falls_back_to_the_id() {
        let first = display(1, points(0.0, 0.0, 1920.0, 1080.0), 1.0, true);
        let mut twin = display(2, points(1920.0, 0.0, 1920.0, 1080.0), 1.0, false);
        twin.uuid = first.uuid.clone();
        let mut nameless = display(3, points(3840.0, 0.0, 1920.0, 1080.0), 1.0, false);
        nameless.uuid = None;
        let mut empty = display(4, points(5760.0, 0.0, 1920.0, 1080.0), 1.0, false);
        empty.uuid = Some(String::new());
        let monitors = monitors_from(&[first, twin, nameless, empty]);
        let stable: Vec<&str> = monitors.iter().map(MonitorInfo::stable_id).collect();

        assert_eq!(
            stable,
            [
                "00000000-0000-0000-0000-000000000001",
                "CGDisplay2",
                "CGDisplay3",
                "CGDisplay4"
            ]
        );
    }

    #[test]
    fn a_rectangle_belongs_to_the_display_that_holds_its_centre() {
        let displays = [
            display(1, points(0.0, 0.0, 1920.0, 1080.0), 1.0, true),
            display(2, points(1920.0, 0.0, 1920.0, 1080.0), 1.0, false),
        ];

        assert_eq!(display_for(pixels(0, 0, 1920, 1080), &displays, 1.0), Some(0));
        assert_eq!(display_for(pixels(1920, 0, 3840, 1080), &displays, 1.0), Some(1));
        assert_eq!(
            display_for(pixels(1000, 0, 2920, 1080), &displays, 1.0),
            Some(1),
            "right edge excluded"
        );
        assert_eq!(display_for(pixels(3840, 0, 5760, 1080), &displays, 1.0), None);
        assert_eq!(display_for(pixels(0, 0, 0, 0), &displays, 1.0), None, "empty");
        assert_eq!(display_for(pixels(0, 0, 1920, 1080), &[], 1.0), None);
        assert_eq!(
            display_for(pixels(i32::MIN, i32::MIN, i32::MAX, i32::MAX), &displays, 1.0),
            Some(0),
            "no overflow: it covers both alike"
        );
    }

    #[test]
    fn a_union_with_its_centre_on_no_display_belongs_to_the_one_it_covers_most() {
        // A laptop beside a portrait monitor that is shifted up.
        let displays = [
            display(1, points(0.0, 0.0, 1512.0, 982.0), 1.0, true),
            display(2, points(1512.0, -1500.0, 1080.0, 1920.0), 1.0, false),
        ];
        let union = pixels(0, -1500, 2592, 982);

        assert_eq!(display_for(union, &displays, 1.0), Some(1));
        // The order of the displays does not decide.
        let turned = [displays[1].clone(), displays[0].clone()];
        assert_eq!(display_for(union, &turned, 1.0), Some(0));
        // A rectangle that touches a display at an edge only overlaps nothing.
        assert_eq!(display_for(pixels(-100, 0, 0, 982), &displays, 1.0), None);
    }

    #[test]
    fn the_cocoa_frame_flips_against_the_main_display_height() {
        let main = points(0.0, 0.0, 1440.0, 900.0);
        assert_eq!(cocoa_frame(main, 900.0), main);
        // A taller display left of the main one, their top edges level: it reaches below Cocoa's origin.
        let left = points(-1920.0, 0.0, 1920.0, 1080.0);
        assert_eq!(cocoa_frame(left, 900.0), points(-1920.0, -180.0, 1920.0, 1080.0));
        // Above the main one.
        let above = points(0.0, -1080.0, 1920.0, 1080.0);
        assert_eq!(cocoa_frame(above, 900.0), points(0.0, 900.0, 1920.0, 1080.0));
        for rect in [main, left, above] {
            assert_eq!(cocoa_frame(cocoa_frame(rect, 900.0), 900.0), rect);
        }
    }

    /// The window's frame and the part's view frame on each display of `displays` (bounds and scale), for the picture
    /// that is the union of them as the service computes it: in [`RectPx`], then back in points.
    fn parts(displays: &[(PointRect, f64)]) -> (PointRect, Vec<PointRect>) {
        let geoms: Vec<DisplayGeom> = (1..)
            .zip(displays)
            .map(|(id, (bounds, scale))| display(id, *bounds, *scale, id == 1))
            .collect();
        let factor = virtual_factor(&geoms);
        let union = geoms
            .iter()
            .map(|geom| pixel_rect(geom.bounds, factor))
            .reduce(|a, b| RectPx {
                left: a.left.min(b.left),
                top: a.top.min(b.top),
                right: a.right.max(b.right),
                bottom: a.bottom.max(b.bottom),
            })
            .expect("a display");
        let picture = points_of(union, factor);
        let views = geoms
            .iter()
            .map(|geom| part_frame(points_of(pixel_rect(geom.bounds, factor), factor), picture))
            .collect();
        (picture, views)
    }

    #[test]
    fn a_view_of_its_windows_own_size_fills_the_window() {
        let window = points(-1280.0, 200.0, 1280.0, 1024.0);

        assert_eq!(part_frame(window, window), points(0.0, 0.0, 1280.0, 1024.0));
    }

    #[test]
    fn parts_of_displays_of_uneven_height_take_their_place_from_the_pictures_bottom() {
        // The arm64 runners' pair: 1080 points high beside 768, tops aligned (06-PROBE.md).
        let (picture, views) = parts(&[
            (points(0.0, 0.0, 1920.0, 1080.0), 1.0),
            (points(1920.0, 0.0, 1024.0, 768.0), 1.0),
        ]);

        assert_eq!(picture, points(0.0, 0.0, 2944.0, 1080.0));
        assert_eq!(views[0], points(0.0, 0.0, 2944.0, 1080.0));
        // The lower edge of the second display is 312 points above the picture's, and so is its window's.
        assert_eq!(views[1], points(-1920.0, -312.0, 2944.0, 1080.0));

        // The same pair with the lower edges aligned instead: the shorter display shows the picture's lower part.
        let (_, views) = parts(&[
            (points(0.0, 0.0, 1920.0, 1080.0), 1.0),
            (points(1920.0, 312.0, 1024.0, 768.0), 1.0),
        ]);
        assert_eq!(views[0], points(0.0, 0.0, 2944.0, 1080.0));
        assert_eq!(views[1], points(-1920.0, 0.0, 2944.0, 1080.0));
    }

    #[test]
    fn parts_of_displays_of_mixed_scales_and_negative_origins_are_placed_in_points() {
        // A 2x display left of and above a 1x main one: RectPx counts both twice, the views are in points.
        let (picture, views) = parts(&[
            (points(0.0, 0.0, 1920.0, 1080.0), 1.0),
            (points(-1440.0, -200.0, 1440.0, 900.0), 2.0),
        ]);

        assert_eq!(picture, points(-1440.0, -200.0, 3360.0, 1280.0));
        // The main display: 1440 points right of the picture's left edge, and its bottom is the picture's.
        assert_eq!(views[0], points(-1440.0, 0.0, 3360.0, 1280.0));
        // The second display: at the picture's left edge, its bottom 380 points above the picture's.
        assert_eq!(views[1], points(0.0, -380.0, 3360.0, 1280.0));
    }
}

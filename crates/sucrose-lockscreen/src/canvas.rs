//! The canvas the frames are drawn on and how a frame is placed on it (legacy sections 4.2 and 4.4): pure code, the same
//! on every OS.
//!
//! The canvas has the legacy width of 960 pixels (the `RenderWidth` default) and the aspect of the primary monitor, so the
//! frame buffer stays small whatever the screen is; XAML scales the bitmap to the screen (`UniformToFill`). A frame is
//! placed by nearest neighbour, centred, in four ways: cover (the larger scale, cropped), fill (each axis on its own), fit
//! (the smaller scale, black bars) and centre (1:1 with the physical screen). The result is opaque BGRA.

use sucrose_core::lock_screen::Fit;

/// The legacy `RenderWidth` default.
pub const RENDER_WIDTH: u32 = 960;

/// The narrowest canvas (legacy clamp).
const MIN_WIDTH: u32 = 320;

/// The widest canvas (legacy clamp).
const MAX_WIDTH: u32 = 1920;

/// The lowest canvas (legacy clamp).
const MIN_HEIGHT: u32 = 180;

/// The tallest canvas (legacy clamp).
const MAX_HEIGHT: u32 = 4096;

/// The screen assumed when the real one reads below 320 x 200 (legacy).
const FALLBACK_SCREEN: (u32, u32) = (1920, 1080);

/// The size of the canvas for a primary monitor of `screen` pixels: the legacy width, the height of the screen's aspect,
/// both even; 1920 x 1080 is assumed when the screen reads below 320 x 200.
#[must_use]
pub fn canvas_size(screen: (u32, u32)) -> (u32, u32) {
    let (screen_width, screen_height) = if screen.0 < 320 || screen.1 < 200 {
        FALLBACK_SCREEN
    } else {
        screen
    };
    let width = RENDER_WIDTH.clamp(MIN_WIDTH, MAX_WIDTH) & !1;
    let height = u64::from(width) * u64::from(screen_height) / u64::from(screen_width);
    let height = u32::try_from(height.min(u64::from(MAX_HEIGHT))).unwrap_or(MAX_HEIGHT);
    (width, height.clamp(MIN_HEIGHT, MAX_HEIGHT) & !1)
}

/// The canvas frames are drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canvas {
    /// Width in pixels (even).
    pub width: u32,
    /// Height in pixels (even).
    pub height: u32,
}

impl Canvas {
    /// The canvas for a primary monitor of `screen` pixels (see [`canvas_size`]).
    #[must_use]
    pub fn for_screen(screen: (u32, u32)) -> Self {
        let (width, height) = canvas_size(screen);
        Self { width, height }
    }

    /// The size of a BGRA buffer for the canvas, in bytes.
    #[must_use]
    pub fn bytes(self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// How far a canvas pixel column or row maps into the frame, or `None` outside it (black).
fn axis_map(length: u32, offset: f64, scale: f64, frame_length: u32) -> Vec<Option<u32>> {
    (0..length)
        .map(|index| {
            let at = ((f64::from(index) + 0.5 - offset) / scale).floor();
            (at >= 0.0 && at < f64::from(frame_length)).then_some(at as u32)
        })
        .collect()
}

/// Draws `frame` (RGBA, `frame_size` pixels) onto `out` (opaque BGRA, exactly `canvas.bytes()` bytes) as `fit` says; what
/// the frame does not cover is black. `screen_width` is the physical width of the screen, which only [`Fit::Center`] uses
/// (canvas width divided by it is the scale). A frame or a buffer of the wrong length draws nothing.
pub fn place(frame: &[u8], frame_size: (u32, u32), canvas: Canvas, fit: Fit, screen_width: u32, out: &mut [u8]) {
    let (frame_width, frame_height) = frame_size;
    if frame_width == 0
        || frame_height == 0
        || frame.len() != frame_width as usize * frame_height as usize * 4
        || out.len() != canvas.bytes()
    {
        return;
    }
    let (canvas_width, canvas_height) = (f64::from(canvas.width), f64::from(canvas.height));
    let (frame_w, frame_h) = (f64::from(frame_width), f64::from(frame_height));
    let (scale_x, scale_y) = match fit {
        Fit::Cover => {
            let scale = (canvas_width / frame_w).max(canvas_height / frame_h);
            (scale, scale)
        }
        Fit::Fill => (canvas_width / frame_w, canvas_height / frame_h),
        Fit::Fit => {
            let scale = (canvas_width / frame_w).min(canvas_height / frame_h);
            (scale, scale)
        }
        Fit::Center => {
            let scale = canvas_width / f64::from(screen_width.max(1));
            (scale, scale)
        }
    };
    let offset_x = (canvas_width - frame_w * scale_x) / 2.0;
    let offset_y = (canvas_height - frame_h * scale_y) / 2.0;
    let columns = axis_map(canvas.width, offset_x, scale_x, frame_width);
    let rows = axis_map(canvas.height, offset_y, scale_y, frame_height);
    for (row_out, row) in out.chunks_exact_mut(canvas.width as usize * 4).zip(&rows) {
        let (pixels, _) = row_out.as_chunks_mut::<4>();
        for (pixel, column) in pixels.iter_mut().zip(&columns) {
            *pixel = match (row, column) {
                (Some(y), Some(x)) => {
                    let at = (*y as usize * frame_width as usize + *x as usize) * 4;
                    [frame[at + 2], frame[at + 1], frame[at], 255]
                }
                _ => [0, 0, 0, 255],
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canvas_follows_the_primary_aspect_at_the_legacy_width() {
        assert_eq!(canvas_size((1920, 1080)), (960, 540));
        assert_eq!(canvas_size((2560, 1440)), (960, 540));
        assert_eq!(canvas_size((3840, 1080)), (960, 270));
        assert_eq!(canvas_size((1024, 768)), (960, 720));
        // The height is even whatever the aspect is.
        let (width, height) = canvas_size((1366, 768));
        assert_eq!(width, 960);
        assert_eq!(height % 2, 0);
        assert_eq!(height, 538, "539.7 rounds down to 539, then to the even 538");
        // A screen below 320 x 200 reads as 1920 x 1080; the height stays within 180..4096.
        assert_eq!(canvas_size((300, 150)), (960, 540));
        assert_eq!(canvas_size((0, 0)), (960, 540));
        assert_eq!(canvas_size((10_000, 400)), (960, 180));
        assert_eq!(canvas_size((320, 4000)), (960, 4096));
        assert_eq!(Canvas::for_screen((1920, 1080)).bytes(), 960 * 540 * 4);
    }

    /// A frame of 4 columns: red, green, blue, white, `height` rows alike (RGBA).
    fn stripes(height: u32) -> Vec<u8> {
        let colors: [[u8; 4]; 4] = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 255, 255],
        ];
        (0..height).flat_map(|_| colors.iter().flatten().copied()).collect()
    }

    /// The BGRA pixel at (x, y) of `out`.
    fn pixel(out: &[u8], canvas: Canvas, x: u32, y: u32) -> [u8; 4] {
        let at = (y as usize * canvas.width as usize + x as usize) * 4;
        [out[at], out[at + 1], out[at + 2], out[at + 3]]
    }

    const RED: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [255, 0, 0, 255];
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const BLACK: [u8; 4] = [0, 0, 0, 255];

    #[test]
    fn cover_fill_fit_and_center_place_the_frame_like_legacy() {
        // A 4 x 2 frame of four stripes on an 8 x 8 canvas.
        let canvas = Canvas { width: 8, height: 8 };
        let frame = stripes(2);
        let mut out = vec![7u8; canvas.bytes()];

        // Cover: the larger scale (4), so the frame is 16 x 8 and the middle 8 columns stay: green and blue, each 4 wide.
        place(&frame, (4, 2), canvas, Fit::Cover, 1920, &mut out);
        assert_eq!(pixel(&out, canvas, 0, 0), GREEN);
        assert_eq!(pixel(&out, canvas, 3, 7), GREEN);
        assert_eq!(pixel(&out, canvas, 4, 3), BLUE);
        assert_eq!(pixel(&out, canvas, 7, 0), BLUE);

        // Fill: each axis on its own: the four stripes are 2 columns wide and fill every row.
        place(&frame, (4, 2), canvas, Fit::Fill, 1920, &mut out);
        assert_eq!(pixel(&out, canvas, 0, 0), RED);
        assert_eq!(pixel(&out, canvas, 1, 7), RED);
        assert_eq!(pixel(&out, canvas, 2, 4), GREEN);
        assert_eq!(pixel(&out, canvas, 4, 0), BLUE);
        assert_eq!(pixel(&out, canvas, 7, 7), WHITE);

        // Fit: the smaller scale (2), so the frame is 8 x 4 with black bars of 2 rows above and below.
        place(&frame, (4, 2), canvas, Fit::Fit, 1920, &mut out);
        assert_eq!(pixel(&out, canvas, 0, 0), BLACK);
        assert_eq!(pixel(&out, canvas, 5, 1), BLACK);
        assert_eq!(pixel(&out, canvas, 0, 2), RED);
        assert_eq!(pixel(&out, canvas, 7, 5), WHITE);
        assert_eq!(pixel(&out, canvas, 3, 6), BLACK);
        assert_eq!(pixel(&out, canvas, 7, 7), BLACK);

        // Center: canvas width / screen width = 8 / 16 = 0.5, so a 8 x 4 frame shows at half size, 4 x 2, in the middle.
        let wide: Vec<u8> = (0..4)
            .flat_map(|_| stripes(1).chunks(4).flat_map(|p| p.repeat(2)).collect::<Vec<u8>>())
            .collect();
        place(&wide, (8, 4), canvas, Fit::Center, 16, &mut out);
        assert_eq!(pixel(&out, canvas, 0, 0), BLACK);
        assert_eq!(pixel(&out, canvas, 1, 3), BLACK);
        assert_eq!(pixel(&out, canvas, 2, 3), RED);
        assert_eq!(pixel(&out, canvas, 5, 4), WHITE);
        assert_eq!(pixel(&out, canvas, 6, 3), BLACK);
        assert_eq!(pixel(&out, canvas, 3, 5), BLACK);

        // Every pixel is opaque, and a frame of the wrong length draws nothing.
        assert!(out.chunks(4).all(|p| p[3] == 255));
        let before = out.clone();
        place(&frame[..5], (4, 2), canvas, Fit::Fill, 1920, &mut out);
        assert_eq!(out, before);
    }
}

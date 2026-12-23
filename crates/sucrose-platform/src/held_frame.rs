//! The share of a captured picture that is not black, which decides whether a Heavy pause holds it (D-044). Free of OS
//! calls, so that every build host tests it.

/// The share of not black pixels from which a picture is held, as on Windows. Below it nothing is held, so the desktop
/// never turns black.
pub(crate) const KEEP_SHARE: f32 = 0.01;

/// A colour channel above this is not black, as on Windows.
const LIT_CHANNEL: u8 = 8;

/// The share of pixels that are not black in `height` rows of `width` pixels of 4 bytes, each row `row_bytes` after the
/// one before. A pixel counts when one of its first three bytes, its colour channels, is above [`LIT_CHANNEL`]; the
/// fourth byte is not read (see [`colour_offset`]). 0.0 for an empty picture and for a buffer too short for it.
pub(crate) fn share_not_black(pixels: &[u8], row_bytes: usize, width: usize, height: usize) -> f32 {
    let Some(row) = width.checked_mul(4) else {
        return 0.0;
    };
    if width == 0 || height == 0 || row_bytes < row {
        return 0.0;
    }
    // The last row needs no padding and not the fourth byte of its last pixel.
    let needed = (height - 1)
        .checked_mul(row_bytes)
        .and_then(|rows| rows.checked_add(row - 1));
    if needed.is_none_or(|needed| pixels.len() < needed) {
        return 0.0;
    }
    let lit: usize = pixels
        .chunks(row_bytes)
        .take(height)
        .map(|line| {
            line[..line.len().min(row)]
                .chunks(4)
                .filter(|pixel| pixel.iter().take(3).any(|&channel| channel > LIT_CHANNEL))
                .count()
        })
        .sum();
    (lit as f64 / (width as f64 * height as f64)) as f32
}

/// The byte of a 32 bit pixel its three colour channels start at. CoreGraphics names the order of a pixel as a number
/// (alpha first or last) that a little-endian layout stores backwards, so alpha is the first byte in memory when exactly
/// one of the two holds.
pub(crate) const fn colour_offset(alpha_first: bool, little_endian: bool) -> usize {
    if alpha_first == little_endian { 0 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `width` x `height` pixels of `pixel`, without padding.
    fn picture(pixel: [u8; 4], width: usize, height: usize) -> Vec<u8> {
        pixel.repeat(width * height)
    }

    #[test]
    fn a_black_picture_keeps_nothing() {
        // Opaque black, and the darkest grey that still counts as black.
        for pixel in [[0, 0, 0, 255], [8, 8, 8, 255]] {
            let share = share_not_black(&picture(pixel, 20, 10), 80, 20, 10);

            assert_eq!(share, 0.0, "{pixel:?}");
            assert!(share < KEEP_SHARE);
        }
    }

    #[test]
    fn one_percent_of_colour_is_kept_as_on_windows() {
        let mut pixels = picture([0, 0, 0, 255], 100, 1);
        pixels[42 * 4 + 2] = 9;
        assert!(share_not_black(&pixels, 400, 100, 1) >= KEEP_SHARE);

        let mut pixels = picture([0, 0, 0, 255], 200, 1);
        pixels[0] = 255;
        assert!(share_not_black(&pixels, 800, 200, 1) < KEEP_SHARE, "half a percent");

        assert_eq!(share_not_black(&picture([0, 0, 255, 255], 3, 3), 12, 3, 3), 1.0);
    }

    #[test]
    fn padding_at_the_end_of_a_row_is_not_read() {
        // Two rows of two black pixels, each followed by 8 bytes of white.
        let row = [[0, 0, 0, 255, 0, 0, 0, 255], [255; 8]].concat();
        let pixels = row.repeat(2);

        assert_eq!(share_not_black(&pixels, 16, 2, 2), 0.0);
    }

    #[test]
    fn a_short_buffer_reads_as_black() {
        let white = [255; 64];

        assert_eq!(share_not_black(&white[..14], 8, 2, 2), 0.0);
        assert_eq!(share_not_black(&[], 8, 2, 2), 0.0);
        assert_eq!(share_not_black(&white, 4, 2, 2), 0.0, "rows shorter than their pixels");
        assert_eq!(share_not_black(&white, 8, 0, 2), 0.0);
        assert_eq!(share_not_black(&white, 8, 2, 0), 0.0);
        assert_eq!(share_not_black(&white, usize::MAX, 2, 3), 0.0);
    }

    #[test]
    fn the_alpha_of_a_pixel_is_never_taken_for_colour() {
        // (alpha first, little endian, an opaque black pixel as it lies in memory).
        let layouts = [
            (true, true, [0, 0, 0, 255]),
            (false, false, [0, 0, 0, 255]),
            (true, false, [255, 0, 0, 0]),
            (false, true, [255, 0, 0, 0]),
        ];
        for (alpha_first, little_endian, black) in layouts {
            let offset = colour_offset(alpha_first, little_endian);
            let pixels = picture(black, 4, 4);

            assert_eq!(share_not_black(&pixels[offset..], 16, 4, 4), 0.0, "{black:?}");
            let white = picture([255; 4], 4, 4);
            assert_eq!(share_not_black(&white[offset..], 16, 4, 4), 1.0, "{black:?}");
        }
    }
}

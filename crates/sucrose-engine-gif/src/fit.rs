//! The stretch rectangles of the built-in renderer come from the shared `sucrose_engine::fit` (every video engine draws the
//! same picture, DESK-05); this module keeps what only the GIF decoder needs: how a frame is prepared for a [`Stretch`].

use sucrose_core::settings::Stretch;

use crate::decode::Scaling;

pub use sucrose_engine::fit::{Rect, fit, pixels};

/// How the decoder has to prepare a frame for `stretch`, so a frame never holds more pixels than the surface can show
/// (T-04-66): Fill and Uniform need the whole frame, scaled down to fit; UniformToFill needs the whole frame scaled down
/// only as far as it still covers the surface; None shows the centre of the frame at 1:1, so only that part is kept.
#[must_use]
pub fn scaling(stretch: Stretch) -> Scaling {
    match stretch {
        Stretch::Fill | Stretch::Uniform => Scaling::Within,
        Stretch::UniformToFill => Scaling::Cover,
        Stretch::None => Scaling::Crop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_decoder_keeps_what_each_mode_can_show() {
        assert_eq!(scaling(Stretch::Fill), Scaling::Within);
        assert_eq!(scaling(Stretch::Uniform), Scaling::Within);
        assert_eq!(scaling(Stretch::UniformToFill), Scaling::Cover);
        assert_eq!(scaling(Stretch::None), Scaling::Crop);
    }
}

//! The renderer's audio level controller (PROP-05, D-06, Phase 2 D-02, D-04): the volume of the audio sessions of this
//! renderer's own process tree (the renderer and the web engine processes it started), which is how the Sucrose set of a
//! URL wallpaper or a Web theme without its own file is applied and how a follower of a Duplicate group stays silent
//! whatever page it shows.

use sucrose_engine_web::pages::SucroseLevels;

/// The level the sessions of this renderer should have, 0.0 to 1.0, or `None` to leave them alone.
///
/// `global` is the wallpaper volume of the settings (0 to 100), `set` the values of the Sucrose set when the theme has one,
/// `follower` whether another renderer of the group plays the sound. A follower is silent whatever the set says; a renderer
/// without a set that plays the sound keeps the behaviour of its engine (the global volume of a page is PLAY-02, Round D);
/// full volume without mute is the state the sessions start in, so nothing is set (and no timer runs) for it.
#[must_use]
pub fn audio_level(global: u8, set: Option<SucroseLevels>, follower: bool) -> Option<f32> {
    let _ = (global, set, follower);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(volume: f64, muted: bool) -> Option<SucroseLevels> {
        Some(SucroseLevels { volume, muted })
    }

    #[test]
    fn the_level_is_the_wallpaper_volume_times_the_sets_volume() {
        assert_eq!(audio_level(100, levels(50.0, false), false), Some(0.5));
        assert_eq!(audio_level(50, levels(50.0, false), false), Some(0.25));
        assert_eq!(audio_level(40, levels(100.0, false), false), Some(0.4));
        assert_eq!(audio_level(100, levels(0.0, false), false), Some(0.0));
    }

    #[test]
    fn mute_is_silence_whatever_the_volumes_are() {
        assert_eq!(audio_level(100, levels(100.0, true), false), Some(0.0));
        assert_eq!(audio_level(80, levels(30.0, true), false), Some(0.0));
    }

    #[test]
    fn a_follower_is_silent_with_or_without_a_set() {
        assert_eq!(audio_level(100, None, true), Some(0.0));
        assert_eq!(audio_level(100, levels(100.0, false), true), Some(0.0));
        assert_eq!(audio_level(0, levels(50.0, false), true), Some(0.0));
    }

    #[test]
    fn full_volume_without_mute_and_a_master_or_lone_renderer_is_left_alone() {
        assert_eq!(audio_level(100, levels(100.0, false), false), None);
        assert_eq!(audio_level(100, Some(SucroseLevels::default()), false), None);
    }

    #[test]
    fn a_renderer_without_a_set_that_plays_the_sound_keeps_its_engines_behaviour() {
        for global in [0, 40, 100] {
            assert_eq!(audio_level(global, None, false), None, "global {global}");
        }
    }

    #[test]
    fn a_volume_outside_the_range_is_held_to_it_and_a_global_above_100_counts_as_100() {
        assert_eq!(audio_level(100, levels(250.0, false), false), None);
        assert_eq!(audio_level(100, levels(-5.0, false), false), Some(0.0));
        assert_eq!(audio_level(200, levels(50.0, false), false), Some(0.5));
        assert_eq!(
            audio_level(100, levels(f64::NAN, false), false),
            Some(0.0),
            "not a number is silence"
        );
    }
}

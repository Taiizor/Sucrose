//! The sound of a Video medium (legacy section 4.6).
//!
//! The gain curve and the Mute decision are pure; the Media Foundation reader that turns the first audio stream into float
//! PCM is Windows only.

use sucrose_core::lock_screen::MediumKind;

/// The length of every fade, in milliseconds (legacy).
pub const FADE_MS: u32 = 600;

/// True when a medium gets a sound player: a video whose Mute switch is off.
#[must_use]
pub fn wants_audio(_muted: bool, _kind: MediumKind) -> bool {
    true
}

/// The gain of the sound: it rises from silence over [`FADE_MS`] at the start and the resume and falls over [`FADE_MS`] at a hold.
#[derive(Debug, Clone, Copy)]
pub struct Gain {
    level: f32,
}

impl Gain {
    /// Silence that fades in.
    #[must_use]
    pub const fn new() -> Self {
        Self { level: 0.0 }
    }

    /// Starts to fall to silence.
    pub fn fade_out(&mut self) {}

    /// Starts to rise to the full level.
    pub fn fade_in(&mut self) {}

    /// The level now, 0 to 1.
    #[must_use]
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Moves the level on by `seconds` and returns it.
    pub fn step(&mut self, _seconds: f32) -> f32 {
        self.level
    }
}

#[cfg(windows)]
pub use pcm::{AudioError, PcmReader};

#[cfg(windows)]
mod pcm {
    use std::path::Path;

    /// Why the sound could not be set up.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
    pub enum AudioError {
        /// Not available.
        #[error("the sound is not available")]
        Unavailable,
    }

    /// The first audio stream of a file as float PCM.
    pub struct PcmReader;

    impl PcmReader {
        /// Opens the first audio stream of `path`.
        ///
        /// # Errors
        /// [`AudioError`] when the file has no audio stream or Media Foundation refuses it.
        pub fn open(_path: &Path) -> Result<Self, AudioError> {
            Err(AudioError::Unavailable)
        }

        /// The number of interleaved channels.
        #[must_use]
        pub fn channels(&self) -> u32 {
            0
        }

        /// The sample rate in Hz.
        #[must_use]
        pub fn sample_rate(&self) -> u32 {
            0
        }

        /// Reads the next samples into `out`; true when the stream ended.
        ///
        /// # Errors
        /// [`AudioError`] when decoding fails.
        pub fn read(&mut self, _out: &mut Vec<f32>) -> Result<bool, AudioError> {
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gain_fades_in_and_out_over_six_tenths_of_a_second() {
        let near = |left: f32, right: f32| (left - right).abs() < 1e-3;
        let mut gain = Gain::new();
        assert!(near(gain.level(), 0.0), "the sound starts silent");
        assert!(near(gain.step(0.3), 0.5), "half way after 300 ms");
        assert!(near(gain.step(0.3), 1.0), "full after 600 ms");
        assert!(near(gain.step(0.3), 1.0), "and no louder");
        gain.fade_out();
        assert!(near(gain.step(0.3), 0.5));
        assert!(near(gain.step(0.3), 0.0));
        assert!(near(gain.step(0.3), 0.0), "and no quieter");
        // A resume in the middle of a fade goes on from where the level is.
        gain.fade_in();
        assert!(near(gain.step(0.15), 0.25));
        gain.fade_out();
        assert!(near(gain.step(0.15), 0.0));
        // Many small steps (one per sample frame) end on the same level.
        let mut fine = Gain::new();
        for _ in 0..600 {
            fine.step(0.001);
        }
        assert!(near(fine.level(), 1.0));
        assert_eq!(FADE_MS, 600);
    }

    #[test]
    fn mute_starts_no_audio() {
        // Mute on (the default of a new config) starts no audio thread, whatever the medium is.
        assert!(!wants_audio(true, MediumKind::Video));
        assert!(!wants_audio(true, MediumKind::Gif));
        // A GIF has no sound.
        assert!(!wants_audio(false, MediumKind::Gif));
        assert!(wants_audio(false, MediumKind::Video));
    }
}

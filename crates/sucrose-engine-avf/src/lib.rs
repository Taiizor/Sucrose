//! The built-in video player of macOS (`NebulaLive`; D-006, 06-CONTEXT D-20 and D-57 (10)): AVFoundation's queue player
//! with an AVPlayerLayer in the view of the desktop surface, behind the same traits as the Media Foundation engine of
//! Windows. AVFoundation decodes and draws; no frame is copied to the CPU and no engine file is shipped.
//!
//! AVFoundation's player and item belong to the main thread, the thread of the desktop surface. So the engine handle
//! ([`engine::AvfEngine`]) only queues commands and reads what the player published ([`player::Published`]), and the pump
//! on the surface thread carries the commands out. The handle and the rules in [`player`] build and are tested on every
//! OS; the player itself is macOS only (D-002).

// Engine/FFI crate: allowed to opt out of the workspace `unsafe_code` lint (D-011); only the macOS code uses it.
#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

pub mod engine;
pub mod player;
pub mod refusal;

/// Whether this build contains the built-in video player of macOS (D-002).
pub const BUILT: bool = cfg!(target_os = "macos");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_macos_contains_the_avfoundation_player() {
        assert_eq!(BUILT, cfg!(target_os = "macos"));
    }
}

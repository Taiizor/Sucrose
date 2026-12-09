//! Built-in video player (D-10: `NebulaLive`; D-006): Media Foundation's media engine playing the theme's file in
//! frame-server mode (D-048, amended in 04-82): the media engine decodes and Sucrose draws every frame itself, with the
//! shared fit rectangles, on a child window of the desktop surface. It needs no engine file next to the executable, only
//! the codecs Windows has; a format Windows cannot decode is reported with a hint to install its Store extension or to
//! choose mpv (D-006).
//!
//! The media engine lives in a multithreaded COM apartment owned by a worker thread of its own, so the IPC and clock
//! threads reach it directly; its notifications only update the shared state of [`player::Events`]. Windows only
//! (D-002): macOS and Linux get their own OS engines later and report the built-in video player as not in this build.

// Engine/FFI crate: allowed to opt out of the workspace `unsafe_code` lint (D-011); only the Windows code uses it.
#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

pub mod engine;
pub mod frames;
pub mod output;
pub mod player;
pub mod vblank;

/// Whether this build contains the built-in video player: only Windows has Media Foundation (D-002).
pub const BUILT: bool = cfg!(windows);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_windows_contains_the_built_in_video_player() {
        assert_eq!(BUILT, cfg!(windows));
    }
}

//! Built-in GIF renderer (D-10: `VexanaLive` and `XavierLive`).
//!
//! The animation is decoded lazily on a thread of its own, one frame at a time and never the whole animation in memory
//! ([`decode`], pure and the same on every OS). The frames are shown in the desktop surface ([`present`]): on Windows
//! with Direct2D on a child window (with a GDI fallback where Direct2D cannot draw), on macOS in a Core Animation layer.
//! The thread that owns the surface drives them ([`engine`]). [`fit`] holds what the presenters draw of a frame.

// Engine/FFI crate: allowed to opt out of the workspace `unsafe_code` lint (D-011); only the presenter uses it.
#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

pub mod decode;
pub mod engine;
pub mod fit;
pub mod present;

/// Whether this build contains the built-in GIF renderer: Windows and macOS have a presenter (D-002).
pub const BUILT: bool = cfg!(any(windows, target_os = "macos"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_renderer_is_in_the_windows_and_the_macos_build() {
        assert_eq!(BUILT, cfg!(any(windows, target_os = "macos")));
    }
}

//! WKWebView, the macOS web view, as an engine for web wallpapers (D-14, 06-CONTEXT D-41 and D-57 (10)).
//!
//! The pages are the pages of the other web engines: they come from the shared web core (`sucrose-engine-web`) through
//! its reply planner and resolver, under `sucrose-wallpaper://sucrose.wallpaper.engine/` because WKWebView takes no
//! handler of its own for https. No port is opened. WebKit is part of macOS, so nothing is shipped or downloaded.
//!
//! Four private names of WebKit are used (06-CONTEXT D-65 (2), `.claude/rules/platform-ffi.md`). Three are messages
//! that are looked up before they are sent, `_simulateMouseMove:`, `_setScreenCaptureEnabled:` and
//! `_setMediaDevicesEnabled:`; the fourth is the delegate's method for a capture of the screen, which WebKit looks for.

// Engine/FFI crate: allowed to opt out of the workspace `unsafe_code` lint (D-011).
#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

pub mod engine;
pub mod host;
pub mod store;

/// Whether this build contains WKWebView: only macOS has it (D-002).
pub const BUILT: bool = cfg!(target_os = "macos");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_macos_contains_wkwebview() {
        assert_eq!(BUILT, cfg!(target_os = "macos"));
    }
}

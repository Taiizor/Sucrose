//! WKWebView on the surface thread: what an engine hands its host, and the host itself by OS. The host in
//! `host/macos.rs` lives on the main thread; on other systems a stub refuses to start (D-002).

use std::{path::PathBuf, sync::Arc};

use sucrose_engine_web::{js::PageCall, pages::YouTubeDocument};

/// Called on the main thread after every main-frame load, with its URL and HTTP status (200 for a page of the scheme
/// that was served, 0 when the load failed).
pub type LoadedHook = Arc<dyn Fn(&str, i32) + Send + Sync>;

/// Called on the main thread at the end of every main-frame load, before [`LoadedHook`], with the same values. The
/// scripts it returns run in that page in order (WAPI-01, WAPI-02).
pub type PageCallsHook = Arc<dyn Fn(&str, i32) -> Vec<PageCall> + Send + Sync>;

/// What the web view loads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// An address: of the scheme for a theme's own page and a generated page, the http or https address of a website.
    Address(String),
    /// Sucrose's own YouTube page, loaded as the answer to its https address (06-CONTEXT D-57 (4)).
    YouTube(YouTubeDocument),
}

/// What the host needs to start, besides the surface.
pub struct HostStart {
    /// The folders the scheme serves from, in order: the theme folder, then the generated content (D-14).
    pub roots: Vec<PathBuf>,
    /// The page of the wallpaper.
    pub page: Page,
    /// The scripts a page gets after every main-frame load: they run before `on_loaded`.
    pub page_calls: PageCallsHook,
    /// Called after every main-frame load.
    pub on_loaded: LoadedHook,
    /// A script that runs in every new document before the page's own scripts: the time base shim of a Web or Url page
    /// that is part of a theme group (D-04). `None` for a single wallpaper and for a generated page.
    pub document_start_script: Option<String>,
    /// The page volume script with the level the renderer starts at, for every new document and frame of a theme's own
    /// page (Web or Url); `None` for a generated page, which applies the volume itself.
    pub page_volume_shim: Option<String>,
}

/// Why WKWebView did not start.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// This build or system has no WKWebView.
    #[error("WKWebView is not available on this system")]
    Unsupported,
    /// The call did not come from the main thread, the only one that may use a view.
    #[error("WKWebView runs only on the process main thread")]
    NotMainThread,
    /// The handle names no view.
    #[error("there is no view for the web view to go into")]
    NoView,
    /// The address of the page cannot be read as a URL.
    #[error("the page address is not a URL")]
    Address,
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Host;

#[cfg(not(target_os = "macos"))]
pub use stub::Host;

#[cfg(not(target_os = "macos"))]
mod stub {
    use sucrose_platform::input::InputEvent;

    use super::{HostError, HostStart};

    /// The host of a system without WKWebView: it never starts, so nothing below is ever called.
    #[derive(Debug)]
    pub struct Host {}

    impl Host {
        /// Always refuses.
        ///
        /// # Errors
        /// [`HostError::Unsupported`].
        pub fn start(_wid: u64, _start: &HostStart) -> Result<Self, HostError> {
            Err(HostError::Unsupported)
        }

        /// No page to run a script in.
        pub fn execute_script(&self, _script: &str) {}

        /// No view to fit.
        pub fn fit(&self) {}

        /// No view to hide.
        pub fn hold(&self) {}

        /// No view to show again.
        pub fn release(&self) {}

        /// No page to hand input to.
        pub fn send_input(&self, _event: &InputEvent) {}

        /// Nothing to close.
        pub fn close(self) {}
    }
}

//! The rules of an Application wallpaper that need no OS call (TYPE-06, D-28, D-29, D-30): how the theme's `Arguments` reach the
//! exe, which window of the started program is embedded, and how that window is restyled. They live here, apart from the
//! Windows code that starts the exe and moves the window, so they run and are tested on every OS.

use std::time::Duration;

use crate::PlatformError;

/// Whether this build can start an exe and embed its window: only Windows can (D-002); everywhere else the embedder is
/// reported as not in this build.
pub const EMBED_BUILT: bool = cfg!(windows);

/// How long the renderer waits for the started program to show a window before it gives up (a launcher that never
/// opens its game, an exe that shows nothing).
pub const APP_WINDOW_TIMEOUT: Duration = Duration::from_secs(15);

/// How long the first plain window waits for a window of class `Engine` to show up beside it before the plain one is
/// embedded (the legacy waited 3 s and then looked for the class once; a window that is already of class `Engine` is
/// embedded at once).
pub const ENGINE_GRACE: Duration = Duration::from_secs(1);

/// The window class the legacy Aurora engine looks for first (`Event/Application.cs`).
pub const ENGINE_CLASS: &str = "Engine";

/// The text of the launcher button the legacy clicks when no `Engine` window shows.
pub const PLAY_BUTTON_TEXT: &str = "Play!";

/// The theme's `Arguments` as the one argument the exe receives, wrapped as the legacy `Processor.Parse` wraps it: a
/// quote is put in front unless the text already starts with one and another at the end unless it already ends with one,
/// so the whole text is one argument whatever spaces it has (D-30; the legacy never splits it). A missing or empty text
/// passes no argument at all.
#[must_use]
pub fn argument_tail(arguments: Option<&str>) -> Option<String> {
    let text = arguments.filter(|text| !text.is_empty())?;
    let mut wrapped = String::with_capacity(text.len() + 2);
    if !text.starts_with('"') {
        wrapped.push('"');
    }
    wrapped.push_str(text);
    if !text.ends_with('"') {
        wrapped.push('"');
    }
    Some(wrapped)
}

/// A window the started program (or one of its children) showed, as the choice sees it. The Windows code fills it from
/// the window tree; here it is plain data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCandidate {
    /// The window handle as a number.
    pub hwnd: u64,
    /// The process that owns the window.
    pub pid: u32,
    /// The window class.
    pub class: String,
    /// Whether the window is visible.
    pub visible: bool,
    /// Whether the window has an owner (a dialog or tool window of another window).
    pub owned: bool,
    /// Whether the window is a top-level window (not a child of another window).
    pub top_level: bool,
    /// The handle of a button with the text `Play!` the window holds, when it holds one.
    pub play_button: Option<u64>,
}

/// What to do about the windows seen so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Embed this window.
    Embed(u64),
    /// Click this `Play!` button (a message to the program's own button), then look again.
    ClickPlay(u64),
    /// Nothing to embed yet.
    Wait,
}

/// Which window of the started program to embed (D-29), from `candidates` in the order they were first shown. `tree` is
/// the program's process tree (the process it was started as and every process below it); `since_first` is how long ago the
/// first window that could be embedded was seen (zero before there is one).
///
/// Only a visible, top-level window without an owner that belongs to `tree` counts: a window of any other process is never
/// taken, even one of class `Engine`. Among those, a window of class `Engine` is embedded at once; else a window that holds a
/// `Play!` button is a launcher and the button is clicked; else the first one shown is embedded once `since_first` has reached
/// [`ENGINE_GRACE`], so that an `Engine` window that follows it closely still wins.
#[must_use]
pub fn choose(candidates: &[WindowCandidate], tree: &[u32], since_first: Duration) -> Choice {
    let mut eligible = candidates
        .iter()
        .filter(|window| window.visible && !window.owned && window.top_level && tree.contains(&window.pid));
    if let Some(engine) = eligible
        .clone()
        .find(|window| window.class.eq_ignore_ascii_case(ENGINE_CLASS))
    {
        return Choice::Embed(engine.hwnd);
    }
    if let Some(button) = eligible.clone().find_map(|window| window.play_button) {
        return Choice::ClickPlay(button);
    }
    match eligible.next() {
        Some(first) if since_first >= ENGINE_GRACE => Choice::Embed(first.hwnd),
        _ => Choice::Wait,
    }
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_MINIMIZE: u32 = 0x2000_0000;
const WS_MAXIMIZE: u32 = 0x0100_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_DLGFRAME: u32 = 0x0040_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;

/// The window style an embedded window gets: no caption, border, frame, system menu or popup, and a child of the surface.
/// The legacy mask removed `WS_EX_CLIENTEDGE` from this value too, where it has no meaning; here that flag belongs to
/// [`embedded_ex_style`].
#[must_use]
pub fn embedded_style(style: u32) -> u32 {
    let removed =
        WS_CAPTION | WS_THICKFRAME | WS_MINIMIZE | WS_MAXIMIZE | WS_SYSMENU | WS_DLGFRAME | WS_BORDER | WS_POPUP;
    (style & !removed) | WS_CHILD
}

/// The extended window style an embedded window gets: no client edge, window edge, modal frame or taskbar-button flag.
#[must_use]
pub fn embedded_ex_style(ex_style: u32) -> u32 {
    ex_style & !(WS_EX_CLIENTEDGE | WS_EX_WINDOWEDGE | WS_EX_DLGMODALFRAME | WS_EX_APPWINDOW)
}

/// A window of the started program, chosen to be embedded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppWindow {
    /// The window handle as a number.
    pub hwnd: u64,
    /// The process that owns the window.
    pub pid: u32,
    /// The window class.
    pub class: String,
}

/// Why no window of the started program could be embedded.
#[derive(Debug, thiserror::Error)]
pub enum AppWindowError {
    /// No window that could be embedded showed up within the time given.
    #[error("the program showed no window in time")]
    Timeout,
    /// The program and everything it started ended before a window showed up.
    #[error("the program ended before it showed a window")]
    Exited,
    /// An OS call failed, or the message loop was asked to quit while waiting.
    #[error(transparent)]
    Platform(#[from] PlatformError),
}

//! The end of the lock session, the fail-safe and the crash guard as a pure state machine (D-055, D-068), and the swap
//! bookkeeping of the lock screen images.
//!
//! No OS call and no `windows` type: this module compiles on every OS and every rule in it is proven by a unit test. The
//! worker in LogonUI (05-110) asks it two questions per tick: [`Session::observe`] (what is the window doing, and did a
//! timer run out?) and, when that said `Continue`, [`Session::tick`] with what the XAML work found. The answer is an
//! [`Action`]; [`Session::log_line`] gives the pinned log line of an action, so the clean-unlock checks of 05-114 and
//! 05-122 can tell a quiet end from a fail-safe.
//!
//! The S1 run (05-ROUND-F-S1-RECORD.md) showed the defect this fixes: at the unlock the lock screen's image elements are
//! gone before the window is, the next XAML call fails with `0x80004003`, and the spike's fail-safe then tried to restore
//! elements that no longer existed and wrote an error. Here such an error means "the images are gone" ([`Phase::Lost`]):
//! no restore call, no frame, and the session ends quietly when the window goes (or after 30 s).
//!
//! The swap part is derived in part from the spike (`exp/LockScreen/Sucrose.LockScreenSpike/src/hook.rs`) and, through it,
//! from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0, https://github.com/grn15RenS/lock-screen-live-wallpaper;
//! modified: ported from C++/Windhawk to Rust, generic over the element type so it runs on plain data in tests, and
//! with the forgotten-elements state of the unlock (D-19).

use sucrose_core::lock_screen::{Elements, EndKind, MAX_STRIKES};

/// Ticks per second of the frame loop.
pub const FRAME_RATE: u64 = 30;

/// The deepest XAML level the search visits.
pub const MAX_DEPTH: usize = 60;

/// The `x:Name` of the two lock screen images.
pub const TARGET_NAMES: [&str; 2] = ["LockLogonImage", "SwapLockLogonImage"];

/// How long the window may stay hidden before the session ends quietly ([ASSUMED], D-069).
pub const HIDDEN_END_MS: u64 = 2_000;

/// How long the images may stay gone before the session ends quietly ([ASSUMED], D-069).
pub const LOST_END_MS: u64 = 30_000;

/// How long the search may find nothing before the session stops (legacy section 4.3).
pub const GIVE_UP_MS: u64 = 30_000;

/// How long the first frame may take after the start (legacy section 4.3).
pub const FIRST_FRAME_MS: u64 = 30_000;

/// How long the password screen must be visible before it resets the crash guard ([ASSUMED], D-069).
pub const PASSWORD_RESET_MS: u64 = 1_000;

/// The time between two scans of the XAML tree.
pub const SCAN_INTERVAL_MS: u64 = 1_000;

/// `E_POINTER`: the element a call went to is gone (the HRESULT of the S1 run).
pub const E_POINTER: i32 = 0x8000_4003_u32.cast_signed();
/// `RO_E_CLOSED`: the WinRT object was closed.
pub const RO_E_CLOSED: i32 = 0x8000_0013_u32.cast_signed();
/// `RPC_E_DISCONNECTED`: the object's connection was cut.
pub const RPC_E_DISCONNECTED: i32 = 0x8001_0108_u32.cast_signed();
/// `RPC_E_SERVER_DIED_DNE`: the server of the object is gone.
pub const RPC_E_SERVER_DIED_DNE: i32 = 0x8001_0012_u32.cast_signed();
/// `CO_E_OBJNOTCONNECTED`: the object is no longer connected.
pub const CO_E_OBJNOTCONNECTED: i32 = 0x8004_01FD_u32.cast_signed();

/// The HRESULTs that say the lock screen's element is gone (the unlock), not that something failed.
pub const GONE_HRESULTS: [i32; 5] = [
    E_POINTER,
    RO_E_CLOSED,
    RPC_E_DISCONNECTED,
    RPC_E_SERVER_DIED_DNE,
    CO_E_OBJNOTCONNECTED,
];

/// True when `hresult` is one of [`GONE_HRESULTS`].
#[must_use]
pub fn is_gone_hresult(hresult: i32) -> bool {
    GONE_HRESULTS.contains(&hresult)
}

/// The start of the line that says the session ended quietly; the reason and a closing bracket follow.
pub const QUIET_END: &str = "hook: the lock session ended (";

/// The start of the line that says the lock screen images went away; the hexadecimal HRESULT and a closing bracket follow.
pub const IMAGES_AWAY: &str = "hook: the lock screen images went away (0x";

/// The starts of the lines only the fail-safe writes. A lock is clean only when its log holds none of them (05-114, 05-122).
pub const ERROR_VOCABULARY: [&str; 5] = [
    "hook: error ",
    "hook: restored ",
    "hook: could not restore ",
    "hook: session stopped (",
    "hook: panic",
];

/// A failed call on a XAML element, as the HRESULT it returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementError(pub i32);

impl std::fmt::Display for ElementError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:#010X}", self.0.cast_unsigned())
    }
}

impl std::error::Error for ElementError {}

/// A node of a tree to search: a name and its children (a XAML element, or plain data in tests).
pub trait TreeNode: Sized + Clone {
    /// The `x:Name` of the node (empty when it has none).
    fn name(&self) -> String;
    /// The direct children.
    fn children(&self) -> Vec<Self>;
}

fn search<N: TreeNode>(node: &N, depth: usize, names: &[&str], found: &mut [Option<N>]) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let name = node.name();
    if !name.is_empty() {
        for (slot, wanted) in found.iter_mut().zip(names) {
            if slot.is_none() && name == *wanted {
                *slot = Some(node.clone());
            }
        }
        if found.iter().all(Option::is_some) {
            return true;
        }
    }
    for child in node.children() {
        if search(&child, depth + 1, names, found) {
            return true;
        }
    }
    false
}

/// Depth-first search for the first node of each name; the result has one entry per name, in order. Nodes deeper than
/// [`MAX_DEPTH`] are not visited. When two nodes carry the same name the first in depth-first order wins, on every scan.
#[must_use]
pub fn find_named<N: TreeNode>(root: &N, names: &[&str]) -> Vec<Option<N>> {
    let mut found: Vec<Option<N>> = names.iter().map(|_| None).collect();
    search(root, 0, names, &mut found);
    found
}

/// One lock screen image as the swap logic sees it: the XAML `Image` inside LogonUI, plain data in the tests. Two elements
/// are equal when they are the same object (COM identity for XAML), and so are two sources.
pub trait ImageElement: Clone + PartialEq {
    /// What the image shows (`ImageSource` in XAML).
    type Source: Clone + PartialEq;
    /// How the image scales its source (`Stretch` in XAML).
    type Stretch: Copy;
    /// The current source; `None` when the image has none.
    ///
    /// # Errors
    /// The call failed (an HRESULT).
    fn source(&self) -> Result<Option<Self::Source>, ElementError>;
    /// Sets the source; `None` clears it.
    ///
    /// # Errors
    /// The call failed (an HRESULT).
    fn set_source(&self, source: Option<&Self::Source>) -> Result<(), ElementError>;
    /// The current stretch.
    ///
    /// # Errors
    /// The call failed (an HRESULT).
    fn stretch(&self) -> Result<Self::Stretch, ElementError>;
    /// Sets the stretch.
    ///
    /// # Errors
    /// The call failed (an HRESULT).
    fn set_stretch(&self, stretch: Self::Stretch) -> Result<(), ElementError>;
}

/// What `attach` did with one image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attach {
    /// Swapped for the first time.
    Attached,
    /// It still shows the frames: nothing changed.
    Kept,
    /// The same element showed another source (LogonUI set its own picture) and that source is the new original, or an
    /// element found again after the images went away still shows the frames and keeps the original from before.
    Reattached,
    /// A new element under the same name (LogonUI rebuilt it): the old one was restored if it still showed the frames,
    /// and the new one swapped.
    Replaced,
}

/// What one scan of the XAML tree did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scan {
    /// No root yet (LogonUI has not set the window or its content): a miss, tried again on a later scan.
    NoRoot,
    /// The tree was searched; what changed (images that still show the frames are not listed).
    Searched(Vec<(&'static str, Attach)>),
}

/// What the fail-safe did with one image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restore {
    /// It showed the frames: the original source and stretch are back.
    Restored,
    /// It showed something else (LogonUI set its own source since): left as it is.
    LeftAsSet,
    /// A restore call failed.
    Failed,
}

/// One swapped image: the element (gone after the images went away) and what it showed before.
struct Swapped<I: ImageElement> {
    name: &'static str,
    image: Option<I>,
    original: Option<I::Source>,
    stretch: I::Stretch,
}

impl<I: ImageElement> Swapped<I> {
    /// Puts the original back while the image still shows `ours` (or when its source cannot be read: the frames must not
    /// stay); a source LogonUI set since is left alone. An element that was forgotten is not touched at all.
    fn restore(&self, ours: &I::Source) -> Option<Restore> {
        let image = self.image.as_ref()?;
        let shows_ours = match image.source() {
            Ok(current) => current.as_ref() == Some(ours),
            Err(_) => true,
        };
        if !shows_ours {
            return Some(Restore::LeftAsSet);
        }
        let source = image.set_source(self.original.as_ref());
        let stretch = image.set_stretch(self.stretch);
        Some(if source.is_ok() && stretch.is_ok() {
            Restore::Restored
        } else {
            Restore::Failed
        })
    }
}

/// The images that have been swapped: what the fail-safe puts back.
pub struct Swaps<I: ImageElement> {
    entries: Vec<Swapped<I>>,
}

impl<I: ImageElement> Default for Swaps<I> {
    fn default() -> Self {
        Self::new()
    }
}

impl<I: ImageElement> Swaps<I> {
    /// No swaps yet.
    #[must_use]
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    /// True when an image named `name` was swapped (also when its element was forgotten since).
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.name == name)
    }

    /// True when at least one image was swapped.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Drops every element reference without calling anything on it (the images went away): each name keeps its original
    /// source and stretch, so an element found again that still shows the frames is swapped again with that original.
    pub fn forget_elements(&mut self) {
        for entry in &mut self.entries {
            entry.image = None;
        }
    }

    /// Makes `image` show `ours`, scaled with `fill`, unless it already does. A source that is not `ours` becomes the
    /// original to restore (on the same element the stretch from before the first swap is kept). The swap is recorded before
    /// the element changes, so a call that fails half-way still leaves the fail-safe the original to put back; a source
    /// that does not stick is an error.
    ///
    /// # Errors
    /// A call on the element failed (its HRESULT).
    pub fn attach(
        &mut self,
        name: &'static str,
        image: I,
        ours: &I::Source,
        fill: I::Stretch,
    ) -> Result<Attach, ElementError> {
        let current = image.source()?;
        let mut outcome = Attach::Attached;
        let mut original = current.clone();
        let mut kept_stretch = None;
        if let Some(position) = self.entries.iter().position(|entry| entry.name == name) {
            let entry = &self.entries[position];
            match &entry.image {
                Some(known) if *known == image => {
                    if current.as_ref() == Some(ours) {
                        return Ok(Attach::Kept);
                    }
                    kept_stretch = Some(entry.stretch);
                    outcome = Attach::Reattached;
                }
                Some(_) => {
                    entry.restore(ours);
                    outcome = Attach::Replaced;
                }
                None if current.as_ref() == Some(ours) => {
                    original = entry.original.clone();
                    kept_stretch = Some(entry.stretch);
                    outcome = Attach::Reattached;
                }
                None => outcome = Attach::Replaced,
            }
            self.entries.remove(position);
        }
        let stretch = match kept_stretch {
            Some(stretch) => stretch,
            None => image.stretch()?,
        };
        self.entries.push(Swapped {
            name,
            image: Some(image.clone()),
            original,
            stretch,
        });
        image.set_source(Some(ours))?;
        if image.source()?.as_ref() != Some(ours) {
            return Err(ElementError(0x8000_4005_u32.cast_signed()));
        }
        image.set_stretch(fill)?;
        Ok(outcome)
    }

    /// Searches `root` for the target images and makes each one found show `ours` (see [`Self::attach`]); `image_of`
    /// turns a found node into its image. A missing root is a miss, not an error; so is a missing image.
    ///
    /// # Errors
    /// A call on an element failed (its HRESULT).
    pub fn scan<N: TreeNode>(
        &mut self,
        root: Option<&N>,
        image_of: impl Fn(&N) -> Result<I, ElementError>,
        ours: &I::Source,
        fill: I::Stretch,
    ) -> Result<Scan, ElementError> {
        let Some(root) = root else {
            return Ok(Scan::NoRoot);
        };
        let mut changed = Vec::new();
        for (name, node) in TARGET_NAMES.iter().zip(find_named(root, &TARGET_NAMES)) {
            let Some(node) = node else { continue };
            let outcome = self.attach(name, image_of(&node)?, ours, fill)?;
            if outcome != Attach::Kept {
                changed.push((*name, outcome));
            }
        }
        Ok(Scan::Searched(changed))
    }

    /// Puts back, newest first, every image that still shows `ours` and has an element; returns what happened to each.
    /// Forgotten elements are skipped: nothing is called on them. Nothing is restored twice.
    pub fn restore_all(&mut self, ours: &I::Source) -> Vec<(&'static str, Restore)> {
        self.entries
            .drain(..)
            .rev()
            .filter_map(|entry| entry.restore(ours).map(|restore| (entry.name, restore)))
            .collect()
    }
}

/// What the lock window is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    /// The LogonUI window no longer exists.
    Gone,
    /// It exists but is not visible.
    Hidden,
    /// It exists and is visible.
    Visible,
}

/// What a tick's work found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickOutcome {
    /// The XAML tree was scanned: how many of the images were found, and whether the password screen is visible.
    Scanned {
        /// The number of images found (0 to 2).
        found: usize,
        /// True while the password screen is visible.
        password_screen: bool,
    },
    /// A frame was written to the images.
    FrameShown,
    /// A XAML or image call failed with this HRESULT.
    Error(i32),
    /// The tick panicked.
    Panic,
    /// The decoder failed.
    DecoderFailed,
}

/// Why the session ended quietly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    /// The LogonUI window is gone.
    WindowGone,
    /// The window stayed hidden.
    WindowHidden,
    /// The images stayed gone.
    ImagesGone,
}

impl EndReason {
    /// The text of the quiet end line.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::WindowGone => "window gone",
            Self::WindowHidden => "window hidden",
            Self::ImagesGone => "images gone",
        }
    }
}

/// Why the fail-safe stopped the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailReason {
    /// A XAML or image call failed with this HRESULT, and it did not mean "gone".
    Error(i32),
    /// The tick panicked.
    Panic,
    /// The decoder failed.
    Decoder,
    /// No frame was shown 30 s after the start.
    NoFrame,
    /// No image was found within 30 s.
    NothingFound,
}

impl FailReason {
    /// The word in the `hook: session stopped (...)` and restore lines.
    #[must_use]
    pub const fn why(self) -> &'static str {
        match self {
            Self::Error(_) => "error",
            Self::Panic => "panic",
            Self::Decoder => "decoder",
            Self::NoFrame => "no first frame",
            Self::NothingFound => "not found",
        }
    }
}

/// Where a session is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Not started.
    Idle,
    /// Running, no image found yet.
    Searching,
    /// Running, the images are swapped.
    Showing,
    /// The images went away (the unlock): no XAML call, no frame, no restore.
    Lost {
        /// When they went away.
        since_ms: u64,
    },
    /// The window is hidden: no XAML call, no frame.
    Suspended {
        /// Since when.
        since_ms: u64,
    },
    /// Ended quietly.
    Ended(EndReason),
    /// Stopped by the fail-safe, for good.
    Stopped(FailReason),
    /// The crash guard kept the session from starting.
    Inert,
}

/// What the worker does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Go on with the tick's XAML work.
    Continue,
    /// Make no XAML call and write no frame this tick.
    SkipXaml,
    /// The images went away with this HRESULT: drop the element references (`Swaps::forget_elements`), no restore call,
    /// no frame, and go on watching the window.
    ImagesAway(i32),
    /// The session ended quietly: stop for good, no XAML call, no restore.
    EndQuietly(EndReason),
    /// The fail-safe: restore every image that still shows the frames (`Swaps::restore_all`), newest first, and stop for
    /// good.
    FailSafe(FailReason),
}

/// What the crash guard decided at the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardDecision {
    /// Two or more strikes: the DLL stays inert until the next Apply.
    Inert,
    /// The session starts with this many strikes (the new one included).
    Start {
        /// The strikes to write to the guard file.
        strikes: u8,
    },
}

/// The state machine of one lock session.
#[derive(Debug)]
pub struct Session {
    phase: Phase,
    resume_to: Phase,
    started_ms: Option<u64>,
    last_scan_ms: Option<u64>,
    resume_scan: bool,
    password_since_ms: Option<u64>,
    first_frame_shown: bool,
    elements_found: bool,
    strikes: u8,
    strike_change: Option<u8>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// A session that has not started (call [`Self::guard`] first).
    #[must_use]
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            resume_to: Phase::Idle,
            started_ms: None,
            last_scan_ms: None,
            resume_scan: false,
            password_since_ms: None,
            first_frame_shown: false,
            elements_found: false,
            strikes: 0,
            strike_change: None,
        }
    }

    /// The current phase.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The strikes now (the guard file holds this after the last [`Self::take_strike_change`]).
    #[must_use]
    pub fn strikes(&self) -> u8 {
        self.strikes
    }

    /// The new strike count when it changed since the last call (to write to the guard file), once.
    pub fn take_strike_change(&mut self) -> Option<u8> {
        self.strike_change.take()
    }

    /// True once a frame was shown in this session.
    #[must_use]
    pub fn first_frame_shown(&self) -> bool {
        self.first_frame_shown
    }

    /// True when the session ended, was stopped or never started (the worker stops its loop).
    #[must_use]
    pub fn is_finished(&self) -> bool {
        matches!(self.phase, Phase::Ended(_) | Phase::Stopped(_) | Phase::Inert)
    }

    /// What the status file says about the elements, once known: the crash guard, nothing found, or found.
    #[must_use]
    pub fn elements(&self) -> Option<Elements> {
        if self.phase == Phase::Inert {
            Some(Elements::CrashGuard)
        } else if self.phase == Phase::Stopped(FailReason::NothingFound) {
            Some(Elements::NotFound)
        } else if self.elements_found {
            Some(Elements::Found)
        } else {
            None
        }
    }

    /// How the session ended, once it did. The images going away is the quiet end at once ([`Phase::Lost`], also while the
    /// window is hidden after it): at the unlock LogonUI ends its process a moment later, before the window goes or
    /// [`LOST_END_MS`] runs out, so the status says it when the log does. Images found again withdraw it.
    #[must_use]
    pub fn end_kind(&self) -> Option<EndKind> {
        match self.phase {
            Phase::Ended(_) | Phase::Lost { .. } => Some(EndKind::Quiet),
            Phase::Suspended { .. } if matches!(self.resume_to, Phase::Lost { .. }) => Some(EndKind::Quiet),
            Phase::Stopped(_) => Some(EndKind::FailSafe),
            _ => None,
        }
    }

    /// The crash guard at the start: with `strikes` from the guard file at [`MAX_STRIKES`] or more the session stays
    /// inert; otherwise it adds a strike (see [`Self::take_strike_change`]) and starts searching. Only the first call acts.
    pub fn guard(&mut self, strikes: u8) -> GuardDecision {
        if self.phase != Phase::Idle {
            return if self.phase == Phase::Inert {
                GuardDecision::Inert
            } else {
                GuardDecision::Start { strikes: self.strikes }
            };
        }
        self.strikes = strikes;
        if strikes >= MAX_STRIKES {
            self.phase = Phase::Inert;
            return GuardDecision::Inert;
        }
        let next = strikes.saturating_add(1);
        self.phase = Phase::Searching;
        self.set_strikes(next);
        GuardDecision::Start { strikes: next }
    }

    /// The first question of a tick: what the window and the timers say. `Continue` means the XAML work may run;
    /// `SkipXaml` means it must not (hidden, or the session is over); the other actions end the session.
    pub fn observe(&mut self, window: WindowState, now_ms: u64) -> Action {
        if !matches!(
            self.phase,
            Phase::Searching | Phase::Showing | Phase::Lost { .. } | Phase::Suspended { .. }
        ) {
            return Action::SkipXaml;
        }
        let started = *self.started_ms.get_or_insert(now_ms);
        match window {
            WindowState::Gone => return self.end(EndReason::WindowGone),
            WindowState::Hidden => {
                if let Phase::Suspended { since_ms } = self.phase {
                    if now_ms.saturating_sub(since_ms) >= HIDDEN_END_MS {
                        return self.end(EndReason::WindowHidden);
                    }
                } else {
                    self.resume_to = self.phase;
                    self.phase = Phase::Suspended { since_ms: now_ms };
                }
                return Action::SkipXaml;
            }
            WindowState::Visible => {}
        }
        if matches!(self.phase, Phase::Suspended { .. }) {
            self.phase = self.resume_to;
            self.resume_scan = true;
        }
        let elapsed = now_ms.saturating_sub(started);
        match self.phase {
            Phase::Searching if elapsed >= GIVE_UP_MS => self.fail(FailReason::NothingFound),
            Phase::Showing if !self.first_frame_shown && elapsed >= FIRST_FRAME_MS => self.fail(FailReason::NoFrame),
            Phase::Lost { since_ms } if now_ms.saturating_sub(since_ms) >= LOST_END_MS => {
                self.end(EndReason::ImagesGone)
            }
            _ => Action::Continue,
        }
    }

    /// True when this tick should scan the XAML tree: once a second, and at once when the window was shown again.
    #[must_use]
    pub fn wants_scan(&self, now_ms: u64) -> bool {
        matches!(self.phase, Phase::Searching | Phase::Showing | Phase::Lost { .. })
            && (self.resume_scan
                || self
                    .last_scan_ms
                    .is_none_or(|last| now_ms.saturating_sub(last) >= SCAN_INTERVAL_MS))
    }

    /// The second question of a tick: what the XAML work found.
    pub fn tick(&mut self, outcome: TickOutcome, now_ms: u64) -> Action {
        if !matches!(self.phase, Phase::Searching | Phase::Showing | Phase::Lost { .. }) {
            return Action::SkipXaml;
        }
        match outcome {
            TickOutcome::Scanned { found, password_screen } => {
                self.last_scan_ms = Some(now_ms);
                self.resume_scan = false;
                self.watch_password_screen(password_screen, now_ms);
                if found > 0 {
                    self.elements_found = true;
                    if matches!(self.phase, Phase::Searching | Phase::Lost { .. }) {
                        self.phase = Phase::Showing;
                    }
                }
                Action::Continue
            }
            TickOutcome::FrameShown => {
                if self.phase == Phase::Showing {
                    self.first_frame_shown = true;
                }
                Action::Continue
            }
            TickOutcome::Error(hresult) if is_gone_hresult(hresult) => {
                if matches!(self.phase, Phase::Lost { .. }) {
                    return Action::Continue;
                }
                self.phase = Phase::Lost { since_ms: now_ms };
                if self.first_frame_shown {
                    self.set_strikes(0);
                }
                Action::ImagesAway(hresult)
            }
            TickOutcome::Error(hresult) => self.fail(FailReason::Error(hresult)),
            TickOutcome::Panic => self.fail(FailReason::Panic),
            TickOutcome::DecoderFailed => self.fail(FailReason::Decoder),
        }
    }

    /// The log line of an action, if it has one: the pinned vocabulary of [`QUIET_END`], [`IMAGES_AWAY`] and
    /// [`ERROR_VOCABULARY`]. Only [`Action::FailSafe`] gives a line that starts with an [`ERROR_VOCABULARY`] entry.
    #[must_use]
    pub fn log_line(action: &Action) -> Option<String> {
        match action {
            Action::Continue | Action::SkipXaml => None,
            Action::ImagesAway(hresult) => Some(format!("{IMAGES_AWAY}{:08X})", hresult.cast_unsigned())),
            Action::EndQuietly(reason) => Some(format!("{QUIET_END}{})", reason.text())),
            Action::FailSafe(reason) => Some(match reason {
                FailReason::Error(hresult) => format!("hook: error {:#010X}", hresult.cast_unsigned()),
                FailReason::Panic => "hook: panic in the tick".to_owned(),
                FailReason::Decoder => "hook: error the decoder failed".to_owned(),
                FailReason::NoFrame => "hook: error no first frame within 30 s".to_owned(),
                FailReason::NothingFound => "hook: error no lock screen image found within 30 s".to_owned(),
            }),
        }
    }

    /// The line the fail-safe writes for one image it handled (`None` when the image was left as LogonUI set it).
    #[must_use]
    pub fn restore_line(name: &str, restore: Restore, why: FailReason) -> Option<String> {
        match restore {
            Restore::Restored => Some(format!("hook: restored {name} ({})", why.why())),
            Restore::Failed => Some(format!("hook: could not restore {name} ({})", why.why())),
            Restore::LeftAsSet => None,
        }
    }

    /// The last line of a fail-safe stop.
    #[must_use]
    pub fn stopped_line(why: FailReason) -> String {
        format!("hook: session stopped ({})", why.why())
    }

    fn end(&mut self, reason: EndReason) -> Action {
        self.phase = Phase::Ended(reason);
        self.set_strikes(0);
        Action::EndQuietly(reason)
    }

    fn fail(&mut self, reason: FailReason) -> Action {
        self.phase = Phase::Stopped(reason);
        Action::FailSafe(reason)
    }

    fn set_strikes(&mut self, strikes: u8) {
        if self.strikes != strikes {
            self.strikes = strikes;
            self.strike_change = Some(strikes);
        }
    }

    fn watch_password_screen(&mut self, visible: bool, now_ms: u64) {
        if !visible {
            self.password_since_ms = None;
            return;
        }
        let since = *self.password_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= PASSWORD_RESET_MS {
            self.set_strikes(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    const E_FAIL: i32 = 0x8000_4005_u32.cast_signed();

    /// A fake XAML tree: names and children as plain data.
    #[derive(Clone)]
    struct Fake {
        name: &'static str,
        children: Vec<Fake>,
        image: Option<FakeImage>,
    }

    impl TreeNode for Fake {
        fn name(&self) -> String {
            self.name.to_owned()
        }
        fn children(&self) -> Vec<Self> {
            self.children.clone()
        }
    }

    fn node(name: &'static str, children: Vec<Fake>) -> Fake {
        Fake {
            name,
            children,
            image: None,
        }
    }

    fn image_node(name: &'static str, image: &FakeImage) -> Fake {
        Fake {
            name,
            children: Vec::new(),
            image: Some(image.clone()),
        }
    }

    fn image_of(node: &Fake) -> Result<FakeImage, ElementError> {
        node.image.clone().ok_or(ElementError(E_FAIL))
    }

    /// A fake image: its source and stretch as plain numbers, switches that make a call fail or not stick, and a count of
    /// the calls made on it. Two handles are equal when they share the state (the same element).
    #[derive(Clone, Default)]
    struct FakeImage(Rc<FakeState>);

    impl PartialEq for FakeImage {
        fn eq(&self, other: &Self) -> bool {
            Rc::ptr_eq(&self.0, &other.0)
        }
    }

    #[derive(Default)]
    struct FakeState {
        source: Cell<Option<u32>>,
        stretch: Cell<u8>,
        refuse_stretch: Cell<bool>,
        ignore_source: Cell<bool>,
        calls: Cell<u32>,
    }

    impl FakeImage {
        fn showing(source: Option<u32>, stretch: u8) -> Self {
            let image = Self::default();
            image.0.source.set(source);
            image.0.stretch.set(stretch);
            image
        }

        fn now(&self) -> (Option<u32>, u8) {
            (self.0.source.get(), self.0.stretch.get())
        }

        fn calls(&self) -> u32 {
            self.0.calls.get()
        }

        fn touch(&self) {
            self.0.calls.set(self.0.calls.get() + 1);
        }
    }

    impl ImageElement for FakeImage {
        type Source = u32;
        type Stretch = u8;

        fn source(&self) -> Result<Option<u32>, ElementError> {
            self.touch();
            Ok(self.0.source.get())
        }

        fn set_source(&self, source: Option<&u32>) -> Result<(), ElementError> {
            self.touch();
            if !self.0.ignore_source.get() {
                self.0.source.set(source.copied());
            }
            Ok(())
        }

        fn stretch(&self) -> Result<u8, ElementError> {
            self.touch();
            Ok(self.0.stretch.get())
        }

        fn set_stretch(&self, stretch: u8) -> Result<(), ElementError> {
            self.touch();
            if self.0.refuse_stretch.get() {
                return Err(ElementError(E_FAIL));
            }
            self.0.stretch.set(stretch);
            Ok(())
        }
    }

    /// The bitmap of the frames and the stretch that shows it, as the fake's plain numbers.
    const OURS: u32 = 99;
    const FILL: u8 = 3;
    const LOCK: &str = "LockLogonImage";
    const SWAP: &str = "SwapLockLogonImage";

    fn started() -> Session {
        let mut session = Session::new();
        assert_eq!(session.guard(0), GuardDecision::Start { strikes: 1 });
        session
    }

    fn scanned(found: usize) -> TickOutcome {
        TickOutcome::Scanned {
            found,
            password_screen: false,
        }
    }

    /// Two fake images in a tree, swapped by a first scan, with a session that has scanned them.
    fn showing() -> (Session, Swaps<FakeImage>, Fake, FakeImage, FakeImage) {
        let lock = FakeImage::showing(Some(7), 1);
        let swap = FakeImage::showing(Some(8), 2);
        let tree = node(
            "root",
            vec![image_node(LOCK, &lock), node("x", vec![image_node(SWAP, &swap)])],
        );
        let mut session = started();
        let mut swaps = Swaps::new();
        assert_eq!(session.observe(WindowState::Visible, 0), Action::Continue);
        assert!(session.wants_scan(0));
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL),
            Ok(Scan::Searched(vec![(LOCK, Attach::Attached), (SWAP, Attach::Attached)]))
        );
        assert_eq!(session.tick(scanned(2), 0), Action::Continue);
        (session, swaps, tree, lock, swap)
    }

    /// Frames at 30 per second from `from_ms` for `count` ticks; returns the time of the last one.
    fn frames(session: &mut Session, from_ms: u64, count: u64) -> u64 {
        let mut now = from_ms;
        for _ in 0..count {
            now += 1000 / FRAME_RATE;
            assert_eq!(session.observe(WindowState::Visible, now), Action::Continue);
            assert_eq!(session.tick(TickOutcome::FrameShown, now), Action::Continue);
        }
        now
    }

    fn starts_with_any(line: &str, starts: &[&str]) -> bool {
        starts.iter().any(|start| line.starts_with(start))
    }

    #[test]
    fn the_five_gone_class_codes_are_recognised_and_only_those() {
        assert_eq!(E_POINTER, 0x8000_4003_u32.cast_signed());
        assert_eq!(RO_E_CLOSED, 0x8000_0013_u32.cast_signed());
        assert_eq!(RPC_E_DISCONNECTED, 0x8001_0108_u32.cast_signed());
        assert_eq!(RPC_E_SERVER_DIED_DNE, 0x8001_0012_u32.cast_signed());
        assert_eq!(CO_E_OBJNOTCONNECTED, 0x8004_01FD_u32.cast_signed());
        for code in [
            E_POINTER,
            RO_E_CLOSED,
            RPC_E_DISCONNECTED,
            RPC_E_SERVER_DIED_DNE,
            CO_E_OBJNOTCONNECTED,
        ] {
            assert!(is_gone_hresult(code), "{code:#x}");
        }
        for code in [0, E_FAIL, 0x8007_0057_u32.cast_signed(), 1] {
            assert!(!is_gone_hresult(code), "{code:#x}");
        }
        assert_eq!(GONE_HRESULTS.len(), 5);
    }

    #[test]
    fn the_s1_unlock_sequence_ends_quietly_without_a_restore() {
        // The S1 log: both images swapped, frames at 30 fps, then at the unlock a tick error 0x80004003 while the window
        // still existed, then the window gone.
        let (mut session, mut swaps, _tree, lock, swap) = showing();
        let mut lines = Vec::new();
        let end_of_frames = frames(&mut session, 0, 150);
        assert!(session.first_frame_shown());
        let calls_before = (lock.calls(), swap.calls());

        assert_eq!(
            session.observe(WindowState::Visible, end_of_frames + 33),
            Action::Continue
        );
        let away = session.tick(TickOutcome::Error(E_POINTER), end_of_frames + 33);
        assert_eq!(away, Action::ImagesAway(E_POINTER));
        lines.extend(Session::log_line(&away));
        swaps.forget_elements();

        // Frames stop: the worker sees a Lost session and makes no frame call; the window is still there for a moment.
        assert_eq!(
            session.observe(WindowState::Visible, end_of_frames + 66),
            Action::Continue
        );
        assert!(matches!(session.phase(), Phase::Lost { .. }));
        let ended = session.observe(WindowState::Gone, end_of_frames + 99);
        assert_eq!(ended, Action::EndQuietly(EndReason::WindowGone));
        lines.extend(Session::log_line(&ended));

        assert!(swaps.restore_all(&OURS).is_empty(), "no restore request");
        assert_eq!(
            (lock.calls(), swap.calls()),
            calls_before,
            "no call on the gone elements"
        );
        assert_eq!(session.phase(), Phase::Ended(EndReason::WindowGone));
        assert_eq!(session.end_kind(), Some(EndKind::Quiet));
        assert_eq!(
            lines,
            [
                "hook: the lock screen images went away (0x80004003)".to_owned(),
                "hook: the lock session ended (window gone)".to_owned()
            ]
        );
        assert!(
            lines.iter().all(|line| !starts_with_any(line, &ERROR_VOCABULARY)),
            "no error line"
        );
        assert!(
            lines
                .iter()
                .any(|line| starts_with_any(line, &[QUIET_END, IMAGES_AWAY]))
        );
    }

    #[test]
    fn a_gone_window_ends_the_session_without_any_xaml_call() {
        for phase_setup in 0..3 {
            let (mut session, mut swaps, _tree, lock, swap) = showing();
            if phase_setup == 1 {
                frames(&mut session, 0, 3);
            }
            if phase_setup == 2 {
                assert_eq!(
                    session.tick(TickOutcome::Error(E_POINTER), 100),
                    Action::ImagesAway(E_POINTER)
                );
                swaps.forget_elements();
            }
            let calls = (lock.calls(), swap.calls());
            assert_eq!(
                session.observe(WindowState::Gone, 200),
                Action::EndQuietly(EndReason::WindowGone)
            );
            assert_eq!(
                session.observe(WindowState::Visible, 233),
                Action::SkipXaml,
                "nothing after the end"
            );
            assert_eq!(session.tick(TickOutcome::FrameShown, 233), Action::SkipXaml);
            assert!(!session.wants_scan(5_000));
            assert_eq!((lock.calls(), swap.calls()), calls);
            if phase_setup == 2 {
                assert!(swaps.restore_all(&OURS).is_empty());
            }
        }
        let mut searching = started();
        assert_eq!(
            searching.observe(WindowState::Gone, 0),
            Action::EndQuietly(EndReason::WindowGone),
            "also before anything was found"
        );
        assert!(searching.is_finished());
    }

    #[test]
    fn a_hidden_window_suspends_frames_and_ends_after_two_seconds() {
        let (mut session, _swaps, _tree, _lock, _swap) = showing();
        let now = frames(&mut session, 0, 3);
        assert_eq!(session.observe(WindowState::Hidden, now + 33), Action::SkipXaml);
        assert!(matches!(session.phase(), Phase::Suspended { .. }));
        assert_eq!(
            session.tick(TickOutcome::FrameShown, now + 40),
            Action::SkipXaml,
            "no frame while hidden"
        );
        assert_eq!(
            session.observe(WindowState::Hidden, now + 33 + HIDDEN_END_MS - 1),
            Action::SkipXaml
        );
        assert_eq!(
            session.observe(WindowState::Hidden, now + 33 + HIDDEN_END_MS),
            Action::EndQuietly(EndReason::WindowHidden)
        );
        assert_eq!(
            Session::log_line(&Action::EndQuietly(EndReason::WindowHidden)).as_deref(),
            Some("hook: the lock session ended (window hidden)")
        );
        assert_eq!(session.phase(), Phase::Ended(EndReason::WindowHidden));
    }

    #[test]
    fn a_window_shown_again_resumes_with_a_scan() {
        let (mut session, _swaps, _tree, _lock, _swap) = showing();
        let now = frames(&mut session, 0, 3);
        assert!(!session.wants_scan(now), "a scan ran a moment ago");
        assert_eq!(session.observe(WindowState::Hidden, now + 33), Action::SkipXaml);
        assert!(!session.wants_scan(now + 33), "not while hidden");
        assert_eq!(session.observe(WindowState::Visible, now + 500), Action::Continue);
        assert_eq!(session.phase(), Phase::Showing, "back where it was");
        assert!(session.wants_scan(now + 500), "the next tick scans");
        assert_eq!(session.tick(scanned(2), now + 500), Action::Continue);
        assert!(!session.wants_scan(now + 533));
        assert!(session.wants_scan(now + 500 + SCAN_INTERVAL_MS));
    }

    #[test]
    fn images_that_went_away_and_never_came_back_end_quietly_after_thirty_seconds() {
        let (mut session, mut swaps, _tree, lock, swap) = showing();
        let now = frames(&mut session, 0, 5);
        let away = session.tick(TickOutcome::Error(RO_E_CLOSED), now);
        assert_eq!(away, Action::ImagesAway(RO_E_CLOSED));
        swaps.forget_elements();
        let calls = (lock.calls(), swap.calls());
        assert_eq!(
            session.tick(TickOutcome::Error(RO_E_CLOSED), now + 33),
            Action::Continue,
            "logged once"
        );
        assert_eq!(
            session.observe(WindowState::Visible, now + LOST_END_MS - 1),
            Action::Continue
        );
        assert_eq!(
            session.observe(WindowState::Visible, now + LOST_END_MS),
            Action::EndQuietly(EndReason::ImagesGone)
        );
        assert_eq!(
            Session::log_line(&Action::EndQuietly(EndReason::ImagesGone)).as_deref(),
            Some("hook: the lock session ended (images gone)")
        );
        assert!(swaps.restore_all(&OURS).is_empty());
        assert_eq!((lock.calls(), swap.calls()), calls, "no call on the gone elements");
        assert_eq!(session.elements(), Some(Elements::Found));
    }

    #[test]
    fn images_that_came_back_are_swapped_again_with_the_kept_original() {
        let (mut session, mut swaps, tree, lock, swap) = showing();
        let now = frames(&mut session, 0, 5);
        assert_eq!(
            session.tick(TickOutcome::Error(E_POINTER), now),
            Action::ImagesAway(E_POINTER)
        );
        swaps.forget_elements();
        assert!(swaps.has(LOCK) && swaps.any(), "the originals are kept");
        // The same elements are found again and still show the frames: swapped again, with the original from before.
        let later = now + 1_000;
        assert_eq!(session.observe(WindowState::Visible, later), Action::Continue);
        assert!(session.wants_scan(later));
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL),
            Ok(Scan::Searched(vec![
                (LOCK, Attach::Reattached),
                (SWAP, Attach::Reattached)
            ]))
        );
        assert_eq!(session.tick(scanned(2), later), Action::Continue);
        assert_eq!(session.phase(), Phase::Showing);
        assert_eq!(
            swaps.restore_all(&OURS),
            vec![(SWAP, Restore::Restored), (LOCK, Restore::Restored)]
        );
        assert_eq!(lock.now(), (Some(7), 1), "never Sucrose's own bitmap as the original");
        assert_eq!(swap.now(), (Some(8), 2));
    }

    #[test]
    fn a_rebuilt_element_after_the_images_went_away_keeps_its_own_source() {
        let old = FakeImage::showing(Some(7), 1);
        let new = FakeImage::showing(Some(8), 2);
        let mut swaps = Swaps::new();
        swaps.attach(LOCK, old.clone(), &OURS, FILL).expect("attach");
        swaps.forget_elements();
        assert_eq!(swaps.attach(LOCK, new.clone(), &OURS, FILL), Ok(Attach::Replaced));
        assert_eq!(swaps.restore_all(&OURS), vec![(LOCK, Restore::Restored)]);
        assert_eq!(new.now(), (Some(8), 2), "the new element got its own picture back");
        assert_eq!(old.now(), (Some(OURS), FILL), "the forgotten element was never touched");
    }

    #[test]
    fn any_other_xaml_error_restores_and_stops_while_the_window_is_visible() {
        let (mut session, mut swaps, _tree, lock, swap) = showing();
        let now = frames(&mut session, 0, 5);
        let action = session.tick(TickOutcome::Error(E_FAIL), now);
        assert_eq!(action, Action::FailSafe(FailReason::Error(E_FAIL)));
        assert_eq!(Session::log_line(&action).as_deref(), Some("hook: error 0x80004005"));
        assert_eq!(
            swaps.restore_all(&OURS),
            vec![(SWAP, Restore::Restored), (LOCK, Restore::Restored)],
            "newest first"
        );
        assert_eq!((lock.now(), swap.now()), ((Some(7), 1), (Some(8), 2)));
        assert_eq!(session.phase(), Phase::Stopped(FailReason::Error(E_FAIL)));
        assert_eq!(session.end_kind(), Some(EndKind::FailSafe));
        assert_eq!(
            session.observe(WindowState::Visible, now + 33),
            Action::SkipXaml,
            "stopped for good"
        );
        assert_eq!(
            Session::restore_line(SWAP, Restore::Restored, FailReason::Error(E_FAIL)).as_deref(),
            Some("hook: restored SwapLockLogonImage (error)")
        );
        assert_eq!(
            Session::restore_line(LOCK, Restore::Failed, FailReason::Error(E_FAIL)).as_deref(),
            Some("hook: could not restore LockLogonImage (error)")
        );
        assert_eq!(Session::restore_line(LOCK, Restore::LeftAsSet, FailReason::Panic), None);
        assert_eq!(
            Session::stopped_line(FailReason::Error(E_FAIL)),
            "hook: session stopped (error)"
        );

        let (mut session, _swaps, _tree, _lock, _swap) = showing();
        let action = session.tick(TickOutcome::Panic, 100);
        assert_eq!(action, Action::FailSafe(FailReason::Panic));
        assert_eq!(Session::log_line(&action).as_deref(), Some("hook: panic in the tick"));
    }

    #[test]
    fn nothing_found_within_thirty_seconds_stops_with_nothing_to_restore() {
        let mut session = started();
        let mut swaps: Swaps<FakeImage> = Swaps::new();
        let tree = node("root", vec![node("x", vec![])]);
        assert_eq!(session.observe(WindowState::Visible, 0), Action::Continue);
        for second in 0..30 {
            let now = second * SCAN_INTERVAL_MS;
            assert_eq!(
                session.observe(WindowState::Visible, now),
                Action::Continue,
                "second {second}"
            );
            assert!(session.wants_scan(now));
            assert_eq!(
                swaps.scan(Some(&tree), image_of, &OURS, FILL),
                Ok(Scan::Searched(Vec::new()))
            );
            assert_eq!(session.tick(scanned(0), now), Action::Continue);
        }
        assert_eq!(
            session.observe(WindowState::Visible, GIVE_UP_MS),
            Action::FailSafe(FailReason::NothingFound)
        );
        assert!(swaps.restore_all(&OURS).is_empty());
        assert_eq!(session.elements(), Some(Elements::NotFound));
        assert_eq!(session.end_kind(), Some(EndKind::FailSafe));
        assert!(session.is_finished());
    }

    #[test]
    fn a_decoder_that_fails_before_the_first_frame_restores_and_stops() {
        let (mut session, mut swaps, _tree, lock, swap) = showing();
        assert!(!session.first_frame_shown());
        let action = session.tick(TickOutcome::DecoderFailed, 33);
        assert_eq!(action, Action::FailSafe(FailReason::Decoder));
        assert!(Session::log_line(&action).is_some_and(|line| starts_with_any(&line, &ERROR_VOCABULARY)));
        assert_eq!(
            swaps.restore_all(&OURS),
            vec![(SWAP, Restore::Restored), (LOCK, Restore::Restored)]
        );
        assert_eq!((lock.now(), swap.now()), ((Some(7), 1), (Some(8), 2)));
        assert_eq!(session.phase(), Phase::Stopped(FailReason::Decoder));
    }

    #[test]
    fn no_first_frame_within_thirty_seconds_restores_and_stops() {
        let (mut session, mut swaps, _tree, lock, _swap) = showing();
        assert_eq!(
            session.observe(WindowState::Visible, FIRST_FRAME_MS - 1),
            Action::Continue
        );
        assert_eq!(
            session.observe(WindowState::Visible, FIRST_FRAME_MS),
            Action::FailSafe(FailReason::NoFrame)
        );
        assert_eq!(swaps.restore_all(&OURS).len(), 2);
        assert_eq!(lock.now(), (Some(7), 1));
    }

    #[test]
    fn two_sessions_without_a_first_frame_turn_the_crash_guard_on() {
        let mut persisted = 0u8;
        for expected in [1u8, 2] {
            let mut session = Session::new();
            assert_eq!(session.guard(persisted), GuardDecision::Start { strikes: expected });
            persisted = session.take_strike_change().expect("a strike was added");
            assert_eq!(session.take_strike_change(), None, "once");
            assert_eq!(session.observe(WindowState::Visible, 0), Action::Continue);
            assert_eq!(session.tick(scanned(2), 0), Action::Continue);
            // LogonUI crashes here: nothing more is called, nothing resets.
        }
        assert_eq!(persisted, MAX_STRIKES);
        let mut third = Session::new();
        assert_eq!(third.guard(persisted), GuardDecision::Inert);
        assert_eq!(third.phase(), Phase::Inert);
        assert_eq!(third.elements(), Some(Elements::CrashGuard));
        assert_eq!(third.take_strike_change(), None, "an inert start adds no strike");
        assert_eq!(third.observe(WindowState::Visible, 0), Action::SkipXaml);
        assert!(third.is_finished());
    }

    #[test]
    fn a_crash_after_the_first_frame_twice_turns_the_guard_on() {
        let mut persisted = 0u8;
        for expected in [1u8, 2] {
            let mut session = Session::new();
            assert_eq!(session.guard(persisted), GuardDecision::Start { strikes: expected });
            persisted = session.take_strike_change().expect("a strike was added");
            assert_eq!(session.observe(WindowState::Visible, 0), Action::Continue);
            assert_eq!(session.tick(scanned(2), 0), Action::Continue);
            frames(&mut session, 0, 10);
            assert!(session.first_frame_shown());
            assert_eq!(session.take_strike_change(), None, "a first frame resets nothing");
            // LogonUI crashes during playback: no reset event happened.
        }
        assert_eq!(Session::new().guard(persisted), GuardDecision::Inert);
    }

    #[test]
    fn the_password_screen_or_a_quiet_end_resets_the_crash_guard_and_a_first_frame_does_not() {
        // The password screen, visible for 1 s across two scans.
        let mut session = Session::new();
        assert_eq!(session.guard(1), GuardDecision::Start { strikes: 2 });
        assert_eq!(session.take_strike_change(), Some(2));
        let password = |visible| TickOutcome::Scanned {
            found: 2,
            password_screen: visible,
        };
        assert_eq!(session.observe(WindowState::Visible, 0), Action::Continue);
        assert_eq!(session.tick(password(true), 0), Action::Continue);
        frames(&mut session, 0, 3);
        assert_eq!(session.take_strike_change(), None, "the frames reset nothing");
        assert_eq!(session.tick(password(true), PASSWORD_RESET_MS - 1), Action::Continue);
        assert_eq!(session.take_strike_change(), None, "not yet 1 s");
        assert_eq!(session.tick(password(false), PASSWORD_RESET_MS), Action::Continue);
        assert_eq!(session.tick(password(true), PASSWORD_RESET_MS + 10), Action::Continue);
        assert_eq!(
            session.take_strike_change(),
            None,
            "it was not visible the whole second"
        );
        assert_eq!(
            session.tick(password(true), PASSWORD_RESET_MS + 10 + PASSWORD_RESET_MS),
            Action::Continue
        );
        assert_eq!(
            session.take_strike_change(),
            Some(0),
            "1 s of the password screen resets"
        );
        assert_eq!(session.strikes(), 0);

        // A quiet end, even before any frame.
        let mut session = Session::new();
        assert_eq!(session.guard(1), GuardDecision::Start { strikes: 2 });
        assert_eq!(session.take_strike_change(), Some(2));
        assert_eq!(
            session.observe(WindowState::Gone, 10),
            Action::EndQuietly(EndReason::WindowGone)
        );
        assert_eq!(session.take_strike_change(), Some(0));
    }

    #[test]
    fn images_going_away_before_any_first_frame_do_not_reset_the_guard() {
        let mut session = Session::new();
        assert_eq!(session.guard(1), GuardDecision::Start { strikes: 2 });
        assert_eq!(session.take_strike_change(), Some(2));
        assert_eq!(session.tick(scanned(2), 0), Action::Continue);
        assert_eq!(
            session.tick(TickOutcome::Error(E_POINTER), 33),
            Action::ImagesAway(E_POINTER)
        );
        assert_eq!(
            session.take_strike_change(),
            None,
            "no first frame was shown in this session"
        );
        assert_eq!(session.strikes(), 2);

        // With a first frame the same event is the unlock and resets.
        let mut session = Session::new();
        assert_eq!(session.guard(1), GuardDecision::Start { strikes: 2 });
        assert_eq!(session.take_strike_change(), Some(2));
        assert_eq!(session.tick(scanned(2), 0), Action::Continue);
        assert_eq!(session.tick(TickOutcome::FrameShown, 33), Action::Continue);
        assert_eq!(
            session.tick(TickOutcome::Error(E_POINTER), 66),
            Action::ImagesAway(E_POINTER)
        );
        assert_eq!(session.take_strike_change(), Some(0));
    }

    #[test]
    fn the_images_going_away_is_the_end_in_the_status_at_once_and_found_again_withdraws_it() {
        // 05-114 E2: the log had the images-went-away line and LogonUI ended the process before anything else ran, while
        // the status still said end: null. The end is in the status as soon as the line is in the log.
        let mut session = Session::new();
        assert_eq!(session.guard(0), GuardDecision::Start { strikes: 1 });
        assert_eq!(session.observe(WindowState::Visible, 0), Action::Continue);
        assert_eq!(session.tick(scanned(2), 0), Action::Continue);
        assert_eq!(session.tick(TickOutcome::FrameShown, 33), Action::Continue);
        assert_eq!(session.end_kind(), None, "playing");
        assert_eq!(
            session.tick(TickOutcome::Error(E_POINTER), 66),
            Action::ImagesAway(E_POINTER)
        );
        assert!(!session.is_finished(), "still watching the window");
        assert_eq!(session.end_kind(), Some(EndKind::Quiet));
        assert_eq!(session.observe(WindowState::Hidden, 100), Action::SkipXaml);
        assert_eq!(
            session.end_kind(),
            Some(EndKind::Quiet),
            "a hide after the images went away keeps the end"
        );
        assert_eq!(session.observe(WindowState::Visible, 200), Action::Continue);
        assert_eq!(session.end_kind(), Some(EndKind::Quiet));
        assert_eq!(session.tick(scanned(2), 200), Action::Continue);
        assert_eq!(session.phase(), Phase::Showing);
        assert_eq!(session.end_kind(), None, "found again: the lock goes on");
        // A hide while playing is not an end.
        assert_eq!(session.observe(WindowState::Hidden, 300), Action::SkipXaml);
        assert_eq!(session.end_kind(), None);
    }

    #[test]
    fn the_log_lines_are_the_pinned_vocabulary() {
        assert_eq!(QUIET_END, "hook: the lock session ended (");
        assert_eq!(IMAGES_AWAY, "hook: the lock screen images went away (0x");
        assert_eq!(
            ERROR_VOCABULARY,
            [
                "hook: error ",
                "hook: restored ",
                "hook: could not restore ",
                "hook: session stopped (",
                "hook: panic"
            ]
        );
        let mut actions = vec![Action::Continue, Action::SkipXaml, Action::ImagesAway(E_POINTER)];
        actions.extend([EndReason::WindowGone, EndReason::WindowHidden, EndReason::ImagesGone].map(Action::EndQuietly));
        actions.extend(
            [
                FailReason::Error(E_FAIL),
                FailReason::Panic,
                FailReason::Decoder,
                FailReason::NoFrame,
                FailReason::NothingFound,
            ]
            .map(Action::FailSafe),
        );
        for action in &actions {
            if let Some(line) = Session::log_line(action) {
                assert!(
                    starts_with_any(&line, &[QUIET_END, IMAGES_AWAY]) || starts_with_any(&line, &ERROR_VOCABULARY),
                    "{line}"
                );
            }
        }
        assert_eq!(
            Session::log_line(&Action::ImagesAway(RPC_E_DISCONNECTED)).as_deref(),
            Some("hook: the lock screen images went away (0x80010108)")
        );
        for reason in [
            FailReason::Error(1),
            FailReason::Panic,
            FailReason::Decoder,
            FailReason::NoFrame,
            FailReason::NothingFound,
        ] {
            assert!(starts_with_any(&Session::stopped_line(reason), &ERROR_VOCABULARY));
            for restore in [Restore::Restored, Restore::Failed] {
                let line = Session::restore_line(LOCK, restore, reason).expect("a line");
                assert!(starts_with_any(&line, &ERROR_VOCABULARY), "{line}");
            }
        }
    }

    #[test]
    fn only_the_fail_safe_writes_an_error_line() {
        for action in [
            Action::Continue,
            Action::SkipXaml,
            Action::ImagesAway(E_POINTER),
            Action::EndQuietly(EndReason::WindowGone),
            Action::EndQuietly(EndReason::WindowHidden),
            Action::EndQuietly(EndReason::ImagesGone),
        ] {
            let line = Session::log_line(&action);
            assert!(
                line.as_deref()
                    .is_none_or(|line| !starts_with_any(line, &ERROR_VOCABULARY)),
                "{action:?} wrote {line:?}"
            );
        }
        for reason in [
            FailReason::Error(E_FAIL),
            FailReason::Panic,
            FailReason::Decoder,
            FailReason::NoFrame,
            FailReason::NothingFound,
        ] {
            let line = Session::log_line(&Action::FailSafe(reason)).expect("a fail-safe always writes");
            assert!(starts_with_any(&line, &ERROR_VOCABULARY), "{line}");
        }
    }

    #[test]
    fn the_first_of_two_nodes_with_the_same_name_is_swapped_on_every_scan() {
        let first = FakeImage::showing(Some(1), 0);
        let second = FakeImage::showing(Some(2), 0);
        let tree = node(
            "root",
            vec![
                node("a", vec![image_node(LOCK, &first)]),
                node("b", vec![image_node(LOCK, &second)]),
            ],
        );
        let mut swaps = Swaps::new();
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL),
            Ok(Scan::Searched(vec![(LOCK, Attach::Attached)]))
        );
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL),
            Ok(Scan::Searched(Vec::new())),
            "stable: the same element again, nothing changes"
        );
        assert_eq!((first.now(), second.now()), ((Some(OURS), FILL), (Some(2), 0)));
        assert_eq!(swaps.restore_all(&OURS), vec![(LOCK, Restore::Restored)]);
        assert_eq!(first.now(), (Some(1), 0));
    }

    #[test]
    fn the_search_finds_both_images_at_any_depth_and_stops_at_the_depth_limit() {
        let tree = node(
            "root",
            vec![
                node("a", vec![node("b", vec![node(LOCK, vec![])])]),
                node("c", vec![node("d", vec![node("e", vec![node(SWAP, vec![])])])]),
            ],
        );
        let found = find_named(&tree, &TARGET_NAMES);
        assert_eq!(found[0].as_ref().map(TreeNode::name).as_deref(), Some(LOCK));
        assert_eq!(found[1].as_ref().map(TreeNode::name).as_deref(), Some(SWAP));
        assert!(
            find_named(&node("root", vec![]), &TARGET_NAMES)
                .iter()
                .all(Option::is_none)
        );
        let mut deep = node(LOCK, vec![]);
        for _ in 0..MAX_DEPTH {
            deep = node("wrapper", vec![deep]);
        }
        assert!(find_named(&node("root", vec![deep]), &TARGET_NAMES)[0].is_none());
    }

    #[test]
    fn a_swap_that_fails_half_way_is_still_restored_and_a_source_that_does_not_stick_is_an_error() {
        let image = FakeImage::showing(Some(7), 1);
        image.0.refuse_stretch.set(true);
        let mut swaps = Swaps::new();
        assert!(swaps.attach(LOCK, image.clone(), &OURS, FILL).is_err());
        assert_eq!(
            image.now(),
            (Some(OURS), 1),
            "the source changed before the stretch failed"
        );
        assert!(swaps.has(LOCK), "the half-done swap is known to the fail-safe");
        image.0.refuse_stretch.set(false);
        assert_eq!(swaps.restore_all(&OURS), vec![(LOCK, Restore::Restored)]);
        assert_eq!(image.now(), (Some(7), 1));

        let stubborn = FakeImage::showing(Some(7), 1);
        stubborn.0.ignore_source.set(true);
        let mut swaps = Swaps::new();
        assert!(swaps.attach(LOCK, stubborn.clone(), &OURS, FILL).is_err());
        assert_eq!(swaps.restore_all(&OURS), vec![(LOCK, Restore::LeftAsSet)]);
        assert_eq!(stubborn.now(), (Some(7), 1));
    }

    #[test]
    fn a_picture_logonui_sets_later_is_the_new_original_and_is_left_alone_on_restore() {
        let lock = FakeImage::showing(Some(7), 1);
        let tree = node("root", vec![image_node(LOCK, &lock)]);
        let mut swaps = Swaps::new();
        swaps.scan(Some(&tree), image_of, &OURS, FILL).expect("scan");
        lock.0.source.set(Some(42));
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL),
            Ok(Scan::Searched(vec![(LOCK, Attach::Reattached)]))
        );
        assert_eq!(lock.now(), (Some(OURS), FILL));
        assert_eq!(swaps.restore_all(&OURS), vec![(LOCK, Restore::Restored)]);
        assert_eq!(
            lock.now(),
            (Some(42), 1),
            "LogonUI's newer picture and the stretch from before the first swap"
        );

        let other = FakeImage::showing(Some(7), 1);
        let mut swaps = Swaps::new();
        swaps.attach(SWAP, other.clone(), &OURS, FILL).expect("attach");
        other.0.source.set(Some(55));
        assert_eq!(swaps.restore_all(&OURS), vec![(SWAP, Restore::LeftAsSet)]);
        assert_eq!(other.now().0, Some(55));
    }

    #[test]
    fn a_rebuilt_element_is_swapped_and_the_old_one_restored() {
        let old = FakeImage::showing(Some(7), 1);
        let new = FakeImage::showing(Some(8), 2);
        let mut swaps = Swaps::new();
        let before = node("root", vec![image_node(LOCK, &old)]);
        swaps.scan(Some(&before), image_of, &OURS, FILL).expect("scan");
        let after = node("root", vec![image_node(LOCK, &new)]);
        assert_eq!(
            swaps.scan(Some(&after), image_of, &OURS, FILL),
            Ok(Scan::Searched(vec![(LOCK, Attach::Replaced)]))
        );
        assert_eq!(old.now(), (Some(7), 1));
        assert_eq!(new.now(), (Some(OURS), FILL));
        assert_eq!(swaps.scan(None::<&Fake>, image_of, &OURS, FILL), Ok(Scan::NoRoot));
    }
}

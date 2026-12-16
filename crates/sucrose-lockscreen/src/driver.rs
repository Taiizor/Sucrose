//! The per-tick driver of the lock screen worker (D-068): what happens on the XAML UI thread at every tick, as plain code
//! over traits, so it runs in tests without LogonUI.
//!
//! The driver asks the state machine ([`crate::session`]) what the window and the timers say ([`Session::observe`]), does
//! the XAML work only when it may (a scan once a second, a new frame when one is due), reports what it found
//! ([`Session::tick`]) and turns every [`Action`] into calls: a quiet end makes no XAML call and releases nothing (the
//! caller leaks the state on purpose), the images going away drops the element references without calling them, and the
//! fail-safe puts the original sources back, newest first. The log lines are exactly the state machine's, and the status
//! and the crash guard go to a [`RecordSink`].
//!
//! The unlock leaves little time: in the 05-114 Sandbox run LogonUI took its XAML down and ended its process within a
//! fraction of a second, and only a tick that happened to carry a new frame saw it (a 30 fps video did, a 20 fps GIF and a
//! 15 fps video did not). So the driver does not wait for a frame or a timer to notice: [`Driver::probe`] asks at most every
//! [`PROBE_INTERVAL_MS`], at every tick and at every message the UI thread takes, whether the XAML content is still there,
//! and the window's own destruction or hide, seen while LogonUI sends it, reaches [`Driver::window_gone`] and
//! [`Driver::window_hidden`] at once.
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper, through the Round A spike
//! (`exp/LockScreen/Sucrose.LockScreenSpike/src/hook.rs`); modified: ported from C++/Windhawk to Rust, split into a
//! testable driver over traits, with the clean end at the unlock (D-19).

use sucrose_core::lock_screen::{CrashGuard, DecoderKind, Elements, LockStatus};

use crate::session::{
    Action, Attach, ElementError, GuardDecision, ImageElement, Phase, Session, Swaps, TARGET_NAMES, TickOutcome,
    TreeNode, WindowState, find_named, is_gone_hresult,
};

/// The liveness probe runs at most this often (milliseconds).
pub const PROBE_INTERVAL_MS: u64 = 5;

/// The line written when LogonUI hides its window during a session that still runs (not an end line: a hide alone ends
/// nothing before [`crate::session::HIDDEN_END_MS`]).
pub const WINDOW_HIDDEN_LINE: &str = "hook: the LogonUI window was hidden";

/// What asking a frame source for a frame found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePoll {
    /// A new frame is in the buffer.
    Ready,
    /// Nothing new is due.
    Pending,
    /// The decoder failed (before or after the first frame).
    Failed,
}

/// Where the frames come from.
pub trait FrameSource {
    /// Gives the frame that is due at `now_ms`, if any, by filling `buffer` with the opaque BGRA canvas.
    fn poll(&mut self, now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll;

    /// The decoder that actually feeds the frames, once the source knows it (a video decoder learns whether the hardware
    /// path worked only after it opened); `None` while it does not.
    fn decoder(&self) -> Option<DecoderKind> {
        None
    }

    /// Told when the lock screen is held (no input for [`IDLE_HOLD_MS`]: `true`) and when it is resumed (`false`): a source
    /// that decodes on a thread of its own stops and starts it. The default does nothing.
    fn hold(&mut self, _held: bool) {}
}

/// How long the lock screen may see no keyboard, mouse or pointer input before the playback holds (legacy section 4.3).
pub const IDLE_HOLD_MS: u64 = 300_000;

/// The idle clock of the lock screen: the time of the last input, and whether it is long enough ago to hold.
#[derive(Debug, Default)]
pub struct IdleHold {
    last_input_ms: Option<u64>,
}

impl IdleHold {
    /// Input arrived at `now_ms`.
    pub fn note_input(&mut self, now_ms: u64) {
        self.last_input_ms = Some(now_ms);
    }

    /// True when no input came for [`IDLE_HOLD_MS`] at `now_ms` (the clock starts with the first question).
    pub fn is_held(&mut self, now_ms: u64) -> bool {
        let last = *self.last_input_ms.get_or_insert(now_ms);
        now_ms.saturating_sub(last) >= IDLE_HOLD_MS
    }
}

/// Where the status, the crash guard and the log go. Every method may fail silently: a record that cannot be written never
/// stops the lock screen.
pub trait RecordSink {
    /// The status of the last lock, if the file can be read.
    fn status(&mut self) -> Option<LockStatus>;
    /// The strikes of the crash guard, if the file can be read.
    fn guard_strikes(&mut self) -> Option<u8>;
    /// Replaces the status.
    fn write_status(&mut self, status: &LockStatus);
    /// Replaces the strikes of the crash guard.
    fn write_guard(&mut self, strikes: u8);
    /// Appends one line to the log.
    fn log(&mut self, line: &str);
}

/// What the LogonUI window is doing now.
pub trait WindowProbe {
    /// Gone, hidden or visible.
    fn state(&self) -> WindowState;
}

/// The XAML side: the tree to search, the bitmap the images show and the frame copy. Plain data in the tests.
pub trait Stage {
    /// A node of the XAML tree.
    type Node: TreeNode;
    /// A lock screen image.
    type Image: ImageElement;
    /// The root of the tree, or `None` while LogonUI has not set its content.
    ///
    /// # Errors
    /// A XAML call failed (an HRESULT).
    fn root(&self) -> Result<Option<Self::Node>, ElementError>;
    /// The image of a found node.
    ///
    /// # Errors
    /// The node is not an image, or a XAML call failed.
    fn image_of(&self, node: &Self::Node) -> Result<Self::Image, ElementError>;
    /// What the images show while the frames play (the bitmap).
    fn source(&self) -> &<Self::Image as ImageElement>::Source;
    /// How the images scale it (`UniformToFill`).
    fn fill(&self) -> <Self::Image as ImageElement>::Stretch;
    /// True while the password screen is visible (best effort: never an error).
    fn password_screen(&self, root: &Self::Node) -> bool;
    /// Copies a frame (opaque BGRA, the canvas size) into the bitmap.
    ///
    /// # Errors
    /// The copy failed (an HRESULT).
    fn write_frame(&self, bgra: &[u8]) -> Result<(), ElementError>;
}

/// What the checks before the worker starts decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preflight {
    /// Start the worker.
    Run,
    /// The last lock on this Windows build and revision found no image: no search this time.
    NotFoundForThisBuild,
    /// The crash guard has two strikes: inert until the next Apply.
    CrashGuard,
}

/// The checks that keep a lock where nothing can be found from searching for 30 s every time (T-05-307) and a crashing
/// session from starting again: a status that says `not_found` for this build and revision keeps the DLL inert (a new
/// revision searches again), and so does a full crash guard (the status then says so).
pub fn preflight(records: &mut (impl RecordSink + ?Sized), build: u32, ubr: u32) -> Preflight {
    if let Some(status) = records.status()
        && status.elements == Some(Elements::NotFound)
        && status.build == build
        && status.ubr == ubr
    {
        records.log(&format!(
            "hook: inert, the last lock on build {build}.{ubr} found no lock screen image"
        ));
        return Preflight::NotFoundForThisBuild;
    }
    if (CrashGuard {
        strikes: records.guard_strikes().unwrap_or(0),
    })
    .is_on()
    {
        records.write_status(&LockStatus {
            build,
            ubr,
            elements: Some(Elements::CrashGuard),
            decoder: None,
            end: None,
        });
        records.log("hook: inert, the crash guard has two strikes until the next Apply");
        return Preflight::CrashGuard;
    }
    Preflight::Run
}

/// The driver of one lock session.
pub struct Driver<S: Stage, F, R, W> {
    session: Session,
    swaps: Swaps<S::Image>,
    frames: F,
    records: R,
    probe: W,
    buffer: Vec<u8>,
    unwritten: bool,
    said_no_root: bool,
    said_first_frame: bool,
    build: u32,
    ubr: u32,
    decoder: Option<DecoderKind>,
    written_status: Option<LockStatus>,
    idle: IdleHold,
    held: bool,
    cached: Option<Vec<u8>>,
    last_probe_ms: Option<u64>,
}

impl<S, F, R, W> Driver<S, F, R, W>
where
    S: Stage,
    F: FrameSource,
    R: RecordSink,
    W: WindowProbe,
{
    /// A driver for a session that starts now: the crash guard counts the start (the strike is written before any XAML
    /// call) or, with two strikes, keeps the session inert.
    pub fn new(mut records: R, probe: W, frames: F, decoder: Option<DecoderKind>, build: u32, ubr: u32) -> Self {
        let strikes = records.guard_strikes().unwrap_or(0);
        let mut session = Session::new();
        if session.guard(strikes) == GuardDecision::Inert {
            records.log("hook: inert, the crash guard has two strikes until the next Apply");
        }
        let mut driver = Self {
            session,
            swaps: Swaps::new(),
            frames,
            records,
            probe,
            buffer: Vec::new(),
            unwritten: false,
            said_no_root: false,
            said_first_frame: false,
            build,
            ubr,
            decoder,
            written_status: None,
            idle: IdleHold::default(),
            held: false,
            cached: None,
            last_probe_ms: None,
        };
        driver.flush();
        driver
    }

    /// Input (a key, the mouse or a pointer) reached the lock screen at `now_ms`: the idle clock starts again.
    pub fn note_input(&mut self, now_ms: u64) {
        self.idle.note_input(now_ms);
    }

    /// The cached first frame of the medium (opaque BGRA, the canvas size): it is shown on the first swap, before the decoder
    /// has a frame of its own.
    pub fn set_cached_frame(&mut self, bgra: Vec<u8>) {
        self.cached = Some(bgra);
    }

    /// True when the session ended, was stopped or never started.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.session.is_finished()
    }

    /// True when the session ended quietly: the caller must not release any XAML object of it.
    #[must_use]
    pub fn ended_quietly(&self) -> bool {
        matches!(self.session.phase(), Phase::Ended(_))
    }

    /// The record sink (the worker writes its own lines through it).
    pub fn records_mut(&mut self) -> &mut R {
        &mut self.records
    }

    /// The state machine (read only).
    #[must_use]
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// One tick on the XAML UI thread at `now_ms` (milliseconds on a clock that only goes forward).
    pub fn tick(&mut self, stage: &S, now_ms: u64) {
        self.tick_inner(stage, now_ms);
        self.flush();
    }

    fn tick_inner(&mut self, stage: &S, now_ms: u64) {
        let window = self.probe.state();
        let action = self.session.observe(window, now_ms);
        if !self.apply(action, stage) {
            return;
        }
        if self.session.wants_scan(now_ms) {
            let outcome = self.scan(stage);
            let action = self.session.tick(outcome, now_ms);
            if !self.apply(action, stage) {
                return;
            }
        }
        self.frame_step(stage, now_ms);
        self.probe_due(stage, now_ms);
    }

    /// The liveness probe, at most every [`PROBE_INTERVAL_MS`]: called by every tick and for every other message the UI
    /// thread takes. While the images show the frames it asks whether the XAML content is still there; content that is gone
    /// is confirmed by writing the frame on the images again (the call that failed with `E_POINTER` at the 05-114 unlock),
    /// and a gone HRESULT is the images going away (the end line and the status at once). Any other answer is left to the
    /// next scan or frame, so the probe never trips the fail-safe by itself; content that is missing for a moment while the
    /// XAML lives costs one rewrite of the same frame.
    pub fn probe(&mut self, stage: &S, now_ms: u64) {
        self.probe_due(stage, now_ms);
        self.flush();
    }

    /// LogonUI is destroying its window (seen while it sends the window its destruction, before the window's own
    /// procedure): the session ends quietly at once, with no XAML call, because the process may end right after.
    pub fn window_gone(&mut self, stage: &S, now_ms: u64) {
        let action = self.session.observe(WindowState::Gone, now_ms);
        self.apply(action, stage);
        self.flush();
    }

    /// LogonUI hid its window (seen while it sends the window the change): the probe runs once more, because at the unlock
    /// the XAML may already be gone, a running session notes the hide in the log ([`WINDOW_HIDDEN_LINE`]), and it makes no
    /// XAML call from now on while the window stays hidden.
    pub fn window_hidden(&mut self, stage: &S, now_ms: u64) {
        if self.session.is_finished() {
            return;
        }
        self.probe_now(stage, now_ms);
        if !self.session.is_finished() && !matches!(self.session.phase(), Phase::Suspended { .. }) {
            self.records.log(WINDOW_HIDDEN_LINE);
        }
        let action = self.session.observe(WindowState::Hidden, now_ms);
        self.apply(action, stage);
        self.flush();
    }

    fn probe_due(&mut self, stage: &S, now_ms: u64) {
        if self
            .last_probe_ms
            .is_some_and(|last| now_ms.saturating_sub(last) < PROBE_INTERVAL_MS)
        {
            return;
        }
        self.probe_now(stage, now_ms);
    }

    fn probe_now(&mut self, stage: &S, now_ms: u64) {
        if self.session.phase() != Phase::Showing || !self.swaps.any() {
            return;
        }
        self.last_probe_ms = Some(now_ms);
        let hresult = match stage.root() {
            Ok(Some(_)) => return,
            Ok(None) if self.unwritten => {
                // A new frame waits: writing it is the confirmation, reported like any frame.
                self.show_frame(stage, now_ms);
                return;
            }
            Ok(None) if self.buffer.is_empty() => return,
            Ok(None) => match stage.write_frame(&self.buffer) {
                Ok(()) => return,
                Err(error) => error.0,
            },
            Err(error) => error.0,
        };
        if is_gone_hresult(hresult) {
            let action = self.session.tick(TickOutcome::Error(hresult), now_ms);
            self.apply(action, stage);
        }
    }

    /// The tick (or the worker) panicked: the fail-safe puts the images back and stops for good.
    pub fn panicked(&mut self, stage: &S, now_ms: u64) {
        let action = self.session.tick(TickOutcome::Panic, now_ms);
        self.apply(action, stage);
    }

    fn scan(&mut self, stage: &S) -> TickOutcome {
        match self.try_scan(stage) {
            Ok(outcome) => outcome,
            Err(error) => TickOutcome::Error(error.0),
        }
    }

    fn try_scan(&mut self, stage: &S) -> Result<TickOutcome, ElementError> {
        let Some(root) = stage.root()? else {
            if !self.said_no_root {
                self.said_no_root = true;
                self.records
                    .log("hook: no XAML content yet; looking again every second");
            }
            return Ok(TickOutcome::Scanned {
                found: 0,
                password_screen: false,
            });
        };
        let mut found = 0;
        for (name, node) in TARGET_NAMES.iter().zip(find_named(&root, &TARGET_NAMES)) {
            let Some(node) = node else { continue };
            found += 1;
            let outcome = self
                .swaps
                .attach(name, stage.image_of(&node)?, stage.source(), stage.fill())?;
            match outcome {
                Attach::Attached => self.records.log(&format!("hook: swapped {name}")),
                Attach::Reattached => self
                    .records
                    .log(&format!("hook: re-attached {name} (LogonUI had set another source)")),
                Attach::Replaced => self.records.log(&format!("hook: re-attached {name} (a new element)")),
                Attach::Kept => {}
            }
        }
        Ok(TickOutcome::Scanned {
            found,
            password_screen: stage.password_screen(&root),
        })
    }

    /// The idle hold: true while no input has come for [`IDLE_HOLD_MS`]. The source is told when it starts and when it ends.
    fn update_hold(&mut self, now_ms: u64) -> bool {
        let held = self.idle.is_held(now_ms);
        if held != self.held {
            self.held = held;
            self.frames.hold(held);
            self.records.log(if held {
                "hook: idle hold: no input for 300 s, the playback holds"
            } else {
                "hook: idle hold ended: input, the playback resumes"
            });
        }
        held
    }

    /// Shows the cached first frame, once, while the decoder has no frame of its own. It is not the decoder's first frame: the
    /// session's first-frame timer keeps running.
    fn show_cached(&mut self, stage: &S, now_ms: u64) {
        let Some(frame) = self.cached.take() else {
            return;
        };
        match stage.write_frame(&frame) {
            Ok(()) => {
                self.records.log("hook: cached first frame shown");
                // The frame on the images, for the probe to write again; the decoder's first frame replaces it.
                self.buffer = frame;
            }
            Err(error) => {
                let action = self.session.tick(TickOutcome::Error(error.0), now_ms);
                self.apply(action, stage);
            }
        }
    }

    fn frame_step(&mut self, stage: &S, now_ms: u64) {
        if !matches!(self.session.phase(), Phase::Searching | Phase::Showing) {
            return;
        }
        if self.update_hold(now_ms) {
            return;
        }
        match self.frames.poll(now_ms, &mut self.buffer) {
            FramePoll::Ready => {
                self.unwritten = true;
                self.cached = None;
            }
            FramePoll::Pending => {}
            FramePoll::Failed => {
                let action = self.session.tick(TickOutcome::DecoderFailed, now_ms);
                self.apply(action, stage);
                return;
            }
        }
        if self.session.phase() != Phase::Showing || !self.swaps.any() {
            return;
        }
        if !self.unwritten {
            self.show_cached(stage, now_ms);
            return;
        }
        self.show_frame(stage, now_ms);
    }

    /// Writes the new frame in the buffer to the images and reports it.
    fn show_frame(&mut self, stage: &S, now_ms: u64) {
        let outcome = match stage.write_frame(&self.buffer) {
            Ok(()) => {
                self.unwritten = false;
                TickOutcome::FrameShown
            }
            Err(error) => TickOutcome::Error(error.0),
        };
        let action = self.session.tick(outcome, now_ms);
        if self.session.first_frame_shown() && !self.said_first_frame {
            self.said_first_frame = true;
            self.records.log("hook: first frame shown");
        }
        self.apply(action, stage);
    }

    /// Acts on one action; true when the tick may go on with its XAML work.
    fn apply(&mut self, action: Action, stage: &S) -> bool {
        if action == Action::Continue {
            return true;
        }
        if let Some(line) = Session::log_line(&action) {
            self.records.log(&line);
        }
        match action {
            Action::ImagesAway(_) => self.swaps.forget_elements(),
            Action::FailSafe(reason) => {
                for (name, restore) in self.swaps.restore_all(stage.source()) {
                    if let Some(line) = Session::restore_line(name, restore, reason) {
                        self.records.log(&line);
                    }
                }
                self.records.log(&Session::stopped_line(reason));
            }
            Action::Continue | Action::SkipXaml | Action::EndQuietly(_) => {}
        }
        self.flush();
        false
    }

    /// Writes what changed: the strikes of the guard, and the status once the elements are known.
    fn flush(&mut self) {
        if let Some(strikes) = self.session.take_strike_change() {
            self.records.write_guard(strikes);
        }
        let Some(elements) = self.session.elements() else {
            return;
        };
        let status = LockStatus {
            build: self.build,
            ubr: self.ubr,
            elements: Some(elements),
            decoder: self.frames.decoder().or(self.decoder),
            end: self.session.end_kind(),
        };
        if self.written_status.as_ref() != Some(&status) {
            self.records.write_status(&status);
            self.written_status = Some(status);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::Arc;

    use sucrose_core::lock_screen::{EndKind, Fit};

    use super::*;
    use crate::canvas::Canvas;
    use crate::gif::fixtures::gif;
    use crate::gif::{GifPlayer, GifSource};
    use crate::session::{E_POINTER, ERROR_VOCABULARY, IMAGES_AWAY, QUIET_END};

    const OURS: u32 = 99;
    const FILL: u8 = 9;
    const E_FAIL: i32 = 0x8000_4005_u32.cast_signed();

    #[derive(Default)]
    struct Mem {
        status: Option<LockStatus>,
        guard: Option<u8>,
        guard_history: Vec<u8>,
        lines: Vec<String>,
    }

    #[derive(Clone, Default)]
    struct MemRecords(Rc<RefCell<Mem>>);

    impl MemRecords {
        fn with_guard(strikes: u8) -> Self {
            let records = Self::default();
            records.0.borrow_mut().guard = Some(strikes);
            records
        }
        fn lines(&self) -> Vec<String> {
            self.0.borrow().lines.clone()
        }
        fn has_line(&self, start: &str) -> bool {
            self.0.borrow().lines.iter().any(|line| line.starts_with(start))
        }
    }

    impl RecordSink for MemRecords {
        fn status(&mut self) -> Option<LockStatus> {
            self.0.borrow().status.clone()
        }
        fn guard_strikes(&mut self) -> Option<u8> {
            self.0.borrow().guard
        }
        fn write_status(&mut self, status: &LockStatus) {
            self.0.borrow_mut().status = Some(status.clone());
        }
        fn write_guard(&mut self, strikes: u8) {
            let mut mem = self.0.borrow_mut();
            mem.guard = Some(strikes);
            mem.guard_history.push(strikes);
        }
        fn log(&mut self, line: &str) {
            self.0.borrow_mut().lines.push(line.to_owned());
        }
    }

    #[derive(Clone)]
    struct FakeProbe(Rc<Cell<WindowState>>);

    impl WindowProbe for FakeProbe {
        fn state(&self) -> WindowState {
            self.0.get()
        }
    }

    /// A frame source that has a new frame at every tick.
    struct Always;

    impl FrameSource for Always {
        fn poll(&mut self, _now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll {
            buffer.clear();
            buffer.extend_from_slice(&[1, 2, 3, 255]);
            FramePoll::Ready
        }
    }

    /// A frame source that never has a frame.
    struct Never;

    impl FrameSource for Never {
        fn poll(&mut self, _now_ms: u64, _buffer: &mut Vec<u8>) -> FramePoll {
            FramePoll::Pending
        }
    }

    /// A fake lock screen image: a source and a stretch as plain numbers; every call after the lock screen is gone fails
    /// with the HRESULT of the S1 run and is counted.
    #[derive(Clone)]
    struct FakeImage(Rc<ImageState>);

    struct ImageState {
        source: Cell<Option<u32>>,
        stretch: Cell<u8>,
        refuse_fill: Cell<bool>,
        set_source_calls: Cell<u32>,
        calls_after_dead: Cell<u32>,
        dead: Rc<Cell<bool>>,
    }

    impl PartialEq for FakeImage {
        fn eq(&self, other: &Self) -> bool {
            Rc::ptr_eq(&self.0, &other.0)
        }
    }

    impl FakeImage {
        fn new(source: u32, stretch: u8, dead: &Rc<Cell<bool>>) -> Self {
            Self(Rc::new(ImageState {
                source: Cell::new(Some(source)),
                stretch: Cell::new(stretch),
                refuse_fill: Cell::new(false),
                set_source_calls: Cell::new(0),
                calls_after_dead: Cell::new(0),
                dead: Rc::clone(dead),
            }))
        }

        fn check(&self) -> Result<(), ElementError> {
            if self.0.dead.get() {
                self.0.calls_after_dead.set(self.0.calls_after_dead.get() + 1);
                return Err(ElementError(E_POINTER));
            }
            Ok(())
        }
    }

    impl ImageElement for FakeImage {
        type Source = u32;
        type Stretch = u8;

        fn source(&self) -> Result<Option<u32>, ElementError> {
            self.check()?;
            Ok(self.0.source.get())
        }
        fn set_source(&self, source: Option<&u32>) -> Result<(), ElementError> {
            self.check()?;
            self.0.set_source_calls.set(self.0.set_source_calls.get() + 1);
            self.0.source.set(source.copied());
            Ok(())
        }
        fn stretch(&self) -> Result<u8, ElementError> {
            self.check()?;
            Ok(self.0.stretch.get())
        }
        fn set_stretch(&self, stretch: u8) -> Result<(), ElementError> {
            self.check()?;
            if self.0.refuse_fill.get() && stretch == FILL {
                return Err(ElementError(E_FAIL));
            }
            self.0.stretch.set(stretch);
            Ok(())
        }
    }

    #[derive(Clone)]
    struct FakeNode {
        name: &'static str,
        children: Vec<FakeNode>,
        image: Option<FakeImage>,
    }

    impl TreeNode for FakeNode {
        fn name(&self) -> String {
            self.name.to_owned()
        }
        fn children(&self) -> Vec<Self> {
            self.children.clone()
        }
    }

    struct FakeStage {
        root: FakeNode,
        dead: Rc<Cell<bool>>,
        /// LogonUI took its XAML content down: the root is `None` (as the 05-114 E2 tick found it), not an error.
        no_content: Rc<Cell<bool>>,
        /// A root call that fails with this HRESULT.
        root_error: Cell<Option<i32>>,
        root_calls: Cell<u32>,
        ours: u32,
        frames: RefCell<Vec<[u8; 4]>>,
    }

    impl Stage for FakeStage {
        type Node = FakeNode;
        type Image = FakeImage;

        fn root(&self) -> Result<Option<FakeNode>, ElementError> {
            self.root_calls.set(self.root_calls.get() + 1);
            if self.no_content.get() {
                return Ok(None);
            }
            if self.dead.get() {
                return Err(ElementError(E_POINTER));
            }
            if let Some(hresult) = self.root_error.get() {
                return Err(ElementError(hresult));
            }
            Ok(Some(self.root.clone()))
        }
        fn image_of(&self, node: &FakeNode) -> Result<FakeImage, ElementError> {
            node.image.clone().ok_or(ElementError(E_FAIL))
        }
        fn source(&self) -> &u32 {
            &self.ours
        }
        fn fill(&self) -> u8 {
            FILL
        }
        fn password_screen(&self, _root: &FakeNode) -> bool {
            false
        }
        fn write_frame(&self, bgra: &[u8]) -> Result<(), ElementError> {
            if self.dead.get() {
                return Err(ElementError(E_POINTER));
            }
            self.frames.borrow_mut().push([bgra[0], bgra[1], bgra[2], bgra[3]]);
            Ok(())
        }
    }

    struct World {
        stage: FakeStage,
        lock: FakeImage,
        swap: FakeImage,
        window: Rc<Cell<WindowState>>,
        dead: Rc<Cell<bool>>,
        no_content: Rc<Cell<bool>>,
    }

    fn world() -> World {
        let dead = Rc::new(Cell::new(false));
        let lock = FakeImage::new(1, 1, &dead);
        let swap = FakeImage::new(2, 1, &dead);
        let leaf = |name, image: &FakeImage| FakeNode {
            name,
            children: Vec::new(),
            image: Some(image.clone()),
        };
        let root = FakeNode {
            name: "Root",
            children: vec![FakeNode {
                name: "Inner",
                children: vec![leaf("LockLogonImage", &lock), leaf("SwapLockLogonImage", &swap)],
                image: None,
            }],
            image: None,
        };
        let no_content = Rc::new(Cell::new(false));
        World {
            stage: FakeStage {
                root,
                dead: Rc::clone(&dead),
                no_content: Rc::clone(&no_content),
                root_error: Cell::new(None),
                root_calls: Cell::new(0),
                ours: OURS,
                frames: RefCell::new(Vec::new()),
            },
            lock,
            swap,
            window: Rc::new(Cell::new(WindowState::Visible)),
            dead,
            no_content,
        }
    }

    fn no_error_line(records: &MemRecords) -> bool {
        records
            .lines()
            .iter()
            .all(|line| !ERROR_VOCABULARY.iter().any(|start| line.starts_with(start)))
    }

    fn dominant(pixel: [u8; 4]) -> char {
        let [blue, green, red, _] = pixel;
        if red > green && red > blue {
            'R'
        } else if green > red && green > blue {
            'G'
        } else {
            'B'
        }
    }

    #[test]
    fn a_gif_medium_plays_into_fake_images_and_the_unlock_ends_quietly() {
        let world = world();
        let records = MemRecords::default();
        let bytes = gif(8, 3, &[[255, 0, 0], [0, 255, 0], [0, 0, 255]], &[100], false);
        let player = GifPlayer::new(
            GifSource::from_bytes(Arc::from(bytes)).expect("the GIF opens"),
            Canvas { width: 4, height: 2 },
            Fit::Fill,
            1920,
        );
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            player,
            Some(DecoderKind::Gif),
            26100,
            1000,
        );
        assert_eq!(
            records.0.borrow().guard,
            Some(1),
            "the start is counted before any XAML call"
        );

        // Two seconds of fake time at about 30 ticks a second.
        let mut now = 0;
        while now <= 2000 {
            driver.tick(&world.stage, now);
            now += 33;
        }
        let shown: String = world
            .stage
            .frames
            .borrow()
            .iter()
            .map(|pixel| dominant(*pixel))
            .collect();
        assert!(shown.len() >= 18, "about ten frames a second for two seconds: {shown}");
        assert!(shown.starts_with("RGBRGB"), "the three frames loop in order: {shown}");
        assert_eq!(world.lock.0.source.get(), Some(OURS));
        assert_eq!(world.swap.0.source.get(), Some(OURS));
        assert_eq!(world.lock.0.stretch.get(), FILL);
        assert_eq!(
            records.0.borrow().guard,
            Some(1),
            "the strike stays while the lock screen shows (it goes at the unlock)"
        );
        assert_eq!(
            records.0.borrow().status.as_ref().and_then(|status| status.elements),
            Some(Elements::Found)
        );

        // The unlock of the S1 run: the images are gone with the window still there, then the window goes.
        world.dead.set(true);
        let mut guard_at_images_away = None;
        for _ in 0..60 {
            now += 33;
            driver.tick(&world.stage, now);
            if records.has_line(IMAGES_AWAY) {
                guard_at_images_away = records.0.borrow().guard;
                break;
            }
        }
        assert!(
            records.has_line(IMAGES_AWAY),
            "the unlock is seen: {:?}",
            records.lines()
        );
        assert_eq!(
            guard_at_images_away,
            Some(0),
            "the guard resets when the images go away"
        );
        world.window.set(WindowState::Gone);
        now += 33;
        driver.tick(&world.stage, now);
        assert!(driver.ended_quietly());
        assert!(records.has_line(QUIET_END));
        assert!(records.lines().iter().any(|line| line.contains("window gone")));
        assert!(no_error_line(&records), "no error line: {:?}", records.lines());
        assert_eq!(world.lock.0.set_source_calls.get(), 1, "one swap and no restore call");
        assert_eq!(world.swap.0.set_source_calls.get(), 1, "one swap and no restore call");
        assert_eq!(world.lock.0.calls_after_dead.get(), 0);
        assert_eq!(world.swap.0.calls_after_dead.get(), 0);
        let status = records.0.borrow().status.clone().expect("a status");
        assert_eq!(status.elements, Some(Elements::Found));
        assert_eq!(status.end, Some(EndKind::Quiet));
        assert_eq!(status.decoder, Some(DecoderKind::Gif));
        assert_eq!((status.build, status.ubr), (26100, 1000));
        assert_eq!(records.0.borrow().guard_history, vec![1, 0]);
        // The finished driver does nothing more.
        let lines = records.lines().len();
        world.dead.set(false);
        driver.tick(&world.stage, now + 33);
        assert_eq!(records.lines().len(), lines);
    }

    #[test]
    fn the_s1_hresult_at_the_unlock_makes_no_restore_call_on_the_fake_images() {
        let world = world();
        let records = MemRecords::default();
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Always,
            Some(DecoderKind::Gif),
            26100,
            1000,
        );
        for now in (0..1500).step_by(33) {
            driver.tick(&world.stage, now);
        }
        let swaps = (world.lock.0.set_source_calls.get(), world.swap.0.set_source_calls.get());
        assert_eq!(swaps, (1, 1));
        world.dead.set(true);
        // The window is still there for several seconds, then it goes.
        for now in (1500..6000).step_by(33) {
            driver.tick(&world.stage, now);
        }
        assert!(records.has_line(IMAGES_AWAY));
        assert!(!driver.is_finished(), "the images are gone, the window is not");
        world.window.set(WindowState::Gone);
        driver.tick(&world.stage, 6100);
        assert!(driver.ended_quietly());
        for image in [&world.lock, &world.swap] {
            assert_eq!(image.0.set_source_calls.get(), 1, "no restore call");
            assert_eq!(
                image.0.calls_after_dead.get(),
                0,
                "no call at all after the images went away"
            );
        }
        assert!(no_error_line(&records), "{:?}", records.lines());
    }

    #[test]
    fn a_failing_swap_restores_the_fake_images_and_writes_the_error_line() {
        let world = world();
        world.swap.0.refuse_fill.set(true);
        let records = MemRecords::default();
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Always,
            Some(DecoderKind::Gif),
            26100,
            1000,
        );
        driver.tick(&world.stage, 0);
        assert!(driver.is_finished());
        let lines = records.lines();
        assert!(lines.iter().any(|line| line == "hook: error 0x80004005"), "{lines:?}");
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("hook: restored LockLogonImage")),
            "{lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("hook: restored SwapLockLogonImage")),
            "{lines:?}"
        );
        assert_eq!(lines.last().map(String::as_str), Some("hook: session stopped (error)"));
        let restored = lines.iter().position(|line| line.starts_with("hook: restored Swap"));
        let first = lines.iter().position(|line| line.starts_with("hook: restored Lock"));
        assert!(restored < first, "newest first: {lines:?}");
        assert_eq!(world.lock.0.source.get(), Some(1), "the original source is back");
        assert_eq!(world.swap.0.source.get(), Some(2), "the original source is back");
        assert_eq!(world.lock.0.stretch.get(), 1);
        // The elements are not known (the swap failed before the scan finished), so the last status is left as it was.
        assert!(records.0.borrow().status.is_none());
        assert!(
            world.stage.frames.borrow().is_empty(),
            "no frame reached a half-swapped screen"
        );
    }

    #[test]
    fn nothing_found_writes_the_not_found_status_for_this_build() {
        let mut world = world();
        world.stage.root = FakeNode {
            name: "Root",
            children: Vec::new(),
            image: None,
        };
        let records = MemRecords::default();
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Never,
            Some(DecoderKind::Gif),
            26100,
            1000,
        );
        for now in (0..=31_000).step_by(500) {
            driver.tick(&world.stage, now);
        }
        assert!(driver.is_finished());
        assert!(records.has_line("hook: error no lock screen image found within 30 s"));
        let status = records.0.borrow().status.clone().expect("a status");
        assert_eq!(status.elements, Some(Elements::NotFound));
        assert_eq!(status.end, Some(EndKind::FailSafe));
        assert_eq!((status.build, status.ubr), (26100, 1000));
    }

    #[test]
    fn a_not_found_status_for_this_build_keeps_the_next_start_inert() {
        let mut records = MemRecords::default();
        records.0.borrow_mut().status = Some(LockStatus {
            build: 26100,
            ubr: 1000,
            elements: Some(Elements::NotFound),
            decoder: Some(DecoderKind::Gif),
            end: Some(EndKind::FailSafe),
        });
        assert_eq!(preflight(&mut records, 26100, 1000), Preflight::NotFoundForThisBuild);
        assert!(records.has_line("hook: inert"));
        assert!(
            records.0.borrow().guard_history.is_empty(),
            "an inert start counts no strike"
        );
        // A new revision of Windows searches again, and so does another build.
        assert_eq!(preflight(&mut records, 26100, 1001), Preflight::Run);
        assert_eq!(preflight(&mut records, 26200, 1000), Preflight::Run);
        // Found on this build does not keep anything inert.
        records.0.borrow_mut().status = Some(LockStatus {
            build: 26100,
            ubr: 1000,
            elements: Some(Elements::Found),
            ..LockStatus::default()
        });
        assert_eq!(preflight(&mut records, 26100, 1000), Preflight::Run);
        // Two strikes keep it inert and the status says so.
        let mut guarded = MemRecords::with_guard(2);
        assert_eq!(preflight(&mut guarded, 26100, 1000), Preflight::CrashGuard);
        assert_eq!(
            guarded.0.borrow().status.as_ref().and_then(|status| status.elements),
            Some(Elements::CrashGuard)
        );
        let mut one = MemRecords::with_guard(1);
        assert_eq!(preflight(&mut one, 26100, 1000), Preflight::Run);
    }

    #[test]
    fn the_crash_guard_file_counts_a_start_and_resets_when_the_lock_ends() {
        // A start counts a strike; the end of the lock (the window gone) resets it.
        let world = world();
        world.window.set(WindowState::Gone);
        let records = MemRecords::with_guard(0);
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Never,
            Some(DecoderKind::Gif),
            26100,
            1000,
        );
        assert_eq!(records.0.borrow().guard_history, vec![1]);
        driver.tick(&world.stage, 0);
        assert!(driver.ended_quietly());
        assert_eq!(records.0.borrow().guard_history, vec![1, 0]);

        // A start after a start that never ended counts the second strike; a third start is inert and writes nothing.
        let records = MemRecords::with_guard(1);
        let driver: Driver<FakeStage, Never, MemRecords, FakeProbe> = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Never,
            Some(DecoderKind::Gif),
            26100,
            1000,
        );
        assert_eq!(records.0.borrow().guard_history, vec![2]);
        assert!(!driver.is_finished());
        let records = MemRecords::with_guard(2);
        let mut inert: Driver<FakeStage, Never, MemRecords, FakeProbe> = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Never,
            Some(DecoderKind::Gif),
            26100,
            1000,
        );
        assert!(inert.is_finished());
        assert!(records.0.borrow().guard_history.is_empty());
        inert.tick(&world.stage, 0);
        assert_eq!(world.lock.0.calls_after_dead.get(), 0);
        assert_eq!(
            records.0.borrow().status.as_ref().and_then(|status| status.elements),
            Some(Elements::CrashGuard)
        );
    }

    #[test]
    fn a_decoder_failure_stops_the_session_and_restores_nothing_it_never_swapped() {
        struct Broken;
        impl FrameSource for Broken {
            fn poll(&mut self, _now_ms: u64, _buffer: &mut Vec<u8>) -> FramePoll {
                FramePoll::Failed
            }
        }
        let world = world();
        let records = MemRecords::default();
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Broken,
            Some(DecoderKind::Software),
            26100,
            1000,
        );
        driver.tick(&world.stage, 0);
        assert!(driver.is_finished());
        assert!(records.has_line("hook: error the decoder failed"));
        assert!(records.has_line("hook: session stopped (decoder)"));
    }

    /// A frame source with a new frame at every poll that counts the holds it was told.
    struct Counting {
        holds: Rc<RefCell<Vec<bool>>>,
    }

    impl FrameSource for Counting {
        fn poll(&mut self, _now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll {
            buffer.clear();
            buffer.extend_from_slice(&[4, 5, 6, 255]);
            FramePoll::Ready
        }

        fn hold(&mut self, held: bool) {
            self.holds.borrow_mut().push(held);
        }
    }

    #[test]
    fn no_input_for_three_hundred_seconds_holds_the_frames_and_input_resumes_them() {
        let world = world();
        let records = MemRecords::default();
        let holds = Rc::new(RefCell::new(Vec::new()));
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Counting {
                holds: Rc::clone(&holds),
            },
            Some(DecoderKind::Software),
            26100,
            1000,
        );
        let written = || world.stage.frames.borrow().len();
        // The idle clock starts with the first tick; an input at 100 s starts it again, so the hold is due at 400 s.
        driver.tick(&world.stage, 0);
        let mut now = 1000;
        while now < 100_000 {
            driver.tick(&world.stage, now);
            now += 1000;
        }
        driver.note_input(100_000);
        while now < 400_000 {
            driver.tick(&world.stage, now);
            now += 1000;
        }
        assert!(
            written() > 300,
            "frames kept coming while input was recent: {}",
            written()
        );
        assert!(holds.borrow().is_empty(), "nothing was held yet: {:?}", holds.borrow());
        // 300 s after the last input the frames stop and the source is told.
        let before = written();
        while now < 450_000 {
            driver.tick(&world.stage, now);
            now += 1000;
        }
        assert_eq!(written(), before, "the hold came at 400 s: no frame after it");
        assert_eq!(*holds.borrow(), vec![true]);
        assert!(records.has_line("hook: idle hold"));
        // An input resumes them, within a tick.
        let held_count = written();
        driver.note_input(450_500);
        driver.tick(&world.stage, 451_000);
        assert_eq!(written(), held_count + 1, "a frame again");
        assert_eq!(*holds.borrow(), vec![true, false]);
        assert!(no_error_line(&records));
    }

    /// A decoder whose first frame comes at 500 ms.
    struct Late;

    impl FrameSource for Late {
        fn poll(&mut self, now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll {
            if now_ms < 500 {
                return FramePoll::Pending;
            }
            buffer.clear();
            buffer.extend_from_slice(&[9, 9, 9, 255]);
            FramePoll::Ready
        }
    }

    #[test]
    fn a_cached_first_frame_is_shown_before_the_decoder_has_one() {
        let world = world();
        let records = MemRecords::default();
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Late,
            Some(DecoderKind::Software),
            26100,
            1000,
        );
        driver.set_cached_frame(vec![7, 7, 7, 255]);
        let mut now = 0;
        while now < 400 {
            driver.tick(&world.stage, now);
            now += 33;
        }
        assert_eq!(
            *world.stage.frames.borrow(),
            vec![[7, 7, 7, 255]],
            "the cached frame, once, before the decoder has a frame"
        );
        assert!(
            !records.has_line("hook: first frame shown"),
            "the cached picture is not the decoder's first frame"
        );
        while now < 800 {
            driver.tick(&world.stage, now);
            now += 33;
        }
        let frames = world.stage.frames.borrow();
        assert_eq!(frames[0], [7, 7, 7, 255]);
        assert_eq!(
            frames.last().copied(),
            Some([9, 9, 9, 255]),
            "the decoder's frame replaced it"
        );
        assert_eq!(frames.iter().filter(|frame| **frame == [7, 7, 7, 255]).count(), 1);
        assert!(records.has_line("hook: first frame shown"));
    }

    /// A decoder with a new frame every `interval` ms, at its multiples (a 20 fps GIF is 50 ms, a 15 fps video 66 ms).
    struct Every {
        interval: u64,
        next: u64,
    }

    impl Every {
        fn new(interval: u64) -> Self {
            Self { interval, next: 0 }
        }
    }

    impl FrameSource for Every {
        fn poll(&mut self, now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll {
            if now_ms < self.next {
                return FramePoll::Pending;
            }
            self.next = now_ms - now_ms % self.interval + self.interval;
            buffer.clear();
            buffer.extend_from_slice(&[3, 3, 3, 255]);
            FramePoll::Ready
        }
    }

    /// What every live lock must leave at the unlock (05-CONTEXT D-01 Round F confirmation 12, 05-114 C-a, 05-122 K1): an
    /// end line, no error line, and the end in the status, all written before anything else runs (LogonUI may end the
    /// process at once).
    fn the_unlock_is_recorded(records: &MemRecords) {
        let lines = records.lines();
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with(QUIET_END) || line.starts_with(IMAGES_AWAY)),
            "an end line: {lines:?}"
        );
        assert!(no_error_line(records), "no error line: {lines:?}");
        assert_eq!(
            records.0.borrow().status.as_ref().and_then(|status| status.end),
            Some(EndKind::Quiet),
            "the status has the end: {lines:?}"
        );
    }

    /// Ticks at the frame times of `interval` from 0 to 2000 ms; returns the time of the last tick.
    fn play(driver: &mut Driver<FakeStage, Every, MemRecords, FakeProbe>, world: &World, interval: u64) -> u64 {
        let mut now = 0;
        let mut last = 0;
        while now <= 2000 {
            driver.tick(&world.stage, now);
            last = now;
            now += interval;
        }
        assert!(driver.session().first_frame_shown());
        last
    }

    fn no_call_on_the_gone_images(world: &World) {
        for image in [&world.lock, &world.swap] {
            assert_eq!(image.0.calls_after_dead.get(), 0, "no call on a gone image");
            assert_eq!(image.0.set_source_calls.get(), 1, "one swap and no restore call");
        }
    }

    #[test]
    fn e2_a_frame_write_that_finds_the_xaml_gone_leaves_the_end_in_the_log_and_the_status() {
        // 05-114 E2 (H.264, 30 fps): the frame tick right after LogonUI took its XAML down found no content, the frame
        // write failed with 0x80004003, and LogonUI ended the process before anything else ran. The log had the line, the
        // status kept end: null.
        let world = world();
        let records = MemRecords::with_guard(0);
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Always,
            Some(DecoderKind::Hardware),
            26100,
            9974,
        );
        let mut now = 0;
        while now <= 2000 {
            driver.tick(&world.stage, now);
            now += 33;
        }
        assert!(driver.session().first_frame_shown());
        assert_eq!(
            records.0.borrow().status.as_ref().and_then(|status| status.end),
            None,
            "playing: no end yet"
        );
        world.no_content.set(true);
        world.dead.set(true);
        driver.tick(&world.stage, now);
        // LogonUI ends its process here: nothing else runs.
        the_unlock_is_recorded(&records);
        assert!(
            records
                .lines()
                .iter()
                .any(|line| line == "hook: the lock screen images went away (0x80004003)"),
            "{:?}",
            records.lines()
        );
        assert_eq!(
            records.0.borrow().guard,
            Some(0),
            "gone after a first frame: the guard is reset"
        );
        no_call_on_the_gone_images(&world);
    }

    #[test]
    fn e3_e4_a_tick_without_a_new_frame_sees_the_xaml_go_and_leaves_the_end() {
        // 05-114 E3 (GIF, a frame every 50 ms) and E4 (15 fps video, 66 ms): LogonUI took its XAML down between two frames
        // and ended the process before the next one. What ran in between was a tick with no new frame and no XAML call,
        // so nothing was seen and nothing written.
        for interval in [50, 66] {
            let world = world();
            let records = MemRecords::with_guard(0);
            let mut driver = Driver::new(
                records.clone(),
                FakeProbe(Rc::clone(&world.window)),
                Every::new(interval),
                Some(DecoderKind::Gif),
                26100,
                9974,
            );
            let last = play(&mut driver, &world, interval);
            let frames = world.stage.frames.borrow().len();
            world.no_content.set(true);
            world.dead.set(true);
            // The worker's tick, 10 ms later: the next frame is not due yet.
            driver.tick(&world.stage, last + 10);
            the_unlock_is_recorded(&records);
            assert_eq!(records.0.borrow().guard, Some(0), "interval {interval}");
            assert_eq!(
                world.stage.frames.borrow().len(),
                frames,
                "no frame reached the gone XAML"
            );
            no_call_on_the_gone_images(&world);
        }
    }

    #[test]
    fn a_message_logonui_takes_between_two_ticks_is_enough_to_see_the_xaml_go() {
        // The same order when the only thing the UI thread does before the process ends is take one of LogonUI's own
        // messages (the hook sees every one): the probe runs there too.
        let world = world();
        let records = MemRecords::with_guard(0);
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Every::new(66),
            Some(DecoderKind::Software),
            26100,
            9974,
        );
        let last = play(&mut driver, &world, 66);
        world.no_content.set(true);
        world.dead.set(true);
        driver.probe(&world.stage, last + PROBE_INTERVAL_MS);
        the_unlock_is_recorded(&records);
        assert_eq!(records.0.borrow().guard, Some(0));
        no_call_on_the_gone_images(&world);
    }

    #[test]
    fn the_window_destroyed_inside_logonui_ends_the_lock_quietly_with_no_tick_and_no_xaml_call() {
        // The order where LogonUI destroys its window without taking another message: the hook sees the destruction
        // while LogonUI sends it, before the process can end.
        for xaml_gone in [false, true] {
            let world = world();
            let records = MemRecords::with_guard(0);
            let mut driver = Driver::new(
                records.clone(),
                FakeProbe(Rc::clone(&world.window)),
                Every::new(50),
                Some(DecoderKind::Gif),
                26100,
                9974,
            );
            let last = play(&mut driver, &world, 50);
            if xaml_gone {
                world.no_content.set(true);
                world.dead.set(true);
            }
            let (roots, frames) = (world.stage.root_calls.get(), world.stage.frames.borrow().len());
            driver.window_gone(&world.stage, last + 10);
            assert!(driver.ended_quietly());
            assert!(
                records
                    .lines()
                    .iter()
                    .any(|line| line == "hook: the lock session ended (window gone)"),
                "{:?}",
                records.lines()
            );
            the_unlock_is_recorded(&records);
            assert_eq!(records.0.borrow().guard, Some(0), "a quiet end resets the guard");
            assert_eq!(world.stage.root_calls.get(), roots, "no XAML call");
            assert_eq!(world.stage.frames.borrow().len(), frames, "no frame");
            no_call_on_the_gone_images(&world);
            // Finished: a later tick or signal does nothing.
            let lines = records.lines().len();
            driver.window_gone(&world.stage, last + 20);
            driver.probe(&world.stage, last + 30);
            driver.tick(&world.stage, last + 40);
            assert_eq!(records.lines().len(), lines);
        }
    }

    #[test]
    fn a_hide_after_the_xaml_went_leaves_the_end_and_a_hide_while_playing_only_notes_it() {
        {
            // At the unlock: the hide comes after the XAML went, so the probe at the hide sees it.
            let world = world();
            let records = MemRecords::with_guard(0);
            let mut driver = Driver::new(
                records.clone(),
                FakeProbe(Rc::clone(&world.window)),
                Every::new(50),
                Some(DecoderKind::Gif),
                26100,
                9974,
            );
            let last = play(&mut driver, &world, 50);
            world.no_content.set(true);
            world.dead.set(true);
            driver.window_hidden(&world.stage, last + 1);
            the_unlock_is_recorded(&records);
            assert!(records.has_line(IMAGES_AWAY));
            no_call_on_the_gone_images(&world);
        }

        // During the lock: a hide is noted, ends nothing, and no XAML call is made while the window stays hidden.
        let world = world();
        let records = MemRecords::with_guard(0);
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Every::new(50),
            Some(DecoderKind::Gif),
            26100,
            9974,
        );
        let last = play(&mut driver, &world, 50);
        world.window.set(WindowState::Hidden);
        driver.window_hidden(&world.stage, last + 1);
        assert!(records.has_line(WINDOW_HIDDEN_LINE));
        assert!(!records.has_line(QUIET_END) && !records.has_line(IMAGES_AWAY));
        assert_eq!(records.0.borrow().status.as_ref().and_then(|status| status.end), None);
        let (roots, frames) = (world.stage.root_calls.get(), world.stage.frames.borrow().len());
        for now in (last + 10..last + 1000).step_by(10) {
            driver.tick(&world.stage, now);
            driver.probe(&world.stage, now + 5);
        }
        assert_eq!(world.stage.root_calls.get(), roots, "no XAML call while hidden");
        assert_eq!(world.stage.frames.borrow().len(), frames);
        world.window.set(WindowState::Visible);
        driver.tick(&world.stage, last + 1000);
        driver.tick(&world.stage, last + 1050);
        assert!(world.stage.frames.borrow().len() > frames, "shown again: frames again");
        assert_eq!(
            records
                .lines()
                .iter()
                .filter(|line| *line == WINDOW_HIDDEN_LINE)
                .count(),
            1
        );
        assert!(no_error_line(&records));
    }

    #[test]
    fn content_missing_for_a_moment_while_the_xaml_lives_costs_one_rewrite_and_ends_nothing() {
        let world = world();
        let records = MemRecords::with_guard(0);
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Every::new(50),
            Some(DecoderKind::Gif),
            26100,
            9974,
        );
        let last = play(&mut driver, &world, 50);
        let frames = world.stage.frames.borrow().len();
        world.no_content.set(true);
        driver.probe(&world.stage, last + 10);
        assert_eq!(
            world.stage.frames.borrow().len(),
            frames + 1,
            "the shown frame, written again"
        );
        assert_eq!(world.stage.frames.borrow().last().copied(), Some([3, 3, 3, 255]));
        assert!(!records.has_line(QUIET_END) && !records.has_line(IMAGES_AWAY));
        assert_eq!(driver.session().phase(), Phase::Showing);
        assert_eq!(records.0.borrow().status.as_ref().and_then(|status| status.end), None);
        world.no_content.set(false);
        driver.tick(&world.stage, last + 50);
        assert_eq!(world.stage.frames.borrow().len(), frames + 2, "playing on");
        assert!(no_error_line(&records));
    }

    #[test]
    fn the_probe_runs_only_while_the_frames_show_at_most_every_interval_and_never_trips_the_fail_safe() {
        let world = world();
        let records = MemRecords::with_guard(0);
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Never,
            Some(DecoderKind::Gif),
            26100,
            9974,
        );
        driver.probe(&world.stage, 0);
        assert_eq!(world.stage.root_calls.get(), 0, "nothing is swapped yet");
        driver.tick(&world.stage, 0);
        assert_eq!(driver.session().phase(), Phase::Showing);
        let roots = world.stage.root_calls.get();
        driver.probe(&world.stage, 100);
        assert_eq!(world.stage.root_calls.get(), roots + 1);
        driver.probe(&world.stage, 100 + PROBE_INTERVAL_MS - 1);
        assert_eq!(world.stage.root_calls.get(), roots + 1, "not again so soon");
        driver.probe(&world.stage, 100 + PROBE_INTERVAL_MS);
        assert_eq!(world.stage.root_calls.get(), roots + 2);
        // An error that does not mean "gone" is left to the scan: the probe writes nothing and stops nothing.
        world.stage.root_error.set(Some(E_FAIL));
        driver.probe(&world.stage, 200);
        assert!(!driver.is_finished());
        assert!(no_error_line(&records), "{:?}", records.lines());
        driver.tick(&world.stage, 1000);
        assert!(driver.is_finished(), "the scan decides, by the rules of 05-109");
        assert!(records.has_line("hook: error 0x80004005"));
    }

    #[test]
    fn before_the_decoders_first_frame_the_cached_frame_confirms_that_the_xaml_went() {
        // A very quick unlock: the cached first frame is on the images, the decoder has not shown its own yet.
        let world = world();
        let records = MemRecords::with_guard(0);
        let mut driver = Driver::new(
            records.clone(),
            FakeProbe(Rc::clone(&world.window)),
            Late,
            Some(DecoderKind::Software),
            26100,
            9974,
        );
        driver.set_cached_frame(vec![7, 7, 7, 255]);
        driver.tick(&world.stage, 0);
        driver.tick(&world.stage, 100);
        assert!(records.has_line("hook: cached first frame shown"));
        assert!(!driver.session().first_frame_shown());
        world.no_content.set(true);
        world.dead.set(true);
        driver.probe(&world.stage, 200);
        the_unlock_is_recorded(&records);
        assert_eq!(
            records.0.borrow().guard,
            Some(1),
            "no first frame of the decoder in this session: the strike stays (confirmation 11)"
        );
        no_call_on_the_gone_images(&world);
    }

    #[test]
    fn the_hidden_line_is_neither_an_end_line_nor_an_error_line() {
        assert!(!WINDOW_HIDDEN_LINE.starts_with(QUIET_END));
        assert!(!WINDOW_HIDDEN_LINE.starts_with(IMAGES_AWAY));
        assert!(
            !ERROR_VOCABULARY
                .iter()
                .any(|start| WINDOW_HIDDEN_LINE.starts_with(start))
        );
    }
}

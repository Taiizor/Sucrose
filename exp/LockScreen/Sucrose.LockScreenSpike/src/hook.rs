//! The worker and the hook of the spike (S1): synthetic frames onto the LogonUI lock screen images.
//!
//! `start_worker` is called from `SetUsageScenario` (never from `DllMain`) once per process, only inside `LogonUI.exe` and
//! only while the config is armed. It starts one thread that waits up to 30 s for the window of class
//! `LogonUI Logon Window`, installs a `WH_GETMESSAGE` hook on that window's thread and posts a registered message to it
//! 30 times a second; the hook procedure (running on the XAML UI thread) finds the XAML images `LockLogonImage` and
//! `SwapLockLogonImage`, keeps their original sources, swaps in a 960x540 `WriteableBitmap` and writes a generated frame
//! into it on every tick. Any error, the stop flag, the end of the dead-man time or a vanished window restores the original
//! sources and stops for good (until LogonUI ends).
//!
//! The pure parts (the frame generator, the tree search over plain data, the fail-safe state machine, the give-up rule and
//! the fps meter) are tested here; the XAML and Win32 parts can only run inside LogonUI (05-20).
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper; modified: ported from C++/Windhawk to Rust
//! (the `LogonUI Logon Window` search and the `WH_GETMESSAGE` hook flow, the `LockLogonImage`/`SwapLockLogonImage`
//! search, the fail-safe restore and the crash guard around the hook procedure), D-19.

use std::cell::RefCell;
use std::panic::catch_unwind;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Storage::Streams::IBuffer;
use windows::Win32::Foundation::{E_FAIL, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::WinRT::IBufferByteAccess;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumWindows, GetClassNameW, GetWindowThreadProcessId, HHOOK, IsWindow, MSG, PM_REMOVE,
    PostMessageW, RegisterWindowMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_GETMESSAGE,
};
use windows::core::{BOOL, Interface, PCWSTR, w};

use crate::xaml::Windows::UI::Xaml::Controls::Image;
use crate::xaml::Windows::UI::Xaml::Media::Imaging::WriteableBitmap;
use crate::xaml::Windows::UI::Xaml::Media::{ImageSource, Stretch, VisualTreeHelper};
use crate::xaml::Windows::UI::Xaml::{DependencyObject, FrameworkElement, Window};
use crate::{config, log, trust};

/// The width of the generated frame in pixels.
pub const FRAME_WIDTH: u32 = 960;
/// The height of the generated frame in pixels.
pub const FRAME_HEIGHT: u32 = 540;
/// Frames per second.
pub const FRAME_RATE: u64 = 30;
/// How deep the tree search goes below the root (the legacy hook used the same limit).
pub const MAX_DEPTH: usize = 60;
/// The `x:Name` of the two lock screen images.
pub const TARGET_NAMES: [&str; 2] = ["LockLogonImage", "SwapLockLogonImage"];
/// Give up when no image was ever found this long after the hook started (legacy fail-safe, 30 s).
pub const GIVE_UP_MS: u64 = 30_000;
/// The fps meter reports once after this long.
pub const FPS_WINDOW_MS: u64 = 5_000;
/// The class of the LogonUI window that owns the XAML island.
const LOGON_WINDOW_CLASS: &str = "LogonUI Logon Window";

/// Why a frame could not be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The buffer is not exactly width x height x 4 bytes (or the size is zero).
    WrongSize {
        /// The bytes the size needs.
        expected: usize,
        /// The bytes the buffer has.
        got: usize,
    },
}

/// The fractional part of `value` (0 inclusive to 1 exclusive).
fn fract(value: f64) -> f64 {
    value - value.floor()
}

/// Writes the frame at time `t` (seconds) as BGRA into `out`: a gradient that moves with `t`, fully opaque.
pub fn frame(t: f64, width: u32, height: u32, out: &mut [u8]) -> Result<(), FrameError> {
    let expected = (width as usize) * (height as usize) * 4;
    if expected == 0 || out.len() != expected {
        return Err(FrameError::WrongSize {
            expected,
            got: out.len(),
        });
    }
    let (w, h) = (f64::from(width), f64::from(height));
    let blue = ((0.5 + 0.5 * (t * 1.3).sin()) * 255.0) as u8;
    let reds: Vec<u8> = (0..width)
        .map(|x| (fract(f64::from(x) / w + t * 0.25) * 255.0) as u8)
        .collect();
    for (y, row) in out.chunks_exact_mut(width as usize * 4).enumerate() {
        let green = (fract(y as f64 / h + t * 0.4) * 255.0) as u8;
        let (pixels, _) = row.as_chunks_mut::<4>();
        for (pixel, red) in pixels.iter_mut().zip(&reds) {
            *pixel = [blue, green, *red, 255];
        }
    }
    Ok(())
}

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
/// [`MAX_DEPTH`] are not visited.
pub fn find_named<N: TreeNode>(root: &N, names: &[&str]) -> Vec<Option<N>> {
    let mut found: Vec<Option<N>> = names.iter().map(|_| None).collect();
    search(root, 0, names, &mut found);
    found
}

/// The names of `names` that were found (the entries of `found` that are `Some`).
pub fn found_names<'a, N>(names: &[&'a str], found: &[Option<N>]) -> Vec<&'a str> {
    names
        .iter()
        .zip(found)
        .filter(|(_, node)| node.is_some())
        .map(|(name, _)| *name)
        .collect()
}

/// The phase of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Not started.
    Idle,
    /// Running: swaps may be recorded.
    Running,
    /// Stopped for good: this process never starts again.
    Stopped,
}

/// What `Session::start` decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartResult {
    /// The session is now running.
    Started,
    /// It already runs: the call changed nothing.
    AlreadyRunning,
    /// The config is not armed: nothing starts.
    Disarmed,
    /// It ran and stopped: it does not start again in this process.
    Finished,
}

/// The fail-safe state machine: which images were swapped and whether the session may run.
#[derive(Debug)]
pub struct Session {
    phase: Phase,
    swapped: Vec<String>,
}

impl Session {
    /// A session that has not started.
    #[must_use]
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            swapped: Vec::new(),
        }
    }

    /// The current phase.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The names swapped so far, oldest first.
    #[must_use]
    pub fn swapped(&self) -> &[String] {
        &self.swapped
    }

    /// Starts when armed and not running or finished.
    pub fn start(&mut self, armed: bool) -> StartResult {
        match self.phase {
            Phase::Stopped => StartResult::Finished,
            Phase::Running => StartResult::AlreadyRunning,
            Phase::Idle if !armed => StartResult::Disarmed,
            Phase::Idle => {
                self.phase = Phase::Running;
                StartResult::Started
            }
        }
    }

    /// Remembers that `name` was swapped (only while running, once per name).
    pub fn record_swap(&mut self, name: &str) {
        if self.phase == Phase::Running && !self.swapped.iter().any(|known| known == name) {
            self.swapped.push(name.to_owned());
        }
    }

    /// An error: returns the names to restore, newest first, and stops for good.
    pub fn on_error(&mut self) -> Vec<String> {
        self.phase = Phase::Stopped;
        self.swapped.drain(..).rev().collect()
    }

    /// A normal stop: same restore list as an error.
    pub fn stop(&mut self) -> Vec<String> {
        self.on_error()
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

/// True when no image was ever found and `elapsed_ms` reached [`GIVE_UP_MS`].
#[must_use]
pub fn should_give_up(elapsed_ms: u64, ever_found: bool) -> bool {
    !ever_found && elapsed_ms >= GIVE_UP_MS
}

/// One fps report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FpsReport {
    /// Frames counted.
    pub frames: u64,
    /// Milliseconds the count covers.
    pub millis: u64,
}

impl FpsReport {
    /// Frames per second.
    #[must_use]
    pub fn per_second(&self) -> f64 {
        self.frames as f64 * 1000.0 / self.millis as f64
    }
}

/// Counts frames and reports once, [`FPS_WINDOW_MS`] after the first frame it counted. Frames are written only once
/// an image was swapped, so the time the search took before the first swap does not dilute the rate.
#[derive(Debug, Default)]
pub struct FpsMeter {
    start_ms: Option<u64>,
    frames: u64,
    reported: bool,
}

impl FpsMeter {
    /// A meter that starts with the first frame it counts.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts one frame at `now_ms`; returns the report when the window has just passed.
    pub fn tick(&mut self, now_ms: u64) -> Option<FpsReport> {
        let start_ms = *self.start_ms.get_or_insert(now_ms);
        self.frames += 1;
        let elapsed = now_ms.saturating_sub(start_ms);
        if self.reported || elapsed < FPS_WINDOW_MS {
            return None;
        }
        self.reported = true;
        Some(FpsReport {
            frames: self.frames,
            millis: elapsed,
        })
    }
}

/// The interval between ticks.
#[must_use]
pub fn tick_interval() -> Duration {
    Duration::from_millis(1000 / FRAME_RATE)
}

/// One lock screen image as the swap logic sees it: the XAML `Image` inside LogonUI, plain data in the tests. Two
/// elements are equal when they are the same object (COM identity for XAML), and so are two sources.
pub trait ImageElement: Clone + PartialEq {
    /// What the image shows (`ImageSource` in XAML).
    type Source: Clone + PartialEq;
    /// How the image scales its source (`Stretch` in XAML).
    type Stretch: Copy;
    /// The current source; `None` when the image has none.
    fn source(&self) -> windows::core::Result<Option<Self::Source>>;
    /// Sets the source; `None` clears it.
    fn set_source(&self, source: Option<&Self::Source>) -> windows::core::Result<()>;
    /// The current stretch.
    fn stretch(&self) -> windows::core::Result<Self::Stretch>;
    /// Sets the stretch.
    fn set_stretch(&self, stretch: Self::Stretch) -> windows::core::Result<()>;
}

/// A WinRT getter's result with a null return read as `None`. The generated bindings turn a null interface into an
/// error without a code (`S_OK`): that means "not there (yet)", not a failure, so it must not trip the fail-safe.
pub fn null_as_none<T>(result: windows::core::Result<T>) -> windows::core::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(error),
    }
}

/// True on the ticks that scan the tree: once a second, also after both images were swapped, so a picture LogonUI sets
/// again or an element it rebuilds is noticed (legacy §4.3 keeps scanning at 1000 ms once both are found).
#[must_use]
pub fn scan_due(ticks: u64) -> bool {
    ticks.is_multiple_of(FRAME_RATE)
}

/// What `attach` did with one image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attach {
    /// Swapped for the first time.
    Attached,
    /// It still shows the frames: nothing changed.
    Kept,
    /// The same element showed another source (LogonUI set its own picture): that source is the new original and the
    /// frames are back.
    Reattached,
    /// A new element under the same name (LogonUI rebuilt it): the old one was restored if it still showed the frames,
    /// and the new one swapped.
    Replaced,
}

/// What one scan of the XAML tree did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scan {
    /// No root yet (LogonUI has not set the window or its content): a miss, tried again on a later tick; the give-up rule
    /// decides when to stop trying.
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

/// One swapped image: the element and what it showed before.
struct Swapped<I: ImageElement> {
    name: &'static str,
    image: I,
    original: Option<I::Source>,
    stretch: I::Stretch,
}

impl<I: ImageElement> Swapped<I> {
    /// Puts the original back while the image still shows `ours` (or when its source cannot be read: the frames must
    /// not stay); a source LogonUI set since is left alone.
    fn restore(&self, ours: &I::Source) -> Restore {
        let shows_ours = self
            .image
            .source()
            .map_or(true, |current| current.as_ref() == Some(ours));
        if !shows_ours {
            return Restore::LeftAsSet;
        }
        let source = self.image.set_source(self.original.as_ref());
        let stretch = self.image.set_stretch(self.stretch);
        if source.is_ok() && stretch.is_ok() {
            Restore::Restored
        } else {
            Restore::Failed
        }
    }
}

/// The images the spike has swapped and the session that decides when they go back: the fail-safe's whole state.
pub struct Swaps<I: ImageElement> {
    session: Session,
    entries: Vec<Swapped<I>>,
}

impl<I: ImageElement> Swaps<I> {
    /// No swaps yet, under `session` (normally one that has just started).
    #[must_use]
    pub fn new(session: Session) -> Self {
        Self {
            session,
            entries: Vec::new(),
        }
    }

    /// The session.
    #[must_use]
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// True when an image named `name` was swapped.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.name == name)
    }

    /// True when at least one image was swapped.
    #[must_use]
    pub fn any(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Makes `image` show `ours`, scaled with `fill`, unless it already does. A source that is not `ours` becomes the
    /// original to restore (on the same element the stretch from before the first swap is kept). The swap is recorded
    /// before the element changes, so a call that fails half-way (the source set, the stretch refused) still leaves the
    /// fail-safe the original to put back; a source that does not stick is an error.
    pub fn attach(
        &mut self,
        name: &'static str,
        image: I,
        ours: &I::Source,
        fill: I::Stretch,
    ) -> windows::core::Result<Attach> {
        let current = image.source()?;
        let mut outcome = Attach::Attached;
        let mut kept_stretch = None;
        if let Some(position) = self.entries.iter().position(|entry| entry.name == name) {
            if self.entries[position].image == image {
                if current.as_ref() == Some(ours) {
                    return Ok(Attach::Kept);
                }
                kept_stretch = Some(self.entries[position].stretch);
                outcome = Attach::Reattached;
            } else {
                self.entries[position].restore(ours);
                outcome = Attach::Replaced;
            }
            self.entries.remove(position);
        }
        let stretch = match kept_stretch {
            Some(stretch) => stretch,
            None => image.stretch()?,
        };
        self.session.record_swap(name);
        self.entries.push(Swapped {
            name,
            image: image.clone(),
            original: current,
            stretch,
        });
        image.set_source(Some(ours))?;
        if image.source()?.as_ref() != Some(ours) {
            return Err(windows::core::Error::new(E_FAIL, "the swap did not stick"));
        }
        image.set_stretch(fill)?;
        Ok(outcome)
    }

    /// Searches `root` for the target images and makes each one found show `ours` (see [`Self::attach`]); `image_of`
    /// turns a found node into its image. A missing root is a miss, not an error; so is a missing image.
    pub fn scan<N: TreeNode>(
        &mut self,
        root: Option<&N>,
        image_of: impl Fn(&N) -> windows::core::Result<I>,
        ours: &I::Source,
        fill: I::Stretch,
    ) -> windows::core::Result<Scan> {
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

    /// Stops the session for good and puts back, newest first, every image that still shows `ours`; returns what
    /// happened to each.
    pub fn restore_all(&mut self, ours: &I::Source) -> Vec<(&'static str, Restore)> {
        self.session.on_error();
        self.entries
            .drain(..)
            .rev()
            .map(|entry| (entry.name, entry.restore(ours)))
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The XAML side (runs on LogonUI's XAML UI thread, inside the message hook)
// ---------------------------------------------------------------------------------------------------------------

/// A XAML element as a [`TreeNode`].
#[derive(Clone)]
struct XamlNode(DependencyObject);

impl TreeNode for XamlNode {
    fn name(&self) -> String {
        self.0
            .cast::<FrameworkElement>()
            .and_then(|element| element.Name())
            .map(|name| name.to_string())
            .unwrap_or_default()
    }

    fn children(&self) -> Vec<Self> {
        let count = VisualTreeHelper::GetChildrenCount(&self.0).unwrap_or(0);
        (0..count)
            .filter_map(|index| VisualTreeHelper::GetChild(&self.0, index).ok())
            .map(Self)
            .collect()
    }
}

/// The XAML `Image` as an [`ImageElement`] (equality is COM identity, through the generated `PartialEq`).
#[derive(Clone, PartialEq)]
struct XamlImage(Image);

impl ImageElement for XamlImage {
    type Source = ImageSource;
    type Stretch = Stretch;

    fn source(&self) -> windows::core::Result<Option<ImageSource>> {
        null_as_none(self.0.Source())
    }

    fn set_source(&self, source: Option<&ImageSource>) -> windows::core::Result<()> {
        self.0.SetSource(source)
    }

    fn stretch(&self) -> windows::core::Result<Stretch> {
        self.0.Stretch()
    }

    fn set_stretch(&self, stretch: Stretch) -> windows::core::Result<()> {
        self.0.SetStretch(stretch)
    }
}

/// Everything the hook keeps on the XAML UI thread.
struct Ui {
    swaps: Swaps<XamlImage>,
    bitmap: WriteableBitmap,
    /// The bitmap as the source the images show.
    source: ImageSource,
    pixels: IBuffer,
    meter: FpsMeter,
    started: Instant,
    ticks: u64,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

/// The registered window message the worker posts (0 until registered).
static TICK_MESSAGE: AtomicU32 = AtomicU32::new(0);
/// Set by the worker: restore and stop.
static STOP: AtomicBool = AtomicBool::new(false);
/// Set by the UI thread when the session has stopped (restored or never started): the worker ends.
static UI_DONE: AtomicBool = AtomicBool::new(false);
/// Set once the worker thread was started in this process.
static STARTED: AtomicBool = AtomicBool::new(false);

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn armed_now() -> bool {
    trust::load_config().is_some_and(|config| config.is_armed(config::now()))
}

/// Puts back every image that still shows the frames (newest first) and stops the session for good.
fn restore_all(ui: &mut Ui, why: &str) {
    for (name, outcome) in ui.swaps.restore_all(&ui.source) {
        match outcome {
            Restore::Restored => log(&format!("hook: restored {name} ({why})")),
            Restore::LeftAsSet => log(&format!("hook: left {name} as LogonUI set it ({why})")),
            Restore::Failed => log(&format!("hook: could not restore {name} ({why})")),
        }
    }
    log(&format!("hook: session stopped ({why})"));
    UI_DONE.store(true, Ordering::SeqCst);
}

/// The root of the XAML tree (`Window::Current().Content()`), or `None` while LogonUI has not set the window or its
/// content yet.
fn xaml_root() -> windows::core::Result<Option<XamlNode>> {
    let Some(window) = null_as_none(Window::Current())? else {
        return Ok(None);
    };
    let Some(content) = null_as_none(window.Content())? else {
        return Ok(None);
    };
    Ok(Some(XamlNode(content.cast::<DependencyObject>()?)))
}

/// Looks for the images and makes each one show the frames again where it does not (a first swap, a source LogonUI set
/// since, or a rebuilt element).
fn find_and_swap(ui: &mut Ui) -> windows::core::Result<()> {
    let root = xaml_root()?;
    let scan = ui.swaps.scan(
        root.as_ref(),
        |node| node.0.cast::<Image>().map(XamlImage),
        &ui.source,
        Stretch::UniformToFill,
    )?;
    match scan {
        Scan::NoRoot if ui.ticks == 0 => log("hook: no XAML content yet; looking again every second"),
        Scan::NoRoot => {}
        Scan::Searched(changes) => {
            for (name, change) in changes {
                match change {
                    Attach::Attached => log(&format!("hook: swapped {name}")),
                    Attach::Reattached => log(&format!("hook: re-attached {name} (LogonUI had set another source)")),
                    Attach::Replaced => log(&format!("hook: re-attached {name} (a new element)")),
                    Attach::Kept => {}
                }
            }
        }
    }
    Ok(())
}

/// Writes the next frame into the bitmap's pixel buffer.
fn write_frame(ui: &Ui) -> windows::core::Result<()> {
    let access = ui.pixels.cast::<IBufferByteAccess>()?;
    let length = ui.pixels.Length()? as usize;
    // SAFETY: the buffer belongs to `ui.bitmap`, which `ui` keeps alive; it has `length` bytes and nobody else touches
    // it while this thread, the XAML UI thread, runs the hook.
    let pixels = unsafe { std::slice::from_raw_parts_mut(access.Buffer()?, length) };
    let seconds = ui.started.elapsed().as_secs_f64();
    frame(seconds, FRAME_WIDTH, FRAME_HEIGHT, pixels).map_err(|_| windows::core::Error::from(E_FAIL))?;
    ui.bitmap.Invalidate()
}

fn tick(slot: &mut Option<Ui>, stop: bool) -> windows::core::Result<()> {
    if slot.is_none() {
        if stop || STOP.load(Ordering::SeqCst) {
            UI_DONE.store(true, Ordering::SeqCst);
            return Ok(());
        }
        let mut session = Session::new();
        if session.start(armed_now()) != StartResult::Started {
            log("hook: config not armed on the UI thread; nothing swapped");
            UI_DONE.store(true, Ordering::SeqCst);
            return Ok(());
        }
        let bitmap = WriteableBitmap::CreateInstanceWithDimensions(FRAME_WIDTH as i32, FRAME_HEIGHT as i32)?;
        let source = bitmap.cast::<ImageSource>()?;
        let pixels = bitmap.PixelBuffer()?;
        let started = Instant::now();
        log(&format!(
            "hook: first tick on the UI thread; bitmap {FRAME_WIDTH}x{FRAME_HEIGHT}"
        ));
        *slot = Some(Ui {
            swaps: Swaps::new(session),
            bitmap,
            source,
            pixels,
            meter: FpsMeter::new(),
            started,
            ticks: 0,
        });
    }
    let Some(ui) = slot.as_mut() else { return Ok(()) };
    if ui.swaps.session().phase() == Phase::Stopped {
        UI_DONE.store(true, Ordering::SeqCst);
        return Ok(());
    }
    if stop {
        restore_all(ui, "stop requested");
        return Ok(());
    }
    if scan_due(ui.ticks) {
        find_and_swap(ui)?;
    }
    if should_give_up(elapsed_ms(ui.started), ui.swaps.any()) {
        log("hook: no lock screen image found within 30 s");
        restore_all(ui, "nothing found");
        return Ok(());
    }
    ui.ticks += 1;
    if !ui.swaps.any() {
        return Ok(());
    }
    write_frame(ui)?;
    if let Some(report) = ui.meter.tick(elapsed_ms(ui.started)) {
        log(&format!(
            "hook: {} frames in {} ms = {:.1} fps (target {FRAME_RATE})",
            report.frames,
            report.millis,
            report.per_second()
        ));
    }
    Ok(())
}

/// Restores whatever is swapped after an error or a panic; never panics itself.
fn fail_safe(why: &str) {
    let _ = catch_unwind(|| {
        UI.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut()
                && let Some(ui) = slot.as_mut()
            {
                restore_all(ui, why);
                return;
            }
            UI_DONE.store(true, Ordering::SeqCst);
        });
    });
}

fn on_tick(stop: bool) {
    let outcome = catch_unwind(|| UI.with(|cell| tick(&mut cell.borrow_mut(), stop)));
    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            log(&format!("hook: error {error}"));
            fail_safe("error");
        }
        Err(_) => {
            log("hook: panic in the tick");
            fail_safe("panic");
        }
    }
}

/// The `WH_GETMESSAGE` hook procedure: runs on the XAML UI thread for every message that thread retrieves.
unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let message = TICK_MESSAGE.load(Ordering::SeqCst);
    if code >= 0 && message != 0 && wparam.0 == PM_REMOVE.0 as usize && lparam.0 != 0 {
        // SAFETY: for WH_GETMESSAGE with code >= 0, lparam points to the MSG the system is about to return.
        let msg = unsafe { &*(lparam.0 as *const MSG) };
        if msg.message == message {
            on_tick(msg.wParam.0 == 1);
        }
    }
    // SAFETY: passes the unchanged arguments on to the next hook, as the contract requires.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // A panic here would unwind out of an `extern "system"` callback and abort LogonUI: it ends as "go on enumerating".
    catch_unwind(move || {
        let mut class = [0u16; 64];
        // SAFETY: the buffer is valid for writes of its length.
        let length = unsafe { GetClassNameW(hwnd, &mut class) };
        let mut process = 0u32;
        // SAFETY: `process` is a valid out pointer.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
        // SAFETY: no arguments.
        let ours = process == unsafe { GetCurrentProcessId() };
        if ours && length > 0 && String::from_utf16_lossy(&class[..length as usize]) == LOGON_WINDOW_CLASS {
            // SAFETY: lparam is the address of the `Option<HWND>` that `find_logon_window` passed and keeps alive.
            unsafe { *(lparam.0 as *mut Option<HWND>) = Some(hwnd) };
            return BOOL(0);
        }
        BOOL(1)
    })
    .unwrap_or(BOOL(1))
}

fn find_logon_window() -> Option<HWND> {
    let mut found: Option<HWND> = None;
    // SAFETY: `enum_proc` only writes through the pointer while this call runs, and `found` outlives it. EnumWindows
    // reports an error when the callback stops the enumeration, which is the success path here.
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(&raw mut found as isize)) };
    found
}

fn own_module() -> windows::core::Result<HMODULE> {
    let mut module = HMODULE::default();
    // SAFETY: FROM_ADDRESS makes the second argument an address inside the module; UNCHANGED_REFCOUNT means no handle to
    // release; `module` is a valid out pointer.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(hook_proc as *const () as *const u16),
            &mut module,
        )?;
    }
    Ok(module)
}

fn worker() {
    log("hook: worker started");
    let begin = Instant::now();
    // SAFETY: the name is a valid null-terminated wide string.
    let message = unsafe { RegisterWindowMessageW(w!("SucroseLockScreenSpikeTick")) };
    if message == 0 {
        log("hook: RegisterWindowMessageW failed");
        return;
    }
    TICK_MESSAGE.store(message, Ordering::SeqCst);
    let window = loop {
        if let Some(window) = find_logon_window() {
            break window;
        }
        if should_give_up(elapsed_ms(begin), false) {
            log("hook: no LogonUI window within 30 s");
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    // SAFETY: `window` is a handle from EnumWindows; a null process pointer is allowed.
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    let module = match own_module() {
        Ok(module) => module,
        Err(error) => {
            log(&format!("hook: module handle failed: {error}"));
            return;
        }
    };
    // SAFETY: `hook_proc` lives in this DLL, which stays loaded (DllCanUnloadNow is always S_FALSE), and the thread id is
    // the one of the LogonUI window.
    let hook: HHOOK =
        match unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(hook_proc), Some(HINSTANCE(module.0)), thread) } {
            Ok(hook) => hook,
            Err(error) => {
                log(&format!("hook: SetWindowsHookExW failed: {error}"));
                return;
            }
        };
    log(&format!(
        "hook: installed on thread {thread}, {FRAME_RATE} ticks per second"
    ));
    let mut ticks = 0u64;
    loop {
        if STOP.load(Ordering::SeqCst) || UI_DONE.load(Ordering::SeqCst) {
            break;
        }
        // SAFETY: plain query on a window handle.
        if !unsafe { IsWindow(Some(window)) }.as_bool() {
            log("hook: the LogonUI window is gone");
            break;
        }
        if ticks.is_multiple_of(FRAME_RATE * 5) && !armed_now() {
            log("hook: the config is no longer armed");
            break;
        }
        // SAFETY: posting a registered message to a window handle that was just checked.
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
        ticks += 1;
        std::thread::sleep(tick_interval());
    }
    STOP.store(true, Ordering::SeqCst);
    // SAFETY: plain query on a window handle.
    if unsafe { IsWindow(Some(window)) }.as_bool() && !UI_DONE.load(Ordering::SeqCst) {
        // SAFETY: the same window and message as above; wparam 1 asks the hook to restore.
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(1), LPARAM(0)) };
        for _ in 0..30 {
            if UI_DONE.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    // SAFETY: `hook` came from SetWindowsHookExW above and is unhooked once.
    let unhooked = unsafe { UnhookWindowsHookEx(hook) };
    log(&format!("hook: worker finished, unhook={unhooked:?}"));
}

/// Starts the worker thread once per process; returns whether this call started it. Called from `SetUsageScenario` and
/// only when LogonUI hosts the DLL and the config is armed.
pub fn start_worker() -> bool {
    if STARTED.swap(true, Ordering::SeqCst) {
        return false;
    }
    let spawned = std::thread::Builder::new()
        .name("sucrose-lockscreen-spike".into())
        .spawn(|| {
            if catch_unwind(worker).is_err() {
                log("hook: panic in the worker");
                STOP.store(true, Ordering::SeqCst);
            }
        });
    if spawned.is_err() {
        log("hook: could not spawn the worker thread");
    }
    spawned.is_ok()
}

/// Whether a worker was started in this process.
#[must_use]
pub fn worker_started() -> bool {
    STARTED.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use windows::Win32::Foundation::E_FAIL;

    use super::*;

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

    fn image_of(node: &Fake) -> windows::core::Result<FakeImage> {
        node.image.clone().ok_or_else(|| E_FAIL.into())
    }

    #[test]
    fn a_frame_fills_exactly_width_times_height_times_four_bytes_and_moves_with_time() {
        let (w, h) = (16u32, 8u32);
        let mut first = vec![0u8; (w * h * 4) as usize];
        let mut second = vec![0u8; (w * h * 4) as usize];
        frame(0.0, w, h, &mut first).expect("a right-sized buffer");
        frame(1.0, w, h, &mut second).expect("a right-sized buffer");
        assert_ne!(first, second, "the gradient moves between two times");
        assert!(
            first.chunks(4).all(|pixel| pixel[3] == 255),
            "every pixel is opaque (BGRA)"
        );
        assert!(first.iter().any(|&byte| byte != 0), "the frame is not black");
    }

    #[test]
    fn a_frame_is_the_same_for_the_same_time() {
        let mut a = vec![0u8; 4 * 4 * 4];
        let mut b = vec![0u8; 4 * 4 * 4];
        frame(2.5, 4, 4, &mut a).unwrap();
        frame(2.5, 4, 4, &mut b).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn a_frame_refuses_a_buffer_of_the_wrong_size() {
        let mut short = vec![0u8; 10];
        assert_eq!(
            frame(0.0, 4, 4, &mut short),
            Err(FrameError::WrongSize { expected: 64, got: 10 })
        );
        let mut long = vec![0u8; 65];
        assert!(frame(0.0, 4, 4, &mut long).is_err());
        let mut empty: Vec<u8> = Vec::new();
        assert!(frame(0.0, 0, 4, &mut empty).is_err(), "a zero width is refused too");
    }

    #[test]
    fn the_search_finds_both_images_at_any_depth_and_reports_which() {
        let tree = node(
            "root",
            vec![
                node("a", vec![node("b", vec![node("LockLogonImage", vec![])])]),
                node(
                    "c",
                    vec![node("d", vec![node("e", vec![node("SwapLockLogonImage", vec![])])])],
                ),
            ],
        );
        let found = find_named(&tree, &TARGET_NAMES);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].as_ref().map(TreeNode::name).as_deref(), Some("LockLogonImage"));
        assert_eq!(
            found[1].as_ref().map(TreeNode::name).as_deref(),
            Some("SwapLockLogonImage")
        );
        assert_eq!(
            found_names(&TARGET_NAMES, &found),
            vec!["LockLogonImage", "SwapLockLogonImage"]
        );
    }

    #[test]
    fn the_search_reports_only_what_exists() {
        let tree = node("root", vec![node("x", vec![node("SwapLockLogonImage", vec![])])]);
        let found = find_named(&tree, &TARGET_NAMES);
        assert!(found[0].is_none());
        assert!(found[1].is_some());
        assert_eq!(found_names(&TARGET_NAMES, &found), vec!["SwapLockLogonImage"]);
        let empty = find_named(&node("root", vec![]), &TARGET_NAMES);
        assert!(empty.iter().all(Option::is_none));
    }

    #[test]
    fn the_search_stops_at_the_depth_limit() {
        let mut deep = node("LockLogonImage", vec![]);
        for _ in 0..MAX_DEPTH {
            deep = node("wrapper", vec![deep]);
        }
        // The target now sits MAX_DEPTH levels below the root: one level past the last visited depth.
        let found = find_named(&node("root", vec![deep]), &TARGET_NAMES);
        assert!(
            found[0].is_none(),
            "a node deeper than {MAX_DEPTH} levels is not visited"
        );
        let mut near = node("LockLogonImage", vec![]);
        for _ in 0..(MAX_DEPTH - 2) {
            near = node("wrapper", vec![near]);
        }
        assert!(find_named(&node("root", vec![near]), &TARGET_NAMES)[0].is_some());
    }

    #[test]
    fn the_search_takes_the_first_of_two_nodes_with_the_same_name() {
        let tree = node(
            "root",
            vec![
                node("first", vec![node("LockLogonImage", vec![node("marker", vec![])])]),
                node("second", vec![node("LockLogonImage", vec![])]),
            ],
        );
        let found = find_named(&tree, &TARGET_NAMES);
        assert_eq!(
            found[0].as_ref().expect("found").children().len(),
            1,
            "the first match, in depth-first order"
        );
    }

    #[test]
    fn a_disarmed_config_means_no_start() {
        let mut session = Session::new();
        assert_eq!(session.start(false), StartResult::Disarmed);
        assert_eq!(session.phase(), Phase::Idle);
        assert_eq!(session.start(true), StartResult::Started, "arming later still starts");
        assert_eq!(session.phase(), Phase::Running);
    }

    #[test]
    fn a_second_start_while_running_is_ignored() {
        let mut session = Session::new();
        assert_eq!(session.start(true), StartResult::Started);
        session.record_swap("LockLogonImage");
        assert_eq!(session.start(true), StartResult::AlreadyRunning);
        assert_eq!(
            session.swapped(),
            ["LockLogonImage"],
            "the second start changed nothing"
        );
    }

    #[test]
    fn an_error_after_a_swap_restores_every_swapped_source_newest_first_and_stops() {
        let mut session = Session::new();
        session.start(true);
        session.record_swap("LockLogonImage");
        session.record_swap("SwapLockLogonImage");
        assert_eq!(session.on_error(), vec!["SwapLockLogonImage", "LockLogonImage"]);
        assert_eq!(session.phase(), Phase::Stopped);
        assert!(session.swapped().is_empty());
        assert!(session.on_error().is_empty(), "nothing is restored twice");
    }

    #[test]
    fn a_stopped_session_never_starts_again_in_the_same_process() {
        let mut session = Session::new();
        session.start(true);
        session.on_error();
        assert_eq!(session.start(true), StartResult::Finished);
        session.record_swap("LockLogonImage");
        assert!(session.swapped().is_empty(), "no swap is recorded after the stop");
    }

    #[test]
    fn a_normal_stop_restores_like_an_error() {
        let mut session = Session::new();
        session.start(true);
        session.record_swap("LockLogonImage");
        assert_eq!(session.stop(), vec!["LockLogonImage"]);
        assert_eq!(session.phase(), Phase::Stopped);
    }

    #[test]
    fn an_error_before_any_swap_stops_with_nothing_to_restore() {
        let mut session = Session::new();
        session.start(true);
        assert!(session.on_error().is_empty());
        assert_eq!(session.phase(), Phase::Stopped);
    }

    /// A fake image: its source and stretch as plain numbers, a switch that makes `set_stretch` fail and one that makes
    /// `set_source` not stick. Two handles are equal when they share the state (the same element).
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
    }

    impl ImageElement for FakeImage {
        type Source = u32;
        type Stretch = u8;

        fn source(&self) -> windows::core::Result<Option<u32>> {
            Ok(self.0.source.get())
        }

        fn set_source(&self, source: Option<&u32>) -> windows::core::Result<()> {
            if !self.0.ignore_source.get() {
                self.0.source.set(source.copied());
            }
            Ok(())
        }

        fn stretch(&self) -> windows::core::Result<u8> {
            Ok(self.0.stretch.get())
        }

        fn set_stretch(&self, stretch: u8) -> windows::core::Result<()> {
            if self.0.refuse_stretch.get() {
                return Err(E_FAIL.into());
            }
            self.0.stretch.set(stretch);
            Ok(())
        }
    }

    /// The spike's bitmap and the stretch it sets, as the fake's plain numbers.
    const OURS: u32 = 99;
    const FILL: u8 = 3;

    fn running_swaps() -> Swaps<FakeImage> {
        let mut session = Session::new();
        session.start(true);
        Swaps::new(session)
    }

    #[test]
    fn a_swap_that_fails_after_the_source_was_set_is_still_restored() {
        let image = FakeImage::showing(Some(7), 1);
        image.0.refuse_stretch.set(true);
        let mut swaps = running_swaps();
        assert!(swaps.attach("LockLogonImage", image.clone(), &OURS, FILL).is_err());
        assert_eq!(
            image.now(),
            (Some(OURS), 1),
            "the source changed before the stretch failed"
        );
        assert!(
            swaps.has("LockLogonImage"),
            "the half-done swap is known to the fail-safe"
        );
        image.0.refuse_stretch.set(false);
        assert_eq!(swaps.restore_all(&OURS), vec![("LockLogonImage", Restore::Restored)]);
        assert_eq!(image.now(), (Some(7), 1), "the original picture is back");
        assert_eq!(swaps.session().phase(), Phase::Stopped);
    }

    #[test]
    fn restore_puts_every_original_back_newest_first_and_an_empty_source_stays_empty() {
        let first = FakeImage::showing(Some(7), 1);
        let second = FakeImage::showing(None, 2);
        let mut swaps = running_swaps();
        swaps
            .attach("LockLogonImage", first.clone(), &OURS, FILL)
            .expect("attach");
        swaps
            .attach("SwapLockLogonImage", second.clone(), &OURS, FILL)
            .expect("attach");
        assert_eq!((first.now(), second.now()), ((Some(OURS), FILL), (Some(OURS), FILL)));
        assert_eq!(
            swaps.restore_all(&OURS),
            vec![
                ("SwapLockLogonImage", Restore::Restored),
                ("LockLogonImage", Restore::Restored)
            ]
        );
        assert_eq!((first.now(), second.now()), ((Some(7), 1), (None, 2)));
        assert!(swaps.restore_all(&OURS).is_empty(), "nothing is restored twice");
    }

    #[test]
    fn a_picture_logonui_set_after_the_swap_is_left_alone_on_restore() {
        let image = FakeImage::showing(Some(7), 1);
        let mut swaps = running_swaps();
        swaps
            .attach("LockLogonImage", image.clone(), &OURS, FILL)
            .expect("attach");
        image.0.source.set(Some(42));
        assert_eq!(swaps.restore_all(&OURS), vec![("LockLogonImage", Restore::LeftAsSet)]);
        assert_eq!(
            image.now().0,
            Some(42),
            "LogonUI's newer picture is not replaced by the stale original"
        );
    }

    #[test]
    fn a_rescan_reattaches_an_image_whose_source_logonui_replaced() {
        let lock = FakeImage::showing(Some(7), 1);
        let tree = node("root", vec![image_node("LockLogonImage", &lock)]);
        let mut swaps = running_swaps();
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL).expect("searched"),
            Scan::Searched(vec![("LockLogonImage", Attach::Attached)])
        );
        lock.0.source.set(Some(42));
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL).expect("searched"),
            Scan::Searched(vec![("LockLogonImage", Attach::Reattached)]),
            "the re-scan notices the new picture"
        );
        assert_eq!(lock.now(), (Some(OURS), FILL), "the frames are back");
        assert_eq!(swaps.restore_all(&OURS), vec![("LockLogonImage", Restore::Restored)]);
        assert_eq!(
            lock.now(),
            (Some(42), 1),
            "the restore brings LogonUI's newer picture and the stretch from before the first swap"
        );
    }

    #[test]
    fn a_rebuilt_element_is_swapped_and_the_old_one_restored() {
        let old = FakeImage::showing(Some(7), 1);
        let new = FakeImage::showing(Some(8), 2);
        let mut swaps = running_swaps();
        let before = node("root", vec![image_node("LockLogonImage", &old)]);
        swaps.scan(Some(&before), image_of, &OURS, FILL).expect("searched");
        let after = node("root", vec![image_node("LockLogonImage", &new)]);
        assert_eq!(
            swaps.scan(Some(&after), image_of, &OURS, FILL).expect("searched"),
            Scan::Searched(vec![("LockLogonImage", Attach::Replaced)])
        );
        assert_eq!(old.now(), (Some(7), 1), "the old element got its picture back");
        assert_eq!(new.now(), (Some(OURS), FILL));
        swaps.restore_all(&OURS);
        assert_eq!(new.now(), (Some(8), 2));
    }

    #[test]
    fn a_source_that_does_not_stick_is_an_error_and_the_image_is_left_as_it_was() {
        let image = FakeImage::showing(Some(7), 1);
        image.0.ignore_source.set(true);
        let mut swaps = running_swaps();
        assert!(swaps.attach("LockLogonImage", image.clone(), &OURS, FILL).is_err());
        assert_eq!(swaps.restore_all(&OURS), vec![("LockLogonImage", Restore::LeftAsSet)]);
        assert_eq!(image.now(), (Some(7), 1), "neither the source nor the stretch changed");
    }

    #[test]
    fn the_tree_is_scanned_once_a_second_also_after_both_images_were_swapped() {
        for ticks in [0, FRAME_RATE, 2 * FRAME_RATE, 100 * FRAME_RATE] {
            assert!(scan_due(ticks), "tick {ticks}");
        }
        for ticks in [1, FRAME_RATE - 1, FRAME_RATE + 1] {
            assert!(!scan_due(ticks), "tick {ticks}");
        }
    }

    #[test]
    fn a_null_from_a_winrt_getter_is_none_and_a_real_error_stays_an_error() {
        assert_eq!(null_as_none(Ok::<u8, windows::core::Error>(5)).ok(), Some(Some(5)));
        assert_eq!(
            null_as_none::<u8>(Err(windows::core::Error::empty())).ok(),
            Some(None),
            "a null interface (no error code) is not there yet"
        );
        assert_eq!(
            null_as_none::<u8>(Err(E_FAIL.into())).map_err(|error| error.code()),
            Err(E_FAIL)
        );
    }

    #[test]
    fn a_missing_xaml_root_is_a_miss_and_a_later_scan_still_swaps() {
        let mut swaps = running_swaps();
        assert_eq!(
            swaps
                .scan(None::<&Fake>, image_of, &OURS, FILL)
                .expect("a miss is no error"),
            Scan::NoRoot
        );
        assert_eq!(swaps.session().phase(), Phase::Running, "the session keeps running");
        assert!(!swaps.any());
        let lock = FakeImage::showing(Some(1), 0);
        let swap = FakeImage::showing(Some(2), 0);
        let tree = node(
            "root",
            vec![
                image_node("LockLogonImage", &lock),
                node("x", vec![image_node("SwapLockLogonImage", &swap)]),
            ],
        );
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL).expect("searched"),
            Scan::Searched(vec![
                ("LockLogonImage", Attach::Attached),
                ("SwapLockLogonImage", Attach::Attached)
            ])
        );
        assert_eq!((lock.now(), swap.now()), ((Some(OURS), FILL), (Some(OURS), FILL)));
        assert_eq!(
            swaps.scan(Some(&tree), image_of, &OURS, FILL).expect("searched"),
            Scan::Searched(Vec::new()),
            "images that still show the frames are kept as they are"
        );
    }

    #[test]
    fn the_search_gives_up_after_thirty_seconds_without_ever_finding_an_image() {
        assert!(!should_give_up(29_999, false));
        assert!(should_give_up(30_000, false));
        assert!(
            !should_give_up(120_000, true),
            "once found, a later miss is not a give-up"
        );
    }

    #[test]
    fn the_hook_procedure_and_the_window_callback_run_inside_catch_unwind() {
        // Both are `extern "system"` callbacks that Windows calls inside LogonUI: a panic must not unwind out of them.
        let source = include_str!("hook.rs");
        for (start, guard) in [
            ("unsafe extern \"system\" fn enum_proc(", "catch_unwind("),
            ("fn on_tick(", "catch_unwind("),
            ("unsafe extern \"system\" fn hook_proc(", "on_tick("),
        ] {
            let at = source.find(start).expect("the function");
            let rest = &source[at..];
            let body = &rest[..rest.find("\n}\n").expect("the end of the function")];
            assert!(body.contains(guard), "{start} lacks {guard}");
        }
    }

    #[test]
    fn the_fps_meter_reports_once_after_five_seconds() {
        let mut meter = FpsMeter::new();
        for step in 0..100u64 {
            assert_eq!(
                meter.tick(1_000 + step * 33),
                None,
                "still inside the first five seconds"
            );
        }
        let report = meter.tick(6_000).expect("five seconds have passed");
        assert_eq!(report.frames, 101);
        assert_eq!(report.millis, 5_000);
        assert_eq!(meter.tick(6_033), None, "reported once only");
        assert!((report.per_second() - 20.2).abs() < 0.01);
    }

    #[test]
    fn the_fps_meter_measures_from_the_first_swapped_frame_not_from_the_first_tick() {
        // The images were found 3 s after the hook's first tick; frames follow at 30 per second from there.
        let mut meter = FpsMeter::new();
        let reports: Vec<(u64, FpsReport)> = (0..400u64)
            .filter_map(|frame| {
                let now = 3_000 + frame * 1000 / FRAME_RATE;
                meter.tick(now).map(|report| (now, report))
            })
            .collect();
        assert_eq!(reports.len(), 1, "one report only");
        let (at, report) = reports[0];
        assert!(at >= 8_000, "five seconds of frames come first: {at}");
        let fps = report.per_second();
        assert!((29.0..=31.0).contains(&fps), "a true 30 fps reads as {fps}");

        // A first frame after more than five seconds of searching is no report of its own (it was 0.2 fps).
        let mut late = FpsMeter::new();
        assert_eq!(late.tick(5_100), None);
        assert_eq!(late.tick(10_099), None);
        assert!(late.tick(10_100).is_some());
    }
}

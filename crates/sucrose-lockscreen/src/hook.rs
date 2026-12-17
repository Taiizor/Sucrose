//! The worker and the hook inside `LogonUI.exe` (D-068): real frames on the lock screen images.
//!
//! `start_worker` is called from `SetUsageScenario` (never from a `DllMain`) once per process, only inside `LogonUI.exe`,
//! only in a protected folder and only when the config says live playback is on. It starts one thread that waits up to
//! 30 s for the window of class `LogonUI Logon Window` of its own process, installs a `WH_GETMESSAGE` hook on that window's
//! thread and posts a registered message to it when the frame thread has a new frame, every [`TICK_INTERVAL`] while no
//! tick is pending, and once a second. The hook procedure runs on the XAML UI thread and hands every tick to the tested
//! [`Driver`]: it finds the images `LockLogonImage` and `SwapLockLogonImage`, swaps in Sucrose's `WriteableBitmap`
//! (`UniformToFill`) and copies each new frame into it; every other message the thread takes runs the driver's liveness
//! probe. A `WH_CALLWNDPROC` hook on the same thread sees LogonUI destroy or hide its window while it sends that, so the
//! end of the lock is written before the process can end (05-114 showed LogonUI ending a moment after its XAML went). The
//! frames come from a thread of their own (the GIF decoder or the Media Foundation video decoder, paced by the frame
//! delays and presentation times).
//!
//! The XAML and Win32 parts can only run inside LogonUI: they are compiled and source-tested here, and first run in the
//! Windows Sandbox (05-114). The driver, the state machine, the decoder and the records they use are tested on fakes.
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper, through the Round A spike
//! (`exp/LockScreen/Sucrose.LockScreenSpike/src/hook.rs`); modified: ported from C++/Windhawk to Rust (the host check, the
//! `LogonUI Logon Window` search and the `WH_GETMESSAGE` hook flow, the `LockLogonImage`/`SwapLockLogonImage` search, the
//! fail-safe restore and the crash guard around the hook procedure), with a testable driver, real GIF frames and the clean
//! end of the session at the unlock (D-19).

use std::cell::RefCell;
use std::ffi::c_void;
use std::io::BufReader;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use sucrose_core::lock_screen::{CACHE_FOLDER, DecoderKind, Elements, EndKind, Fit, LockStatus, MediumKind};
use windows::Storage::Streams::IBuffer;
use windows::Win32::Foundation::{E_FAIL, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleHandleExW,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::WinRT::IBufferByteAccess;
use windows::Win32::UI::WindowsAndMessaging::{
    CWPSTRUCT, CallNextHookEx, EnumWindows, GetClassNameW, GetSystemMetrics, GetWindowThreadProcessId, HHOOK, IsWindow,
    IsWindowVisible, MSG, PM_REMOVE, PostMessageW, PostThreadMessageW, RegisterWindowMessageW, SM_CXSCREEN,
    SM_CYSCREEN, SWP_HIDEWINDOW, SetWindowsHookExW, UnhookWindowsHookEx, WH_CALLWNDPROC, WH_GETMESSAGE, WINDOWPOS,
    WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_WINDOWPOSCHANGED,
};
use windows::core::{BOOL, Interface, PCWSTR, w};

use crate::audio::{AudioPlayer, wants_audio};
use crate::cache;
use crate::canvas::Canvas;
use crate::driver::{Driver, FramePoll, FrameSource, RecordSink, Stage, WindowProbe};
use crate::gif::{GifPlayer, GifSource, Opener, ReadSeek};
use crate::record::FileRecords;
use crate::session::{ElementError, GIVE_UP_MS, ImageElement, TreeNode, WindowState, find_named};
use crate::trust::{Open, PROTECTED, Trust};
use crate::video::{VideoPath, VideoSource};
use crate::xaml::Windows::UI::Xaml::Controls::Image;
use crate::xaml::Windows::UI::Xaml::Media::Imaging::WriteableBitmap;
use crate::xaml::Windows::UI::Xaml::Media::{ImageSource, Stretch, VisualTreeHelper};
use crate::xaml::Windows::UI::Xaml::{DependencyObject, FrameworkElement, UIElement, Visibility, Window};

/// The class of the LogonUI window that owns the XAML island.
const LOGON_WINDOW_CLASS: &str = "LogonUI Logon Window";

/// The `x:Name`s that tell the password screen from the lock screen (legacy section 4.3).
const PASSWORD_NAMES: [&str; 2] = ["LockScreenUserControl", "RequestCredentialUserControl"];

/// How long the worker waits for the UI thread to see the window go before it gives up and unhooks.
const WINDOW_GONE_WAIT: Duration = Duration::from_secs(5);

/// The worker's turn (longer where the system timer is coarser): it posts a tick each turn while none is pending, so the
/// UI thread runs the driver's liveness probe between frames too. In 05-114 LogonUI took its XAML down and ended within a
/// fraction of a second of the unlock, and a frame every 50 ms (a GIF) or 66 ms (a 15 fps video) never fell in between.
const TICK_INTERVAL: Duration = Duration::from_millis(10);

/// What the worker needs, decided in `SetUsageScenario` from the config and the status.
#[derive(Debug, Clone)]
pub struct Start {
    /// The folder of the DLL (the records are in it).
    pub folder: PathBuf,
    /// The protected copy of the medium.
    pub medium: PathBuf,
    /// What kind of medium it is.
    pub kind: MediumKind,
    /// The SHA-256 of the protected copy as the config holds it (empty when the config has none); part of the first-frame
    /// cache key, because every video lives at the same protected path.
    pub sha256: String,
    /// How it scales to the screen.
    pub fit: Fit,
    /// True when the sound is off (a GIF has none).
    pub muted: bool,
    /// The Windows build number.
    pub build: u32,
    /// The update build revision.
    pub ubr: u32,
}

/// The registered window message the worker and the frame thread post (0 until registered).
static TICK_MESSAGE: AtomicU32 = AtomicU32::new(0);
/// The LogonUI window (`HWND` as a number: a handle is not `Send`).
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The thread id of the XAML UI thread (the thread of the window).
static UI_THREAD: AtomicU32 = AtomicU32::new(0);
/// Set when the worker leaves: the frame thread and the UI thread stop.
static STOP: AtomicBool = AtomicBool::new(false);
/// Set by the UI thread when the session is over (ended, stopped or never started): the worker ends.
static UI_DONE: AtomicBool = AtomicBool::new(false);
/// Set when LogonUI sends its window `WM_DESTROY`: from then on the window counts as gone.
static WINDOW_DESTROYED: AtomicBool = AtomicBool::new(false);
/// Set once the worker was started in this process.
static STARTED: AtomicBool = AtomicBool::new(false);
/// Set while a tick (a new frame's or the worker's) is posted and the UI thread has not taken it yet (one pending at a time).
static PENDING: AtomicBool = AtomicBool::new(false);
/// Set by the UI thread while the lock screen is held (no input for 300 s): the frame thread stops decoding and the sound
/// fades out.
static HELD: AtomicBool = AtomicBool::new(false);
/// What the worker was started with.
static START: OnceLock<Start> = OnceLock::new();
/// The clock of the session (the start of the worker).
static CLOCK: OnceLock<Instant> = OnceLock::new();
/// The canvas and the physical screen width, read once.
static SCREEN: OnceLock<(Canvas, u32)> = OnceLock::new();
/// The newest frame the frame thread made, handed to the UI thread.
static SHARED: Mutex<Shared> = Mutex::new(Shared {
    frame: None,
    spare: Vec::new(),
    failed: false,
});

/// What the frame thread hands to the UI thread.
struct Shared {
    frame: Option<Vec<u8>>,
    spare: Vec<u8>,
    failed: bool,
}

fn elapsed_ms() -> u64 {
    CLOCK.get().map_or(0, |start| {
        u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
    })
}

/// The canvas for the primary screen and the physical width of the screen (read once, by whichever thread asks first).
fn screen() -> (Canvas, u32) {
    *SCREEN.get_or_init(|| {
        // SAFETY: plain system metric queries.
        let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let (width, height) = (u32::try_from(width).unwrap_or(0), u32::try_from(height).unwrap_or(0));
        (Canvas::for_screen((width, height)), width)
    })
}

fn element_error(error: &windows::core::Error) -> ElementError {
    ElementError(error.code().0)
}

/// A WinRT getter's result with a null return read as `None`. The generated bindings turn a null interface into an error
/// without a code (`S_OK`): that means "not there (yet)", not a failure, so it must not trip the fail-safe.
fn null_as_none<T>(result: windows::core::Result<T>) -> windows::core::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(error),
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

    fn source(&self) -> Result<Option<ImageSource>, ElementError> {
        null_as_none(self.0.Source()).map_err(|error| element_error(&error))
    }

    fn set_source(&self, source: Option<&ImageSource>) -> Result<(), ElementError> {
        self.0.SetSource(source).map_err(|error| element_error(&error))
    }

    fn stretch(&self) -> Result<Stretch, ElementError> {
        self.0.Stretch().map_err(|error| element_error(&error))
    }

    fn set_stretch(&self, stretch: Stretch) -> Result<(), ElementError> {
        self.0.SetStretch(stretch).map_err(|error| element_error(&error))
    }
}

/// The bitmap the images show, and the root of the tree.
struct XamlStage {
    bitmap: WriteableBitmap,
    source: ImageSource,
    pixels: IBuffer,
}

impl XamlStage {
    /// A bitmap of the canvas size, opaque black until the first frame.
    fn new(canvas: Canvas) -> windows::core::Result<Self> {
        let bitmap = WriteableBitmap::CreateInstanceWithDimensions(canvas.width as i32, canvas.height as i32)?;
        let source = bitmap.cast::<ImageSource>()?;
        let pixels = bitmap.PixelBuffer()?;
        let stage = Self { bitmap, source, pixels };
        let black = [0, 0, 0, 255].repeat(canvas.width as usize * canvas.height as usize);
        stage.copy(&black)?;
        Ok(stage)
    }

    fn copy(&self, bgra: &[u8]) -> windows::core::Result<()> {
        let access = self.pixels.cast::<IBufferByteAccess>()?;
        let length = self.pixels.Length()? as usize;
        if bgra.len() != length {
            return Err(E_FAIL.into());
        }
        // SAFETY: the buffer belongs to `self.bitmap`, which `self` keeps alive; it has `length` bytes and nobody else
        // touches it while this thread, the XAML UI thread, runs the hook.
        let pixels = unsafe { std::slice::from_raw_parts_mut(access.Buffer()?, length) };
        pixels.copy_from_slice(bgra);
        self.bitmap.Invalidate()
    }
}

impl Stage for XamlStage {
    type Node = XamlNode;
    type Image = XamlImage;

    fn root(&self) -> Result<Option<XamlNode>, ElementError> {
        let found = (|| -> windows::core::Result<Option<XamlNode>> {
            let Some(window) = null_as_none(Window::Current())? else {
                return Ok(None);
            };
            let Some(content) = null_as_none(window.Content())? else {
                return Ok(None);
            };
            Ok(Some(XamlNode(content.cast::<DependencyObject>()?)))
        })();
        found.map_err(|error| element_error(&error))
    }

    fn image_of(&self, node: &XamlNode) -> Result<XamlImage, ElementError> {
        node.0
            .cast::<Image>()
            .map(XamlImage)
            .map_err(|error| element_error(&error))
    }

    fn source(&self) -> &ImageSource {
        &self.source
    }

    fn fill(&self) -> Stretch {
        Stretch::UniformToFill
    }

    fn password_screen(&self, root: &XamlNode) -> bool {
        let found = find_named(root, &PASSWORD_NAMES);
        let visible = |node: &Option<XamlNode>| {
            node.as_ref().is_some_and(|node| {
                node.0
                    .cast::<UIElement>()
                    .and_then(|element| element.Visibility())
                    .is_ok_and(|visibility| visibility == Visibility::Visible)
            })
        };
        let credential_wide = found[1].as_ref().is_some_and(|node| {
            node.0
                .cast::<FrameworkElement>()
                .and_then(|element| element.ActualWidth())
                .is_ok_and(|width| width > 0.0)
        });
        // The credential control is visible with a width while the lock control is not (legacy section 4.3).
        !visible(&found[0]) && visible(&found[1]) && credential_wide
    }

    fn write_frame(&self, bgra: &[u8]) -> Result<(), ElementError> {
        self.copy(bgra).map_err(|error| element_error(&error))
    }
}

/// The frames the frame thread made, as the driver's frame source (on the UI thread).
struct SharedFrames;

impl FrameSource for SharedFrames {
    fn poll(&mut self, _now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll {
        let Ok(mut shared) = SHARED.lock() else {
            return FramePoll::Failed;
        };
        if shared.failed {
            return FramePoll::Failed;
        }
        match shared.frame.take() {
            Some(mut frame) => {
                std::mem::swap(buffer, &mut frame);
                shared.spare = frame;
                FramePoll::Ready
            }
            None => FramePoll::Pending,
        }
    }

    fn decoder(&self) -> Option<DecoderKind> {
        published_decoder()
    }

    fn hold(&mut self, held: bool) {
        HELD.store(held, Ordering::SeqCst);
    }
}

/// The state of the LogonUI window, from its handle.
struct HwndProbe;

impl WindowProbe for HwndProbe {
    fn state(&self) -> WindowState {
        if WINDOW_DESTROYED.load(Ordering::SeqCst) {
            return WindowState::Gone;
        }
        let window = HWND(WINDOW.load(Ordering::SeqCst) as *mut c_void);
        // SAFETY: plain queries on a window handle (a stale handle answers false).
        unsafe {
            if !IsWindow(Some(window)).as_bool() {
                WindowState::Gone
            } else if !IsWindowVisible(window).as_bool() {
                WindowState::Hidden
            } else {
                WindowState::Visible
            }
        }
    }
}

/// Everything the hook keeps on the XAML UI thread.
struct Ui {
    driver: Driver<XamlStage, SharedFrames, FileRecords<'static>, HwndProbe>,
    stage: XamlStage,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

/// Ends the UI thread's part of the session: the worker may stop. The state is leaked, never dropped: at the unlock the
/// XAML tree of LogonUI is gone or going, and releasing the objects of a dead tree is what could crash LogonUI right after
/// an unlock (T-05-307); LogonUI ends moments later and the system takes the memory back.
fn finish(slot: &mut Option<Ui>) {
    UI_DONE.store(true, Ordering::SeqCst);
    if let Some(ui) = slot.take() {
        std::mem::forget(ui);
    }
}

fn ui_tick(slot: &mut Option<Ui>, stop: bool) {
    let now = elapsed_ms();
    if slot.is_none() {
        if UI_DONE.load(Ordering::SeqCst) {
            // The session already ended on this thread (a late Housekeeping or frame message): never start another, it
            // would build a driver, write a strike and make a bitmap on a XAML tree that is going away (T-05-307).
            return;
        }
        let Some(start) = START.get() else {
            UI_DONE.store(true, Ordering::SeqCst);
            return;
        };
        if stop || STOP.load(Ordering::SeqCst) {
            UI_DONE.store(true, Ordering::SeqCst);
            return;
        }
        // A video's decoder is known only when the frame thread has opened it (the status follows it).
        let decoder = match start.kind {
            MediumKind::Gif => Some(DecoderKind::Gif),
            MediumKind::Video => None,
        };
        let records = FileRecords::new(&PROTECTED, start.folder.clone());
        let mut driver = Driver::new(records, HwndProbe, SharedFrames, decoder, start.build, start.ubr);
        if driver.is_finished() {
            UI_DONE.store(true, Ordering::SeqCst);
            return;
        }
        let canvas = screen().0;
        let stage = match XamlStage::new(canvas) {
            Ok(stage) => stage,
            Err(error) => {
                driver
                    .records_mut()
                    .log(&format!("hook: error the bitmap could not be made ({error})"));
                UI_DONE.store(true, Ordering::SeqCst);
                return;
            }
        };
        driver.records_mut().log(&format!(
            "hook: first tick on the UI thread; bitmap {}x{}",
            canvas.width, canvas.height
        ));
        if start.kind == MediumKind::Video {
            // The first frame of the last lock stands on the images until the decoder has its own.
            let name = cache::cache_name(&start.medium.to_string_lossy(), &start.sha256, canvas, start.fit);
            if let Some(bgra) = cache::read_cached(&PROTECTED, &start.folder.join(CACHE_FOLDER), &name, canvas) {
                driver.set_cached_frame(bgra);
                driver.records_mut().log("hook: cached first frame read");
            }
        }
        *slot = Some(Ui { driver, stage });
    }
    let Some(ui) = slot.as_mut() else { return };
    if stop {
        ui.driver.panicked(&ui.stage, now);
    } else {
        ui.driver.tick(&ui.stage, now);
    }
    if ui.driver.is_finished() {
        finish(slot);
    }
}

/// One tick on the UI thread; a panic puts the images back and stops for good.
fn on_tick(stop: bool) {
    PENDING.store(false, Ordering::SeqCst);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        UI.with(|cell| ui_tick(&mut cell.borrow_mut(), stop));
    }));
    if outcome.is_ok() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        UI.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ui) = slot.as_mut() {
                    ui.driver.panicked(&ui.stage, elapsed_ms());
                    ui.driver.records_mut().log("hook: panic in the tick");
                }
                finish(&mut slot);
            } else {
                UI_DONE.store(true, Ordering::SeqCst);
            }
        });
    }));
}

/// A key press, mouse movement or click, or pointer touch: what resets the idle clock (legacy section 4.3).
const INPUT_MESSAGES: [u32; 4] = [WM_KEYDOWN, WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_POINTERDOWN];

/// `WM_POINTERDOWN` (the `windows` crate has it in a module this crate does not need).
const WM_POINTERDOWN: u32 = 0x0246;

/// Tells the driver that input arrived. A tick that is running holds the driver: that input is not counted (the tick itself
/// is proof enough that the lock screen is alive, and the next input counts).
fn on_input() {
    UI.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut()
            && let Some(ui) = slot.as_mut()
        {
            ui.driver.note_input(elapsed_ms());
        }
    });
}

/// Runs the driver's liveness probe for a message of LogonUI's own (rate-limited by the driver). A tick that is running
/// holds the driver: then nothing happens (the tick probes itself).
fn on_other_message() {
    UI.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut()
            && let Some(ui) = slot.as_mut()
        {
            ui.driver.probe(&ui.stage, elapsed_ms());
            if ui.driver.is_finished() {
                finish(&mut slot);
            }
        }
    });
}

/// The `WH_GETMESSAGE` hook procedure: runs on the XAML UI thread for every message that thread retrieves.
unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let _ = catch_unwind(|| {
        let message = TICK_MESSAGE.load(Ordering::SeqCst);
        if code >= 0 && message != 0 && wparam.0 == PM_REMOVE.0 as usize && lparam.0 != 0 {
            // SAFETY: for WH_GETMESSAGE with code >= 0, lparam points to the MSG the system is about to return.
            let msg = unsafe { &*(lparam.0 as *const MSG) };
            if msg.message == message {
                on_tick(msg.wParam.0 == 1);
            } else {
                if INPUT_MESSAGES.contains(&msg.message) {
                    on_input();
                }
                on_other_message();
            }
        }
    });
    // SAFETY: passes the unchanged arguments on to the next hook, as the contract requires.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// What a message LogonUI sends its own window says about the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowEvent {
    /// `WM_DESTROY`: the window is being destroyed.
    Destroyed,
    /// `WM_WINDOWPOSCHANGED` with `SWP_HIDEWINDOW` (also what `ShowWindow(SW_HIDE)` sends): the window was hidden.
    Hidden,
}

/// Reads a sent message: `pos_flags` are the `WINDOWPOS` flags of a `WM_WINDOWPOSCHANGED` (0 for any other message).
fn window_event(message: u32, pos_flags: u32) -> Option<WindowEvent> {
    match message {
        WM_DESTROY => Some(WindowEvent::Destroyed),
        WM_WINDOWPOSCHANGED if pos_flags & SWP_HIDEWINDOW.0 != 0 => Some(WindowEvent::Hidden),
        _ => None,
    }
}

/// Hands the window's destruction or hide to the driver, on the UI thread, while LogonUI sends it. A tick that is running
/// holds the driver: then the destruction is still seen by the next tick (the window counts as gone from now on).
fn on_window_event(event: WindowEvent) {
    if event == WindowEvent::Destroyed {
        WINDOW_DESTROYED.store(true, Ordering::SeqCst);
    }
    UI.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut()
            && let Some(ui) = slot.as_mut()
        {
            let now = elapsed_ms();
            match event {
                WindowEvent::Destroyed => ui.driver.window_gone(&ui.stage, now),
                WindowEvent::Hidden => ui.driver.window_hidden(&ui.stage, now),
            }
            if ui.driver.is_finished() {
                finish(&mut slot);
            }
        }
    });
}

/// The `WH_CALLWNDPROC` hook procedure: runs on the XAML UI thread for every message sent to a window of that thread,
/// before the window's procedure. Only the LogonUI window's destruction and hide are read.
unsafe extern "system" fn window_proc_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let _ = catch_unwind(|| {
        let window = WINDOW.load(Ordering::SeqCst);
        if code >= 0 && window != 0 && lparam.0 != 0 {
            // SAFETY: for WH_CALLWNDPROC with code >= 0, lparam points to the CWPSTRUCT of the message being sent.
            let sent = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
            if sent.hwnd.0 as isize != window {
                return;
            }
            let pos_flags = if sent.message == WM_WINDOWPOSCHANGED && sent.lParam.0 != 0 {
                // SAFETY: the lParam of WM_WINDOWPOSCHANGED points to the WINDOWPOS of the change.
                unsafe { (*(sent.lParam.0 as *const WINDOWPOS)).flags.0 }
            } else {
                0
            };
            if let Some(event) = window_event(sent.message, pos_flags) {
                on_window_event(event);
            }
        }
    });
    // SAFETY: passes the unchanged arguments on to the next hook, as the contract requires.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

// ---------------------------------------------------------------------------------------------------------------
// The worker and the frame thread
// ---------------------------------------------------------------------------------------------------------------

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

/// Who posts a tick.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Post {
    /// The frame thread has a new frame, or the worker's turn came (one pending at a time).
    Tick,
    /// The worker's once-a-second tick, and the one that follows the window going (always posted).
    Housekeeping,
    /// The worker is leaving: restore and stop.
    Stop,
}

/// Posts the tick message to the LogonUI window, or to the thread of the window once the window is gone, so that the UI
/// thread can still see the end of the lock.
fn post(kind: Post) {
    let message = TICK_MESSAGE.load(Ordering::SeqCst);
    let window = WINDOW.load(Ordering::SeqCst);
    if message == 0 || window == 0 {
        return;
    }
    if kind == Post::Tick && PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let window = HWND(window as *mut c_void);
    let wparam = WPARAM(usize::from(kind == Post::Stop));
    // SAFETY: posting a registered message to a window handle that is checked first, or to a thread id.
    let posted = unsafe {
        if IsWindow(Some(window)).as_bool() {
            PostMessageW(Some(window), message, wparam, LPARAM(0)).is_ok()
        } else {
            PostThreadMessageW(UI_THREAD.load(Ordering::SeqCst), message, wparam, LPARAM(0)).is_ok()
        }
    };
    if !posted && kind == Post::Tick {
        PENDING.store(false, Ordering::SeqCst);
    }
}

/// Writes one log line from a thread that has no driver (the folder is checked each time).
fn log_line(start: &Start, line: &str) {
    FileRecords::new(&PROTECTED, start.folder.clone()).log(line);
}

/// The frame thread failed: the UI thread learns it with its next tick.
fn publish_failure(start: &Start, line: &str) {
    log_line(start, line);
    if let Ok(mut shared) = SHARED.lock() {
        shared.failed = true;
    }
    post(Post::Tick);
}

/// The GIF of the protected medium, opened again for every loop through the trust check.
fn medium_opener(path: PathBuf) -> Opener {
    Box::new(move || {
        let file = PROTECTED
            .open_existing(&path, Open::Read)
            .ok_or_else(|| std::io::Error::other("the medium is not trusted"))?;
        Ok(Box::new(BufReader::new(file)) as Box<dyn ReadSeek>)
    })
}

/// A frame source the frame thread paces: it knows when its next frame is due.
trait Paced: FrameSource {
    /// When the next frame is due, in the milliseconds of the session clock, if the source knows.
    fn due(&self) -> Option<u64>;

    /// True once after the stream ended and started again (the sound goes back to its start).
    fn looped(&mut self) -> bool {
        false
    }
}

impl Paced for GifPlayer {
    fn due(&self) -> Option<u64> {
        self.due_ms()
    }
}

impl Paced for VideoSource {
    fn due(&self) -> Option<u64> {
        self.due_ms()
    }

    fn looped(&mut self) -> bool {
        self.take_looped()
    }
}

/// The decoder in use, for the status (0 until the frame thread knows it).
static DECODER: AtomicU8 = AtomicU8::new(0);

fn publish_decoder(kind: DecoderKind) {
    DECODER.store(
        match kind {
            DecoderKind::Hardware => 1,
            DecoderKind::Software => 2,
            DecoderKind::Gif => 3,
        },
        Ordering::SeqCst,
    );
}

fn published_decoder() -> Option<DecoderKind> {
    match DECODER.load(Ordering::SeqCst) {
        1 => Some(DecoderKind::Hardware),
        2 => Some(DecoderKind::Software),
        3 => Some(DecoderKind::Gif),
        _ => None,
    }
}

/// What the frame thread does besides decoding.
struct Extras {
    /// The decoder's name for the log line of the first frame, and when the decoder started (a video's; the GIF has none).
    label: Option<(&'static str, Instant)>,
    /// The sound of a video whose Mute switch is off.
    audio: Option<AudioPlayer>,
    /// Where the first frame is cached: the folder, the file name and the canvas.
    cache: Option<(PathBuf, String, Canvas)>,
}

/// The first decoded frame: the decoder's log line, the cache file and the pruning of the old ones (legacy section 4.7).
fn first_frame(start: &Start, extras: &Extras, frame: &[u8]) {
    if let Some((name, began)) = &extras.label {
        log_line(
            start,
            &format!(
                "hook: decoder: {name}, first frame after {} ms",
                began.elapsed().as_millis()
            ),
        );
    }
    if let Some((folder, name, canvas)) = &extras.cache {
        if cache::write_cached(&PROTECTED, folder, name, *canvas, frame) {
            log_line(start, "hook: cached the first frame");
        }
        cache::prune(&PROTECTED, folder, SystemTime::now());
    }
}

/// Polls the source and hands every new frame to the UI thread until the session ends. While the lock screen is held (the UI
/// thread says so after 300 s without input) nothing is decoded and the sound fades out; the first input resumes both.
fn pump<P: Paced>(start: &Start, player: &mut P, extras: Extras) {
    let mut buffer = Vec::new();
    let mut first = true;
    let mut held = false;
    while !STOP.load(Ordering::SeqCst) && !UI_DONE.load(Ordering::SeqCst) {
        let now_held = HELD.load(Ordering::SeqCst);
        if now_held != held {
            held = now_held;
            if let Some(audio) = &extras.audio {
                if held {
                    audio.hold();
                } else {
                    audio.resume();
                }
            }
        }
        if held {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        match player.poll(elapsed_ms(), &mut buffer) {
            FramePoll::Ready => {
                if first {
                    first = false;
                    first_frame(start, &extras, &buffer);
                }
                if let Ok(mut shared) = SHARED.lock() {
                    let spare = std::mem::take(&mut shared.spare);
                    shared.frame = Some(std::mem::replace(&mut buffer, spare));
                }
                post(Post::Tick);
            }
            FramePoll::Pending => {}
            FramePoll::Failed => {
                publish_failure(start, "hook: decoder: the medium could not be decoded");
                return;
            }
        }
        if player.looped()
            && let Some(audio) = &extras.audio
        {
            audio.rewind();
        }
        let wait = player
            .due()
            .map_or(10, |due| due.saturating_sub(elapsed_ms()).clamp(1, 50));
        std::thread::sleep(Duration::from_millis(wait));
    }
}

fn frames_loop(start: &Start) {
    let (canvas, screen_width) = screen();
    match start.kind {
        MediumKind::Gif => {
            let source = match GifSource::open(medium_opener(start.medium.clone())) {
                Ok(source) => source,
                Err(error) => {
                    publish_failure(start, &format!("hook: decoder: {error}"));
                    return;
                }
            };
            publish_decoder(DecoderKind::Gif);
            let mut player = GifPlayer::new(source, canvas, start.fit, screen_width);
            let extras = Extras {
                label: None,
                audio: None,
                cache: None,
            };
            pump(start, &mut player, extras);
        }
        MediumKind::Video => video_loop(start, canvas, screen_width),
    }
}

/// The sound of the video, when Mute is off: one log line either way (a GIF has none).
fn start_audio(start: &Start) -> Option<AudioPlayer> {
    if !wants_audio(start.muted, start.kind) {
        log_line(start, "hook: audio: muted");
        return None;
    }
    match AudioPlayer::start(&start.medium) {
        Ok(player) => {
            log_line(start, "hook: audio: started");
            Some(player)
        }
        Err(error) => {
            log_line(start, &format!("hook: audio: unavailable (0x{:08X})", error.code()));
            None
        }
    }
}

/// The video of the protected medium: the hardware decoder first, the software one when it does not work.
fn video_loop(start: &Start, canvas: Canvas, screen_width: u32) {
    let began = Instant::now();
    // The protected copy is checked as the GIF's opener does; Media Foundation then opens it by its path inside the same
    // protected folder.
    if PROTECTED.open_existing(&start.medium, Open::Read).is_none() {
        publish_failure(start, "hook: decoder: the medium is not trusted");
        return;
    }
    let mut video = match VideoSource::open(&start.medium, canvas, start.fit, screen_width, VideoPath::Hardware) {
        Ok(video) => video,
        Err(error) => {
            publish_failure(start, &format!("hook: decoder: {error}"));
            return;
        }
    };
    if let Some(error) = video.hardware_failure() {
        log_line(
            start,
            &format!(
                "hook: decoder: hardware unavailable (0x{:08X}), using software",
                error.code()
            ),
        );
    }
    let path = video.path();
    publish_decoder(match path {
        VideoPath::Hardware => DecoderKind::Hardware,
        VideoPath::Software => DecoderKind::Software,
    });
    let extras = Extras {
        label: Some((path.name(), began)),
        audio: start_audio(start),
        cache: Some((
            start.folder.join(CACHE_FOLDER),
            cache::cache_name(&start.medium.to_string_lossy(), &start.sha256, canvas, start.fit),
            canvas,
        )),
    };
    pump(start, &mut video, extras);
}

fn frames_thread() {
    let Some(start) = START.get() else { return };
    if catch_unwind(AssertUnwindSafe(|| frames_loop(start))).is_err() {
        publish_failure(start, "hook: decoder: panic in the frame thread");
    }
}

fn worker() {
    let Some(start) = START.get() else { return };
    log_line(start, "hook: worker started");
    // SAFETY: the name is a valid null-terminated wide string.
    let message = unsafe { RegisterWindowMessageW(w!("SucroseLockScreenTick")) };
    if message == 0 {
        log_line(start, "hook: RegisterWindowMessageW failed");
        return;
    }
    TICK_MESSAGE.store(message, Ordering::SeqCst);
    if std::thread::Builder::new()
        .name("sucrose-lockscreen-frames".into())
        .spawn(frames_thread)
        .is_err()
    {
        publish_failure(start, "hook: decoder: could not start the frame thread");
    }
    let begin = Instant::now();
    let window = loop {
        if let Some(window) = find_logon_window() {
            break window;
        }
        if u64::try_from(begin.elapsed().as_millis()).unwrap_or(u64::MAX) >= GIVE_UP_MS {
            // Nothing to search for on this build: the status keeps the next lock from waiting 30 s again.
            log_line(start, "hook: no LogonUI window within 30 s");
            FileRecords::new(&PROTECTED, start.folder.clone()).write_status(&LockStatus {
                build: start.build,
                ubr: start.ubr,
                elements: Some(Elements::NotFound),
                decoder: match start.kind {
                    MediumKind::Gif => Some(DecoderKind::Gif),
                    MediumKind::Video => None,
                },
                end: Some(EndKind::FailSafe),
            });
            STOP.store(true, Ordering::SeqCst);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    // SAFETY: `window` is a handle from EnumWindows; a null process pointer is allowed.
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    let module = match own_module() {
        Ok(module) => module,
        Err(error) => {
            log_line(start, &format!("hook: module handle failed: {error}"));
            STOP.store(true, Ordering::SeqCst);
            return;
        }
    };
    WINDOW.store(window.0 as isize, Ordering::SeqCst);
    UI_THREAD.store(thread, Ordering::SeqCst);
    // SAFETY: `hook_proc` lives in this DLL, which stays loaded (DllCanUnloadNow is always S_FALSE), and the thread id is
    // the one of the LogonUI window.
    let hook: HHOOK =
        match unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(hook_proc), Some(HINSTANCE(module.0)), thread) } {
            Ok(hook) => hook,
            Err(error) => {
                log_line(start, &format!("hook: SetWindowsHookExW failed: {error}"));
                STOP.store(true, Ordering::SeqCst);
                return;
            }
        };
    // SAFETY: as above: `window_proc_hook` lives in this DLL, which stays loaded, on the thread of the LogonUI window.
    let window_hook = match unsafe {
        SetWindowsHookExW(
            WH_CALLWNDPROC,
            Some(window_proc_hook),
            Some(HINSTANCE(module.0)),
            thread,
        )
    } {
        Ok(hook) => Some(hook),
        Err(failure) => {
            // Not fatal: the ticks and the probe still see the end, only the window's own destruction is not seen.
            log_line(start, &format!("hook: the window message hook was refused: {failure}"));
            None
        }
    };
    log_line(start, &format!("hook: installed on thread {thread}"));
    post(Post::Housekeeping);
    let mut last_housekeeping = Instant::now();
    let mut gone_since: Option<Instant> = None;
    while !STOP.load(Ordering::SeqCst) && !UI_DONE.load(Ordering::SeqCst) {
        // SAFETY: plain query on a window handle.
        if !unsafe { IsWindow(Some(window)) }.as_bool() {
            // The UI thread decides what the end of the window means; it is told as soon as the window is gone.
            let since = *gone_since.get_or_insert_with(|| {
                post(Post::Housekeeping);
                Instant::now()
            });
            if since.elapsed() >= WINDOW_GONE_WAIT {
                log_line(start, "hook: the UI thread did not see the window go");
                break;
            }
        }
        if last_housekeeping.elapsed() >= Duration::from_secs(1) {
            // Always posted: it also frees a pending flag whose message was lost.
            post(Post::Housekeeping);
            last_housekeeping = Instant::now();
        } else {
            post(Post::Tick);
        }
        std::thread::sleep(TICK_INTERVAL);
    }
    STOP.store(true, Ordering::SeqCst);
    // SAFETY: plain query on a window handle.
    if !UI_DONE.load(Ordering::SeqCst) && unsafe { IsWindow(Some(window)) }.as_bool() {
        // wparam 1 asks the hook to put the images back.
        post(Post::Stop);
        for _ in 0..30 {
            if UI_DONE.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    if let Some(window_hook) = window_hook {
        // SAFETY: `window_hook` came from SetWindowsHookExW above and is unhooked once.
        let _ = unsafe { UnhookWindowsHookEx(window_hook) };
    }
    // SAFETY: `hook` came from SetWindowsHookExW above and is unhooked once.
    let unhooked = unsafe { UnhookWindowsHookEx(hook) };
    log_line(start, &format!("hook: worker finished, unhook={unhooked:?}"));
}

/// Starts the worker thread once per process; returns whether this call started it. Called from `SetUsageScenario` and
/// only when LogonUI hosts the DLL, the folder is protected and the config asks for live playback.
pub fn start_worker(start: Start) -> bool {
    if STARTED.swap(true, Ordering::SeqCst) {
        return false;
    }
    let _ = CLOCK.set(Instant::now());
    let _ = START.set(start);
    let spawned = std::thread::Builder::new()
        .name("sucrose-lockscreen-worker".into())
        .spawn(|| {
            if catch_unwind(worker).is_err() {
                STOP.store(true, Ordering::SeqCst);
                if let Some(start) = START.get() {
                    log_line(start, "hook: panic in the worker");
                }
                post(Post::Stop);
            }
        });
    spawned.is_ok()
}

/// Whether a worker was started in this process.
#[must_use]
pub fn worker_started() -> bool {
    STARTED.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of the item that starts at `start` in `source`, up to its closing brace at the start of a line.
    fn item_text<'a>(source: &'a str, start: &str) -> &'a str {
        let at = source.find(start).expect("the item is in the source");
        let rest = &source[at..];
        &rest[..rest.find("\n}\n").expect("the end of the item")]
    }

    #[test]
    fn every_hook_entry_runs_inside_catch_unwind() {
        // A panic must never unwind out of an extern "system" function (it would abort LogonUI): the hook procedure and the
        // window callback run their body inside catch_unwind, the worker thread's entry does too. Checked on the source,
        // so a new entry without it fails here.
        let source = include_str!("hook.rs");
        let code = source.split("#[cfg(test)]").next().expect("the code part");
        let entries: Vec<&str> = code
            .match_indices("extern \"system\" fn ")
            .map(|(at, _)| &code[at..])
            .collect();
        assert!(entries.len() >= 2, "the hook procedure and the window callback");
        for entry in entries {
            let name = entry["extern \"system\" fn ".len()..]
                .split('(')
                .next()
                .expect("a name");
            assert!(
                item_text(code, &format!("fn {name}(")).contains("catch_unwind("),
                "{name} runs outside catch_unwind"
            );
        }
        assert!(
            item_text(code, "pub fn start_worker(").contains("catch_unwind(worker)"),
            "the worker thread's entry"
        );
        assert!(
            item_text(code, "fn frames_thread(").contains("catch_unwind("),
            "the frame thread's entry"
        );
        assert!(
            item_text(code, "fn on_tick(").contains("catch_unwind("),
            "the tick on the UI thread"
        );
        // The hooks are a message hook and a sent-message hook on the thread of the window, and a quiet end leaks the UI
        // state on purpose.
        assert!(code.contains("WH_GETMESSAGE"));
        assert!(code.contains("WH_CALLWNDPROC,") && code.contains("Some(window_proc_hook)"));
        assert!(
            item_text(code, "fn window_proc_hook(").contains("catch_unwind("),
            "the sent-message hook"
        );
        assert!(item_text(code, "fn finish(").contains("std::mem::forget"));
        // A tick that comes after the end of the session must not start a new one: the start path reads UI_DONE before it
        // makes the driver and the bitmap.
        let tick = item_text(code, "fn ui_tick(");
        let done = tick.find("UI_DONE.load(").expect("ui_tick reads UI_DONE");
        assert!(
            done < tick.find("Driver::new(").expect("the start path"),
            "ui_tick makes a driver before it reads UI_DONE"
        );
        assert!(
            done < tick.find("XamlStage::new(").expect("the start path"),
            "ui_tick makes a bitmap before it reads UI_DONE"
        );
        // The process never gives up the DLL while the hook procedure's code is needed: that is the provider's S_FALSE.
        assert!(include_str!("provider.rs").contains("catch_unwind(|| S_FALSE)"));
    }

    #[test]
    fn the_window_hook_reads_only_the_destruction_and_the_hide_of_the_window() {
        assert_eq!(window_event(WM_DESTROY, 0), Some(WindowEvent::Destroyed));
        assert_eq!(
            window_event(WM_WINDOWPOSCHANGED, SWP_HIDEWINDOW.0),
            Some(WindowEvent::Hidden)
        );
        assert_eq!(
            window_event(WM_WINDOWPOSCHANGED, SWP_HIDEWINDOW.0 | 0x0002),
            Some(WindowEvent::Hidden),
            "with other flags too"
        );
        assert_eq!(
            window_event(WM_WINDOWPOSCHANGED, 0x0002 | 0x0001),
            None,
            "a move or a size"
        );
        assert_eq!(window_event(WM_WINDOWPOSCHANGED, 0x0040), None, "SWP_SHOWWINDOW");
        assert_eq!(window_event(WM_KEYDOWN, SWP_HIDEWINDOW.0), None);
        assert_eq!(
            window_event(0x0018, 0),
            None,
            "WM_SHOWWINDOW is read through the position change"
        );
    }

    #[test]
    fn the_frame_slot_hands_over_one_frame_and_reports_a_failed_decoder() {
        // Alone in this process with the slot: no other test touches it.
        let mut frames = SharedFrames;
        let mut buffer = Vec::new();
        assert_eq!(frames.poll(0, &mut buffer), FramePoll::Pending);
        SHARED.lock().expect("the slot").frame = Some(vec![1, 2, 3, 4]);
        assert_eq!(frames.poll(0, &mut buffer), FramePoll::Ready);
        assert_eq!(buffer, vec![1, 2, 3, 4]);
        assert_eq!(
            frames.poll(0, &mut buffer),
            FramePoll::Pending,
            "a frame is handed over once"
        );
        SHARED.lock().expect("the slot").failed = true;
        assert_eq!(frames.poll(0, &mut buffer), FramePoll::Failed);
        SHARED.lock().expect("the slot").failed = false;
    }
}

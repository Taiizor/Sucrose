//! What libVLC shows in a window of this test when Loop Mode changes and when a Heavy pause ends, read back with
//! `PrintWindow` the way the renderer reads its held frame (D-044). The `tone-video` clip draws its frame number (modulo
//! 24) as five white or dark blocks, so a capture says which frame is on screen, and it is never black. A black top-level
//! window of this test holds a black child that stands in for the desktop surface. Shows a window of its own on the
//! desktop (bottom of the z-order, never activated) with a playing video, so it runs on purpose:
//! `cargo test -p sucrose-engine-vlc --test window -- --ignored --test-threads=1` (needs `cargo xtask fetch-engines
//! --engine libvlc` and the tone-video fixture, as tests/player.rs). Debug session libvlc-loop-and-resume-black.
#![cfg(windows)]
#![allow(unsafe_code, clippy::print_stderr)]

use std::{
    ffi::c_void,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use sucrose_core::{
    settings::{EngineType, Stretch},
    theme::WallpaperType,
};
use sucrose_engine::{Engine, EngineClock, PauseLevel, SurfacePump};
use sucrose_engine_vlc::engine;
use sucrose_engine_web::profile::ProfileKind;
use sucrose_ipc::protocol::{Assignment, InputSettings, PlaybackSettings, WebOptions};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GdiFlush, GetStockObject, HBRUSH, SelectObject, WHITE_BRUSH,
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GW_CHILD, GetClientRect, GetWindow,
            HWND_BOTTOM, HWND_TOP, MSG, PM_REMOVE, PW_RENDERFULLCONTENT, PeekMessageW, RegisterClassExW,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, TranslateMessage, WINDOW_EX_STYLE,
            WINDOW_STYLE, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_POPUP, WS_VISIBLE,
        },
    },
    core::{PCWSTR, w},
};

/// The stand-in surface: 16:9 like the 480x270 clip, so every stretch mode fills it exactly.
const SURFACE: (i32, i32) = (640, 360);

/// A picture whose mean channel value is below this is black; the clip's darkest frame is far above it.
const BLACK_MEAN: f64 = 8.0;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate sits two folders below the workspace root")
        .to_path_buf()
}

/// The folder `fetch-engines` leaves the verified libVLC files in.
fn dist() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| workspace().join("target"), PathBuf::from);
    target
        .join("engines")
        .join("vlc")
        .join(std::env::consts::ARCH)
        .join("dist")
}

/// The theme folder of the 5 s, 15 frames a second `tone-video` clip (tests/player.rs says how it is made).
fn theme() -> PathBuf {
    workspace()
        .join("target")
        .join("tone-video")
        .join("Library")
        .join("tone-video")
}

fn clip() -> PathBuf {
    theme().join("tone.avi")
}

unsafe extern "system" fn plain_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the arguments are the ones the system passed, forwarded unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// A window of this test, destroyed on drop (a child goes with its parent, so children are dropped first).
struct TestWindow(HWND);

impl TestWindow {
    fn create(
        class_name: PCWSTR,
        white: bool,
        parent: Option<HWND>,
        style: WINDOW_STYLE,
        ex_style: WINDOW_EX_STYLE,
    ) -> Self {
        // SAFETY: a null module name returns the handle of this executable.
        let module = unsafe { GetModuleHandleW(None) }.expect("module handle");
        let instance = HINSTANCE(module.0);
        // SAFETY: stock brushes are owned by the OS and never deleted.
        let brush = unsafe { GetStockObject(if white { WHITE_BRUSH } else { BLACK_BRUSH }) };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(plain_proc),
            hInstance: instance,
            hbrBackground: HBRUSH(brush.0),
            lpszClassName: class_name,
            ..Default::default()
        };
        // SAFETY: `class` is fully initialized; a second registration fails harmlessly.
        unsafe { RegisterClassExW(&class) };
        // SAFETY: the class is registered and the strings are valid; a child gets a live parent of this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("Sucrose libVLC window test"),
                style | WS_CLIPCHILDREN,
                0,
                0,
                SURFACE.0,
                SURFACE.1,
                parent,
                None,
                Some(instance),
                None,
            )
        }
        .expect("a test window");
        Self(hwnd)
    }

    fn handle(&self) -> u64 {
        self.0.0 as usize as u64
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: the window was created by this value on this thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// The black top-level window at the bottom of the z-order (never activated) and the black stand-in surface in it.
fn surface() -> (TestWindow, TestWindow) {
    let top = TestWindow::create(
        w!("SucroseVlcWindowTest"),
        false,
        None,
        WS_POPUP,
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
    );
    // SAFETY: the window was just created by this thread.
    unsafe {
        SetWindowPos(
            top.0,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    }
    .expect("shown");
    let surface = TestWindow::create(
        w!("SucroseVlcWindowTest"),
        false,
        Some(top.0),
        WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
        WS_EX_NOACTIVATE,
    );
    (top, surface)
}

/// What the renderer raises over an engine that asks for it during a Heavy pause (`DesktopSurface::raise_held_frame`):
/// here a white child of the surface over its top third, so the rest of the surface shows what libVLC shows under it.
fn held_frame(surface: &TestWindow) -> TestWindow {
    let held = TestWindow::create(
        w!("SucroseVlcWindowTestHeld"),
        true,
        Some(surface.0),
        WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
        WS_EX_NOACTIVATE,
    );
    // SAFETY: both windows belong to this thread.
    unsafe { SetWindowPos(held.0, Some(HWND_TOP), 0, 0, SURFACE.0, SURFACE.1 / 3, SWP_NOACTIVATE) }.expect("raised");
    held
}

/// Handles this thread's window messages for `time`: libVLC's windows are children of this thread's windows.
fn pump(time: Duration) {
    let deadline = Instant::now() + time;
    loop {
        let mut message = MSG::default();
        // SAFETY: `message` is a valid out value; only this thread's messages are read.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: the message was just read on this thread.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if Instant::now() >= deadline {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Runs `command` on another thread while this one handles its windows' messages, as the renderer's IPC thread calls
/// the engine while the surface thread runs its message loop.
fn while_pumping<T: Send>(command: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let running = scope.spawn(command);
        while !running.is_finished() {
            pump(Duration::from_millis(5));
        }
        running.join().expect("the command did not panic")
    })
}

fn wait_pumping(seconds: u64, what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !done() {
        assert!(Instant::now() < deadline, "no {what} within {seconds} s");
        pump(Duration::from_millis(15));
    }
}

/// The surface's picture as `PrintWindow` composes it, children included: width, height and BGRA rows.
struct Picture {
    width: usize,
    height: usize,
    bgra: Vec<u8>,
}

impl Picture {
    fn of(window: &TestWindow) -> Self {
        let mut client = RECT::default();
        // SAFETY: `client` is a valid out pointer.
        unsafe { GetClientRect(window.0, &mut client) }.expect("client rectangle");
        let (width, height) = (client.right, client.bottom);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: `info` describes a 32-bit top-down bitmap and `bits` is a valid out pointer.
        let bitmap = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.expect("bitmap");
        // SAFETY: a memory device context, deleted below.
        let memory = unsafe { CreateCompatibleDC(None) };
        // SAFETY: both handles are valid; the context's bitmap is put back before it is deleted.
        let previous = unsafe { SelectObject(memory, bitmap.into()) };
        // SAFETY: the window belongs to this thread and the context is valid for the call.
        let printed = unsafe { PrintWindow(window.0, memory, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) }.as_bool();
        // SAFETY: flushes, restores and deletes the context once.
        unsafe {
            let _ = GdiFlush();
            SelectObject(memory, previous);
            let _ = DeleteDC(memory);
        }
        assert!(printed, "PrintWindow failed");
        let (width, height) = (width as usize, height as usize);
        // SAFETY: `bits` holds the `width * height * 4` bytes of the bitmap, alive until it is deleted below.
        let bgra = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), width * height * 4) }.to_vec();
        // SAFETY: the bitmap is no longer selected anywhere.
        let _ = unsafe { DeleteObject(bitmap.into()) };
        Self { width, height, bgra }
    }

    /// The mean of the colour channels in the rows `from`..`to` (fractions of the height).
    fn mean(&self, from: f64, to: f64) -> f64 {
        let rows = (self.height as f64 * from) as usize..(self.height as f64 * to) as usize;
        let mut sum = 0u64;
        let mut count = 0u64;
        for y in rows.step_by(4) {
            for x in (0..self.width).step_by(4) {
                let at = (y * self.width + x) * 4;
                sum += u64::from(self.bgra[at]) + u64::from(self.bgra[at + 1]) + u64::from(self.bgra[at + 2]);
                count += 3;
            }
        }
        sum as f64 / count.max(1) as f64
    }

    fn is_black(&self) -> bool {
        self.mean(1.0 / 3.0, 1.0) < BLACK_MEAN
    }

    /// Whether every sampled pixel of the top third is white: the held frame stands there above libVLC.
    fn top_third_white(&self) -> bool {
        (0..self.height / 3).step_by(6).all(|y| {
            (0..self.width).step_by(6).all(|x| {
                let at = (y * self.width + x) * 4;
                self.bgra[at..at + 3].iter().all(|channel| *channel >= 245)
            })
        })
    }

    /// The clip's frame number modulo 24, read from its five blocks (most significant first, white for 1, at x 90 + 80 n
    /// and y 135 of the 480x270 clip), or `None` when a block is neither white nor dark (black, a blend, another picture).
    fn counter(&self) -> Option<u32> {
        let mut value = 0;
        for slot in 0..5 {
            let cx = (90 + 80 * slot) * self.width / 480;
            let cy = 135 * self.height / 270;
            let mut sum = 0u32;
            for y in cy - 3..=cy + 3 {
                for x in cx - 3..=cx + 3 {
                    let at = (y * self.width + x) * 4;
                    sum += u32::from(self.bgra[at]) + u32::from(self.bgra[at + 1]) + u32::from(self.bgra[at + 2]);
                }
            }
            let level = sum / (49 * 3);
            let bit = match level {
                200.. => 1,
                5..=70 => 0,
                _ => return None,
            };
            value = value << 1 | bit;
        }
        (value < 24).then_some(value)
    }
}

/// How far the clip's counter moved from `from` to `to` (modulo 24): forward steps as 0..=12, backward ones negative.
fn step(from: u32, to: u32) -> i32 {
    let forward = (to + 24 - from) % 24;
    if forward > 12 {
        forward as i32 - 24
    } else {
        forward as i32
    }
}

/// Puts the libVLC files `fetch-engines` extracted on `PATH`, where `engine::start` finds them from a test executable
/// (the renderer finds them next to itself).
fn find_fetched_libvlc() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    if std::env::split_paths(&path).any(|folder| folder == dist()) {
        return;
    }
    let mut folders = vec![dist()];
    folders.extend(std::env::split_paths(&path));
    let joined = std::env::join_paths(folders).expect("a PATH");
    // SAFETY: set before the engine's threads run; the tests of this file run one at a time.
    unsafe { std::env::set_var("PATH", joined) };
}

/// The renderer's assignment of the tone clip to the stand-in surface.
fn assignment(looping: bool) -> Assignment {
    Assignment {
        slot: 0,
        monitor: "test".to_owned(),
        rect: [0, 0, SURFACE.0, SURFACE.1],
        source: clip().to_string_lossy().into_owned(),
        settings: PlaybackSettings {
            looping,
            stretch: Stretch::UniformToFill,
            ..PlaybackSettings::default()
        },
        kind: WallpaperType::Video,
        engine: EngineType::VlcPlayerLive,
        theme_dir: theme().to_string_lossy().into_owned(),
        web: WebOptions::default(),
        input: InputSettings::default(),
        web_profile: ProfileKind::Ephemeral,
        time_base: None,
        properties: None,
        properties_kind: None,
        arguments: None,
        picture: None,
    }
}

/// The renderer's audio role: the master plays the sound, a follower (and a muted page) switches libVLC's audio track off.
#[derive(Debug, Clone, Copy)]
enum Role {
    Master,
    Follower,
}

/// Starts the libVLC engine the renderer's way in `surface` (its window, the built-in property set) and gives it `role`.
fn start_engine(surface: &TestWindow, looping: bool, role: Role) -> (Arc<dyn Engine>, Option<Box<dyn SurfacePump>>) {
    find_fetched_libvlc();
    let started = engine::start(surface.handle(), &assignment(looping)).expect("the libVLC engine starts");
    let engine = started.engine;
    let master = matches!(role, Role::Master);
    engine.set_audio(master).expect("the audio role");
    engine.set_page_mute(!master).expect("the page mute");
    (engine, started.pump)
}

/// Sets `flag` when dropped, also while a failed assertion unwinds.
struct SetOnDrop<'a>(&'a AtomicBool);

impl Drop for SetOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Runs `body` while another thread waits on the engine's events the way the renderer's clock thread does: that wait
/// applies the audio role once libVLC announces its tracks, and plays a pass out where the loop was turned on.
fn with_clock_thread<T>(engine: &Arc<dyn Engine>, body: impl FnOnce() -> T) -> T {
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            let clock = engine.clock().expect("libVLC has a clock");
            while !stop.load(Ordering::Acquire) {
                clock.wait_event(Duration::from_millis(50));
            }
        });
        let _stop = SetOnDrop(&stop);
        body()
    })
}

/// One reading of the surface: whether it is black, the clip's frame (if readable), libVLC's video window (the child of
/// the engine's window) and whether the engine announced its picture.
#[derive(Debug)]
struct Sample {
    black: bool,
    frame: Option<u32>,
    window: Option<usize>,
    announced: bool,
}

/// libVLC's video window: the first child of the window the engine plays in (the surface's child).
fn libvlc_window(surface: &TestWindow) -> Option<usize> {
    // SAFETY: the windows are live; the calls only read the window tree.
    unsafe {
        let host = GetWindow(surface.0, GW_CHILD).ok()?;
        GetWindow(host, GW_CHILD).ok().map(|child| child.0 as usize)
    }
}

/// Samples the surface for `time` while handling this thread's messages.
fn watch(surface: &TestWindow, engine: &Arc<dyn Engine>, time: Duration) -> Vec<Sample> {
    let clock = engine.clock().expect("libVLC has a clock");
    let started = Instant::now();
    let mut samples = Vec::new();
    while started.elapsed() < time {
        let announced = clock.has_started();
        let picture = Picture::of(surface);
        samples.push(Sample {
            black: picture.is_black(),
            frame: picture.counter(),
            window: libvlc_window(surface),
            announced,
        });
        pump(Duration::from_millis(15));
    }
    samples
}

/// What is wrong in `samples` that follow a picture of frame `from`: black, unreadable, a jump (a new input may start a
/// frame or two before the last one shown; the clip's end wraps from 2 to 0), another libVLC window than `window`, and,
/// when `same_input`, a moment the engine did not announce its picture (a new media resets it).
fn faults(samples: &[Sample], from: u32, window: Option<usize>, same_input: bool) -> Vec<String> {
    let mut previous = from;
    let mut faults = Vec::new();
    for (index, sample) in samples.iter().enumerate() {
        if sample.black {
            faults.push(format!("#{index} black"));
        } else if let Some(frame) = sample.frame {
            if !(-2..=6).contains(&step(previous, frame)) {
                faults.push(format!("#{index} jump {previous} -> {frame}"));
            }
            previous = frame;
        } else {
            faults.push(format!("#{index} no readable frame"));
        }
        if sample.window != window {
            faults.push(format!(
                "#{index} libVLC's window {:x?} instead of {window:x?}",
                sample.window
            ));
        }
        if same_input && !sample.announced {
            faults.push(format!("#{index} a new input"));
        }
    }
    faults
}

fn frames(samples: &[Sample]) -> Vec<Option<u32>> {
    samples.iter().map(|sample| sample.frame).collect()
}

/// Ends the engine the renderer's way: its surface part first, then the engine.
fn close(engine: Arc<dyn Engine>, surface_pump: Option<Box<dyn SurfacePump>>) {
    if let Some(surface_pump) = surface_pump {
        surface_pump.close();
    }
    drop(engine);
}

/// Loop Mode turned on after the video ended with it off, on the renderer's engine with its clock thread, as the master
/// and as a follower: libVLC's window keeps the last picture until the video plays from its start again, never black.
/// The new media's input takes over libVLC's video output from the ended one. Before debug libvlc-loop-and-resume-black
/// the rebuild stopped the player first, which destroyed that output and its window; and then the audio role, switched
/// by the clock thread as soon as the new input announced its tracks, made libVLC destroy it too (a track switch ends
/// libVLC's spare video output): black until a new output's first picture (1.1 to 1.5 s on the maintainer's screen).
#[test]
#[ignore = "shows a window with a playing video on the desktop; debug libvlc-loop-and-resume-black runs it"]
fn loop_on_after_the_end_keeps_the_last_picture_until_the_video_plays_again() {
    for role in [Role::Master, Role::Follower] {
        let (_top, surface) = surface();
        let (engine, surface_pump) = start_engine(&surface, false, role);
        let clock = engine.clock().expect("libVLC has a clock");
        with_clock_thread(&engine, || {
            let last = wait_for_the_end(&surface, clock);
            let window = libvlc_window(&surface);

            let loop_engine = Arc::clone(&engine);
            while_pumping(move || loop_engine.set_loop(true)).expect("the loop turned on");

            let samples = watch(&surface, &engine, Duration::from_millis(1500));
            eprintln!("{role:?}, after the loop turned on: frames {:?}", frames(&samples));
            let faults = faults(&samples, last, window, false);
            assert!(faults.is_empty(), "{role:?}: {faults:?} in {:?}", frames(&samples));
            let position = clock.position_s().expect("playing again");
            assert!(
                position < 2.0,
                "{role:?}: the video plays again from its start: {position}"
            );
        });
        close(engine, surface_pump);
    }
}

/// Loop Mode turned off while the video plays, on the renderer's engine with its clock thread: the pass plays on to its
/// end with no new media (the repeat count of the input that plays is set) and its last picture stays. Before debug
/// libvlc-loop-and-resume-black a new media opened at the position: black on the maintainer's screen (the clock
/// thread's audio switch ended libVLC's spare video output), then the picture went on or jumped.
#[test]
#[ignore = "shows a window with a playing video on the desktop; debug libvlc-loop-and-resume-black runs it"]
fn loop_off_while_playing_lets_the_pass_play_out_with_no_new_media() {
    let (_top, surface) = surface();
    let (engine, surface_pump) = start_engine(&surface, true, Role::Master);
    let clock = engine.clock().expect("libVLC has a clock");
    with_clock_thread(&engine, || {
        // Frames 30 to 39 (counter 6 to 15): far from the counter's own wrap at frame 48.
        wait_pumping(15, "a position between 2.0 and 2.6 s", || {
            clock.position_s().is_some_and(|p| (2.0..2.6).contains(&p))
        });
        let before = Picture::of(&surface).counter().expect("the clip's counter");
        let window = libvlc_window(&surface);
        let wraps = clock.loop_gen();

        let loop_engine = Arc::clone(&engine);
        while_pumping(move || loop_engine.set_loop(false)).expect("the loop turned off");

        let samples = watch(&surface, &engine, Duration::from_millis(1200));
        eprintln!("after the loop turned off: frames {before} then {:?}", frames(&samples));
        let faults = faults(&samples, before, window, true);
        assert!(faults.is_empty(), "{faults:?} in {:?}", frames(&samples));
        assert_eq!(
            wait_for_the_end(&surface, clock),
            74 % 24,
            "the master shows the last frame"
        );
        assert_eq!(clock.loop_gen(), wraps, "the video ended instead of wrapping");
    });
    close(engine, surface_pump);
}

/// Loop Mode turned on while a video that does not loop plays, on the renderer's engine with its clock thread: the pass
/// plays on and wraps to the start at its end on the same input, never black. Before debug
/// libvlc-loop-and-resume-black the pass played out and a new media played from the start: black on the maintainer's
/// screen for the same reason as above.
#[test]
#[ignore = "shows a window with a playing video on the desktop; debug libvlc-loop-and-resume-black runs it"]
fn loop_on_during_the_pass_wraps_at_its_end_with_no_new_media() {
    let (_top, surface) = surface();
    let (engine, surface_pump) = start_engine(&surface, false, Role::Master);
    let clock = engine.clock().expect("libVLC has a clock");
    with_clock_thread(&engine, || {
        wait_pumping(15, "a position between 2.6 and 3.2 s", || {
            clock.position_s().is_some_and(|p| (2.6..3.2).contains(&p))
        });
        let before = Picture::of(&surface).counter().expect("the clip's counter");
        let window = libvlc_window(&surface);

        let loop_engine = Arc::clone(&engine);
        while_pumping(move || loop_engine.set_loop(true)).expect("the loop turned on");

        // Through the end of the pass (at most 2.4 s away) and a second into the next one.
        let samples = watch(&surface, &engine, Duration::from_millis(3500));
        eprintln!("after the loop turned on: frames {before} then {:?}", frames(&samples));
        let faults = faults(&samples, before, window, true);
        assert!(faults.is_empty(), "{faults:?} in {:?}", frames(&samples));
        assert!(clock.loop_gen() >= 1, "the pass wrapped to the start");
    });
    close(engine, surface_pump);
}

/// Waits until the video ended and its last picture stays (within the pass a frame lasts 67 ms), and returns that frame's
/// counter: frame 74 (counter 2), or frame 73 (counter 1) for a player without an audio track, whose input ends before
/// libVLC shows the very last frame (measured; the same before debug libvlc-loop-and-resume-black).
fn wait_for_the_end(surface: &TestWindow, clock: &dyn EngineClock) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut since: Option<(Instant, u32)> = None;
    loop {
        let frame = Picture::of(surface).counter();
        let position = clock.position_s();
        let last = frame.filter(|frame| [73 % 24, 74 % 24].contains(frame) && position.is_some_and(|p| p >= 4.0));
        match (last, since) {
            (Some(frame), Some((at, held))) if frame == held => {
                if at.elapsed() >= Duration::from_millis(600) {
                    return frame;
                }
            }
            (Some(frame), _) => since = Some((Instant::now(), frame)),
            (None, _) => since = None,
        }
        assert!(
            Instant::now() < deadline,
            "the video did not end on its last frame within 15 s: frame {frame:?} at {position:?} s"
        );
        pump(Duration::from_millis(15));
    }
}

/// The renderer's Heavy pause on libVLC: Light, the held frame raised over the engine (only for an engine that asks for
/// it), Heavy, then the resume. Nothing of libVLC may show above the held frame, and the engine may say it shows its
/// picture again only once the picture is the paused one, not black and not the start of the file. Before debug
/// libvlc-loop-and-resume-black libVLC played straight in the surface: its new window rose above the held frame
/// (the black rectangle at the top-left, then black, then frame 0), and the first frame was announced right after the
/// seek was asked for.
#[test]
#[ignore = "shows a window with a playing video on the desktop; debug libvlc-loop-and-resume-black runs it"]
fn a_heavy_resume_stays_under_the_held_frame_until_the_paused_picture_is_back() {
    // engine::start loads libVLC the renderer's way; PATH is how it finds the fetched files from a test executable.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders = vec![dist()];
    folders.extend(std::env::split_paths(&path));
    let joined = std::env::join_paths(folders).expect("a PATH");
    // SAFETY: set before any other thread of this test runs; the tests of this file run one at a time.
    unsafe { std::env::set_var("PATH", joined) };

    let (_top, surface) = surface();
    let assignment = Assignment {
        slot: 0,
        monitor: "test".to_owned(),
        rect: [0, 0, SURFACE.0, SURFACE.1],
        source: clip().to_string_lossy().into_owned(),
        settings: PlaybackSettings {
            stretch: Stretch::UniformToFill,
            ..PlaybackSettings::default()
        },
        kind: WallpaperType::Video,
        engine: EngineType::VlcPlayerLive,
        theme_dir: theme().to_string_lossy().into_owned(),
        web: WebOptions::default(),
        input: InputSettings::default(),
        web_profile: ProfileKind::Ephemeral,
        time_base: None,
        properties: None,
        properties_kind: None,
        arguments: None,
        picture: None,
    };
    let started = engine::start(surface.handle(), &assignment).expect("the libVLC engine starts");
    let engine: Arc<dyn Engine> = started.engine;
    let clock = engine.clock().expect("libVLC has a clock");
    // Paused at frames 29 to 36 (counter 5 to 12).
    wait_pumping(15, "a position between 1.9 and 2.4 s", || {
        clock.position_s().is_some_and(|p| (1.9..2.4).contains(&p))
    });
    let light_engine = Arc::clone(&engine);
    while_pumping(move || light_engine.set_paused(true, PauseLevel::Light)).expect("Light pause");
    pump(Duration::from_millis(300));
    let paused = Picture::of(&surface)
        .counter()
        .expect("the paused picture is captured, as the held frame is");
    let held = held_frame(&surface);
    let heavy_engine = Arc::clone(&engine);
    while_pumping(move || heavy_engine.set_paused(true, PauseLevel::Heavy)).expect("Heavy pause");
    pump(Duration::from_millis(300));

    let mut covered = 0;
    let mut samples = 0;
    let resume_engine = Arc::clone(&engine);
    let shown = thread::scope(|scope| {
        let resume = scope.spawn(move || resume_engine.set_paused(false, PauseLevel::Heavy));
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            // Read before the capture: the capture must not be older than the engine's word.
            let says_shown = resume.is_finished() && engine.shows_resumed_picture();
            let picture = Picture::of(&surface);
            samples += 1;
            covered += usize::from(!picture.top_third_white());
            if says_shown {
                resume.join().expect("no panic").expect("the resume plays");
                break picture;
            }
            assert!(Instant::now() < deadline, "libVLC never showed its picture again");
            pump(Duration::from_millis(10));
        }
    });
    let back = shown.counter();
    eprintln!(
        "paused on frame {paused}, the engine said its picture was back with frame {back:?}; libVLC above the held frame in {covered} of {samples} samples"
    );
    drop(held);
    assert!(
        engine.held_frame_above(),
        "libVLC asks for the held frame above its window"
    );
    assert_eq!(
        covered, 0,
        "libVLC showed above the held frame in {covered} of {samples} samples"
    );
    assert!(
        !shown.is_black(),
        "the engine said its picture was back while it was black"
    );
    let back = back.expect("a frame of the clip when the engine says its picture is back");
    assert!(
        (-1..=8).contains(&step(paused, back)),
        "the engine said its picture was back with frame {back}, paused on {paused}"
    );
    if let Some(pump) = started.pump {
        pump.close();
    }
    drop(engine);
}

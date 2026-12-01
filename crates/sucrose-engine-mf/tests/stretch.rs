//! The picture the built-in video player shows for each Stretch Mode (DESK-05), read back with `PrintWindow` the way the
//! renderer reads its held frame (D-044): a black top-level window of this test holds a black child that stands in for
//! the desktop surface, the player's window plays a solid square clip inside that child, and the lit part of the child's
//! capture must be where `sucrose_engine::fit` puts the mode. Shows a window of its own on the desktop (bottom of the
//! z-order, never activated), so it runs on purpose.
#![cfg(windows)]
#![allow(unsafe_code)]

use std::{
    ffi::c_void,
    path::PathBuf,
    time::{Duration, Instant},
};

use sucrose_core::settings::Stretch;
use sucrose_engine::fit::{fit, pixels};
use sucrose_engine_mf::player::{PlaybackWindow, Player};
use sucrose_ipc::protocol::PlaybackSettings;
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GdiFlush, GetStockObject, HBRUSH, SelectObject,
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, HWND_BOTTOM, MSG,
            PM_REMOVE, PW_RENDERFULLCONTENT, PeekMessageW, RegisterClassExW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW,
            WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
        },
    },
    core::w,
};

/// The stand-in surface: 16:9, so a square clip shows every mode differently.
const SURFACE: (u32, u32) = (960, 540);

/// A channel above this value is lit; the clip is a solid colour far above it, the windows are black.
const LIT: u8 = 40;

/// The size of the solid square clip.
const CLIP: (u32, u32) = (240, 240);

/// The solid square clip: `SUCROSE_TEST_SQUARE_VIDEO`, else `target/mf-stretch/square240.mp4`, a 240x240 H.264 clip made
/// with `ffmpeg -f lavfi -i color=c=0x30d060:s=240x240:r=30:d=6 -c:v libx264 -pix_fmt yuv420p` (scratch, not committed).
fn square_clip() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_SQUARE_VIDEO").map(PathBuf::from) {
        return Some(path).filter(|path| path.is_file());
    }
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)?
        .join("target")
        .join("mf-stretch")
        .join("square240.mp4");
    file.is_file().then_some(file)
}

unsafe extern "system" fn black_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the arguments are the ones the system passed, forwarded unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// A black window of this test, destroyed on drop (a child goes with its parent, so the child is dropped first).
struct Black(HWND);

impl Black {
    fn create(parent: Option<HWND>, style: WINDOW_STYLE, ex_style: WINDOW_EX_STYLE) -> Self {
        // SAFETY: a null module name returns the handle of this executable.
        let module = unsafe { GetModuleHandleW(None) }.expect("module handle");
        let instance = HINSTANCE(module.0);
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(black_proc),
            hInstance: instance,
            // SAFETY: a stock brush is owned by the OS and must not be deleted.
            hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
            lpszClassName: w!("SucroseMfStretchTest"),
            ..Default::default()
        };
        // SAFETY: `class` is fully initialized; a second registration fails harmlessly.
        unsafe { RegisterClassExW(&class) };
        // SAFETY: the class is registered and the strings are valid; a child gets a live parent of this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                w!("SucroseMfStretchTest"),
                w!("Sucrose stretch test"),
                style | WS_CLIPCHILDREN,
                0,
                0,
                SURFACE.0 as i32,
                SURFACE.1 as i32,
                parent,
                None,
                Some(instance),
                None,
            )
        }
        .expect("a test window");
        Self(hwnd)
    }

    /// The top-level window: shown at the bottom of the z-order without activation.
    fn top_level() -> Self {
        let window = Self::create(None, WS_POPUP, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        // SAFETY: the window was just created by this thread.
        unsafe {
            SetWindowPos(
                window.0,
                Some(HWND_BOTTOM),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
        .expect("shown");
        window
    }

    /// The stand-in for the desktop surface: a visible child, styled like the surface.
    fn surface(parent: &Self) -> Self {
        Self::create(
            Some(parent.0),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            WS_EX_NOACTIVATE,
        )
    }

    fn handle(&self) -> u64 {
        self.0.0 as usize as u64
    }
}

impl Drop for Black {
    fn drop(&mut self) {
        // SAFETY: the window was created by this value on this thread.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Handles this thread's window messages for `time` (the player's window moves are posted to it), letting the player
/// settle meanwhile.
fn pump(player: &Player, time: Duration) {
    let deadline = Instant::now() + time;
    while Instant::now() < deadline {
        let mut message = MSG::default();
        // SAFETY: `message` is a valid out value; only this thread's messages are read.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: the message was just read on this thread.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        let _ = player.events().wait(Duration::from_millis(15));
        player.settle();
    }
}

/// The bounding box (left, top, right, bottom) of the lit pixels of `hwnd`'s client area, read with `PrintWindow` as
/// the renderer reads its held frame.
fn lit_box(hwnd: HWND) -> Option<[i32; 4]> {
    let mut client = RECT::default();
    // SAFETY: `client` is a valid out pointer.
    unsafe { GetClientRect(hwnd, &mut client) }.expect("client rectangle");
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
    let printed = unsafe { PrintWindow(hwnd, memory, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) }.as_bool();
    // SAFETY: flushes, restores and deletes the context once.
    unsafe {
        let _ = GdiFlush();
        SelectObject(memory, previous);
        let _ = DeleteDC(memory);
    }
    assert!(printed, "PrintWindow failed");
    let (columns, rows) = (width as usize, height as usize);
    // SAFETY: `bits` holds the `columns * rows * 4` bytes of the bitmap, alive until it is deleted below.
    let pixels = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), columns * rows * 4) };
    let mut found: Option<[i32; 4]> = None;
    for row in 0..rows {
        for column in 0..columns {
            let at = (row * columns + column) * 4;
            if pixels[at..at + 3].iter().any(|channel| *channel > LIT) {
                let (x, y) = (column as i32, row as i32);
                found = Some(match found {
                    None => [x, y, x + 1, y + 1],
                    Some([l, t, r, b]) => [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)],
                });
            }
        }
    }
    // SAFETY: the bitmap is no longer selected anywhere.
    let _ = unsafe { DeleteObject(bitmap.into()) };
    found
}

/// The box (left, top, right, bottom) the clip covers for `stretch` on a surface of `surface` pixels: the fit destination,
/// Fill included (the player draws every frame itself in Media Foundation's frame-server mode, so Fill stretches).
fn wanted_box_on(stretch: Stretch, surface: (u32, u32)) -> [i32; 4] {
    let (x, y, width, height) = pixels(fit(stretch, CLIP, surface).0);
    [x, y, x + width, y + height]
}

/// [`wanted_box_on`] the stand-in surface of 960x540.
fn wanted_box(stretch: Stretch) -> [i32; 4] {
    wanted_box_on(stretch, SURFACE)
}

/// Each Stretch Mode shows the square clip where `sucrose_engine::fit` puts it on a 16:9 surface: None at its own size in
/// the centre, Uniform centred with bars left and right, UniformToFill and Fill over the whole surface (the player draws
/// in the frame-server mode, plan 04-82; HWND mode letterboxed Fill like Uniform). Before debug
/// mf-stretch-placement-wrong None showed at the top-left and Uniform on the left. A box off by more than two pixels on a
/// side fails.
#[test]
#[ignore = "shows a window with a playing video on the desktop; debug mf-stretch-placement-wrong runs it"]
#[allow(clippy::print_stderr)]
fn each_stretch_mode_shows_the_video_where_the_fit_rectangles_put_it() {
    let Some(clip) = square_clip() else {
        eprintln!("skipped: no square clip (target/mf-stretch/square240.mp4 or SUCROSE_TEST_SQUARE_VIDEO)");
        return;
    };
    let top = Black::top_level();
    let surface = Black::surface(&top);
    let window = PlaybackWindow::create(surface.handle(), SURFACE.0, SURFACE.1).expect("the player's window");
    let settings = PlaybackSettings {
        stretch: Stretch::UniformToFill,
        ..PlaybackSettings::default()
    };
    let player = Player::open(&window, &clip, &settings, SURFACE).expect("the player");
    let started = Instant::now();
    while !player.events().has_started() {
        assert!(player.events().failure().is_none(), "{:?}", player.events().failure());
        assert!(started.elapsed() < Duration::from_secs(15), "no first frame");
        pump(&player, Duration::from_millis(50));
    }
    pump(&player, Duration::from_millis(500));
    let mut wrong = Vec::new();
    for stretch in [
        Stretch::None,
        Stretch::Fill,
        Stretch::Uniform,
        Stretch::UniformToFill,
        Stretch::None,
    ] {
        player.set_stretch(stretch).expect("the stretch is accepted");
        pump(&player, Duration::from_millis(800));
        let seen = lit_box(surface.0);
        let wanted = wanted_box(stretch);
        eprintln!("{stretch:?}: wanted {wanted:?} seen {seen:?}");
        let close = seen.is_some_and(|seen| seen.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= 2));
        if !close {
            wrong.push(format!("{stretch:?}: wanted {wanted:?}, seen {seen:?}"));
        }
    }
    player.shutdown();
    drop(window);
    drop(surface);
    drop(top);
    assert!(
        wrong.is_empty(),
        "the picture is not where the mode puts it: {wrong:#?}"
    );
}

/// Lets the player run until its first presented frame of the current media (the video's first or the resumed one).
fn wait_for_first_frame(player: &Player, what: &str) {
    let started = Instant::now();
    while !player.events().has_started() {
        assert!(
            player.events().failure().is_none(),
            "{what}: {:?}",
            player.events().failure()
        );
        assert!(started.elapsed() < Duration::from_secs(15), "{what}: no first frame");
        pump(player, Duration::from_millis(50));
    }
}

/// Reads the stand-in surface, prints `{label}: wanted {wanted:?} seen {seen:?}` and notes a box more than two pixels off.
#[allow(clippy::print_stderr)]
fn check(label: &str, surface: &Black, wanted: [i32; 4], wrong: &mut Vec<String>) {
    let seen = lit_box(surface.0);
    eprintln!("{label}: wanted {wanted:?} seen {seen:?}");
    let close = seen.is_some_and(|seen| seen.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= 2));
    if !close {
        wrong.push(format!("{label}: wanted {wanted:?}, seen {seen:?}"));
    }
}

/// The stretch edges (DESK-05): a mode set before the first frame is the mode of the first frame, a mode set during a
/// Light pause is drawn on the kept frame at once, a mode set while the media engine is released at Heavy is the mode of
/// the resumed picture, and a resized surface is drawn at its new size. Shows a window of its own on the desktop, like
/// the other test of this file.
#[test]
#[ignore = "shows a window with a playing video on the desktop; plan 04-82 runs it"]
#[allow(clippy::print_stderr)]
fn a_stretch_change_before_the_first_frame_while_paused_or_released_and_a_resize_are_drawn() {
    let Some(clip) = square_clip() else {
        eprintln!("skipped: no square clip (target/mf-stretch/square240.mp4 or SUCROSE_TEST_SQUARE_VIDEO)");
        return;
    };
    let top = Black::top_level();
    let surface = Black::surface(&top);
    let window = PlaybackWindow::create(surface.handle(), SURFACE.0, SURFACE.1).expect("the player's window");
    let settings = PlaybackSettings {
        stretch: Stretch::UniformToFill,
        ..PlaybackSettings::default()
    };
    let player = Player::open(&window, &clip, &settings, SURFACE).expect("the player");
    let mut wrong = Vec::new();

    // Before the first frame: None replaces Uniform to Fill, and the first frame is drawn that way.
    player.set_stretch(Stretch::None).expect("the stretch is accepted");
    assert!(
        !player.events().has_started(),
        "the first frame came before the stretch change; the step proves nothing"
    );
    wait_for_first_frame(&player, "before the first frame");
    pump(&player, Duration::from_millis(500));
    check(
        "before the first frame None",
        &surface,
        wanted_box(Stretch::None),
        &mut wrong,
    );

    // A Light pause keeps the frame; Fill is drawn on it at once.
    player.set_paused(true).expect("paused");
    pump(&player, Duration::from_millis(300));
    player.set_stretch(Stretch::Fill).expect("the stretch is accepted");
    pump(&player, Duration::from_millis(800));
    check("Light pause Fill", &surface, wanted_box(Stretch::Fill), &mut wrong);

    // Released at Heavy: the mode set meanwhile is the mode of the resumed picture.
    player.release().expect("released");
    player.set_stretch(Stretch::Uniform).expect("the stretch is accepted");
    player.resume().expect("resumed");
    wait_for_first_frame(&player, "Heavy resume");
    pump(&player, Duration::from_millis(800));
    check(
        "Heavy resume Uniform",
        &surface,
        wanted_box(Stretch::Uniform),
        &mut wrong,
    );

    // A resized surface is drawn at its new size.
    let resized = (720, 540);
    // SAFETY: the stand-in surface belongs to this thread; it only changes size.
    unsafe {
        SetWindowPos(
            surface.0,
            None,
            0,
            0,
            resized.0 as i32,
            resized.1 as i32,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .expect("the stand-in surface is resized");
    window.resize(resized.0, resized.1);
    player.set_surface(resized);
    player.set_stretch(Stretch::Fill).expect("the stretch is accepted");
    pump(&player, Duration::from_millis(800));
    check(
        "resized Fill",
        &surface,
        wanted_box_on(Stretch::Fill, resized),
        &mut wrong,
    );
    player.set_stretch(Stretch::None).expect("the stretch is accepted");
    pump(&player, Duration::from_millis(800));
    check(
        "resized None",
        &surface,
        wanted_box_on(Stretch::None, resized),
        &mut wrong,
    );

    player.shutdown();
    drop(window);
    drop(surface);
    drop(top);
    assert!(
        wrong.is_empty(),
        "the picture is not where the mode puts it: {wrong:#?}"
    );
}

/// The stop of the built-in player (T-04-179, 04-88): the worker's wait for a vertical blank is bounded, so each stop
/// returns in time and the player starts again on the same surface. Shows a window of its own on the desktop, like the
/// others, at the bottom of the z-order and never activated.
#[test]
#[ignore = "shows a window with a playing video on the desktop; plan 88 runs it"]
#[allow(clippy::print_stderr)]
fn a_player_stops_and_starts_again_and_each_stop_returns_in_time() {
    let Some(clip) = square_clip() else {
        eprintln!("skipped: no square clip (target/mf-stretch/square240.mp4 or SUCROSE_TEST_SQUARE_VIDEO)");
        return;
    };
    let top = Black::top_level();
    let surface = Black::surface(&top);
    let mut slow = Vec::new();
    for cycle in 1..=3 {
        let window = PlaybackWindow::create(surface.handle(), SURFACE.0, SURFACE.1).expect("the player's window");
        let settings = PlaybackSettings {
            stretch: Stretch::UniformToFill,
            ..PlaybackSettings::default()
        };
        let player = Player::open(&window, &clip, &settings, SURFACE).expect("the player");
        wait_for_first_frame(&player, &format!("cycle {cycle}"));
        pump(&player, Duration::from_secs(2));
        let stopping = Instant::now();
        player.shutdown();
        let elapsed = stopping.elapsed();
        eprintln!("stop returned elapsed_ms={} cycle={cycle}", elapsed.as_millis());
        if elapsed >= Duration::from_secs(2) {
            slow.push(format!("cycle {cycle}: {elapsed:?}"));
        }
        drop(player);
        drop(window);
    }
    drop(surface);
    drop(top);
    assert!(slow.is_empty(), "a stop took 2 s or more: {slow:?}");
}

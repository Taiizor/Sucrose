//! A small Win32 program that Sucrose can run as an Application wallpaper in tests (04-78): `cargo xtask synth-library
//! --app-fixtures` copies it into Application themes. It is not part of the product. Its modes are the words of its command
//! line: `engine-class` (the window has class `Engine`), `launcher` (a dialog with a `Play!` button first), `nowindow`
//! (shows nothing), `sound` (a quiet 440 Hz tone), `mover` (moves its own window), `recreate` (destroys its window after
//! 3 s and makes a new one) and `exits` (ends the program 3 s after its window shows). It writes `app-wallpaper.log` next to its executable.

#![allow(unsafe_code)]
#![allow(clippy::print_stdout)]

#[cfg(not(windows))]
fn main() {
    println!("app_wallpaper is a Windows test program");
}

#[cfg(windows)]
fn main() {
    imp::run();
}

#[cfg(windows)]
mod imp {
    use std::{
        fs::OpenOptions,
        io::Write,
        mem::size_of,
        sync::{
            Mutex, OnceLock,
            atomic::{AtomicBool, AtomicI32, Ordering},
        },
        time::{Duration, Instant},
    };

    use windows::{
        Win32::{
            Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
            Graphics::Gdi::{
                BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, HBRUSH, HGDIOBJ, InvalidateRect,
                PAINTSTRUCT, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
            },
            Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY},
            System::{Environment::GetCommandLineW, LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId},
            UI::WindowsAndMessaging::{
                BS_PUSHBUTTON, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                GetClientRect, GetMessageW, KillTimer, MSG, PostQuitMessage, RegisterClassExW, SWP_NOSIZE,
                SWP_NOZORDER, SetTimer, SetWindowPos, TranslateMessage, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_KEYUP,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_CHILD,
                WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
            },
        },
        core::{PCWSTR, w},
    };

    const LAUNCHER_CLASS: PCWSTR = w!("SucroseAppLauncher");
    const REDRAW_TIMER: usize = 1;
    const MOVE_TIMER: usize = 2;
    const RECREATE_TIMER: usize = 3;
    const EXIT_TIMER: usize = 4;
    const PLAY_BUTTON_ID: usize = 100;

    static START: OnceLock<Instant> = OnceLock::new();
    static LOG_PATH: OnceLock<std::path::PathBuf> = OnceLock::new();
    static MODES: OnceLock<Vec<String>> = OnceLock::new();
    static LAST_INPUT: Mutex<String> = Mutex::new(String::new());
    static WIDTH: AtomicI32 = AtomicI32::new(0);
    static HEIGHT: AtomicI32 = AtomicI32::new(0);
    static RECREATING: AtomicBool = AtomicBool::new(false);

    fn log(line: &str) {
        let Some(path) = LOG_PATH.get() else { return };
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{line}");
        }
    }

    fn has_mode(mode: &str) -> bool {
        MODES.get().is_some_and(|modes| modes.iter().any(|m| m == mode))
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn command_line() -> String {
        // SAFETY: returns a pointer to the process's command line, valid for the life of the process.
        let pointer = unsafe { GetCommandLineW() };
        // SAFETY: the pointer is a null-terminated UTF-16 string owned by the process.
        unsafe { pointer.to_string() }.unwrap_or_default()
    }

    fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
        COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
    }

    fn main_class() -> Vec<u16> {
        wide(if has_mode("engine-class") {
            "Engine"
        } else {
            "SucroseAppFixture"
        })
    }

    fn instance() -> HINSTANCE {
        // SAFETY: a null module name returns the handle of this executable.
        let module = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
        HINSTANCE(module.0)
    }

    fn register(class: PCWSTR, procedure: windows::Win32::UI::WindowsAndMessaging::WNDPROC) {
        let description = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: procedure,
            hInstance: instance(),
            lpszClassName: class,
            ..Default::default()
        };
        // SAFETY: the description is fully initialised and its strings live as long as the process (the class name
        // buffers are kept by the caller until the window exists; the system copies the name).
        let _ = unsafe { RegisterClassExW(&description) };
    }

    fn make_main_window() {
        let class = main_class();
        // SAFETY: the class is registered by `run` and the strings are valid null-terminated buffers.
        let created = unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(class.as_ptr()),
                w!("Sucrose application fixture"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                640,
                360,
                None,
                None,
                Some(instance()),
                None,
            )
        };
        match created {
            Ok(hwnd) => {
                log(&format!(
                    "window class={} hwnd={:#x}",
                    String::from_utf16_lossy(&class[..class.len() - 1]),
                    hwnd.0 as usize
                ));
                // SAFETY: timers of a window this thread owns; the procedure handles WM_TIMER.
                unsafe {
                    SetTimer(Some(hwnd), REDRAW_TIMER, 100, None);
                    if has_mode("mover") {
                        SetTimer(Some(hwnd), MOVE_TIMER, 200, None);
                    }
                    if has_mode("recreate") && !RECREATING.load(Ordering::SeqCst) {
                        SetTimer(Some(hwnd), RECREATE_TIMER, 3000, None);
                    }
                    if has_mode("exits") {
                        SetTimer(Some(hwnd), EXIT_TIMER, 3000, None);
                    }
                }
            }
            Err(error) => log(&format!("window failed {error}")),
        }
    }

    fn note_input(text: String) {
        log(&text);
        if let Ok(mut last) = LAST_INPUT.lock() {
            *last = text;
        }
    }

    fn coordinates(lparam: LPARAM) -> (i32, i32) {
        (
            i32::from((lparam.0 & 0xFFFF) as i16),
            i32::from(((lparam.0 >> 16) & 0xFFFF) as i16),
        )
    }

    unsafe extern "system" fn main_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_TIMER => {
                match wparam.0 {
                    REDRAW_TIMER => {
                        // SAFETY: invalidates the window this procedure belongs to.
                        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                    }
                    MOVE_TIMER => {
                        let offset = i32::try_from(START.get().map_or(0, |at| at.elapsed().as_millis() / 200 % 40))
                            .unwrap_or(0)
                            * 4;
                        // SAFETY: moves the window this procedure belongs to.
                        let _ = unsafe { SetWindowPos(hwnd, None, offset, offset, 0, 0, SWP_NOSIZE | SWP_NOZORDER) };
                    }
                    EXIT_TIMER => {
                        log("exits now");
                        // SAFETY: ends this thread's message loop, so the program ends.
                        unsafe { PostQuitMessage(0) };
                    }
                    RECREATE_TIMER => {
                        // SAFETY: ends the timer and the window of this procedure, then makes a new one.
                        unsafe {
                            let _ = KillTimer(Some(hwnd), RECREATE_TIMER);
                            RECREATING.store(true, Ordering::SeqCst);
                            let _ = DestroyWindow(hwnd);
                        }
                        make_main_window();
                        RECREATING.store(false, Ordering::SeqCst);
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_SIZE => {
                let (width, height) = coordinates(lparam);
                if WIDTH.swap(width, Ordering::SeqCst) != width || HEIGHT.swap(height, Ordering::SeqCst) != height {
                    log(&format!("size w={width} h={height}"));
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                // SAFETY: every BeginPaint is paired with an EndPaint; the brush is deleted after use.
                unsafe {
                    let hdc = BeginPaint(hwnd, &mut paint);
                    let mut client = RECT::default();
                    let _ = GetClientRect(hwnd, &mut client);
                    let elapsed = START.get().map_or(0, |at| at.elapsed().as_millis());
                    let phase = (elapsed / 10 % 256) as u8;
                    let brush: HBRUSH = CreateSolidBrush(rgb(phase, 255 - phase, 160));
                    FillRect(hdc, &client, brush);
                    let _ = DeleteObject(HGDIOBJ(brush.0));
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, rgb(0, 0, 0));
                    let text = LAST_INPUT.lock().map(|last| last.clone()).unwrap_or_default();
                    let line = format!(
                        "pid {} size {}x{} {}",
                        GetCurrentProcessId(),
                        client.right - client.left,
                        client.bottom - client.top,
                        text
                    );
                    let line: Vec<u16> = line.encode_utf16().collect();
                    let _ = TextOutW(hdc, 10, 10, &line);
                    let _ = EndPaint(hwnd, &paint);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = coordinates(lparam);
                note_input(format!("input mousemove x={x} y={y}"));
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let (x, y) = coordinates(lparam);
                let name = if message == WM_LBUTTONDOWN {
                    "lbuttondown"
                } else {
                    "lbuttonup"
                };
                note_input(format!("input {name} x={x} y={y}"));
                LRESULT(0)
            }
            WM_KEYDOWN | WM_KEYUP => {
                note_input(format!("input key vk={} up={}", wparam.0, message == WM_KEYUP));
                LRESULT(0)
            }
            WM_DESTROY => {
                if !RECREATING.load(Ordering::SeqCst) {
                    // SAFETY: ends this thread's message loop.
                    unsafe { PostQuitMessage(0) };
                }
                LRESULT(0)
            }
            // SAFETY: the default procedure of the window this procedure belongs to.
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    unsafe extern "system" fn launcher_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_COMMAND if wparam.0 & 0xFFFF == PLAY_BUTTON_ID => {
                log("launcher play clicked");
                // SAFETY: ends the launcher window of this procedure; the main window follows.
                let _ = unsafe { DestroyWindow(hwnd) };
                make_main_window();
                LRESULT(0)
            }
            // SAFETY: the default procedure of the window this procedure belongs to.
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    fn make_launcher() {
        // SAFETY: the classes are registered by `run`; the strings are static.
        unsafe {
            if let Ok(dialog) = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                LAUNCHER_CLASS,
                w!("Sucrose application launcher"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                320,
                200,
                None,
                None,
                Some(instance()),
                None,
            ) {
                let _ = CreateWindowExW(
                    Default::default(),
                    w!("BUTTON"),
                    w!("Play!"),
                    WS_CHILD | WS_VISIBLE | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                    20,
                    20,
                    120,
                    40,
                    Some(dialog),
                    Some(windows::Win32::UI::WindowsAndMessaging::HMENU(PLAY_BUTTON_ID as *mut _)),
                    Some(instance()),
                    None,
                );
                log("launcher shown");
            }
        }
    }

    /// A quiet 440 Hz tone as an in-memory WAV (8 kHz, mono, 16 bit, one second, a whole number of periods so it loops
    /// without a click).
    fn tone() -> &'static [u8] {
        const RATE: u32 = 8000;
        let samples: Vec<i16> = (0..RATE)
            .map(|n| {
                let phase = 2.0 * std::f64::consts::PI * 440.0 * f64::from(n) / f64::from(RATE);
                (phase.sin() * 0.05 * f64::from(i16::MAX)) as i16
            })
            .collect();
        let data_len = (samples.len() * 2) as u32;
        let mut wav = Vec::with_capacity(44 + samples.len() * 2);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16_u32.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&RATE.to_le_bytes());
        wav.extend_from_slice(&(RATE * 2).to_le_bytes());
        wav.extend_from_slice(&2_u16.to_le_bytes());
        wav.extend_from_slice(&16_u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        Box::leak(wav.into_boxed_slice())
    }

    pub fn run() {
        let _ = START.set(Instant::now());
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        {
            let _ = LOG_PATH.set(dir.join("app-wallpaper.log"));
        }
        let line = command_line();
        let after_exe = if let Some(rest) = line.strip_prefix('"') {
            rest.split_once('"').map_or("", |(_, tail)| tail)
        } else {
            line.split_once(' ').map_or("", |(_, tail)| tail)
        };
        let modes: Vec<String> = after_exe
            .split(|c: char| c.is_whitespace() || c == '"')
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
            .collect();
        let _ = MODES.set(modes);
        // SAFETY: no argument.
        log(&format!("started pid={} cmdline={line}", unsafe {
            GetCurrentProcessId()
        }));

        if has_mode("nowindow") {
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        if has_mode("sound") {
            let wav = tone();
            // SAFETY: the buffer is leaked, so it outlives the asynchronous looping playback.
            let _ = unsafe { PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_LOOP) };
            log("sound on");
        }
        let class = main_class();
        register(PCWSTR(class.as_ptr()), Some(main_proc));
        register(LAUNCHER_CLASS, Some(launcher_proc));
        if has_mode("launcher") {
            make_launcher();
        } else {
            make_main_window();
        }
        let mut message = MSG::default();
        // SAFETY: the standard message loop of this thread; GetMessageW returns false on WM_QUIT.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
            // SAFETY: the message was filled by GetMessageW just above.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

//! The window libVLC plays in on Windows: a child of the desktop surface that the engine creates when it starts, so
//! libVLC's own video windows live inside it instead of directly in the surface.
//!
//! libVLC creates its video windows again after every stop (the Heavy pause lets go of the video output, D-044) and raises
//! them above their siblings once they show a picture. Directly in the surface they covered the frame the surface holds
//! above the engine during a Heavy pause, so the resume showed libVLC's black window and the start of the file; inside
//! this window they stay below it (debug libvlc-loop-and-resume-black). The window is black where libVLC's window does
//! not cover it, like the surface behind it, and lets the mouse through.

#[cfg(windows)]
pub use imp::VideoWindow;

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    use sucrose_engine::engine::EngineError;
    use windows::{
        Win32::{
            Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
            Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH},
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SWP_NOACTIVATE, SWP_NOZORDER,
                SetWindowPos, WM_NCHITTEST, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE,
                WS_VISIBLE,
            },
        },
        core::{HRESULT, w},
    };

    /// `ERROR_CLASS_ALREADY_EXISTS`.
    const CLASS_EXISTS: u32 = 1410;

    /// `HTTRANSPARENT`: the window never takes the mouse; the desktop behind it does.
    const HIT_TRANSPARENT: isize = -1;

    unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message == WM_NCHITTEST {
            return LRESULT(HIT_TRANSPARENT);
        }
        // SAFETY: the arguments are the ones the system passed to this procedure, forwarded unchanged.
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    /// The child window of the desktop surface libVLC plays in. It belongs to the surface thread, which creates and
    /// resizes it. It has no `Drop`: it goes with the surface, after the player that renders into it (the renderer drops
    /// the engine before the surface); only a start that fails before the player plays destroys it at once.
    #[derive(Debug)]
    pub struct VideoWindow {
        window: HWND,
    }

    impl VideoWindow {
        /// Creates a visible black child window of the surface `parent` (its handle as the IPC carries it) at 0,0 with the
        /// surface's `size`.
        ///
        /// # Errors
        /// When the window class or the window cannot be created.
        pub fn create(parent: u64, size: (u32, u32)) -> Result<Self, EngineError> {
            let failed = |what: &str, error: windows::core::Error| EngineError::Start {
                reason: format!("the video window could not be created ({what}: {error})"),
            };
            // SAFETY: a null module name returns the handle of this executable.
            let module = unsafe { GetModuleHandleW(None) }.map_err(|error| failed("GetModuleHandleW", error))?;
            let instance = HINSTANCE(module.0);
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                // SAFETY: a stock brush is owned by the system and never deleted.
                hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
                lpszClassName: w!("SucroseVlcPlayer"),
                ..Default::default()
            };
            // SAFETY: `class` is fully initialized; its procedure and class name live for the whole process.
            if unsafe { RegisterClassExW(&class) } == 0 {
                let error = windows::core::Error::from_thread();
                if error.code() != HRESULT::from_win32(CLASS_EXISTS) {
                    return Err(failed("RegisterClassExW", error));
                }
            }
            let (width, height) = pixels(size);
            let parent = HWND(parent as usize as *mut c_void);
            // SAFETY: the class was registered above and the strings are valid; `parent` is the surface window, owned by
            // this thread, which destroys this child with it.
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE,
                    w!("SucroseVlcPlayer"),
                    w!("Sucrose video"),
                    WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                    0,
                    0,
                    width,
                    height,
                    Some(parent),
                    None,
                    Some(instance),
                    None,
                )
            }
            .map_err(|error| failed("CreateWindowExW", error))?;
            Ok(Self { window })
        }

        /// The window's handle, as libVLC takes it.
        #[must_use]
        pub fn handle(&self) -> u64 {
            self.window.0 as usize as u64
        }

        /// Gives the window the surface's new size; libVLC's own windows follow it.
        pub fn resize(&self, size: (u32, u32)) {
            let (width, height) = pixels(size);
            // SAFETY: `window` is the child this value created; it lives as long as the surface this thread owns.
            let moved = unsafe { SetWindowPos(self.window, None, 0, 0, width, height, SWP_NOZORDER | SWP_NOACTIVATE) };
            if let Err(error) = moved {
                tracing::warn!(%error, "cannot resize the video window");
            }
        }

        /// Destroys the window at once: only for a start that failed before libVLC played in it.
        pub fn destroy(self) {
            // SAFETY: the window was created by this value on this thread, and nothing renders into it.
            let _ = unsafe { DestroyWindow(self.window) };
        }
    }

    /// A window size in the signed pixels Win32 takes, never below one pixel.
    fn pixels(size: (u32, u32)) -> (i32, i32) {
        let side = |value: u32| i32::try_from(value.max(1)).unwrap_or(i32::MAX);
        (side(size.0), side(size.1))
    }
}

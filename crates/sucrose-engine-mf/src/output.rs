//! The frame-server video output of the built-in player (D-048, amended in 04-82): Media Foundation's media engine only
//! decodes; Sucrose copies each new frame into a texture of its own and draws it with Direct2D, with the shared fit
//! rectangles of [`sucrose_engine::fit`], onto a swap chain on the player's child window. The pure helpers (which rectangles,
//! how big the frame texture is) are the same on every OS; the GPU objects ([`VideoOutput`]) exist on Windows only.

use sucrose_core::settings::Stretch;
use sucrose_engine::fit::{Rect, fit};

/// The longest side a Direct3D 11 2D texture may have.
const MAX_TEXTURE_SIDE: u32 = 16384;

/// The destination on the surface and the part of the frame drawn there for `stretch`: the shared fit rectangles
/// (`sucrose_engine::fit`) for a frame of `native` pixels on a surface of `surface` pixels, both in pixels. `None` when
/// the frame has no size (an audio-only file, or the size is not known yet): nothing is drawn then.
#[must_use]
pub fn draw_rects(stretch: Stretch, native: (u32, u32), surface: (u32, u32)) -> Option<(Rect, Rect)> {
    if native.0 == 0 || native.1 == 0 {
        return None;
    }
    Some(fit(stretch, native, surface))
}

/// The size of the texture a frame of `native` pixels is copied into: the native size, with the longer side clamped to
/// the Direct3D 11 limit (16384) and the aspect ratio kept, each side at least one pixel. `None` for a side of 0.
#[must_use]
pub fn frame_texture_size(native: (u32, u32)) -> Option<(u32, u32)> {
    let (width, height) = native;
    if width == 0 || height == 0 {
        return None;
    }
    let longest = width.max(height);
    if longest <= MAX_TEXTURE_SIDE {
        return Some(native);
    }
    let scale = f64::from(MAX_TEXTURE_SIDE) / f64::from(longest);
    let side = |value: u32| ((f64::from(value) * scale).round() as u32).clamp(1, MAX_TEXTURE_SIDE);
    Some((side(width), side(height)))
}

/// How long a paused, ended or released player waits for a command before it looks at the media engine again.
pub const IDLE: std::time::Duration = std::time::Duration::from_millis(100);

/// The longest the worker waits for one vertical blank (T-04-179, 04-88): a display that delivers none cannot keep the
/// player from stopping, and its pacing falls back to a short sleep.
pub const VBLANK_WAIT_BOUND: std::time::Duration = std::time::Duration::from_millis(100);

/// How the player's render loop waits for its next turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// For the display's next vertical blank: frames are taken at the display's rate.
    VBlank,
    /// For a command, at most this long.
    Idle(std::time::Duration),
}

/// How the render loop waits for its next turn: an engine that plays is paced by the display, no engine, a paused or an
/// ended one waits on commands (a play, resume, seek, load or stretch change wakes it at once).
#[must_use]
pub fn pace(engine: bool, paused: bool, ended: bool) -> Pace {
    if engine && !paused && !ended {
        Pace::VBlank
    } else {
        Pace::Idle(IDLE)
    }
}

/// What a failed GPU call means for the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFault {
    /// The device was removed or reset, or Direct2D wants its target made again: the output is rebuilt.
    Lost,
    /// Any other error: the frame is skipped.
    Other,
}

impl OutputFault {
    /// Tells a lost device (`DXGI_ERROR_DEVICE_REMOVED` 0x887A0005, `DXGI_ERROR_DEVICE_RESET` 0x887A0007,
    /// `D2DERR_RECREATE_TARGET` 0x8899000C) from other errors, by HRESULT.
    #[must_use]
    pub fn of(hresult: u32) -> Self {
        match hresult {
            0x887A_0005 | 0x887A_0007 | 0x8899_000C => Self::Lost,
            _ => Self::Other,
        }
    }
}

/// What to do about a lost device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    /// Make the output again and go on.
    Rebuild,
    /// Too many losses in a row: stop drawing and fail the renderer.
    GiveUp,
}

/// The loss in a row that ends the renderer as a failed start (the first and second are rebuilt).
const LOSSES_BEFORE_GIVING_UP: u32 = 3;

/// Counts the devices lost in a row without a presented frame in between.
#[derive(Debug, Default)]
pub struct Losses {
    in_a_row: u32,
}

impl Losses {
    /// A device was lost: rebuild, or give up when this is the third loss in a row.
    pub fn lost(&mut self) -> Recovery {
        self.in_a_row = self.in_a_row.saturating_add(1);
        if self.in_a_row >= LOSSES_BEFORE_GIVING_UP {
            Recovery::GiveUp
        } else {
            Recovery::Rebuild
        }
    }

    /// A frame was presented: the count starts again.
    pub fn presented(&mut self) {
        self.in_a_row = 0;
    }
}

#[cfg(windows)]
pub use gpu::{OutputError, VideoOutput};

#[cfg(windows)]
mod gpu {
    use std::{thread, time::Duration};

    use sucrose_core::settings::Stretch;
    use sucrose_engine::fit::Rect;
    use windows::{
        Win32::{
            Foundation::{E_POINTER, HMODULE, HWND, RECT},
            Graphics::{
                Direct2D::{
                    Common::{D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
                    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                    D2D1_INTERPOLATION_MODE_LINEAR, D2D1CreateFactory, ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1,
                    ID2D1Image,
                },
                Direct3D::D3D_DRIVER_TYPE_HARDWARE,
                Direct3D11::{
                    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
                    D3D11CreateDevice, ID3D11Device, ID3D11Multithread, ID3D11Texture2D,
                },
                Dxgi::{
                    Common::{
                        DXGI_ALPHA_MODE_UNSPECIFIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
                    },
                    DXGI_MWA_NO_ALT_ENTER, DXGI_MWA_NO_WINDOW_CHANGES, DXGI_PRESENT, DXGI_SCALING_STRETCH,
                    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT, DXGI_SWAP_EFFECT_DISCARD,
                    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGIOutput,
                    IDXGISurface, IDXGISwapChain1,
                },
            },
            Media::MediaFoundation::{IMFDXGIDeviceManager, IMFMediaEngine, MFARGB, MFCreateDXGIDeviceManager},
        },
        core::Interface,
    };

    use super::{OutputFault, VBLANK_WAIT_BOUND, draw_rects, frame_texture_size};
    use crate::vblank::{BoundedWait, Wait};

    /// The swap chain's presentation model: the bitblt model draws into the window's own surface, which PrintWindow
    /// reads (the held frame of D-044); the flip models present through composition, as the rejected DirectComposition
    /// visual did.
    const SWAP_EFFECT: DXGI_SWAP_EFFECT = DXGI_SWAP_EFFECT_DISCARD;
    /// The swap chain's name in the log.
    const SWAP_EFFECT_NAME: &str = "DISCARD";
    /// How many buffers the swap chain has.
    const BUFFERS: u32 = 1;

    /// A Direct3D, DXGI, Direct2D or Media Foundation call that failed: which call and its HRESULT.
    #[derive(Debug, Clone)]
    pub struct OutputError {
        /// The call that failed.
        pub what: &'static str,
        /// Its HRESULT.
        pub hresult: u32,
        message: String,
    }

    impl OutputError {
        /// An error of the call `what`.
        #[must_use]
        pub fn of(what: &'static str, error: &windows::core::Error) -> Self {
            Self {
                what,
                hresult: error.code().0 as u32,
                message: error.message(),
            }
        }

        /// Whether this error is a lost device (rebuild the output) or another one (skip the frame).
        #[must_use]
        pub fn fault(&self) -> OutputFault {
            OutputFault::of(self.hresult)
        }

        fn missing(what: &'static str) -> Self {
            Self {
                what,
                hresult: E_POINTER.0 as u32,
                message: "the call returned no object".to_owned(),
            }
        }

        fn gone() -> Self {
            Self {
                what: "the video output",
                hresult: E_POINTER.0 as u32,
                message: "the video output's GPU objects are not there".to_owned(),
            }
        }
    }

    impl std::fmt::Display for OutputError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "{} failed (0x{:08X}): {}",
                self.what,
                self.hresult,
                self.message.trim()
            )
        }
    }

    impl std::error::Error for OutputError {}

    fn rect(rect: Rect) -> D2D_RECT_F {
        D2D_RECT_F {
            left: rect[0],
            top: rect[1],
            right: rect[2],
            bottom: rect[3],
        }
    }

    /// The texture a frame is copied into and its Direct2D view.
    struct Frame {
        texture: ID3D11Texture2D,
        bitmap: ID2D1Bitmap1,
        size: (u32, u32),
    }

    /// Everything that depends on the Direct3D device and is made again after the device was lost.
    struct Parts {
        device: ID3D11Device,
        swap: IDXGISwapChain1,
        context: ID2D1DeviceContext,
        /// The swap chain's back buffer as Direct2D's target.
        target: Option<ID2D1Bitmap1>,
        frame: Option<Frame>,
        /// The wait for the vertical blank of the output the window is on, bounded by [`VBLANK_WAIT_BOUND`] (T-04-179).
        waiter: Option<BoundedWait>,
    }

    /// The player's frame-server output: a Direct3D 11 device that the media engine shares through a DXGI device
    /// manager, a swap chain on the player's child window and Direct2D drawing the frames. Created, used and dropped on
    /// the player's worker thread only (T-04-178).
    pub struct VideoOutput {
        manager: IMFDXGIDeviceManager,
        token: u32,
        factory: ID2D1Factory1,
        window: HWND,
        /// The swap chain's size: the surface's size.
        size: (u32, u32),
        parts: Option<Parts>,
        vblank_warned: bool,
        /// A vertical-blank wait timed out and no blank has come since: the timeout is logged once per stretch.
        vblank_timed_out: bool,
    }

    /// An output reference moved to the helper thread of a bounded wait.
    struct SendOutput(IDXGIOutput);

    // SAFETY: DXGI interfaces are free-threaded; the helper only calls `WaitForVBlank` on its own reference while the
    // worker keeps the swap chain, and the reference is released when the helper's call returns (D-011).
    unsafe impl Send for SendOutput {}

    fn create_device() -> Result<ID3D11Device, OutputError> {
        let mut device = None;
        // SAFETY: the out pointer is valid for the call; the default adapter and a hardware driver need no other input.
        unsafe {
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                None,
            )
        }
        .map_err(|error| OutputError::of("D3D11CreateDevice", &error))?;
        let device = device.ok_or_else(|| OutputError::missing("D3D11CreateDevice"))?;
        // The media engine uses the device from threads of its own.
        let multithread: ID3D11Multithread = device
            .cast()
            .map_err(|error| OutputError::of("ID3D11Multithread", &error))?;
        // SAFETY: the interface was just queried from the live device.
        let _ = unsafe { multithread.SetMultithreadProtected(true) };
        Ok(device)
    }

    /// Direct2D's target bitmap over the swap chain's back buffer, at 96 dpi: one DIP is one pixel, as in the GIF
    /// presenter.
    fn target_bitmap(context: &ID2D1DeviceContext, swap: &IDXGISwapChain1) -> Result<ID2D1Bitmap1, OutputError> {
        // SAFETY: buffer 0 exists; the interface is queried from it.
        let surface: IDXGISurface =
            unsafe { swap.GetBuffer(0) }.map_err(|error| OutputError::of("GetBuffer", &error))?;
        let properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        // SAFETY: the surface and the properties are valid for the call.
        unsafe { context.CreateBitmapFromDxgiSurface(&surface, Some(&raw const properties)) }
            .map_err(|error| OutputError::of("CreateBitmapFromDxgiSurface (target)", &error))
    }

    impl Frame {
        fn create(device: &ID3D11Device, context: &ID2D1DeviceContext, size: (u32, u32)) -> Result<Self, OutputError> {
            let description = D3D11_TEXTURE2D_DESC {
                Width: size.0,
                Height: size.1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut texture = None;
            // SAFETY: the description and the out pointer are valid for the call.
            unsafe { device.CreateTexture2D(&raw const description, None, Some(&raw mut texture)) }
                .map_err(|error| OutputError::of("CreateTexture2D", &error))?;
            let texture = texture.ok_or_else(|| OutputError::missing("CreateTexture2D"))?;
            let surface: IDXGISurface = texture
                .cast()
                .map_err(|error| OutputError::of("IDXGISurface", &error))?;
            let properties = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                ..Default::default()
            };
            // SAFETY: the surface and the properties are valid for the call.
            let bitmap = unsafe { context.CreateBitmapFromDxgiSurface(&surface, Some(&raw const properties)) }
                .map_err(|error| OutputError::of("CreateBitmapFromDxgiSurface (frame)", &error))?;
            Ok(Self { texture, bitmap, size })
        }
    }

    impl Parts {
        /// A new device (handed to the media engine's manager), swap chain on `window`, Direct2D context and target.
        fn build(
            manager: &IMFDXGIDeviceManager,
            token: u32,
            factory: &ID2D1Factory1,
            window: HWND,
            size: (u32, u32),
        ) -> Result<Self, OutputError> {
            let device = create_device()?;
            // SAFETY: the device is alive; the manager keeps its own reference.
            unsafe { manager.ResetDevice(&device, token) }.map_err(|error| OutputError::of("ResetDevice", &error))?;
            let dxgi: IDXGIDevice = device.cast().map_err(|error| OutputError::of("IDXGIDevice", &error))?;
            // SAFETY: the interfaces are queried from live objects.
            let dxgi_factory: IDXGIFactory2 = unsafe { dxgi.GetAdapter().and_then(|adapter| adapter.GetParent()) }
                .map_err(|error| OutputError::of("IDXGIFactory2", &error))?;
            let description = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: BUFFERS,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: SWAP_EFFECT,
                AlphaMode: DXGI_ALPHA_MODE_UNSPECIFIED,
                ..Default::default()
            };
            // SAFETY: the description is valid for the call, `window` is the player's live child window and the device is alive.
            let swap = unsafe {
                dxgi_factory.CreateSwapChainForHwnd(&device, window, &raw const description, None, None::<&IDXGIOutput>)
            }
            .map_err(|error| OutputError::of("CreateSwapChainForHwnd", &error))?;
            // DXGI never watches the surface thread's messages: no window subclass, no Alt+Enter (T-04-179).
            // SAFETY: `window` is live.
            let associated = unsafe {
                dxgi_factory.MakeWindowAssociation(window, DXGI_MWA_NO_WINDOW_CHANGES | DXGI_MWA_NO_ALT_ENTER)
            };
            if let Err(error) = associated {
                tracing::warn!(%error, "cannot stop DXGI from watching the video window");
            }
            // SAFETY: the DXGI device is alive.
            let d2d_device = unsafe { factory.CreateDevice(&dxgi) }
                .map_err(|error| OutputError::of("ID2D1Factory1::CreateDevice", &error))?;
            // SAFETY: the Direct2D device is alive.
            let context = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }
                .map_err(|error| OutputError::of("CreateDeviceContext", &error))?;
            let target = target_bitmap(&context, &swap)?;
            // SAFETY: the bitmap was created for this context's device.
            unsafe { context.SetTarget(&target) };
            Ok(Self {
                device,
                swap,
                context,
                target: Some(target),
                frame: None,
                waiter: None,
            })
        }
    }

    impl VideoOutput {
        /// Creates the device, the manager the media engine takes, the swap chain on `window` (the player's child window,
        /// as its handle) of `surface` pixels and the Direct2D objects.
        ///
        /// # Errors
        /// The call that failed and its HRESULT.
        pub fn new(window: u64, surface: (u32, u32)) -> Result<Self, OutputError> {
            let size = (surface.0.max(1), surface.1.max(1));
            let window = HWND(window as usize as *mut std::ffi::c_void);
            let mut token = 0_u32;
            let mut manager = None;
            // SAFETY: both out pointers are valid for the call.
            unsafe { MFCreateDXGIDeviceManager(&raw mut token, &raw mut manager) }
                .map_err(|error| OutputError::of("MFCreateDXGIDeviceManager", &error))?;
            let manager = manager.ok_or_else(|| OutputError::missing("MFCreateDXGIDeviceManager"))?;
            // SAFETY: only the worker thread draws with this factory.
            let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|error| OutputError::of("D2D1CreateFactory", &error))?;
            let parts = Parts::build(&manager, token, &factory, window, size)?;
            tracing::info!(
                swap_effect = SWAP_EFFECT_NAME,
                buffers = BUFFERS,
                size = format_args!("{}x{}", size.0, size.1),
                "media foundation output created"
            );
            Ok(Self {
                manager,
                token,
                factory,
                window,
                size,
                parts: Some(parts),
                vblank_warned: false,
                vblank_timed_out: false,
            })
        }

        /// Makes the device, the swap chain, the Direct2D objects and the frame texture again after the device was lost,
        /// and hands the new device to the media engine's manager with `ResetDevice` (the engine keeps the manager). The
        /// kept frame is gone: the next frame the engine delivers is drawn.
        ///
        /// # Errors
        /// The call that failed and its HRESULT; the output then has no GPU objects until it is rebuilt again.
        pub fn rebuild(&mut self) -> Result<(), OutputError> {
            // The old swap chain goes first: a window takes one at a time.
            self.parts = None;
            self.parts = Some(Parts::build(
                &self.manager,
                self.token,
                &self.factory,
                self.window,
                self.size,
            )?);
            tracing::info!(
                swap_effect = SWAP_EFFECT_NAME,
                size = format_args!("{}x{}", self.size.0, self.size.1),
                "media foundation output created again"
            );
            Ok(())
        }

        /// The DXGI device manager the media engine is created with.
        #[must_use]
        pub fn manager(&self) -> &IMFDXGIDeviceManager {
            &self.manager
        }

        fn parts(&mut self) -> Result<&mut Parts, OutputError> {
            self.parts.as_mut().ok_or_else(OutputError::gone)
        }

        /// Whether a frame was copied in, so there is a picture to draw again.
        #[must_use]
        pub fn has_frame(&self) -> bool {
            self.parts.as_ref().is_some_and(|parts| parts.frame.is_some())
        }

        /// The size of the frame texture, once there is one.
        #[must_use]
        pub fn frame_size(&self) -> Option<(u32, u32)> {
            self.parts.as_ref()?.frame.as_ref().map(|frame| frame.size)
        }

        /// Copies the media engine's current frame (a video of `native` pixels) into the frame texture, made again when
        /// the size changed.
        ///
        /// # Errors
        /// The call that failed and its HRESULT.
        pub fn transfer(&mut self, engine: &IMFMediaEngine, native: (u32, u32)) -> Result<(), OutputError> {
            let Some(size) = frame_texture_size(native) else {
                return Ok(());
            };
            let parts = self.parts()?;
            if parts.frame.as_ref().map(|frame| frame.size) != Some(size) {
                parts.frame = None;
                parts.frame = Some(Frame::create(&parts.device, &parts.context, size)?);
            }
            let Some(frame) = &parts.frame else {
                return Err(OutputError::gone());
            };
            let destination = RECT {
                left: 0,
                top: 0,
                right: i32::try_from(size.0).unwrap_or(i32::MAX),
                bottom: i32::try_from(size.1).unwrap_or(i32::MAX),
            };
            let border = MFARGB {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbAlpha: 255,
            };
            // SAFETY: the texture was made on the device the engine shares; the rectangle and the colour live for the
            // call; no source rectangle means the whole frame, which has the texture's aspect ratio.
            unsafe { engine.TransferVideoFrame(&frame.texture, None, &raw const destination, Some(&raw const border)) }
                .map_err(|error| OutputError::of("TransferVideoFrame", &error))
        }

        /// Draws the kept frame over black with the fit rectangles of `stretch` (nothing but the black clear when there is no
        /// frame or it has no size) into the back buffer.
        ///
        /// # Errors
        /// The call that failed and its HRESULT.
        pub fn draw(&mut self, stretch: Stretch) -> Result<(), OutputError> {
            let surface = self.size;
            let parts = self.parts()?;
            if parts.target.is_none() {
                let target = target_bitmap(&parts.context, &parts.swap)?;
                // SAFETY: the bitmap was created for this context's device.
                unsafe { parts.context.SetTarget(&target) };
                parts.target = Some(target);
            }
            let rects = parts
                .frame
                .as_ref()
                .and_then(|frame| draw_rects(stretch, frame.size, surface).map(|rects| (rects, frame)));
            let black = D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            };
            // SAFETY: the context belongs to this thread; the pointers passed are valid for each call and the bitmaps
            // were created for this context's device.
            unsafe {
                parts.context.BeginDraw();
                parts.context.Clear(Some(&raw const black));
                if let Some(((destination, source), frame)) = rects {
                    let (destination, source) = (rect(destination), rect(source));
                    parts.context.DrawBitmap(
                        &frame.bitmap,
                        Some(&raw const destination),
                        1.0,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        Some(&raw const source),
                        None,
                    );
                }
                parts.context.EndDraw(None, None)
            }
            .map_err(|error| OutputError::of("EndDraw", &error))
        }

        /// Presents the back buffer.
        ///
        /// # Errors
        /// The call that failed and its HRESULT.
        pub fn present(&mut self) -> Result<(), OutputError> {
            let parts = self.parts()?;
            // SAFETY: the swap chain is alive; no sync interval, no flags.
            unsafe { parts.swap.Present(0, DXGI_PRESENT(0)) }
                .ok()
                .map_err(|error| OutputError::of("Present", &error))
        }

        /// Waits for the next vertical blank of the output the window is on, at most [`VBLANK_WAIT_BOUND`]: a helper
        /// thread runs `WaitForVBlank`, so the worker (and `Player::shutdown`) never waits on a display that delivers
        /// none (T-04-179). A window with no output, a failed wait or a timeout falls back to a short sleep (a timeout
        /// is logged once); when a blank comes again the wait goes back to vertical blanks.
        pub fn wait_for_vblank(&mut self) {
            if let Some(parts) = self.parts.as_mut() {
                if parts.waiter.is_none() {
                    // SAFETY: the swap chain is alive.
                    parts.waiter = unsafe { parts.swap.GetContainingOutput() }.ok().map(|output| {
                        let output = SendOutput(output);
                        BoundedWait::new(move || {
                            // SAFETY: the helper's output reference keeps the output alive for the call.
                            unsafe { output.0.WaitForVBlank() }.is_ok()
                        })
                    });
                }
                if let Some(waiter) = parts.waiter.as_mut() {
                    match waiter.wait(VBLANK_WAIT_BOUND) {
                        Wait::Blank => {
                            self.vblank_timed_out = false;
                            return;
                        }
                        Wait::TimedOut => {
                            if !self.vblank_timed_out {
                                self.vblank_timed_out = true;
                                tracing::warn!(
                                    bound_ms = VBLANK_WAIT_BOUND.as_millis(),
                                    "the vertical blank did not come within 100 ms, the player paces its frames with a short sleep"
                                );
                            }
                            thread::sleep(Duration::from_millis(4));
                            return;
                        }
                        Wait::Failed => parts.waiter = None,
                    }
                }
            }
            if !self.vblank_warned {
                self.vblank_warned = true;
                tracing::warn!(
                    "no output to wait on for the vertical blank, the player paces its frames with a short sleep"
                );
            }
            thread::sleep(Duration::from_millis(4));
        }

        /// Gives the swap chain the surface's new size.
        ///
        /// # Errors
        /// The call that failed and its HRESULT.
        pub fn resize(&mut self, surface: (u32, u32)) -> Result<(), OutputError> {
            let surface = (surface.0.max(1), surface.1.max(1));
            if surface == self.size {
                return Ok(());
            }
            let parts = self.parts()?;
            // SAFETY: the buffers can only be resized once nothing refers to them.
            unsafe { parts.context.SetTarget(None::<&ID2D1Image>) };
            parts.target = None;
            // SAFETY: the swap chain is alive and no reference to its buffers is left.
            unsafe {
                parts
                    .swap
                    .ResizeBuffers(0, surface.0, surface.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
            }
            .map_err(|error| OutputError::of("ResizeBuffers", &error))?;
            let target = target_bitmap(&parts.context, &parts.swap)?;
            // SAFETY: the bitmap was created for this context's device.
            unsafe { parts.context.SetTarget(&target) };
            parts.target = Some(target);
            parts.waiter = None;
            self.size = surface;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SURFACES: [(u32, u32); 4] = [(1920, 1080), (1080, 1920), (3840, 1080), (1920, 1032)];

    fn drawn(stretch: Stretch, native: (u32, u32), surface: (u32, u32)) -> (Rect, Rect) {
        draw_rects(stretch, native, surface).expect("a video with a size is drawn")
    }

    #[test]
    fn a_square_video_on_a_wide_surface_is_drawn_like_the_gif_renderer_does() {
        const NATIVE: (u32, u32) = (720, 720);
        const SURFACE: (u32, u32) = (1920, 1080);

        // None: the whole frame at 1:1 in the centre.
        assert_eq!(
            drawn(Stretch::None, NATIVE, SURFACE),
            ([600.0, 180.0, 1320.0, 900.0], [0.0, 0.0, 720.0, 720.0])
        );
        // Fill: the whole frame over the whole surface (the media engine in HWND mode could not do this).
        assert_eq!(
            drawn(Stretch::Fill, NATIVE, SURFACE),
            ([0.0, 0.0, 1920.0, 1080.0], [0.0, 0.0, 720.0, 720.0])
        );
        // Uniform: the whole frame, bars left and right.
        assert_eq!(
            drawn(Stretch::Uniform, NATIVE, SURFACE),
            ([420.0, 0.0, 1500.0, 1080.0], [0.0, 0.0, 720.0, 720.0])
        );
        // Uniform to Fill: the surface is covered, the frame is cropped above and below.
        assert_eq!(
            drawn(Stretch::UniformToFill, NATIVE, SURFACE),
            ([0.0, 0.0, 1920.0, 1080.0], [0.0, 157.5, 720.0, 562.5])
        );
    }

    #[test]
    fn a_video_larger_than_the_surface_is_cropped_to_its_centre_for_none() {
        let (destination, source) = drawn(Stretch::None, (3840, 2160), (1920, 1080));

        assert_eq!(destination, [0.0, 0.0, 1920.0, 1080.0]);
        assert_eq!(source, [960.0, 540.0, 2880.0, 1620.0]);
    }

    #[test]
    fn every_mode_draws_inside_the_surface_for_odd_portrait_and_wide_clips() {
        for stretch in Stretch::ALL {
            for native in [
                (1, 1),
                (100, 30),
                (30, 100),
                (241, 241),
                (640, 360),
                (720, 720),
                (3840, 2160),
                (1080, 1920),
            ] {
                for surface in SURFACES {
                    let (destination, source) = drawn(*stretch, native, surface);
                    let context = format!("{stretch:?} {native:?} {surface:?}: {destination:?} {source:?}");
                    assert!(
                        destination[0] >= 0.0
                            && destination[1] >= 0.0
                            && destination[2] <= surface.0 as f32
                            && destination[3] <= surface.1 as f32,
                        "destination outside the surface, {context}"
                    );
                    assert!(
                        source[0] >= 0.0
                            && source[1] >= 0.0
                            && source[2] <= native.0 as f32
                            && source[3] <= native.1 as f32,
                        "source outside the frame, {context}"
                    );
                    if *stretch == Stretch::Fill {
                        assert_eq!(
                            destination,
                            [0.0, 0.0, surface.0 as f32, surface.1 as f32],
                            "Fill is the whole surface, {context}"
                        );
                        continue;
                    }
                    // The destination has the source part's aspect ratio to within a pixel.
                    let part = (source[2] - source[0], source[3] - source[1]);
                    let (width, height) = (destination[2] - destination[0], destination[3] - destination[1]);
                    let across = height * part.0 / part.1;
                    assert!(
                        (across - width).abs() <= 1.0 + part.0 / part.1,
                        "aspect ratio differs, {context}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_video_size_draws_nothing() {
        for stretch in Stretch::ALL {
            assert_eq!(draw_rects(*stretch, (0, 0), (1920, 1080)), None, "{stretch:?}");
            assert_eq!(draw_rects(*stretch, (0, 540), (1920, 1080)), None, "{stretch:?}");
            assert_eq!(draw_rects(*stretch, (960, 0), (1920, 1080)), None, "{stretch:?}");
        }
    }

    #[test]
    fn a_playing_video_is_paced_by_the_display_and_a_paused_or_ended_one_waits_for_commands() {
        assert_eq!(pace(true, false, false), Pace::VBlank);
        assert_eq!(pace(true, true, false), Pace::Idle(IDLE));
        assert_eq!(pace(true, false, true), Pace::Idle(IDLE));
        assert_eq!(pace(true, true, true), Pace::Idle(IDLE));
        // No engine (released at Heavy, or not created yet) waits on commands whatever the flags say.
        assert_eq!(pace(false, false, false), Pace::Idle(IDLE));
        assert_eq!(IDLE, std::time::Duration::from_millis(100));
    }

    #[test]
    fn a_lost_device_is_told_from_other_errors() {
        assert_eq!(
            OutputFault::of(0x887A_0005),
            OutputFault::Lost,
            "DXGI_ERROR_DEVICE_REMOVED"
        );
        assert_eq!(
            OutputFault::of(0x887A_0007),
            OutputFault::Lost,
            "DXGI_ERROR_DEVICE_RESET"
        );
        assert_eq!(
            OutputFault::of(0x8899_000C),
            OutputFault::Lost,
            "D2DERR_RECREATE_TARGET"
        );
        assert_eq!(OutputFault::of(0x8000_4005), OutputFault::Other, "E_FAIL");
        assert_eq!(
            OutputFault::of(0x887A_0001),
            OutputFault::Other,
            "DXGI_ERROR_INVALID_CALL"
        );
        assert_eq!(OutputFault::of(0), OutputFault::Other);
    }

    #[test]
    fn the_third_loss_in_a_row_gives_up_and_a_presented_frame_starts_the_count_again() {
        let mut losses = Losses::default();
        assert_eq!(losses.lost(), Recovery::Rebuild);
        assert_eq!(losses.lost(), Recovery::Rebuild);
        assert_eq!(losses.lost(), Recovery::GiveUp);

        let mut losses = Losses::default();
        assert_eq!(losses.lost(), Recovery::Rebuild);
        assert_eq!(losses.lost(), Recovery::Rebuild);
        losses.presented();
        assert_eq!(
            losses.lost(),
            Recovery::Rebuild,
            "a frame in between starts the count again"
        );
        assert_eq!(losses.lost(), Recovery::Rebuild);
        assert_eq!(losses.lost(), Recovery::GiveUp);
    }

    #[test]
    fn the_frame_texture_is_the_native_size_within_the_direct3d_limit() {
        assert_eq!(frame_texture_size((0, 0)), None);
        assert_eq!(frame_texture_size((0, 720)), None);
        assert_eq!(frame_texture_size((1, 1)), Some((1, 1)));
        assert_eq!(frame_texture_size((241, 241)), Some((241, 241)));
        assert_eq!(frame_texture_size((16384, 9000)), Some((16384, 9000)));
        assert_eq!(frame_texture_size((20000, 10000)), Some((16384, 8192)));
        assert_eq!(frame_texture_size((10000, 20000)), Some((8192, 16384)));
        // A hugely wide strip keeps at least one pixel on its short side.
        assert_eq!(frame_texture_size((1_000_000, 10)), Some((16384, 1)));
    }
}

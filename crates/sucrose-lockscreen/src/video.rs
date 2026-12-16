//! The video of a lock screen medium (legacy section 4.4): a Media Foundation source reader on the protected copy, a
//! hardware decoder first and a software one after it, paced by the presentation times and drawn on the canvas.
//!
//! The pure parts (the size Media Foundation is asked for, the pacing, the names of the two paths) exist on every OS; the
//! [`VideoSource`] is Windows only. A source starts COM (a multithreaded apartment) and Media Foundation on the
//! thread that opens it and ends both when it drops, so the thread that decodes is the thread that owns it.
//!
//! The hardware path makes a Direct3D 11 device (video and BGRA support, multithread protected) and shares it with the
//! reader through an `IMFDXGIDeviceManager`, asks for `ARGB32` and copies each frame texture through a staging texture. The
//! software path asks for `RGB32` and reads the contiguous buffer (a negative stride is a bottom-up picture). When the device
//! cannot be made, the reader refuses the hardware setup, or 10 samples give no usable frame before the first one, the
//! source opens again on the software path in the same call.
//!
//! The medium is untrusted input to code that runs as SYSTEM before sign-in: Media Foundation is the system's own decoder
//! stack, the same one the legacy component and the Windhawk mod use (T-05-309). A decoder that fails ends the session in
//! the fail-safe ([`crate::driver::FramePoll::Failed`]).
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper (the hardware device, the staging copy and the software retry);
//! modified: ported from C++/Windhawk to Rust, one reader per source, the frame placed by [`crate::canvas::place`] (D-19).

use sucrose_core::lock_screen::Fit;

use crate::canvas::Canvas;

/// Above this scale to the canvas Media Foundation is not asked for a smaller frame (legacy).
const NO_DOWNSCALE_FROM: f64 = 0.98;

/// A frame this late moves the clock instead of being caught up (legacy).
pub const LATE_SHIFT_MS: u64 = 250;

/// How many samples may give no usable frame before the first one, before the source goes to the software path (legacy).
pub const PRIME_SAMPLES: u32 = 10;

/// Which decoder path a source uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoPath {
    /// A Direct3D 11 device shared with the reader, frames copied through a staging texture.
    Hardware,
    /// The contiguous buffers of the reader, no device.
    Software,
}

impl VideoPath {
    /// The word the log and the status use.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hardware => "hardware",
            Self::Software => "software",
        }
    }
}

/// The size Media Foundation is asked for: the scale from the video to the canvas (the smaller one for fit, the canvas
/// width over the screen width for centre, the larger one otherwise) when it is below 0.98, even sides; the native size
/// otherwise (a video is never scaled up).
#[must_use]
pub fn downscaled_size(native: (u32, u32), canvas: Canvas, fit: Fit, screen_width: u32) -> (u32, u32) {
    let (native_width, native_height) = native;
    if native_width == 0 || native_height == 0 {
        return native;
    }
    let (canvas_width, canvas_height) = (f64::from(canvas.width), f64::from(canvas.height));
    let (scale_x, scale_y) = (
        canvas_width / f64::from(native_width),
        canvas_height / f64::from(native_height),
    );
    let scale = match fit {
        Fit::Fit => scale_x.min(scale_y),
        Fit::Center => canvas_width / f64::from(screen_width.max(1)),
        Fit::Cover | Fit::Fill => scale_x.max(scale_y),
    };
    if scale.is_nan() || scale >= NO_DOWNSCALE_FROM {
        return native;
    }
    let side = |length: u32| (((f64::from(length) * scale).round()) as u32 & !1).max(2);
    (side(native_width), side(native_height))
}

/// Appends `width` pixels of one row of Media Foundation's RGB32 or ARGB32 (blue, green, red, anything) to `out` as opaque
/// RGBA, the form [`crate::canvas::place`] takes.
pub fn bgrx_row_to_rgba(row: &[u8], width: usize, out: &mut Vec<u8>) {
    for pixel in row.as_chunks::<4>().0.iter().take(width) {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
}

/// The legacy clock of a decoder: a frame is due at the start of the clock plus its presentation time, and a frame more
/// than [`LATE_SHIFT_MS`] late moves the clock instead of being caught up. The clock starts with the first frame and again
/// after a [`Pacer::reset`] (the loop, a hold).
#[derive(Debug, Default)]
pub struct Pacer {
    origin_ms: Option<i64>,
}

impl Pacer {
    /// A clock that starts with its first frame.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts the clock again with the next frame.
    pub fn reset(&mut self) {
        self.origin_ms = None;
    }

    /// How long to wait before the frame with presentation time `pts_ms` is due at `now_ms`: 0 when it is due now or
    /// late. A frame more than [`LATE_SHIFT_MS`] late shifts the clock so that the frames after it are paced from now.
    pub fn wait_ms(&mut self, pts_ms: u64, now_ms: u64) -> u64 {
        let pts = i64::try_from(pts_ms).unwrap_or(i64::MAX / 2);
        let now = i64::try_from(now_ms).unwrap_or(i64::MAX / 2);
        let origin = *self.origin_ms.get_or_insert(now - pts);
        let due = origin + pts;
        if now >= due {
            let late = now - due;
            if late.unsigned_abs() > LATE_SHIFT_MS {
                self.origin_ms = Some(origin + late);
            }
            0
        } else {
            (due - now).unsigned_abs()
        }
    }
}

#[cfg(windows)]
mod mf {
    //! The Windows part of [`crate::video`]: the Media Foundation source reader, the Direct3D 11 device of the hardware path and
    //! the frame copies.

    use std::iter::once;
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::Path;
    use std::slice;

    use windows::Win32::Foundation::{HMODULE, RPC_E_CHANGED_MODE};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
    };
    use windows::Win32::Media::MediaFoundation::{
        IMF2DBuffer, IMFDXGIBuffer, IMFDXGIDeviceManager, IMFMediaBuffer, IMFSample, IMFSourceReader,
        MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_D3D_MANAGER,
        MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
        MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_VERSION,
        MFCreateAttributes, MFCreateDXGIDeviceManager, MFCreateMediaType, MFCreateSourceReaderFromURL,
        MFMediaType_Video, MFSTARTUP_FULL, MFShutdown, MFStartup, MFVideoFormat_ARGB32, MFVideoFormat_RGB32,
        MFVideoInterlace_Progressive,
    };
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::core::{GUID, IUnknown, Interface as _, PCWSTR};

    use sucrose_core::lock_screen::Fit;

    use super::{PRIME_SAMPLES, Pacer, VideoPath, bgrx_row_to_rgba, downscaled_size};
    use crate::canvas::{Canvas, place};
    use crate::driver::{FramePoll, FrameSource};

    /// 100 ns units in one millisecond (Media Foundation's time unit).
    const TICKS_PER_MS: i64 = 10_000;

    /// The pseudo stream index of the first video stream, as the unsigned value the reader takes.
    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    /// Why a video could not be opened or decoded. No variant names a path.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
    pub enum VideoError {
        /// COM, Media Foundation or the reader could not be set up for the file.
        #[error("the video cannot be opened (0x{code:08X})")]
        Open {
            /// The HRESULT.
            code: u32,
        },
        /// The file has no video stream.
        #[error("the file has no video stream")]
        NoVideo,
        /// The first samples gave no usable frame.
        #[error("the video gave no frame")]
        NoFrame,
        /// Decoding failed.
        #[error("the video cannot be decoded (0x{code:08X})")]
        Decode {
            /// The HRESULT.
            code: u32,
        },
    }

    impl VideoError {
        /// The HRESULT, 0 when there is none.
        #[must_use]
        pub fn code(self) -> u32 {
            match self {
                Self::Open { code } | Self::Decode { code } => code,
                Self::NoVideo | Self::NoFrame => 0,
            }
        }
    }

    fn open_error(error: &windows::core::Error) -> VideoError {
        VideoError::Open {
            code: error.code().0 as u32,
        }
    }

    fn decode_error(error: &windows::core::Error) -> VideoError {
        VideoError::Decode {
            code: error.code().0 as u32,
        }
    }

    /// COM and Media Foundation started on this thread, ended in the reverse order when it drops. Everything that holds a COM or
    /// Media Foundation object must drop before it.
    pub(crate) struct Runtime {
        /// Whether this guard joined an apartment (and so must leave it); a thread that already has a single-threaded one keeps it.
        apartment: bool,
    }

    impl Runtime {
        /// Starts COM (multithreaded) and Media Foundation on this thread.
        pub(crate) fn start() -> Result<Self, VideoError> {
            // SAFETY: called on this thread; a success is balanced by the CoUninitialize of the drop below.
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let apartment = if com.is_ok() {
                true
            } else if com == RPC_E_CHANGED_MODE {
                false
            } else {
                return Err(VideoError::Open { code: com.0 as u32 });
            };
            // SAFETY: balanced by the MFShutdown of the drop below, on this thread.
            if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
                if apartment {
                    // SAFETY: balances the CoInitializeEx above.
                    unsafe { CoUninitialize() };
                }
                return Err(open_error(&error));
            }
            Ok(Self { apartment })
        }
    }

    impl Drop for Runtime {
        fn drop(&mut self) {
            // SAFETY: balances the MFStartup of start on this thread. A failure leaves nothing to do.
            let _ = unsafe { MFShutdown() };
            if self.apartment {
                // SAFETY: balances the CoInitializeEx of start on this thread; no COM object of this runtime is alive any more.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// The format the reader hands out: the size of a frame and the stride of its rows (negative for a bottom-up picture).
    #[derive(Clone, Copy)]
    struct Format {
        width: u32,
        height: u32,
        stride: Option<i32>,
    }

    /// The Direct3D 11 device of the hardware path, shared with the reader, and the staging texture frames are copied through.
    struct Hardware {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        manager: IMFDXGIDeviceManager,
        staging: Option<(ID3D11Texture2D, u32, u32)>,
    }

    impl Hardware {
        fn new() -> Result<Self, VideoError> {
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            // SAFETY: both out pointers are valid for one interface; no adapter and no software module are passed.
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            }
            .map_err(|error| open_error(&error))?;
            let (Some(device), Some(context)) = (device, context) else {
                return Err(VideoError::Open { code: 0x8000_4003 });
            };
            // The reader's decoder threads and this thread use the device: protect it (legacy).
            let multithread = device.cast::<ID3D11Multithread>().map_err(|error| open_error(&error))?;
            // SAFETY: the interface is alive; the return value is the previous setting.
            let _ = unsafe { multithread.SetMultithreadProtected(true) };
            let mut token = 0_u32;
            let mut manager: Option<IMFDXGIDeviceManager> = None;
            // SAFETY: both out pointers are valid for the call.
            unsafe { MFCreateDXGIDeviceManager(&mut token, &mut manager) }.map_err(|error| open_error(&error))?;
            let manager = manager.ok_or(VideoError::Open { code: 0x8000_4003 })?;
            // SAFETY: the manager and the device are alive; the token is the one the manager gave.
            unsafe { manager.ResetDevice(&device, token) }.map_err(|error| open_error(&error))?;
            Ok(Self {
                device,
                context,
                manager,
                staging: None,
            })
        }

        /// The staging texture for a frame of `width` x `height`, made when there is none of that size.
        fn staging(
            &mut self,
            template: &D3D11_TEXTURE2D_DESC,
            width: u32,
            height: u32,
        ) -> Result<ID3D11Texture2D, VideoError> {
            if let Some((texture, have_width, have_height)) = &self.staging
                && *have_width == width
                && *have_height == height
            {
                return Ok(texture.clone());
            }
            let mut desc = *template;
            desc.Width = width;
            desc.Height = height;
            desc.MipLevels = 1;
            desc.ArraySize = 1;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            desc.MiscFlags = 0;
            let mut texture: Option<ID3D11Texture2D> = None;
            // SAFETY: the description is complete and the out pointer is valid for one interface.
            unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
                .map_err(|error| decode_error(&error))?;
            let texture = texture.ok_or(VideoError::Decode { code: 0x8000_4003 })?;
            self.staging = Some((texture.clone(), width, height));
            Ok(texture)
        }

        /// Copies the frame texture behind `dxgi` into `out` as opaque RGBA.
        fn copy(&mut self, dxgi: &IMFDXGIBuffer, format: Format, out: &mut Vec<u8>) -> Result<(), VideoError> {
            let mut raw: *mut std::ffi::c_void = std::ptr::null_mut();
            // SAFETY: the buffer is alive and the out pointer is valid; the call returns an owned reference on success.
            unsafe { dxgi.GetResource(&ID3D11Texture2D::IID, &mut raw) }.map_err(|error| decode_error(&error))?;
            if raw.is_null() {
                return Err(VideoError::Decode { code: 0x8000_4003 });
            }
            // SAFETY: GetResource returned an owned ID3D11Texture2D reference in `raw` (the IID asked for), which this takes over.
            let texture = unsafe { ID3D11Texture2D::from_raw(raw) };
            // SAFETY: the buffer is alive.
            let index = unsafe { dxgi.GetSubresourceIndex() }.map_err(|error| decode_error(&error))?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: the texture is alive and the description is a valid out value.
            unsafe { texture.GetDesc(&mut desc) };
            if desc.Width < format.width || desc.Height < format.height {
                return Err(VideoError::Decode { code: 0 });
            }
            let staging = self.staging(&desc, format.width, format.height)?;
            let region = D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: format.width,
                bottom: format.height,
                back: 1,
            };
            // SAFETY: both textures belong to this device; the box lies inside the source and the staging texture has its size.
            unsafe {
                self.context
                    .CopySubresourceRegion(&staging, 0, 0, 0, 0, &texture, index, Some(&region));
            }
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: the staging texture is a CPU-readable resource of this device and the out value is valid.
            unsafe { self.context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
                .map_err(|error| decode_error(&error))?;
            let row_bytes = format.width as usize * 4;
            let result = if mapped.pData.is_null() || (mapped.RowPitch as usize) < row_bytes {
                Err(VideoError::Decode { code: 0 })
            } else {
                out.clear();
                for row in 0..format.height as usize {
                    // SAFETY: Map promises height rows of RowPitch bytes at pData, each holding at least row_bytes bytes.
                    let line = unsafe {
                        slice::from_raw_parts(mapped.pData.cast::<u8>().add(row * mapped.RowPitch as usize), row_bytes)
                    };
                    bgrx_row_to_rgba(line, format.width as usize, out);
                }
                Ok(())
            };
            // SAFETY: balances the Map above; no pointer into the mapping is used after it.
            unsafe { self.context.Unmap(&staging, 0) };
            result
        }
    }

    /// What one read of the source reader gave.
    enum Read {
        /// A frame with its presentation time in 100 ns units.
        Sample(IMFSample, i64),
        /// No frame this time (a stream tick, a gap).
        Nothing,
        /// The stream ended and the reader went back to its start.
        Looped,
    }

    /// The source reader and what it was set up with. The reader drops before the device it shares.
    struct Reader {
        reader: IMFSourceReader,
        format: Format,
        hardware: Option<Hardware>,
    }

    impl Reader {
        /// Opens the reader on `path` for the path asked for; the hardware path needs a device and a reader that accepts it.
        fn open(
            path: &Path,
            canvas: Canvas,
            fit: Fit,
            screen_width: u32,
            choice: VideoPath,
        ) -> Result<Self, VideoError> {
            let hardware = match choice {
                VideoPath::Hardware => Some(Hardware::new()?),
                VideoPath::Software => None,
            };
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();
            let mut attributes = None;
            // SAFETY: attributes is a valid out pointer for one interface.
            unsafe { MFCreateAttributes(&mut attributes, 4) }.map_err(|error| open_error(&error))?;
            let attributes = attributes.ok_or(VideoError::Open { code: 0x8000_4003 })?;
            // SAFETY: the attribute store is alive.
            unsafe { attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1) }
                .map_err(|error| open_error(&error))?;
            if let Some(hardware) = &hardware {
                let manager: IUnknown = hardware.manager.cast().map_err(|error| open_error(&error))?;
                // SAFETY: the attribute store and the manager are alive.
                unsafe {
                    attributes
                        .SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, &manager)
                        .and_then(|()| attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1))
                }
                .map_err(|error| open_error(&error))?;
            }
            // SAFETY: wide is a null-terminated UTF-16 string that lives through the call.
            let reader = unsafe { MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), &attributes) }
                .map_err(|error| open_error(&error))?;
            // SAFETY: the reader is alive; only the first video stream is read.
            unsafe { reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false) }
                .map_err(|error| open_error(&error))?;
            // SAFETY: as above.
            unsafe { reader.SetStreamSelection(VIDEO, true) }.map_err(|_| VideoError::NoVideo)?;
            // SAFETY: as above.
            let native = unsafe { reader.GetNativeMediaType(VIDEO, 0) }.map_err(|_| VideoError::NoVideo)?;
            // SAFETY: the media type is alive.
            let packed = unsafe { native.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|error| open_error(&error))?;
            let native_size = ((packed >> 32) as u32, packed as u32);
            if native_size.0 == 0 || native_size.1 == 0 {
                return Err(VideoError::NoVideo);
            }
            let subtype = if hardware.is_some() {
                MFVideoFormat_ARGB32
            } else {
                MFVideoFormat_RGB32
            };
            // The smaller frame size first; when the reader refuses it, the native size (legacy).
            let wanted = downscaled_size(native_size, canvas, fit, screen_width);
            if let Err(first) = set_output(&reader, &subtype, wanted) {
                if wanted == native_size {
                    return Err(first);
                }
                set_output(&reader, &subtype, native_size)?;
            }
            let format = current_format(&reader)?;
            Ok(Self {
                reader,
                format,
                hardware,
            })
        }

        /// Reads the next sample.
        fn read(&mut self) -> Result<Read, VideoError> {
            let mut flags = 0_u32;
            let mut stamp = 0_i64;
            let mut sample: Option<IMFSample> = None;
            // SAFETY: the reader is alive and the three out pointers are valid for the call.
            unsafe {
                self.reader
                    .ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut stamp), Some(&mut sample))
            }
            .map_err(|error| decode_error(&error))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                return Err(VideoError::Decode { code: 0 });
            }
            if flags & (MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
                self.format = current_format(&self.reader)?;
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                let start = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from(0_i64);
                // SAFETY: the reader is alive; a null time format means 100 ns units.
                unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &start) }
                    .map_err(|error| decode_error(&error))?;
                return Ok(Read::Looped);
            }
            Ok(sample.map_or(Read::Nothing, |sample| Read::Sample(sample, stamp)))
        }

        /// Copies a sample into `out` as opaque RGBA (top row first, `format.width * format.height * 4` bytes).
        fn copy(&mut self, sample: &IMFSample, out: &mut Vec<u8>) -> Result<(), VideoError> {
            // SAFETY: the sample is alive.
            let buffer = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|error| decode_error(&error))?;
            if let Some(hardware) = &mut self.hardware
                && let Ok(dxgi) = buffer.cast::<IMFDXGIBuffer>()
            {
                return hardware.copy(&dxgi, self.format, out);
            }
            copy_buffer(&buffer, self.format, out)
        }
    }

    /// Asks the reader for `subtype` frames of `size`.
    fn set_output(reader: &IMFSourceReader, subtype: &GUID, size: (u32, u32)) -> Result<(), VideoError> {
        // SAFETY: creates a media type; the calls below set plain attributes on it.
        let wanted = unsafe { MFCreateMediaType() }.map_err(|error| open_error(&error))?;
        // SAFETY: the media type is alive.
        let described = unsafe {
            wanted
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|()| wanted.SetGUID(&MF_MT_SUBTYPE, subtype))
                .and_then(|()| wanted.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(size.0) << 32) | u64::from(size.1)))
                .and_then(|()| wanted.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32))
        };
        described.map_err(|error| open_error(&error))?;
        // SAFETY: the reader and the media type are alive; a size the video processor cannot make is refused here.
        unsafe { reader.SetCurrentMediaType(VIDEO, None, &wanted) }.map_err(|error| open_error(&error))
    }

    /// The size and stride of the frames the reader gives now.
    fn current_format(reader: &IMFSourceReader) -> Result<Format, VideoError> {
        // SAFETY: the reader is alive.
        let current = unsafe { reader.GetCurrentMediaType(VIDEO) }.map_err(|error| open_error(&error))?;
        // SAFETY: the media type is alive.
        let packed = unsafe { current.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|error| open_error(&error))?;
        let (width, height) = ((packed >> 32) as u32, packed as u32);
        if width == 0 || height == 0 {
            return Err(VideoError::NoVideo);
        }
        // SAFETY: as above; a missing stride is read as None.
        let stride = unsafe { current.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
            .ok()
            .map(|stride| stride as i32);
        Ok(Format { width, height, stride })
    }

    /// Copies a system-memory buffer into `out` as opaque RGBA, honouring the stride of its rows.
    fn copy_buffer(buffer: &IMFMediaBuffer, format: Format, out: &mut Vec<u8>) -> Result<(), VideoError> {
        let (width, height) = (format.width as usize, format.height as usize);
        let row_bytes = width * 4;
        out.clear();
        if let Ok(flat) = buffer.cast::<IMF2DBuffer>() {
            let mut first: *mut u8 = std::ptr::null_mut();
            let mut pitch = 0_i32;
            // SAFETY: the buffer is alive; both out pointers are valid.
            unsafe { flat.Lock2D(&mut first, &mut pitch) }.map_err(|error| decode_error(&error))?;
            let result = if first.is_null() || (pitch.unsigned_abs() as usize) < row_bytes {
                Err(VideoError::Decode { code: 0 })
            } else {
                for row in 0..height {
                    // SAFETY: Lock2D promises height rows of at least row_bytes bytes at first + row * pitch; the pitch is
                    // negative for a bottom-up picture, with first pointing at its top row.
                    let line = unsafe { slice::from_raw_parts(first.offset(row as isize * pitch as isize), row_bytes) };
                    bgrx_row_to_rgba(line, width, out);
                }
                Ok(())
            };
            // SAFETY: balances the Lock2D above; no pointer into the buffer is used after it.
            let _ = unsafe { flat.Unlock2D() };
            return result;
        }
        let stride = format.stride.unwrap_or(row_bytes as i32);
        let pitch = stride.unsigned_abs() as usize;
        if pitch < row_bytes {
            return Err(VideoError::Decode { code: 0 });
        }
        let mut data: *mut u8 = std::ptr::null_mut();
        let mut length = 0_u32;
        // SAFETY: the buffer is alive; both out pointers are valid.
        unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }.map_err(|error| decode_error(&error))?;
        let result = if data.is_null() || (length as usize) < pitch * height {
            Err(VideoError::Decode { code: 0 })
        } else {
            // SAFETY: Lock returned length valid bytes at data, and length covers height rows of pitch bytes.
            let all = unsafe { slice::from_raw_parts(data, length as usize) };
            for row in 0..height {
                // A negative stride is a bottom-up picture: its first row in memory is its last on screen.
                let from = if stride < 0 { height - 1 - row } else { row };
                bgrx_row_to_rgba(&all[from * pitch..from * pitch + row_bytes], width, out);
            }
            Ok(())
        };
        // SAFETY: balances the Lock above; the slice is not used after it.
        let _ = unsafe { buffer.Unlock() };
        result
    }

    /// Opens a reader on `choice` and reads up to [`PRIME_SAMPLES`] samples for the first usable frame.
    fn prime(
        path: &Path,
        canvas: Canvas,
        fit: Fit,
        screen_width: u32,
        choice: VideoPath,
    ) -> Result<(Reader, IMFSample, i64), VideoError> {
        let mut reader = Reader::open(path, canvas, fit, screen_width, choice)?;
        let mut scratch = Vec::new();
        for _ in 0..PRIME_SAMPLES {
            if let Read::Sample(sample, stamp) = reader.read()? {
                // The first sample must really copy out, or this path is no good.
                reader.copy(&sample, &mut scratch)?;
                return Ok((reader, sample, stamp));
            }
        }
        Err(VideoError::NoFrame)
    }

    /// A video drawn on the canvas at the pace of its presentation times, looping forever. The source belongs to the thread that
    /// opened it (COM and Media Foundation were started there).
    pub struct VideoSource {
        /// The frame that is waiting for its time, with its presentation time in milliseconds.
        pending: Option<(IMFSample, u64)>,
        reader: Reader,
        canvas: Canvas,
        fit: Fit,
        screen_width: u32,
        path: VideoPath,
        hardware_failure: Option<VideoError>,
        pacer: Pacer,
        rgba: Vec<u8>,
        due_ms: Option<u64>,
        looped: bool,
        _runtime: Runtime,
    }

    impl VideoSource {
        /// Opens the video at `path` for `canvas` and reads up to its first frame. `prefer` [`VideoPath::Hardware`] tries the
        /// device first and falls back to the software path in this call; [`VideoSource::path`] says which one is used.
        ///
        /// # Errors
        /// [`VideoError`] when COM or Media Foundation cannot start, the file is no video or gives no frame on any path.
        pub fn open(
            path: &Path,
            canvas: Canvas,
            fit: Fit,
            screen_width: u32,
            prefer: VideoPath,
        ) -> Result<Self, VideoError> {
            let runtime = Runtime::start()?;
            let mut hardware_failure = None;
            let mut used = VideoPath::Software;
            let mut primed = None;
            if prefer == VideoPath::Hardware {
                match prime(path, canvas, fit, screen_width, VideoPath::Hardware) {
                    Ok(found) => {
                        used = VideoPath::Hardware;
                        primed = Some(found);
                    }
                    Err(error) => hardware_failure = Some(error),
                }
            }
            let (reader, sample, stamp) = match primed {
                Some(found) => found,
                None => prime(path, canvas, fit, screen_width, VideoPath::Software)?,
            };
            Ok(Self {
                pending: Some((sample, u64::try_from(stamp / TICKS_PER_MS).unwrap_or(0))),
                reader,
                canvas,
                fit,
                screen_width,
                path: used,
                hardware_failure,
                pacer: Pacer::new(),
                rgba: Vec::new(),
                due_ms: None,
                looped: false,
                _runtime: runtime,
            })
        }

        /// The decoder path in use.
        #[must_use]
        pub fn path(&self) -> VideoPath {
            self.path
        }

        /// Why the hardware path was not used, when it was asked for and the source fell back.
        #[must_use]
        pub fn hardware_failure(&self) -> Option<VideoError> {
            self.hardware_failure
        }

        /// When the frame that waits is due, in the milliseconds of the clock the source is polled with.
        #[must_use]
        pub fn due_ms(&self) -> Option<u64> {
            self.due_ms
        }

        /// True once after the stream ended and started again (the sound goes back to its start).
        pub fn take_looped(&mut self) -> bool {
            std::mem::take(&mut self.looped)
        }
    }

    impl FrameSource for VideoSource {
        fn poll(&mut self, now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll {
            if self.pending.is_none() {
                match self.reader.read() {
                    Ok(Read::Sample(sample, stamp)) => {
                        self.pending = Some((sample, u64::try_from(stamp / TICKS_PER_MS).unwrap_or(0)));
                    }
                    Ok(Read::Looped) => {
                        self.pacer.reset();
                        self.looped = true;
                        return FramePoll::Pending;
                    }
                    Ok(Read::Nothing) => return FramePoll::Pending,
                    Err(_) => return FramePoll::Failed,
                }
            }
            let Some((_, pts_ms)) = &self.pending else {
                return FramePoll::Pending;
            };
            let wait = self.pacer.wait_ms(*pts_ms, now_ms);
            if wait > 0 {
                self.due_ms = Some(now_ms + wait);
                return FramePoll::Pending;
            }
            let Some((sample, _)) = self.pending.take() else {
                return FramePoll::Pending;
            };
            self.due_ms = None;
            if self.reader.copy(&sample, &mut self.rgba).is_err() {
                return FramePoll::Failed;
            }
            let format = self.reader.format;
            buffer.clear();
            buffer.resize(self.canvas.bytes(), 0);
            place(
                &self.rgba,
                (format.width, format.height),
                self.canvas,
                self.fit,
                self.screen_width,
                buffer,
            );
            FramePoll::Ready
        }
    }
}
#[cfg(windows)]
pub(crate) use mf::Runtime;
#[cfg(windows)]
pub use mf::{VideoError, VideoSource};

#[cfg(test)]
mod tests {
    use super::*;

    const CANVAS: Canvas = Canvas {
        width: 960,
        height: 540,
    };

    #[test]
    fn the_frame_size_scales_down_like_legacy_and_never_up() {
        // Larger videos of the canvas shape come down to the canvas.
        assert_eq!(downscaled_size((1920, 1080), CANVAS, Fit::Cover, 1920), (960, 540));
        assert_eq!(downscaled_size((3840, 2160), CANVAS, Fit::Fill, 1920), (960, 540));
        // At or above 0.98 of the canvas nothing is asked for, and a smaller video is never scaled up.
        assert_eq!(downscaled_size((960, 540), CANVAS, Fit::Cover, 1920), (960, 540));
        assert_eq!(downscaled_size((970, 540), CANVAS, Fit::Cover, 1920), (970, 540));
        assert_eq!(downscaled_size((320, 180), CANVAS, Fit::Cover, 1920), (320, 180));
        assert_eq!(downscaled_size((320, 180), CANVAS, Fit::Fit, 1920), (320, 180));
        // A portrait video: cover uses the larger scale, fit the smaller one; the sides are even.
        assert_eq!(downscaled_size((1080, 1920), CANVAS, Fit::Cover, 1920), (960, 1706));
        assert_eq!(downscaled_size((1080, 1920), CANVAS, Fit::Fit, 1920), (304, 540));
        // Centre draws 1:1 with the physical screen: the canvas is half the width of a 1920 px screen.
        assert_eq!(downscaled_size((3840, 2160), CANVAS, Fit::Center, 1920), (1920, 1080));
        assert_eq!(downscaled_size((1920, 1080), CANVAS, Fit::Center, 1920), (960, 540));
        // An empty side is left alone.
        assert_eq!(downscaled_size((0, 100), CANVAS, Fit::Cover, 1920), (0, 100));
    }

    #[test]
    fn frames_are_due_at_their_time_and_a_late_clock_shifts() {
        let mut pacer = Pacer::new();
        // The first frame starts the clock and is due at once.
        assert_eq!(pacer.wait_ms(0, 1000), 0);
        assert_eq!(
            pacer.wait_ms(33, 1000),
            33,
            "the next frame is due 33 ms after the first"
        );
        assert_eq!(pacer.wait_ms(33, 1033), 0, "due on time");
        assert_eq!(pacer.wait_ms(66, 1100), 0, "34 ms late is shown, the clock stays");
        assert_eq!(pacer.wait_ms(100, 1100), 0, "due now");
        assert_eq!(pacer.wait_ms(133, 1100), 33, "the clock did not move");
        // 400 ms late: shown now, and the clock moves instead of a burst of catch-up frames.
        assert_eq!(pacer.wait_ms(200, 1600), 0);
        assert_eq!(pacer.wait_ms(233, 1600), 33);
        // The loop starts the clock again.
        pacer.reset();
        assert_eq!(pacer.wait_ms(10, 5000), 0);
        assert_eq!(pacer.wait_ms(43, 5000), 33);
    }

    #[test]
    fn rgb32_rows_become_opaque_rgba() {
        let mut out = Vec::new();
        bgrx_row_to_rgba(&[1, 2, 3, 0, 10, 20, 30, 7], 2, &mut out);
        assert_eq!(out, [3, 2, 1, 255, 30, 20, 10, 255]);
    }

    #[test]
    fn the_paths_have_the_words_the_log_uses() {
        assert_eq!(VideoPath::Hardware.name(), "hardware");
        assert_eq!(VideoPath::Software.name(), "software");
    }
}

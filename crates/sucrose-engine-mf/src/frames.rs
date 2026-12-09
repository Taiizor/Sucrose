//! A few seconds of a video as small RGBA frames, read with the Media Foundation source reader (D-26, 05-RESEARCH open question
//! 11): the preview of a Video theme is made from these. The built-in player's media engine (frame-server mode, [`crate::player`])
//! has no call that seeks and hands out one frame, so the grab uses a source reader of its own: it asks the reader for RGB32
//! frames of the size wanted (the advanced video processor of Windows 8 and later converts the colours and scales), seeks to a
//! fraction of the duration and keeps one frame per tick of the wanted rate for the wanted number of seconds.
//!
//! Windows only (D-002): [`grab_frames`] answers [`FrameError::Unsupported`] on other systems, and the pure types and the pixel
//! conversion exist everywhere. A call starts Media Foundation and its own COM apartment on the calling thread and ends both
//! before it returns, so any thread can call it and none of its state outlives the call.

use std::{path::Path, sync::atomic::AtomicBool, time::Duration};

/// How a grab is made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameGrab {
    /// Where to start, as a fraction of the duration (0 when the duration is unknown).
    pub start_fraction: f64,
    /// How many seconds of the video to cover.
    pub seconds: f64,
    /// How many frames per second to keep (the source's own rate when it is lower).
    pub fps: u32,
    /// The widest a frame may be, in pixels (a video that is narrower is not scaled up).
    pub width: u32,
    /// How long the grab may take before it stops with the frames it has.
    pub limit: Duration,
}

impl FrameGrab {
    /// The grab of a theme preview (05-RESEARCH T9, A20): from 20 % of the video, 3 s at 10 frames per second, 320 px wide, 20 s.
    pub const PREVIEW: Self = Self {
        start_fraction: 0.2,
        seconds: 3.0,
        fps: 10,
        width: 320,
        limit: Duration::from_secs(20),
    };

    /// The most frames a grab keeps.
    #[must_use]
    pub fn max_frames(&self) -> usize {
        (self.seconds * f64::from(self.fps)).ceil().max(1.0) as usize
    }
}

/// One frame of a grab: straight RGBA, opaque, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Where in the video the frame is, in milliseconds.
    pub at_ms: u64,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// Why no frames were grabbed. No variant names a path.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FrameError {
    /// This system has no Media Foundation.
    #[error("reading video frames is not supported on this system")]
    Unsupported,
    /// The file cannot be opened as media, or Media Foundation cannot give frames of the size and colours wanted.
    #[error("the file cannot be read as a video (0x{code:08X})")]
    Open {
        /// The HRESULT.
        code: u32,
    },
    /// The file has no video stream, or it ended before one frame.
    #[error("the file has no video frame")]
    NoVideo,
    /// Decoding failed part way.
    #[error("the video cannot be decoded (0x{code:08X})")]
    Decode {
        /// The HRESULT.
        code: u32,
    },
    /// The cancel flag was set.
    #[error("the grab was cancelled")]
    Cancelled,
    /// The time limit passed before the first frame.
    #[error("the grab took too long")]
    TimedOut,
}

/// The size of the frames for a video of `native` pixels: at most `max_width` wide, the same shape, even sides, never larger
/// than the video. `None` for a video with an empty side.
#[must_use]
pub fn frame_size(native: (u32, u32), max_width: u32) -> Option<(u32, u32)> {
    let (native_width, native_height) = native;
    if native_width == 0 || native_height == 0 || max_width == 0 {
        return None;
    }
    let width = native_width.min(max_width);
    let height = (u64::from(native_height) * u64::from(width) + u64::from(native_width) / 2) / u64::from(native_width);
    let even = |side: u64| u32::try_from(side & !1).unwrap_or(2).max(2);
    Some((even(u64::from(width)), even(height)))
}

/// Appends `width` pixels of one row of Media Foundation's RGB32 (blue, green, red, an unused byte) to `out` as opaque RGBA.
pub fn bgrx_row_to_rgba(row: &[u8], width: usize, out: &mut Vec<u8>) {
    for pixel in row.as_chunks::<4>().0.iter().take(width) {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
}

/// Grabs the frames `grab` describes from the video at `path`; `cancel` is read before every sample. Fewer frames than the
/// most are normal (a short video, or the time limit once there is a frame).
///
/// # Errors
/// [`FrameError`] for a file that is no video, a decode failure, a cancel, a timeout before any frame, and
/// [`FrameError::Unsupported`] away from Windows.
pub fn grab_frames(path: &Path, grab: &FrameGrab, cancel: &AtomicBool) -> Result<Vec<Frame>, FrameError> {
    #[cfg(windows)]
    {
        windows_reader::grab(path, grab, cancel)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, grab, cancel);
        Err(FrameError::Unsupported)
    }
}

#[cfg(windows)]
mod windows_reader {
    use std::{
        iter::once,
        os::windows::ffi::OsStrExt as _,
        path::Path,
        slice,
        sync::atomic::{AtomicBool, Ordering},
        time::Instant,
    };

    use windows::{
        Win32::{
            Foundation::RPC_E_CHANGED_MODE,
            Media::MediaFoundation::{
                IMF2DBuffer, IMFSample, IMFSourceReader, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
                MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION, MF_SOURCE_READER_ALL_STREAMS,
                MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
                MF_SOURCE_READERF_ERROR, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
                MFCreateSourceReaderFromURL, MFMediaType_Video, MFSTARTUP_FULL, MFShutdown, MFStartup,
                MFVideoFormat_RGB32, MFVideoInterlace_Progressive,
            },
            System::Com::{
                COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
                StructuredStorage::{PROPVARIANT, PropVariantToUInt64},
            },
        },
        core::{GUID, Interface as _, PCWSTR},
    };

    use super::{Frame, FrameError, FrameGrab, bgrx_row_to_rgba, frame_size};

    /// 100 ns units in one second (Media Foundation's time unit).
    const TICKS_PER_SECOND: i64 = 10_000_000;

    /// The pseudo stream index of the first video stream, as the unsigned value the reader takes.
    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    /// COM and Media Foundation started for one grab on this thread, ended in the reverse order when it drops. Everything that
    /// holds a Media Foundation object must drop before it.
    struct Runtime {
        /// Whether this guard joined an apartment (and so must leave it); a thread that already has a single-threaded one keeps it.
        apartment: bool,
    }

    impl Runtime {
        fn start() -> Result<Self, FrameError> {
            // SAFETY: called on this thread; a success is balanced by the CoUninitialize of the drop below.
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let apartment = if com.is_ok() {
                true
            } else if com == RPC_E_CHANGED_MODE {
                false
            } else {
                return Err(FrameError::Open { code: com.0 as u32 });
            };
            // SAFETY: balanced by the MFShutdown of the drop below, on this thread.
            if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
                if apartment {
                    // SAFETY: balances the CoInitializeEx above.
                    unsafe { CoUninitialize() };
                }
                return Err(FrameError::Open {
                    code: error.code().0 as u32,
                });
            }
            Ok(Self { apartment })
        }
    }

    impl Drop for Runtime {
        fn drop(&mut self) {
            // SAFETY: balances the MFStartup of start on this thread.
            if let Err(error) = unsafe { MFShutdown() } {
                tracing::warn!(%error, "Media Foundation did not shut down cleanly after a frame grab");
            }
            if self.apartment {
                // SAFETY: balances the CoInitializeEx of start on this thread; no COM object of the grab is alive any more.
                unsafe { CoUninitialize() };
            }
        }
    }

    fn open_error(error: &windows::core::Error) -> FrameError {
        FrameError::Open {
            code: error.code().0 as u32,
        }
    }

    fn decode_error(error: &windows::core::Error) -> FrameError {
        FrameError::Decode {
            code: error.code().0 as u32,
        }
    }

    /// The format the reader hands out: the size of a frame and the stride of its rows (negative for a bottom-up picture).
    #[derive(Clone, Copy)]
    struct Format {
        width: u32,
        height: u32,
        stride: Option<i32>,
    }

    pub(super) fn grab(path: &Path, grab: &FrameGrab, cancel: &AtomicBool) -> Result<Vec<Frame>, FrameError> {
        let started = Instant::now();
        if cancel.load(Ordering::Relaxed) {
            return Err(FrameError::Cancelled);
        }
        let _runtime = Runtime::start()?;
        read(path, grab, cancel, started)
    }

    /// Opens the reader and asks for RGB32 frames of the wanted size.
    fn open(path: &Path, max_width: u32) -> Result<(IMFSourceReader, Format), FrameError> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();
        let mut attributes = None;
        // SAFETY: attributes is a valid out pointer for one interface.
        unsafe { MFCreateAttributes(&mut attributes, 1) }.map_err(|error| open_error(&error))?;
        let attributes = attributes.ok_or(FrameError::Open { code: 0x8000_4003 })?;
        // SAFETY: the attribute store is alive.
        unsafe { attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1) }
            .map_err(|error| open_error(&error))?;
        // SAFETY: wide is a null-terminated UTF-16 string that lives through the call.
        let reader = unsafe { MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), &attributes) }
            .map_err(|error| open_error(&error))?;
        // SAFETY: the reader is alive; only the first video stream is read.
        unsafe { reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false) }
            .map_err(|error| open_error(&error))?;
        // SAFETY: as above.
        unsafe { reader.SetStreamSelection(VIDEO, true) }.map_err(|_| FrameError::NoVideo)?;
        // SAFETY: as above.
        let native = unsafe { reader.GetNativeMediaType(VIDEO, 0) }.map_err(|_| FrameError::NoVideo)?;
        // SAFETY: the media type is alive.
        let packed = unsafe { native.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|error| open_error(&error))?;
        let (width, height) =
            frame_size(((packed >> 32) as u32, packed as u32), max_width).ok_or(FrameError::NoVideo)?;
        // SAFETY: creates a media type; the calls below set plain attributes on it.
        let wanted = unsafe { MFCreateMediaType() }.map_err(|error| open_error(&error))?;
        // SAFETY: the media type is alive.
        let described = unsafe {
            wanted
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|()| wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32))
                .and_then(|()| wanted.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(width) << 32) | u64::from(height)))
                .and_then(|()| wanted.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32))
        };
        described.map_err(|error| open_error(&error))?;
        // SAFETY: the reader and the media type are alive; a size the video processor cannot make is refused here.
        unsafe { reader.SetCurrentMediaType(VIDEO, None, &wanted) }.map_err(|error| open_error(&error))?;
        let format = current_format(&reader)?;
        Ok((reader, format))
    }

    /// The size and stride of the frames the reader gives now.
    fn current_format(reader: &IMFSourceReader) -> Result<Format, FrameError> {
        // SAFETY: the reader is alive.
        let current = unsafe { reader.GetCurrentMediaType(VIDEO) }.map_err(|error| open_error(&error))?;
        // SAFETY: the media type is alive.
        let packed = unsafe { current.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|error| open_error(&error))?;
        let (width, height) = ((packed >> 32) as u32, packed as u32);
        if width == 0 || height == 0 {
            return Err(FrameError::NoVideo);
        }
        // SAFETY: as above; a missing stride is read as None.
        let stride = unsafe { current.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
            .ok()
            .map(|stride| stride as i32);
        Ok(Format { width, height, stride })
    }

    /// Where the grab starts, in 100 ns units: the fraction of the duration, or 0 when the duration is unknown.
    fn start_position(reader: &IMFSourceReader, fraction: f64) -> i64 {
        // SAFETY: the reader is alive; the pseudo index and the attribute are the documented pair.
        let duration =
            unsafe { reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION) }
                .ok()
                // SAFETY: the variant was just returned and is only read.
                .and_then(|value| unsafe { PropVariantToUInt64(&value) }.ok());
        match duration {
            Some(duration) if fraction > 0.0 => (duration as f64 * fraction.min(0.95)) as i64,
            _ => 0,
        }
    }

    fn read(path: &Path, grab: &FrameGrab, cancel: &AtomicBool, started: Instant) -> Result<Vec<Frame>, FrameError> {
        let (reader, mut format) = open(path, grab.width)?;
        let mut start = start_position(&reader, grab.start_fraction);
        if start > 0 {
            let at = PROPVARIANT::from(start);
            // SAFETY: the reader is alive; a null time format means 100 ns units.
            if unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &at) }.is_err() {
                // A source that cannot seek is read from its beginning.
                start = 0;
            }
        }
        let step = TICKS_PER_SECOND / i64::from(grab.fps.max(1));
        let window = (grab.seconds * TICKS_PER_SECOND as f64) as i64;
        let most = grab.max_frames();
        let mut frames: Vec<Frame> = Vec::new();
        let mut base: Option<i64> = None;
        let mut next = 0_i64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(FrameError::Cancelled);
            }
            if started.elapsed() > grab.limit {
                return if frames.is_empty() {
                    Err(FrameError::TimedOut)
                } else {
                    Ok(frames)
                };
            }
            let mut flags = 0_u32;
            let mut stamp = 0_i64;
            let mut sample: Option<IMFSample> = None;
            // SAFETY: the reader is alive and the three out pointers are valid for the call.
            unsafe { reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut stamp), Some(&mut sample)) }
                .map_err(|error| decode_error(&error))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                return Err(FrameError::Decode { code: 0 });
            }
            if flags & (MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0 {
                format = current_format(&reader)?;
            }
            if let Some(sample) = sample
                && stamp >= start
            {
                let first = *base.get_or_insert_with(|| {
                    next = stamp;
                    stamp
                });
                if stamp - first >= window {
                    break;
                }
                if stamp >= next {
                    frames.push(copy_frame(&sample, format, stamp)?);
                    next += step;
                    while next <= stamp {
                        next += step;
                    }
                    if frames.len() >= most {
                        break;
                    }
                }
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                break;
            }
        }
        if frames.is_empty() {
            Err(FrameError::NoVideo)
        } else {
            Ok(frames)
        }
    }

    /// Copies one sample into a [`Frame`], honouring the stride of its rows.
    fn copy_frame(sample: &IMFSample, format: Format, stamp: i64) -> Result<Frame, FrameError> {
        let (width, height) = (format.width as usize, format.height as usize);
        let row_bytes = width * 4;
        // SAFETY: the sample is alive.
        let buffer = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|error| decode_error(&error))?;
        let mut rgba = Vec::with_capacity(row_bytes * height);
        if let Ok(flat) = buffer.cast::<IMF2DBuffer>() {
            let mut first: *mut u8 = std::ptr::null_mut();
            let mut pitch = 0_i32;
            // SAFETY: the buffer is alive; both out pointers are valid.
            unsafe { flat.Lock2D(&mut first, &mut pitch) }.map_err(|error| decode_error(&error))?;
            let result = if first.is_null() || (pitch.unsigned_abs() as usize) < row_bytes {
                Err(FrameError::Decode { code: 0 })
            } else {
                for row in 0..height {
                    // SAFETY: Lock2D promises height rows of at least row_bytes bytes at first + row * pitch; the pitch
                    // is negative for a bottom-up picture, with first pointing at its top row.
                    let line = unsafe { slice::from_raw_parts(first.offset(row as isize * pitch as isize), row_bytes) };
                    bgrx_row_to_rgba(line, width, &mut rgba);
                }
                Ok(())
            };
            // SAFETY: balances the Lock2D above; no pointer into the buffer is used after it.
            let _ = unsafe { flat.Unlock2D() };
            result?;
        } else {
            let stride = format.stride.unwrap_or(row_bytes as i32);
            let pitch = stride.unsigned_abs() as usize;
            if pitch < row_bytes {
                return Err(FrameError::Decode { code: 0 });
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut length = 0_u32;
            // SAFETY: the buffer is alive; both out pointers are valid.
            unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }.map_err(|error| decode_error(&error))?;
            let result = if data.is_null() || (length as usize) < pitch * height {
                Err(FrameError::Decode { code: 0 })
            } else {
                // SAFETY: Lock returned length valid bytes at data, and length covers height rows of pitch bytes.
                let all = unsafe { slice::from_raw_parts(data, length as usize) };
                for row in 0..height {
                    // A negative stride is a bottom-up picture: its first row in memory is its last on screen.
                    let from = if stride < 0 { height - 1 - row } else { row };
                    bgrx_row_to_rgba(&all[from * pitch..from * pitch + row_bytes], width, &mut rgba);
                }
                Ok(())
            };
            // SAFETY: balances the Lock above; the slice is not used after it.
            let _ = unsafe { buffer.Unlock() };
            result?;
        }
        Ok(Frame {
            width: format.width,
            height: format.height,
            at_ms: u64::try_from(stamp / 10_000).unwrap_or(0),
            rgba,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_size_scales_down_and_never_up() {
        assert_eq!(frame_size((1920, 1080), 320), Some((320, 180)));
        assert_eq!(frame_size((480, 270), 320), Some((320, 180)));
        assert_eq!(
            frame_size((160, 90), 320),
            Some((160, 90)),
            "a narrow video is not scaled up"
        );
        assert_eq!(frame_size((321, 241), 320), Some((320, 240)), "sides are even");
        assert_eq!(frame_size((0, 10), 320), None);
        assert_eq!(frame_size((10, 10), 0), None);
    }

    #[test]
    fn a_grab_keeps_at_most_seconds_times_fps_frames() {
        assert_eq!(FrameGrab::PREVIEW.max_frames(), 30);
    }

    #[test]
    fn rgb32_rows_become_opaque_rgba() {
        let mut out = Vec::new();
        bgrx_row_to_rgba(&[1, 2, 3, 0, 10, 20, 30, 7], 2, &mut out);
        assert_eq!(out, [3, 2, 1, 255, 30, 20, 10, 255]);
    }

    #[cfg(not(windows))]
    #[test]
    fn grabbing_is_unsupported_away_from_windows() {
        let cancel = AtomicBool::new(false);
        assert_eq!(
            grab_frames(Path::new("none.mp4"), &FrameGrab::PREVIEW, &cancel),
            Err(FrameError::Unsupported)
        );
    }
}

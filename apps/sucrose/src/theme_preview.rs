//! Previews and covers made by the service for the themes it creates (D-26): no external tool is started, the pictures come from
//! the crates the workspace has. The theme worker calls these from its own thread, never from the service loop.
//!
//! A GIF theme's preview is a smaller copy of the GIF ([`gif_preview`]): frames decoded one at a time by the GIF engine's decoder,
//! scaled to at most [`PREVIEW_MAX_WIDTH`] pixels wide (never up) with their delays, and encoded looping forever. A GIF that is
//! small enough is copied as it is. Anything that cannot be made within the limits ends as the embedded default preview, so a
//! create never fails for its preview. The cover from the shell's thumbnail is JPEG-encoded by [`cover_jpeg`].

use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use image::{
    Delay, ExtendedColorType, Frame, RgbaImage,
    codecs::{
        gif::{GifEncoder, Repeat},
        jpeg::JpegEncoder,
    },
};
use sucrose_engine_gif::decode::{Animation, DecodeError, DecodedFrame, Format};
use sucrose_platform::Thumbnail;

use crate::theme_ops::{self, CopyError};

/// The widest a generated preview is, in pixels (05-RESEARCH T9, A20: an assumed number measured in 05-54).
pub const PREVIEW_MAX_WIDTH: u32 = 320;

/// The largest a generated or copied preview is, in bytes: 1.5 MiB.
pub const PREVIEW_MAX_BYTES: u64 = 1_572_864;

/// How long the making of a preview may take before the default preview is used instead.
pub const PREVIEW_TIME_LIMIT: Duration = Duration::from_secs(20);

/// How many times a preview that is too large drops every second frame before the default preview is used.
const MAX_HALVINGS: u32 = 3;

/// The decoder's bound on the height: only the width is limited.
const SIDE_BOUND: u32 = 16_384;

/// The JPEG quality of a cover made from the shell's picture.
const COVER_QUALITY: u8 = 90;

/// The limits a preview is made under; the tests give smaller ones.
#[derive(Debug, Clone, Copy)]
struct Limits {
    width: u32,
    bytes: u64,
    time: Duration,
}

impl Limits {
    const DEFAULT: Self = Self {
        width: PREVIEW_MAX_WIDTH,
        bytes: PREVIEW_MAX_BYTES,
        time: PREVIEW_TIME_LIMIT,
    };
}

/// Why the default preview was used instead of a generated one (logged).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// The file is not a GIF, whatever its name says.
    NotGif,
    /// The file is a GIF that cannot be read or is damaged.
    Damaged,
    /// The preview stayed above the size limit after the frames were halved the most times.
    TooBig,
    /// The work took longer than [`PREVIEW_TIME_LIMIT`].
    TimedOut,
}

/// What [`gif_preview`] wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewOutcome {
    /// The GIF was small enough and is copied as it is.
    Copied {
        /// Its size in bytes.
        bytes: u64,
        /// How many frames it has.
        frames: usize,
    },
    /// A smaller copy was made.
    Encoded {
        /// Its size in bytes.
        bytes: u64,
        /// How many frames it has.
        frames: usize,
        /// How many times every second frame was dropped (their delays doubled).
        halvings: u32,
    },
    /// The embedded default preview was written.
    Default(Fallback),
}

/// Why no preview was written at all.
#[derive(Debug)]
pub enum PreviewError {
    /// The create was cancelled; nothing was written.
    Cancelled,
    /// The preview file could not be written.
    Write(io::Error),
}

/// How the making of a preview ended, short of a written file.
enum Stop {
    Cancelled,
    Fallback(Fallback),
    /// The caller cannot read or write the file in a way the preview can tell from damage.
    Write(io::Error),
}

/// A preview that was made, before it is written.
enum Made {
    Copied {
        frames: usize,
    },
    Encoded {
        bytes: Vec<u8>,
        frames: usize,
        halvings: u32,
    },
}

/// Writes the preview of the GIF `source` to `out` (D-26): a copy as it is when the GIF is at most [`PREVIEW_MAX_WIDTH`] wide
/// and [`PREVIEW_MAX_BYTES`] large, otherwise a smaller copy with the delays kept, with every second frame dropped (the delays
/// doubled) up to three times while it stays above the size limit; then, and when the file is no GIF, is damaged or the work
/// takes longer than [`PREVIEW_TIME_LIMIT`], the embedded default preview. `cancel` is read between frames and chunks.
///
/// # Errors
/// [`PreviewError::Cancelled`] when `cancel` was set (nothing is written); [`PreviewError::Write`] when `out` cannot be written.
pub fn gif_preview(source: &Path, out: &Path, cancel: &AtomicBool) -> Result<PreviewOutcome, PreviewError> {
    gif_preview_with(source, out, cancel, &Limits::DEFAULT)
}

fn gif_preview_with(
    source: &Path,
    out: &Path,
    cancel: &AtomicBool,
    limits: &Limits,
) -> Result<PreviewOutcome, PreviewError> {
    let started = Instant::now();
    match make(source, out, cancel, limits, started) {
        Ok(Made::Copied { frames }) => {
            let bytes = fs::metadata(out).map_or(0, |meta| meta.len());
            Ok(PreviewOutcome::Copied { bytes, frames })
        }
        Ok(Made::Encoded {
            bytes,
            frames,
            halvings,
        }) => {
            fs::write(out, &bytes).map_err(PreviewError::Write)?;
            Ok(PreviewOutcome::Encoded {
                bytes: bytes.len() as u64,
                frames,
                halvings,
            })
        }
        Err(Stop::Cancelled) => Err(PreviewError::Cancelled),
        Err(Stop::Write(error)) => Err(PreviewError::Write(error)),
        Err(Stop::Fallback(reason)) => {
            fs::write(out, theme_ops::DEFAULT_PREVIEW).map_err(PreviewError::Write)?;
            Ok(PreviewOutcome::Default(reason))
        }
    }
}

/// Checks the two reasons to stop that every loop shares.
fn check(cancel: &AtomicBool, started: Instant, limits: &Limits) -> Result<(), Stop> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancelled);
    }
    if started.elapsed() > limits.time {
        return Err(Stop::Fallback(Fallback::TimedOut));
    }
    Ok(())
}

fn make(source: &Path, out: &Path, cancel: &AtomicBool, limits: &Limits, started: Instant) -> Result<Made, Stop> {
    check(cancel, started, limits)?;
    let size = fs::metadata(source)
        .map_err(|_| Stop::Fallback(Fallback::Damaged))?
        .len();
    let mut animation = Animation::open(source, (limits.width, SIDE_BOUND)).map_err(|error| match error {
        DecodeError::NotAnimation => Stop::Fallback(Fallback::NotGif),
        _ => Stop::Fallback(Fallback::Damaged),
    })?;
    if animation.format() != Format::Gif {
        return Err(Stop::Fallback(Fallback::NotGif));
    }
    if animation.canvas().0 <= limits.width && size <= limits.bytes {
        // Small enough: counting the frames also proves the whole file decodes.
        let mut frames = 0;
        loop {
            check(cancel, started, limits)?;
            match animation.skip(1) {
                Ok(0) => break,
                Ok(_) => frames += 1,
                Err(_) => return Err(Stop::Fallback(Fallback::Damaged)),
            }
        }
        return match theme_ops::copy_chunked(source, out, cancel) {
            Ok(()) => Ok(Made::Copied { frames }),
            Err(CopyError::Cancelled) => Err(Stop::Cancelled),
            Err(CopyError::Read(_)) => Err(Stop::Fallback(Fallback::Damaged)),
            Err(CopyError::Write(error)) => Err(Stop::Write(error)),
        };
    }
    for halvings in 0..=MAX_HALVINGS {
        if halvings > 0 {
            animation.rewind().map_err(|_| Stop::Fallback(Fallback::Damaged))?;
        }
        if let Some((bytes, frames)) = encode(&mut animation, 1 << halvings, cancel, limits, started)? {
            return Ok(Made::Encoded {
                bytes,
                frames,
                halvings,
            });
        }
    }
    Err(Stop::Fallback(Fallback::TooBig))
}

/// A writer that refuses to grow past the size limit, so a preview that is too large is known without being built whole.
struct Capped {
    bytes: Vec<u8>,
    cap: u64,
    over: bool,
}

impl Write for Capped {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if (self.bytes.len() + data.len()) as u64 > self.cap {
            self.over = true;
            return Err(io::Error::other("the preview is above its size limit"));
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The straight RGBA picture of a decoded frame (the decoder hands out premultiplied BGRA).
fn straight(frame: &DecodedFrame) -> Option<RgbaImage> {
    let mut rgba = Vec::with_capacity(frame.pixels.len());
    for pixel in frame.pixels.as_chunks::<4>().0 {
        let alpha = u32::from(pixel[3]);
        let back = |channel: u8| {
            let straight = (u32::from(channel) * 255 + alpha / 2).checked_div(alpha).unwrap_or(0);
            u8::try_from(straight.min(255)).unwrap_or(255)
        };
        rgba.extend_from_slice(&[back(pixel[2]), back(pixel[1]), back(pixel[0]), pixel[3]]);
    }
    RgbaImage::from_raw(frame.width, frame.height, rgba)
}

/// Encodes every `step`-th frame of `animation` (the delays of the frames between added to the kept one) looping forever.
/// `None` when the result is above the size limit. At most the kept frame and the one being decoded are alive.
fn encode(
    animation: &mut Animation,
    step: usize,
    cancel: &AtomicBool,
    limits: &Limits,
    started: Instant,
) -> Result<Option<(Vec<u8>, usize)>, Stop> {
    let mut sink = Capped {
        bytes: Vec::new(),
        cap: limits.bytes,
        over: false,
    };
    let mut kept = 0;
    let result = {
        let mut encoder = GifEncoder::new_with_speed(&mut sink, 10);
        let mut run = || -> Result<(), Stop> {
            encoder
                .set_repeat(Repeat::Infinite)
                .map_err(|_| Stop::Fallback(Fallback::TooBig))?;
            let mut pending: Option<(RgbaImage, u32)> = None;
            let mut index = 0_usize;
            let mut flush = |pending: &mut Option<(RgbaImage, u32)>| -> Result<(), Stop> {
                if let Some((image, delay)) = pending.take() {
                    encoder
                        .encode_frame(Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(delay, 1)))
                        .map_err(|_| Stop::Fallback(Fallback::TooBig))?;
                    kept += 1;
                }
                Ok(())
            };
            loop {
                check(cancel, started, limits)?;
                let frame = animation.next_frame().map_err(|_| Stop::Fallback(Fallback::Damaged))?;
                let Some(frame) = frame else {
                    break;
                };
                if index.is_multiple_of(step) {
                    flush(&mut pending)?;
                    let image = straight(&frame).ok_or(Stop::Fallback(Fallback::Damaged))?;
                    pending = Some((image, frame.delay_ms));
                } else if let Some((_, delay)) = pending.as_mut() {
                    *delay = delay.saturating_add(frame.delay_ms);
                }
                index += 1;
            }
            flush(&mut pending)
        };
        run()
    };
    // A cancel or a timeout wins over a size problem that only the stop caused.
    match result {
        Err(stop @ (Stop::Cancelled | Stop::Write(_))) => Err(stop),
        Err(Stop::Fallback(Fallback::TooBig)) if sink.over => Ok(None),
        Err(stop) => Err(stop),
        Ok(()) if sink.over => Ok(None),
        Ok(()) => Ok(Some((sink.bytes, kept))),
    }
}

/// The JPEG of the shell's picture `thumbnail`, laid over white where it is transparent; `None` when it cannot be encoded.
#[must_use]
pub fn cover_jpeg(thumbnail: &Thumbnail) -> Option<Vec<u8>> {
    let pixels = (thumbnail.width as usize).checked_mul(thumbnail.height as usize)?;
    if thumbnail.width == 0 || thumbnail.height == 0 || thumbnail.rgba.len() != pixels.checked_mul(4)? {
        return None;
    }
    let mut rgb = Vec::with_capacity(pixels * 3);
    for pixel in thumbnail.rgba.as_chunks::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &pixel[..3] {
            let over = (u32::from(*channel) * alpha + 255 * (255 - alpha) + 127) / 255;
            rgb.push(u8::try_from(over.min(255)).unwrap_or(255));
        }
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, COVER_QUALITY)
        .encode(&rgb, thumbnail.width, thumbnail.height, ExtendedColorType::Rgb8)
        .ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use image::{Rgba, codecs::gif::GifEncoder};

    use super::*;

    /// A per-process scratch folder that is removed when it drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-preview-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("the scratch folder");
            Self(path)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A GIF of `delays.len()` frames of `width` by `height`: solid when `noise` is false, pseudo-random pixels otherwise.
    fn gif(width: u32, height: u32, delays: &[u32], noise: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
            encoder.set_repeat(Repeat::Infinite).expect("repeat");
            let mut seed = 0x1234_5678_u32;
            for (index, delay) in delays.iter().enumerate() {
                let mut image = RgbaImage::from_pixel(
                    width,
                    height,
                    Rgba([u8::try_from(index * 30).unwrap_or(0), 90, 200, 255]),
                );
                if noise {
                    for pixel in image.pixels_mut() {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        *pixel = Rgba([(seed >> 8) as u8, (seed >> 16) as u8, (seed >> 24) as u8, 255]);
                    }
                }
                encoder
                    .encode_frame(Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(*delay, 1)))
                    .expect("frame");
            }
        }
        bytes
    }

    /// The canvas, the frame count and the delays of a GIF file.
    fn read(path: &Path) -> ((u32, u32), Vec<u32>) {
        let mut animation = Animation::open(path, (SIDE_BOUND, SIDE_BOUND)).expect("the result is a GIF");
        let canvas = animation.canvas();
        let mut delays = Vec::new();
        while let Some(frame) = animation.next_frame().expect("a frame") {
            delays.push(frame.delay_ms);
        }
        (canvas, delays)
    }

    #[test]
    fn gif_preview_scales_to_320_and_keeps_the_delays() {
        let scratch = Scratch::new("scale");
        let source = scratch.path("big.gif");
        let delays = [40, 60, 80, 100, 120, 140, 160, 180, 200, 220];
        fs::write(&source, gif(640, 480, &delays, false)).expect("the source");
        let out = scratch.path("Preview.gif");

        let outcome = gif_preview(&source, &out, &AtomicBool::new(false)).expect("a preview");

        assert!(
            matches!(
                outcome,
                PreviewOutcome::Encoded {
                    frames: 10,
                    halvings: 0,
                    ..
                }
            ),
            "{outcome:?}"
        );
        let (canvas, got) = read(&out);
        assert_eq!(canvas, (320, 240));
        assert_eq!(got, delays);
    }

    #[test]
    fn gif_preview_copies_a_small_gif_as_it_is() {
        let scratch = Scratch::new("copy");
        let source = scratch.path("small.gif");
        let bytes = gif(200, 100, &[50, 50, 50], false);
        fs::write(&source, &bytes).expect("the source");
        let out = scratch.path("Preview.gif");

        let outcome = gif_preview(&source, &out, &AtomicBool::new(false)).expect("a preview");

        assert_eq!(
            outcome,
            PreviewOutcome::Copied {
                bytes: bytes.len() as u64,
                frames: 3
            }
        );
        assert_eq!(fs::read(&out).expect("the copy"), bytes);
    }

    #[test]
    fn gif_preview_of_one_frame_is_one_frame() {
        let scratch = Scratch::new("one");
        let source = scratch.path("one.gif");
        fs::write(&source, gif(640, 480, &[100], false)).expect("the source");
        let out = scratch.path("Preview.gif");

        let outcome = gif_preview(&source, &out, &AtomicBool::new(false)).expect("a preview");

        assert!(
            matches!(outcome, PreviewOutcome::Encoded { frames: 1, .. }),
            "{outcome:?}"
        );
        assert_eq!(read(&out).1.len(), 1);
    }

    #[test]
    fn gif_preview_halves_the_frames_above_the_cap() {
        let scratch = Scratch::new("halve");
        let source = scratch.path("noisy.gif");
        fs::write(&source, gif(400, 300, &[100; 8], true)).expect("the source");
        let out = scratch.path("Preview.gif");
        let flag = AtomicBool::new(false);
        let wide = Limits {
            bytes: u64::MAX,
            ..Limits::DEFAULT
        };
        let PreviewOutcome::Encoded {
            bytes: whole,
            frames: 8,
            halvings: 0,
        } = gif_preview_with(&source, &out, &flag, &wide).expect("the whole preview")
        else {
            panic!("with no cap the preview keeps all 8 frames");
        };

        let capped = Limits {
            bytes: whole * 3 / 4,
            ..Limits::DEFAULT
        };
        let outcome = gif_preview_with(&source, &out, &flag, &capped).expect("a preview");

        let PreviewOutcome::Encoded {
            bytes,
            frames,
            halvings,
        } = outcome
        else {
            panic!("a smaller copy was made: {outcome:?}");
        };
        assert!(halvings >= 1 && bytes <= capped.bytes, "{outcome:?}");
        let (_, delays) = read(&out);
        assert_eq!(delays.len(), frames);
        assert_eq!(frames, 8_usize.div_ceil(1 << halvings));
        assert!(delays.iter().all(|delay| *delay == 100 << halvings), "{delays:?}");

        // A cap nothing fits under ends as the default preview.
        let none = Limits {
            bytes: 10,
            ..Limits::DEFAULT
        };
        assert_eq!(
            gif_preview_with(&source, &out, &flag, &none).expect("a preview"),
            PreviewOutcome::Default(Fallback::TooBig)
        );
        assert_eq!(fs::read(&out).expect("the default"), theme_ops::DEFAULT_PREVIEW);
    }

    #[test]
    fn gif_preview_falls_back_on_a_broken_file() {
        let scratch = Scratch::new("broken");
        let out = scratch.path("Preview.gif");
        let flag = AtomicBool::new(false);

        // A file named like a GIF that is no GIF.
        let text = scratch.path("text.gif");
        fs::write(&text, b"this is not a picture").expect("the source");
        assert_eq!(
            gif_preview(&text, &out, &flag).expect("a preview"),
            PreviewOutcome::Default(Fallback::NotGif)
        );
        assert_eq!(fs::read(&out).expect("the default"), theme_ops::DEFAULT_PREVIEW);

        // A GIF cut off in its second frame.
        let cut = scratch.path("cut.gif");
        let whole = gif(640, 480, &[100, 100, 100], true);
        fs::write(&cut, &whole[..whole.len() * 2 / 3]).expect("the source");
        let outcome = gif_preview(&cut, &out, &flag).expect("a preview");
        assert!(matches!(outcome, PreviewOutcome::Default(_)), "{outcome:?}");

        // A missing file.
        let outcome = gif_preview(&scratch.path("missing.gif"), &out, &flag).expect("a preview");
        assert_eq!(outcome, PreviewOutcome::Default(Fallback::Damaged));
    }

    #[test]
    fn gif_preview_stops_when_cancelled() {
        let scratch = Scratch::new("cancel");
        let source = scratch.path("big.gif");
        fs::write(&source, gif(640, 480, &[100; 4], false)).expect("the source");
        let out = scratch.path("Preview.gif");

        let result = gif_preview(&source, &out, &AtomicBool::new(true));

        assert!(matches!(result, Err(PreviewError::Cancelled)), "{result:?}");
        assert!(!out.exists(), "nothing is written for a cancelled preview");
    }

    #[test]
    fn gif_preview_falls_back_when_the_time_is_up() {
        let scratch = Scratch::new("time");
        let source = scratch.path("big.gif");
        fs::write(&source, gif(640, 480, &[100; 4], false)).expect("the source");
        let out = scratch.path("Preview.gif");
        let late = Limits {
            time: Duration::ZERO,
            ..Limits::DEFAULT
        };
        std::thread::sleep(Duration::from_millis(5));

        let outcome = gif_preview_with(&source, &out, &AtomicBool::new(false), &late).expect("a preview");

        assert_eq!(outcome, PreviewOutcome::Default(Fallback::TimedOut));
    }

    #[test]
    fn cover_jpeg_is_a_jpeg_of_the_shell_picture_over_white() {
        let picture = Thumbnail {
            width: 4,
            height: 2,
            rgba: [200_u8, 30, 30, 255].repeat(8),
        };
        let bytes = cover_jpeg(&picture).expect("a JPEG");
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF]);

        let wrong = Thumbnail {
            width: 4,
            height: 2,
            rgba: vec![0; 7],
        };
        assert!(cover_jpeg(&wrong).is_none());
    }
}

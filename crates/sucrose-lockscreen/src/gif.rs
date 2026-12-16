//! GIF frames from the protected medium, decoded in pure Rust (T-05-305): pure code, the same on every OS.
//!
//! The medium is untrusted input to code that runs as SYSTEM before sign-in, so it is parsed by the `image` crate's GIF
//! decoder and never by a native decoder. A [`GifSource`] decodes one frame at a time and never holds the whole animation
//! (a single-frame file keeps its one frame), loops forever and shows transparent pixels black (legacy section 4.5);
//! a [`GifPlayer`] paces the frames by their delays and draws them on the canvas ([`crate::canvas`]).

use std::io::{self, BufRead, Cursor, Read, Seek};
use std::sync::Arc;
use std::time::Duration;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, Frames, ImageDecoder, Limits, RgbaImage};
use sucrose_core::lock_screen::{Fit, magic_matches};

use crate::canvas::{Canvas, place};
use crate::driver::{FramePoll, FrameSource};

/// The delay of a frame whose own delay is 10 ms or less (the legacy rule: 1/100 s or less counts as 100 ms).
pub const DEFAULT_DELAY_MS: u32 = 100;

/// The largest canvas side the decoder accepts, so a hostile header cannot make it allocate more.
const MAX_SIDE: u32 = 16_384;

/// The most memory the decoder may allocate for one canvas.
const MAX_ALLOC: u64 = 256 * 1024 * 1024;

/// The most pixels a canvas may have (8192 x 8192); a larger one is refused from its header.
pub const MAX_SOURCE_PIXELS: u64 = 8192 * 8192;

/// More than this many milliseconds late and the clock shifts instead of catching up (legacy section 4.4).
const LATE_SHIFT_MS: u64 = 250;

/// Why a GIF could not be decoded.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum GifError {
    /// The file could not be read.
    #[error("the medium cannot be read: {0}")]
    Io(String),
    /// The first bytes are not a GIF.
    #[error("the medium is not a GIF")]
    NotGif,
    /// The canvas is larger than [`MAX_SOURCE_PIXELS`] allows.
    #[error("the picture is {width} x {height} pixels, above the limit")]
    TooLarge {
        /// Width of the canvas.
        width: u32,
        /// Height of the canvas.
        height: u32,
    },
    /// The file is damaged or too large for the decoder's limits.
    #[error("the GIF is damaged or too large: {0}")]
    Malformed(String),
    /// The file holds no frame.
    #[error("the GIF has no frames")]
    NoFrames,
}

/// A reader the decoder can take: buffered and seekable.
pub trait ReadSeek: BufRead + Seek {}
impl<T: BufRead + Seek> ReadSeek for T {}

/// Opens the medium again (once per loop, and once at the start).
pub type Opener = Box<dyn Fn() -> io::Result<Box<dyn ReadSeek>>>;

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    limits
}

fn start(opener: &Opener) -> Result<(Frames<'static>, (u32, u32)), GifError> {
    let mut reader = opener().map_err(|error| GifError::Io(error.to_string()))?;
    let mut head = [0_u8; 16];
    let mut read = 0;
    while read < head.len() {
        match reader.read(&mut head[read..]) {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(GifError::Io(error.to_string())),
        }
    }
    if !magic_matches("gif", &head[..read]) {
        return Err(GifError::NotGif);
    }
    reader.rewind().map_err(|error| GifError::Io(error.to_string()))?;
    let malformed = |error: image::ImageError| GifError::Malformed(error.to_string());
    let mut decoder = GifDecoder::new(reader).map_err(malformed)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
        return Err(GifError::TooLarge { width, height });
    }
    decoder.set_limits(limits()).map_err(malformed)?;
    Ok((decoder.into_frames(), (width, height)))
}

/// Puts the frame over black: a transparent pixel shows black, a half transparent one half of its colour (legacy
/// section 4.5: premultiplied colours on an opaque screen).
fn over_black(mut frame: RgbaImage) -> RgbaImage {
    for pixel in frame.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = u8::try_from(u16::from(*channel) * alpha / 255).unwrap_or(u8::MAX);
        }
        pixel[3] = 255;
    }
    frame
}

/// A GIF decoded one frame at a time, looping forever. It is not `Send` (the frame iterator is not): the thread that
/// decodes opens it.
pub struct GifSource {
    opener: Opener,
    frames: Frames<'static>,
    canvas: (u32, u32),
    in_loop: u32,
    first: Option<(RgbaImage, Duration)>,
    single: Option<(RgbaImage, Duration)>,
}

impl std::fmt::Debug for GifSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GifSource")
            .field("canvas", &self.canvas)
            .finish_non_exhaustive()
    }
}

impl GifSource {
    /// Opens the GIF `opener` gives and checks its header; no frame is decoded yet.
    ///
    /// # Errors
    /// The file cannot be read, is not a GIF, is too large or is damaged.
    pub fn open(opener: Opener) -> Result<Self, GifError> {
        let (frames, canvas) = start(&opener)?;
        Ok(Self {
            opener,
            frames,
            canvas,
            in_loop: 0,
            first: None,
            single: None,
        })
    }

    /// [`Self::open`] over bytes in memory.
    ///
    /// # Errors
    /// See [`Self::open`].
    pub fn from_bytes(bytes: Arc<[u8]>) -> Result<Self, GifError> {
        Self::open(Box::new(move || {
            Ok(Box::new(Cursor::new(Arc::clone(&bytes))) as Box<dyn ReadSeek>)
        }))
    }

    /// The size of the GIF's own canvas.
    #[must_use]
    pub fn canvas(&self) -> (u32, u32) {
        self.canvas
    }

    /// The next frame and how long it stays: decoded now, over black, with the legacy delay rule. At the end the GIF starts
    /// again, for ever.
    ///
    /// # Errors
    /// The decoder failed (the file is damaged, or it cannot be opened again).
    pub fn next_frame(&mut self) -> Result<(RgbaImage, Duration), GifError> {
        loop {
            if let Some(frame) = &self.single {
                return Ok(frame.clone());
            }
            match self.frames.next() {
                Some(Ok(frame)) => {
                    let (numerator, denominator) = frame.delay().numer_denom_ms();
                    let millis = numerator / denominator.max(1);
                    let millis = if millis <= 10 { DEFAULT_DELAY_MS } else { millis };
                    let delay = Duration::from_millis(u64::from(millis));
                    let image = over_black(frame.into_buffer());
                    self.in_loop += 1;
                    if self.in_loop == 1 {
                        self.first = Some((image.clone(), delay));
                    }
                    return Ok((image, delay));
                }
                Some(Err(error)) => return Err(GifError::Malformed(error.to_string())),
                None if self.in_loop == 0 => return Err(GifError::NoFrames),
                None if self.in_loop == 1 => {
                    // One frame only: it is kept and repeated, the file is not opened again for it.
                    self.single = self.first.take();
                }
                None => {
                    self.frames = start(&self.opener)?.0;
                    self.in_loop = 0;
                    self.first = None;
                }
            }
        }
    }
}

/// A GIF drawn on the canvas at the pace of its frame delays.
pub struct GifPlayer {
    source: GifSource,
    canvas: Canvas,
    fit: Fit,
    screen_width: u32,
    due_ms: Option<u64>,
}

impl GifPlayer {
    /// A player that draws `source` on `canvas` as `fit` says; `screen_width` is the physical width of the screen
    /// ([`Fit::Center`] needs it).
    #[must_use]
    pub fn new(source: GifSource, canvas: Canvas, fit: Fit, screen_width: u32) -> Self {
        Self {
            source,
            canvas,
            fit,
            screen_width,
            due_ms: None,
        }
    }

    /// When the next frame is due, in the milliseconds of the clock the player is polled with (`None` before the first).
    #[must_use]
    pub fn due_ms(&self) -> Option<u64> {
        self.due_ms
    }
}

impl FrameSource for GifPlayer {
    fn poll(&mut self, now_ms: u64, buffer: &mut Vec<u8>) -> FramePoll {
        if self.due_ms.is_some_and(|due| now_ms < due) {
            return FramePoll::Pending;
        }
        let (image, delay) = match self.source.next_frame() {
            Ok(next) => next,
            Err(_) => return FramePoll::Failed,
        };
        buffer.resize(self.canvas.bytes(), 0);
        place(
            image.as_raw(),
            image.dimensions(),
            self.canvas,
            self.fit,
            self.screen_width,
            buffer,
        );
        let delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        let due = self.due_ms.unwrap_or(now_ms);
        // A frame more than 250 ms late moves the clock instead of being caught up.
        let base = if now_ms.saturating_sub(due) > LATE_SHIFT_MS {
            now_ms
        } else {
            due
        };
        self.due_ms = Some(base.saturating_add(delay_ms));
        FramePoll::Ready
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame, Rgba, RgbaImage};

    /// A GIF of `frames` frames of `size` x `size` pixels, frame `n` filled with the colour `colors[n % len]`, with the
    /// delays (milliseconds) in `delays` (repeated). When `noise` is set every frame also carries noise, so the file is
    /// large.
    pub(crate) fn gif(size: u32, frames: usize, colors: &[[u8; 3]], delays: &[u32], noise: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut bytes);
            let mut seed = 0x9E37_79B9_u32;
            for n in 0..frames {
                let color = colors[n % colors.len()];
                let mut image = RgbaImage::from_pixel(size, size, Rgba([color[0], color[1], color[2], 255]));
                if noise {
                    for pixel in image.pixels_mut() {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let [a, b, c, _] = seed.to_le_bytes();
                        *pixel = Rgba([a, b, c, 255]);
                    }
                }
                let delay = Delay::from_numer_denom_ms(delays[n % delays.len()], 1);
                encoder
                    .encode_frame(Frame::from_parts(image, 0, 0, delay))
                    .expect("a frame encodes");
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use std::io::BufReader;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use image::Rgba;

    use super::fixtures::gif;
    use super::*;

    /// A reader that counts the bytes read from it.
    struct Counting {
        inner: Cursor<Arc<[u8]>>,
        read: Arc<AtomicUsize>,
    }

    impl Read for Counting {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = self.inner.read(buffer)?;
            self.read.fetch_add(count, Ordering::SeqCst);
            Ok(count)
        }
    }

    impl Seek for Counting {
        fn seek(&mut self, position: io::SeekFrom) -> io::Result<u64> {
            self.inner.seek(position)
        }
    }

    #[test]
    fn frames_come_lazily_with_the_legacy_delay_rule_and_loop_forever() {
        // 40 frames of noise, so the file is far larger than a read buffer; the delays 0, 10, 50 and 300 ms.
        let colors = [[200, 0, 0], [0, 200, 0]];
        let bytes: Arc<[u8]> = gif(64, 40, &colors, &[0, 10, 50, 300], true).into();
        let total = bytes.len();
        assert!(
            total > 100_000,
            "the fixture is large enough to show laziness ({total} bytes)"
        );
        let read = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&read);
        let shared = Arc::clone(&bytes);
        let mut source = GifSource::open(Box::new(move || {
            Ok(Box::new(BufReader::new(Counting {
                inner: Cursor::new(Arc::clone(&shared)),
                read: Arc::clone(&counter),
            })) as Box<dyn ReadSeek>)
        }))
        .expect("the GIF opens");
        assert_eq!(source.canvas(), (64, 64));

        let (first, first_delay) = source.next_frame().expect("the first frame");
        assert_eq!(first.dimensions(), (64, 64));
        assert!(
            read.load(Ordering::SeqCst) < total / 2,
            "only the start of the file was read for the first frame ({} of {total})",
            read.load(Ordering::SeqCst)
        );
        // 0 ms and 10 ms count as 100 ms; 50 and 300 stay (a GIF keeps 1/100 s).
        assert_eq!(first_delay, Duration::from_millis(100));
        let mut delays = vec![first_delay];
        let mut frames = vec![first.clone()];
        for _ in 0..39 {
            let (frame, delay) = source.next_frame().expect("a frame");
            delays.push(delay);
            frames.push(frame);
        }
        let wanted: Vec<u64> = (0..40).map(|n| [100, 100, 50, 300][n % 4]).collect();
        assert_eq!(delays.iter().map(|d| d.as_millis() as u64).collect::<Vec<_>>(), wanted);
        // The end of the file starts it again: the 41st frame is the first one, and so on for ever.
        let (again, again_delay) = source.next_frame().expect("the loop starts again");
        assert_eq!(again, first);
        assert_eq!(again_delay, first_delay);
        for (n, wanted) in frames.iter().enumerate().skip(1) {
            let (frame, _) = source.next_frame().expect("a frame of the second loop");
            assert_eq!(&frame, wanted, "frame {n} of the second loop");
        }
    }

    #[test]
    fn transparent_pixels_show_black() {
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            let mut image = RgbaImage::from_pixel(4, 4, Rgba([250, 10, 10, 255]));
            image.put_pixel(1, 1, Rgba([90, 200, 90, 0]));
            encoder
                .encode_frame(image::Frame::from_parts(
                    image,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(100, 1),
                ))
                .expect("the frame encodes");
        }
        let mut source = GifSource::from_bytes(bytes.into()).expect("the GIF opens");
        let (frame, _) = source.next_frame().expect("the frame");
        assert_eq!(
            frame.get_pixel(1, 1).0,
            [0, 0, 0, 255],
            "the transparent pixel is black"
        );
        let opaque = frame.get_pixel(0, 0).0;
        assert!(opaque[0] > 200 && opaque[1] < 60 && opaque[3] == 255, "{opaque:?}");
        // A single frame is kept and repeated, never decoded again.
        let (second, _) = source.next_frame().expect("the same frame again");
        assert_eq!(second, frame);
    }

    #[test]
    fn a_file_that_is_not_a_gif_or_is_cut_off_is_an_error_not_a_panic() {
        assert_eq!(
            GifSource::from_bytes(Arc::from(b"not a gif at all, just text".to_vec())).unwrap_err(),
            GifError::NotGif
        );
        let mut bytes = gif(32, 3, &[[1, 2, 3]], &[100], true);
        bytes.truncate(bytes.len() / 2);
        let mut source = GifSource::from_bytes(bytes.into()).expect("the header is intact");
        let mut failed = false;
        for _ in 0..10 {
            if source.next_frame().is_err() {
                failed = true;
                break;
            }
        }
        assert!(failed, "a cut-off file ends in an error");
    }

    #[test]
    fn the_player_paces_frames_by_their_delay_and_shifts_a_late_clock() {
        let bytes = gif(8, 2, &[[255, 0, 0], [0, 0, 255]], &[100], false);
        let canvas = Canvas { width: 4, height: 2 };
        let mut player = GifPlayer::new(
            GifSource::from_bytes(bytes.into()).expect("opens"),
            canvas,
            Fit::Fill,
            1920,
        );
        let mut buffer = Vec::new();
        assert_eq!(player.poll(1000, &mut buffer), FramePoll::Ready);
        assert_eq!(buffer.len(), canvas.bytes());
        assert_eq!(player.due_ms(), Some(1100));
        assert_eq!(player.poll(1050, &mut buffer), FramePoll::Pending);
        assert_eq!(player.poll(1100, &mut buffer), FramePoll::Ready);
        assert_eq!(
            player.due_ms(),
            Some(1200),
            "on time: the next frame is due one delay later"
        );
        // 400 ms late: the clock moves, no catch-up burst.
        assert_eq!(player.poll(1600, &mut buffer), FramePoll::Ready);
        assert_eq!(player.due_ms(), Some(1700));
    }
}

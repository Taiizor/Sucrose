//! The still lock screen picture (DESK-10, D-16, 05-116): where live playback cannot run, the theme's thumbnail is drawn with the
//! person's Fit on a canvas of the primary monitor's size and set as the account's lock screen picture. This file draws the
//! picture and keeps the service's own files of the picture mode; the OS calls and the order of an Apply are in
//! [`crate::lock_screen`].
//!
//! The files, all below the data folder (never beside the library, never in `%ProgramData%`):
//! - `LockScreen/Picture.json`: the theme key, the Fit and Sync of the picture that is set ([`PictureState`]); written by the service
//!   only. Its presence is what makes the lock screen mode "picture".
//! - `LockScreen/Previous.<jpg|png|bmp>`: the person's own picture, saved once before the first still picture.
//! - `Cache/LockScreen/Picture.png`: the picture that is handed to the OS.

use std::{
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage, imageops::FilterType};
use sucrose_core::lock_screen::Fit;
use sucrose_ipc::portal::LockFitView;

/// The largest side and memory a thumbnail may need to be decoded: a theme is untrusted input (T-05-25).
const MAX_SIDE: u32 = 16_384;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;
/// The most pixels the scaled thumbnail may have before it is drawn (a one-pixel-wide thumbnail scaled to cover a screen would
/// otherwise ask for gigabytes).
const MAX_SCALED_PIXELS: u64 = 128 * 1024 * 1024;
/// The most bytes of `Picture.json` that are read.
const MAX_STATE_BYTES: u64 = 64 * 1024;

/// The names the picture mode's files carry.
const FOLDER: &str = "LockScreen";
const STATE_FILE: &str = "Picture.json";
const PREVIOUS_STEM: &str = "Previous";
const PICTURE_FILE: &str = "Picture.png";

/// Why a still picture could not be drawn. The text never holds a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StillError {
    /// The screen has no size (or one over the limit).
    Screen,
    /// The thumbnail cannot be read or decoded within the limits.
    Thumbnail,
    /// The scaled thumbnail would be too large to draw.
    TooLarge,
    /// The PNG cannot be encoded.
    Encode,
}

/// The thumbnail at `thumbnail` drawn with `fit` on a canvas of `screen` pixels (width, height), as PNG bytes: black bars for Fit,
/// cropped for Cover, stretched for Fill, 1:1 and centered for Center. Scaling is nearest neighbour as in the legacy app (§4.4).
///
/// # Errors
/// [`StillError`] when the screen has no size, the thumbnail cannot be decoded or the result cannot be made.
pub fn render_still(thumbnail: &Path, fit: Fit, screen: (u32, u32)) -> Result<Vec<u8>, StillError> {
    let (screen_width, screen_height) = screen;
    if screen_width == 0 || screen_height == 0 || screen_width > MAX_SIDE || screen_height > MAX_SIDE {
        return Err(StillError::Screen);
    }
    let mut reader = image::ImageReader::open(thumbnail)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|_| StillError::Thumbnail)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let source = reader.decode().map_err(|_| StillError::Thumbnail)?.into_rgba8();
    let (width, height) = source.dimensions();
    if width == 0 || height == 0 {
        return Err(StillError::Thumbnail);
    }
    let (target_width, target_height) = match fit {
        Fit::Center => (width, height),
        Fit::Fill => (screen_width, screen_height),
        Fit::Fit | Fit::Cover => {
            let across = f64::from(screen_width) / f64::from(width);
            let down = f64::from(screen_height) / f64::from(height);
            let scale = if fit == Fit::Fit {
                across.min(down)
            } else {
                across.max(down)
            };
            (scaled(width, scale), scaled(height, scale))
        }
    };
    if u64::from(target_width) * u64::from(target_height) > MAX_SCALED_PIXELS {
        return Err(StillError::TooLarge);
    }
    let drawn = if (target_width, target_height) == (width, height) {
        source
    } else {
        image::imageops::resize(&source, target_width, target_height, FilterType::Nearest)
    };
    let mut canvas = RgbaImage::from_pixel(screen_width, screen_height, Rgba([0, 0, 0, 255]));
    let left = (i64::from(screen_width) - i64::from(target_width)) / 2;
    let top = (i64::from(screen_height) - i64::from(target_height)) / 2;
    image::imageops::overlay(&mut canvas, &drawn, left, top);
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(canvas)
        .into_rgb8()
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .map_err(|_| StillError::Encode)?;
    Ok(bytes)
}

/// `side` scaled by `scale`, at least one pixel (a scale beyond the range saturates and is caught by the pixel cap).
fn scaled(side: u32, scale: f64) -> u32 {
    let value = (f64::from(side) * scale).round().clamp(1.0, f64::from(u32::MAX));
    // The value is in 1..=u32::MAX, so the conversion cannot truncate or change sign.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let side = value as u32;
    side
}

/// The extension of a picture by its first bytes (`jpg`, `png` or `bmp`); `None` for anything else.
#[must_use]
pub fn previous_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

/// What the picture that is set was made from; the service writes it after the OS took the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureState {
    /// The library folder name of the theme.
    pub theme: String,
    /// The Fit the picture was drawn with.
    pub fit: LockFitView,
    /// Whether the picture follows the desktop's theme at every Apply.
    pub sync: bool,
}

fn fit_name(fit: LockFitView) -> &'static str {
    match fit {
        LockFitView::Cover => "cover",
        LockFitView::Fill => "fill",
        LockFitView::Fit => "fit",
        LockFitView::Center => "center",
    }
}

fn fit_from_name(name: &str) -> Option<LockFitView> {
    [
        LockFitView::Cover,
        LockFitView::Fill,
        LockFitView::Fit,
        LockFitView::Center,
    ]
    .into_iter()
    .find(|fit| fit_name(*fit) == name)
}

/// The picture mode's files below one data folder.
#[derive(Debug, Clone)]
pub struct PictureFiles {
    root: PathBuf,
}

impl PictureFiles {
    /// The files below the data folder `root`.
    #[must_use]
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    fn folder(&self) -> PathBuf {
        self.root.join(FOLDER)
    }

    /// The picture that is handed to the OS.
    #[must_use]
    pub fn picture(&self) -> PathBuf {
        self.root.join("Cache").join(FOLDER).join(PICTURE_FILE)
    }

    /// The cache folder the thumbnail conversion uses (`Cache`).
    #[must_use]
    pub fn cache(&self) -> PathBuf {
        self.root.join("Cache")
    }

    /// The state of the picture that is set, or `None` (no picture mode, or a state file that cannot be read).
    #[must_use]
    pub fn state(&self) -> Option<PictureState> {
        use std::io::Read as _;
        let mut text = String::new();
        fs::File::open(self.folder().join(STATE_FILE))
            .ok()?
            .take(MAX_STATE_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        Some(PictureState {
            theme: value.get("Theme")?.as_str()?.to_owned(),
            fit: fit_from_name(value.get("Fit")?.as_str()?)?,
            sync: value.get("Sync")?.as_bool()?,
        })
    }

    /// Writes the state (after the OS took the picture).
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn save_state(&self, state: &PictureState) -> io::Result<()> {
        let text = serde_json::json!({ "Theme": state.theme, "Fit": fit_name(state.fit), "Sync": state.sync });
        write_atomic(&self.folder().join(STATE_FILE), text.to_string().as_bytes())
    }

    /// Forgets the state; a state that is not there is forgotten already.
    ///
    /// # Errors
    /// When the file exists and cannot be removed.
    pub fn forget_state(&self) -> io::Result<()> {
        remove_if_there(&self.folder().join(STATE_FILE))
    }

    /// The saved previous picture of the person, if one is held.
    #[must_use]
    pub fn previous(&self) -> Option<PathBuf> {
        ["jpg", "png", "bmp"]
            .into_iter()
            .map(|extension| self.folder().join(format!("{PREVIOUS_STEM}.{extension}")))
            .find(|path| path.is_file())
    }

    /// Saves the person's picture as `Previous.<extension>`.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn save_previous(&self, bytes: &[u8], extension: &str) -> io::Result<PathBuf> {
        let path = self.folder().join(format!("{PREVIOUS_STEM}.{extension}"));
        write_atomic(&path, bytes)?;
        Ok(path)
    }

    /// Deletes the saved previous picture (every extension); one that is not there is deleted already.
    ///
    /// # Errors
    /// When a file exists and cannot be removed.
    pub fn forget_previous(&self) -> io::Result<()> {
        for extension in ["jpg", "png", "bmp"] {
            remove_if_there(&self.folder().join(format!("{PREVIOUS_STEM}.{extension}")))?;
        }
        Ok(())
    }

    /// Writes the picture handed to the OS.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn save_picture(&self, png: &[u8]) -> io::Result<PathBuf> {
        let path = self.picture();
        write_atomic(&path, png)?;
        Ok(path)
    }

    /// Deletes the picture handed to the OS; one that is not there is deleted already.
    ///
    /// # Errors
    /// When the file exists and cannot be removed.
    pub fn forget_picture(&self) -> io::Result<()> {
        remove_if_there(&self.picture())
    }
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Writes `bytes` to `path` through a part file, so a file that is read is never half written.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    fs::write(&part, bytes)?;
    fs::rename(&part, path).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A per-process scratch folder below the target folder, removed when it drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target")
                .join(format!("lock-pic-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("scratch folder");
            Self(root)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];
    const BLACK: [u8; 3] = [0, 0, 0];

    /// A 4x2 thumbnail: the left half red, the right half green.
    fn thumbnail(scratch: &Scratch) -> PathBuf {
        let mut picture = image::RgbImage::new(4, 2);
        for (x, _, pixel) in picture.enumerate_pixels_mut() {
            *pixel = image::Rgb(if x < 2 { RED } else { GREEN });
        }
        let path = scratch.0.join("thumb.png");
        picture.save(&path).expect("thumbnail");
        path
    }

    fn drawn(scratch: &Scratch, fit: Fit, screen: (u32, u32)) -> image::RgbImage {
        let png = render_still(&thumbnail(scratch), fit, screen).expect("rendered");
        image::load_from_memory_with_format(&png, ImageFormat::Png)
            .expect("a PNG")
            .into_rgb8()
    }

    #[test]
    fn the_still_picture_follows_the_fit_on_the_primary_screen_size() {
        let scratch = Scratch::new("fit");
        let pixel = |picture: &image::RgbImage, x, y| picture.get_pixel(x, y).0;

        // Fit: 4x2 scaled by 2 is 8x4 inside 8x8, black bars of two rows above and below.
        let fit = drawn(&scratch, Fit::Fit, (8, 8));
        assert_eq!(fit.dimensions(), (8, 8));
        assert_eq!([pixel(&fit, 0, 0), pixel(&fit, 7, 1)], [BLACK, BLACK], "bars above");
        assert_eq!([pixel(&fit, 0, 6), pixel(&fit, 7, 7)], [BLACK, BLACK], "bars below");
        assert_eq!([pixel(&fit, 0, 2), pixel(&fit, 3, 5)], [RED, RED]);
        assert_eq!([pixel(&fit, 4, 2), pixel(&fit, 7, 5)], [GREEN, GREEN]);

        // Fill: stretched, no bars.
        let fill = drawn(&scratch, Fit::Fill, (8, 8));
        assert_eq!([pixel(&fill, 0, 0), pixel(&fill, 3, 7)], [RED, RED]);
        assert_eq!([pixel(&fill, 4, 0), pixel(&fill, 7, 7)], [GREEN, GREEN]);

        // Cover: scaled by 4 to 16x8 and cropped to the middle 8 columns: the left four are red, the right four green.
        let cover = drawn(&scratch, Fit::Cover, (8, 8));
        assert_eq!(cover.dimensions(), (8, 8));
        assert_eq!([pixel(&cover, 0, 0), pixel(&cover, 3, 7)], [RED, RED]);
        assert_eq!([pixel(&cover, 4, 0), pixel(&cover, 7, 7)], [GREEN, GREEN]);

        // Center: 1:1, at (2, 3) of an 8x8 canvas.
        let center = drawn(&scratch, Fit::Center, (8, 8));
        assert_eq!(
            [pixel(&center, 0, 0), pixel(&center, 7, 7), pixel(&center, 1, 3)],
            [BLACK; 3]
        );
        assert_eq!([pixel(&center, 2, 3), pixel(&center, 3, 4)], [RED, RED]);
        assert_eq!([pixel(&center, 4, 3), pixel(&center, 5, 4)], [GREEN, GREEN]);
        assert_eq!(pixel(&center, 6, 3), BLACK);

        // Center on a screen smaller than the thumbnail crops it.
        let small = drawn(&scratch, Fit::Center, (2, 2));
        assert_eq!([pixel(&small, 0, 0), pixel(&small, 1, 1)], [RED, GREEN]);
    }

    #[test]
    fn a_screen_without_size_and_a_thumbnail_that_is_not_a_picture_are_refused() {
        let scratch = Scratch::new("refuse");
        let thumb = thumbnail(&scratch);
        assert_eq!(render_still(&thumb, Fit::Fit, (0, 8)), Err(StillError::Screen));
        assert_eq!(render_still(&thumb, Fit::Fit, (8, 20_000)), Err(StillError::Screen));
        let text = scratch.0.join("text.png");
        fs::write(&text, b"not a picture").expect("file");
        assert_eq!(render_still(&text, Fit::Fit, (8, 8)), Err(StillError::Thumbnail));
        assert_eq!(
            render_still(&scratch.0.join("none.png"), Fit::Fit, (8, 8)),
            Err(StillError::Thumbnail)
        );
    }

    #[test]
    fn the_previous_picture_extension_comes_from_its_bytes() {
        assert_eq!(
            previous_extension(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]),
            Some("png")
        );
        assert_eq!(previous_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(previous_extension(b"BM\x00\x00"), Some("bmp"));
        assert_eq!(previous_extension(b"GIF89a"), None);
        assert_eq!(previous_extension(&[]), None);
    }

    #[test]
    fn the_state_and_the_previous_picture_round_trip_through_their_files() {
        let scratch = Scratch::new("files");
        let files = PictureFiles::new(&scratch.0);
        assert_eq!(files.state(), None);
        assert_eq!(files.previous(), None);
        let state = PictureState {
            theme: "Theme One".to_owned(),
            fit: LockFitView::Fit,
            sync: true,
        };
        files.save_state(&state).expect("state");
        assert_eq!(files.state(), Some(state));
        files.save_previous(b"BMxx", "bmp").expect("previous");
        assert!(files.previous().is_some_and(|path| path.ends_with("Previous.bmp")));
        files.forget_previous().expect("forgotten");
        files.forget_previous().expect("forgotten twice");
        fs::write(scratch.0.join(FOLDER).join(STATE_FILE), "{").expect("broken state");
        assert_eq!(files.state(), None, "a state that cannot be read is no state");
        assert_eq!(files.previous(), None);
    }
}

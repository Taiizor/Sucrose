//! The Windows shell's thumbnail of a file (THEM-01): `IShellItemImageFactory::GetImage` with `SIIGBF_THUMBNAILONLY`, the call the
//! legacy dialog reached through `ShellObject.Thumbnail.ExtraLargeBitmap` with `ThumbnailOnly` (the picture the shell's thumbnail
//! cache or the file's thumbnail handler gives, never the file's icon). The bitmap is read into straight RGBA and deleted on
//! every path.
//!
//! The call enters its own single-threaded COM apartment on the thread that calls it and leaves it after the last COM object
//! of the call was released; a thread that already is an apartment of another kind keeps it (`RPC_E_CHANGED_MODE`). The caller
//! is a worker thread, never the service loop.

use std::{ffi::c_void, mem::size_of, os::windows::ffi::OsStrExt as _, path::Path};

use windows::{
    Win32::{
        Foundation::{RPC_E_CHANGED_MODE, SIZE},
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW,
            HBITMAP, HGDIOBJ, ReleaseDC,
        },
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize, IBindCtx},
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY},
    },
    core::PCWSTR,
};

use super::os_error;
use crate::{PlatformError, Thumbnail};

/// The most pixels a side of the picture can have, whatever the caller asks for: a bound on the memory of one thumbnail.
const MAX_SIDE: u32 = 4096;

/// COM on the calling thread for the length of one call.
struct Apartment {
    owned: bool,
}

impl Apartment {
    fn enter() -> Result<Self, PlatformError> {
        // SAFETY: no pointer is passed; a success (S_OK or S_FALSE) is paired with the CoUninitialize in Drop.
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result.is_ok() {
            Ok(Self { owned: true })
        } else if result == RPC_E_CHANGED_MODE {
            // The thread is another kind of apartment already: it keeps it and this call never uninitializes it.
            Ok(Self { owned: false })
        } else {
            Err(os_error(
                "initialising COM for the shell thumbnail",
                &windows::core::Error::from(result),
            ))
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: pairs the successful CoInitializeEx of `enter` on this thread; every COM object of the call was dropped
            // before, because the guard is the first local of the caller.
            unsafe { CoUninitialize() };
        }
    }
}

/// A bitmap handle the shell gave: deleted when it drops.
struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the handle came from GetImage, is owned by this guard alone and is deleted once, here.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}

/// The shell's thumbnail of `path`, at most `max` by `max` pixels.
pub(super) fn shell_thumbnail(path: &Path, max: u32) -> Result<Thumbnail, PlatformError> {
    let _apartment = Apartment::enter()?;
    let side = max.clamp(1, MAX_SIDE);
    let bitmap = image_of(path, side)?;
    read_bitmap(&bitmap)
}

/// Asks the shell for the picture; the factory is released before this returns.
fn image_of(path: &Path, side: u32) -> Result<Bitmap, PlatformError> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; no bind context is passed; the call returns an owned interface.
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>) }
            .map_err(|error| os_error("opening the file for its shell thumbnail", &error))?;
    let size = SIZE {
        cx: i32::try_from(side).unwrap_or(1024),
        cy: i32::try_from(side).unwrap_or(1024),
    };
    // SAFETY: plain COM call on a live interface; the returned bitmap is owned by the caller and wrapped at once.
    let handle = unsafe { factory.GetImage(size, SIIGBF_THUMBNAILONLY) }
        .map_err(|error| os_error("asking the shell for a thumbnail", &error))?;
    Ok(Bitmap(handle))
}

/// The pixels of `bitmap` as straight RGBA. A bitmap with no alpha at all (every alpha 0) is opaque; one with alpha is the
/// premultiplied picture the shell makes and is converted back.
fn read_bitmap(bitmap: &Bitmap) -> Result<Thumbnail, PlatformError> {
    let mut info = BITMAP::default();
    // SAFETY: `info` is a BITMAP of the size passed and the handle is a live bitmap.
    let copied = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0.0),
            i32::try_from(size_of::<BITMAP>()).unwrap_or(0),
            Some(std::ptr::from_mut(&mut info).cast::<c_void>()),
        )
    };
    if copied == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
        return Err(PlatformError::Failed {
            context: "reading the shell thumbnail",
            message: "the bitmap has no size".to_owned(),
        });
    }
    let width = u32::try_from(info.bmWidth).unwrap_or(0);
    let height = info.bmHeight.unsigned_abs();
    if width == 0 || width > MAX_SIDE * 2 || height > MAX_SIDE * 2 {
        return Err(PlatformError::Failed {
            context: "reading the shell thumbnail",
            message: "the bitmap has an unexpected size".to_owned(),
        });
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(0),
            biWidth: info.bmWidth,
            // A negative height asks for the rows top-down.
            biHeight: -i32::try_from(height).unwrap_or(0),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..BITMAPINFOHEADER::default()
        },
        ..BITMAPINFO::default()
    };
    let mut bgra = vec![0_u8; usize::try_from(u64::from(width) * u64::from(height) * 4).unwrap_or(0)];
    // SAFETY: the screen DC is released below; `bgra` holds width * height * 4 bytes, the size `header` describes.
    let rows = unsafe {
        let screen = GetDC(None);
        let rows = GetDIBits(
            screen,
            bitmap.0,
            0,
            height,
            Some(bgra.as_mut_ptr().cast::<c_void>()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        rows
    };
    if rows == 0 {
        return Err(PlatformError::Failed {
            context: "reading the shell thumbnail",
            message: "the bitmap rows cannot be read".to_owned(),
        });
    }
    Ok(Thumbnail {
        width,
        height,
        rgba: straight_rgba(bgra),
    })
}

/// Straight RGBA from the shell's BGRA: no alpha anywhere means opaque, otherwise the colours are un-premultiplied.
fn straight_rgba(mut pixels: Vec<u8>) -> Vec<u8> {
    let opaque = pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = if opaque { 255 } else { u32::from(pixel[3]) };
        let straight = |channel: u8| {
            if alpha == 0 || alpha == 255 {
                channel
            } else {
                u8::try_from((u32::from(channel) * 255 / alpha).min(255)).unwrap_or(255)
            }
        };
        let (blue, green, red) = (straight(pixel[0]), straight(pixel[1]), straight(pixel[2]));
        *pixel = [red, green, blue, u8::try_from(alpha).unwrap_or(255)];
    }
    pixels
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU32, Ordering},
    };

    use image::{
        Delay, Frame, Rgba, RgbaImage,
        codecs::gif::{GifEncoder, Repeat},
    };

    use super::*;

    /// A scratch folder under the system temp folder that is removed when it drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "sucrose-platform-thumb-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("the scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn gif_file(folder: &Path) -> PathBuf {
        let path = folder.join("sample.gif");
        let mut bytes = Vec::new();
        {
            let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
            encoder.set_repeat(Repeat::Infinite).expect("repeat");
            for index in 0..2_u8 {
                let image = RgbaImage::from_pixel(96, 64, Rgba([index * 120, 80, 200, 255]));
                encoder
                    .encode_frame(Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(100, 1)))
                    .expect("frame");
            }
        }
        fs::write(&path, bytes).expect("the gif");
        path
    }

    #[test]
    fn shell_thumbnail_of_a_gif_is_an_rgba_picture() {
        let scratch = Scratch::new();
        let path = gif_file(&scratch.0);

        let picture = shell_thumbnail(&path, 1024).expect("the shell gives a thumbnail of a GIF");

        assert!(picture.width > 0 && picture.height > 0);
        assert!(
            picture.width <= 1024 && picture.height <= 1024,
            "{}x{}",
            picture.width,
            picture.height
        );
        assert_eq!(picture.rgba.len(), picture.width as usize * picture.height as usize * 4);
    }

    #[test]
    fn shell_thumbnail_of_a_missing_file_is_an_error_that_names_no_path() {
        let scratch = Scratch::new();
        let missing = scratch.0.join("never-made-this-file-name.gif");

        let error = shell_thumbnail(&missing, 1024).expect_err("a missing file has no thumbnail");

        let text = error.to_string();
        assert!(!text.contains("never-made-this-file-name"), "{text}");
        assert!(!text.contains(&scratch.0.to_string_lossy().into_owned()), "{text}");
    }

    #[test]
    fn shell_thumbnail_straight_rgba_handles_opaque_and_premultiplied_pixels() {
        // No alpha anywhere: opaque, colours kept, BGRA turned into RGBA.
        assert_eq!(straight_rgba(vec![1, 2, 3, 0]), vec![3, 2, 1, 255]);
        // Half alpha: the premultiplied colours are scaled back up.
        assert_eq!(
            straight_rgba(vec![50, 100, 20, 128, 0, 0, 0, 0]),
            vec![39, 199, 99, 128, 0, 0, 0, 0]
        );
    }
}

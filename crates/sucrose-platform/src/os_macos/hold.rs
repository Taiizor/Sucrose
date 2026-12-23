//! The held frame of a Heavy pause (D-044): a copy of the picture the window server shows for the surface's own window,
//! in a second borderless window right above it.
//!
//! The copy comes from `CGWindowListCreateImage`, which Apple has marked for removal in favour of ScreenCaptureKit
//! (06-CONTEXT D-52 item 6), so it is looked up at run time: without it, or when it gives a black picture, nothing is
//! held and the wallpaper stays at the Light pause. Only the number of the surface's own window is ever passed to it,
//! never the screen or another application's window.
//!
//! The picture is kept once, as the contents of the window's layer: about 4 bytes per pixel of the display (some 60 MB
//! on a 5K one), freed when the frame is released. Reading it for the share takes a second copy for that moment.

use std::{ffi::c_void, mem, mem::ManuallyDrop, ptr::NonNull, sync::OnceLock};

use objc2::{MainThreadMarker, rc::Retained, rc::autoreleasepool, runtime::AnyObject};
use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
use objc2_core_foundation::{CFRetained, CFType, CGRect};
use objc2_core_graphics::{
    CGBitmapInfo, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, CGRectNull, CGWindowImageOption,
    CGWindowListOption,
};
use objc2_foundation::{NSInteger, NSRect};
use objc2_quartz_core::{CALayer, CATransaction};

use super::surface::wallpaper_window;
use crate::{
    PlatformError,
    held_frame::{KEEP_SHARE, colour_offset, share_not_black},
};

/// `CGWindowListCreateImage`: the bounds, what to list, the window the list is about, and how to draw it. The image
/// it returns is the caller's (Create rule), or null.
type CreateImage = unsafe extern "C" fn(CGRect, u32, u32, u32) -> *mut CGImage;

/// The window that shows a held picture.
#[derive(Debug)]
pub(super) struct Held {
    /// Released by `drop` inside its autorelease pool, as `layer` is.
    window: ManuallyDrop<Retained<NSWindow>>,
    /// The layer of the window's view; its contents are the picture.
    layer: ManuallyDrop<Retained<CALayer>>,
}

impl Held {
    /// The window, to move or to order it.
    pub(super) fn window(&self) -> Retained<NSWindow> {
        Retained::clone(&self.window)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            // The picture goes now, not when AppKit frees the window.
            // SAFETY: nil is what a layer without contents has.
            unsafe { self.layer.setContents(None) };
            self.window.orderOut(None);
            self.window.close();
            // SAFETY: `drop` runs once and neither field is read after this.
            unsafe {
                ManuallyDrop::drop(&mut self.window);
                ManuallyDrop::drop(&mut self.layer);
            }
        });
    }
}

/// Copies what the window `window_number` shows and returns the share of its pixels that are not black. From
/// [`KEEP_SHARE`] on the copy is also shown, in a window with the frame `frame` (Cocoa's points, at `scale` pixels per
/// point) right above that window.
pub(super) fn hold(window_number: u32, frame: NSRect, scale: f64) -> Result<(f32, Option<Held>), PlatformError> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Err(failed("AppKit runs only on the process main thread"));
    };
    autoreleasepool(|_| {
        let image = copy_window(window_number)?;
        let share = share_of(&image)?;
        if share < KEEP_SHARE {
            return Ok((share, None));
        }
        let window = wallpaper_window(mtm, frame);
        let Some(view) = window.contentView() else {
            return Err(failed("the window of the held frame has no content view"));
        };
        let layer = CALayer::new();
        let picture: &CFType = image.as_ref();
        let picture: &AnyObject = picture.as_ref();
        // SAFETY: a CGImage is one of the two things the contents of a layer can be.
        unsafe { layer.setContents(Some(picture)) };
        layer.setContentsScale(scale);
        // The layer before `wantsLayer`: the view then hosts it, and AppKit never draws over its contents.
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        raise(&window, window_number);
        window.display();
        // To the window server now: the engine lets go of its picture right after this returns.
        CATransaction::flush();
        let held = Held {
            window: ManuallyDrop::new(window),
            layer: ManuallyDrop::new(layer),
        };
        Ok((share, Some(held)))
    })
}

/// Puts the window of a held frame right above the window `below`, without activating the process.
pub(super) fn raise(window: &NSWindow, below: u32) {
    window.orderFrontRegardless();
    window.orderWindow_relativeTo(NSWindowOrderingMode::Above, below as NSInteger);
}

fn failed(message: impl Into<String>) -> PlatformError {
    PlatformError::Failed {
        context: "hold the desktop surface's picture",
        message: message.into(),
    }
}

/// The function, looked up once; `None` on a macOS that no longer has it.
fn create_image() -> Option<CreateImage> {
    static FUNCTION: OnceLock<Option<CreateImage>> = OnceLock::new();
    *FUNCTION.get_or_init(|| {
        // SAFETY: a NUL-terminated name, searched in what the process has loaded (CoreGraphics is linked).
        let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"CGWindowListCreateImage".as_ptr()) };
        if symbol.is_null() {
            return None;
        }
        // SAFETY: the symbol of this name is the function of this signature (CGWindow.h), with CGRect by value and two
        // 32 bit options around a 32 bit window number.
        Some(unsafe { mem::transmute::<*mut c_void, CreateImage>(symbol) })
    })
}

/// The picture of the window `number` as the window server has it, without any other window and without its shadow,
/// at the display's full resolution.
fn copy_window(number: u32) -> Result<CFRetained<CGImage>, PlatformError> {
    // 0 is `kCGNullWindowID`: it names no window, and no other picture than the own one may be asked for.
    if number == 0 {
        return Err(failed("the surface has no window number"));
    }
    let create = create_image().ok_or(PlatformError::Unsupported("holding a frame"))?;
    let options = CGWindowImageOption::BoundsIgnoreFraming | CGWindowImageOption::BestResolution;
    // SAFETY: a constant of CoreGraphics that is never written; it asks for the window's own bounds.
    let bounds = unsafe { CGRectNull };
    // SAFETY: plain values; the list is the one window `number`.
    let image = unsafe { create(bounds, CGWindowListOption::OptionIncludingWindow.0, number, options.0) };
    let image = NonNull::new(image).ok_or_else(|| failed("the window server gave no picture"))?;
    // SAFETY: a non-null result is an image the caller owns, released once when this is dropped.
    Ok(unsafe { CFRetained::from_raw(image) })
}

/// The share of `image` that is not black, read through its data provider.
fn share_of(image: &CGImage) -> Result<f32, PlatformError> {
    let image = Some(image);
    let (bits, component) = (CGImage::bits_per_pixel(image), CGImage::bits_per_component(image));
    if bits != 32 || component != 8 {
        return Err(failed(format!(
            "the picture has {bits} bits per pixel and {component} per channel, not 32 and 8"
        )));
    }
    let alpha = CGImage::alpha_info(image);
    let alpha_first = [
        CGImageAlphaInfo::PremultipliedFirst,
        CGImageAlphaInfo::First,
        CGImageAlphaInfo::NoneSkipFirst,
    ]
    .contains(&alpha);
    // From the bitmap info, which every macOS answers; `CGImageGetByteOrderInfo` is newer and would be imported
    // whether the OS of the deployment target has it or not.
    let order = CGImage::bitmap_info(image).0 & CGBitmapInfo::ByteOrderInfoMask.0;
    let little_endian = order == CGImageByteOrderInfo::Order32Little.0;
    let provider = CGImage::data_provider(image).ok_or_else(|| failed("the picture has no data"))?;
    // A copy, which lives only for the count below.
    let data = CGDataProvider::data(Some(&provider)).ok_or_else(|| failed("the picture cannot be read"))?;
    // SAFETY: nothing writes to this data object while the slice lives.
    let bytes = unsafe { data.as_bytes_unchecked() };
    let pixels = bytes
        .get(colour_offset(alpha_first, little_endian)..)
        .unwrap_or_default();
    Ok(share_not_black(
        pixels,
        CGImage::bytes_per_row(image),
        CGImage::width(image),
        CGImage::height(image),
    ))
}

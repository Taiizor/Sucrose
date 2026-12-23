//! The picture of a GIF or video file as Quick Look draws it (THEM-01): `QLThumbnailGenerator`, asked for a thumbnail only,
//! so never the file's icon. It runs through the Objective-C runtime, since the workspace has no crate for the framework
//! and this is its one call; the framework is loaded at the first call, not linked. Quick Look makes the picture in a process of its own and answers on a background queue; the
//! caller, a worker thread, waits at most thirty seconds.

use std::{
    ffi::CStr,
    path::Path,
    sync::{
        OnceLock,
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};

use block2::RcBlock;
use objc2::{
    msg_send,
    rc::{Allocated, Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSError, NSURL};

use crate::{PlatformError, Thumbnail, fit_within, un_premultiply};

/// The framework that holds the two classes below.
const FRAMEWORK: &CStr = c"/System/Library/Frameworks/QuickLookThumbnailing.framework/QuickLookThumbnailing";

/// How long Quick Look may take. Its first answer of a cold start can take long, above all on an Intel Mac, and giving
/// up costs the theme its cover. Nothing waits for the calling thread when the service quits.
const LIMIT: Duration = Duration::from_secs(30);

/// The most pixels a side of the picture can have, whatever the caller asks for: a bound on the memory of one thumbnail.
const MAX_SIDE: u32 = 4096;

/// `QLThumbnailGenerationRequestRepresentationTypeThumbnail`: the picture of the content, no icon and no low quality one.
const THUMBNAIL_ONLY: usize = 1 << 2;

fn failed(message: &str) -> PlatformError {
    PlatformError::Failed {
        context: "reading the Quick Look thumbnail",
        message: message.to_owned(),
    }
}

/// Loads the framework at the first thumbnail and says whether it is there. Linking it would load it into every program
/// that uses this crate, and only the service's Create path ever asks for a thumbnail.
fn framework_loaded() -> bool {
    static LOADED: OnceLock<bool> = OnceLock::new();
    *LOADED.get_or_init(|| {
        // SAFETY: a nul terminated path. Loading a framework of the system runs its own initializers only, and it is
        // never unloaded, so what it registers with the Objective-C runtime stays.
        !unsafe { libc::dlopen(FRAMEWORK.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) }.is_null()
    })
}

/// Quick Look's thumbnail of `path`, at most `max` by `max` pixels. An error never names the path.
pub(super) fn shell_thumbnail(path: &Path, max: u32) -> Result<Thumbnail, PlatformError> {
    let side = max.clamp(1, MAX_SIDE);
    autoreleasepool(|_| {
        let url = NSURL::from_file_path(path).ok_or_else(|| failed("the file has no file URL"))?;
        let (true, Some(generators), Some(requests)) = (
            framework_loaded(),
            AnyClass::get(c"QLThumbnailGenerator"),
            AnyClass::get(c"QLThumbnailGenerationRequest"),
        ) else {
            return Err(failed("Quick Look is not available"));
        };
        // SAFETY: `alloc` of an NSObject subclass, initialised right below.
        let request: Allocated<AnyObject> = unsafe { msg_send![requests, alloc] };
        let size = CGSize::new(f64::from(side), f64::from(side));
        // SAFETY: the initialiser's signature is (NSURL, CGSize, CGFloat, NSUInteger), as passed, and `url` outlives
        // the call.
        let request: Option<Retained<AnyObject>> = unsafe {
            msg_send![
                request,
                initWithFileAtURL: &*url,
                size: size,
                scale: 1.0_f64,
                representationTypes: THUMBNAIL_ONLY
            ]
        };
        // SAFETY: a class method without arguments that returns the shared generator.
        let generator: Option<Retained<AnyObject>> = unsafe { msg_send![generators, sharedGenerator] };
        let (Some(request), Some(generator)) = (request, generator) else {
            return Err(failed("Quick Look takes no request"));
        };
        let (answer, answered) = mpsc::channel();
        let handler = RcBlock::new(move |representation: *mut AnyObject, error: *mut NSError| {
            // The receiver is gone when the caller stopped waiting.
            let _ = answer.send(autoreleasepool(|_| picture_of(representation, error, side)));
        });
        // SAFETY: the generator takes the request and a block of (QLThumbnailRepresentation, NSError), which it copies
        // and calls once on a queue of its own; the block's captures (a channel's sender, a number) may go there.
        let () = unsafe {
            msg_send![
                &*generator,
                generateBestRepresentationForRequest: &*request,
                completionHandler: &*handler
            ]
        };
        answered.recv_timeout(LIMIT).unwrap_or_else(|error| {
            // SAFETY: cancels the request just made; one that already ended is ignored.
            let () = unsafe { msg_send![&*generator, cancelRequest: &*request] };
            Err(failed(match error {
                RecvTimeoutError::Timeout => "Quick Look did not answer within 30 s",
                RecvTimeoutError::Disconnected => "Quick Look dropped the request without an answer",
            }))
        })
    })
}

/// What the completion handler got, as pixels.
fn picture_of(representation: *mut AnyObject, error: *mut NSError, side: u32) -> Result<Thumbnail, PlatformError> {
    // SAFETY: Quick Look passes nil or a representation that lives for the call of the handler.
    let Some(representation) = (unsafe { representation.as_ref() }) else {
        // SAFETY: likewise nil or an error that lives for the call.
        let error = unsafe { error.as_ref() };
        let code = error.map_or(0, NSError::code);
        // The code says little without its domain, which names no file.
        let domain = error.map(|error| error.domain().to_string());
        tracing::info!(?domain, code, "Quick Look gave no thumbnail");
        return Err(PlatformError::Os {
            context: "asking Quick Look for a thumbnail",
            code: i32::try_from(code).unwrap_or(i32::MIN),
        });
    };
    // SAFETY: `-CGImage` returns the representation's image without handing it over.
    let image: *const CGImage = unsafe { msg_send![representation, CGImage] };
    // SAFETY: nil or an image that lives as long as the representation, which outlives this function.
    let image = unsafe { image.as_ref() }.ok_or_else(|| failed("the thumbnail has no picture"))?;
    pixels(image, side)
}

/// `image` drawn into an sRGB bitmap of at most `side` by `side` pixels, as straight RGBA with the top row first.
fn pixels(image: &CGImage, side: u32) -> Result<Thumbnail, PlatformError> {
    let (width, height) = fit_within(CGImage::width(Some(image)), CGImage::height(Some(image)), side)
        .ok_or_else(|| failed("the picture has no size"))?;
    let row = width as usize * 4;
    let mut rgba = vec![0_u8; row * height as usize];
    // SAFETY: a constant of CoreGraphics that is never written.
    let srgb = unsafe { kCGColorSpaceSRGB };
    let space = CGColorSpace::with_name(Some(srgb)).ok_or_else(|| failed("there is no sRGB color space"))?;
    // Red, green, blue, alpha in memory, the colors premultiplied: the layout a bitmap context can draw into.
    let layout = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // SAFETY: `rgba` is writable for `height` rows of `row` bytes; it is neither moved nor read while the context, which
    // is dropped before the buffer is read, exists.
    let context = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast(),
            width as usize,
            height as usize,
            8,
            row,
            Some(&space),
            layout,
        )
    }
    .ok_or_else(|| failed("there is no bitmap to draw into"))?;
    let area = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(f64::from(width), f64::from(height)));
    CGContext::draw_image(Some(&context), area, Some(image));
    drop(context);
    un_premultiply(&mut rgba);
    Ok(Thumbnail { width, height, rgba })
}

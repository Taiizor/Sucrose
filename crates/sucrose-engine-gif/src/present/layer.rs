//! The macOS presenter: a Core Animation layer in the engine view of the desktop surface. A black host layer gets the
//! view's size whenever the view tells of a new one, and clips one picture layer, whose contents are the frame on screen as a `CGImage`. The decoded bytes move into
//! that image, so they exist once in the process, and are freed when nothing holds the image any more. Everything here
//! runs on the process main thread, which owns the view; the notifications of the view and its window only wake the
//! surface thread.

use std::{
    ffi::c_void,
    ptr::{self, NonNull},
    sync::Arc,
};

use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{NSView, NSViewFrameDidChangeNotification, NSWindowDidChangeBackingPropertiesNotification};
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColor, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName};
use objc2_quartz_core::{CALayer, CATransaction, kCAFilterLinear, kCAGravityResize};
use sucrose_core::settings::Stretch;
use sucrose_engine::fit::layer_rect;

use super::{PresentError, Presenter};
use crate::decode::DecodedFrame;

/// What wakes the surface thread when the view or its window changed.
type Wake = Arc<dyn Fn() + Send + Sync>;

/// What NSNotificationCenter gives back for a block observer, and takes to remove it.
type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// Calls `wake` whenever `sender` posts `name`.
fn observe(name: &NSNotificationName, sender: &AnyObject, wake: &Wake) -> Observer {
    let wake = Arc::clone(wake);
    let block = RcBlock::new(move |_: NonNull<NSNotification>| wake());
    // SAFETY: `sender` is the object that posts `name`. With no queue the block runs on the posting thread, and it only
    // calls `wake`, which any thread may.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            Some(sender),
            None,
            &block,
        )
    }
}

/// The view behind a surface's native handle.
fn surface_view(handle: u64) -> Option<Retained<NSView>> {
    let view = ptr::with_exposed_provenance_mut::<NSView>(usize::try_from(handle).ok()?);
    // SAFETY: the handle is the one of a live DesktopSurface, the exposed address of the view it owns, and the renderer
    // drops the engine before the surface (null is answered with None). Called on the main thread only.
    unsafe { Retained::retain(view) }
}

/// Changes layers at once, without Core Animation's implicit animations.
fn without_animation(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

/// Frees a frame's bytes when Core Graphics lets go of their provider, on whatever thread that is. Dropping a `Vec<u8>`
/// cannot panic, so nothing unwinds into Core Graphics (T-06-94).
///
/// # Safety
/// `info` is the box [`provider_of`] made, and this is called once for it.
unsafe extern "C-unwind" fn release(info: *mut c_void, _data: NonNull<c_void>, _size: usize) {
    // SAFETY: T-06-94. `info` came from `Box::into_raw` of a `Box<Vec<u8>>`, and Core Graphics calls the release
    // callback of a provider once, so the box is dropped exactly once.
    drop(unsafe { Box::from_raw(info.cast::<Vec<u8>>()) });
}

/// A data provider that owns `pixels`: they are not copied, and are freed when the provider goes.
fn provider_of(pixels: Vec<u8>) -> Option<CFRetained<CGDataProvider>> {
    let buffer = Box::new(pixels);
    let (data, length) = (buffer.as_ptr(), buffer.len());
    let info = Box::into_raw(buffer);
    // SAFETY: T-06-94. `data` points at the `length` bytes the box behind `info` owns. Nothing else refers to that box
    // any more, so the bytes stay where they are and unchanged until `release` drops it, which has the signature and
    // the threading of CGDataProviderReleaseDataCallback.
    let provider = unsafe { CGDataProvider::with_data(info.cast(), data.cast(), length, Some(release)) };
    if provider.is_none() {
        // SAFETY: T-06-94. No provider was made, so `release` is never called for this box: it is still ours.
        drop(unsafe { Box::from_raw(info) });
    }
    provider
}

fn failed(message: impl Into<String>) -> PresentError {
    PresentError::Failed(message.into())
}

/// The frame as an image that owns its bytes: 8 bits a channel, premultiplied BGRA (alpha first in a little-endian
/// 32-bit pixel, as the decoder writes it for Direct2D too), rows without padding, sRGB.
fn image_of(frame: DecodedFrame, space: &CGColorSpace) -> Result<CFRetained<CGImage>, PresentError> {
    let (width, height) = (frame.width as usize, frame.height as usize);
    let row = width.checked_mul(4);
    let size = row.and_then(|row| row.checked_mul(height));
    let (Some(row), true) = (row, width > 0 && height > 0 && size == Some(frame.pixels.len())) else {
        return Err(failed(format!(
            "a frame of {width} x {height} pixels came with {} bytes",
            frame.pixels.len()
        )));
    };
    let provider = provider_of(frame.pixels).ok_or_else(|| failed("Core Graphics takes no frame buffer"))?;
    let layout = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    // SAFETY: T-06-94. The provider holds exactly `height` rows of `row` bytes (checked above), which is what the image
    // is told. A null decode array maps no values; the image retains the provider and the colour space.
    let image = unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            row,
            Some(space),
            layout,
            Some(&provider),
            ptr::null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    };
    image.ok_or_else(|| failed("Core Graphics makes no image of the frame"))
}

/// Draws the frames into a layer of the surface's view. It is not `Send`: it stays on the main thread.
pub struct LayerPresenter {
    view: Retained<NSView>,
    /// Black, as large as the view, and clips what it holds to it.
    host: Retained<CALayer>,
    /// Holds the frame on screen as its contents.
    picture: Retained<CALayer>,
    observers: Vec<Observer>,
    space: CFRetained<CGColorSpace>,
    stretch: Stretch,
    /// The sides of the frame the picture layer holds.
    frame_size: Option<(u32, u32)>,
    /// What the layers were last given: the view's size in points, its scale and the picture's rectangle.
    placed: Option<(CGSize, f64, CGRect)>,
}

impl std::fmt::Debug for LayerPresenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayerPresenter")
            .field("stretch", &self.stretch)
            .field("frame_size", &self.frame_size)
            .finish_non_exhaustive()
    }
}

impl LayerPresenter {
    /// Puts the layers into the view `parent` (the surface's native handle). `wake` is called when the view gets a new
    /// frame or its window new backing properties.
    ///
    /// # Errors
    /// The reason, off the process main thread or when there is no view to draw into.
    pub fn open(parent: u64, stretch: Stretch, wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        if MainThreadMarker::new().is_none() {
            return Err("Core Animation is driven from the process main thread only".to_owned());
        }
        autoreleasepool(|_| {
            let view = surface_view(parent).ok_or("there is no view to show the animation in")?;
            // SAFETY: a constant of Core Graphics that is never written.
            let srgb = unsafe { kCGColorSpaceSRGB };
            let space = CGColorSpace::with_name(Some(srgb)).ok_or("the sRGB colour space cannot be made")?;
            view.setWantsLayer(true);
            let backing = view.layer().ok_or("the view has no layer")?;
            let host = CALayer::new();
            let picture = CALayer::new();
            without_animation(|| {
                host.setBackgroundColor(Some(&CGColor::new_generic_gray(0.0, 1.0)));
                // No autoresizing mask: Core Animation would then change its frame in the transaction of the view's resize,
                // where a layer without a delegate animates the change. `place` gives it the view's size.
                host.setMasksToBounds(true);
                // SAFETY: constants of Core Animation that are never written.
                let (gravity, linear) = unsafe { (kCAGravityResize, kCAFilterLinear) };
                picture.setContentsGravity(gravity);
                picture.setMagnificationFilter(linear);
                picture.setMinificationFilter(linear);
                host.addSublayer(&picture);
                backing.addSublayer(&host);
            });
            view.setPostsFrameChangedNotifications(true);
            // SAFETY: a constant of AppKit that is never written.
            let resized = unsafe { NSViewFrameDidChangeNotification };
            let mut observers = vec![observe(resized, &view, &wake)];
            if let Some(window) = view.window() {
                // SAFETY: a constant of AppKit that is never written.
                let rescaled = unsafe { NSWindowDidChangeBackingPropertiesNotification };
                observers.push(observe(rescaled, &window, &wake));
            }
            let mut presenter = Self {
                view,
                host,
                picture,
                observers,
                space,
                stretch,
                frame_size: None,
                placed: None,
            };
            without_animation(|| presenter.place());
            Ok(presenter)
        })
    }

    /// Gives the layers the view's size and scale, and the picture the rectangle of the stretch mode (`layer_rect`).
    /// Without a frame the picture layer covers the view. Changes nothing when all of it is as before.
    fn place(&mut self) {
        let bounds = self.view.bounds();
        let view = bounds.size;
        if view.width <= 0.0 || view.height <= 0.0 {
            return;
        }
        let scale = self.view.convertRectToBacking(bounds).size.width / view.width;
        let rect = self.frame_size.map_or_else(
            || CGRect::new(CGPoint::new(0.0, 0.0), view),
            |frame| {
                let [left, top, right, bottom] =
                    layer_rect(self.stretch, frame, (view.width, view.height), scale).map(f64::from);
                // A layer counts from its bottom; the rectangle is centred, so both ways give the same.
                CGRect::new(
                    CGPoint::new(left, view.height - bottom),
                    CGSize::new(right - left, bottom - top),
                )
            },
        );
        if self.placed == Some((view, scale, rect)) {
            return;
        }
        self.placed = Some((view, scale, rect));
        self.host.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), view));
        self.host.setContentsScale(scale);
        self.picture.setContentsScale(scale);
        self.picture.setFrame(rect);
        tracing::debug!(
            stretch = ?self.stretch,
            frame = ?self.frame_size,
            view_points = ?(view.width, view.height),
            scale,
            layer = ?(rect.origin.x, rect.origin.y, rect.size.width, rect.size.height),
            "gif layer placed"
        );
    }
}

impl Presenter for LayerPresenter {
    fn present(&mut self, frame: DecodedFrame) -> Result<(), PresentError> {
        autoreleasepool(|_| {
            let size = (frame.width, frame.height);
            let image = image_of(frame, &self.space)?;
            self.frame_size = Some(size);
            without_animation(|| {
                let contents: &CFType = image.as_ref();
                let contents: &AnyObject = contents.as_ref();
                // SAFETY: T-06-94. A CGImage is one of the two things the contents of a layer can be; the layer retains
                // it, and with it its bytes, until the next frame replaces it.
                unsafe { self.picture.setContents(Some(contents)) };
                self.place();
            });
            Ok(())
        })
    }

    /// The view says its own size, so the arguments are not needed: the picture is placed in the view as it is now.
    fn resize(&mut self, _width: u32, _height: u32) {
        autoreleasepool(|_| without_animation(|| self.place()));
    }

    fn set_stretch(&mut self, stretch: Stretch) {
        self.stretch = stretch;
        autoreleasepool(|_| without_animation(|| self.place()));
    }

    /// The view's bounds in backing pixels: a 2x display gets twice the pixels, and a Span part the size of the whole
    /// picture, which its view has.
    fn draw_size(&self) -> Option<(u32, u32)> {
        autoreleasepool(|_| {
            let bounds = self.view.bounds();
            if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
                return None;
            }
            let size = self.view.convertRectToBacking(bounds).size;
            // A float cast saturates, and view sizes are far inside the range of u32.
            let pixels = |length: f64| length.round().max(1.0) as u32;
            Some((pixels(size.width), pixels(size.height)))
        })
    }

    fn name(&self) -> &'static str {
        "Core Animation"
    }
}

impl Drop for LayerPresenter {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            for observer in self.observers.drain(..) {
                // SAFETY: the token is the one `addObserverForName:object:queue:usingBlock:` gave.
                unsafe { NSNotificationCenter::defaultCenter().removeObserver((*observer).as_ref()) };
            }
            without_animation(|| {
                // SAFETY: nil is what a layer without contents has.
                unsafe { self.picture.setContents(None) };
                self.host.removeFromSuperlayer();
            });
        });
    }
}

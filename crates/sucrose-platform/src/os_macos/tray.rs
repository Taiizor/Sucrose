//! The menu bar icon of the service on macOS (D-31, D-32): the Brand kit's template image, 18 points high, which macOS
//! tints for a light, dark or pressed menu bar, and the same menu as on Windows ([`MenuBook`]). Either mouse button opens
//! the menu and there is no double-click action. macOS mirrors native menus by the system language.
//!
//! The menu belongs to the status item, so AppKit opens it: on either button, from the keyboard and on VoiceOver's press,
//! whatever size the button has. tray-icon would instead lay a view of its own over the button and give the item a menu
//! only while a click of that view opens it, so that view is taken off.

use std::{cell::RefCell, mem::ManuallyDrop, sync::Arc};

use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{NSAccessibility, NSMenu, NSStatusBarButton};
use objc2_foundation::{NSSize, NSString};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent, menu::ContextMenu};

use crate::{
    PlatformError, TrayAction, TrayEntry, TrayImages,
    menu_book::{self, MenuBook},
};

/// How high the icon is drawn in the menu bar, in points (06-UI-SPEC, Menu bar icon).
const ICON_HEIGHT: f64 = 18.0;

/// The name VoiceOver reads for the item, which shows a picture only: the product's name, the same in every language.
const ACCESSIBLE_NAME: &str = "Sucrose";

/// The class of the view tray-icon 0.26.1 lays over the button to take the clicks itself.
const CLICK_VIEW_CLASS: &str = "TaoTrayTarget";

thread_local! {
    /// The menu of the icon that exists now; only the main thread's copy is used.
    static SHOWN_MENU: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
}

/// Closes the icon's menu when it is open; `true` when there is an icon with a menu. An open menu holds the message loop:
/// it runs inside the press that opened it, and the loop ends only after that.
pub(super) fn close_menu() -> bool {
    let menu = SHOWN_MENU.with_borrow(Clone::clone);
    if let Some(menu) = &menu {
        menu.cancelTrackingWithoutAnimation();
    }
    menu.is_some()
}

/// What happens to the icon itself is not wanted. The view that reports it is taken off the button, and tray-icon still
/// gets a handler: without one it keeps every event in a channel nothing reads.
fn ignore_icon_events(_event: TrayIconEvent) {}

fn failed(message: impl Into<String>) -> PlatformError {
    PlatformError::Failed {
        context: "tray icon",
        message: message.into(),
    }
}

/// The pixels of the PNG file `png`.
fn template_icon(png: &[u8]) -> Result<Icon, PlatformError> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|error| failed(error.to_string()))?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Icon::from_rgba(image.into_raw(), width, height).map_err(|error| failed(error.to_string()))
}

/// The service's menu bar icon. Dropping it removes the item from the menu bar.
pub struct Tray {
    /// Removes its status item when it drops. Like the menu it is not `Send`, so that happens on the main thread.
    icon: ManuallyDrop<TrayIcon>,
    /// The menu the item shows and the item of every action.
    menu: ManuallyDrop<MenuBook>,
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tray").finish_non_exhaustive()
    }
}

impl Tray {
    /// Shows the icon in the menu bar, dimmed while `paused`, with the tooltip and a menu of `entries`. Choosing an item
    /// calls `on_action` on the main thread, so it must only hand the action over (for example to a channel). Call it
    /// while the loop runs: AppKit places an item made before that badly beside a fullscreen application.
    ///
    /// # Errors
    /// Off the main thread, when the template image cannot be read and when AppKit gives no status item.
    pub fn new(
        images: TrayImages,
        paused: bool,
        tooltip: &str,
        entries: &[TrayEntry],
        on_action: impl Fn(TrayAction) + Send + Sync + 'static,
    ) -> Result<Self, PlatformError> {
        // muda panics off the main thread, so the check comes before the first menu.
        if MainThreadMarker::new().is_none() {
            return Err(failed("the menu bar runs only on the process main thread"));
        }
        // AppKit hands the status item over autoreleased. Without a pool of its own it could outlive the icon.
        autoreleasepool(|_| {
            let icon = template_icon(images.template_png)?;
            let mut menu = MenuBook::new();
            menu.apply(entries)?;
            menu_book::install_handlers(ignore_icon_events);
            let tray = TrayIconBuilder::new()
                .with_icon_templated(icon)
                .build()
                .map_err(|error| failed(error.to_string()))?;
            menu_book::wire(tray.id().clone(), &menu, Arc::new(on_action));
            let tray = Self {
                icon: ManuallyDrop::new(tray),
                menu: ManuallyDrop::new(menu),
            };
            tray.give_menu()?;
            tray.size_image();
            tray.set_tooltip(tooltip);
            tray.set_paused(paused);
            Ok(tray)
        })
    }

    /// Gives the menu to the status item for good and takes tray-icon's click view off the button.
    fn give_menu(&self) -> Result<(), PlatformError> {
        let (Some(item), Some(button)) = (self.icon.ns_status_item(), self.button()) else {
            return Err(failed("AppKit gives no status item"));
        };
        let views = button.subviews();
        for index in 0..views.count() {
            let view = views.objectAtIndex(index);
            if view.class().name().to_bytes() == CLICK_VIEW_CLASS.as_bytes() {
                view.removeFromSuperview();
            }
        }
        // SAFETY: muda's `ns_menu` is the `NSMenu` of the book's menu, which is alive here; it is retained.
        let menu = unsafe { Retained::retain(self.menu.menu.ns_menu().cast::<NSMenu>()) };
        let menu = menu.ok_or_else(|| failed("the menu has no native form"))?;
        // The book changes this one menu in place for as long as the icon lives.
        item.setMenu(Some(&menu));
        SHOWN_MENU.set(Some(menu));
        button.setAccessibilityLabel(Some(&NSString::from_str(ACCESSIBLE_NAME)));
        Ok(())
    }

    /// The button of the status item, which draws the icon.
    fn button(&self) -> Option<Retained<NSStatusBarButton>> {
        let mtm = MainThreadMarker::new()?;
        self.icon.ns_status_item()?.button(mtm)
    }

    /// Draws the image [`ICON_HEIGHT`] points high; its pixels stay, so a Retina menu bar draws it sharp.
    fn size_image(&self) {
        let Some(button) = self.button() else {
            tracing::warn!("the status item has no button");
            return;
        };
        let Some(image) = button.image() else {
            tracing::warn!("the status item has no image");
            return;
        };
        let size = image.size();
        if size.height > 0.0 {
            image.setSize(NSSize::new(size.width * ICON_HEIGHT / size.height, ICON_HEIGHT));
            // Set again, so that the button lays itself out for the new size.
            button.setImage(Some(&image));
        }
    }

    /// Puts the menu in step with `entries`, as on Windows: texts and enabled flags change in place, another sequence
    /// fills the same menu again, and an action keeps its item. Must run on the main thread.
    pub fn apply(&mut self, entries: &[TrayEntry]) -> Result<(), PlatformError> {
        let outcome = self.menu.apply(entries);
        if !matches!(outcome, Ok(false)) {
            // Also after a failure: the handler answers for what the menu holds, whatever that is.
            menu_book::rewire(self.icon.id(), &self.menu);
        }
        outcome.map(|_| ())
    }

    /// Draws the icon dimmed while `paused`, as macOS draws an item that is off; it still opens the menu. It stands for
    /// the grey icon of Windows (06-UI-SPEC, Color).
    pub fn set_paused(&self, paused: bool) {
        if let Some(button) = self.button() {
            button.setAppearsDisabled(paused);
        }
    }

    /// Replaces the tooltip. macOS keeps it whole.
    pub fn set_tooltip(&self, tooltip: &str) {
        if let Err(error) = self.icon.set_tooltip(Some(tooltip)) {
            tracing::warn!(%error, "cannot update the tray tooltip");
        }
    }

    /// Does nothing: macOS mirrors a native menu by the system language, not by the language of an application.
    pub fn set_rtl(&self, _rtl: bool) {}
}

impl Drop for Tray {
    fn drop(&mut self) {
        menu_book::unwire(self.icon.id());
        SHOWN_MENU.set(None);
        autoreleasepool(|_| {
            // SAFETY: this is the only drop of the two fields, and nothing reads them after it.
            unsafe {
                ManuallyDrop::drop(&mut self.icon);
                ManuallyDrop::drop(&mut self.menu);
            }
        });
    }
}

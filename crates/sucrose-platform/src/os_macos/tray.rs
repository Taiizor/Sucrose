//! The menu bar icon of the service on macOS (D-31, D-32): the Brand kit's template image, 18 points high, which macOS
//! tints for a light, dark or pressed menu bar, and the same menu as on Windows ([`MenuBook`]). Either mouse button opens
//! the menu and there is no double-click action. macOS mirrors native menus by the system language.

use std::sync::Arc;

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::NSStatusBarButton;
use objc2_foundation::NSSize;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::{
    PlatformError, TrayAction, TrayEntry, TrayImages,
    menu_book::{self, MenuBook},
};

/// How high the icon is drawn in the menu bar, in points (06-UI-SPEC, Menu bar icon).
const ICON_HEIGHT: f64 = 18.0;

/// What happens to the icon itself is not wanted: either button opens the menu. tray-icon needs a handler all the same,
/// without one it keeps every event, each move of the pointer over the icon included, in a channel nothing reads.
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
    icon: TrayIcon,
    /// The menu the item shows and the item of every action.
    menu: MenuBook,
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tray").finish_non_exhaustive()
    }
}

impl Tray {
    /// Shows the icon in the menu bar, dimmed while `paused`, with the tooltip and a menu of `entries`. Choosing an item
    /// calls `on_action` on the main thread, so it must only hand the action over (for example to a channel).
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
        let icon = template_icon(images.template_png)?;
        let mut menu = MenuBook::new();
        menu.apply(entries)?;
        menu_book::install_handlers(ignore_icon_events);
        let tray = TrayIconBuilder::new()
            // The item shows the menu the book keeps changing: both are handles to the same menu.
            .with_menu(Box::new(menu.menu.clone()))
            .with_menu_on_left_click(true)
            .with_menu_on_right_click(true)
            .with_icon_templated(icon)
            .build()
            .map_err(|error| failed(error.to_string()))?;
        menu_book::wire(tray.id().clone(), &menu, Arc::new(on_action));
        let tray = Self { icon: tray, menu };
        tray.size_image();
        // After the size: this also fits the view tray-icon lays over the button for the clicks to the new frame.
        tray.set_tooltip(tooltip);
        tray.set_paused(paused);
        Ok(tray)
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
    }
}

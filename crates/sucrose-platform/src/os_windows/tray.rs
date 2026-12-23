//! The notification-area icon of the service: a tooltip and a menu the service builds from its state (TRAY-01, TRAY-02, D-14).

use std::sync::Arc;

use tray_icon::{
    Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{ContextMenu, Menu},
};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
        WindowsAndMessaging::{
            CreateIconFromResourceEx, GWL_EXSTYLE, GetWindowLongW, HMENU, LR_DEFAULTCOLOR, SM_CXSMICON,
            SetMenuDefaultItem, SetWindowLongW, WS_EX_LAYOUTRTL,
        },
    },
};

use super::os_error;
use crate::{
    PlatformError, TrayAction, TrayEntry, TrayImages, icon,
    menu_book::{self, MenuBook},
};

/// The icon resource format version `CreateIconFromResourceEx` expects.
const ICON_RESOURCE_VERSION: u32 = 0x0003_0000;

/// What happens to the icon itself: the legacy tray opens the app on a left double-click.
fn on_icon_event(event: TrayIconEvent) {
    if let TrayIconEvent::DoubleClick {
        id,
        button: MouseButton::Left,
        ..
    } = event
        && let Some(on_action) = menu_book::callback_of(&id)
    {
        on_action(TrayAction::Open);
    }
}

/// The service's tray icon. Dropping it removes the icon.
pub struct Tray {
    icon: TrayIcon,
    /// The menu the icon shows and the item of every action.
    menu: MenuBook,
    /// The icons [`Tray::set_paused`] chooses from.
    images: TrayImages,
}

/// Makes the Open item of `entries`, the rows `menu` was just filled with, the menu's default item: Windows draws it
/// bold, the sign for what a double-click on the icon does (the focal point of the tray menu in the UI-SPEC). A menu
/// without an Open item has no default item. A failure costs the bold text only and is logged.
fn mark_default(menu: &Menu, entries: &[TrayEntry]) {
    let open = entries.iter().position(|entry| {
        matches!(
            entry,
            TrayEntry::Item {
                action: TrayAction::Open,
                ..
            }
        )
    });
    let Some(position) = open.and_then(|position| u32::try_from(position).ok()) else {
        return;
    };
    let popup = HMENU(menu.hpopupmenu() as _);
    // SAFETY: `popup` is the popup menu of `menu`, which is alive here and only used on this thread; the call takes a
    // row position (the 1 says so) and no pointer.
    if let Err(error) = unsafe { SetMenuDefaultItem(popup, position, 1) } {
        tracing::warn!(%error, "cannot make Open the default item of the tray menu");
    }
}

/// Puts `book` in step with `entries` and marks the default item of a menu that was filled again: its rows are new, so
/// none of them is marked. A new text or flag leaves the mark alone. `true` when the sequence changed.
fn apply_marked(book: &mut MenuBook, entries: &[TrayEntry]) -> Result<bool, PlatformError> {
    let arranged = book.apply(entries)?;
    if arranged {
        mark_default(&book.menu, entries);
    }
    Ok(arranged)
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tray").finish_non_exhaustive()
    }
}

/// The ICO file the icon shows: the grey one while a performance rule pauses or closes the wallpaper.
fn ico_of(images: &TrayImages, paused: bool) -> &'static [u8] {
    if paused { images.ico_paused } else { images.ico }
}

/// An HICON for the small-icon size of this session, built from the best entry of the ICO file `ico`.
fn load_icon(ico: &[u8]) -> Result<Icon, PlatformError> {
    // SAFETY: no arguments; reads the system DPI.
    let dpi = unsafe { GetDpiForSystem() };
    // SAFETY: plain integer arguments.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
    let size = if size > 0 { size } else { 16 };
    let entry = icon::pick_ico_entry(ico, size.unsigned_abs()).ok_or(PlatformError::Failed {
        context: "tray icon",
        message: "the icon file has no usable image".to_owned(),
    })?;
    // SAFETY: `entry` is a valid slice that outlives the call; the function copies what it needs.
    let handle = unsafe { CreateIconFromResourceEx(entry, true, ICON_RESOURCE_VERSION, size, size, LR_DEFAULTCOLOR) }
        .map_err(|e| os_error("CreateIconFromResourceEx", &e))?;
    // tray-icon owns the handle from here on and destroys it when the icon is dropped, so it is not destroyed here.
    Ok(Icon::from_handle(handle.0 as isize))
}

/// `style`, an extended window style, with `WS_EX_LAYOUTRTL` set when `rtl` and cleared otherwise; the other bits are kept.
fn with_layout_rtl(style: u32, rtl: bool) -> u32 {
    if rtl {
        style | WS_EX_LAYOUTRTL.0
    } else {
        style & !WS_EX_LAYOUTRTL.0
    }
}

impl Tray {
    /// Shows the tray icon, grey while `paused`, with the tooltip and a menu of `entries`. Choosing an item, or a left
    /// double-click on the icon (Open), calls `on_action` on the thread that pumps the message loop, so it must only hand
    /// the action over (for example to a channel). Must run on that thread.
    pub fn new(
        images: TrayImages,
        paused: bool,
        tooltip: &str,
        entries: &[TrayEntry],
        on_action: impl Fn(TrayAction) + Send + Sync + 'static,
    ) -> Result<Self, PlatformError> {
        let icon = load_icon(ico_of(&images, paused))?;
        let mut menu = MenuBook::new();
        apply_marked(&mut menu, entries)?;
        menu_book::install_handlers(on_icon_event);
        let tray = TrayIconBuilder::new()
            // The icon shows the menu the book keeps changing: both are handles to the same menu.
            .with_menu(Box::new(menu.menu.clone()))
            // A left click does nothing and a double-click opens; the menu is on the right button.
            .with_menu_on_left_click(false)
            .with_icon(icon)
            .with_tooltip(icon::truncate_tooltip(tooltip))
            .build()
            .map_err(|e| PlatformError::Failed {
                context: "tray icon",
                message: e.to_string(),
            })?;
        menu_book::wire(tray.id().clone(), &menu, Arc::new(on_action));
        Ok(Self {
            icon: tray,
            menu,
            images,
        })
    }

    /// Puts the menu in step with `entries`. When only texts or enabled flags differ from what is shown, the items
    /// change in place; when the sequence of actions or separators differs, the same menu is filled again in the new
    /// order. Either way an action keeps its item, so a click that was on its way before the change still reaches an
    /// action that is still in the menu. Must run on the thread that pumps the message loop.
    pub fn apply(&mut self, entries: &[TrayEntry]) -> Result<(), PlatformError> {
        let outcome = apply_marked(&mut self.menu, entries);
        if !matches!(outcome, Ok(false)) {
            // Also after a failure: the handler answers for what the menu holds, whatever that is.
            menu_book::rewire(self.icon.id(), &self.menu);
        }
        outcome.map(|_| ())
    }

    /// Shows the grey icon while `paused`, the icon of a playing wallpaper otherwise; a file that cannot be read leaves
    /// the icon as it was and is logged.
    pub fn set_paused(&self, paused: bool) {
        match load_icon(ico_of(&self.images, paused)) {
            Ok(icon) => {
                if let Err(error) = self.icon.set_icon(Some(icon)) {
                    tracing::warn!(%error, "cannot update the tray icon");
                }
            }
            Err(error) => tracing::warn!(%error, "cannot load the tray icon"),
        }
    }

    /// Mirrors the menu for a right-to-left language (D-23): sets `WS_EX_LAYOUTRTL` on the tray's own window, the owner of the
    /// menu, or clears it. Whether Windows then opens the muda menu mirrored is checked by hand (05-RESEARCH A4); a menu that
    /// stays left-aligned is a limitation, not something this faked. Must run on the thread that pumps the message loop.
    pub fn set_rtl(&self, rtl: bool) {
        let hwnd = HWND(self.icon.window_handle() as _);
        // SAFETY: `hwnd` is the window of `self.icon`, which lives as long as `self` and belongs to this thread; the calls
        // take the handle and a 32-bit style (extended styles fit in 32 bits, so the 32-bit calls are right on every
        // pointer width) and no pointer.
        unsafe {
            let style = u32::from_ne_bytes(GetWindowLongW(hwnd, GWL_EXSTYLE).to_ne_bytes());
            let wanted = with_layout_rtl(style, rtl);
            if wanted != style {
                SetWindowLongW(hwnd, GWL_EXSTYLE, i32::from_ne_bytes(wanted.to_ne_bytes()));
            }
        }
    }

    /// Replaces the tooltip, cut to what the notification area keeps (127 UTF-16 units).
    pub fn set_tooltip(&self, tooltip: &str) {
        if let Err(error) = self.icon.set_tooltip(Some(icon::truncate_tooltip(tooltip))) {
            tracing::warn!(%error, "cannot update the tray tooltip");
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        menu_book::unwire(self.icon.id());
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        GMDI_USEDISABLED, GetMenuDefaultItem, GetMenuItemCount, GetMenuItemID,
    };

    use tray_icon::menu::MenuItem;

    use super::*;
    use crate::menu_book::tests::{item, submenu_at, submenu_texts, two_themes};

    /// The menu while a wallpaper runs, as the service builds it.
    fn running() -> Vec<TrayEntry> {
        vec![
            item(TrayAction::Open, "Open Sucrose"),
            TrayEntry::Separator,
            item(TrayAction::CloseWallpapers, "Close Wallpaper"),
            item(TrayAction::ReloadWallpapers, "Reload Wallpaper"),
            TrayEntry::Separator,
            item(TrayAction::Settings, "Settings"),
            item(TrayAction::ReportIssue, "Report Issue"),
            TrayEntry::Separator,
            item(TrayAction::Exit, "Exit"),
        ]
    }

    /// The menu while none runs and a theme can start.
    fn idle() -> Vec<TrayEntry> {
        vec![
            item(TrayAction::Open, "Open Sucrose"),
            TrayEntry::Separator,
            item(TrayAction::OpenWallpaper, "Open Wallpaper"),
            TrayEntry::Separator,
            item(TrayAction::Settings, "Settings"),
            item(TrayAction::ReportIssue, "Report Issue"),
            TrayEntry::Separator,
            item(TrayAction::Exit, "Exit"),
        ]
    }

    fn popup(book: &MenuBook) -> HMENU {
        HMENU(book.menu.hpopupmenu() as _)
    }

    /// How many rows the native menu has.
    fn rows(book: &MenuBook) -> i32 {
        // SAFETY: the handle is the popup menu of `book.menu`, which lives as long as the book.
        unsafe { GetMenuItemCount(Some(popup(book))) }
    }

    /// The command id Windows reports a click on the row `position` of the native menu with.
    fn command(book: &MenuBook, position: usize) -> u32 {
        let position = i32::try_from(position).expect("a menu has few rows");
        // SAFETY: as in `rows`; a position past the end gives u32::MAX and no error.
        unsafe { GetMenuItemID(popup(book), position) }
    }

    /// The command id of the row of each action in `entries`, the menu `book` shows.
    fn commands(book: &MenuBook, entries: &[TrayEntry]) -> Vec<(TrayAction, u32)> {
        entries
            .iter()
            .enumerate()
            .filter_map(|(position, entry)| match entry {
                TrayEntry::Item { action, .. } => Some((*action, command(book, position))),
                TrayEntry::Separator | TrayEntry::Submenu { .. } => None,
            })
            .collect()
    }

    /// The row Windows draws bold as the menu's default item, `None` when the menu has none. A disabled row counts.
    fn default_row(book: &MenuBook) -> Option<u32> {
        // SAFETY: as in `rows`; the 1 asks for a row position.
        let row = unsafe { GetMenuDefaultItem(popup(book), 1, GMDI_USEDISABLED) };
        (row != u32::MAX).then_some(row)
    }

    fn of(pairs: &[(TrayAction, u32)], action: TrayAction) -> Option<u32> {
        pairs.iter().find(|(known, _)| *known == action).map(|(_, id)| *id)
    }

    fn wired_actions(book: &MenuBook) -> Vec<TrayAction> {
        book.wired().into_iter().map(|(_, action)| action).collect()
    }

    /// What the menu holds in order: the text of an item, `None` for a separator.
    fn texts(book: &MenuBook) -> Vec<Option<String>> {
        book.menu
            .items()
            .iter()
            .map(|kind| kind.as_menuitem().map(MenuItem::text))
            .collect()
    }

    fn expected(entries: &[TrayEntry]) -> Vec<Option<String>> {
        entries
            .iter()
            .map(|entry| match entry {
                TrayEntry::Item { text, .. } | TrayEntry::Submenu { text, .. } => Some(text.clone()),
                TrayEntry::Separator => None,
            })
            .collect()
    }

    #[test]
    fn an_action_that_stays_in_the_menu_keeps_its_command_when_the_items_change() {
        let mut book = MenuBook::new();
        assert!(book.apply(&running()).expect("the menu is filled"), "a new sequence");
        let before = commands(&book, &running());
        let wired_before = book.wired();
        assert_eq!(rows(&book), 9);
        assert_eq!(texts(&book), expected(&running()));

        // The wallpaper closed while the menu was open: Close and Reload leave, Open Wallpaper comes.
        assert!(book.apply(&idle()).expect("the menu is filled again"));

        let after = commands(&book, &idle());
        assert_eq!(rows(&book), 8, "no row of the old sequence is left behind");
        assert_eq!(texts(&book), expected(&idle()));
        for action in [
            TrayAction::Open,
            TrayAction::Settings,
            TrayAction::ReportIssue,
            TrayAction::Exit,
        ] {
            assert!(of(&before, action).is_some_and(|id| id != 0 && id != u32::MAX));
            assert_eq!(
                of(&after, action),
                of(&before, action),
                "a click on {action:?} that was on its way still names its row"
            );
        }
        let wired = book.wired();
        for (id, action) in &wired {
            if *action != TrayAction::OpenWallpaper {
                assert!(wired_before.contains(&(id.clone(), *action)), "{action:?} keeps its id");
            }
        }
        assert_eq!(
            wired_actions(&book),
            [
                TrayAction::Open,
                TrayAction::Settings,
                TrayAction::ReportIssue,
                TrayAction::Exit,
                TrayAction::OpenWallpaper
            ],
            "only what the menu holds is answered for: a click on Close or Reload that was on its way does nothing"
        );
        let open_wallpaper = of(&after, TrayAction::OpenWallpaper).expect("the row exists");
        assert!(
            before.iter().all(|(_, id)| *id != open_wallpaper),
            "a new action gets a command of its own"
        );

        // The wallpaper is back: Close and Reload return with the commands they had.
        assert!(book.apply(&running()).expect("the menu is filled again"));
        assert_eq!(commands(&book, &running()), before);
        assert_eq!(rows(&book), 9);
        assert_eq!(
            book.wired().len(),
            wired_before.len(),
            "Open Wallpaper is not answered for any more"
        );
        assert!(wired_before.iter().all(|pair| book.wired().contains(pair)));
    }

    #[test]
    fn a_new_text_or_flag_changes_the_item_in_place() {
        let mut book = MenuBook::new();
        book.apply(&running()).expect("the menu is filled");
        let before = commands(&book, &running());
        let mut paused = running();
        paused[2] = TrayEntry::Item {
            action: TrayAction::CloseWallpapers,
            text: "Close Wallpaper (Paused)".to_owned(),
            enabled: false,
        };

        assert!(!book.apply(&paused).expect("the item changes"), "the same sequence");

        assert_eq!(texts(&book), expected(&paused));
        assert_eq!(commands(&book, &paused), before);
        let close = book.menu.items()[2].as_menuitem().cloned().expect("an item");
        assert!(!close.is_enabled());

        // An item that is out of the menu takes its new text and flag with it when it comes back.
        book.apply(&idle()).expect("the menu is filled again");
        book.apply(&running()).expect("the menu is filled again");
        assert_eq!(texts(&book), expected(&running()));
        let close = book.menu.items()[2].as_menuitem().cloned().expect("an item");
        assert!(close.is_enabled());
    }

    /// The menu while one theme runs: the same Customize is a direct item.
    fn one_theme() -> Vec<TrayEntry> {
        vec![
            item(TrayAction::Open, "Open Sucrose"),
            TrayEntry::Separator,
            item(TrayAction::CloseWallpapers, "Close Wallpaper"),
            item(TrayAction::Customize(0), "Customize Wallpaper"),
            TrayEntry::Separator,
            item(TrayAction::Exit, "Exit"),
        ]
    }

    #[test]
    fn a_submenu_holds_one_item_per_entry_and_its_items_are_answered_for() {
        let mut book = MenuBook::new();

        assert!(book.apply(&two_themes()).expect("the menu is filled"));

        assert_eq!(rows(&book), 6);
        let customize = submenu_at(&book, 3);
        assert_eq!(customize.text(), "Customize Wallpaper");
        assert_eq!(submenu_texts(&customize), ["Monitor 1: a", "Monitor 9: b"]);
        assert_eq!(
            wired_actions(&book),
            [
                TrayAction::Open,
                TrayAction::CloseWallpapers,
                TrayAction::Customize(0),
                TrayAction::Customize(1),
                TrayAction::Exit
            ],
            "a click on an item of the submenu reaches its action"
        );
    }

    #[test]
    fn a_submenu_turns_into_a_direct_item_and_back_without_leaving_a_row_behind() {
        let mut book = MenuBook::new();
        book.apply(&two_themes()).expect("the menu is filled");

        assert!(book.apply(&one_theme()).expect("the menu is filled again"));

        assert_eq!(rows(&book), 6);
        assert_eq!(
            wired_actions(&book),
            [
                TrayAction::Open,
                TrayAction::CloseWallpapers,
                TrayAction::Customize(0),
                TrayAction::Exit
            ],
            "the entry of the monitor that left the submenu is not answered for any more"
        );
        assert_eq!(texts(&book)[3].as_deref(), Some("Customize Wallpaper"));

        assert!(book.apply(&two_themes()).expect("the menu is filled again"));
        assert_eq!(submenu_texts(&submenu_at(&book, 3)), ["Monitor 1: a", "Monitor 9: b"]);
        assert_eq!(wired_actions(&book).len(), 5);
    }

    #[test]
    fn a_paused_tray_takes_the_grey_icon_file() {
        let images = TrayImages {
            ico: b"color",
            ico_paused: b"grey",
            template_png: b"template",
        };

        assert_eq!(ico_of(&images, false), b"color");
        assert_eq!(ico_of(&images, true), b"grey");
    }

    #[test]
    fn the_layout_flag_is_set_and_cleared_and_every_other_style_bit_is_kept() {
        let other = 0x0800_0008_u32;
        let mirrored = with_layout_rtl(other, true);

        assert_eq!(mirrored, other | WS_EX_LAYOUTRTL.0);
        assert_eq!(
            with_layout_rtl(mirrored, true),
            mirrored,
            "setting twice changes nothing"
        );
        assert_eq!(with_layout_rtl(mirrored, false), other);
        assert_eq!(with_layout_rtl(other, false), other);
    }

    #[test]
    fn open_is_the_default_item_of_the_menu_and_a_menu_without_it_has_none() {
        let mut book = MenuBook::new();
        assert_eq!(default_row(&book), None, "an empty menu has no default item");
        let small = vec![
            item(TrayAction::Open, "Open Sucrose"),
            TrayEntry::Separator,
            item(TrayAction::Settings, "Settings"),
            item(TrayAction::Exit, "Exit"),
        ];

        apply_marked(&mut book, &small).expect("the menu is filled");
        assert_eq!(default_row(&book), Some(0), "Open is drawn bold");

        // The Portal is open: Open is disabled and gets another text in place. It stays the default item.
        let mut portal_open = small.clone();
        portal_open[0] = TrayEntry::Item {
            action: TrayAction::Open,
            text: "Open Sucrose (running)".to_owned(),
            enabled: false,
        };
        assert!(!apply_marked(&mut book, &portal_open).expect("the item changes"));
        assert_eq!(default_row(&book), Some(0));

        // The mark follows Open to wherever the new sequence puts it, and is set again after every refill.
        let moved = vec![
            item(TrayAction::Settings, "Settings"),
            TrayEntry::Separator,
            item(TrayAction::Open, "Open Sucrose"),
        ];
        apply_marked(&mut book, &moved).expect("the menu is filled again");
        assert_eq!(default_row(&book), Some(2), "a separator is a row too");
        apply_marked(&mut book, &running()).expect("the menu is filled again");
        assert_eq!(default_row(&book), Some(0));

        let without = vec![
            item(TrayAction::Settings, "Settings"),
            TrayEntry::Separator,
            item(TrayAction::Exit, "Exit"),
        ];
        apply_marked(&mut book, &without).expect("the menu is filled again");
        assert_eq!(default_row(&book), None, "no other item takes the mark");
    }
}

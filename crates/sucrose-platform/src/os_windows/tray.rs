//! The notification-area icon of the service: a tooltip and a menu the service builds from its state (TRAY-01, TRAY-02, D-14).

use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

use tray_icon::{
    Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent, TrayIconId,
    menu::{ContextMenu, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};
use windows::Win32::UI::{
    HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi},
    WindowsAndMessaging::{CreateIconFromResourceEx, HMENU, LR_DEFAULTCOLOR, SM_CXSMICON, SetMenuDefaultItem},
};

use super::os_error;
use crate::{PlatformError, TrayAction, TrayEntry, icon};

/// The icon resource format version `CreateIconFromResourceEx` expects.
const ICON_RESOURCE_VERSION: u32 = 0x0003_0000;

/// What the service wants to hear when the user acts on the icon.
type Callback = Arc<dyn Fn(TrayAction) + Send + Sync>;

/// Which menu items and icon the process-wide event handlers answer for, and whom they tell. Only the ids of the items the
/// menu holds now are in `items` (T-05-11): they follow every change of the menu, so the id of an item that left it, or of
/// any other menu of the process, is ignored.
struct Wiring {
    items: Vec<(MenuId, TrayAction)>,
    icon: TrayIconId,
    on_action: Callback,
}

/// The wiring of the tray that exists now. The event handlers of tray-icon and muda can be set only once per process,
/// so they are installed once and read the current wiring here: a tray that is dropped and built again (the
/// Notification Area Icon switch, a relaunch after Exit) gets its own ids and callback without touching them.
static WIRING: Mutex<Option<Wiring>> = Mutex::new(None);
static HANDLERS: Once = Once::new();

fn wiring() -> MutexGuard<'static, Option<Wiring>> {
    WIRING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Installs the menu and double-click handlers, the first time only. Both run on the thread that pumps the loop.
fn install_handlers() {
    HANDLERS.call_once(|| {
        MenuEvent::set_event_handler(Some(|event: MenuEvent| {
            let routed = wiring().as_ref().and_then(|wiring| {
                let (_, action) = wiring.items.iter().find(|(id, _)| *id == event.id)?;
                Some((*action, Arc::clone(&wiring.on_action)))
            });
            if let Some((action, on_action)) = routed {
                on_action(action);
            }
        }));
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            // The legacy tray opens the app on a left double-click.
            if let TrayIconEvent::DoubleClick {
                id,
                button: MouseButton::Left,
                ..
            } = event
            {
                let on_action = wiring()
                    .as_ref()
                    .filter(|wiring| wiring.icon == id)
                    .map(|wiring| Arc::clone(&wiring.on_action));
                if let Some(on_action) = on_action {
                    on_action(TrayAction::Open);
                }
            }
        }));
    });
}

/// The service's tray icon. Dropping it removes the icon.
pub struct Tray {
    icon: TrayIcon,
    /// The menu the icon shows and the item of every action.
    menu: MenuBook,
}

/// The tray menu and the item of every action it has shown. There is one `Menu`, and one `MenuItem` per action, for the
/// life of the tray. Windows reports a click with the command id of the item, and a click can be on its way while the
/// service changes the menu: the menu was open, and an event that changes its items was queued behind it and is handled
/// first. An action that is still in the menu after such a change has the item, and so the id, it had before, and the
/// click reaches it. An action that left the menu is not among the menu's items any more: its click does nothing.
struct MenuBook {
    menu: Menu,
    /// The item of each action shown so far, whether the menu holds it now or not.
    items: Vec<(TrayAction, MenuItem)>,
    /// The separator lines made so far: the n-th line of a menu is the n-th of these.
    lines: Vec<PredefinedMenuItem>,
    /// The entries the menu shows now, so [`MenuBook::apply`] can tell a new text from a new structure.
    shown: Vec<TrayEntry>,
}

impl MenuBook {
    fn new() -> Self {
        Self {
            menu: Menu::new(),
            items: Vec::new(),
            lines: Vec::new(),
            shown: Vec::new(),
        }
    }

    /// Puts the menu in step with `entries`. When only texts or enabled flags differ from what is shown, the items
    /// change in place. When the sequence of actions or separators differs, the menu is emptied and filled again in the
    /// new order with the items the actions already have. `true` when the sequence changed.
    fn apply(&mut self, entries: &[TrayEntry]) -> Result<bool, PlatformError> {
        let arranged = !TrayEntry::same_structure(&self.shown, entries);
        if arranged {
            // Nothing counts as shown until every entry is in: after a failure halfway the next call fills the menu
            // again instead of changing texts in place.
            self.shown.clear();
            while self.menu.remove_at(0).is_some() {}
        }
        let mut line = 0;
        for entry in entries {
            match entry {
                TrayEntry::Item { action, text, enabled } => {
                    let item = self.item(*action, text, *enabled);
                    if arranged {
                        self.menu.append(&item).map_err(|e| menu_error(&e))?;
                    }
                }
                TrayEntry::Separator if arranged => {
                    let separator = self.line(line);
                    self.menu.append(&separator).map_err(|e| menu_error(&e))?;
                    line += 1;
                }
                TrayEntry::Separator => {}
            }
        }
        if arranged {
            // The rows are new, so none of them is the default item yet. A new text or flag leaves the mark alone.
            self.mark_default(entries);
        }
        self.shown = entries.to_vec();
        Ok(arranged)
    }

    /// Makes the Open item of `entries`, the rows the menu was just filled with, the menu's default item: Windows draws
    /// it bold, the sign for what a double-click on the icon does (the focal point of the tray menu in the UI-SPEC). A
    /// menu without an Open item has no default item. A failure costs the bold text only and is logged.
    fn mark_default(&self, entries: &[TrayEntry]) {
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
        let popup = HMENU(self.menu.hpopupmenu() as _);
        // SAFETY: `popup` is the popup menu of `self.menu`, which is alive here and only used on this thread; the call
        // takes a row position (the 1 says so) and no pointer.
        if let Err(error) = unsafe { SetMenuDefaultItem(popup, position, 1) } {
            tracing::warn!(%error, "cannot make Open the default item of the tray menu");
        }
    }

    /// The item of `action` with this text and flag: the one the action has, or a new one the first time.
    fn item(&mut self, action: TrayAction, text: &str, enabled: bool) -> MenuItem {
        if let Some((_, item)) = self.items.iter().find(|(known, _)| *known == action) {
            if item.text() != text {
                item.set_text(text);
            }
            if item.is_enabled() != enabled {
                item.set_enabled(enabled);
            }
            return item.clone();
        }
        let item = MenuItem::new(text, enabled, None);
        self.items.push((action, item.clone()));
        item
    }

    /// The `index`-th separator line, made the first time a menu has that many.
    fn line(&mut self, index: usize) -> PredefinedMenuItem {
        if let Some(line) = self.lines.get(index) {
            return line.clone();
        }
        let line = PredefinedMenuItem::separator();
        self.lines.push(line.clone());
        line
    }

    /// The id of every item the menu holds now with the action it stands for: what the event handler answers for.
    fn wired(&self) -> Vec<(MenuId, TrayAction)> {
        let held = self.menu.items();
        self.items
            .iter()
            .filter(|(_, item)| held.iter().any(|kind| kind.id() == item.id()))
            .map(|(action, item)| (item.id().clone(), *action))
            .collect()
    }
}

impl std::fmt::Debug for Tray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tray").finish_non_exhaustive()
    }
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

fn menu_error(error: &tray_icon::menu::Error) -> PlatformError {
    PlatformError::Failed {
        context: "tray menu",
        message: error.to_string(),
    }
}

impl Tray {
    /// Shows the tray icon with the tooltip and a menu of `entries`. Choosing an item, or a left double-click on the icon
    /// (Open), calls `on_action` on the thread that pumps the message loop, so it must only hand the action over (for
    /// example to a channel). Must run on that thread.
    pub fn new(
        ico: &[u8],
        tooltip: &str,
        entries: &[TrayEntry],
        on_action: impl Fn(TrayAction) + Send + Sync + 'static,
    ) -> Result<Self, PlatformError> {
        let icon = load_icon(ico)?;
        let mut menu = MenuBook::new();
        menu.apply(entries)?;
        install_handlers();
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
        *wiring() = Some(Wiring {
            items: menu.wired(),
            icon: tray.id().clone(),
            on_action: Arc::new(on_action),
        });
        Ok(Self { icon: tray, menu })
    }

    /// Puts the menu in step with `entries`. When only texts or enabled flags differ from what is shown, the items
    /// change in place; when the sequence of actions or separators differs, the same menu is filled again in the new
    /// order. Either way an action keeps its item, so a click that was on its way before the change still reaches an
    /// action that is still in the menu. Must run on the thread that pumps the message loop.
    pub fn apply(&mut self, entries: &[TrayEntry]) -> Result<(), PlatformError> {
        let outcome = self.menu.apply(entries);
        if !matches!(outcome, Ok(false))
            && let Some(current) = wiring().as_mut().filter(|wiring| wiring.icon == *self.icon.id())
        {
            // Also after a failure: the handler answers for what the menu holds, whatever that is.
            current.items = self.menu.wired();
        }
        outcome.map(|_| ())
    }

    /// Replaces the icon with the best entry of the ICO file `ico`; a file that cannot be read leaves the icon as it
    /// was and is logged.
    pub fn set_icon(&self, ico: &[u8]) {
        match load_icon(ico) {
            Ok(icon) => {
                if let Err(error) = self.icon.set_icon(Some(icon)) {
                    tracing::warn!(%error, "cannot update the tray icon");
                }
            }
            Err(error) => tracing::warn!(%error, "cannot load the tray icon"),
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
        // The callback holds what the service needs for this run; later events of this icon are not wanted. A tray
        // built after this one owns the wiring by then and is left alone.
        let mut current = wiring();
        if current.as_ref().is_some_and(|wiring| wiring.icon == *self.icon.id()) {
            *current = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        GMDI_USEDISABLED, GetMenuDefaultItem, GetMenuItemCount, GetMenuItemID,
    };

    use super::*;

    fn item(action: TrayAction, text: &str) -> TrayEntry {
        TrayEntry::Item {
            action,
            text: text.to_owned(),
            enabled: true,
        }
    }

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
                TrayEntry::Separator => None,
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
                TrayEntry::Item { text, .. } => Some(text.clone()),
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

        book.apply(&small).expect("the menu is filled");
        assert_eq!(default_row(&book), Some(0), "Open is drawn bold");

        // The Portal is open: Open is disabled and gets another text in place. It stays the default item.
        let mut portal_open = small.clone();
        portal_open[0] = TrayEntry::Item {
            action: TrayAction::Open,
            text: "Open Sucrose (running)".to_owned(),
            enabled: false,
        };
        assert!(!book.apply(&portal_open).expect("the item changes"));
        assert_eq!(default_row(&book), Some(0));

        // The mark follows Open to wherever the new sequence puts it, and is set again after every refill.
        let moved = vec![
            item(TrayAction::Settings, "Settings"),
            TrayEntry::Separator,
            item(TrayAction::Open, "Open Sucrose"),
        ];
        book.apply(&moved).expect("the menu is filled again");
        assert_eq!(default_row(&book), Some(2), "a separator is a row too");
        book.apply(&running()).expect("the menu is filled again");
        assert_eq!(default_row(&book), Some(0));

        let without = vec![
            item(TrayAction::Settings, "Settings"),
            TrayEntry::Separator,
            item(TrayAction::Exit, "Exit"),
        ];
        book.apply(&without).expect("the menu is filled again");
        assert_eq!(default_row(&book), None, "no other item takes the mark");
    }
}

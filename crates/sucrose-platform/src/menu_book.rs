//! The menu of the tray icon as Windows and macOS draw it (TRAY-02, D-14, D-31): one native menu that the service's
//! entries change in place, the item of every action, and the process-wide event handlers that turn a chosen item into its
//! action. Both trays build on it, so the two menus cannot differ.

use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

use tray_icon::{
    TrayIconEvent, TrayIconId,
    menu::{IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu},
};

use crate::{PlatformError, TrayAction, TrayEntry};

/// What the service wants to hear when the user acts on the icon.
pub(crate) type Callback = Arc<dyn Fn(TrayAction) + Send + Sync>;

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

/// Installs the process-wide handlers, the first time only: a chosen menu item goes to the wired tray, what happens to the
/// icon itself to `on_icon_event`. Both run on the thread that pumps the loop.
pub(crate) fn install_handlers(on_icon_event: fn(TrayIconEvent)) {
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
        TrayIconEvent::set_event_handler(Some(on_icon_event));
    });
}

/// From now on the handlers answer for the tray `icon`, which shows the menu of `book`.
pub(crate) fn wire(icon: TrayIconId, book: &MenuBook, on_action: Callback) {
    *wiring() = Some(Wiring {
        items: book.wired(),
        icon,
        on_action,
    });
}

/// The handlers answer for the items `book` holds now, while the wiring is still that of the tray `icon`.
pub(crate) fn rewire(icon: &TrayIconId, book: &MenuBook) {
    if let Some(current) = wiring().as_mut().filter(|wiring| wiring.icon == *icon) {
        current.items = book.wired();
    }
}

/// Forgets the callback of the tray `icon`, which is being dropped: it holds what the service needs for this run, and
/// later events of this icon are not wanted. A tray built after it owns the wiring by then and is left alone.
pub(crate) fn unwire(icon: &TrayIconId) {
    let mut current = wiring();
    if current.as_ref().is_some_and(|wiring| wiring.icon == *icon) {
        *current = None;
    }
}

/// The callback of the tray `icon`, while it is the wired one: what a double-click on the icon calls.
#[cfg(windows)]
pub(crate) fn callback_of(icon: &TrayIconId) -> Option<Callback> {
    wiring()
        .as_ref()
        .filter(|wiring| wiring.icon == *icon)
        .map(|wiring| Arc::clone(&wiring.on_action))
}

/// The tray menu and the item of every action it has shown. There is one `Menu`, and one `MenuItem` per action, for the
/// life of the tray. A click is reported with the id of the item, and a click can be on its way while the
/// service changes the menu: the menu was open, and an event that changes its items was queued behind it and is handled
/// first. An action that is still in the menu after such a change has the item, and so the id, it had before, and the
/// click reaches it. An action that left the menu is not among the menu's items any more: its click does nothing.
pub(crate) struct MenuBook {
    pub(crate) menu: Menu,
    /// The item of each action shown so far, whether the menu holds it now or not.
    items: Vec<(TrayAction, MenuItem)>,
    /// The separator lines made so far: the n-th line of a menu, submenus included, is the n-th of these.
    lines: Vec<PredefinedMenuItem>,
    /// The submenus made so far: the n-th submenu of a menu is the n-th of these.
    submenus: Vec<Submenu>,
    /// The entries the menu shows now, so [`MenuBook::apply`] can tell a new text from a new structure.
    shown: Vec<TrayEntry>,
}

/// Where the entries being synced are appended: the menu itself or one of its submenus.
enum Parent {
    Menu(Menu),
    Submenu(Submenu),
}

impl Parent {
    fn append(&self, item: &dyn IsMenuItem) -> Result<(), PlatformError> {
        match self {
            Self::Menu(menu) => menu.append(item),
            Self::Submenu(submenu) => submenu.append(item),
        }
        .map_err(|e| menu_error(&e))
    }
}

/// How many separator lines and submenus a fill has used so far, counted over the whole menu.
#[derive(Default)]
struct Cursor {
    line: usize,
    submenu: usize,
}

impl MenuBook {
    pub(crate) fn new() -> Self {
        Self {
            menu: Menu::new(),
            items: Vec::new(),
            lines: Vec::new(),
            submenus: Vec::new(),
            shown: Vec::new(),
        }
    }

    /// Puts the menu in step with `entries`. When only texts or enabled flags differ from what is shown, the items
    /// change in place. When the sequence of actions, separators or submenus differs, the menu is emptied and filled again
    /// in the new order with the items the actions already have. `true` when the sequence changed: the rows are new
    /// then.
    pub(crate) fn apply(&mut self, entries: &[TrayEntry]) -> Result<bool, PlatformError> {
        let arranged = !TrayEntry::same_structure(&self.shown, entries);
        if arranged {
            // Nothing counts as shown until every entry is in: after a failure halfway the next call fills the menu
            // again instead of changing texts in place.
            self.shown.clear();
            while self.menu.remove_at(0).is_some() {}
        }
        let parent = arranged.then(|| Parent::Menu(self.menu.clone()));
        self.sync(entries, parent.as_ref(), &mut Cursor::default())?;
        self.shown = entries.to_vec();
        Ok(arranged)
    }

    /// Gives every entry of `entries` its text and flag; with a `parent` the entries are also appended to it, in order.
    fn sync(
        &mut self,
        entries: &[TrayEntry],
        parent: Option<&Parent>,
        cursor: &mut Cursor,
    ) -> Result<(), PlatformError> {
        for entry in entries {
            match entry {
                TrayEntry::Item { action, text, enabled } => {
                    let item = self.item(*action, text, *enabled);
                    if let Some(parent) = parent {
                        parent.append(&item)?;
                    }
                }
                TrayEntry::Separator => {
                    if let Some(parent) = parent {
                        let separator = self.line(cursor.line);
                        parent.append(&separator)?;
                    }
                    cursor.line += 1;
                }
                TrayEntry::Submenu { text, enabled, items } => {
                    if matches!(parent, Some(Parent::Submenu(_))) {
                        return Err(PlatformError::Failed {
                            context: "tray menu",
                            message: "a submenu inside a submenu is not supported".to_owned(),
                        });
                    }
                    let submenu = self.submenu(cursor.submenu, text, *enabled);
                    cursor.submenu += 1;
                    if let Some(parent) = parent {
                        // The submenu may hold the entries of an earlier menu: it is filled again from empty.
                        while submenu.remove_at(0).is_some() {}
                        self.sync(items, Some(&Parent::Submenu(submenu.clone())), cursor)?;
                        parent.append(&submenu)?;
                    } else {
                        self.sync(items, None, cursor)?;
                    }
                }
            }
        }
        Ok(())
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

    /// The `index`-th submenu with this text and flag, made the first time a menu has that many.
    fn submenu(&mut self, index: usize, text: &str, enabled: bool) -> Submenu {
        if let Some(submenu) = self.submenus.get(index) {
            if submenu.text() != text {
                submenu.set_text(text);
            }
            if submenu.is_enabled() != enabled {
                submenu.set_enabled(enabled);
            }
            return submenu.clone();
        }
        let submenu = Submenu::new(text, enabled);
        self.submenus.push(submenu.clone());
        submenu
    }

    /// The id of every item the menu holds now with the action it stands for, the items of its submenus included: what the
    /// event handler answers for.
    pub(crate) fn wired(&self) -> Vec<(MenuId, TrayAction)> {
        let mut held = Vec::new();
        collect_ids(self.menu.items(), &mut held);
        self.items
            .iter()
            .filter(|(_, item)| held.contains(item.id()))
            .map(|(action, item)| (item.id().clone(), *action))
            .collect()
    }
}

/// The id of every kind in `kinds` and, for a submenu, of what it holds, in menu order.
fn collect_ids(kinds: Vec<MenuItemKind>, ids: &mut Vec<MenuId>) {
    for kind in kinds {
        ids.push(kind.id().clone());
        if let MenuItemKind::Submenu(submenu) = &kind {
            collect_ids(submenu.items(), ids);
        }
    }
}

fn menu_error(error: &tray_icon::menu::Error) -> PlatformError {
    PlatformError::Failed {
        context: "tray menu",
        message: error.to_string(),
    }
}

// muda makes its native items on the process main thread only on macOS, which the test harness never gives a test: there
// the runner test builds the tray (tests/macos_main_thread.rs).
#[cfg(all(test, windows))]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn item(action: TrayAction, text: &str) -> TrayEntry {
        TrayEntry::Item {
            action,
            text: text.to_owned(),
            enabled: true,
        }
    }

    /// The menu while two themes run: Customize is a submenu of one entry per monitor.
    pub(crate) fn two_themes() -> Vec<TrayEntry> {
        vec![
            item(TrayAction::Open, "Open Sucrose"),
            TrayEntry::Separator,
            item(TrayAction::CloseWallpapers, "Close All Wallpapers"),
            TrayEntry::Submenu {
                text: "Customize Wallpaper".to_owned(),
                enabled: true,
                items: vec![
                    item(TrayAction::Customize(0), "Monitor 1: a"),
                    item(TrayAction::Customize(1), "Monitor 9: b"),
                ],
            },
            TrayEntry::Separator,
            item(TrayAction::Exit, "Exit"),
        ]
    }

    /// The submenu at `row` of the native menu.
    pub(crate) fn submenu_at(book: &MenuBook, row: usize) -> Submenu {
        match book.menu.items().into_iter().nth(row) {
            Some(MenuItemKind::Submenu(submenu)) => submenu,
            _ => panic!("row {row} is not a submenu"),
        }
    }

    /// The texts of the items of `submenu`, in order.
    pub(crate) fn submenu_texts(submenu: &Submenu) -> Vec<String> {
        submenu
            .items()
            .iter()
            .filter_map(|kind| kind.as_menuitem().map(MenuItem::text))
            .collect()
    }

    fn wired_ids(book: &MenuBook) -> Vec<(MenuId, TrayAction)> {
        book.wired()
    }

    #[test]
    fn a_new_text_or_flag_changes_the_submenu_and_its_items_in_place() {
        let mut book = MenuBook::new();
        book.apply(&two_themes()).expect("the menu is filled");
        let before = wired_ids(&book);
        let mut paused = two_themes();
        paused[3] = TrayEntry::Submenu {
            text: "Customize Wallpaper (Paused)".to_owned(),
            enabled: false,
            items: vec![
                TrayEntry::Item {
                    action: TrayAction::Customize(0),
                    text: "Monitor 1: c".to_owned(),
                    enabled: false,
                },
                TrayEntry::Item {
                    action: TrayAction::Customize(1),
                    text: "Monitor 9: d".to_owned(),
                    enabled: false,
                },
            ],
        };

        assert!(!book.apply(&paused).expect("the items change"), "the same sequence");

        let customize = submenu_at(&book, 3);
        assert_eq!(customize.text(), "Customize Wallpaper (Paused)");
        assert!(!customize.is_enabled());
        assert_eq!(submenu_texts(&customize), ["Monitor 1: c", "Monitor 9: d"]);
        assert!(
            customize
                .items()
                .iter()
                .all(|kind| kind.as_menuitem().is_some_and(|item| !item.is_enabled()))
        );
        assert_eq!(wired_ids(&book), before, "no id changed");
    }

    #[test]
    fn a_submenu_inside_a_submenu_is_refused() {
        let nested = vec![TrayEntry::Submenu {
            text: "outer".to_owned(),
            enabled: true,
            items: vec![TrayEntry::Submenu {
                text: "inner".to_owned(),
                enabled: true,
                items: Vec::new(),
            }],
        }];

        assert!(MenuBook::new().apply(&nested).is_err());
    }
}

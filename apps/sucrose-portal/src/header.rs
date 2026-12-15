//! The header row of the library mode (UI-SPEC E3, E4): the Library and Store tabs, the search box (each page keeps its own text), the light/dark toggle, Premium,
//! Display Preferences, the more menu with Help and About (D-15) and the settings gear. The rows are built with
//! `theme::row`, so they mirror for Arabic and Hebrew (D-23, UI-SPEC E4 RTL row).

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    tab::{Tab, TabBar},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::settings::ThemeMode;
use sucrose_ipc::portal::{PortalRequest, SearchPageView, SettingChange};

use crate::{
    app::TopPage,
    dialogs::{
        self,
        create::open_create,
        cycling::{CyclingDialog, open_cycling},
        display::{DisplayPreferences, open_display_preferences},
        import::pick_and_import,
    },
    i18n::tr,
    ipc::ServiceLink,
    library::LibraryView,
    settings::{Mode, SettingsTab},
    store::StoreView,
    theme::{self, text_tooltip},
};

/// The premium theme store, opened in the OS browser (legacy value of `Url.PremiumStore`; fixed at build time, T-03-42).
const PREMIUM_URL: &str = "https://sucrose.dev/premium";
/// Height of the row (UI-SPEC spacing: 2xl).
const HEADER_HEIGHT: f32 = 48.0;
/// The search box width, and the least it shrinks to before anything else collapses.
const SEARCH_WIDTH: f32 = 320.0;
const SEARCH_MIN_WIDTH: f32 = 200.0;
/// The longest search text, in characters (legacy parity).
pub const SEARCH_MAX_CHARS: usize = 20;
/// How long typing must pause before the library is filtered.
const DEBOUNCE: Duration = Duration::from_millis(500);

/// The search text as the library filters by it: trimmed, lowercased and cut to [`SEARCH_MAX_CHARS`] characters.
pub fn normalize_query(text: &str) -> String {
    text.trim().to_lowercase().chars().take(SEARCH_MAX_CHARS).collect()
}

/// The theme mode the toggle asks for: the opposite of what the window shows (an explicit Light or Dark, also from System).
pub fn toggle_target(dark: bool) -> ThemeMode {
    if dark { ThemeMode::Light } else { ThemeMode::Dark }
}

/// The header asks for another mode: the gear, Back or a settings tab was pressed.
pub struct HeaderEvent(pub Mode);

impl EventEmitter<HeaderEvent> for Header {}

/// The Library or the Store tab was pressed: the window shows that page of the library mode.
pub struct HeaderPage(pub TopPage);

impl EventEmitter<HeaderPage> for Header {}

/// The header row. The search texts live here, so they survive a visit to the settings and a switch between the tabs.
pub struct Header {
    /// Which mode's row is drawn.
    mode: Mode,
    /// Which page of the library mode the row belongs to: the store page has no Display Preferences.
    page: TopPage,
    library: Entity<LibraryView>,
    store: Entity<StoreView>,
    /// What was typed on the page that is not shown, put back in the box when its tab is chosen again.
    parked_text: String,
    /// Sends the theme change to the service.
    link: ServiceLink,
    /// The Display Preferences dialog's model; its button opens the dialog.
    display: Entity<DisplayPreferences>,
    /// The Wallpaper Cycling dialog's model; its button opens the dialog. The app feeds it the settings, the monitors and where
    /// cycling is.
    cycling: Entity<CyclingDialog>,
    /// Whether the service is connected: Import Theme and Create Wallpaper need it.
    connected: bool,
    /// Whether the window shows the dark theme (what the toggle's icon reflects).
    dark: bool,
    search: Entity<InputState>,
    /// The pending debounce; replacing it cancels the one before.
    pending: Option<Task<()>>,
    _subscription: Subscription,
}

impl Header {
    /// The language changed: the hint of the search box is in the new language; what was typed stays.
    pub fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |state, cx| {
            state.set_placeholder(tr("Portal.MainWindow.SearchBoxHint"), window, cx);
        });
        self.cycling
            .update(cx, |cycling, cx| cycling.rebuild_labels(window, cx));
        cx.notify();
    }

    /// The search box and the hint it shows, for the live switch test.
    #[cfg(test)]
    pub fn search_box(&self) -> &Entity<InputState> {
        &self.search
    }

    /// The header that filters `library` or, on the store tab, `store`.
    pub fn new(
        library: Entity<LibraryView>,
        store: Entity<StoreView>,
        display: Entity<DisplayPreferences>,
        link: ServiceLink,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Portal.MainWindow.SearchBoxHint"))
                // The box takes at most the legacy 20 characters: an edit that would pass that is refused.
                .validate(|text, _| text.chars().count() <= SEARCH_MAX_CHARS)
                // Escape clears the box while it is focused (UI-SPEC E3).
                .clean_on_escape()
        });
        let subscription = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.on_search_changed(cx);
            }
        });
        let cycling = cx.new(|cx| CyclingDialog::new(link.clone(), window, cx));
        Self {
            mode,
            page: TopPage::Library,
            library,
            store,
            parked_text: String::new(),
            link,
            display,
            cycling,
            connected: false,
            dark: false,
            search,
            pending: None,
            _subscription: subscription,
        }
    }

    /// The Wallpaper Cycling dialog's model, for the app to feed.
    pub fn cycling(&self) -> Entity<CyclingDialog> {
        self.cycling.clone()
    }

    /// The link to the service came up or went down: Import Theme and Wallpaper Cycling are disabled while it is down.
    pub fn set_connected(&mut self, connected: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.connected != connected {
            self.connected = connected;
            self.cycling
                .update(cx, |cycling, cx| cycling.set_connected(connected, window, cx));
            cx.notify();
        }
    }

    /// The window now shows the dark (or light) theme: the toggle's icon follows.
    pub fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        if self.dark != dark {
            self.dark = dark;
            cx.notify();
        }
    }

    /// The window changed mode: the row of that mode is drawn.
    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode != mode {
            self.mode = mode;
            cx.notify();
        }
    }

    /// The window now shows `page` of the library mode: the tabs and the row follow, and the box shows the text of that page
    /// (the library and the store keep their own). A search still waiting for its debounce is applied to the page it was typed
    /// on first.
    pub fn set_page(&mut self, page: TopPage, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == page {
            return;
        }
        if self.pending.take().is_some() {
            let query = normalize_query(&self.search.read(cx).value());
            self.apply(&query, cx);
        }
        let typed = self.search.read(cx).value().to_string();
        let parked = std::mem::replace(&mut self.parked_text, typed);
        self.page = page;
        self.search.update(cx, |state, cx| state.set_value(parked, window, cx));
        cx.notify();
    }

    /// Puts the cursor in the search box (Ctrl+F).
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |state, cx| state.focus(window, cx));
    }

    /// The box text changed: filter after the debounce, or at once when the box was emptied (clear button, Escape).
    fn on_search_changed(&mut self, cx: &mut Context<Self>) {
        let query = normalize_query(&self.search.read(cx).value());
        if query.is_empty() {
            self.pending = None;
            self.apply(&query, cx);
            return;
        }
        let timer = cx.background_executor().timer(DEBOUNCE);
        self.pending = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| {
                // The debounce is over: a page change must not apply (and report) this query a second time.
                if let Some(done) = this.pending.take() {
                    done.detach();
                }
                this.apply(&query, cx);
            })
            .ok();
        }));
    }

    /// Hands the query to the page that is shown and, when the box holds text, tells the service that a search settled. The
    /// Portal sends nothing itself and does not log the text; the service sends the Search post only while Share Usage
    /// Statistics is on (SVC-06, D-32).
    fn apply(&mut self, query: &str, cx: &mut Context<Self>) {
        match self.page {
            TopPage::Library => self.library.update(cx, |library, cx| library.set_query(query, cx)),
            TopPage::Store => self.store.update(cx, |store, cx| store.set_query(query, cx)),
        }
        // The legacy box sent the text as typed, trimmed, once the debounce ended; an emptied box sends nothing.
        let typed = self.search.read(cx).value().trim().to_owned();
        // Only a store search is reported (D-44): what is typed on the Library page never leaves the Portal.
        if self.page == TopPage::Store && !typed.is_empty() {
            self.link.send(PortalRequest::Searched {
                page: SearchPageView::Store,
                query: typed,
            });
        }
    }
}

impl Render for Header {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.mode {
            Mode::Library => self.library_row(cx),
            Mode::Settings(tab) => self.settings_row(tab, cx),
        }
    }
}

/// The more menu's Import Theme: an item drawn as an element so its tooltip can carry the reason it is disabled while the
/// service is not connected (UI-SPEC "Library card menu, drag and drop"). It opens the native picker.
fn import_item(connected: bool, link: ServiceLink) -> PopupMenuItem {
    let label = tr("Portal.MainWindow.MenuImport");
    let tip = if connected {
        label.clone()
    } else {
        tr("Portal.LibraryDrop.Disconnected")
    };
    let accessible = label.clone();
    PopupMenuItem::element(move |_, _| {
        div()
            .id("header-menu-import")
            .debug_selector(|| "header-menu-import".to_string())
            .w_full()
            .truncate()
            .child(label.clone())
            .tooltip(text_tooltip(tip.clone()))
    })
    .icon(IconName::Upload)
    .accessibility_label(accessible)
    .disabled(!connected)
    .on_click(move |_, window, cx| pick_and_import(link.clone(), window, cx))
}

impl Header {
    /// The row of the settings mode (UI-SPEC E4): Back, then the General, Personal, Performance, Wallpaper, System and Other tabs; no search, no actions.
    fn settings_row(&self, tab: SettingsTab, cx: &mut Context<Self>) -> AnyElement {
        let back_tip = tr("Portal.MainWindow.MenuBackTip");
        let header = cx.entity();
        let selected = tab.index();
        theme::row()
            .w_full()
            .h(px(HEADER_HEIGHT))
            .flex_shrink_0()
            .px_4()
            .gap_3()
            .items_center()
            .child(
                Button::new("settings-back")
                    .ghost()
                    .icon(theme::flip_icon(IconName::ArrowLeft))
                    .tooltip(back_tip.clone()) // tooltip: Portal.MainWindow.MenuBackTip
                    .accessibility_label(back_tip)
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(HeaderEvent(Mode::Library)))),
            )
            .child(
                TabBar::new("settings-tabs")
                    .underline()
                    .selected_index(selected)
                    .on_click(move |index, _, cx| {
                        let tab = SettingsTab::at(*index);
                        header.update(cx, |_, cx| cx.emit(HeaderEvent(Mode::Settings(tab))));
                    })
                    .child(Tab::new().label(tr("Portal.MainWindow.MenuGeneral")))
                    .child(Tab::new().label(tr("Portal.MainWindow.MenuPersonal")))
                    .child(Tab::new().label(tr("Portal.MainWindow.MenuPerformance")))
                    .child(Tab::new().label(tr("Portal.MainWindow.MenuWallpaper")))
                    .child(Tab::new().label(tr("Portal.MainWindow.MenuSystem")))
                    .child(Tab::new().label(tr("Portal.MainWindow.MenuOther"))),
            )
            .into_any_element()
    }

    /// The row of the library mode.
    fn library_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings_tip = tr("Portal.MainWindow.MenuSettingTip");
        let divider = div().flex_none().w(px(1.)).h(px(20.)).bg(cx.theme().border);
        let tip = tr("Portal.MainWindow.SearchBoxTip");
        // Sun while dark, Moon while light; the tooltip names the theme a click switches to.
        let (icon, toggle_tip) = if self.dark {
            (IconName::Sun, tr("Portal.MainWindow.MenuLightTip"))
        } else {
            (IconName::Moon, tr("Portal.MainWindow.MenuDarkTip"))
        };
        let target = toggle_target(self.dark);
        let premium_tip = tr("Portal.MainWindow.MenuPremiumStoreTip");
        let display_tip = tr("Portal.MainWindow.MenuDisplayPreferencesTip");
        let more_tip = tr("Portal.MainWindow.MenuOtherOptionsTip");
        let library_tip = tr("Portal.MainWindow.MenuLibraryTip");
        let store_tip = tr("Portal.MainWindow.MenuStoreTip");
        let header = cx.entity();
        // Display Preferences belongs to the library: it is not drawn on the store page.
        let library_page = self.page == TopPage::Library;
        let (connected, import_link) = (self.connected, self.link.clone());
        // Create Wallpaper belongs to the library; while the service is down it is disabled and its tooltip says why.
        let cycling_label = tr("Portal.MainWindow.MenuWallpaperCyclingTip");
        let create_label = tr("Portal.MainWindow.MenuCreateWallpaperTip");
        let create_tip = if connected {
            create_label.clone()
        } else {
            tr("Portal.LibraryDrop.Disconnected")
        };
        theme::row()
            .w_full()
            .h(px(HEADER_HEIGHT))
            .flex_shrink_0()
            .px_4()
            .gap_3()
            .items_center()
            .child(
                div().flex_none().child(
                    TabBar::new("header-tabs")
                        .underline()
                        .selected_index(match self.page {
                            TopPage::Library => 0,
                            TopPage::Store => 1,
                        })
                        .on_click(move |index, _, cx| {
                            let page = if *index == 1 { TopPage::Store } else { TopPage::Library };
                            header.update(cx, |_, cx| cx.emit(HeaderPage(page)));
                        })
                        .child(
                            Tab::new()
                                .debug_selector(|| "header-library-tab".to_string())
                                .tooltip(text_tooltip(library_tip.clone()))
                                .prefix(Icon::new(IconName::Library).small())
                                .label(tr("Portal.MainWindow.MenuLibrary")),
                        )
                        .child(
                            Tab::new()
                                .debug_selector(|| "header-store-tab".to_string())
                                .tooltip(text_tooltip(store_tip.clone()))
                                .prefix(Icon::new(IconName::Store).small())
                                .label(tr("Portal.MainWindow.MenuStore")),
                        ),
                ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("search-box")
                    .debug_selector(|| "header-search".to_string())
                    .w(px(SEARCH_WIDTH))
                    .min_w(px(SEARCH_MIN_WIDTH))
                    .flex_shrink(1.)
                    .tooltip(text_tooltip(tip.clone()))
                    .child(
                        Input::new(&self.search)
                            .prefix(theme::flip_icon(IconName::Search).small())
                            .cleanable(true)
                            .aria_label(tr("Portal.MainWindow.SearchBoxHint")),
                    ),
            )
            .child(
                theme::row()
                    .flex_none()
                    .gap_2()
                    .items_center()
                    .when(library_page, |row| {
                        row.child(
                            // The wrapper gives the view tests the button's bounds and carries the tooltip, which a disabled button
                            // does not show.
                            div()
                                .id("header-create")
                                .debug_selector(|| "header-create".to_string())
                                .flex_none()
                                .tooltip(text_tooltip(create_tip.clone()))
                                .child(
                                    Button::new("create-wallpaper")
                                        .ghost()
                                        .icon(IconName::Plus)
                                        .accessibility_label(create_label.clone())
                                        .disabled(!connected)
                                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                            open_create(this.link.clone(), window, cx);
                                        })),
                                ),
                        )
                    })
                    .when(library_page, |row| {
                        row.child(
                            // The wrapper gives the view tests the button's bounds and carries the tooltip, which a disabled button
                            // does not show.
                            div()
                                .id("header-cycling")
                                .debug_selector(|| "header-cycling".to_string())
                                .flex_none()
                                .tooltip(text_tooltip(cycling_label.clone()))
                                .child(
                                    Button::new("wallpaper-cycling")
                                        .ghost()
                                        .icon(IconName::Repeat)
                                        .accessibility_label(cycling_label.clone())
                                        .disabled(!connected)
                                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                            let cycling = this.cycling.clone();
                                            open_cycling(&cycling, window, cx);
                                        })),
                                ),
                        )
                    })
                    .child(
                        Button::new("theme-toggle")
                            .ghost()
                            .icon(icon)
                            .tooltip(toggle_tip.clone()) // tooltip: Portal.MainWindow.MenuLightTip Portal.MainWindow.MenuDarkTip
                            .accessibility_label(toggle_tip)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, _| {
                                this.link.send(PortalRequest::Change(SettingChange::ThemeMode(target)));
                            })),
                    )
                    .child(
                        Button::new("premium")
                            .ghost()
                            .icon(IconName::Crown)
                            .tooltip(premium_tip.clone()) // tooltip: Portal.MainWindow.MenuPremiumStoreTip
                            .accessibility_label(premium_tip)
                            .on_click(|_, _, cx| dialogs::open_link(PREMIUM_URL, cx)),
                    )
                    .when(library_page, |row| {
                        row.child(
                            // The wrapper gives the view tests the button's bounds.
                            div()
                                .flex_none()
                                .debug_selector(|| "display-preferences-button".to_string())
                                .child(
                                    Button::new("display-preferences")
                                        .ghost()
                                        .icon(IconName::Monitor)
                                        .tooltip(display_tip.clone()) // tooltip: Portal.MainWindow.MenuDisplayPreferencesTip
                                        .accessibility_label(display_tip)
                                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                            let display = this.display.clone();
                                            open_display_preferences(&display, window, cx);
                                        })),
                                ),
                        )
                    })
                    .child(
                        // The wrapper gives the view tests the button's bounds.
                        div().flex_none().debug_selector(|| "header-more".to_string()).child(
                            Button::new("more")
                                .ghost()
                                .icon(IconName::EllipsisVertical)
                                .tooltip(more_tip.clone()) // tooltip: Portal.MainWindow.MenuOtherOptionsTip
                                .accessibility_label(more_tip)
                                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                                    let about_link = import_link.clone();
                                    let menu = menu
                                        .item(
                                            PopupMenuItem::new(tr("Portal.MainWindow.MenuHelp"))
                                                .icon(IconName::BookOpen)
                                                .on_click(|_, window, cx| dialogs::help::open(window, cx)),
                                        )
                                        .item(
                                            PopupMenuItem::new(tr("Portal.MainWindow.MenuAbout"))
                                                .icon(IconName::Info)
                                                .on_click(move |_, window, cx| {
                                                    dialogs::about::open(about_link.clone(), window, cx);
                                                }),
                                        );
                                    // Import Theme belongs to the library: the Store page has no such item.
                                    if library_page {
                                        menu.item(import_item(connected, import_link.clone()))
                                    } else {
                                        menu
                                    }
                                }),
                        ),
                    )
                    .child(divider)
                    .child(
                        // The wrapper gives the view tests the gear's bounds.
                        div()
                            .flex_none()
                            .debug_selector(|| "header-settings-gear".to_string())
                            .child(
                                Button::new("settings-gear")
                                    .ghost()
                                    .icon(IconName::Settings)
                                    .tooltip(settings_tip.clone()) // tooltip: Portal.MainWindow.MenuSettingTip
                                    .accessibility_label(settings_tip)
                                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                        cx.emit(HeaderEvent(Mode::Library.enter_settings()));
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::settings::ThemeMode;

    use gpui_kit::base::Root;
    use gpui_kit::{AppContext as _, Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px, size};
    use sucrose_core::language::{Language, Source};

    use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

    use crossbeam_channel::Receiver;
    use gpui_kit::component::{WindowExt as _, input::InputEvent};
    use sucrose_ipc::portal::{PortalRequest, SearchPageView};
    use sucrose_store::CacheLayout;

    use super::{DEBOUNCE, Header, PREMIUM_URL, SEARCH_MAX_CHARS, normalize_query, toggle_target};
    use crate::{
        app::TopPage,
        dialogs::{display::DisplayPreferences, urls},
        i18n,
        ipc::ServiceLink,
        library::LibraryView,
        settings::Mode,
        store::StoreView,
    };

    /// The bounds of the Library tab and of the settings gear in a library header drawn in the language of `code`.
    fn library_tab_and_gear(code: &str, cx: &mut TestAppContext) -> (Bounds<Pixels>, Bounds<Pixels>) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (link, _requests) = ServiceLink::recording();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let library = cx.new(|cx| LibraryView::new(link.clone(), window, cx));
            let store = cx.new(|cx| StoreView::new(link.clone(), CacheLayout::new(Path::new("")), window, cx));
            let display = cx.new(|cx| DisplayPreferences::new(link.clone(), library.clone(), cx));
            let header = cx.new(|cx| Header::new(library, store, display, link, Mode::Library, window, cx));
            Root::new(header, window, cx)
        });
        window.simulate_resize(size(px(1000.), px(600.)));
        window.run_until_parked();
        let tab = window
            .debug_bounds("header-library-tab")
            .expect("the header has the Library tab");
        let gear = window
            .debug_bounds("header-settings-gear")
            .expect("the header has the settings gear");
        (tab, gear)
    }

    #[gpui_kit::test]
    fn rtl_header_mirrors(cx: &mut TestAppContext) {
        let (tab, gear) = library_tab_and_gear("EN", cx);
        assert!(
            tab.right() <= gear.left(),
            "English: the Library tab {tab:?} is left of the gear {gear:?}"
        );
        for code in ["AR", "HE"] {
            let (tab, gear) = library_tab_and_gear(code, cx);
            assert!(
                gear.right() <= tab.left(),
                "{code}: the Library tab {tab:?} is right of the gear {gear:?}"
            );
        }
    }

    /// The header and the two pages it searches.
    type Pages = (Entity<Header>, Entity<LibraryView>, Entity<StoreView>);

    /// A header over a library and a store, with the two pages' entities and the queue of requests for the tests.
    fn header_over_both(
        cx: &mut TestAppContext,
    ) -> (
        Entity<Header>,
        Entity<LibraryView>,
        Entity<StoreView>,
        Receiver<PortalRequest>,
        &mut VisualTestContext,
    ) {
        cx.update(gpui_kit::init);
        let (link, requests) = ServiceLink::recording();
        let slot: Rc<RefCell<Option<Pages>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let library = cx.new(|cx| LibraryView::new(link.clone(), window, cx));
            let store = cx.new(|cx| StoreView::new(link.clone(), CacheLayout::new(Path::new("")), window, cx));
            let display = cx.new(|cx| DisplayPreferences::new(link.clone(), library.clone(), cx));
            let header = cx.new({
                let (library, store) = (library.clone(), store.clone());
                |cx| Header::new(library, store, display, link, Mode::Library, window, cx)
            });
            *handed.borrow_mut() = Some((header.clone(), library, store));
            Root::new(header, window, cx)
        });
        let (header, library, store) = slot.borrow().clone().expect("built with the window");
        window.simulate_resize(size(px(1000.), px(600.)));
        window.run_until_parked();
        (header, library, store, requests, window)
    }

    fn type_into(header: &Entity<Header>, text: &str, window: &mut VisualTestContext) {
        let search = header.read_with(window, |header, _| header.search_box().clone());
        window.update(|window, cx| {
            search.update(cx, |state, cx| {
                state.set_value(text.to_owned(), window, cx);
                // `set_value` is silent; typing is what emits the change.
                cx.emit(InputEvent::Change);
            });
        });
        window.executor().advance_clock(DEBOUNCE + Duration::from_millis(50));
        window.run_until_parked();
    }

    fn box_text(header: &Entity<Header>, window: &mut VisualTestContext) -> String {
        let search = header.read_with(window, |header, _| header.search_box().clone());
        window.update(|_, cx| search.read(cx).value().to_string())
    }

    #[gpui_kit::test]
    fn store_and_library_keep_their_own_query(cx: &mut TestAppContext) {
        let (header, library, store, _requests, window) = header_over_both(cx);

        type_into(&header, "Rain", window);
        assert_eq!(
            library.read_with(window, |library, _| library.query().to_owned()),
            "rain"
        );
        assert_eq!(store.read_with(window, |store, _| store.query().to_owned()), "");

        // On the store tab the box starts empty and its text goes to the store.
        window.update(|window, cx| header.update(cx, |header, cx| header.set_page(TopPage::Store, window, cx)));
        window.run_until_parked();
        assert_eq!(box_text(&header, window), "", "the store has its own text");
        type_into(&header, "Tavern", window);
        assert_eq!(store.read_with(window, |store, _| store.query().to_owned()), "tavern");
        assert_eq!(
            library.read_with(window, |library, _| library.query().to_owned()),
            "rain",
            "the library keeps its query"
        );

        // Back on the library tab each page shows its own text again.
        window.update(|window, cx| header.update(cx, |header, cx| header.set_page(TopPage::Library, window, cx)));
        window.executor().advance_clock(DEBOUNCE + Duration::from_millis(50));
        window.run_until_parked();
        assert_eq!(box_text(&header, window), "Rain");
        assert_eq!(
            library.read_with(window, |library, _| library.query().to_owned()),
            "rain"
        );
        assert_eq!(store.read_with(window, |store, _| store.query().to_owned()), "tavern");
    }

    /// The `Searched` requests waiting in the queue; other requests (the store's own) are skipped.
    fn searched(requests: &Receiver<PortalRequest>) -> Vec<(SearchPageView, String)> {
        requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::Searched { page, query } => Some((page, query)),
                _ => None,
            })
            .collect()
    }

    /// Types `text` into the box without waiting for the debounce.
    fn type_without_waiting(header: &Entity<Header>, text: &str, window: &mut VisualTestContext) {
        let search = header.read_with(window, |header, _| header.search_box().clone());
        window.update(|window, cx| {
            search.update(cx, |state, cx| {
                state.set_value(text.to_owned(), window, cx);
                cx.emit(InputEvent::Change);
            });
        });
        window.run_until_parked();
    }

    #[gpui_kit::test]
    fn header_a_settled_search_sends_one_searched_request_per_page(cx: &mut TestAppContext) {
        let (header, _library, _store, requests, window) = header_over_both(cx);
        window.update(|window, cx| header.update(cx, |header, cx| header.set_page(TopPage::Store, window, cx)));
        window.run_until_parked();
        assert!(searched(&requests).is_empty(), "a page change alone sends nothing");

        // Keystrokes inside the debounce send nothing; the settled text goes out once, as typed and trimmed.
        type_without_waiting(&header, "T", window);
        type_without_waiting(&header, "Ta", window);
        type_without_waiting(&header, "  Tavern ", window);
        window.executor().advance_clock(DEBOUNCE / 2);
        window.run_until_parked();
        assert!(searched(&requests).is_empty(), "nothing is sent before the box settles");
        window.executor().advance_clock(DEBOUNCE);
        window.run_until_parked();
        assert_eq!(
            searched(&requests),
            [(SearchPageView::Store, "Tavern".to_owned())],
            "one request for the Store page"
        );

        // An emptied box and a blank box send nothing.
        type_into(&header, "", window);
        type_into(&header, "   ", window);
        assert!(searched(&requests).is_empty());

        // The same text typed again after clearing is a new search.
        type_into(&header, "Tavern", window);
        assert_eq!(searched(&requests), [(SearchPageView::Store, "Tavern".to_owned())]);
    }

    /// D-44: only a store search leaves the Portal; a Library search filters the Library and sends nothing.
    #[gpui_kit::test]
    fn header_a_library_search_sends_no_searched_request(cx: &mut TestAppContext) {
        let (header, library, _store, requests, window) = header_over_both(cx);

        type_without_waiting(&header, "  Rain ", window);
        window.executor().advance_clock(DEBOUNCE + Duration::from_millis(50));
        window.run_until_parked();
        assert_eq!(
            library.read_with(window, |library, _| library.query().to_owned()),
            "rain",
            "the Library still filters"
        );
        assert!(searched(&requests).is_empty(), "a Library search is not reported");

        type_into(&header, "", window);
        type_into(&header, "Rain", window);
        assert!(searched(&requests).is_empty(), "nor a second one");
    }

    /// The more menu's Import Theme on a header whose service link is up (`connected`) or down.
    fn menu_window(
        connected: bool,
        page: TopPage,
        cx: &mut TestAppContext,
    ) -> (&mut VisualTestContext, Receiver<PortalRequest>) {
        let (header, _library, _store, requests, window) = header_over_both(cx);
        window.update(|window, cx| {
            header.update(cx, |header, cx| {
                header.set_connected(connected, window, cx);
                header.set_page(page, window, cx);
            })
        });
        window.run_until_parked();
        (window, requests)
    }

    fn open_more_menu(window: &mut VisualTestContext) {
        let at = window
            .debug_bounds("header-more")
            .expect("the header has the more button")
            .center();
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    #[gpui_kit::test]
    fn import_menu_item_is_on_the_library_page_only_and_disabled_while_disconnected(cx: &mut TestAppContext) {
        // Connected on the Library page: the item is there and a click asks for the picker.
        let (window, _requests) = menu_window(true, TopPage::Library, cx);
        open_more_menu(window);
        assert!(
            window.debug_bounds("header-menu-import").is_some(),
            "the Library page lists Import Theme"
        );

        // Disconnected: the item is there and does nothing; the tooltip is the disconnected line.
        let (window, requests) = menu_window(false, TopPage::Library, cx);
        open_more_menu(window);
        let at = window
            .debug_bounds("header-menu-import")
            .expect("the item is listed while disconnected")
            .center();
        crate::i18n::test_log::start();
        window.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = crate::i18n::test_log::take();
        assert!(
            log.iter()
                .any(|(key, text)| key == "tooltip" && text.contains("Sucrose can't add themes until it is connected.")),
            "the reason is the tooltip: {log:?}"
        );
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
        assert!(
            !window.did_prompt_for_paths(),
            "a disabled Import Theme opens no picker"
        );
        assert!(requests.try_iter().next().is_none());

        // The Store page has no such item, but Help and About are there.
        let (window, _requests) = menu_window(true, TopPage::Store, cx);
        crate::i18n::test_log::start();
        open_more_menu(window);
        let log = crate::i18n::test_log::take();
        assert!(
            window.debug_bounds("header-menu-import").is_none(),
            "the Store page has no Import Theme"
        );
        assert!(
            log.iter().any(|(key, _)| key == "Portal.MainWindow.MenuHelp")
                && log.iter().any(|(key, _)| key == "Portal.MainWindow.MenuAbout"),
            "the menu opened: {log:?}"
        );
        assert!(!log.iter().any(|(key, _)| key == "Portal.MainWindow.MenuImport"));
    }

    #[gpui_kit::test]
    fn create_action_is_on_the_library_header_only_and_disabled_while_disconnected(cx: &mut TestAppContext) {
        // Connected on the Library page: the button follows the search box and a click opens the dialog on the tiles.
        let (window, _requests) = menu_window(true, TopPage::Library, cx);
        let search = window
            .debug_bounds("header-search")
            .expect("the header has the search box");
        let create = window
            .debug_bounds("header-create")
            .expect("the Library header has Create Wallpaper");
        assert!(
            search.right() <= create.left(),
            "Create Wallpaper comes after the search box"
        );
        let toggle = window.debug_bounds("header-more").expect("the more button");
        assert!(create.right() <= toggle.left(), "and before the buttons that follow it");
        window.simulate_click(create.center(), gpui_kit::Modifiers::none());
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        assert!(
            window.update(|window, cx| window.has_active_dialog(cx)),
            "a click opens the Create Theme dialog"
        );
        let step = window
            .update(|_, cx| crate::dialogs::create::open_form(cx))
            .map(|form| form.read_with(window, |form, _| form.step()));
        assert_eq!(
            step,
            Some(crate::dialogs::create::CreateStep::Types),
            "on the type tiles"
        );
        let close = window
            .debug_bounds("create-close")
            .expect("the dialog has Close")
            .center();
        window.simulate_click(close, gpui_kit::Modifiers::none());
        window.run_until_parked();

        // Disconnected: the button is there and does nothing; the tooltip is the disconnected line.
        let (window, requests) = menu_window(false, TopPage::Library, cx);
        let at = window
            .debug_bounds("header-create")
            .expect("the button is listed while disconnected")
            .center();
        crate::i18n::test_log::start();
        window.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = crate::i18n::test_log::take();
        assert!(
            log.iter()
                .any(|(key, text)| key == "tooltip" && text.contains("Sucrose can't add themes until it is connected.")),
            "the reason is the tooltip: {log:?}"
        );
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        assert!(
            !window.update(|window, cx| window.has_active_dialog(cx)),
            "a disabled Create Wallpaper opens nothing"
        );
        assert!(requests.try_iter().next().is_none());

        // Connected, the tooltip is the legacy one.
        let (window, _requests) = menu_window(true, TopPage::Library, cx);
        let at = window.debug_bounds("header-create").expect("the button").center();
        crate::i18n::test_log::start();
        window.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = crate::i18n::test_log::take();
        assert!(
            log.iter()
                .any(|(key, text)| key == "tooltip" && text == "Create Wallpaper"),
            "the legacy tooltip: {log:?}"
        );

        // The Store page has no Create Wallpaper.
        let (window, _requests) = menu_window(true, TopPage::Store, cx);
        assert!(
            window.debug_bounds("header-create").is_none(),
            "the Store page has no Create Wallpaper"
        );
    }

    #[gpui_kit::test]
    fn cycling_dialog_opens_from_the_header_and_the_switch_saves_at_once(cx: &mut TestAppContext) {
        use sucrose_core::settings::DisplayScreenType;
        use sucrose_ipc::portal::{CyclingView, PortalSettings, RuleState, RuntimeState, SettingChange};

        let (header, _library, _store, requests, window) = header_over_both(cx);
        window.update(|_, cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        let broadcast = PortalSettings {
            display_screen_type: DisplayScreenType::PerDisplay,
            ..PortalSettings::default()
        };
        let state = RuntimeState {
            selected: None,
            running: false,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: false,
            running_engines: Vec::new(),
            displays: Vec::new(),
        };
        let cycling = header.read_with(window, |header, _| header.cycling());
        window.update(|window, cx| {
            header.update(cx, |header, cx| header.set_connected(true, window, cx));
            cycling.update(cx, |cycling, cx| cycling.load(&broadcast, &state, window, cx));
        });
        window.run_until_parked();

        // The button follows Create Wallpaper and a click opens the dialog.
        let create = window.debug_bounds("header-create").expect("Create Wallpaper");
        let button = window
            .debug_bounds("header-cycling")
            .expect("the header has Wallpaper Cycling");
        let toggle = window.debug_bounds("header-more").expect("the more button");
        assert!(
            create.right() <= button.left(),
            "Wallpaper Cycling comes after Create Wallpaper"
        );
        assert!(button.right() <= toggle.left(), "and before the buttons that follow it");
        window.simulate_click(button.center(), gpui_kit::Modifiers::none());
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        assert!(
            window.update(|window, cx| window.has_active_dialog(cx)),
            "a click opens the Wallpaper Cycling dialog"
        );
        assert!(
            window.debug_bounds("cycling-status").is_none(),
            "cycling is off: no status line"
        );

        // The switch sends the change at once and shows only what the service broadcast.
        let _ = requests.try_iter().count();
        let switch = window
            .debug_bounds("cycling-switch")
            .expect("the dialog has the switch");
        window.simulate_click(switch.center(), gpui_kit::Modifiers::none());
        window.run_until_parked();
        let changes: Vec<SettingChange> = requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::Change(change) => Some(change),
                _ => None,
            })
            .collect();
        assert_eq!(changes, [SettingChange::CyclingActive(true)]);
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        assert!(
            window.debug_bounds("cycling-status").is_none(),
            "nothing changed before the broadcast"
        );

        // The broadcast and the service's view bring the line with the next change.
        let on = PortalSettings {
            cycling_active: true,
            ..broadcast
        };
        window.update(|window, cx| {
            cycling.update(cx, |cycling, cx| {
                cycling.on_setting(&on, &SettingChange::CyclingActive(true), window, cx);
                cycling.set_view(
                    CyclingView {
                        next_in_ms: Some(90_000),
                        ..CyclingView::default()
                    },
                    cx,
                );
            });
        });
        window.run_until_parked();
        assert!(
            window.debug_bounds("cycling-status").is_some(),
            "cycling is on: the status line"
        );
    }

    #[gpui_kit::test]
    fn header_wallpaper_cycling_is_hidden_on_the_store_and_disabled_while_disconnected(cx: &mut TestAppContext) {
        // Connected on the Library page: the button is there.
        let (window, _requests) = menu_window(true, TopPage::Library, cx);
        assert!(
            window.debug_bounds("header-cycling").is_some(),
            "the Library header has Wallpaper Cycling"
        );
        let at = window.debug_bounds("header-cycling").expect("the button").center();
        crate::i18n::test_log::start();
        window.simulate_mouse_move(at, None, gpui_kit::Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = crate::i18n::test_log::take();
        assert!(
            log.iter()
                .any(|(key, text)| key == "tooltip" && text == "Wallpaper Cycling"),
            "the legacy tooltip: {log:?}"
        );

        // Disconnected: the button is there and does nothing.
        let (window, requests) = menu_window(false, TopPage::Library, cx);
        let at = window
            .debug_bounds("header-cycling")
            .expect("the button is listed while disconnected")
            .center();
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        assert!(
            !window.update(|window, cx| window.has_active_dialog(cx)),
            "a disabled Wallpaper Cycling opens nothing"
        );
        assert!(requests.try_iter().next().is_none());

        // The Store page has no Wallpaper Cycling.
        let (window, _requests) = menu_window(true, TopPage::Store, cx);
        assert!(
            window.debug_bounds("header-cycling").is_none(),
            "the Store page has no Wallpaper Cycling"
        );
    }

    #[gpui_kit::test]
    fn create_action_fits_the_900_px_header_in_english_and_german(cx: &mut TestAppContext) {
        for code in ["EN", "DE"] {
            cx.update(gpui_kit::init);
            cx.update(|cx| {
                let language = Language::from_code(code).expect("one of the 25 languages");
                i18n::apply_language(language, Source::Settings, cx);
            });
            let (link, _requests) = ServiceLink::recording();
            let (_, window) = cx.add_window_view(move |window, cx| {
                let library = cx.new(|cx| LibraryView::new(link.clone(), window, cx));
                let store = cx.new(|cx| StoreView::new(link.clone(), CacheLayout::new(Path::new("")), window, cx));
                let display = cx.new(|cx| DisplayPreferences::new(link.clone(), library.clone(), cx));
                let header = cx.new(|cx| Header::new(library, store, display, link, Mode::Library, window, cx));
                Root::new(header, window, cx)
            });
            window.simulate_resize(size(px(900.), px(600.)));
            window.run_until_parked();
            let tab = window.debug_bounds("header-store-tab").expect("the Store tab");
            let search = window.debug_bounds("header-search").expect("the search box");
            let create = window.debug_bounds("header-create").expect("Create Wallpaper");
            let gear = window.debug_bounds("header-settings-gear").expect("the gear");
            assert!(
                tab.right() <= search.left(),
                "{code}: the tabs end before the search box {tab:?} {search:?}"
            );
            assert!(
                search.right() <= create.left(),
                "{code}: the search box ends before Create Wallpaper {search:?} {create:?}"
            );
            assert!(
                f32::from(gear.right()) <= 900.,
                "{code}: the gear is inside the window {gear:?}"
            );
            assert!(
                f32::from(search.size.width) >= 200.,
                "{code}: the search box keeps its least width {search:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn import_menu_item_opens_the_picker_and_sends_the_picked_paths_in_order(cx: &mut TestAppContext) {
        let (window, requests) = menu_window(true, TopPage::Library, cx);
        open_more_menu(window);
        let at = window
            .debug_bounds("header-menu-import")
            .expect("the item is listed")
            .center();

        // A cancelled picker does nothing.
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
        assert!(window.did_prompt_for_paths(), "the native picker was asked for");
        window.simulate_path_prompt_response(|_| None);
        window.run_until_parked();
        assert!(requests.try_iter().next().is_none(), "cancelled: nothing is sent");
        assert!(
            !window.update(|window, cx| window.has_active_dialog(cx)),
            "cancelled: no dialog"
        );

        open_more_menu(window);
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
        let picked: Vec<std::path::PathBuf> = (0..150)
            .map(|index| std::path::PathBuf::from(format!("C:\\Themes\\theme-{index:03}.zip")))
            .collect();
        let answer = picked.clone();
        window.simulate_path_prompt_response(move |options| {
            assert!(
                options.files && options.multiple && !options.directories,
                "several files, no folder"
            );
            assert_eq!(options.prompt.as_deref(), Some("Select Theme Files"));
            Some(answer.clone())
        });
        window.run_until_parked();

        let asked: Vec<Vec<String>> = requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::ImportThemes { paths } => Some(paths),
                _ => None,
            })
            .collect();
        assert_eq!(asked.iter().map(Vec::len).collect::<Vec<_>>(), [100, 50]);
        let flat: Vec<String> = asked.concat();
        let wanted: Vec<String> = picked.iter().map(|path| path.to_string_lossy().into_owned()).collect();
        assert_eq!(flat, wanted, "the paths are sent in the order picked");
        assert!(
            window.update(|window, cx| window.has_active_dialog(cx)),
            "the Theme Import dialog opened"
        );
    }

    #[test]
    fn premium_is_a_page_of_the_official_site_over_https() {
        assert_eq!(PREMIUM_URL, format!("{}/premium", urls::OFFICIAL));
        assert!(PREMIUM_URL.starts_with("https://"));
    }

    #[test]
    fn theme_toggle_asks_for_the_opposite_of_what_is_shown() {
        assert_eq!(toggle_target(true), ThemeMode::Light);
        assert_eq!(toggle_target(false), ThemeMode::Dark);
    }

    #[test]
    fn search_text_is_trimmed_and_lowercased() {
        assert_eq!(normalize_query("  Sea NIGHT "), "sea night");
        assert_eq!(normalize_query("   "), "");
        assert_eq!(normalize_query(""), "");
    }

    #[test]
    fn search_text_is_cut_to_twenty_characters_not_bytes() {
        assert_eq!(normalize_query(&"a".repeat(30)), "a".repeat(SEARCH_MAX_CHARS));
        // Each of these is two bytes: the cut counts characters.
        assert_eq!(normalize_query(&"é".repeat(25)), "é".repeat(SEARCH_MAX_CHARS));
        assert_eq!(normalize_query(&"é".repeat(25)).chars().count(), SEARCH_MAX_CHARS);
    }
}

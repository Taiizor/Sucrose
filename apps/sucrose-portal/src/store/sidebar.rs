//! The category sidebar of the store page (STOR-03, UI-SPEC "Store page (Round B)"): "All" first with the House icon, then the
//! categories of the index sorted by their localized names in the alphabetical order of the UI language (D-057), each with
//! the Lucide icon that stands for the legacy icon of `Internal.CategoryIcons` (Image when a category has none). The sidebar is 240 px wide, and 56 px with only the icons
//! below a window width of 1000 px; its end edge carries a 1 px border and the selected row a 3 px indicator at its start
//! edge, both through the theme helpers so Arabic and Hebrew mirror them.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, skeleton::Skeleton, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::collation::Collation;
use sucrose_store::StoreIndex;

use super::browse::{category_text_key, visible_categories};
use crate::{
    i18n::{applied_locale, tr, tr_plain},
    theme::{self, Mirror as _, own_direction, text_tooltip},
};

/// The width of the sidebar with the names.
pub const WIDE: f32 = 240.0;
/// The width of the sidebar with only the icons.
pub const COLLAPSED: f32 = 56.0;
/// The window width under which the sidebar shows only its icons.
pub const COLLAPSE_BELOW: f32 = 1000.0;
/// The height of one row.
const ROW_HEIGHT: f32 = 40.0;
/// How many skeleton rows the first load shows.
const SKELETON_ROWS: usize = 8;

/// Whether a window of `window_width` logical pixels shows the sidebar with icons only.
pub fn collapsed(window_width: f32) -> bool {
    window_width < COLLAPSE_BELOW
}

/// The width of the sidebar in a window of `window_width` logical pixels.
pub fn width_for(window_width: f32) -> f32 {
    if collapsed(window_width) { COLLAPSED } else { WIDE }
}

/// One row of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The category key of the index; `None` is the "All" row.
    pub key: Option<String>,
    /// The name as drawn (isolated in a right-to-left language).
    pub name: SharedString,
    /// The name as plain text, for the accessible name and the sort (the tooltip says the name as drawn).
    pub plain: String,
    /// The icon.
    pub icon: IconName,
}

/// What a click on a row does: it gets the category key, `None` for "All".
pub type SelectHandler = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

/// A key the sidebar answers while it has the keyboard focus (UI-SPEC Keyboard): the whole list is one tab stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Home,
    End,
    Enter,
}

impl Key {
    /// The key a GPUI key name stands for.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "home" => Some(Self::Home),
            "end" => Some(Self::End),
            "enter" => Some(Self::Enter),
            _ => None,
        }
    }
}

/// What a key does in the sidebar.
pub type KeyHandler = Rc<dyn Fn(Key, &mut Window, &mut App)>;

/// The row the keyboard cursor is on after `key`, from row `current` of `len` rows: Up and Down move one row and stop at the
/// ends, Home and End jump, Enter stays where it is.
pub fn step(key: Key, current: usize, len: usize) -> usize {
    let last = len.saturating_sub(1);
    match key {
        Key::Up => current.saturating_sub(1).min(last),
        Key::Down => (current + 1).min(last),
        Key::Home => 0,
        Key::End => last,
        Key::Enter => current.min(last),
    }
}

/// The keyboard of the sidebar: its focus handle, the row the cursor is on while the sidebar has the focus, and what a key does.
pub struct Keyboard<'a> {
    pub focus: &'a FocusHandle,
    pub cursor: Option<usize>,
    pub on_key: &'a KeyHandler,
}

/// The Lucide icon of a category: the legacy icon of `Internal.CategoryIcons` ported to the nearest Lucide drawing; a
/// category the legacy map does not know gets Image (the legacy default icon was a wallpaper).
pub fn icon_for(category: &str) -> IconName {
    match category {
        "Brands" => IconName::Tag,
        "Game" => IconName::Gamepad2,
        "Love" => IconName::Heart,
        "Time" => IconName::Clock,
        "Retro" => IconName::Palette,
        "Sports" => IconName::Trophy,
        "Software" => IconName::Code,
        "Fantasy" => IconName::Crown,
        "Line Art" => IconName::Spline,
        "Galaxy" => IconName::Rocket,
        "Persons" => IconName::User,
        "Anime" => IconName::Clapperboard,
        "Halloween" => IconName::Ghost,
        "Science" => IconName::FlaskConical,
        "Music" => IconName::Music,
        "Nature" => IconName::Leaf,
        "Workshop" => IconName::Wrench,
        "Abstract" => IconName::Shapes,
        "Animals" => IconName::Cat,
        "Cute" => IconName::Rabbit,
        "Seasons" => IconName::TreeDeciduous,
        "Colorful" => IconName::Lightbulb,
        "Digital Art" => IconName::Tablet,
        "Medieval" => IconName::Hourglass,
        "Vehicles" => IconName::Car,
        "Comic Books" => IconName::BookOpen,
        "Food and Drinks" => IconName::Utensils,
        "Dynamic" => IconName::Zap,
        "Horror" => IconName::Skull,
        "Lifestyle" => IconName::Sofa,
        "System" => IconName::Cpu,
        "Fashion" => IconName::Shirt,
        "Holidays" => IconName::TreePalm,
        "Animation" => IconName::Sparkles,
        "Cities and Places" => IconName::Building2,
        "Education" => IconName::GraduationCap,
        "Film and TV" => IconName::Tv,
        "Technology" => IconName::Smartphone,
        "Pixel Art" => IconName::PenTool,
        "Science Fiction" => IconName::Brain,
        "Black and White" => IconName::Contrast,
        "Sky" => IconName::CloudSun,
        "Geometric Patterns" => IconName::Triangle,
        "Underwater and Marine" => IconName::Fish,
        "Ambience" => IconName::Headphones,
        "Colorful Gradients" => IconName::PaintBucket,
        "Landscape" => IconName::Mountain,
        "Clouds and Skies" => IconName::Cloud,
        "Enchanted Forests" => IconName::TreePine,
        "Minimalist" => IconName::Minimize2,
        "Kids and Cartoon" => IconName::Baby,
        _ => IconName::Image,
    }
}

/// The name of a category in the language of the Portal: the text of `Portal.Category.<key without spaces>`, and the key
/// itself only when the Portal has no text for it (a category the server added after this build). A name from the store
/// never goes through as markup, and the raw key is drawn in its own direction.
pub fn category_name(category: &str) -> (SharedString, String) {
    let key = category_text_key(category);
    let plain = tr_plain(&key);
    if plain.is_empty() || plain == key || plain.ends_with(&key) {
        (own_direction(category), category.to_owned())
    } else {
        (tr(&key), plain)
    }
}

/// The rows for `index`: "All" first, then the visible categories sorted by their localized names in the alphabetical
/// order of the language of the texts (the legacy menu sorted the text of its items with the culture comparison of the UI
/// language, D-057); two categories with the same name keep the order of the index.
pub fn items(index: &StoreIndex, adult: bool) -> Vec<Item> {
    let mut rows: Vec<Item> = visible_categories(index, adult)
        .into_iter()
        .map(|category| {
            let (name, plain) = category_name(&category.key);
            Item {
                key: Some(category.key.clone()),
                name,
                plain,
                icon: icon_for(&category.key),
            }
        })
        .collect();
    // `sort_by` is stable, so equal names keep the order of the index.
    let collation = Collation::new(&applied_locale());
    rows.sort_by(|a, b| collation.compare(&a.plain, &b.plain));
    let all = tr("Portal.Category.All");
    rows.insert(
        0,
        Item {
            key: None,
            name: all,
            plain: tr_plain("Portal.Category.All"),
            icon: IconName::House,
        },
    );
    rows
}

/// One row, `selected` when it is the category on show.
fn row(
    position: usize,
    item: &Item,
    selected: bool,
    cursor: bool,
    collapsed: bool,
    on_select: &SelectHandler,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let key = item.key.clone();
    let on_select = Rc::clone(on_select);
    let label = SharedString::from(item.plain.clone());
    let mut row = div()
        .id(("store-category", position))
        .relative()
        .flex_none()
        .w_full()
        .h(px(ROW_HEIGHT))
        .rounded(px(6.))
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(label)
        .hover(|style| style.bg(theme.secondary_hover))
        .on_click(move |_, window, cx| on_select(key.clone(), window, cx))
        // The tooltip is the name as the row draws it (a name the Portal draws in the UI's language).
        .tooltip(text_tooltip(item.name.clone()));
    if selected {
        row = row
            .bg(theme.secondary_active)
            .debug_selector(|| "store-category-selected".to_string());
    }
    if cursor {
        // The keyboard cursor: the same 2 px accent ring the focused cards have.
        row = row.border_2().border_color(theme.primary);
    }
    let icon = Icon::new(item.icon).with_size(px(16.)).text_color(theme.foreground);
    let content = if collapsed {
        theme::row().size_full().items_center().justify_center().child(icon)
    } else {
        theme::row()
            .size_full()
            .items_center()
            .gap_3()
            .px_3()
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(14.))
                    .text_color(theme.foreground)
                    .text_start()
                    .truncate()
                    .child(item.name.clone()),
            )
    };
    row.child(content)
        .when(selected, |row| {
            // The 3 px accent indicator at the start edge of the row.
            row.child(
                div()
                    .debug_selector(|| "store-indicator".to_string())
                    .absolute()
                    .inset_start(px(0.))
                    .top(px(8.))
                    .bottom(px(8.))
                    .w(px(3.))
                    .rounded_full()
                    .bg(theme.primary),
            )
        })
        .into_any_element()
}

/// The sidebar: a secondary surface at 55 % with a 1 px border on its end edge, scrolling when the rows do not fit.
fn frame(width: f32, rows: Vec<AnyElement>, keyboard: Option<Keyboard<'_>>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let keys = keyboard.map(|keyboard| (keyboard.focus.clone(), Rc::clone(keyboard.on_key)));
    v_flex()
        .debug_selector(|| "store-sidebar".to_string())
        .flex_none()
        .w(px(width))
        .h_full()
        .bg(theme.secondary.opacity(0.55))
        .border_end(px(1.))
        .border_color(theme.border)
        .child(
            v_flex()
                .id("store-sidebar-scroll")
                .size_full()
                .overflow_y_scroll()
                .gap_1()
                .p_2()
                .when_some(keys, |list, (focus, on_key)| {
                    list.track_focus(&focus)
                        .tab_stop(true)
                        .on_key_down(move |event, window, cx| {
                            if let Some(key) = Key::from_key(&event.keystroke.key) {
                                cx.stop_propagation();
                                on_key(key, window, cx);
                            }
                        })
                })
                .children(rows),
        )
        .into_any_element()
}

/// The sidebar with `items`; `selected` is the category on show (`None` is All).
pub fn render(
    items: &[Item],
    selected: Option<&str>,
    collapsed: bool,
    width: f32,
    on_select: &SelectHandler,
    keyboard: Keyboard<'_>,
    cx: &App,
) -> AnyElement {
    let cursor = keyboard.cursor;
    let rows = items
        .iter()
        .enumerate()
        .map(|(position, item)| {
            row(
                position,
                item,
                item.key.as_deref() == selected,
                cursor == Some(position),
                collapsed,
                on_select,
                cx,
            )
        })
        .collect();
    frame(width, rows, Some(keyboard), cx)
}

/// The sidebar of the first load: skeleton rows and no text.
pub fn skeleton(width: f32, cx: &App) -> AnyElement {
    let rows = (0..SKELETON_ROWS)
        .map(|_| {
            Skeleton::new()
                .flex_none()
                .w_full()
                .h(px(ROW_HEIGHT))
                .rounded(px(6.))
                .into_any_element()
        })
        .collect();
    frame(width, rows, None, cx)
}

#[cfg(test)]
mod tests {
    use gpui_kit::assets::IconName;
    use sucrose_store::{CategoryEntry, StoreIndex, WallpaperEntry};

    use super::{COLLAPSED, WIDE, collapsed, icon_for, items, width_for};
    use crate::i18n::test_log;

    fn wallpaper(key: &str, adult: bool) -> WallpaperEntry {
        WallpaperEntry {
            key: key.to_owned(),
            size: 1,
            adult,
            live: "p.gif".to_owned(),
            cover: "c.jpg".to_owned(),
            source: "src/X".to_owned(),
            pattern: None,
        }
    }

    fn index(keys: &[&str]) -> StoreIndex {
        StoreIndex {
            categories: keys
                .iter()
                .map(|key| CategoryEntry {
                    key: (*key).to_owned(),
                    wallpapers: vec![wallpaper("w", false)],
                })
                .collect(),
        }
    }

    #[test]
    fn store_sidebar_keys_move_one_row_jump_and_stop_at_the_ends() {
        use super::{Key, step};
        assert_eq!(step(Key::Down, 0, 5), 1);
        assert_eq!(step(Key::Down, 4, 5), 4, "Down stops at the last row");
        assert_eq!(step(Key::Up, 3, 5), 2);
        assert_eq!(step(Key::Up, 0, 5), 0, "Up stops at the first row");
        assert_eq!(step(Key::Home, 3, 5), 0);
        assert_eq!(step(Key::End, 1, 5), 4);
        assert_eq!(step(Key::Enter, 2, 5), 2);
        assert_eq!(step(Key::Down, 0, 0), 0, "an empty list has no row to move to");
        for (name, key) in [
            ("up", Key::Up),
            ("down", Key::Down),
            ("home", Key::Home),
            ("end", Key::End),
            ("enter", Key::Enter),
        ] {
            assert_eq!(Key::from_key(name), Some(key));
        }
        assert_eq!(Key::from_key("tab"), None, "Tab leaves the list");
    }

    #[test]
    fn store_sidebar_collapses_below_one_thousand_pixels() {
        assert!(collapsed(999.0));
        assert!(!collapsed(1000.0));
        assert_eq!(width_for(900.0), COLLAPSED);
        assert_eq!(width_for(1200.0), WIDE);
    }

    #[test]
    fn store_icons_follow_the_legacy_map_with_image_as_the_default() {
        assert_eq!(icon_for("Anime"), IconName::Clapperboard);
        assert_eq!(icon_for("Line Art"), IconName::Spline);
        assert_eq!(icon_for("Film and TV"), IconName::Tv);
        assert_eq!(icon_for("A Category Of The Future"), IconName::Image);
    }

    #[test]
    fn store_sidebar_lists_all_first_then_the_categories_by_their_names() {
        test_log::set_locale("en");
        let rows = items(&index(&["Sky", "Anime", "Abstract", "Line Art"]), true);
        let plain: Vec<&str> = rows.iter().map(|row| row.plain.as_str()).collect();
        assert_eq!(plain, ["All", "Abstract", "Anime", "Line Art", "Sky"]);
        assert_eq!(rows[0].key, None, "All is the first row");
        assert_eq!(rows[0].icon, IconName::House);
        assert_eq!(rows[1].key.as_deref(), Some("Abstract"));
    }

    #[test]
    fn store_sidebar_sorts_by_the_alphabet_of_the_ui_language() {
        // 05-33 finding D1: in a Turkish Portal the names starting with Ç and Ş came after Zaman (code point order); the
        // legacy menu used the culture comparison of the UI language (D-057).
        test_log::set_locale("tr");
        let rows = items(
            &index(&[
                "Time",
                "Temple",
                "Cities and Places",
                "Superheroes",
                "Patterns and Textures",
                "Comic Books",
                "Halloween",
            ]),
            true,
        );
        let plain: Vec<&str> = rows.iter().map(|row| row.plain.as_str()).collect();
        assert_eq!(
            plain,
            [
                "Tümü",
                "Cadılar Bayramı",
                "Çizgi Romanlar",
                "Desenler ve Dokular",
                "Süper Kahramanlar",
                "Şehirler ve Yerler",
                "Tapınak",
                "Zaman",
            ]
        );
        assert_eq!(rows[2].key.as_deref(), Some("Comic Books"));
    }

    #[test]
    fn store_sidebar_names_a_category_the_portal_has_no_text_for_by_its_key() {
        test_log::set_locale("en");
        let rows = items(&index(&["Brand New Category"]), true);
        assert_eq!(rows[1].plain, "Brand New Category");
        assert_eq!(rows[1].icon, IconName::Image);
    }

    /// A sidebar of the given rows with the one called `selected` marked.
    struct SidebarHost {
        items: Vec<super::Item>,
        selected: Option<String>,
        focus: gpui_kit::FocusHandle,
    }

    impl gpui_kit::Render for SidebarHost {
        fn render(&mut self, _: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
            let on_select: super::SelectHandler = std::rc::Rc::new(|_, _, _| {});
            let on_key: super::KeyHandler = std::rc::Rc::new(|_, _, _| {});
            super::render(
                &self.items,
                self.selected.as_deref(),
                false,
                super::WIDE,
                &on_select,
                super::Keyboard {
                    focus: &self.focus,
                    cursor: None,
                    on_key: &on_key,
                },
                cx,
            )
        }
    }

    #[gpui_kit::test]
    fn store_sidebar_category_tooltip_is_the_drawn_name(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::Modifiers;
        cx.update(gpui_kit::init);
        for (code, right) in [("ar", true), ("en", false)] {
            test_log::set_locale(code);
            let rows = items(&index(&["Anime"]), true);
            let anime = rows[1].clone();
            assert_eq!(rows[1].key.as_deref(), Some("Anime"));
            assert!(!anime.plain.contains('\u{202B}'), "{code}: the plain name stays plain");
            if right {
                assert!(
                    anime.name.starts_with('\u{202B}'),
                    "{code}: the drawn name is an embedded run"
                );
            }
            let (_, window) = cx.add_window_view(|_, cx| SidebarHost {
                items: rows,
                selected: Some("Anime".to_owned()),
                focus: cx.focus_handle(),
            });
            window.run_until_parked();
            window.update(|window, cx| _ = window.draw(cx));
            let at = window
                .debug_bounds("store-category-selected")
                .expect("the selected row is drawn")
                .center();
            test_log::start();
            window.simulate_mouse_move(at, None, Modifiers::none());
            window.executor().advance_clock(std::time::Duration::from_secs(1));
            window.run_until_parked();
            let log = test_log::take();
            let of = |key: &str| -> Vec<String> {
                log.iter()
                    .filter(|(logged, _)| logged == key)
                    .map(|(_, text)| text.clone())
                    .collect()
            };
            assert_eq!(
                of("tooltip"),
                vec![anime.name.to_string()],
                "{code}: the tooltip is the drawn name"
            );
            assert_eq!(
                of("tooltip-align"),
                vec![(if right { "right" } else { "left" }).to_owned()],
                "{code}"
            );
        }
        test_log::set_locale("en");
    }

    #[test]
    fn store_sidebar_leaves_out_what_the_adult_setting_hides() {
        let mut data = index(&["Sky"]);
        data.categories.push(CategoryEntry {
            key: "Night".to_owned(),
            wallpapers: vec![wallpaper("x", true)],
        });
        test_log::set_locale("en");
        assert_eq!(items(&data, true).len(), 3);
        assert_eq!(items(&data, false).len(), 2);
    }
}

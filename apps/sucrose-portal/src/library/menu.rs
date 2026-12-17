//! The library card menu (LIB-05, UI-SPEC "Library card menu"): it opens on a right click at the pointer, from the More button
//! of the card and with Shift+F10 or the Menu key while the card has the focus.
//!
//! The items, in the order of the UI-SPEC: Review Theme, a separator, Use, Customize, Add to Cycle or Remove from Cycle (Round D, only while
//! cycling is on), a separator, Show in Folder, Share Theme (Round C,
//! THEM-05), Edit Theme (Round C, THEM-02), a separator, Delete Theme (Round C, D-27: last, in the destructive color, unavailable while
//! the theme plays). The cycle item shows only while cycling is on and its label follows the skip list the service broadcast, a menu that was
//! opened keeps the item of the list it was opened with. The Lock Screen item (Round F, DESK-10) stands after Use for Video and Gif
//! themes only, and only where the platform offers a lock screen: it is absent on the other types and on macOS and Linux, never a
//! disabled placeholder. It needs the service, so it is disabled with the not-connected tooltip of Use while the service is away.
//!
//! Use is the card's own Use: it reads the same state (`card::use_state`), shows its legacy suffix (Selected, Incompatible,
//! Closed, Paused, Unavailable) and the reason as a tooltip, and a choice goes through the same handler as a click on the card.
//! Customize is enabled exactly when the card draws its Customize icon, and otherwise stays visible with its reason.
//! Review Theme and Show in Folder read the library only and work while the service is away.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::card::{CardUse, CustomizeHandler, DisabledReason, UseHandler};
use crate::{
    i18n::{composed_line, tr},
    theme::{Mirror as _, text_tooltip},
};

/// What a menu item that is not Use or Customize does.
pub type ActionHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// What the items that belong to the library page and not to the card do.
pub struct MenuActions {
    /// Review Theme: opens the Theme Review dialog of the card's theme.
    pub on_review: ActionHandler,
    /// Show in Folder: opens the theme's folder in the OS file manager.
    pub on_folder: ActionHandler,
    /// Share Theme: opens the Theme Sharing dialog of the card's theme.
    pub on_share: ActionHandler,
    /// Edit Theme: opens the Edit Theme dialog of the card's theme.
    pub on_edit: ActionHandler,
    /// Delete Theme: opens the Delete Theme confirmation of the card's theme.
    pub on_delete: ActionHandler,
    /// Add to Cycle or Remove from Cycle; none while cycling is off.
    pub cycle: Option<CycleItem>,
    /// Whether the theme plays now (it is selected and running, or a monitor plays it): Delete Theme is unavailable and says why.
    pub playing: bool,
    /// Lock Screen (Video and Gif themes, where the platform has a lock screen); none for the other cards.
    pub lock: Option<LockItem>,
}

/// The Lock Screen item of a card (DESK-10): whether this theme is the lock screen's medium now, whether the service is connected, and
/// what the choice does.
#[derive(Clone)]
pub struct LockItem {
    /// The theme is the medium of the lock screen (live or a picture): the label carries the suffix (Selected).
    pub selected: bool,
    /// Whether the service is connected: the dialog needs it, so the item is disabled with the not-connected tooltip while it is away.
    pub connected: bool,
    /// Opens the Lock Screen dialog of the card's theme.
    pub on_open: ActionHandler,
}

impl LockItem {
    /// The label: Lock Screen, with the legacy suffix of Use (Selected) when the theme is the current medium. One line, so in a
    /// right-to-left language it is one run.
    pub fn label(&self) -> SharedString {
        if self.selected {
            SharedString::from(composed_line(&format!(
                "{} ({})",
                tr("Portal.LibraryCard.MenuLockScreen"),
                tr("Portal.LibraryCard.Selected")
            )))
        } else {
            tr("Portal.LibraryCard.MenuLockScreen")
        }
    }
}

/// The cycle item of a card (LIB-05, SVC-01): whether cycling skips the theme now, as the service broadcast it, and what the choice
/// does (it sends the opposite). A menu keeps the item of the list it was opened with; the next opening follows the broadcast.
#[derive(Clone)]
pub struct CycleItem {
    /// Whether the theme is in the skip list: the item reads Add to Cycle, else Remove from Cycle.
    pub skipped: bool,
    /// Sends the change.
    pub on_toggle: ActionHandler,
}

/// Everything the menu of one card needs, shared by the right click menu and the More button.
pub(super) struct MenuSpec {
    /// The position of the card, for element ids.
    pub index: usize,
    /// Whether Use works on the card and, when it does not, why.
    pub state: CardUse,
    /// Use: the same handler a click on the card runs; it checks again whether Use is allowed.
    pub on_use: UseHandler,
    /// Customize: present exactly when the card draws its Customize icon.
    pub customize: Option<CustomizeHandler>,
    /// Review Theme and Show in Folder.
    pub actions: MenuActions,
}

/// The label of Use: the plain word, or the word with the suffix of the reason it is unavailable.
fn use_label(state: CardUse) -> SharedString {
    match state {
        CardUse::Enabled => tr("Portal.LibraryCard.MenuUse"),
        CardUse::Disabled(reason) => reason.menu_label(),
    }
}

/// One item drawn as an element, so the view tests find it by its mark. The element carries its tooltip: the reason an item is
/// unavailable, else its own label, which shows the whole text of a label the menu width cuts. `tone` colors the icon and the
/// text (Delete Theme: the destructive color).
#[allow(
    clippy::too_many_arguments,
    reason = "one flat call per menu item reads better than a spec struct for eight values"
)]
fn item(
    id: &'static str,
    index: usize,
    label: SharedString,
    tip: Option<SharedString>,
    icon: IconName,
    tone: Option<Hsla>,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> PopupMenuItem {
    let accessible = label.clone();
    let tip = tip.unwrap_or_else(|| label.clone());
    let icon = match tone {
        Some(color) => Icon::new(icon).text_color(color),
        None => Icon::new(icon),
    };
    PopupMenuItem::element(move |_, _| {
        div()
            .id((id, index))
            .debug_selector(move || format!("{id}-{index}"))
            .w_full()
            .truncate()
            .when_some(tone, |element, color| element.text_color(color))
            .child(label.clone())
            .tooltip(text_tooltip(tip.clone()))
    })
    .icon(icon)
    .accessibility_label(accessible)
    .disabled(!enabled)
    .on_click(move |_, window, cx| on_click(window, cx))
}

/// The card menu: Review Theme, Use, Lock Screen, Customize, Show in Folder, Share Theme, Edit Theme and Delete Theme, in the order of the UI-SPEC.
pub(super) fn card_menu(menu: PopupMenu, spec: &MenuSpec, cx: &App) -> PopupMenu {
    let index = spec.index;
    let on_review = Rc::clone(&spec.actions.on_review);
    let on_folder = Rc::clone(&spec.actions.on_folder);
    let on_share = Rc::clone(&spec.actions.on_share);
    let on_edit = Rc::clone(&spec.actions.on_edit);
    let on_delete = Rc::clone(&spec.actions.on_delete);
    let destructive = cx.theme().danger;
    let delete_tip = spec.actions.playing.then(|| tr("Portal.LibraryCard.DeletePlaying"));
    let on_use = Rc::clone(&spec.on_use);
    let customize = spec.customize.clone();
    let use_tip = match spec.state {
        CardUse::Enabled => None,
        CardUse::Disabled(reason) => Some(reason.tooltip()),
    };
    let customize_tip = customize.is_none().then(|| tr("Portal.LibraryCard.CustomizeNone"));
    let cycle = spec.actions.cycle.clone();
    let lock = spec.actions.lock.clone();
    menu.min_w(px(200.))
        .max_w(px(280.))
        .item(item(
            "library-menu-review",
            index,
            tr("Portal.LibraryCard.MenuReview"),
            None,
            IconName::Eye,
            None,
            true,
            move |window, cx| on_review(window, cx),
        ))
        .separator()
        .item(item(
            "library-menu-use",
            index,
            use_label(spec.state),
            use_tip,
            IconName::Play,
            None,
            spec.state.is_enabled(),
            move |window, cx| on_use(window, cx),
        ))
        .when_some(lock, |menu, lock| {
            let (label, connected) = (lock.label(), lock.connected);
            let tip = (!connected).then(|| DisabledReason::Unavailable.tooltip());
            let open = Rc::clone(&lock.on_open);
            menu.item(item(
                "library-menu-lock",
                index,
                label,
                tip,
                IconName::Lock,
                None,
                connected,
                move |window, cx| open(window, cx),
            ))
        })
        .item(item(
            "library-menu-customize",
            index,
            tr("Portal.LibraryCard.MenuCustomize"),
            customize_tip,
            IconName::SlidersHorizontal,
            None,
            customize.is_some(),
            move |window, cx| {
                if let Some(customize) = &customize {
                    customize(window, cx);
                }
            },
        ))
        .when_some(cycle, |menu, cycle| {
            let label = tr(if cycle.skipped {
                "Portal.LibraryCard.MenuCyclingAdd"
            } else {
                "Portal.LibraryCard.MenuCyclingRemove"
            });
            let toggle = cycle.on_toggle;
            menu.item(item(
                "library-menu-cycle",
                index,
                label,
                None,
                IconName::Repeat,
                None,
                true,
                move |window, cx| toggle(window, cx),
            ))
        })
        .separator()
        .item(item(
            "library-menu-folder",
            index,
            tr("Portal.LibraryCard.MenuFind"),
            None,
            IconName::FolderOpen,
            None,
            true,
            move |window, cx| on_folder(window, cx),
        ))
        .item(item(
            "library-menu-share",
            index,
            tr("Portal.LibraryCard.MenuShare"),
            None,
            IconName::Share2,
            None,
            true,
            move |window, cx| on_share(window, cx),
        ))
        .item(item(
            "library-menu-edit",
            index,
            tr("Portal.LibraryCard.MenuEdit"),
            None,
            IconName::Pencil,
            None,
            true,
            move |window, cx| on_edit(window, cx),
        ))
        .separator()
        .item(item(
            "library-menu-delete",
            index,
            tr("Portal.LibraryCard.MenuDelete"),
            delete_tip,
            IconName::Trash,
            Some(destructive),
            !spec.actions.playing,
            move |window, cx| on_delete(window, cx),
        ))
}

/// The More button: a 32 px hit area at the top end edge holding a 28 px circle, the outermost control of the end cluster. It
/// shows while the card is hovered or has the focus, opens the card menu below it aligned to the end edge, and its click is
/// its own: it never starts Use.
pub(super) fn render_more(spec: &Rc<MenuSpec>, group: SharedString) -> Div {
    let index = spec.index;
    let tip = tr("Portal.LibraryCard.MoreTip");
    let spec = Rc::clone(spec);
    div()
        .debug_selector(move || format!("library-more-{index}"))
        .absolute()
        .top(px(8.))
        .inset_end(px(8.))
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            Button::new(("library-card-more", index))
                .ghost()
                .small()
                .rounded_full()
                .bg(black().opacity(0.55))
                .icon(Icon::new(IconName::EllipsisVertical).text_color(white()))
                .tooltip(tip.clone()) // tooltip: Portal.LibraryCard.MoreTip
                .accessibility_label(tip)
                .opacity(0.)
                .group_hover(group, |style| style.opacity(1.))
                .focus_visible(|style| style.opacity(1.))
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| card_menu(menu, &spec, cx)),
        )
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, fs, path::PathBuf, rc::Rc, time::Duration};

    use crossbeam_channel::Receiver;
    use gpui_kit::{
        AppContext as _, Bounds, Entity, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, base::Root,
        px, size,
    };
    use sucrose_core::{
        language::{Language, Source},
        theme::WallpaperType,
    };
    use sucrose_ipc::portal::{
        DeleteOutcome, EngineReportView, ExportOutcome, LiveSupportView, LockFitView, LockModeView, LockScreenView,
        PortalRequest, PortalSettings, RuleState, RuntimeState, SettingChange,
    };

    use crate::{
        i18n::{self, test_log},
        ipc::ServiceLink,
        library::{LibraryView, card::DisabledReason},
        theme,
    };

    /// A scratch library folder, removed again when it goes out of scope.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-library-menu-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch library");
            Self(dir)
        }

        /// A theme folder of `kind` (the legacy type number) with the files its description names.
        fn theme(&self, folder: &str, title: &str, kind: u8, source: &str) -> PathBuf {
            let dir = self.0.join(folder);
            fs::create_dir_all(&dir).expect("a theme folder");
            let info = format!(
                r#"{{"AppVersion":"1.0.0.0","Title":"{title}","Thumbnail":"t.png","Preview":"p.gif","Type":{kind},"Source":"{source}"}}"#
            );
            fs::write(dir.join("SucroseInfo.json"), info).expect("the theme description");
            for file in ["t.png", "p.gif", source] {
                fs::write(dir.join(file), b"").expect("a file of the theme");
            }
            dir
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The folders the library shows in the tests.
    const WEB: &str = "q7Zk2mXw9Lb4Rt6Yp1Vc8Nd3A";
    const APP: &str = "w3Hn5vBt8Qe1Zk4Ys7Pm2Lc6D";

    /// The report of a machine where mpv and CEF are installed: Video and Web play, an Application theme does not.
    fn ready() -> EngineReportView {
        EngineReportView {
            engines: Vec::new(),
            supported: vec![WallpaperType::Video, WallpaperType::Web],
            playable: vec![WallpaperType::Video, WallpaperType::Web],
            offered: Vec::new(),
            fallbacks: Vec::new(),
        }
    }

    fn runtime(selected: Option<&str>) -> RuntimeState {
        RuntimeState {
            selected: selected.map(str::to_owned),
            running: selected.is_some(),
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: true,
            running_engines: Vec::new(),
            displays: Vec::new(),
        }
    }

    type Opened = Rc<RefCell<Vec<PathBuf>>>;

    /// What a test window holds besides the window itself.
    struct Rig {
        _scratch: Scratch,
        view: Entity<LibraryView>,
        requests: Receiver<PortalRequest>,
        opened: Opened,
    }

    /// A library window in English with a Web theme (Customize is offered) and an Application theme (it has no settings),
    /// `connected` to the service or not and with `selected` playing.
    fn library_window<'a>(
        cx: &'a mut TestAppContext,
        tag: &str,
        connected: bool,
        selected: Option<&str>,
    ) -> (Rig, &'a mut VisualTestContext) {
        library_window_with(cx, tag, connected, selected, &[])
    }

    /// [`library_window`] with more themes: (folder, title, legacy type number, source file).
    fn library_window_with<'a>(
        cx: &'a mut TestAppContext,
        tag: &str,
        connected: bool,
        selected: Option<&str>,
        more: &[(&str, &str, u8, &str)],
    ) -> (Rig, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::store::init);
        cx.update(theme::install);
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        let scratch = Scratch::new(tag);
        scratch.theme(WEB, "Rain at Night", 2, "index.html");
        scratch.theme(APP, "Rain Window", 5, "app.exe");
        for (folder, title, kind, source) in more {
            scratch.theme(folder, title, *kind, source);
        }
        let settings = PortalSettings {
            library_location: scratch.0.to_string_lossy().into_owned(),
            library_pagination: 30,
            culture: Some("EN".to_owned()),
            ..PortalSettings::default()
        };
        let (link, requests) = ServiceLink::recording();
        let slot: Rc<RefCell<Option<Entity<LibraryView>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let view = cx.new(|cx| LibraryView::new(link, window, cx));
            *handed.borrow_mut() = Some(view.clone());
            Root::new(view, window, cx)
        });
        let view = slot.borrow().clone().expect("the view was built with the window");
        let opened: Opened = Rc::default();
        let sink = opened.clone();
        view.update(window, |view, cx| {
            view.set_opener(move |path, _| sink.borrow_mut().push(path.to_path_buf()));
            view.set_connected(connected, cx);
            view.set_engines(ready(), cx);
            view.set_runtime(runtime(selected), cx);
            view.load(&settings, cx);
        });
        window.simulate_resize(size(px(1000.), px(700.)));
        for _ in 0..3 {
            draw(window);
        }
        (
            Rig {
                _scratch: scratch,
                view,
                requests,
                opened,
            },
            window,
        )
    }

    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    /// `debug_bounds` takes a name that lives for the whole run; the few names a test builds are leaked on purpose.
    fn named(name: &str) -> &'static str {
        Box::leak(name.to_owned().into_boxed_str())
    }

    fn has(window: &mut VisualTestContext, name: &str) -> bool {
        window.debug_bounds(named(name)).is_some()
    }

    fn bounds(window: &mut VisualTestContext, name: &str) -> Bounds<Pixels> {
        window
            .debug_bounds(named(name))
            .unwrap_or_else(|| panic!("the window has {name}"))
    }

    fn click_on(window: &mut VisualTestContext, name: &str) {
        let at = bounds(window, name).center();
        window.simulate_click(at, Modifiers::none());
        draw(window);
    }

    fn right_click_on(window: &mut VisualTestContext, name: &str) {
        let at = bounds(window, name).center();
        window.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        window.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        draw(window);
    }

    /// The index of the card of `folder` on the page.
    fn card_of(rig: &Rig, window: &mut VisualTestContext, folder: &str) -> usize {
        rig.view.read_with(window, |view, _| {
            view.themes
                .iter()
                .position(|theme| theme.folder == folder)
                .expect("the library has the theme")
        })
    }

    fn focus_card(rig: &Rig, window: &mut VisualTestContext, position: usize) {
        let handle = rig.view.read_with(window, |view, _| view.focus[position].clone());
        window.update(|window, cx| handle.focus(window, cx));
        draw(window);
    }

    /// The folders the Portal asked the service to use.
    fn asked_uses(rig: &Rig) -> Vec<String> {
        rig.requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::Use { folder } => Some(folder),
                _ => None,
            })
            .collect()
    }

    /// The position of the card of `folder` among the cards drawn, which is what the focus handles count.
    fn position_of(rig: &Rig, window: &mut VisualTestContext, folder: &str) -> usize {
        rig.view.read_with(window, |view, _| {
            view.visible
                .iter()
                .position(|&index| view.themes[index].folder == folder)
                .expect("the card is shown")
        })
    }

    #[gpui_kit::test]
    fn library_menu_opens_on_right_click_more_and_the_menu_key(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "open", true, None);
        let card = card_of(&rig, window, WEB);
        let (item, card_name, more) = (
            format!("library-menu-review-{card}"),
            format!("library-card-{card}"),
            format!("library-more-{card}"),
        );
        let _ = asked_uses(&rig);
        assert!(!has(window, &item), "no menu before it is asked for");
        assert!(has(window, &more), "every card has the More button");

        right_click_on(window, &card_name);
        assert!(has(window, &item), "the right click opened the menu");
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(!has(window, &item), "Escape closed it");

        click_on(window, &more);
        assert!(has(window, &item), "the More button opened the same menu");
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(!has(window, &item));

        let position = position_of(&rig, window, WEB);
        focus_card(&rig, window, position);
        window.simulate_keystrokes("shift-f10");
        draw(window);
        assert!(has(window, &item), "Shift+F10 opened the menu of the focused card");
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(!has(window, &item));

        focus_card(&rig, window, position);
        window.simulate_keystrokes("menu");
        draw(window);
        assert!(has(window, &item), "the Menu key opened it too");
        window.simulate_keystrokes("escape");
        draw(window);

        assert!(
            asked_uses(&rig).is_empty(),
            "opening the menu, from More or elsewhere, never starts Use"
        );
    }

    #[gpui_kit::test]
    fn library_menu_lists_review_use_customize_and_show_in_folder_in_order(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "order", true, None);
        let card = card_of(&rig, window, WEB);
        right_click_on(window, &format!("library-card-{card}"));

        let top =
            |window: &mut VisualTestContext, name: &str| bounds(window, &format!("library-menu-{name}-{card}")).top();
        let (review, use_, customize, folder) = (
            top(window, "review"),
            top(window, "use"),
            top(window, "customize"),
            top(window, "folder"),
        );
        assert!(
            review < use_ && use_ < customize && customize < folder,
            "the UI-SPEC order"
        );
        // A separator stands after Review Theme and after Customize: the gaps there are larger than between Use and Customize.
        assert!(use_ - review > customize - use_, "a separator after Review Theme");
        assert!(folder - customize > customize - use_, "a separator after Customize");
        for later in ["cycle-add", "cycle-remove", "lock"] {
            assert!(
                !has(window, &format!("library-menu-{later}-{card}")),
                "no placeholder for {later}"
            );
        }
    }

    #[gpui_kit::test]
    fn library_menu_use_and_customize_follow_the_card(cx: &mut TestAppContext) {
        // A Web theme that plays now: Use is Use (Selected) and sends nothing.
        let (rig, window) = library_window(cx, "selected", true, Some(WEB));
        let card = card_of(&rig, window, WEB);
        let _ = asked_uses(&rig);
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-use-{card}"));
        assert!(asked_uses(&rig).is_empty(), "Use (Selected) is disabled");
        assert_eq!(
            DisabledReason::Selected.menu_label().to_string(),
            "Use (Selected)",
            "its label carries the legacy suffix"
        );
        // Customize is offered for a Web theme: the choice asks the app to open the editor.
        let customized = Rc::new(RefCell::new(Vec::new()));
        let sink = customized.clone();
        let _subscription = window.update(|_, cx| {
            cx.subscribe(&rig.view, move |_, event: &crate::library::Customize, _| {
                sink.borrow_mut().push(event.0.clone());
            })
        });
        window.simulate_keystrokes("escape");
        draw(window);
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-customize-{card}"));
        assert_eq!(
            *customized.borrow(),
            [WEB],
            "Customize from the menu is the icon's Customize"
        );

        // A theme without settings: Customize stays, disabled, with its reason.
        let app = card_of(&rig, window, APP);
        window.simulate_keystrokes("escape");
        draw(window);
        right_click_on(window, &format!("library-card-{app}"));
        assert!(
            has(window, &format!("library-menu-customize-{app}")),
            "Customize stays visible"
        );
        test_log::start();
        let at = bounds(window, &format!("library-menu-customize-{app}")).center();
        window.simulate_mouse_move(at, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = test_log::take();
        assert!(
            log.iter()
                .any(|(key, text)| key == "tooltip" && text.contains("This wallpaper doesn't offer any settings.")),
            "the reason is the tooltip: {log:?}"
        );
        click_on(window, &format!("library-menu-customize-{app}"));
        assert_eq!(customized.borrow().len(), 1, "a disabled Customize does nothing");
    }

    #[gpui_kit::test]
    fn library_menu_use_sends_use_like_a_click_on_the_card(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "use", true, None);
        let card = card_of(&rig, window, WEB);
        let _ = asked_uses(&rig);
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-use-{card}"));
        assert_eq!(asked_uses(&rig), [WEB], "Use from the menu is Use from the card");
        assert!(
            !has(window, &format!("library-menu-use-{card}")),
            "choosing the item closed the menu"
        );
    }

    #[gpui_kit::test]
    fn library_menu_while_disconnected_keeps_review_and_show_in_folder(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "offline", false, None);
        let card = card_of(&rig, window, WEB);
        let _ = asked_uses(&rig);
        right_click_on(window, &format!("library-card-{card}"));
        assert!(has(window, &format!("library-menu-use-{card}")), "the menu opens");
        click_on(window, &format!("library-menu-use-{card}"));
        assert!(asked_uses(&rig).is_empty(), "Use (Unavailable) is disabled");
        assert_eq!(
            DisabledReason::Unavailable.menu_label().to_string(),
            "Use (Unavailable)"
        );
        // Show in Folder needs no service: the folder the scan listed is handed to the open call.
        click_on(window, &format!("library-menu-folder-{card}"));
        let expected = rig._scratch.0.join(WEB);
        assert_eq!(*rig.opened.borrow(), [expected], "the folder of the theme is opened");
        // Review Theme needs no service either.
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-review-{card}"));
        window.run_until_parked();
        assert!(has(window, "review-title"), "Review Theme opened the dialog");
    }

    #[gpui_kit::test]
    fn library_menu_one_choice_opens_one_dialog_and_one_folder(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let (rig, window) = library_window(cx, "double", true, None);
        let card = card_of(&rig, window, WEB);

        right_click_on(window, &format!("library-card-{card}"));
        let at = bounds(window, &format!("library-menu-folder-{card}")).center();
        window.simulate_click(at, Modifiers::none());
        window.simulate_click(at, Modifiers::none());
        draw(window);
        assert_eq!(rig.opened.borrow().len(), 1, "the second click found the menu closed");

        right_click_on(window, &format!("library-card-{card}"));
        let at = bounds(window, &format!("library-menu-review-{card}")).center();
        window.simulate_click(at, Modifiers::none());
        window.simulate_click(at, Modifiers::none());
        draw(window);
        window.executor().advance_clock(Duration::from_secs(1));
        draw(window);
        assert!(window.update(|window, cx| window.has_active_dialog(cx)));
        window.simulate_keystrokes("escape");
        window.executor().advance_clock(Duration::from_secs(1));
        draw(window);
        assert!(
            !window.update(|window, cx| window.has_active_dialog(cx)),
            "one Escape closed the only dialog"
        );
        assert!(asked_uses(&rig).is_empty());
    }

    /// The folders the Portal asked the service to delete.
    fn asked_deletes(rig: &Rig) -> Vec<String> {
        rig.requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::DeleteTheme { folder } => Some(folder),
                _ => None,
            })
            .collect()
    }

    fn dialog_open(window: &mut VisualTestContext) -> bool {
        use gpui_kit::component::WindowExt as _;
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    fn toasts(window: &mut VisualTestContext) -> usize {
        use gpui_kit::component::WindowExt as _;
        window.update(|window, cx| window.notifications(cx).len())
    }

    #[gpui_kit::test]
    fn library_menu_edit_sits_before_delete(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "edit-menu", true, None);
        let card = card_of(&rig, window, WEB);
        right_click_on(window, &format!("library-card-{card}"));
        let top =
            |window: &mut VisualTestContext, name: &str| bounds(window, &format!("library-menu-{name}-{card}")).top();
        let (customize, use_, folder, edit, delete) = (
            top(window, "customize"),
            top(window, "use"),
            top(window, "folder"),
            top(window, "edit"),
            top(window, "delete"),
        );
        let step = customize - use_;
        assert!(
            folder < edit && edit < delete,
            "Edit Theme is between Show in Folder and Delete Theme"
        );
        assert!(
            edit - folder <= step * 2. + px(1.),
            "no separator stands between Show in Folder, Share Theme and Edit Theme"
        );
        assert!(delete - edit > step + px(1.), "a separator stands before Delete Theme");

        // The item opens the Edit Theme dialog on the theme of the card; choosing it sends nothing.
        let _ = rig.requests.try_iter().count();
        click_on(window, &format!("library-menu-edit-{card}"));
        assert!(dialog_open(window), "the Edit Theme dialog opened");
        assert!(has(window, "edit-form"));
        let form = window
            .update(|_, cx| crate::dialogs::edit::open_form(cx))
            .expect("the Edit dialog is open");
        let (folder_name, title) = window.update(|_, cx| {
            let form = form.read(cx);
            (form.data_folder().to_owned(), form.values(cx).title)
        });
        assert_eq!(folder_name, WEB);
        assert_eq!(title, "Rain at Night");
        assert!(
            rig.requests.try_iter().next().is_none(),
            "choosing the item sends nothing"
        );
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(!dialog_open(window), "nothing was changed, so Escape closes it");
    }

    /// The requests of the Portal that ask for an export.
    fn asked_exports(rig: &Rig) -> Vec<(String, String)> {
        rig.requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::ExportTheme { folder, destination } => Some((folder, destination)),
                _ => None,
            })
            .collect()
    }

    #[gpui_kit::test]
    fn library_menu_lists_share_between_show_in_folder_and_edit(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "share-menu", true, None);
        let card = card_of(&rig, window, WEB);
        right_click_on(window, &format!("library-card-{card}"));
        let top =
            |window: &mut VisualTestContext, name: &str| bounds(window, &format!("library-menu-{name}-{card}")).top();
        let (customize, use_, folder, share, edit) = (
            top(window, "customize"),
            top(window, "use"),
            top(window, "folder"),
            top(window, "share"),
            top(window, "edit"),
        );
        let step = customize - use_;
        assert!(
            folder < share && share < edit,
            "Share Theme is between Show in Folder and Edit Theme"
        );
        assert!(
            share - folder <= step + px(1.) && edit - share <= step + px(1.),
            "no separator stands between the three items"
        );

        // The item opens the Theme Sharing dialog of the theme; choosing it sends nothing.
        let _ = asked_exports(&rig);
        click_on(window, &format!("library-menu-share-{card}"));
        assert!(dialog_open(window), "the Theme Sharing dialog opened");
        assert!(has(window, "share-export-section") && has(window, "share-title"));
        assert_eq!(
            rig.requests.try_iter().collect::<Vec<_>>(),
            [PortalRequest::StoreRefresh],
            "choosing the item sends only the refresh that lists the categories of the store; no export, no publish"
        );
        window.simulate_keystrokes("escape");
        draw(window);
        window.executor().advance_clock(Duration::from_secs(1));
        draw(window);
        assert!(!dialog_open(window), "Escape closes the dialog");
    }

    #[gpui_kit::test]
    fn share_export_result_toasts(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "share-result", true, None);
        let card = card_of(&rig, window, WEB);
        let _ = asked_exports(&rig);
        // Menu, dialog, Export Theme, a chosen path: one request names the folder and the path.
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-share-{card}"));
        click_on(window, "share-export");
        window.run_until_parked();
        assert!(window.did_prompt_for_new_path(), "the save dialog was asked for");
        let target = rig._scratch.0.join("Out.zip");
        let chosen = target.clone();
        window.simulate_new_path_selection(move |_| Some(chosen.clone()));
        window.run_until_parked();
        draw(window);
        let target_text = target.to_string_lossy().into_owned();
        assert_eq!(
            asked_exports(&rig),
            [(WEB.to_owned(), target_text.clone())],
            "the service is asked once"
        );
        assert_eq!(toasts(window), 0, "no toast before the answer");
        let waiting = |window: &mut VisualTestContext| {
            rig.view.read_with(window, |view, cx| {
                view.share_dialog
                    .as_ref()
                    .and_then(|(_, dialog)| dialog.upgrade())
                    .is_some_and(|dialog| dialog.read(cx).exporting())
            })
        };
        assert!(waiting(window), "Export Theme waits for the answer");

        let answer = |window: &mut VisualTestContext, outcome: ExportOutcome| {
            window.update(|window, cx| {
                rig.view
                    .update(cx, |view, cx| view.on_export_result(WEB, outcome, window, cx))
            });
            draw(window);
        };
        // Exported: the info toast, and the dialog is free again.
        answer(window, ExportOutcome::Exported { path: target_text });
        assert_eq!(toasts(window), 1, "Exported shows the info toast");
        assert!(!waiting(window), "the answer frees the button");
        assert!(rig.view.read_with(window, |view, _| view.exporting.is_empty()));
        // Failed: an error toast.
        answer(window, ExportOutcome::Failed);
        assert_eq!(toasts(window), 2, "Failed shows the error toast");
        // Premium (the service's own refusal): the same warning as the dialog's check.
        answer(window, ExportOutcome::Premium);
        assert!(has(window, "share-premium-warning"), "the Export Warning opened");
        assert_eq!(toasts(window), 2, "Premium shows a dialog, no toast");
    }

    #[gpui_kit::test]
    fn share_export_without_a_connection_fails_at_once(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "share-offline", false, None);
        let card = card_of(&rig, window, WEB);
        let _ = asked_exports(&rig);
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-share-{card}"));
        assert!(dialog_open(window), "Share Theme needs no service to open");
        click_on(window, "share-export");
        window.run_until_parked();
        let target = rig._scratch.0.join("Offline.zip");
        window.simulate_new_path_selection(move |_| Some(target.clone()));
        window.run_until_parked();
        draw(window);
        assert!(asked_exports(&rig).is_empty(), "nothing can be asked");
        assert_eq!(toasts(window), 1, "the person is told it failed");
    }

    #[gpui_kit::test]
    fn library_menu_delete_is_last_and_disabled_while_playing(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "delete-menu", true, None);
        let card = card_of(&rig, window, WEB);
        let _ = asked_deletes(&rig);
        right_click_on(window, &format!("library-card-{card}"));
        let top =
            |window: &mut VisualTestContext, name: &str| bounds(window, &format!("library-menu-{name}-{card}")).top();
        let (use_, customize, folder, delete) = (
            top(window, "use"),
            top(window, "customize"),
            top(window, "folder"),
            top(window, "delete"),
        );
        assert!(folder < delete, "Delete Theme is below Show in Folder");
        assert!(
            delete - folder > customize - use_,
            "a separator stands before Delete Theme"
        );
        assert!(
            bounds(window, &format!("library-menu-delete-{card}")).bottom()
                >= bounds(window, &format!("library-menu-folder-{card}")).bottom(),
            "Delete Theme is the last item"
        );

        // The item opens the confirmation; nothing is asked of the service before Move to the bin.
        click_on(window, &format!("library-menu-delete-{card}"));
        assert!(dialog_open(window), "the Delete Theme dialog opened");
        assert!(asked_deletes(&rig).is_empty(), "choosing the item sends nothing");
        window.simulate_keystrokes("escape");
        draw(window);
        window.executor().advance_clock(Duration::from_secs(1));
        draw(window);
        assert!(!dialog_open(window));

        // While the theme is selected and running the item is disabled with its reason as the tooltip.
        rig.view
            .update(window, |view, cx| view.set_runtime(runtime(Some(WEB)), cx));
        draw(window);
        right_click_on(window, &format!("library-card-{card}"));
        test_log::start();
        let at = bounds(window, &format!("library-menu-delete-{card}")).center();
        window.simulate_mouse_move(at, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = test_log::take();
        assert!(
            log.iter().any(|(key, text)| key == "tooltip"
                && text.contains("This wallpaper is playing. Choose another wallpaper before deleting it.")),
            "the reason is the tooltip: {log:?}"
        );
        click_on(window, &format!("library-menu-delete-{card}"));
        assert!(!dialog_open(window), "a disabled Delete Theme opens nothing");
        assert!(asked_deletes(&rig).is_empty());
        // Another theme that does not play is still deletable.
        window.simulate_keystrokes("escape");
        draw(window);
        let other = card_of(&rig, window, APP);
        right_click_on(window, &format!("library-card-{other}"));
        click_on(window, &format!("library-menu-delete-{other}"));
        assert!(dialog_open(window), "the other theme's Delete Theme works");
    }

    #[gpui_kit::test]
    fn delete_result_reloads_and_toasts(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "delete-result", true, None);
        let card = card_of(&rig, window, WEB);
        let _ = asked_deletes(&rig);
        // Menu, dialog, Move to the bin: one request that names the folder.
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-delete-{card}"));
        click_on(window, "delete-confirm");
        assert_eq!(asked_deletes(&rig), [WEB], "Move to the bin asked the service once");
        assert_eq!(toasts(window), 0, "no toast before the answer");
        assert!(rig.view.read_with(window, |view, _| view.title_of(WEB).is_some()));

        // Failed: an error toast, the theme stays, nothing is scanned away.
        let answer = |window: &mut VisualTestContext, outcome| {
            window.update(|window, cx| {
                rig.view
                    .update(cx, |view, cx| view.on_theme_deleted(WEB, outcome, window, cx))
            });
            draw(window);
        };
        answer(window, DeleteOutcome::Failed);
        assert_eq!(toasts(window), 1, "Failed shows the error toast");
        assert!(
            rig.view.read_with(window, |view, _| view.title_of(WEB).is_some()),
            "the theme stays"
        );
        // Playing: the playing sentence as an error toast.
        answer(window, DeleteOutcome::Playing);
        assert_eq!(toasts(window), 2, "Playing shows the playing toast");

        // Missing: no toast; the library is scanned again and the folder that is gone leaves the page.
        fs::remove_dir_all(rig._scratch.0.join(APP)).expect("the folder is gone");
        window.update(|window, cx| {
            rig.view.update(cx, |view, cx| {
                view.on_theme_deleted(APP, DeleteOutcome::Missing, window, cx)
            })
        });
        draw(window);
        assert_eq!(toasts(window), 2, "Missing shows no toast");
        assert!(
            rig.view.read_with(window, |view, _| view.title_of(APP).is_none()),
            "the scan dropped it"
        );

        // Deleted: the info toast, and the theme is gone from the library after the new scan.
        fs::remove_dir_all(rig._scratch.0.join(WEB)).expect("the folder moved to the bin");
        answer(window, DeleteOutcome::Deleted);
        assert_eq!(toasts(window), 3, "Deleted shows the info toast");
        assert!(
            rig.view.read_with(window, |view, _| view.title_of(WEB).is_none()),
            "the library was scanned again"
        );
        assert!(
            rig.view.read_with(window, |view, _| view.deleting.is_empty()),
            "the answer closed the request"
        );
    }

    /// The requests that edit the skip list, as (folder, excluded).
    fn asked_exclusions(rig: &Rig) -> Vec<(String, bool)> {
        rig.requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::Change(SettingChange::CyclingExclude { folder, excluded }) => Some((folder, excluded)),
                _ => None,
            })
            .collect()
    }

    /// Feeds the library the settings of a service with cycling on or off and `skipped` in its skip list.
    fn broadcast_cycling(rig: &Rig, window: &mut VisualTestContext, active: bool, skipped: &[&str]) {
        let settings = PortalSettings {
            library_location: rig._scratch.0.to_string_lossy().into_owned(),
            library_pagination: 30,
            culture: Some("EN".to_owned()),
            cycling_active: active,
            cycling_exclusion: skipped.iter().map(|folder| (*folder).to_owned()).collect(),
            ..PortalSettings::default()
        };
        rig.view.update(window, |view, cx| view.update_settings(&settings, cx));
        draw(window);
    }

    /// The text the cycle item showed when the menu opened, from the texts the menu asked for.
    fn cycle_label(log: &[(String, String)]) -> Option<String> {
        log.iter()
            .find(|(key, _)| {
                key == "Portal.LibraryCard.MenuCyclingAdd" || key == "Portal.LibraryCard.MenuCyclingRemove"
            })
            .map(|(_, text)| text.clone())
    }

    #[gpui_kit::test]
    fn library_menu_cycle_item_shows_only_while_cycling_is_on(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "cycle-item", true, None);
        let card = card_of(&rig, window, WEB);
        let item = format!("library-menu-cycle-{card}");

        // Cycling off: no item, and no placeholder.
        right_click_on(window, &format!("library-card-{card}"));
        assert!(!has(window, &item), "cycling is off: no cycle item");
        window.simulate_keystrokes("escape");
        draw(window);

        // Cycling on: the item stands after Customize and before the separator that precedes Show in Folder.
        broadcast_cycling(&rig, window, true, &[]);
        test_log::start();
        right_click_on(window, &format!("library-card-{card}"));
        let log = test_log::take();
        assert_eq!(
            cycle_label(&log).as_deref(),
            Some("Remove from Cycle"),
            "a theme that cycles"
        );
        let top =
            |window: &mut VisualTestContext, name: &str| bounds(window, &format!("library-menu-{name}-{card}")).top();
        let (customize, cycle, folder) = (top(window, "customize"), top(window, "cycle"), top(window, "folder"));
        assert!(
            customize < cycle && cycle < folder,
            "after Customize, before Show in Folder"
        );
        assert!(
            folder - cycle > cycle - customize,
            "the separator comes after the cycle item"
        );
        window.simulate_keystrokes("escape");
        draw(window);

        // A theme in the skip list reads Add to Cycle.
        test_log::start();
        broadcast_cycling(&rig, window, true, &[WEB]);
        right_click_on(window, &format!("library-card-{card}"));
        assert_eq!(cycle_label(&test_log::take()).as_deref(), Some("Add to Cycle"));
        window.simulate_keystrokes("escape");
        draw(window);

        // Cycling off again: the items are hidden.
        broadcast_cycling(&rig, window, false, &[WEB]);
        right_click_on(window, &format!("library-card-{card}"));
        assert!(!has(window, &item), "hidden again while cycling is off");
    }

    #[gpui_kit::test]
    fn library_menu_add_and_remove_send_the_exclusion_change(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "cycle-send", true, None);
        let card = card_of(&rig, window, WEB);
        let item = format!("library-menu-cycle-{card}");
        broadcast_cycling(&rig, window, true, &[]);
        let _ = asked_exclusions(&rig);

        // Remove from Cycle skips the theme, without a confirmation.
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &item);
        assert_eq!(asked_exclusions(&rig), [(WEB.to_owned(), true)]);
        assert!(!dialog_open(window), "no confirmation for a reversible choice");

        // The label follows the broadcast, never a local guess: before the service answers the item is still Remove from Cycle,
        // so a second choice sends the same change, which the service ignores (05-64).
        test_log::start();
        right_click_on(window, &format!("library-card-{card}"));
        assert_eq!(cycle_label(&test_log::take()).as_deref(), Some("Remove from Cycle"));
        click_on(window, &item);
        assert_eq!(
            asked_exclusions(&rig),
            [(WEB.to_owned(), true)],
            "one more of the same change"
        );

        // The broadcast flips the item, and Add to Cycle sends the opposite.
        broadcast_cycling(&rig, window, true, &[WEB]);
        test_log::start();
        right_click_on(window, &format!("library-card-{card}"));
        assert_eq!(cycle_label(&test_log::take()).as_deref(), Some("Add to Cycle"));
        click_on(window, &item);
        assert_eq!(asked_exclusions(&rig), [(WEB.to_owned(), false)]);

        // A menu opened before a cycling change shows, and sends for, the list it was opened with; the next opening follows the
        // broadcast.
        test_log::start();
        right_click_on(window, &format!("library-card-{card}"));
        assert_eq!(cycle_label(&test_log::take()).as_deref(), Some("Add to Cycle"));
        broadcast_cycling(&rig, window, true, &[]);
        click_on(window, &item);
        assert_eq!(
            asked_exclusions(&rig),
            [(WEB.to_owned(), false)],
            "the open menu keeps the list it was opened with"
        );
        test_log::start();
        right_click_on(window, &format!("library-card-{card}"));
        assert_eq!(
            cycle_label(&test_log::take()).as_deref(),
            Some("Remove from Cycle"),
            "the next opening follows"
        );
    }

    #[gpui_kit::test]
    fn library_menu_delete_without_confirmation_sends_at_once(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "delete-no-confirm", true, None);
        let card = card_of(&rig, window, WEB);
        let _ = asked_deletes(&rig);
        let settings = |delete_confirm: bool| PortalSettings {
            library_location: rig._scratch.0.to_string_lossy().into_owned(),
            culture: Some("EN".to_owned()),
            delete_confirm,
            ..PortalSettings::default()
        };

        // Deletion Confirmation off: Delete Theme opens no dialog and asks the service once.
        rig.view
            .update(window, |view, cx| view.update_settings(&settings(false), cx));
        draw(window);
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-delete-{card}"));
        assert!(!dialog_open(window), "no confirmation dialog");
        assert_eq!(asked_deletes(&rig), [WEB], "the request was sent at once");
        assert_eq!(toasts(window), 0, "no toast before the answer");

        // The answer gives the same toast and scan as after the dialog.
        fs::remove_dir_all(rig._scratch.0.join(WEB)).expect("the folder moved to the bin");
        window.update(|window, cx| {
            rig.view.update(cx, |view, cx| {
                view.on_theme_deleted(WEB, DeleteOutcome::Deleted, window, cx)
            })
        });
        draw(window);
        assert_eq!(toasts(window), 1, "Deleted shows the info toast");
        assert!(rig.view.read_with(window, |view, _| view.title_of(WEB).is_none()));

        // Turned on again, the dialog is back and nothing is sent until Move to the bin.
        rig.view
            .update(window, |view, cx| view.update_settings(&settings(true), cx));
        draw(window);
        let other = card_of(&rig, window, APP);
        right_click_on(window, &format!("library-card-{other}"));
        click_on(window, &format!("library-menu-delete-{other}"));
        assert!(dialog_open(window), "the confirmation is asked again");
        assert!(
            asked_deletes(&rig).is_empty(),
            "nothing is sent before the dialog's button"
        );
    }

    #[gpui_kit::test]
    fn a_page_left_empty_by_a_delete_shows_the_previous_page(cx: &mut TestAppContext) {
        let (rig, window) = library_window(cx, "delete-page", true, None);
        let settings = PortalSettings {
            library_location: rig._scratch.0.to_string_lossy().into_owned(),
            library_pagination: 1,
            culture: Some("EN".to_owned()),
            ..PortalSettings::default()
        };
        rig.view.update(window, |view, cx| view.update_settings(&settings, cx));
        draw(window);
        rig.view.update(window, |view, cx| view.set_page(2, cx));
        draw(window);
        let (page, last) = rig.view.read_with(window, |view, _| {
            (view.page, view.themes[view.visible[view.page - 1]].folder.clone())
        });
        assert_eq!(page, 2, "the second page of two is shown");

        fs::remove_dir_all(rig._scratch.0.join(&last)).expect("the folder moved to the bin");
        window.update(|window, cx| {
            rig.view.update(cx, |view, cx| {
                view.on_theme_deleted(&last, DeleteOutcome::Deleted, window, cx)
            })
        });
        draw(window);

        assert_eq!(
            rig.view.read_with(window, |view, _| view.page),
            1,
            "the previous page is shown"
        );
    }

    /// A window root that shows one 240 px card with its menu, Customize icon and the red pill.
    struct MenuHost {
        focus: gpui_kit::FocusHandle,
    }

    impl gpui_kit::Render for MenuHost {
        fn render(&mut self, _: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
            use crate::library::card::{CardData, CardUse, Thumb, render_card};
            use gpui_kit::{ParentElement as _, Styled as _, div};
            let data = CardData {
                index: 0,
                title: "Rain".into(),
                description: None,
                thumb: Thumb::Failed,
                needs_newer_app: false,
                selected: false,
                badges: Vec::new(),
                pending: false,
                state: CardUse::Enabled,
                focus: self.focus.clone(),
                on_use: Rc::new(|_, _| {}),
                on_arrow: Rc::new(|_, _, _| {}),
                preview: None,
                preview_hide: false,
                on_hover: Rc::new(|_, _, _| {}),
                customize: Some(Rc::new(|_, _| {})),
                menu: Some(super::MenuActions {
                    on_review: Rc::new(|_, _| {}),
                    on_folder: Rc::new(|_, _| {}),
                    on_share: Rc::new(|_, _| {}),
                    on_edit: Rc::new(|_, _| {}),
                    on_delete: Rc::new(|_, _| {}),
                    cycle: None,
                    playing: false,
                    lock: None,
                }),
            };
            div().w(px(240.)).h(px(300.)).child(render_card(data, px(240.), cx))
        }
    }

    /// The bounds of the More button, the Customize icon and the Review Theme item (menu opened by a right click at the card's
    /// centre) of a 240 px card drawn in the language of `code`, with the point the menu opened at.
    fn menu_parts(cx: &mut TestAppContext, code: &str) -> ([Bounds<Pixels>; 3], gpui_kit::Point<Pixels>) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            i18n::apply_language(
                Language::from_code(code).expect("one of the 25 languages"),
                Source::Settings,
                cx,
            )
        });
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|cx| MenuHost {
                focus: cx.focus_handle(),
            });
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(600.), px(500.)));
        draw(window);
        let (more, customize) = (bounds(window, "library-more-0"), bounds(window, "card-customize"));
        let at = bounds(window, "library-card-0").center();
        right_click_on(window, "library-card-0");
        let review = bounds(window, "library-menu-review-0");
        ([more, customize, review], at)
    }

    #[gpui_kit::test]
    fn rtl_library_menu_and_more_button_mirror(cx: &mut TestAppContext) {
        let near = |value: Pixels, expected: f32| (f32::from(value) - expected).abs() < 0.5;
        // UI-SPEC Library card: More is the outermost control of the end cluster, 8 px inside the 1 px border; Customize sits
        // right next to it (32 px further in).
        let ([more, customize, review], at) = menu_parts(cx, "EN");
        assert!(near(more.right(), 231.), "English: More at the right: {more:?}");
        assert!(
            near(customize.right(), 199.),
            "English: Customize left of More: {customize:?}"
        );
        assert!(
            review.left() > at.x,
            "English: the label follows the icon, right of the pointer {review:?} {at:?}"
        );
        for code in ["AR", "HE"] {
            let ([more, customize, review], at) = menu_parts(cx, code);
            assert!(near(more.left(), 9.), "{code}: More at the top left: {more:?}");
            assert!(
                near(customize.left(), 41.),
                "{code}: Customize right of More: {customize:?}"
            );
            // The menu mirrors with the language: it opens toward the start edge of the pointer, and its label follows the
            // icon on the other side, so the label of Review Theme stands left of the pointer instead of right of it.
            assert!(
                review.left() < at.x,
                "{code}: the menu items are mirrored {review:?} {at:?}"
            );
        }
    }

    /// The folders of a Video and a GIF theme.
    const VIDEO: &str = "m4Tc7Vb2Xn9Qe5Lz3Kw8Hd1RsP";
    const GIF: &str = "g6Yh2Nq8Zb4Wc1Tx7Mv5Jd3KfL";

    /// What the service says about the lock screen: `theme` is the medium in `mode`, with `live` playback on offer.
    fn lock_view(theme: &str, mode: LockModeView, live: LiveSupportView) -> LockScreenView {
        LockScreenView {
            enabled: mode != LockModeView::Off,
            theme: theme.to_owned(),
            fit: LockFitView::Cover,
            mute: false,
            sync: false,
            applying: false,
            live,
            build: 26100,
            ubr: 1,
            mode,
            previous_picture_kept: true,
        }
    }

    /// A library window with a Video, a GIF, a Web and an Application theme, the service's lock screen answer given.
    fn lock_window<'a>(
        cx: &'a mut TestAppContext,
        tag: &str,
        connected: bool,
        view: Option<LockScreenView>,
    ) -> (Rig, &'a mut VisualTestContext) {
        let (rig, window) = library_window_with(
            cx,
            tag,
            connected,
            None,
            &[(VIDEO, "Rain Video", 3, "rain.mp4"), (GIF, "Rain Loop", 0, "rain.gif")],
        );
        if let Some(view) = view {
            rig.view
                .update_in(window, |library, window, cx| library.set_lock_screen(view, window, cx));
            draw(window);
        }
        (rig, window)
    }

    /// What the tooltip of the menu item tagged `selector` says after the pointer rests on it: the label of the item.
    fn item_tooltips(window: &mut VisualTestContext, selector: &str) -> Vec<String> {
        let at = bounds(window, selector).center();
        test_log::start();
        window.simulate_mouse_move(at, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        test_log::take()
            .into_iter()
            .filter(|(key, _)| key == "tooltip")
            .map(|(_, text)| text)
            .collect()
    }

    #[gpui_kit::test]
    fn the_lock_screen_item_stands_after_use_for_video_and_gif_themes_only(cx: &mut TestAppContext) {
        let view = lock_view("", LockModeView::Off, LiveSupportView::Supported);
        let (rig, window) = lock_window(cx, "lock-order", true, Some(view));
        for folder in [VIDEO, GIF] {
            let card = card_of(&rig, window, folder);
            right_click_on(window, &format!("library-card-{card}"));
            let top = |window: &mut VisualTestContext, name: &str| {
                bounds(window, &format!("library-menu-{name}-{card}")).top()
            };
            let (use_, lock, customize) = (top(window, "use"), top(window, "lock"), top(window, "customize"));
            assert!(use_ < lock && lock < customize, "{folder}: after Use, before Customize");
            window.simulate_keystrokes("escape");
            draw(window);
        }
        // The other types have no item, not a disabled one.
        for folder in [WEB, APP] {
            let card = card_of(&rig, window, folder);
            right_click_on(window, &format!("library-card-{card}"));
            assert!(has(window, &format!("library-menu-use-{card}")), "the menu is open");
            assert!(
                !has(window, &format!("library-menu-lock-{card}")),
                "{folder}: no Lock Screen item"
            );
            window.simulate_keystrokes("escape");
            draw(window);
        }
    }

    #[gpui_kit::test]
    fn the_lock_screen_item_reads_selected_for_the_current_medium(cx: &mut TestAppContext) {
        for (tag, mode) in [
            ("lock-live", LockModeView::Live),
            ("lock-picture", LockModeView::Picture),
        ] {
            let view = lock_view(VIDEO, mode, LiveSupportView::Supported);
            let (rig, window) = lock_window(cx, tag, true, Some(view));
            let (video, gif) = (card_of(&rig, window, VIDEO), card_of(&rig, window, GIF));
            right_click_on(window, &format!("library-card-{video}"));
            let tips = item_tooltips(window, &format!("library-menu-lock-{video}"));
            assert!(
                tips.iter().any(|tip| tip == "Lock Screen (Selected)"),
                "{tag}: the current medium reads Selected: {tips:?}"
            );
            window.simulate_keystrokes("escape");
            draw(window);
            right_click_on(window, &format!("library-card-{gif}"));
            let tips = item_tooltips(window, &format!("library-menu-lock-{gif}"));
            assert!(
                tips.iter().any(|tip| tip == "Lock Screen"),
                "{tag}: another theme reads plain: {tips:?}"
            );
            window.simulate_keystrokes("escape");
            draw(window);
        }
        // Off: nobody is selected.
        let view = lock_view(VIDEO, LockModeView::Off, LiveSupportView::Supported);
        let (rig, window) = lock_window(cx, "lock-off", true, Some(view));
        let video = card_of(&rig, window, VIDEO);
        right_click_on(window, &format!("library-card-{video}"));
        let tips = item_tooltips(window, &format!("library-menu-lock-{video}"));
        assert!(tips.iter().any(|tip| tip == "Lock Screen"), "{tips:?}");
    }

    #[gpui_kit::test]
    fn the_lock_screen_item_is_hidden_where_the_platform_reports_unsupported(cx: &mut TestAppContext) {
        let view = lock_view("", LockModeView::Off, LiveSupportView::Unsupported);
        let (rig, window) = lock_window(cx, "lock-unsupported", true, Some(view));
        for folder in [VIDEO, GIF] {
            let card = card_of(&rig, window, folder);
            right_click_on(window, &format!("library-card-{card}"));
            assert!(has(window, &format!("library-menu-use-{card}")), "the menu is open");
            assert!(
                !has(window, &format!("library-menu-lock-{card}")),
                "{folder}: nothing stands for the lock screen where it cannot work"
            );
            window.simulate_keystrokes("escape");
            draw(window);
        }
    }

    #[gpui_kit::test]
    fn the_lock_screen_item_is_disabled_while_the_service_is_away(cx: &mut TestAppContext) {
        let view = lock_view("", LockModeView::Off, LiveSupportView::Supported);
        let (rig, window) = lock_window(cx, "lock-away", false, Some(view));
        let card = card_of(&rig, window, VIDEO);
        let _ = rig.requests.try_iter().count();
        right_click_on(window, &format!("library-card-{card}"));
        let item = format!("library-menu-lock-{card}");
        let tips = item_tooltips(window, &item);
        assert!(
            tips.iter().any(|tip| tip == "Use (Unavailable)"),
            "the not-connected tooltip of Use: {tips:?}"
        );
        click_on(window, &item);
        assert!(!dialog_open(window), "a disabled item opens nothing");
        assert!(rig.requests.try_iter().next().is_none(), "and asks nothing");
    }

    #[gpui_kit::test]
    fn choosing_the_lock_screen_item_opens_the_dialog_and_asks_the_service(cx: &mut TestAppContext) {
        let view = lock_view("", LockModeView::Off, LiveSupportView::Supported);
        let (rig, window) = lock_window(cx, "lock-open", true, Some(view));
        let card = card_of(&rig, window, GIF);
        let _ = rig.requests.try_iter().count();
        right_click_on(window, &format!("library-card-{card}"));
        click_on(window, &format!("library-menu-lock-{card}"));
        assert!(dialog_open(window), "the Lock Screen dialog is open");
        let asked: Vec<PortalRequest> = rig.requests.try_iter().collect();
        assert_eq!(asked, [PortalRequest::GetLockScreen], "a read, and nothing is applied");
        assert!(has(window, "lock-row-enable"), "the dialog shows its rows");
    }
}

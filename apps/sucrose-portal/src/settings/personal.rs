//! The Personal page (UI-SPEC E7): the Phase 3 keys in their legacy places. Every control sends a SettingChange and shows
//! only what the service broadcast.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    input::{Input, InputEvent},
    switch::Switch,
};
use gpui_kit::*;
use sucrose_core::settings::{SortKind, SortMode};
use sucrose_ipc::portal::{PortalRequest, PortalSettings, SettingChange};

use super::row::{
    Choice, ChoiceSelect, ControlState, NUMBER_WIDTH, NumberField, SettingRow, choice_select, control_state,
    footer_line, label_text, on_choice, select_box, show_choice,
};
use crate::{
    i18n::{tr, tr_with},
    ipc::ServiceLink,
};

/// The numeric fields of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Number {
    /// Spacing Distance of the adaptive layout.
    Margin,
    /// Layout Order of the adaptive layout.
    Layout,
    /// Library Pagination.
    Pagination,
    /// Store Refresh, in hours.
    StoreDuration,
    /// Store Pagination.
    StorePagination,
}

impl Number {
    /// Every field, in the order of `PersonalPage::fields`.
    const ALL: [Self; 5] = [
        Self::Margin,
        Self::Layout,
        Self::Pagination,
        Self::StoreDuration,
        Self::StorePagination,
    ];

    /// The least and the most value the field takes.
    pub fn range(self) -> (u8, u8) {
        match self {
            Self::Margin => (5, 25),
            Self::Layout => (0, 100),
            Self::Pagination | Self::StorePagination => (1, 100),
            Self::StoreDuration => (1, 24),
        }
    }

    /// The value the service reported for this field.
    pub fn value(self, settings: &PortalSettings) -> u8 {
        match self {
            Self::Margin => settings.adaptive_margin,
            Self::Layout => settings.adaptive_layout,
            Self::Pagination => settings.library_pagination,
            Self::StoreDuration => settings.store_duration,
            Self::StorePagination => settings.store_pagination,
        }
    }

    /// The change that sets this field to `value`.
    pub fn change(self, value: u8) -> SettingChange {
        match self {
            Self::Margin => SettingChange::AdaptiveMargin(value),
            Self::Layout => SettingChange::AdaptiveLayout(value),
            Self::Pagination => SettingChange::LibraryPagination(value),
            Self::StoreDuration => SettingChange::StoreDuration(value),
            Self::StorePagination => SettingChange::StorePagination(value),
        }
    }

    /// The field a change belongs to, if it belongs to one.
    pub fn of(change: &SettingChange) -> Option<Self> {
        match change {
            SettingChange::AdaptiveMargin(_) => Some(Self::Margin),
            SettingChange::AdaptiveLayout(_) => Some(Self::Layout),
            SettingChange::LibraryPagination(_) => Some(Self::Pagination),
            SettingChange::StoreDuration(_) => Some(Self::StoreDuration),
            SettingChange::StorePagination(_) => Some(Self::StorePagination),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Margin => 0,
            Self::Layout => 1,
            Self::Pagination => 2,
            Self::StoreDuration => 3,
            Self::StorePagination => 4,
        }
    }
}

/// The Personal settings page.
pub struct PersonalPage {
    link: ServiceLink,
    settings: Option<PortalSettings>,
    connected: bool,
    fields: [NumberField; 5],
    sort_mode: ChoiceSelect<SortMode>,
    sort_kind: ChoiceSelect<SortKind>,
    _subscriptions: Vec<Subscription>,
}

impl PersonalPage {
    /// A page that shows skeletons until the service reports the settings.
    pub fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let fields = Number::ALL.map(|number| {
            let (min, max) = number.range();
            NumberField::new(u32::from(min), u32::from(max), window, cx)
        });
        let sort_mode = choice_select(sort_mode_choices(), None, window, cx);
        let sort_kind = choice_select(sort_kind_choices(), None, window, cx);
        // Enter and leaving the field commit what was typed.
        let mut subscriptions: Vec<Subscription> = Number::ALL
            .into_iter()
            .map(|number| {
                cx.subscribe_in(
                    &fields[number.index()].state,
                    window,
                    move |this, _, event: &InputEvent, window, cx| {
                        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                            this.commit(number, window, cx);
                        }
                    },
                )
            })
            .collect();
        subscriptions.push(on_choice(&sort_mode, window, cx, |this, mode, _, _| {
            this.send(SettingChange::LibrarySortMode(mode));
        }));
        subscriptions.push(on_choice(&sort_kind, window, cx, |this, kind, _, _| {
            this.send(SettingChange::LibrarySortKind(kind));
        }));
        Self {
            link,
            settings: None,
            connected: false,
            fields,
            sort_mode,
            sort_kind,
            _subscriptions: subscriptions,
        }
    }

    /// The language changed: the sort selects hold their options in the new language again, with the same value chosen.
    pub fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::row::set_choices(&self.sort_mode, sort_mode_choices(), window, cx);
        super::row::set_choices(&self.sort_kind, sort_kind_choices(), window, cx);
        cx.notify();
    }

    /// The values the selects show now, for the live switch test.
    #[cfg(test)]
    pub fn selection_snapshot(&self, cx: &App) -> Vec<String> {
        vec![
            format!("{:?}", self.sort_mode.read(cx).selected_value()),
            format!("{:?}", self.sort_kind.read(cx).selected_value()),
        ]
    }

    /// The settings the page shows now: the last ones the service broadcast.
    #[cfg(test)]
    pub fn shown_settings(&self) -> Option<PortalSettings> {
        self.settings.clone()
    }

    /// Whether the service is connected.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected != connected {
            self.connected = connected;
            cx.notify();
        }
    }

    /// The service reported every setting (Welcome): every control shows its value.
    pub fn load(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(settings.clone());
        for number in Number::ALL {
            self.fields[number.index()].show(u32::from(number.value(settings)), window, cx);
        }
        show_choice(&self.sort_mode, &settings.library_sort_mode, window, cx);
        show_choice(&self.sort_kind, &settings.library_sort_kind, window, cx);
        cx.notify();
    }

    /// A setting changed or its change was refused: `settings` holds the broadcast values, and the control of `change`
    /// shows its broadcast value again.
    pub fn on_setting(
        &mut self,
        settings: &PortalSettings,
        change: &SettingChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings = Some(settings.clone());
        if let Some(number) = Number::of(change) {
            self.fields[number.index()].show(u32::from(number.value(settings)), window, cx);
        }
        match change {
            SettingChange::LibrarySortMode(_) => show_choice(&self.sort_mode, &settings.library_sort_mode, window, cx),
            SettingChange::LibrarySortKind(_) => show_choice(&self.sort_kind, &settings.library_sort_kind, window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Whether the cursor is in a field of this page (Escape then belongs to the field).
    pub fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.fields.iter().any(|field| field.focused(window, cx))
            || self.sort_mode.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.sort_kind.read(cx).focus_handle(cx).contains_focused(window, cx)
    }

    /// Sends `change`; the controls keep showing the broadcast value until the service answers.
    fn send(&self, change: SettingChange) {
        if self.state() == ControlState::Enabled {
            self.link.send(PortalRequest::Change(change));
        }
    }

    /// A switch that shows `checked` and sends the change `make` builds from the new value. The view tests find it by `id`.
    fn switch(
        &self,
        id: &'static str,
        checked: bool,
        disabled: bool,
        label: SharedString,
        make: fn(bool) -> SettingChange,
        cx: &mut Context<Self>,
    ) -> Div {
        div().flex_none().debug_selector(move || id.to_owned()).child(
            Switch::new(id)
                .checked(checked)
                .disabled(disabled)
                .accessibility_label(label)
                .on_click(cx.listener(move |this, value: &bool, _, _| this.send(make(*value)))),
        )
    }

    fn state(&self) -> ControlState {
        control_state(self.settings.is_some(), self.connected)
    }

    /// Commits a numeric field: the clamped value is shown and sent when it differs from the broadcast one.
    fn commit(&mut self, number: Number, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let previous = number.value(settings);
        let field = &self.fields[number.index()];
        if self.state() != ControlState::Enabled {
            field.show(u32::from(previous), window, cx);
            return;
        }
        // The field clamps to the range of the number, which fits a byte.
        if let Some(value) = field
            .commit(u32::from(previous), window, cx)
            .and_then(|value| u8::try_from(value).ok())
        {
            self.link.send(PortalRequest::Change(number.change(value)));
        }
    }

    fn number_input(&self, number: Number) -> impl IntoElement {
        div()
            .w(px(NUMBER_WIDTH))
            .child(Input::new(&self.fields[number.index()].state).disabled(self.state().disabled()))
    }
}

impl Render for PersonalPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state();
        let disabled = state.disabled();
        // Until the first Welcome nothing is shown; the rows are skeletons then.
        let settings = self.settings.clone();
        let flag = |read: fn(&PortalSettings) -> bool| settings.as_ref().is_some_and(read);

        let bin = super::bin_name();
        let corrupt = SettingRow::new(
            tr("Portal.PersonalSettingPage.Delete"),
            Some(tr_with(
                "Portal.PersonalSettingPage.Delete.Description",
                &[("bin", &bin)],
            )),
        )
        .control(
            self.switch(
                "corrupt-themes",
                flag(|s| s.delete_corrupt),
                disabled,
                tr("Portal.PersonalSettingPage.Delete"),
                SettingChange::DeleteCorrupt,
                cx,
            ),
            40.,
        )
        .footer(div().text_xs().text_color(cx.theme().muted_foreground).child(tr_with(
            "Portal.PersonalSettingPage.Delete.DeleteHint",
            &[("bin", &bin)],
        )))
        .state(state)
        .build(cx);

        // Theme Preview holds four switches in the legacy order: the store's two, then the library's two. Each Hide Details
        // has nothing to hide while its preview is off.
        let store_preview_on = flag(|s| s.store_preview);
        let library_preview_on = flag(|s| s.library_preview);
        let preview = SettingRow::new(
            tr("Portal.PersonalSettingPage.Preview"),
            Some(tr("Portal.PersonalSettingPage.Preview.Description")),
        )
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Preview.StorePreview"),
            self.switch(
                "store-preview",
                store_preview_on,
                disabled,
                label_text("Portal.PersonalSettingPage.Preview.StorePreview"),
                SettingChange::StorePreview,
                cx,
            ),
        ))
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Preview.StorePreviewHide"),
            self.switch(
                "store-preview-hide",
                flag(|s| s.store_preview_hide),
                disabled || !store_preview_on,
                label_text("Portal.PersonalSettingPage.Preview.StorePreviewHide"),
                SettingChange::StorePreviewHide,
                cx,
            ),
        ))
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Preview.LibraryPreview"),
            self.switch(
                "library-preview",
                library_preview_on,
                disabled,
                label_text("Portal.PersonalSettingPage.Preview.LibraryPreview"),
                SettingChange::LibraryPreview,
                cx,
            ),
        ))
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Preview.LibraryPreviewHide"),
            self.switch(
                "library-preview-hide",
                flag(|s| s.library_preview_hide),
                disabled || !library_preview_on,
                label_text("Portal.PersonalSettingPage.Preview.LibraryPreviewHide"),
                SettingChange::LibraryPreviewHide,
                cx,
            ),
        ))
        .state(state)
        .build(cx);

        let adaptive = SettingRow::new(
            tr("Portal.PersonalSettingPage.Adaptive"),
            Some(tr("Portal.PersonalSettingPage.Adaptive.Description")),
        )
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Adaptive.AdaptiveMargin"),
            self.number_input(Number::Margin),
        ))
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Adaptive.AdaptiveLayout"),
            self.number_input(Number::Layout),
        ))
        .state(state)
        .build(cx);

        let sorting = SettingRow::new(
            tr("Portal.PersonalSettingPage.Sort"),
            Some(tr("Portal.PersonalSettingPage.Sort.Description")),
        )
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Sort.SortMode"),
            select_box(&self.sort_mode, disabled),
        ))
        .footer(footer_line(
            label_text("Portal.PersonalSettingPage.Sort.SortKind"),
            select_box(&self.sort_kind, disabled),
        ))
        .state(state)
        .build(cx);

        let duration = SettingRow::new(
            tr("Portal.PersonalSettingPage.Duration"),
            Some(tr("Portal.PersonalSettingPage.Duration.Description")),
        )
        .control(self.number_input(Number::StoreDuration), NUMBER_WIDTH)
        .state(state)
        .build(cx);

        let store_start = SettingRow::new(
            tr("Portal.PersonalSettingPage.StoreStart"),
            Some(tr("Portal.PersonalSettingPage.StoreStart.Description")),
        )
        .control(
            self.switch(
                "store-start",
                flag(|s| s.store_start),
                disabled,
                tr("Portal.PersonalSettingPage.StoreStart"),
                SettingChange::StoreStart,
                cx,
            ),
            40.,
        )
        .state(state)
        .build(cx);

        let adult = SettingRow::new(
            tr("Portal.PersonalSettingPage.Adult"),
            Some(tr("Portal.PersonalSettingPage.Adult.Description")),
        )
        .control(
            self.switch(
                "store-adult",
                flag(|s| s.store_adult),
                disabled,
                tr("Portal.PersonalSettingPage.Adult"),
                SettingChange::StoreAdult,
                cx,
            ),
            40.,
        )
        .state(state)
        .build(cx);

        // Built after the store's Auto Start: both rows read "Auto Start" in English, and the table test of rows.rs gives the
        // nth drawing of a shared text to the nth key that gave it.
        let confirm = SettingRow::new(
            tr("Portal.PersonalSettingPage.Confirm"),
            Some(tr("Portal.PersonalSettingPage.Confirm.Description")),
        )
        .control(
            self.switch(
                "delete-confirm",
                flag(|s| s.delete_confirm),
                disabled,
                tr("Portal.PersonalSettingPage.Confirm"),
                SettingChange::DeleteConfirm,
                cx,
            ),
            40.,
        )
        .state(state)
        .build(cx);

        let library_start = SettingRow::new(
            tr("Portal.PersonalSettingPage.LibraryStart"),
            Some(tr("Portal.PersonalSettingPage.LibraryStart.Description")),
        )
        .control(
            self.switch(
                "library-start",
                flag(|s| s.library_start),
                disabled,
                tr("Portal.PersonalSettingPage.LibraryStart"),
                SettingChange::LibraryStart,
                cx,
            ),
            40.,
        )
        .state(state)
        .build(cx);

        let store_pagination = SettingRow::new(
            tr("Portal.PersonalSettingPage.Store"),
            Some(tr("Portal.PersonalSettingPage.Store.Description")),
        )
        .control(self.number_input(Number::StorePagination), NUMBER_WIDTH)
        .state(state)
        .build(cx);

        let pagination = SettingRow::new(
            tr("Portal.PersonalSettingPage.Library"),
            Some(tr("Portal.PersonalSettingPage.Library.Description")),
        )
        .control(self.number_input(Number::Pagination), NUMBER_WIDTH)
        .state(state)
        .build(cx);

        super::column(
            "settings-personal",
            vec![
                super::group(tr("Portal.Area.Store"), vec![duration, store_start, adult]),
                super::group(
                    tr("Portal.SettingsPage.GroupLibrary"),
                    vec![confirm, corrupt, library_start],
                ),
                super::group(
                    tr("Portal.SettingsPage.GroupAppearance"),
                    vec![preview, adaptive, sorting, store_pagination, pagination],
                ),
            ],
        )
    }
}

/// The options of Sort Mode, in the order of the legacy select.
pub fn sort_mode_choices() -> Vec<Choice<SortMode>> {
    [
        (SortMode::Name, "Portal.Enum.SortModeType.Name"),
        (SortMode::Creation, "Portal.Enum.SortModeType.Creation"),
        (SortMode::Modification, "Portal.Enum.SortModeType.Modification"),
    ]
    .into_iter()
    .map(|(mode, key)| Choice::new(mode, tr(key)))
    .collect()
}

/// The options of Sort Type.
pub fn sort_kind_choices() -> Vec<Choice<SortKind>> {
    [
        (SortKind::Ascending, "Portal.Enum.SortKindType.Ascending"),
        (SortKind::Descending, "Portal.Enum.SortKindType.Descending"),
    ]
    .into_iter()
    .map(|(kind, key)| Choice::new(kind, tr(key)))
    .collect()
}

/// The legacy keys of the rows this page shows, in the order of its rows (`rows::SETTING_ROWS` is checked against it).
#[cfg(test)]
pub const KEYS: &[&str] = &[
    "Portal.PersonalSettingPage.Duration",
    "Portal.PersonalSettingPage.StoreStart",
    "Portal.PersonalSettingPage.Adult",
    "Portal.PersonalSettingPage.Confirm",
    "Portal.PersonalSettingPage.Delete",
    "Portal.PersonalSettingPage.LibraryStart",
    "Portal.PersonalSettingPage.Preview",
    "Portal.PersonalSettingPage.Preview.StorePreview",
    "Portal.PersonalSettingPage.Preview.StorePreviewHide",
    "Portal.PersonalSettingPage.Preview.LibraryPreview",
    "Portal.PersonalSettingPage.Preview.LibraryPreviewHide",
    "Portal.PersonalSettingPage.Adaptive",
    "Portal.PersonalSettingPage.Adaptive.AdaptiveMargin",
    "Portal.PersonalSettingPage.Adaptive.AdaptiveLayout",
    "Portal.PersonalSettingPage.Sort",
    "Portal.PersonalSettingPage.Sort.SortMode",
    "Portal.PersonalSettingPage.Sort.SortKind",
    "Portal.PersonalSettingPage.Store",
    "Portal.PersonalSettingPage.Library",
];

#[cfg(test)]
mod tests {
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};
    use sucrose_core::settings::{SortKind, SortMode};
    use sucrose_ipc::portal::{PortalRequest, PortalSettings, SettingChange};

    use super::{KEYS, Number, PersonalPage, sort_kind_choices, sort_mode_choices};
    use crate::ipc::ServiceLink;

    #[test]
    fn settings_number_fields_have_the_legacy_ranges() {
        assert_eq!(Number::Margin.range(), (5, 25));
        assert_eq!(Number::Layout.range(), (0, 100));
        assert_eq!(Number::Pagination.range(), (1, 100));
        assert_eq!(Number::StoreDuration.range(), (1, 24));
        assert_eq!(Number::StorePagination.range(), (1, 100));
    }

    #[test]
    fn settings_number_field_changes_name_their_setting() {
        assert_eq!(Number::Pagination.change(10), SettingChange::LibraryPagination(10));
        assert_eq!(Number::Margin.change(7), SettingChange::AdaptiveMargin(7));
        assert_eq!(Number::Layout.change(0), SettingChange::AdaptiveLayout(0));
        assert_eq!(Number::StoreDuration.change(6), SettingChange::StoreDuration(6));
        assert_eq!(Number::StorePagination.change(40), SettingChange::StorePagination(40));
    }

    #[test]
    fn settings_number_field_reads_the_broadcast_value() {
        let settings = PortalSettings {
            store_duration: 7,
            store_pagination: 44,
            library_pagination: 12,
            ..PortalSettings::default()
        };
        assert_eq!(Number::StoreDuration.value(&settings), 7);
        assert_eq!(Number::StorePagination.value(&settings), 44);
        assert_eq!(Number::Pagination.value(&settings), 12);
    }

    #[test]
    fn personal_store_rows_follow_the_legacy_order() {
        // Store Refresh, Auto Start and Unsafe Content open the page; Theme Preview lists the store's two switches before
        // the library's two; Store Pagination sits before Library Pagination (portal.md section 4). The test of rows.rs
        // draws the page and reads the same order back from the frame.
        let at = |key: &str| {
            KEYS.iter()
                .position(|known| *known == key)
                .unwrap_or_else(|| panic!("{key} is not a row of the page"))
        };
        let order = [
            "Portal.PersonalSettingPage.Duration",
            "Portal.PersonalSettingPage.StoreStart",
            "Portal.PersonalSettingPage.Adult",
            "Portal.PersonalSettingPage.Confirm",
            "Portal.PersonalSettingPage.Delete",
            "Portal.PersonalSettingPage.LibraryStart",
            "Portal.PersonalSettingPage.Preview",
            "Portal.PersonalSettingPage.Preview.StorePreview",
            "Portal.PersonalSettingPage.Preview.StorePreviewHide",
            "Portal.PersonalSettingPage.Preview.LibraryPreview",
            "Portal.PersonalSettingPage.Preview.LibraryPreviewHide",
            "Portal.PersonalSettingPage.Adaptive",
            "Portal.PersonalSettingPage.Sort",
            "Portal.PersonalSettingPage.Store",
            "Portal.PersonalSettingPage.Library",
        ];
        let positions: Vec<usize> = order.iter().map(|key| at(key)).collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{positions:?}");
        assert!(
            !KEYS.contains(&"Portal.PersonalSettingPage.Server"),
            "no Store Server row (D-020)"
        );
    }

    /// A Personal page on a connected link that the service reported the default settings to.
    fn loaded_page(
        cx: &mut TestAppContext,
    ) -> (
        Entity<PersonalPage>,
        &mut VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (page, window) = cx.add_window_view(move |window, cx| PersonalPage::new(link, window, cx));
        page.update_in(window, |page, window, cx| {
            page.set_connected(true, cx);
            page.load(&PortalSettings::default(), window, cx);
        });
        window.run_until_parked();
        (page, window, queue)
    }

    /// Types `text` into the field of `number` and commits it, as Enter does.
    fn type_and_commit(
        page: &Entity<PersonalPage>,
        window: &mut VisualTestContext,
        number: Number,
        text: &'static str,
    ) {
        page.update_in(window, |page, window, cx| {
            page.fields[number.index()]
                .state
                .update(cx, |state, cx| state.set_value(text, window, cx));
            page.commit(number, window, cx);
        });
    }

    fn field_text(page: &Entity<PersonalPage>, number: Number, window: &mut VisualTestContext) -> String {
        page.read_with(window, |page, cx| {
            page.fields[number.index()].state.read(cx).value().to_string()
        })
    }

    #[gpui_kit::test]
    fn personal_store_numbers_clamp_and_revert(cx: &mut TestAppContext) {
        let (page, window, queue) = loaded_page(cx);
        let _ = queue.try_iter().count();
        assert_eq!(field_text(&page, Number::StoreDuration, window), "3");
        assert_eq!(field_text(&page, Number::StorePagination, window), "30");

        // A value over the range is clamped before it is sent, and the field shows what was sent.
        type_and_commit(&page, window, Number::StoreDuration, "99");
        type_and_commit(&page, window, Number::StorePagination, "0");
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                PortalRequest::Change(SettingChange::StoreDuration(24)),
                PortalRequest::Change(SettingChange::StorePagination(1)),
            ]
        );
        assert_eq!(field_text(&page, Number::StoreDuration, window), "24");
        assert_eq!(field_text(&page, Number::StorePagination, window), "1");

        // The service refuses (or the link is down): the broadcast value comes back, whatever the field showed.
        page.update_in(window, |page, window, cx| {
            let broadcast = PortalSettings::default();
            page.on_setting(&broadcast, &SettingChange::StoreDuration(24), window, cx);
            page.on_setting(&broadcast, &SettingChange::StorePagination(1), window, cx);
        });
        assert_eq!(field_text(&page, Number::StoreDuration, window), "3");
        assert_eq!(field_text(&page, Number::StorePagination, window), "30");

        // An empty field reverts to the value the service reported and sends nothing.
        type_and_commit(&page, window, Number::StoreDuration, "");
        type_and_commit(&page, window, Number::StorePagination, "");
        assert!(queue.try_iter().next().is_none(), "an empty commit sends nothing");
        assert_eq!(field_text(&page, Number::StoreDuration, window), "3");
        assert_eq!(field_text(&page, Number::StorePagination, window), "30");
    }

    /// The Personal page drawn in a test window, with the settings of `settings` reported to it.
    fn drawn_page<'a>(
        cx: &'a mut TestAppContext,
        settings: &PortalSettings,
    ) -> (
        Entity<PersonalPage>,
        &'a mut VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, queue) = ServiceLink::recording();
        let (page, window) = cx.add_window_view(move |window, cx| PersonalPage::new(link, window, cx));
        let settings = settings.clone();
        page.update_in(window, move |page, window, cx| {
            page.set_connected(true, cx);
            page.load(&settings, window, cx);
        });
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        (page, window, queue)
    }

    #[gpui_kit::test]
    fn personal_library_rows_follow_the_settings(cx: &mut TestAppContext) {
        let (page, window, queue) = drawn_page(cx, &PortalSettings::default());
        let _ = queue.try_iter().count();
        let click = |window: &mut VisualTestContext, selector: &'static str| {
            let at = window
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("the page has {selector}"))
                .center();
            window.simulate_click(at, gpui_kit::Modifiers::none());
            window.run_until_parked();
        };
        let shown =
            |window: &mut VisualTestContext| page.read_with(window, |page, _| page.shown_settings().expect("settings"));

        // Both switches show the legacy defaults (on) and send the opposite when pressed.
        let defaults = shown(window);
        assert!(defaults.delete_confirm && defaults.library_start);
        click(window, "delete-confirm");
        click(window, "library-start");
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                PortalRequest::Change(SettingChange::DeleteConfirm(false)),
                PortalRequest::Change(SettingChange::LibraryStart(false)),
            ]
        );

        // Until the service answers the page keeps showing what it broadcast: a rejected change leaves it as it was.
        let current = shown(window);
        assert!(current.delete_confirm && current.library_start);
        page.update_in(window, |page, window, cx| {
            page.on_setting(&defaults, &SettingChange::DeleteConfirm(false), window, cx);
        });
        let current = shown(window);
        assert!(current.delete_confirm, "a rejection puts the broadcast value back");

        // The service stores the change and tells the page: now it shows it, and the next press sends the opposite again.
        let mut off = PortalSettings::default();
        off.apply(&SettingChange::DeleteConfirm(false));
        off.apply(&SettingChange::LibraryStart(false));
        page.update_in(window, |page, window, cx| {
            page.on_setting(&off, &SettingChange::LibraryStart(false), window, cx);
        });
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        let current = shown(window);
        assert!(!current.delete_confirm && !current.library_start);
        click(window, "delete-confirm");
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [PortalRequest::Change(SettingChange::DeleteConfirm(true))]
        );
    }

    #[test]
    fn settings_number_field_is_found_from_its_change() {
        for number in Number::ALL {
            assert_eq!(Number::of(&number.change(9)), Some(number));
        }
        assert_eq!(Number::of(&SettingChange::DeleteCorrupt(true)), None);
    }

    #[test]
    fn settings_sort_mode_offers_name_creation_and_modification() {
        let modes: Vec<SortMode> = sort_mode_choices().into_iter().map(|choice| choice.value).collect();
        assert_eq!(modes, [SortMode::Name, SortMode::Creation, SortMode::Modification]);
        let titles: Vec<String> = sort_mode_choices()
            .into_iter()
            .map(|choice| choice.title.to_string())
            .collect();
        assert_eq!(titles, ["Name", "Creation", "Modification"]);
    }

    #[test]
    fn settings_sort_type_offers_both_directions_with_the_legacy_text() {
        let kinds: Vec<SortKind> = sort_kind_choices().into_iter().map(|choice| choice.value).collect();
        assert_eq!(kinds, [SortKind::Ascending, SortKind::Descending]);
        let titles: Vec<String> = sort_kind_choices()
            .into_iter()
            .map(|choice| choice.title.to_string())
            .collect();
        assert_eq!(titles, ["Ascending [A-Z]", "Descending [Z-A]"]);
    }
}

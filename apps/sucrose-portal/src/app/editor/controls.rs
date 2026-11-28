//! The controls of the properties editor (PROP-01, UI-SPEC "Properties editor window"): one view per control type,
//! in file order, 16 px apart with the label above the control (a checkbox carries its label). Every control sends the
//! whole control as it holds it in one ChangeProperty request; the service takes only the value and checks it by type
//! (T-04-114), so the editor never decides what is valid.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, button::Button, checkbox::Checkbox, h_flex, select::Select, tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::properties::{Control, ControlKind, SucroseProperties};
use sucrose_ipc::portal::PortalRequest;

use super::{PropertiesEditor, localized};
use crate::{
    i18n::tr_with,
    settings::row::{Choice, ChoiceSelect, choice_select, on_choice},
};

/// The width of a control: the window's 400 px minus the 16 px padding on both sides.
pub const CONTROL_WIDTH: f32 = 368.0;

/// A control that holds GPUI state of its own.
pub struct Field {
    /// The property name.
    pub key: String,
    /// The state.
    pub state: FieldState,
}

/// The state of one [`Field`].
pub enum FieldState {
    /// A dropdown: the select holds the index of the item as its value.
    Dropdown(ChoiceSelect<usize>),
}

impl PropertiesEditor {
    /// Creates the state of the controls that need one; `properties` is the document just read.
    pub(super) fn build_fields(&mut self, properties: &SucroseProperties, window: &mut Window, cx: &mut Context<Self>) {
        let culture = self.culture().map(str::to_owned);
        for (key, control) in &properties.list {
            if let ControlKind::Dropdown { value, items, .. } = &control.kind {
                let choices: Vec<Choice<usize>> = items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        Choice::new(
                            index,
                            SharedString::from(localized(properties, culture.as_deref(), item)),
                        )
                    })
                    .collect();
                let selected = usize::try_from(*value).ok();
                let select = choice_select(choices, selected.as_ref(), window, cx);
                let name = key.clone();
                self.subscriptions
                    .push(on_choice(&select, window, cx, move |this, index, _, cx| {
                        this.on_dropdown(&name, index, cx);
                    }));
                self.fields.push(Field {
                    key: key.clone(),
                    state: FieldState::Dropdown(select),
                });
            }
        }
    }

    /// Changes the control `key` with `apply` and sends it whole. Nothing is sent for a control the document lacks.
    pub(super) fn send_value(&mut self, key: &str, apply: impl FnOnce(&mut ControlKind), cx: &mut Context<Self>) {
        let Some(properties) = &mut self.properties else {
            return;
        };
        let Some((_, control)) = properties.list.iter_mut().find(|(name, _)| name == key) else {
            return;
        };
        apply(&mut control.kind);
        let text = control.to_json_value().to_string();
        self.link.send(PortalRequest::ChangeProperty {
            folder: self.folder.clone(),
            key: key.to_owned(),
            control: text,
        });
        cx.notify();
    }

    /// The user chose item `index` of a dropdown.
    pub(super) fn on_dropdown(&mut self, key: &str, index: usize, cx: &mut Context<Self>) {
        let Ok(value) = i64::try_from(index) else {
            return;
        };
        self.send_value(
            key,
            |kind| {
                if let ControlKind::Dropdown { items, .. } = kind {
                    *kind = ControlKind::dropdown(value, std::mem::take(items));
                }
            },
            cx,
        );
    }

    /// The user switched a checkbox.
    pub(super) fn on_checkbox(&mut self, key: &str, checked: bool, cx: &mut Context<Self>) {
        self.send_value(
            key,
            |kind| {
                if let ControlKind::Checkbox { value } = kind {
                    *value = checked;
                }
            },
            cx,
        );
    }

    /// The user pressed a button: the page gets the key (the control itself does not change).
    pub(super) fn on_button(&mut self, key: &str, cx: &mut Context<Self>) {
        self.send_value(key, |_| {}, cx);
    }

    /// The label of a control above it, with the help icon when the control has help text.
    pub(super) fn label_row(&self, key: &str, control: &Control, position: usize, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let help = control.help.as_deref().filter(|help| !help.is_empty()).map(|help| {
            self.properties.as_ref().map_or_else(
                || help.to_owned(),
                |properties| localized(properties, self.culture(), help),
            )
        });
        h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.label_of(key, control)),
            )
            .when_some(help, |row, help| {
                row.child(
                    div()
                        .id(("property-help", position))
                        .child(
                            Icon::new(IconName::Info)
                                .with_size(px(12.))
                                .text_color(theme.muted_foreground),
                        )
                        .tooltip(move |window, cx| Tooltip::new(help.clone()).build(window, cx)),
                )
            })
            .into_any_element()
    }

    /// The view of every control but the slider.
    pub(super) fn render_field(&self, key: &str, control: &Control, position: usize, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match &control.kind {
            ControlKind::Label { value } => {
                let text = self.properties.as_ref().map_or_else(
                    || value.clone(),
                    |properties| localized(properties, self.culture(), value),
                );
                div().w_full().text_sm().child(text).into_any_element()
            }
            ControlKind::Button { value } => {
                let caption = self.properties.as_ref().map_or_else(
                    || value.clone(),
                    |properties| localized(properties, self.culture(), value),
                );
                let name = key.to_owned();
                Button::new(("property-button", position))
                    .outline()
                    .w_full()
                    .label(caption)
                    .on_click(cx.listener(move |this, _, _, cx| this.on_button(&name, cx)))
                    .into_any_element()
            }
            ControlKind::Checkbox { value } => {
                let name = key.to_owned();
                let help = control.help.as_deref().filter(|help| !help.is_empty()).map(|help| {
                    self.properties.as_ref().map_or_else(
                        || help.to_owned(),
                        |properties| localized(properties, self.culture(), help),
                    )
                });
                Checkbox::new(("property-checkbox", position))
                    .label(self.label_of(key, control))
                    .checked(*value)
                    .when_some(help, |checkbox, help| checkbox.tooltip(help))
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| this.on_checkbox(&name, *checked, cx)))
                    .into_any_element()
            }
            ControlKind::Dropdown { .. } => {
                let Some(Field {
                    state: FieldState::Dropdown(select),
                    ..
                }) = self.fields.iter().find(|field| field.key == key)
                else {
                    return div().into_any_element();
                };
                v_flex()
                    .id(("property-dropdown", position))
                    .w_full()
                    .gap_1()
                    .child(self.label_row(key, control, position, cx))
                    // A select takes the whole row width; a box of its own width keeps it in the column (docs/GPUI.md).
                    .child(div().w(px(CONTROL_WIDTH)).child(Select::new(select)))
                    .into_any_element()
            }
            other => div()
                .w_full()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr_with("Property.Type.NotSupport", &[("type", other.type_name())]))
                .into_any_element(),
        }
    }
}

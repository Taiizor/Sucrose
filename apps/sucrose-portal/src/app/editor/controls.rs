//! The controls of the properties editor (PROP-01, UI-SPEC "Properties editor window"): one view per control type,
//! in file order, 16 px apart with the label above the control (a checkbox carries its label). Every control sends the
//! whole control as it holds it in one ChangeProperty request; the service takes only the value and checks it by type
//! (T-04-114), so the editor never decides what is valid.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState, NumberInput},
    popover::Popover,
    select::Select,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::properties::{Control, ControlKind, SucroseProperties};
use sucrose_ipc::portal::{PortalRequest, PropertyFileOutcome};

use super::{PropertiesEditor, localized};
use crate::{
    close::close_window,
    dialogs::{DIALOG_WIDTH, body, footer},
    i18n::{tr, tr_with},
    settings::row::{Choice, ChoiceSelect, choice_select, on_choice, set_choices},
    theme::{own_direction, own_direction_tooltip},
};

/// The width of a control: the window's 400 px minus the 16 px padding on both sides.
pub const CONTROL_WIDTH: f32 = 368.0;
/// The width a file select leaves for its two icon buttons (UI-SPEC: width minus 72 px).
const FILE_BUTTONS_WIDTH: f32 = 72.0;
/// A text, number or password field sends this long after the last keystroke (UI-SPEC Live apply).
pub const TEXT_DELAY: Duration = Duration::from_millis(300);
/// The longest text a textbox or passwordbox takes; the service refuses more (T-04-114).
pub const MAX_TEXT_CHARS: usize = 4096;
/// The side of the swatch of a colorpicker.
const SWATCH: f32 = 24.0;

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
    /// A textbox, passwordbox or numberbox.
    Text(TextField),
    /// A filedropdown.
    File(FileField),
    /// A colorpicker.
    Color(ColorField),
}

/// What a text field's text means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextKind {
    /// Free text.
    Text,
    /// Text shown masked.
    Password,
    /// A number between two bounds with a count of decimal places.
    Number {
        /// Lowest value.
        min: f64,
        /// Highest value.
        max: f64,
        /// Decimal places.
        places: i64,
    },
}

/// A text, number or password input and the send that waits for its 300 ms.
pub struct TextField {
    /// What the text means.
    pub kind: TextKind,
    /// The input.
    pub state: Entity<InputState>,
    /// The send after the last keystroke; replacing it cancels the one before.
    pub pending: Option<Task<()>>,
    /// Whether a password is shown in the clear; every window starts masked.
    pub revealed: bool,
}

/// A filedropdown: the select of the files the service listed.
pub struct FileField {
    /// The select; its value is the file name.
    pub select: ChoiceSelect<String>,
    /// The listed files.
    pub files: Vec<String>,
}

/// A colorpicker: the hex input, the popover and the color waiting for Apply Color.
pub struct ColorField {
    /// The hex input.
    pub input: Entity<InputState>,
    /// Whether the popover is open.
    pub open: bool,
    /// The color chosen in the popover (as #AARRGGBB), sent only by Apply Color.
    pub draft: Option<String>,
}

/// The title, message and close button keys of the dialog a failed file action opens: the legacy File in Use and Access
/// Warning dialogs, and one for a file the control's filter does not accept. A successful action has no dialog.
#[must_use]
pub fn file_dialog_keys(outcome: PropertyFileOutcome) -> Option<[&'static str; 3]> {
    match outcome {
        PropertyFileOutcome::InUse => Some([
            "Property.FileDropDown.Lock.Title",
            "Property.FileDropDown.Lock.Message",
            "Property.FileDropDown.Lock.Close",
        ]),
        PropertyFileOutcome::AccessDenied => Some([
            "Property.FileDropDown.Access.Title",
            "Property.FileDropDown.Access.Message",
            "Property.FileDropDown.Access.Close",
        ]),
        PropertyFileOutcome::Refused => Some([
            "Property.FileDropDown.Refused.Title",
            "Property.FileDropDown.Refused.Message",
            "Property.FileDropDown.Access.Close",
        ]),
        PropertyFileOutcome::Added | PropertyFileOutcome::Deleted => None,
    }
}

/// What Escape does in the editor window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeAction {
    /// Close the open popup and nothing else.
    ClosePopup,
    /// The key belongs to the field that has the focus.
    Nothing,
    /// Close the window.
    CloseWindow,
}

/// Escape closes an open popup first, then the window when no field has the focus (UI-SPEC E7 keyboard).
#[must_use]
pub fn escape_action(popup_open: bool, field_focused: bool) -> EscapeAction {
    if popup_open {
        EscapeAction::ClosePopup
    } else if field_focused {
        EscapeAction::Nothing
    } else {
        EscapeAction::CloseWindow
    }
}

/// The number a numberbox commits from its text: inside `min` and `max`, with `places` decimal places. Nothing for an empty
/// text or one that is no number, which reverts the field (UI-SPEC E7).
#[must_use]
pub fn commit_number(text: &str, min: f64, max: f64, places: i64) -> Option<f64> {
    let parsed: f64 = text.trim().replace(',', ".").parse().ok()?;
    if !parsed.is_finite() {
        return None;
    }
    let held = if min <= max { parsed.clamp(min, max) } else { parsed };
    let factor = 10f64.powi(i32::try_from(places.clamp(0, 15)).unwrap_or(0));
    Some((held * factor).round() / factor)
}

/// A number as its field shows it: exactly `places` decimal places.
#[must_use]
pub fn format_number(value: f64, places: i64) -> String {
    let places = usize::try_from(places.clamp(0, 15)).unwrap_or(0);
    format!("{value:.places$}")
}

/// The alpha, red, green and blue of `#AARRGGBB` or `#RRGGBB` (opaque).
#[must_use]
pub fn parse_color(text: &str) -> Option<[u8; 4]> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    match digits.len() {
        6 => Some([255, byte(0)?, byte(2)?, byte(4)?]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

/// A color as `#AARRGGBB` in capitals, the form the showcase themes use.
#[must_use]
pub fn color_text(argb: [u8; 4]) -> String {
    format!("#{:02X}{:02X}{:02X}{:02X}", argb[0], argb[1], argb[2], argb[3])
}

/// The colors of the popover: a gray row and five lightness rows of eight hues, as #AARRGGBB.
#[must_use]
pub fn palette() -> Vec<String> {
    let mut colors = Vec::new();
    for step in 0_u8..8 {
        let level = (f32::from(step) / 7.0 * 255.0).round().clamp(0.0, 255.0) as u8;
        colors.push(color_text([255, level, level, level]));
    }
    for lightness in [0.25_f32, 0.4, 0.55, 0.7, 0.85] {
        for hue in [0.0_f32, 30.0, 60.0, 120.0, 180.0, 210.0, 270.0, 320.0] {
            let color = Rgba::from(hsla(hue / 360.0, 0.8, lightness, 1.0));
            let byte = |channel: f32| (channel * 255.0).round().clamp(0.0, 255.0) as u8;
            colors.push(color_text([255, byte(color.r), byte(color.g), byte(color.b)]));
        }
    }
    colors
}

/// A color text as a GPUI color; an invalid text is transparent.
fn swatch_color(text: &str) -> Rgba {
    let [a, r, g, b] = parse_color(text).unwrap_or([0, 0, 0, 0]);
    rgba(u32::from_be_bytes([r, g, b, a]))
}

impl PropertiesEditor {
    /// The options of every dropdown again, in the texts of `culture`; the chosen index stays.
    pub(super) fn rebuild_dropdowns(&mut self, culture: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(properties) = &self.properties else { return };
        for (key, control) in &properties.list {
            let ControlKind::Dropdown { items, .. } = &control.kind else {
                continue;
            };
            let Some(Field {
                state: FieldState::Dropdown(select),
                ..
            }) = self.fields.iter().find(|field| &field.key == key)
            else {
                continue;
            };
            let choices: Vec<Choice<usize>> = items
                .iter()
                .enumerate()
                .map(|(index, item)| Choice::new(index, SharedString::from(localized(properties, culture, item))))
                .collect();
            set_choices(select, choices, window, cx);
        }
    }

    /// Creates the state of the controls that need one; `properties` is the document just read.
    pub(super) fn build_fields(&mut self, properties: &SucroseProperties, window: &mut Window, cx: &mut Context<Self>) {
        let culture = self.culture().map(str::to_owned);
        for (key, control) in &properties.list {
            let state = match &control.kind {
                ControlKind::Dropdown { value, items, .. } => {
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
                    FieldState::Dropdown(select)
                }
                ControlKind::Textbox { value } => self.text_field(key, TextKind::Text, value, window, cx),
                ControlKind::Passwordbox { value } => self.text_field(key, TextKind::Password, value, window, cx),
                ControlKind::Numberbox {
                    min,
                    max,
                    places,
                    value,
                } => {
                    let kind = TextKind::Number {
                        min: *min,
                        max: *max,
                        places: *places,
                    };
                    self.text_field(key, kind, &format_number(*value, *places), window, cx)
                }
                ControlKind::Filedropdown { value, files, .. } => {
                    let files = files.clone().unwrap_or_default();
                    let choices: Vec<Choice<String>> = files
                        .iter()
                        .map(|file| Choice::new(file.clone(), SharedString::from(file.clone())))
                        .collect();
                    let selected = files.contains(value).then(|| value.clone());
                    let select = choice_select(choices, selected.as_ref(), window, cx);
                    let name = key.clone();
                    self.subscriptions
                        .push(on_choice(&select, window, cx, move |this, file, _, cx| {
                            this.on_file(&name, file, cx);
                        }));
                    FieldState::File(FileField { select, files })
                }
                ControlKind::Colorpicker { value } => {
                    let input = cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(value.clone())
                            .validate(|text, _| {
                                text.chars().count() <= 9 && text.chars().all(|c| c == '#' || c.is_ascii_hexdigit())
                            })
                    });
                    let name = key.clone();
                    self.subscriptions.push(cx.subscribe_in(
                        &input,
                        window,
                        move |this, _, event: &InputEvent, window, cx| {
                            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                                this.commit_color_text(&name, window, cx);
                            }
                        },
                    ));
                    FieldState::Color(ColorField {
                        input,
                        open: false,
                        draft: None,
                    })
                }
                _ => continue,
            };
            self.fields.push(Field {
                key: key.clone(),
                state,
            });
        }
    }

    /// An input for a text, password or number control, with its events wired to the 300 ms rule.
    fn text_field(
        &mut self,
        key: &str,
        kind: TextKind,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> FieldState {
        let state = cx.new(|cx| {
            let state = InputState::new(window, cx).default_value(text.to_owned());
            match kind {
                TextKind::Text => state.validate(|text, _| text.chars().count() <= MAX_TEXT_CHARS),
                TextKind::Password => state
                    .masked(true)
                    .validate(|text, _| text.chars().count() <= MAX_TEXT_CHARS),
                TextKind::Number { min, max, .. } => state.min(min).max(max).step(1.0).validate(|text, _| {
                    text.len() <= 32 && text.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | '.' | ','))
                }),
            }
        });
        let name = key.to_owned();
        self.subscriptions.push(
            cx.subscribe_in(
                &state,
                window,
                move |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => this.schedule_text(&name, window, cx),
                    InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_text(&name, window, cx),
                    InputEvent::Focus => {}
                },
            ),
        );
        FieldState::Text(TextField {
            kind,
            state,
            pending: None,
            revealed: false,
        })
    }

    /// The field of `key`, mutably.
    fn field_mut(&mut self, key: &str) -> Option<&mut FieldState> {
        self.fields
            .iter_mut()
            .find(|field| field.key == key)
            .map(|field| &mut field.state)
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

    /// The control `key` as the editor holds it.
    fn control(&self, key: &str) -> Option<&Control> {
        self.properties
            .as_ref()?
            .list
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, control)| control)
    }

    /// A key was typed in a text, number or password field: the send waits 300 ms for the next one.
    pub(super) fn schedule_text(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = key.to_owned();
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(TEXT_DELAY).await;
            this.update_in(cx, |this, window, cx| this.commit_text(&name, window, cx))
                .ok();
        });
        if let Some(FieldState::Text(field)) = self.field_mut(key) {
            field.pending = Some(task);
        }
    }

    /// Sends what a text, number or password field holds now: on Enter, on leaving the field and when the 300 ms are over.
    /// A number is clamped to its bounds first and shown with its decimal places; an empty or invalid number reverts.
    pub(super) fn commit_text(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(FieldState::Text(field)) = self.field_mut(key) else {
            return;
        };
        field.pending = None;
        let kind = field.kind;
        let state = field.state.clone();
        let text = state.read(cx).value().to_string();
        let previous = self.control(key).map(|control| control.kind.clone());
        match (kind, previous) {
            (TextKind::Text, Some(ControlKind::Textbox { value })) if value != text => {
                self.send_value(
                    key,
                    |kind| {
                        if let ControlKind::Textbox { value } = kind {
                            *value = text;
                        }
                    },
                    cx,
                );
            }
            (TextKind::Password, Some(ControlKind::Passwordbox { value })) if value != text => {
                self.send_value(
                    key,
                    |kind| {
                        if let ControlKind::Passwordbox { value } = kind {
                            *value = text;
                        }
                    },
                    cx,
                );
            }
            (TextKind::Number { min, max, places }, Some(ControlKind::Numberbox { value: previous, .. })) => {
                let committed = commit_number(&text, min, max, places).unwrap_or(previous);
                let shown = format_number(committed, places);
                if text != shown {
                    state.update(cx, |state, cx| state.set_value(shown, window, cx));
                }
                #[allow(clippy::float_cmp)]
                if committed != previous {
                    self.send_value(
                        key,
                        |kind| {
                            if let ControlKind::Numberbox { value, .. } = kind {
                                *value = committed;
                            }
                        },
                        cx,
                    );
                }
            }
            _ => {}
        }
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

    /// The user chose a file of a filedropdown.
    pub(super) fn on_file(&mut self, key: &str, file: String, cx: &mut Context<Self>) {
        self.send_value(
            key,
            |kind| {
                if let ControlKind::Filedropdown { value, .. } = kind {
                    *value = file;
                }
            },
            cx,
        );
    }

    /// The file the filedropdown `key` holds, when the list has it: the one Delete acts on.
    pub(super) fn selected_file(&self, key: &str) -> Option<String> {
        let ControlKind::Filedropdown { value, .. } = &self.control(key)?.kind else {
            return None;
        };
        let Some(FieldState::File(field)) = self
            .fields
            .iter()
            .find(|field| field.key == key)
            .map(|field| &field.state)
        else {
            return None;
        };
        field.files.contains(value).then(|| value.clone())
    }

    /// The folder button of a filedropdown: the native file picker opens (it takes no filter in GPUI, so the service
    /// checks the chosen file against the control's filter) and the chosen path goes to the service. A cancelled picker
    /// sends nothing.
    pub(super) fn pick_file(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let title = match self.control(key).map(|control| &control.kind) {
            Some(ControlKind::Filedropdown { title, .. }) if !title.is_empty() => Some(self.text_of(title)),
            Some(ControlKind::Filedropdown { .. }) => None,
            _ => return,
        };
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: title.map(SharedString::from),
        });
        let name = key.to_owned();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                this.update(cx, |editor, cx| editor.add_file(&name, &path, cx)).ok();
            }
        })
        .detach();
    }

    /// A file was picked for the filedropdown `key`: the service copies it into the theme's folder after its checks.
    pub(super) fn add_file(&mut self, key: &str, path: &std::path::Path, cx: &mut Context<Self>) {
        let Some(path) = path.to_str() else {
            tracing::info!("a picked file with a name that is not text was ignored");
            return;
        };
        self.link.send(PortalRequest::AddPropertyFile {
            folder: self.folder.clone(),
            key: key.to_owned(),
            path: path.to_owned(),
        });
        cx.notify();
    }

    /// The trash button of a filedropdown asks before it removes the selected file from the theme folder.
    pub(super) fn ask_delete_file(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.selected_file(key) else {
            return;
        };
        let (editor, name) = (cx.entity().downgrade(), key.to_owned());
        window.open_dialog(cx, move |dialog, window, _cx| {
            let (editor, name, file) = (editor.clone(), name.clone(), file.clone());
            dialog
                .title(tr("Property.FileDelete.Title"))
                .w(px(DIALOG_WIDTH))
                .child(body(
                    window,
                    [div()
                        .text_sm()
                        .child(tr_with("Property.FileDelete.Body", &[("file", &file)]))
                        .into_any_element()],
                ))
                .footer(
                    footer()
                        .child(
                            Button::new("delete-file-keep")
                                .outline()
                                .label(tr("Property.FileDelete.Keep"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("delete-file-confirm")
                                .danger()
                                .label(tr("Property.FileDelete.Confirm"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    editor
                                        .update(cx, |editor, cx| editor.delete_file(&name, &file, cx))
                                        .ok();
                                }),
                        ),
                )
        });
    }

    /// The delete of a file was confirmed: the service removes it and sends the document with the new list.
    pub(super) fn delete_file(&mut self, key: &str, file: &str, cx: &mut Context<Self>) {
        self.link.send(PortalRequest::DeletePropertyFile {
            folder: self.folder.clone(),
            key: key.to_owned(),
            file: file.to_owned(),
        });
        cx.notify();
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

    /// The eye of a passwordbox: shows or hides the text.
    pub(super) fn toggle_reveal(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(FieldState::Text(field)) = self.field_mut(key) else {
            return;
        };
        field.revealed = !field.revealed;
        let masked = !field.revealed;
        field.state.update(cx, |state, cx| state.set_masked(masked, window, cx));
        cx.notify();
    }

    /// Whether the password of `key` is shown in the clear.
    #[cfg(test)]
    pub(super) fn revealed(&self, key: &str) -> Option<bool> {
        self.fields.iter().find_map(|field| match &field.state {
            FieldState::Text(text) if field.key == key => Some(text.revealed),
            _ => None,
        })
    }

    /// The hex text of a colorpicker was entered: a valid color is sent as #AARRGGBB, an invalid one goes back.
    pub(super) fn commit_color_text(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(FieldState::Color(field)) = self.field_mut(key) else {
            return;
        };
        let input = field.input.clone();
        let text = input.read(cx).value().to_string();
        match parse_color(&text) {
            Some(argb) => self.apply_color(key, color_text(argb), window, cx),
            None => {
                let stored = match self.control(key).map(|control| &control.kind) {
                    Some(ControlKind::Colorpicker { value }) => value.clone(),
                    _ => return,
                };
                input.update(cx, |state, cx| state.set_value(stored, window, cx));
            }
        }
    }

    /// Sends `color` (#AARRGGBB) as the value of a colorpicker, shows it in the input and closes the popover.
    pub(super) fn apply_color(&mut self, key: &str, color: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(FieldState::Color(field)) = self.field_mut(key) {
            field.open = false;
            field.draft = None;
            let input = field.input.clone();
            let shown = color.clone();
            input.update(cx, |state, cx| state.set_value(shown, window, cx));
        }
        let same = matches!(self.control(key).map(|control| &control.kind), Some(ControlKind::Colorpicker { value }) if *value == color);
        if !same {
            self.send_value(
                key,
                |kind| {
                    if let ControlKind::Colorpicker { value } = kind {
                        *value = color;
                    }
                },
                cx,
            );
        }
        cx.notify();
    }

    /// A color of the popover was picked: it waits for Apply Color.
    pub(super) fn on_color_draft(&mut self, key: &str, color: String, cx: &mut Context<Self>) {
        if let Some(FieldState::Color(field)) = self.field_mut(key) {
            field.draft = Some(color);
        }
        cx.notify();
    }

    /// Apply Color: the picked color is sent.
    pub(super) fn on_color_apply(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let draft = match self.field_mut(key) {
            Some(FieldState::Color(field)) => field.draft.clone(),
            _ => None,
        };
        if let Some(color) = draft {
            self.apply_color(key, color, window, cx);
        } else {
            self.set_color_open(key, false, cx);
        }
    }

    /// Opens or closes the popover of a colorpicker; closing without Apply Color drops the picked color (Discard Color).
    pub(super) fn set_color_open(&mut self, key: &str, open: bool, cx: &mut Context<Self>) {
        if let Some(FieldState::Color(field)) = self.field_mut(key) {
            field.open = open;
            if !open {
                field.draft = None;
            }
        }
        cx.notify();
    }

    /// Whether a popover of the editor is open.
    pub(super) fn popup_open(&self) -> bool {
        self.fields
            .iter()
            .any(|field| matches!(&field.state, FieldState::Color(color) if color.open))
    }

    /// Whether the keyboard focus is inside one of the editor's input fields.
    pub(super) fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.fields.iter().any(|field| match &field.state {
            FieldState::Text(text) => text.state.read(cx).focus_handle(cx).contains_focused(window, cx),
            FieldState::Color(color) => color.input.read(cx).focus_handle(cx).contains_focused(window, cx),
            _ => false,
        })
    }

    /// Escape: an open popup closes first, then the window closes when no field has the focus.
    pub(super) fn on_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match escape_action(self.popup_open(), self.field_focused(window, cx)) {
            EscapeAction::ClosePopup => {
                let open: Vec<String> = self
                    .fields
                    .iter()
                    .filter(|field| matches!(&field.state, FieldState::Color(color) if color.open))
                    .map(|field| field.key.clone())
                    .collect();
                for key in open {
                    self.set_color_open(&key, false, cx);
                }
            }
            EscapeAction::Nothing => {}
            EscapeAction::CloseWindow => close_window(window, cx),
        }
    }

    /// The text of `text` through the document's localization tables.
    fn text_of(&self, text: &str) -> String {
        self.properties.as_ref().map_or_else(
            || text.to_owned(),
            |properties| localized(properties, self.culture(), text),
        )
    }

    /// The help text of a control, when it has some.
    fn help_of(&self, control: &Control) -> Option<String> {
        control
            .help
            .as_deref()
            .filter(|help| !help.is_empty())
            .map(|help| self.text_of(help))
    }

    /// The label of a control above it, with the help icon when the control has help text.
    pub(super) fn label_row(&self, key: &str, control: &Control, position: usize, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let help = self.help_of(control);
        crate::theme::row()
            .gap_1()
            .items_center()
            .child(
                div()
                    .debug_selector(|| "property-label-text".to_owned())
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.drawn_label(key, control)),
            )
            .when_some(help, |row, help| {
                row.child(
                    div()
                        .id(("property-help", position))
                        .debug_selector(|| "property-help".to_owned())
                        .child(
                            Icon::new(IconName::Info)
                                .with_size(px(12.))
                                .text_color(theme.muted_foreground),
                        )
                        // The help is a text of the properties file: in its own direction, at most 260 px wide.
                        .tooltip(own_direction_tooltip(&help)),
                )
            })
            .into_any_element()
    }

    /// The view of every control but the slider.
    pub(super) fn render_field(&self, key: &str, control: &Control, position: usize, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let field = self.fields.iter().find(|field| field.key == key);
        let column = |label: AnyElement| {
            v_flex()
                .id(("property-control", position))
                .w_full()
                .gap_1()
                .child(label)
        };
        match (&control.kind, field.map(|field| &field.state)) {
            (ControlKind::Label { value }, _) => div()
                .w_full()
                .text_sm()
                .child(own_direction(&self.text_of(value)))
                .into_any_element(),
            (ControlKind::Button { value }, _) => {
                let name = key.to_owned();
                Button::new(("property-button", position))
                    .outline()
                    .w_full()
                    .label(own_direction(&self.text_of(value)))
                    .on_click(cx.listener(move |this, _, _, cx| this.on_button(&name, cx)))
                    .into_any_element()
            }
            (ControlKind::Checkbox { value }, _) => {
                let name = key.to_owned();
                let checkbox = Checkbox::new(("property-checkbox", position))
                    .label(self.drawn_label(key, control))
                    .checked(*value)
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| this.on_checkbox(&name, *checked, cx)));
                // A component's own tooltip takes a plain string and has no width, so a help text goes on a wrapper
                // element with its own id: the help in its own direction, at most 260 px wide.
                match self.help_of(control) {
                    Some(help) => div()
                        .id(("property-checkbox-help", position))
                        .debug_selector(|| "property-checkbox-help".to_owned())
                        .child(checkbox)
                        .tooltip(own_direction_tooltip(&help))
                        .into_any_element(),
                    None => checkbox.into_any_element(),
                }
            }
            (ControlKind::Dropdown { .. }, Some(FieldState::Dropdown(select))) => {
                column(self.label_row(key, control, position, cx))
                    // A select takes the whole row width; a box of its own width keeps it in the column (docs/GPUI.md).
                    .child(div().w(px(CONTROL_WIDTH)).child(Select::new(select)))
                    .into_any_element()
            }
            (ControlKind::Textbox { .. }, Some(FieldState::Text(text))) => {
                column(self.label_row(key, control, position, cx))
                    .child(Input::new(&text.state).w(px(CONTROL_WIDTH)))
                    .into_any_element()
            }
            (ControlKind::Numberbox { .. }, Some(FieldState::Text(text))) => {
                column(self.label_row(key, control, position, cx))
                    .child(
                        NumberInput::new(&text.state)
                            .accessibility_label(self.label_of(key, control))
                            .w(px(CONTROL_WIDTH)),
                    )
                    .into_any_element()
            }
            (ControlKind::Passwordbox { .. }, Some(FieldState::Text(text))) => {
                let name = key.to_owned();
                let (icon, label) = if text.revealed {
                    (IconName::EyeOff, tr("Property.Password.Hide"))
                } else {
                    (IconName::Eye, tr("Property.Password.Show"))
                };
                column(self.label_row(key, control, position, cx))
                    .child(
                        Input::new(&text.state).w(px(CONTROL_WIDTH)).suffix(
                            Button::new(("property-reveal", position))
                                .ghost()
                                .xsmall()
                                .icon(icon)
                                .accessibility_label(label)
                                .on_click(
                                    cx.listener(move |this, _, window, cx| this.toggle_reveal(&name, window, cx)),
                                ),
                        ),
                    )
                    .into_any_element()
            }
            (ControlKind::Filedropdown { desc, value, .. }, Some(FieldState::File(file))) => {
                let description = (!desc.is_empty()).then(|| self.text_of(desc));
                let has_selection = file.files.contains(value);
                let (open_key, delete_key) = (key.to_owned(), key.to_owned());
                column(self.label_row(key, control, position, cx))
                    .when_some(description, |column, desc| {
                        column.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(own_direction(&desc)),
                        )
                    })
                    .child(
                        crate::theme::row()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .w(px(CONTROL_WIDTH - FILE_BUTTONS_WIDTH))
                                    .child(Select::new(&file.select).disabled(file.files.is_empty())),
                            )
                            .child(
                                Button::new(("property-file-open", position))
                                    .ghost()
                                    .icon(IconName::FolderOpen)
                                    .tooltip(tr("Property.FileDropDown.OpenTip")) // tooltip: Property.FileDropDown.OpenTip
                                    .accessibility_label(tr("Property.FileDropDown.OpenTip"))
                                    .on_click(
                                        cx.listener(move |this, _, window, cx| this.pick_file(&open_key, window, cx)),
                                    ),
                            )
                            .child(
                                Button::new(("property-file-delete", position))
                                    .ghost()
                                    .icon(IconName::Trash)
                                    .tooltip(tr("Property.FileDropDown.DeleteTip")) // tooltip: Property.FileDropDown.DeleteTip
                                    .accessibility_label(tr("Property.FileDropDown.DeleteTip"))
                                    .disabled(!has_selection)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.ask_delete_file(&delete_key, window, cx);
                                    })),
                            ),
                    )
                    .into_any_element()
            }
            (ControlKind::Colorpicker { value }, Some(FieldState::Color(color))) => {
                column(self.label_row(key, control, position, cx))
                    .child(
                        crate::theme::row()
                            .gap_2()
                            .items_center()
                            .child(self.color_popover(key, value, color, position, cx))
                            .child(Input::new(&color.input).w(px(140.))),
                    )
                    .into_any_element()
            }
            (other, _) => div()
                .w_full()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr_with("Property.Type.NotSupport", &[("type", other.type_name())]))
                .into_any_element(),
        }
    }

    /// The swatch of a colorpicker and its popover: the palette, Discard Color and Apply Color. The Eye Dropper is not drawn:
    /// the platform reports no screen color picker (UI-SPEC, D-002).
    fn color_popover(
        &self,
        key: &str,
        value: &str,
        color: &ColorField,
        position: usize,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let border = theme.border;
        let editor = cx.entity().downgrade();
        let shown = color.draft.clone().unwrap_or_else(|| value.to_owned());
        let name = key.to_owned();
        let toggle = {
            let editor = editor.clone();
            let name = name.clone();
            move |open: &bool, _: &mut Window, cx: &mut App| {
                editor.update(cx, |this, cx| this.set_color_open(&name, *open, cx)).ok();
            }
        };
        let swatch = Button::new(("property-swatch", position))
            .outline()
            .accessibility_label(tr("Property.ColorPicker.Color"))
            .w(px(SWATCH + 2.))
            .h(px(SWATCH + 2.))
            .p_0()
            .child(
                div()
                    .size(px(SWATCH))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(border)
                    .bg(swatch_color(&shown)),
            );
        Popover::new(("property-color-popover", position))
            .open(color.open)
            .on_open_change(toggle)
            .trigger(swatch)
            .content(move |_, _, cx| {
                let theme = cx.theme();
                let muted = theme.muted_foreground;
                let border = theme.border;
                let mut grid = v_flex().gap_1();
                let colors = palette();
                for (row, chunk) in colors.chunks(8).enumerate() {
                    let cells = chunk.iter().enumerate().map(|(column, hex)| {
                        let picked = hex.clone();
                        let editor = editor.clone();
                        let name = name.clone();
                        div()
                            .id(("property-palette", row * 8 + column))
                            .size(px(20.))
                            .rounded(px(3.))
                            .border_1()
                            .border_color(border)
                            .bg(swatch_color(hex))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let picked = picked.clone();
                                editor
                                    .update(cx, |this, cx| this.on_color_draft(&name, picked, cx))
                                    .ok();
                            })
                    });
                    grid = grid.child(crate::theme::row().gap_1().children(cells));
                }
                let apply_editor = editor.clone();
                let apply_name = name.clone();
                let discard_editor = editor.clone();
                let discard_name = name.clone();
                v_flex()
                    .gap_2()
                    .child(grid)
                    .child(div().text_xs().text_color(muted).child(shown.clone()))
                    .child(
                        crate::theme::row()
                            .gap_2()
                            .justify_flex_end()
                            .child(
                                Button::new("property-color-discard")
                                    .label(tr("Property.ColorPicker.Cancel"))
                                    .on_click(move |_, _, cx| {
                                        discard_editor
                                            .update(cx, |this, cx| this.set_color_open(&discard_name, false, cx))
                                            .ok();
                                    }),
                            )
                            .child(
                                Button::new("property-color-apply")
                                    .primary()
                                    .label(tr("Property.ColorPicker.Confirm"))
                                    .on_click(move |_, window, cx| {
                                        apply_editor
                                            .update(cx, |this, cx| this.on_color_apply(&apply_name, window, cx))
                                            .ok();
                                    }),
                            ),
                    )
            })
            .into_any_element()
    }
}

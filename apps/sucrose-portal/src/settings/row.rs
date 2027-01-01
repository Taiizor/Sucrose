//! The expander row of the settings pages (UI-SPEC E7) and the rules for committing, clamping and reverting a value.
//! A control shows only the value the service broadcast: a change is sent, the control keeps what was broadcast, and a
//! rejected change puts the broadcast value back.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Colorize as _, Icon, IndexPath, Sizable as _, StyledExt as _,
    button::Button,
    input::InputState,
    live_region::LiveRegion,
    select::{Select, SelectEvent, SelectItem, SelectState},
    skeleton::Skeleton,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_ipc::portal::PermissionCause;
use sucrose_platform::SettingsPane;

use crate::{
    banner::permission_text,
    i18n::{tr, tr_label},
    theme::{Mirror as _, text_tip, text_tooltip},
};

/// Width of a select (UI-SPEC: settings row controls).
pub const SELECT_WIDTH: f32 = 200.0;
/// Width of a slider.
pub const SLIDER_WIDTH: f32 = 220.0;
/// Width of a numeric field.
pub const NUMBER_WIDTH: f32 = 100.0;
/// Radius of a row (UI-SPEC: 8 px).
const ROW_RADIUS: f32 = 8.0;
/// Opacity of the row's surface over the page (UI-SPEC: alpha 0.55).
const ROW_ALPHA: f32 = 0.55;
/// Opacity of the muted suffix of a choice (the select list has no theme at hand to take a muted color from).
const SUFFIX_OPACITY: f32 = 0.6;

/// The number a numeric field commits: its text clamped to `min..=max`; an empty or non-numeric text keeps `previous`.
pub fn commit_number(text: &str, min: u32, max: u32, previous: u32) -> u32 {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return previous;
    }
    // A text of only digits that is too long for a number is simply too large.
    let value = text.parse::<u64>().unwrap_or(u64::MAX);
    let clamped = value.clamp(u64::from(min), u64::from(max));
    u32::try_from(clamped).unwrap_or(max)
}

/// The most a debugging port can be.
pub const PORT_MAX: u16 = 65535;

/// The port a port field commits: its text clamped to `0..=65535`; an empty or non-numeric text keeps `previous`.
pub fn commit_port(text: &str, previous: u16) -> u16 {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return previous;
    }
    // A text of only digits that is too long for a number is simply too large.
    let value = text.parse::<u64>().unwrap_or(u64::MAX);
    u16::try_from(value.min(u64::from(PORT_MAX))).unwrap_or(PORT_MAX)
}

/// The percentage a slider value stands for.
pub fn slider_percent(value: f32) -> u8 {
    // Clamped to 0..=100 first, so the cast cannot overflow.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let percent = value.round().clamp(0.0, 100.0) as u8;
    percent
}

/// The label of a legacy key without the trailing colon the XAML labels carry, in every language: the colon is taken off
/// before a right-to-left text is isolated (`i18n::tr_label`).
pub fn label_text(key: &str) -> SharedString {
    tr_label(key)
}

/// The sentence a feature this OS lacks carries ("Not available on Windows."): the startup options and the Wallpaper page rows
/// say it the same way when the platform's capability is false (D-002). The backdrop options keep their own Phase 3 key,
/// whose text has no final period.
pub fn not_supported_text() -> SharedString {
    let os = super::general::os_display(std::env::consts::OS);
    crate::i18n::tr_with("Portal.WallpaperSettingPage.NotSupported", &[("os", &os)])
}

/// What a row's controls can do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlState {
    /// The service has reported no settings yet: a skeleton stands where the control will be.
    Loading,
    /// The service is not connected: the control keeps the last broadcast value and cannot be used.
    Disabled,
    /// The control works.
    Enabled,
}

/// The state of the controls for what the Portal knows about the service.
pub fn control_state(has_settings: bool, connected: bool) -> ControlState {
    if !has_settings {
        ControlState::Loading
    } else if !connected {
        ControlState::Disabled
    } else {
        ControlState::Enabled
    }
}

impl ControlState {
    /// Whether the controls refuse input.
    pub fn disabled(self) -> bool {
        self != Self::Enabled
    }
}

/// An expander row: a title over a description, a control at the end and a footer of sub-options.
pub struct SettingRow {
    /// A 16 px icon at the start edge of the row (the Lock Screen dialog's rows); none for the settings pages.
    icon: Option<IconName>,
    title: SharedString,
    description: Option<SharedString>,
    status: Option<AnyElement>,
    control: Option<AnyElement>,
    control_width: f32,
    footer: Vec<AnyElement>,
    state: ControlState,
}

impl SettingRow {
    /// A row with `title` and an optional `description`.
    pub fn new(title: SharedString, description: Option<SharedString>) -> Self {
        Self {
            icon: None,
            title,
            description,
            status: None,
            control: None,
            control_width: SELECT_WIDTH,
            footer: Vec::new(),
            state: ControlState::Enabled,
        }
    }

    /// A 16 px icon at the start edge of the row, in the muted color.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A status line under the title, in place of nothing: an icon and a muted text (the engine rows, UI-SPEC E2).
    pub fn status(mut self, line: impl IntoElement) -> Self {
        self.status = Some(line.into_any_element());
        self
    }

    /// The control at the end of the row, `width` wide while its skeleton stands in.
    pub fn control(mut self, control: impl IntoElement, width: f32) -> Self {
        self.control = Some(control.into_any_element());
        self.control_width = width;
        self
    }

    /// One line of the footer under the row's border.
    pub fn footer(mut self, line: impl IntoElement) -> Self {
        self.footer.push(line.into_any_element());
        self
    }

    /// What the controls can do (a skeleton replaces them while loading).
    pub fn state(mut self, state: ControlState) -> Self {
        self.state = state;
        self
    }

    /// The row as an element.
    pub fn build(self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let loading = self.state == ControlState::Loading;
        let mut texts = v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .text_start()
            .debug_selector(|| "setting-texts".to_owned())
            .child(
                // A title wraps and the row grows; nothing of it is cut (UI-SPEC: text expansion and clipping).
                div()
                    .text_sm()
                    .font_semibold()
                    .debug_selector(|| "setting-title".to_owned())
                    .child(named(&self.title, self.title.clone())),
            );
        if let Some(description) = self.description {
            // A description wraps.
            texts = texts.child(div().text_xs().text_color(theme.muted_foreground).child(description));
        }
        if let Some(status) = self.status {
            texts = texts.child(status);
        }
        let mut top = crate::theme::row().w_full().gap_4().items_center();
        if let Some(icon) = self.icon {
            top = top.child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(Icon::new(icon).small()),
            );
        }
        let mut top = top.child(texts);
        if loading {
            if self.control.is_some() {
                top = top.child(
                    Skeleton::new()
                        .flex_none()
                        .w(px(self.control_width))
                        .h(px(32.))
                        .rounded(px(6.)),
                );
            }
        } else if let Some(control) = self.control {
            top = top.child(
                div()
                    .flex_none()
                    .debug_selector(|| "setting-control".to_owned())
                    .child(control),
            );
        }
        let mut row = v_flex()
            .w_full()
            .gap_3()
            .p_4()
            .debug_selector(|| "setting-row".to_owned())
            .rounded(px(ROW_RADIUS))
            .border_1()
            .border_color(theme.border)
            .bg(theme.secondary.opacity(ROW_ALPHA))
            .child(top);
        if !self.footer.is_empty() && !loading {
            row = row.child(
                v_flex()
                    .w_full()
                    .gap_2()
                    .pt_3()
                    .border_t_1()
                    .border_color(theme.border)
                    .children(self.footer),
            );
        }
        row.into_any_element()
    }
}

/// One line of a footer: `label` at the start, `control` at the end. A label that is too long for the room beside its
/// control wraps there, and the row grows; a label that would need more than two lines there has its control on a line of
/// its own below it (UI-SPEC: text expansion and clipping). Nothing of the label is cut.
pub fn footer_line(label: SharedString, control: impl IntoElement) -> AnyElement {
    FooterLine {
        label,
        control: control.into_any_element(),
    }
    .into_any_element()
}

/// A footer line as a component: it measures its label in the place it is built, which takes the window.
#[derive(IntoElement)]
struct FooterLine {
    label: SharedString,
    control: AnyElement,
}

impl RenderOnce for FooterLine {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        #[cfg(test)]
        crate::i18n::test_log::note(SHOWN_NOTE, &self.label);
        let mut label = div()
            .min_w_0()
            .text_start()
            .text_sm()
            .debug_selector(|| "footer-label".to_owned());
        let mut style = window.text_style();
        style.refine(label.text_style());
        // The line wraps and the label asks for the width it has on two lines. With that much room beside the control
        // the label takes all of it; with less, the control is what moves to the next line, where it stands at the
        // start edge, and the label wraps in the whole line.
        let two_lines = two_line_width(&self.label, &style, window);
        crate::theme::row()
            .w_full()
            .flex_wrap()
            .gap_x_4()
            .gap_y_2()
            .items_center()
            .justify_between()
            .child(
                label
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .flex_basis(two_lines)
                    .child(self.label),
            )
            .child(div().flex_none().child(self.control))
    }
}

/// The room the text of a [`permission_note`] keeps beside its button; with less, the button moves below the text.
const NOTE_TEXT_WIDTH: f32 = 240.0;
/// The size of the note's icon, and the height of one line of its 12 px text, on which the icon is centered.
const NOTE_ICON: f32 = 16.0;
const NOTE_LINE: f32 = 18.0;
/// The room between the note's icon and its text.
const NOTE_ICON_GAP: f32 = 8.0;

/// What a button of a permission note does when it is pressed.
pub type NoteClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// What a button of a permission note leads to: the pane it is about. A page only says which; the Portal decides what a
/// press does (the button about Accessibility asks macOS at its first press, D-13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteButton(pub SettingsPane);

/// The line that stands in place of the offer about Accessibility while macOS has allowed it (UI-SPEC "Accessibility
/// granted"): a check mark and `text` in the muted color, without a box.
pub fn granted_line(text: SharedString, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    crate::theme::row()
        .w_full()
        .items_start()
        .gap(px(NOTE_ICON_GAP))
        .debug_selector(|| "permission-granted".to_owned())
        .child(
            div().flex().flex_none().items_center().h(px(NOTE_LINE)).child(
                Icon::new(IconName::CircleCheck)
                    .with_size(px(NOTE_ICON))
                    .text_color(muted),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_start()
                .text_xs()
                .line_height(px(NOTE_LINE))
                .text_color(muted)
                // The role puts the text into the accessibility tree, as a gpui-component Label does it.
                .child(
                    div()
                        .id("permission-granted-words")
                        .role(Role::Label)
                        .aria_value(text.clone())
                        .child(text),
                ),
        )
        .into_any_element()
}

/// Several notes under one row as one footer line, 8 px apart, each with its own button; `None` for no note, so a row
/// keeps no room for one that is gone.
pub fn note_stack(notes: Vec<AnyElement>) -> Option<AnyElement> {
    (!notes.is_empty()).then(|| {
        v_flex()
            .w_full()
            .gap_2()
            .debug_selector(|| "note-stack".to_owned())
            .children(notes)
            .into_any_element()
    })
}

/// The footer line about Accessibility of a row whose rule asks whether the desktop has the focus (D-13): the offer,
/// an Info note with its own button, while `causes` hold that macOS has not allowed it; the granted line while they hold
/// that it has; never both, and nothing before the service told either.
pub fn accessibility_line(
    id: &'static str,
    causes: &[PermissionCause],
    on_grant: NoteClick,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if causes.contains(&PermissionCause::AccessibilityMissing) {
        Some(permission_note(
            id,
            NoteLook::Info,
            permission_text(PermissionCause::AccessibilityMissing),
            Some((tr("Portal.Permission.Accessibility.Grant"), on_grant)),
            window,
            cx,
        ))
    } else {
        causes
            .contains(&PermissionCause::AccessibilityGranted)
            .then(|| granted_line(permission_text(PermissionCause::AccessibilityGranted), cx))
    }
}

/// The two looks of a [`permission_note`] (UI-SPEC "Permission note").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteLook {
    /// An explanation or an offer.
    Info,
    /// Something the OS refused or blocks.
    Warning,
}

/// The icon and the colors of one look.
pub struct NoteStyle {
    pub icon: IconName,
    pub icon_color: Hsla,
    pub background: Hsla,
    pub border: Hsla,
}

impl NoteLook {
    /// The icon and the colors the look is drawn with: Info as `Alert::info` draws them, Warning as the warning pair of
    /// `theme::warning_colors`.
    pub fn style(self, cx: &App) -> NoteStyle {
        match self {
            Self::Info => {
                let info = cx.theme().info;
                NoteStyle {
                    icon: IconName::Info,
                    icon_color: info,
                    background: info.mix_oklab(transparent_white(), 0.04),
                    border: info.mix_oklab(transparent_white(), 0.3),
                }
            }
            Self::Warning => {
                let colors = crate::theme::warning_colors(cx);
                NoteStyle {
                    icon: IconName::TriangleAlert,
                    icon_color: colors.icon,
                    background: colors.background,
                    border: colors.border,
                }
            }
        }
    }
}

/// The note about something the OS does not allow or has to explain (UI-SPEC "Permission note"): a [`note_box`] with at
/// most one button, an outline button at the end edge. It has no state of its own: the caller draws it only while its
/// cause holds, and its button works without the service.
pub fn permission_note(
    id: &'static str,
    look: NoteLook,
    text: SharedString,
    button: Option<(SharedString, NoteClick)>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    note_with_button(id, look, text, button, true, cx)
}

/// [`permission_note`] for a cause the permission banner names as well: the banner says it when it appears, and a screen
/// reader does not say the same words a second time when the page of the note opens, nor when the banner is dismissed.
pub fn permission_note_below_banner(
    id: &'static str,
    look: NoteLook,
    text: SharedString,
    button: Option<(SharedString, NoteClick)>,
    _: &mut Window,
    cx: &mut App,
) -> AnyElement {
    note_with_button(id, look, text, button, false, cx)
}

/// The [`note_box`] of a permission note.
fn note_with_button(
    id: &'static str,
    look: NoteLook,
    text: SharedString,
    button: Option<(SharedString, NoteClick)>,
    live: bool,
    cx: &App,
) -> AnyElement {
    let button = button.map(|(label, on_click)| {
        div()
            .flex()
            .min_w_0()
            .max_w_full()
            .debug_selector(move || format!("{id}-button"))
            .child(note_button(format!("{id}-button"), label, on_click).outline())
            .into_any_element()
    });
    note_box(id, look, text, button.into_iter().collect(), live, cx)
}

/// A button of a note, in the size of its buttons (32 px high, 96 px minimum width). A label that is longer than the
/// line of the note wraps and the button grows: `Button::label` draws one line and cuts the rest.
pub fn note_button(id: impl Into<SharedString>, label: SharedString, on_click: NoteClick) -> Button {
    let id = id.into();
    let mark = id.clone();
    Button::new(id)
        .accessibility_label(label.clone())
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_center()
                .debug_selector(move || format!("{mark}-label"))
                .child(label),
        )
        .h_auto()
        .min_h(px(32.))
        .py_1()
        .min_w(px(96.))
        .max_w_full()
        .flex_shrink(1.)
        .on_click(on_click)
}

/// The box of a permission note: the icon of the look at the start edge, `text`, and `buttons` at the end edge, which
/// move below the text where the text would get less than [`NOTE_TEXT_WIDTH`]. The text wraps and is never cut. Where it is
/// `live`, a screen reader says it when the note appears; else it reads it like any other text.
pub fn note_box(
    id: &'static str,
    look: NoteLook,
    text: SharedString,
    buttons: Vec<AnyElement>,
    live: bool,
    cx: &App,
) -> AnyElement {
    let style = look.style(cx);
    let words = crate::theme::row()
        .flex_grow(1.)
        .flex_shrink(1.)
        .flex_basis(px(NOTE_ICON + NOTE_ICON_GAP + NOTE_TEXT_WIDTH))
        .min_w_0()
        .items_start()
        .gap(px(NOTE_ICON_GAP))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(NOTE_LINE))
                .debug_selector(move || format!("{id}-icon"))
                .child(
                    Icon::new(style.icon)
                        .with_size(px(NOTE_ICON))
                        .text_color(style.icon_color),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_start()
                .text_xs()
                .line_height(px(NOTE_LINE))
                .text_color(cx.theme().foreground)
                .debug_selector(move || format!("{id}-text"))
                .child(if live {
                    LiveRegion::new(SharedString::from(format!("{id}-live")), text).into_any_element()
                } else {
                    // The role puts the text into the accessibility tree, as a gpui-component Label does it.
                    div()
                        .id(SharedString::from(format!("{id}-words")))
                        .role(Role::Label)
                        .aria_value(text.clone())
                        .child(text)
                        .into_any_element()
                }),
        );
    let note = crate::theme::row()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap_x_4()
        .gap_y_2()
        .px_4()
        .py_2()
        .rounded(px(ROW_RADIUS))
        .border_1()
        .border_color(style.border)
        .bg(style.background)
        .debug_selector(move || id.to_owned());
    let has_buttons = !buttons.is_empty();
    // Alone on their own line the buttons stand at the end edge: the right in LTR, the left in RTL.
    gpui_kit::base::LogicalStyledExt::justify_flex_end(note)
        .child(words)
        .when(has_buttons, |note| {
            note.child(crate::theme::row().min_w_0().max_w_full().gap_2().children(buttons))
        })
        .into_any_element()
}

/// What a test build notes in the localization log (`i18n::test_log`) for each text of a row of the settings completeness
/// table (`rows::SETTING_ROWS`) when the page lays it out: a row's title, a footer line's label and a [`named`] control, so a
/// test reads the rows of a page in the order the page shows them.
#[cfg(test)]
pub const SHOWN_NOTE: &str = "setting-shown";

/// `element`, a control whose own text `text` names a row of the settings completeness table (`rows::SETTING_ROWS`): a
/// footer checkbox, or a switch that stands for a row of the legacy page. A test build notes `text` when the page lays the
/// control out; a row's title and a footer line's label are noted without it. Outside the tests it is the element itself.
#[cfg(not(test))]
pub fn named(_: &SharedString, element: impl IntoElement) -> AnyElement {
    element.into_any_element()
}

/// `element`, a control whose own text `text` names a row of the settings completeness table; noted when it is laid out.
#[cfg(test)]
pub fn named(text: &SharedString, element: impl IntoElement) -> AnyElement {
    Named {
        text: text.clone(),
        element: element.into_any_element(),
    }
    .into_any_element()
}

/// What [`named`] puts around its element in a test build: it notes the text when the page lays it out, in the order of the
/// page, and is laid out as the element it holds.
#[cfg(test)]
#[derive(IntoElement)]
struct Named {
    text: SharedString,
    element: AnyElement,
}

#[cfg(test)]
impl RenderOnce for Named {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        crate::i18n::test_log::note(SHOWN_NOTE, &self.text);
        self.element
    }
}

/// The least width at which `text` takes no more than two lines in `style`: the wider part of its best split at a
/// space, and half of its one-line width when it has no space (such a text breaks anywhere). It is never less than half
/// of the one-line width and never more than all of it, whatever the text system reports.
///
/// Only the widths of lines shaped on their own are read, never the place of a character inside a line
/// (`x_for_index`): a text system may store the glyphs of a right-to-left run from the left of the line, last character
/// first, and the place of a character is then not the width of the text before it.
fn two_line_width(text: &SharedString, style: &TextStyle, window: &Window) -> Pixels {
    // One line is shaped, so a line break in the text counts as a space.
    let text = if text.contains('\n') {
        SharedString::from(text.replace('\n', " "))
    } else {
        text.clone()
    };
    let font_size = style.font_size.to_pixels(window.rem_size());
    let width_of = |part: &str| {
        window
            .text_system()
            .layout_line(part, font_size, &[style.to_run(part.len())], None)
            .width
    };
    let whole = width_of(&text);
    text.match_indices(' ')
        .map(|(at, _)| {
            // The first line keeps the space it ends in: it is what the second line leaves of the whole line.
            let second = width_of(&text[at + 1..]).clamp(px(0.), whole);
            second.max(whole - second)
        })
        .min()
        .unwrap_or(whole / 2.)
        .ceil()
}

/// One option of a select. An option with a `reason` stays visible but cannot be chosen, and the reason is its tooltip.
#[derive(Clone)]
pub struct Choice<T: Clone + PartialEq + 'static> {
    /// The value the option stands for.
    pub value: T,
    /// The text of the option.
    pub title: SharedString,
    /// Why the option cannot be chosen, if it cannot.
    pub reason: Option<SharedString>,
    /// A muted note after the title that does not stop the option from being chosen ("Not installed").
    pub suffix: Option<SharedString>,
}

impl<T: Clone + PartialEq + 'static> Choice<T> {
    /// An option that can be chosen.
    pub fn new(value: T, title: SharedString) -> Self {
        Self {
            value,
            title,
            reason: None,
            suffix: None,
        }
    }

    /// The same option with a muted `suffix` after its title.
    pub fn with_suffix(mut self, suffix: SharedString) -> Self {
        self.suffix = Some(suffix);
        self
    }

    /// The whole text of the option, its suffix included: what a listener hears and the tooltip of the select's box.
    fn full_text(&self) -> SharedString {
        match &self.suffix {
            None => self.title.clone(),
            // The title and the suffix are texts of their own: put together they are one right-to-left run in Arabic
            // and Hebrew, or the suffix would stand at the left of the title it follows.
            Some(suffix) => SharedString::from(crate::i18n::composed_line(&format!("{} ({suffix})", self.title))),
        }
    }

    /// The title and its muted suffix as one element, for the trigger and the list.
    fn titled(&self) -> AnyElement {
        match &self.suffix {
            None => div().child(self.title.clone()).into_any_element(),
            Some(suffix) => crate::theme::row()
                .gap_1()
                .child(self.title.clone())
                .child(div().opacity(SUFFIX_OPACITY).child(suffix.clone()))
                .into_any_element(),
        }
    }
}

impl<T: Clone + PartialEq + 'static> SelectItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        // The text a listener hears: the suffix is part of the meaning.
        let title = self.full_text();
        #[cfg(test)]
        crate::i18n::test_log::note("select-title", &title);
        title
    }

    /// What the box of the select shows for the chosen option. The box cuts a long text with an ellipsis, so the whole
    /// text is its tooltip (UI-SPEC: select value). The select does not hand its options back, so the option builds it.
    fn display_title(&self) -> Option<AnyElement> {
        let full = self.full_text();
        Some(
            div()
                .id("select-value")
                .debug_selector(|| "select-value".to_owned())
                .child(self.titled())
                .tooltip(move |window, cx| {
                    #[cfg(test)]
                    crate::i18n::test_log::note("select-tooltip", &full);
                    text_tip(full.clone()).build(window, cx)
                })
                .into_any_element(),
        )
    }

    fn value(&self) -> &T {
        &self.value
    }

    fn disabled(&self) -> bool {
        self.reason.is_some()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        match &self.reason {
            None => self.titled(),
            Some(reason) => {
                let reason = reason.clone();
                div()
                    .id(self.title.clone())
                    .child(self.titled())
                    .tooltip(text_tooltip(reason.clone()))
                    .into_any_element()
            }
        }
    }
}

/// The state of a select over [`Choice`]s.
pub type ChoiceSelect<T> = Entity<SelectState<Vec<Choice<T>>>>;

/// A select over `items` with `selected` chosen (nothing chosen while the service has reported nothing).
pub fn choice_select<T: Clone + PartialEq + 'static, V: 'static>(
    items: Vec<Choice<T>>,
    selected: Option<&T>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> ChoiceSelect<T> {
    let index = selected
        .and_then(|value| items.iter().position(|choice| &choice.value == value))
        .map(IndexPath::new);
    cx.new(|cx| SelectState::new(items, index, window, cx))
}

/// Replaces the options of `select` and keeps the selected value (the language changed, the texts of the options with it).
pub fn set_choices<T: Clone + PartialEq + 'static>(
    select: &ChoiceSelect<T>,
    items: Vec<Choice<T>>,
    window: &mut Window,
    cx: &mut App,
) {
    #[cfg(test)]
    crate::i18n::test_log::note(
        "select-items",
        &items
            .iter()
            .map(|choice| choice.title.to_string())
            .collect::<Vec<_>>()
            .join("|"),
    );
    select.update(cx, |state, cx| state.set_items(items, window, cx));
}

/// Shows `value` in the select without telling anyone (a broadcast value, or the revert of a rejected change).
pub fn show_choice<T: Clone + PartialEq + 'static>(
    select: &ChoiceSelect<T>,
    value: &T,
    window: &mut Window,
    cx: &mut App,
) {
    select.update(cx, |state, cx| state.set_selected_value(value, window, cx));
}

/// Calls `handler` with the value the user chose.
pub fn on_choice<T: Clone + PartialEq + 'static, V: 'static>(
    select: &ChoiceSelect<T>,
    window: &mut Window,
    cx: &mut Context<V>,
    handler: impl Fn(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(
        select,
        window,
        move |this, _, event: &SelectEvent<Vec<Choice<T>>>, window, cx| {
            if let SelectEvent::Confirm(Some(value)) = event {
                handler(this, value.clone(), window, cx);
            }
        },
    )
}

/// The height of one option of a select list, and the padding around the list, in pixels.
const OPTION_HEIGHT: f32 = 32.0;
const LIST_PADDING: f32 = 8.0;

/// [`select_box`] whose popup shows `visible` options and scrolls beyond them. The list opens with the selected option in
/// view.
pub fn select_box_visible<T: Clone + PartialEq + 'static>(
    select: &ChoiceSelect<T>,
    disabled: bool,
    visible: usize,
) -> AnyElement {
    div()
        .w(px(SELECT_WIDTH))
        .flex_shrink_0()
        .child(
            Select::new(select)
                .disabled(disabled)
                .menu_max_h(px(visible as f32 * OPTION_HEIGHT + LIST_PADDING)),
        )
        .into_any_element()
}

/// A select in a box of its own width: the select takes the full row width otherwise (docs/GPUI.md).
pub fn select_box<T: Clone + PartialEq + 'static>(select: &ChoiceSelect<T>, disabled: bool) -> AnyElement {
    div()
        .w(px(SELECT_WIDTH))
        .flex_shrink_0()
        .child(Select::new(select).disabled(disabled))
        .into_any_element()
}

/// A numeric field: digits only, no more than the digits of its largest value, committed with [`commit_number`].
pub struct NumberField {
    /// The text box.
    pub state: Entity<InputState>,
    /// The least value.
    pub min: u32,
    /// The most value.
    pub max: u32,
}

impl NumberField {
    /// A field for `min..=max`.
    pub fn new<V: 'static>(min: u32, max: u32, window: &mut Window, cx: &mut Context<V>) -> Self {
        let digits = max.to_string().len();
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(move |text, _| text.len() <= digits && text.bytes().all(|byte| byte.is_ascii_digit()))
        });
        Self { state, min, max }
    }

    /// Shows `value` without raising a change.
    pub fn show(&self, value: u32, window: &mut Window, cx: &mut App) {
        let text = SharedString::from(value.to_string());
        self.state.update(cx, |state, cx| state.set_value(text, window, cx));
    }

    /// Commits the text: the field shows the clamped value and the value is returned when it differs from `previous`.
    pub fn commit(&self, previous: u32, window: &mut Window, cx: &mut App) -> Option<u32> {
        let text = self.state.read(cx).value();
        let value = commit_number(&text, self.min, self.max, previous);
        if text.as_ref() != value.to_string() {
            self.show(value, window, cx);
        }
        (value != previous).then_some(value)
    }

    /// Whether the cursor is in the field.
    pub fn focused(&self, window: &Window, cx: &App) -> bool {
        self.state.read(cx).focus_handle(cx).contains_focused(window, cx)
    }
}

/// A numeric field for a port: digits only, at most five, committed with [`commit_port`].
pub struct PortField {
    /// The text box.
    pub state: Entity<InputState>,
}

impl PortField {
    /// An empty port field.
    pub fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| text.len() <= 5 && text.bytes().all(|byte| byte.is_ascii_digit()))
        });
        Self { state }
    }

    /// Shows `value` without raising a change.
    pub fn show(&self, value: u16, window: &mut Window, cx: &mut App) {
        let text = SharedString::from(value.to_string());
        self.state.update(cx, |state, cx| state.set_value(text, window, cx));
    }

    /// Commits the text: the field shows the clamped value (an empty one reverts) and the value is returned when it
    /// differs from `previous`.
    pub fn commit(&self, previous: u16, window: &mut Window, cx: &mut App) -> Option<u16> {
        let text = self.state.read(cx).value();
        let value = commit_port(&text, previous);
        if text.as_ref() != value.to_string() {
            self.show(value, window, cx);
        }
        (value != previous).then_some(value)
    }

    /// Whether the cursor is in the field.
    pub fn focused(&self, window: &Window, cx: &App) -> bool {
        self.state.read(cx).focus_handle(cx).contains_focused(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::assets::IconName;
    use gpui_kit::component::{ActiveTheme as _, Colorize as _};
    // Not `use gpui_kit::*`: its `test` macro would shadow the built-in attribute.
    use gpui_kit::{
        Bounds, Context, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, InteractiveElement as _,
        IntoElement, LineLayout, Modifiers, NoopTextSystem, ParentElement as _, Pixels, PlatformTextSystem, Point,
        Render, RenderGlyphParams, ShapedGlyphs, SharedString, Size, Styled as _, TestAppContext, TextRenderingMode,
        VisualTestContext, Window, div, point, px, transparent_white,
    };

    use sucrose_core::language::{Language, Source};

    use super::{
        Choice, ChoiceSelect, ControlState, NoteClick, NoteLook, SELECT_WIDTH, SettingRow, choice_select,
        commit_number, commit_port, control_state, footer_line, label_text, note_stack, permission_note, select_box,
        slider_percent,
    };
    use crate::i18n::{self, test_log};

    /// One select in its box, as a settings row holds it.
    struct Boxed {
        select: ChoiceSelect<u8>,
    }

    impl Render for Boxed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().p_4().child(select_box(&self.select, false))
        }
    }

    /// A row with a title, a description, a fixed-size control and one footer line, as a settings page builds one.
    struct Sample;

    impl Render for Sample {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(900.)).p_4().child(
                SettingRow::new(
                    SharedString::from("Title"),
                    Some(SharedString::from(
                        "A description that is long enough to be a line of its own",
                    )),
                )
                .control(div().w(px(120.)).h(px(32.)), 120.0)
                .footer(footer_line(
                    SharedString::from("Footer label"),
                    div()
                        .w(px(80.))
                        .h(px(24.))
                        .debug_selector(|| "footer-control".to_owned()),
                ))
                .build(cx),
            )
        }
    }

    /// The bounds of the texts, the control and the footer control of a row drawn in the language of `code`.
    fn row_parts(code: &str, cx: &mut TestAppContext) -> [gpui_kit::Bounds<Pixels>; 3] {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (_, window) = cx.add_window_view(|_, _| Sample);
        draw(window);
        ["setting-texts", "setting-control", "footer-control"].map(|selector| {
            window
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{code}: the row has {selector}"))
        })
    }

    #[gpui_kit::test]
    fn rtl_setting_row_puts_control_at_end(cx: &mut TestAppContext) {
        let [texts, control, footer] = row_parts("EN", cx);
        assert!(
            texts.right() <= control.left(),
            "English: the texts {texts:?} are left of the control {control:?}"
        );
        assert!(
            footer.left() > texts.center().x,
            "English: the footer control {footer:?} is at the right end"
        );
        for code in ["AR", "HE"] {
            let [texts, control, footer] = row_parts(code, cx);
            assert!(
                control.right() <= texts.left(),
                "{code}: the control {control:?} is left of the texts {texts:?}"
            );
            assert!(
                footer.right() < texts.center().x,
                "{code}: the footer control {footer:?} is at the left end"
            );
        }
    }

    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    /// A row in a box of 320 px: a title beside a control of 120 px, and one footer line whose control is 80 px wide.
    /// The footer line is 254 px wide, so its label has 158 px beside the control; the test text system draws every
    /// character of a 14 px text 8.4 px wide.
    struct Narrow {
        title: &'static str,
        label: &'static str,
    }

    impl Render for Narrow {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(320.)).p_4().child(
                SettingRow::new(SharedString::from(self.title), None)
                    .control(div().w(px(120.)).h(px(32.)), 120.0)
                    .footer(footer_line(
                        SharedString::from(self.label),
                        div()
                            .w(px(80.))
                            .h(px(24.))
                            .debug_selector(|| "footer-control".to_owned()),
                    ))
                    .build(cx),
            )
        }
    }

    /// The bounds of the row, its title, the label of its footer line and the control of that line, for a [`Narrow`] row
    /// with these texts drawn in the language of `code`.
    fn narrow_parts(
        title: &'static str,
        label: &'static str,
        code: &str,
        cx: &mut TestAppContext,
    ) -> [gpui_kit::Bounds<Pixels>; 4] {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (_, window) = cx.add_window_view(|_, _| Narrow { title, label });
        draw(window);
        ["setting-row", "setting-title", "footer-label", "footer-control"].map(|selector| {
            window
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{code}: the row has {selector}"))
        })
    }

    /// Whether `one` and `other` are the same length, to the pixel.
    fn same(one: Pixels, other: Pixels) -> bool {
        (one - other).abs() < px(1.)
    }

    #[gpui_kit::test]
    fn settings_row_title_and_footer_label_wrap_and_the_row_grows(cx: &mut TestAppContext) {
        let [short_row, short_title, short_label, short_control] = narrow_parts("Title", "Label", "EN", cx);
        assert!(
            short_control.left() >= short_label.right() && same(short_control.center().y, short_label.center().y),
            "a short label {short_label:?} has its control {short_control:?} beside it"
        );

        // 37 characters where 14 fit beside the control, and a label of 27 where 18 fit: its better half is 15.
        let [row, title, label, control] = narrow_parts(
            "A title that takes more than one line",
            "A footer label of two lines",
            "EN",
            cx,
        );
        assert!(
            title.size.height >= short_title.size.height * 2.,
            "the title wraps: {title:?} against the one line of {short_title:?}"
        );
        assert!(
            same(label.size.height, short_label.size.height * 2.),
            "the footer label takes two lines: {label:?} against the one line of {short_label:?}"
        );
        assert!(
            control.left() >= label.right() && same(control.center().y, label.center().y),
            "a label of two lines keeps its control {control:?} beside it: {label:?}"
        );
        assert!(
            row.size.height > short_row.size.height,
            "the row grows with its texts: {row:?} against {short_row:?}"
        );
    }

    /// A permission note in a box of `width` px, with or without its button.
    struct Noted {
        width: f32,
        look: NoteLook,
        button: bool,
    }

    impl Render for Noted {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(self.width)).child(permission_note(
                "sample-note",
                self.look,
                SharedString::from("The system turned Sucrose off, so it won't start at login. Turn it on again."),
                self.button.then(|| {
                    let nothing: NoteClick = Box::new(|_, _, _| {});
                    (SharedString::from("Open Settings"), nothing)
                }),
                window,
                cx,
            ))
        }
    }

    /// A window with a [`Noted`] note, drawn in the language of `code`.
    fn noted<'a>(
        look: NoteLook,
        button: bool,
        width: f32,
        code: &str,
        cx: &'a mut TestAppContext,
    ) -> &'a mut VisualTestContext {
        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (_, window) = cx.add_window_view(move |_, _| Noted { width, look, button });
        draw(window);
        window
    }

    /// The bounds of one part of the note.
    fn part(window: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
        window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("the note has {selector}"))
    }

    /// The bounds of the note, its icon, its text and its button, drawn `width` px wide in the language of `code`.
    fn note_parts(width: f32, code: &str, cx: &mut TestAppContext) -> [Bounds<Pixels>; 4] {
        let window = noted(NoteLook::Warning, true, width, code, cx);
        [
            "sample-note",
            "sample-note-icon",
            "sample-note-text",
            "sample-note-button",
        ]
        .map(|selector| part(window, selector))
    }

    /// A row whose footer holds a line of its own and then `notes` permission notes in one stack.
    struct Stacked {
        notes: usize,
    }

    impl Render for Stacked {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut row = SettingRow::new(SharedString::from("Title"), None).footer(div().h(px(20.)));
            let notes = ["first-note", "second-note"]
                .into_iter()
                .take(self.notes)
                .map(|id| {
                    let text = SharedString::from("Something the system does not allow yet.");
                    permission_note(id, NoteLook::Info, text, None, window, cx)
                })
                .collect();
            if let Some(stack) = note_stack(notes) {
                row = row.footer(stack);
            }
            div().w(px(480.)).child(row.build(cx))
        }
    }

    /// Notes under one row stand 8 px apart, and one that goes takes its room with it; a row without a note has no room
    /// for one.
    #[gpui_kit::test]
    fn a_note_that_goes_leaves_no_space(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (view, window) = cx.add_window_view(|_, _| Stacked { notes: 0 });
        let height = |notes: usize, window: &mut VisualTestContext| {
            view.update(window, |view, cx| {
                view.notes = notes;
                cx.notify();
            });
            draw(window);
            part(window, "setting-row").size.height
        };
        let none = height(0, window);
        assert!(window.debug_bounds("note-stack").is_none(), "no note, no stack");
        let two = height(2, window);
        let (first, second) = (part(window, "first-note"), part(window, "second-note"));
        assert!(same(second.top() - first.bottom(), px(8.)), "{first:?} and {second:?}");
        let one = height(1, window);
        assert!(window.debug_bounds("second-note").is_none());
        assert!(
            same(two - one, second.size.height + px(8.)),
            "{two:?} and {one:?}: the room of the second note is gone with it"
        );
        // The last note takes the room between it and the line above it too.
        assert!(same(one - none, first.size.height + px(8.)), "{one:?} and {none:?}");
        assert!(same(height(0, window), none));
        assert!(window.debug_bounds("first-note").is_none());
    }

    #[gpui_kit::test]
    fn the_note_has_an_info_and_a_warning_look(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        cx.update(|cx| {
            let (info, warning) = (NoteLook::Info.style(cx), NoteLook::Warning.style(cx));
            let theme = cx.theme();
            assert_eq!(info.icon, IconName::Info);
            assert_eq!(info.icon_color, theme.info);
            assert_eq!(info.background, theme.info.mix_oklab(transparent_white(), 0.04));
            assert_eq!(info.border, theme.info.mix_oklab(transparent_white(), 0.3));
            let colors = crate::theme::warning_colors(cx);
            assert_eq!(warning.icon, IconName::TriangleAlert);
            assert_eq!(warning.icon_color, colors.icon);
            assert_eq!(warning.background, colors.background);
            assert_eq!(warning.border, colors.border);
        });
        for (look, code, width) in every_note() {
            let [note, icon, text, button] = {
                let window = noted(look, true, width, code, cx);
                [
                    "sample-note",
                    "sample-note-icon",
                    "sample-note-text",
                    "sample-note-button",
                ]
                .map(|selector| part(window, selector))
            };
            let which = format!("{look:?} {code} {width}");
            let (start_of_icon, start_of_text) = if code == "AR" {
                (note.right() - icon.right(), icon.left() - text.right())
            } else {
                (icon.left() - note.left(), text.left() - icon.right())
            };
            assert!(
                same(start_of_icon, px(17.)),
                "{which}: the icon {icon:?} is at the start of {note:?}"
            );
            assert!(
                same(start_of_text, px(8.)),
                "{which}: the text {text:?} follows the icon {icon:?}"
            );
            assert!(same(icon.top(), text.top()), "{which}: the icon is on the first line");
            assert!(text.size.width >= px(240.), "{which}: the text has its room: {text:?}");
            // At 480 px the button stands beside the text, at 300 px below it; at the end edge both times.
            assert_eq!(
                button.top() >= text.bottom(),
                width < 400.0,
                "{which}: {button:?} and {text:?}"
            );
            let from_end = if code == "AR" {
                button.left() - note.left()
            } else {
                note.right() - button.right()
            };
            assert!(same(from_end, px(17.)), "{which}: the button {button:?} ends {note:?}");
        }
    }

    #[gpui_kit::test]
    fn a_note_without_a_button_ends_with_its_text(cx: &mut TestAppContext) {
        for (look, code, width) in every_note() {
            let window = noted(look, false, width, code, cx);
            let which = format!("{look:?} {code} {width}");
            assert!(
                window.debug_bounds("sample-note-button").is_none(),
                "{which}: no button"
            );
            let (note, text) = (part(window, "sample-note"), part(window, "sample-note-text"));
            assert!(
                same(note.bottom() - text.bottom(), px(9.)),
                "{which}: {note:?} ends with {text:?}"
            );
            let to_end = if code == "AR" {
                text.left() - note.left()
            } else {
                note.right() - text.right()
            };
            assert!(
                same(to_end, px(17.)),
                "{which}: the text {text:?} has the whole line of {note:?}"
            );
        }
    }

    /// Each look, left to right and in Arabic, wide and narrow.
    fn every_note() -> impl Iterator<Item = (NoteLook, &'static str, f32)> {
        [NoteLook::Info, NoteLook::Warning].into_iter().flat_map(|look| {
            ["EN", "AR"]
                .into_iter()
                .flat_map(move |code| [480.0, 300.0].into_iter().map(move |width| (look, code, width)))
        })
    }

    #[gpui_kit::test]
    fn the_note_puts_its_button_below_a_narrow_text(cx: &mut TestAppContext) {
        for code in ["EN", "AR"] {
            let rtl = code == "AR";
            // Wide: the button is beside the text, at the end edge, and the icon at the start edge.
            let [note, icon, text, button] = note_parts(800.0, code, cx);
            assert!(
                button.top() < text.bottom() && text.top() < button.bottom(),
                "{code}: the button {button:?} is beside the text {text:?}"
            );
            let (first, second, last) = if rtl {
                (button, text, icon)
            } else {
                (icon, text, button)
            };
            assert!(
                first.right() <= second.left() && second.right() <= last.left(),
                "{code}: the icon at the start and the button at the end of {note:?}: {icon:?} {text:?} {button:?}"
            );
            assert!(text.size.width >= px(240.), "{code}: the text has its room: {text:?}");

            // Narrow: the text would get less than 240 px beside the button, so the button stands below it, still at
            // the end edge, and the text has the line to itself.
            let [note, _, text, button] = note_parts(360.0, code, cx);
            assert!(
                button.top() >= text.bottom(),
                "{code}: the button {button:?} is below the text {text:?}"
            );
            assert!(text.size.width >= px(240.), "{code}: the text keeps its room: {text:?}");
            let padding = px(17.);
            let from_end = if rtl {
                button.left() - note.left()
            } else {
                note.right() - button.right()
            };
            assert!(
                same(from_end, padding),
                "{code}: the button {button:?} is at the end edge of {note:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn settings_footer_control_moves_below_a_label_that_needs_more_than_two_lines(cx: &mut TestAppContext) {
        // 64 characters where 18 fit beside the control: no split at a space leaves both halves that short.
        const LONG: &str = "A footer label that is too long for two lines beside its control";
        let [_, _, one_line, _] = narrow_parts("Title", "Label", "EN", cx);
        for code in ["EN", "AR", "HE"] {
            let [row, _, label, control] = narrow_parts("Title", LONG, code, cx);
            assert!(
                control.top() >= label.bottom(),
                "{code}: the control {control:?} is below the label {label:?}"
            );
            assert!(
                label.size.width > row.size.width - px(80.),
                "{code}: the label {label:?} has the whole line of the row {row:?}"
            );
            assert!(
                label.size.height > one_line.size.height * 2.,
                "{code}: the label wraps in that line and nothing of it is cut: {label:?}"
            );
            // The control stands at the start edge of its own line: the left in English, the right in Arabic and Hebrew.
            if code == "EN" {
                assert!(same(control.left(), label.left()), "{code}: {control:?} {label:?}");
            } else {
                assert!(same(control.right(), label.right()), "{code}: {control:?} {label:?}");
            }
        }
    }

    /// The text system of the test platform, except that a line with Hebrew or Arabic letters keeps its glyphs the way
    /// the pinned macOS text system is read to keep a right-to-left run: at the same places from the left of the line,
    /// last character first. The test platform's own keeps every line first character first.
    struct StoredFromTheLeft(NoopTextSystem);

    impl PlatformTextSystem for StoredFromTheLeft {
        fn add_fonts(&self, fonts: Vec<std::borrow::Cow<'static, [u8]>>) -> gpui_kit::Result<()> {
            self.0.add_fonts(fonts)
        }

        fn all_font_names(&self) -> Vec<String> {
            self.0.all_font_names()
        }

        fn font_id(&self, descriptor: &Font) -> gpui_kit::Result<FontId> {
            self.0.font_id(descriptor)
        }

        fn font_metrics(&self, font_id: FontId) -> FontMetrics {
            self.0.font_metrics(font_id)
        }

        fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> gpui_kit::Result<Bounds<f32>> {
            self.0.typographic_bounds(font_id, glyph_id)
        }

        fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> gpui_kit::Result<Size<f32>> {
            self.0.advance(font_id, glyph_id)
        }

        fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
            self.0.glyph_for_char(font_id, ch)
        }

        fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> gpui_kit::Result<Bounds<DevicePixels>> {
            self.0.glyph_raster_bounds(params)
        }

        fn rasterize_glyph(
            &self,
            params: &RenderGlyphParams,
            raster_bounds: Bounds<DevicePixels>,
        ) -> gpui_kit::Result<(Size<DevicePixels>, Vec<u8>)> {
            self.0.rasterize_glyph(params, raster_bounds)
        }

        fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
            let mut layout = self.0.layout_line(text, font_size, runs);
            if text.chars().any(|letter| ('\u{0590}'..='\u{06FF}').contains(&letter)) {
                for run in &mut layout.runs {
                    // Every letter of these texts is as wide as the next, so the places stay and the glyphs turn round.
                    let places: Vec<_> = run.glyphs.iter().map(|glyph| glyph.position).collect();
                    let mut glyphs = run.glyphs.to_vec();
                    glyphs.reverse();
                    for (glyph, place) in glyphs.iter_mut().zip(places) {
                        glyph.position = place;
                    }
                    run.glyphs = ShapedGlyphs::from_vec(glyphs);
                }
            }
            layout
        }

        fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
            self.0.recommended_rendering_mode(font_id, font_size)
        }
    }

    #[gpui_kit::test]
    fn settings_footer_label_of_two_lines_keeps_its_control_when_right_to_left_glyphs_are_stored_from_the_left(
        cx: &mut TestAppContext,
    ) {
        // The words of "A footer label of two lines" in Hebrew letters, wrapped as `tr_label` wraps a Hebrew label:
        // 29 characters where 18 fit beside the control, and its better half is 16. In this text system the first
        // stored glyph of the line is its last character, at the left edge.
        const LABEL: &str = "\u{202B}א בגדהוז חטיכל מנ סעפ צקרשת\u{202C}";
        let mut cx = TestAppContext::build_with_text_system(
            cx.dispatcher.clone(),
            None,
            std::sync::Arc::new(StoredFromTheLeft(NoopTextSystem)),
        );
        let [_, _, one_line, _] = narrow_parts("Title", "Label", "HE", &mut cx);
        let [_, _, label, control] = narrow_parts("Title", LABEL, "HE", &mut cx);
        assert!(
            same(label.size.height, one_line.size.height * 2.),
            "the footer label takes two lines: {label:?} against the one line of {one_line:?}"
        );
        // Hebrew: the control is at the left of its label.
        assert!(
            control.right() <= label.left() && same(control.center().y, label.center().y),
            "a label of two lines keeps its control {control:?} beside it: {label:?}"
        );
        cx.update(|cx| cx.quit());
    }

    /// Rests the pointer on `at` for longer than a tooltip waits; returns the texts of the select tooltips that came up.
    fn rest_pointer(at: Point<Pixels>, window: &mut VisualTestContext) -> Vec<String> {
        test_log::start();
        window.simulate_mouse_move(at, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        test_log::take()
            .into_iter()
            .filter(|(key, _)| key == "select-tooltip")
            .map(|(_, text)| text)
            .collect()
    }

    #[gpui_kit::test]
    fn settings_select_value_has_its_whole_text_as_the_tooltip(cx: &mut TestAppContext) {
        const LONG: &str = "An adapter whose name is far longer than a box of two hundred pixels can show";
        cx.update(gpui_kit::init);
        let (host, window) = cx.add_window_view(|window, cx| {
            let options = vec![
                Choice::new(1_u8, SharedString::from(LONG)),
                Choice::new(2, SharedString::from("Built-in")).with_suffix(SharedString::from("Not installed")),
            ];
            Boxed {
                select: choice_select(options, None, window, cx),
            }
        });
        let select = host.read_with(window, |host, _| host.select.clone());

        // Nothing is chosen: the box shows its placeholder, which has no longer text behind it.
        draw(window);
        assert!(window.debug_bounds("select-value").is_none());

        select.update_in(window, |state, window, cx| state.set_selected_value(&1, window, cx));
        draw(window);
        let value = window
            .debug_bounds("select-value")
            .expect("the box shows the chosen option");
        assert!(
            value.size.width < px(SELECT_WIDTH),
            "the long text is cut inside the box: {value:?}"
        );
        assert_eq!(rest_pointer(value.center(), window), [LONG]);

        // The suffix is part of the text.
        window.simulate_mouse_move(point(px(900.), px(700.)), None, Modifiers::none());
        select.update_in(window, |state, window, cx| state.set_selected_value(&2, window, cx));
        draw(window);
        let value = window
            .debug_bounds("select-value")
            .expect("the box shows the chosen option");
        assert_eq!(rest_pointer(value.center(), window), ["Built-in (Not installed)"]);
    }

    #[test]
    fn rtl_a_choice_with_a_suffix_reads_as_one_right_to_left_line() {
        let texts = || {
            (
                i18n::tr("Portal.MainWindow.MenuLibrary"),
                i18n::tr("Portal.WallpaperSettingPage.Engine.NotInstalled"),
            )
        };
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            let (title, suffix) = texts();
            // The title and the suffix are each a run of their own; the line around them is one right-to-left run, so
            // the suffix in its parentheses follows the title from the right.
            assert_eq!(
                Choice::new(1_u8, title.clone())
                    .with_suffix(suffix.clone())
                    .full_text()
                    .as_ref(),
                format!("\u{202B}{title} ({suffix})\u{202C}"),
                "{locale}"
            );
            // Without a suffix the option is its title, which is a run already.
            assert_eq!(Choice::new(1_u8, title.clone()).full_text(), title, "{locale}");
        }
        test_log::set_locale("en");
        let (title, suffix) = texts();
        assert_eq!(
            Choice::new(1_u8, title.clone())
                .with_suffix(suffix.clone())
                .full_text()
                .as_ref(),
            format!("{title} ({suffix})")
        );
    }

    #[test]
    fn settings_port_inside_the_range_is_kept() {
        assert_eq!(commit_port("0", 9222), 0);
        assert_eq!(commit_port("9222", 0), 9222);
        assert_eq!(commit_port(" 65535 ", 0), 65535);
    }

    #[test]
    fn settings_port_above_the_range_is_cut_to_65535() {
        assert_eq!(commit_port("65536", 9222), 65535);
        assert_eq!(commit_port("99999", 9222), 65535);
        assert_eq!(commit_port("99999999999999999999", 9222), 65535);
    }

    #[test]
    fn settings_port_empty_or_not_a_number_reverts_to_the_previous_value() {
        assert_eq!(commit_port("", 9222), 9222);
        assert_eq!(commit_port("   ", 9222), 9222);
        assert_eq!(commit_port("92a2", 9222), 9222);
        assert_eq!(commit_port("-1", 9222), 9222);
    }

    #[test]
    fn settings_number_empty_text_keeps_the_previous_value() {
        assert_eq!(commit_number("", 1, 100, 30), 30);
        assert_eq!(commit_number("   ", 1, 100, 30), 30);
    }

    #[test]
    fn settings_number_below_the_range_is_raised_to_the_minimum() {
        assert_eq!(commit_number("0", 1, 100, 30), 1);
        assert_eq!(commit_number("3", 5, 25, 10), 5);
    }

    #[test]
    fn settings_number_above_the_range_is_cut_to_the_maximum() {
        assert_eq!(commit_number("250", 1, 100, 30), 100);
        assert_eq!(commit_number("99999999999999999999", 1, 100, 30), 100);
    }

    #[test]
    fn settings_number_inside_the_range_is_kept() {
        assert_eq!(commit_number("42", 1, 100, 30), 42);
        assert_eq!(commit_number(" 7 ", 0, 100, 30), 7);
        assert_eq!(commit_number("0", 0, 100, 30), 0);
    }

    #[test]
    fn settings_number_wide_ranges_keep_their_last_digit_and_cut_the_rest() {
        assert_eq!(commit_number("99999999", 0, 99_999_999, 800), 99_999_999);
        assert_eq!(commit_number("100000000", 0, 99_999_999, 800), 99_999_999);
        assert_eq!(commit_number("4294967296", 0, 99_999_999, 800), 99_999_999);
        assert_eq!(commit_number("1001", 0, 1000, 100), 1000);
    }

    #[test]
    fn settings_number_that_is_not_a_number_keeps_the_previous_value() {
        assert_eq!(commit_number("4a", 1, 100, 30), 30);
        assert_eq!(commit_number("-5", 1, 100, 30), 30);
        assert_eq!(commit_number("1.5", 1, 100, 30), 30);
    }

    #[test]
    fn settings_controls_wait_for_the_first_settings_then_follow_the_connection() {
        assert_eq!(control_state(false, false), ControlState::Loading);
        assert_eq!(control_state(false, true), ControlState::Loading);
        assert_eq!(control_state(true, false), ControlState::Disabled);
        assert_eq!(control_state(true, true), ControlState::Enabled);
        assert!(ControlState::Loading.disabled());
        assert!(ControlState::Disabled.disabled());
        assert!(!ControlState::Enabled.disabled());
    }

    #[test]
    fn settings_slider_value_rounds_and_stays_within_zero_to_a_hundred() {
        assert_eq!(slider_percent(49.6), 50);
        assert_eq!(slider_percent(-3.0), 0);
        assert_eq!(slider_percent(140.0), 100);
    }

    #[test]
    fn settings_label_loses_the_trailing_colon_of_the_legacy_text() {
        let key = "Portal.PersonalSettingPage.Preview.LibraryPreviewHide";
        test_log::set_locale("en");
        assert_eq!(&*label_text(key), "Hide Details");
        // Arabic and Hebrew: the label is one right-to-left run, and the colon of the legacy text is not inside it.
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            let legacy = rust_i18n::t!(key, locale = locale).into_owned();
            assert!(
                legacy.ends_with(':'),
                "{locale}: the legacy text {legacy:?} ends in a colon"
            );
            assert_eq!(
                &*label_text(key),
                format!("\u{202B}{}\u{202C}", legacy.trim_end_matches(':')),
                "{locale}"
            );
        }
        test_log::set_locale("en");
    }
}

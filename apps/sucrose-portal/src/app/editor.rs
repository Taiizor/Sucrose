//! The properties editor window (PROP-01, PROP-02, D-18, D-19): a second window of the Portal process that edits the
//! properties of one wallpaper while it plays.
//!
//! At most one editor window exists. The card's Customize icon (or the measurement-only switch) opens it, or, when it is
//! open, replaces its content and brings it to the front; closing it drops the document and the controls and tells the
//! service, which writes the working copy once more. The editor never reads or writes a property file: the service sends
//! the document as blob chunks, and every change goes back as one ChangeProperty request (Pattern 6).
//!
//! The window is placed once, when it opens, and never moves again. It goes to the corner of the work area that is next to
//! the taskbar of the monitor that holds the Portal window, inset 16 px, at that monitor's DPI. No taskbar API is asked:
//! the taskbar edge is the side where the work area is smaller than the monitor, and a taskbar that hides itself leaves no
//! such side, which gives the bottom corner. [`editor_origin`] and [`taskbar_edge`] are pure functions of physical pixels, so every edge and the
//! mirrored right-to-left corners are unit tests; the window itself is given the origin divided by the monitor's scale,
//! because GPUI places a window in logical pixels of the display it is opened on.
//!
//! A window is placed in logical pixels of the display named in its options: without `display_id` GPUI converts with the
//! primary display's scale. GPUI on Windows lands the client area half of the invisible resize frame (4 px at 100 %)
//! above the requested top: it asks for a window rectangle with half of the frame above the client, but a window whose
//! title bar the app draws has the whole frame at the bottom (plan 48's spike; debug session
//! first-editor-window-4px-off). So once the window exists, before its first frame is drawn, the platform layer moves it
//! until its client area starts at the computed origin (`Platform::place_client`), and a moment later the bounds GPUI
//! reports are compared with that origin and logged as `editor placed ... agree=`.

use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Disableable as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    skeleton::Skeleton,
    slider::{Slider, SliderEvent, SliderState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme::Mirror as _;
use raw_window_handle::HasWindowHandle;
use sucrose_core::properties::{Control, ControlKind, SucroseProperties, localized_text, parse_properties};
use sucrose_ipc::{
    blob::{Outcome, Reassembler},
    portal::{PortalEvent, PortalRequest, PropertiesFailure, PropertiesView, PropertyFileOutcome},
};
use sucrose_platform::{MonitorInfo, PlatformError, RectPx};

use crate::{
    close::close_window,
    dialogs::{DIALOG_WIDTH, body, close_footer, footer},
    i18n::{tr, tr_with},
    ipc::ServiceLink,
};

mod controls;

/// The window's width, in logical pixels.
pub const EDITOR_WIDTH: f32 = 400.0;
/// The smallest height, in logical pixels.
pub const EDITOR_MIN_HEIGHT: f32 = 320.0;
/// The height the window opens with before the document is known, in logical pixels.
const EDITOR_START_HEIGHT: f32 = 480.0;
/// The distance to the work area's edges, in physical pixels of a 100 % screen and scaled with the monitor.
const EDITOR_INSET: f32 = 16.0;
/// A slider drag sends at most one change per this long.
pub const SEND_INTERVAL: Duration = Duration::from_millis(50);

/// The side of a monitor the taskbar is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarEdge {
    /// The work area is shorter at the bottom.
    Bottom,
    /// The work area starts right of the monitor's left edge.
    Left,
    /// The work area ends left of the monitor's right edge.
    Right,
    /// The work area starts below the monitor's top edge.
    Top,
    /// The work area is the whole monitor: no taskbar, or one that hides itself.
    None,
}

/// The taskbar edge of a monitor: the side on which its work area is smaller than the monitor rectangle.
#[must_use]
pub fn taskbar_edge(rect: RectPx, work: RectPx) -> TaskbarEdge {
    if work.bottom < rect.bottom {
        TaskbarEdge::Bottom
    } else if work.left > rect.left {
        TaskbarEdge::Left
    } else if work.right < rect.right {
        TaskbarEdge::Right
    } else if work.top > rect.top {
        TaskbarEdge::Top
    } else {
        TaskbarEdge::None
    }
}

/// The top-left corner, in physical pixels, of a window of \`size\` (width, height) next to the taskbar: the corner of
/// \`work\` that touches the taskbar's side, inset 16 px. A taskbar at the bottom gives the bottom-right corner (bottom-left
/// when \`rtl\`), one at the left the bottom-left and one at the right the bottom-right (always next to the bar), one at
/// the top the top-right (top-left when \`rtl\`); no taskbar gives the bottom corner.
#[must_use]
pub fn editor_origin(work: RectPx, edge: TaskbarEdge, size: (i32, i32), rtl: bool, inset: i32) -> (i32, i32) {
    let (width, height) = size;
    let right = work.right - inset - width;
    let left = work.left + inset;
    let bottom = work.bottom - inset - height;
    let top = work.top + inset;
    match edge {
        TaskbarEdge::Bottom | TaskbarEdge::None => (if rtl { left } else { right }, bottom),
        TaskbarEdge::Left => (left, bottom),
        TaskbarEdge::Right => (right, bottom),
        TaskbarEdge::Top => (if rtl { left } else { right }, top),
    }
}

/// The window height in logical pixels for a content of \`content\` pixels on a work area \`work_height\` tall: at least the
/// minimum and at most the work area minus 32.
#[must_use]
pub fn editor_height(content: f32, work_height: f32) -> f32 {
    content.clamp(EDITOR_MIN_HEIGHT, (work_height - 32.0).max(EDITOR_MIN_HEIGHT))
}

/// The monitor that holds the physical point (\`x\`, \`y\`), else the primary one, else the first.
#[must_use]
pub fn monitor_holding(monitors: &[MonitorInfo], x: i32, y: i32) -> Option<&MonitorInfo> {
    monitors
        .iter()
        .find(|monitor| {
            monitor.rect.left <= x && x < monitor.rect.right && monitor.rect.top <= y && y < monitor.rect.bottom
        })
        .or_else(|| monitors.iter().find(|monitor| monitor.primary))
        .or_else(|| monitors.first())
}

/// The monitor the editor is anchored to. While the Portal window is shown it is the one that holds the window's centre
/// (`x`, `y`, physical pixels). A window opened hidden sits where the OS first put it until its first activation
/// (`WindowOptions::show` false on gpui-pre-windows keeps the requested bounds back), so its reported centre says nothing:
/// the primary monitor is used then, falling back to the rule above when none is flagged.
#[must_use]
pub fn anchor_monitor(monitors: &[MonitorInfo], portal_shown: bool, x: i32, y: i32) -> Option<&MonitorInfo> {
    if !portal_shown && let Some(primary) = monitors.iter().find(|monitor| monitor.primary) {
        return Some(primary);
    }
    monitor_holding(monitors, x, y)
}

/// Where the editor window goes: all numbers physical pixels except \`bounds\`, which is what GPUI is given.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// The monitor's device name.
    pub monitor: String,
    /// The taskbar edge that decided the corner.
    pub edge: TaskbarEdge,
    /// The monitor's scale (1.0 at 100 %).
    pub scale: f32,
    /// The top-left corner of the window, physical pixels.
    pub origin: (i32, i32),
    /// The window's size, physical pixels.
    pub size: (i32, i32),
}

/// The placement of the editor on \`monitor\`.
#[must_use]
pub fn placement(monitor: &MonitorInfo, rtl: bool) -> Placement {
    let scale = (monitor.dpi.max(1) as f32 / 96.0).max(0.5);
    let height = editor_height(EDITOR_START_HEIGHT, monitor.work.height() as f32 / scale);
    let size = ((EDITOR_WIDTH * scale).round() as i32, (height * scale).round() as i32);
    let edge = taskbar_edge(monitor.rect, monitor.work);
    let origin = editor_origin(monitor.work, edge, size, rtl, (EDITOR_INSET * scale).round() as i32);
    Placement {
        monitor: monitor.id.clone(),
        edge,
        scale,
        origin,
        size,
    }
}

impl Placement {
    /// The bounds GPUI is given: the origin and the size divided by the monitor's scale (logical pixels). GPUI puts the
    /// window on the right display with its client near the origin; the platform layer then moves it onto the origin.
    #[must_use]
    pub fn bounds(&self) -> Bounds<Pixels> {
        Bounds {
            origin: point(
                px(self.origin.0 as f32 / self.scale),
                px(self.origin.1 as f32 / self.scale),
            ),
            size: size(px(self.size.0 as f32 / self.scale), px(self.size.1 as f32 / self.scale)),
        }
    }
}

/// What a value that changes fast is told: send it now, or wait for the interval to pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// Send it now.
    Send,
    /// The last send is too recent: send the newest value after this long.
    Wait(Duration),
}

/// Keeps a drag to one change per [`SEND_INTERVAL`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SendGate {
    last: Option<Instant>,
}

impl SendGate {
    /// A value arrived at \`now\`: either it goes out (and counts as the last send) or it has to wait.
    pub fn offer(&mut self, now: Instant) -> Gate {
        match self.last {
            Some(last) if now.saturating_duration_since(last) < SEND_INTERVAL => {
                Gate::Wait(SEND_INTERVAL - now.saturating_duration_since(last))
            }
            _ => {
                self.last = Some(now);
                Gate::Send
            }
        }
    }

    /// A value was sent at \`now\` outside [`SendGate::offer`] (the release of a drag, or the trailing send).
    pub fn sent(&mut self, now: Instant) {
        self.last = Some(now);
    }
}

/// The number of decimals of \`step\`, at most 6: the precision of a slider's readout.
#[must_use]
pub fn decimals(step: f64) -> usize {
    let text = format!("{step}");
    text.split_once('.').map_or(0, |(_, fraction)| fraction.len().min(6))
}

/// \`value\` held inside \`min\` and \`max\` and snapped to the grid of \`step\` that starts at \`min\`.
#[must_use]
pub fn snapped(value: f64, min: f64, max: f64, step: f64) -> f64 {
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    let held = value.clamp(low, high);
    if step <= 0.0 {
        return held;
    }
    let snapped = ((held - low) / step).round().mul_add(step, low).clamp(low, high);
    // Round away the noise of the multiplication (0.1 steps).
    let factor = 10f64.powi(i32::try_from(decimals(step)).unwrap_or(6));
    (snapped * factor).round() / factor
}

/// The text of a control, a label or a help: a key of the file's localization table for `culture`, else of the first table
/// that has it, else the text itself (D-21, UI-SPEC partial state). A built-in set's `Property.Localization.*` key that
/// no table has is looked up in the editor's own strings.
#[must_use]
pub fn localized(properties: &SucroseProperties, culture: Option<&str>, text: &str) -> String {
    let found = localized_text(properties, culture, text);
    if found == text && text.starts_with(BUILT_IN_PREFIX) {
        return tr(text).to_string();
    }
    found.to_owned()
}

/// The keys of the built-in property sets (legacy `Property.Localization.*`).
const BUILT_IN_PREFIX: &str = "Property.Localization.";

/// The number of a monitor from its device name (\`\\.\DISPLAY9\` is "9").
fn monitor_number(device: &str) -> String {
    let digits: String = device
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if digits.is_empty() { device.to_owned() } else { digits }
}

/// What the window shows in its content area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Content {
    /// The document is on its way.
    Loading,
    /// The document has no controls.
    Empty,
    /// The service could not give the document.
    Failed(PropertiesFailure),
    /// The controls are shown.
    Ready,
}

/// One slider of the document with the state it drags.
struct SliderRow {
    /// The property name.
    key: String,
    state: Entity<SliderState>,
    min: f64,
    max: f64,
    step: f64,
    /// The value shown.
    value: f64,
    /// The newest value not yet sent.
    pending: Option<f64>,
    gate: SendGate,
    /// The trailing send that waits for the interval; replacing it cancels the one before.
    trailing: Option<Task<()>>,
}

/// The editor window's view.
pub struct PropertiesEditor {
    folder: String,
    title: SharedString,
    link: ServiceLink,
    content: Content,
    view: Option<PropertiesView>,
    reassembler: Reassembler,
    properties: Option<SucroseProperties>,
    sliders: Vec<SliderRow>,
    /// The other controls that hold state of their own (selects, text fields, colors).
    fields: Vec<controls::Field>,
    subscriptions: Vec<Subscription>,
    focus: FocusHandle,
    /// The scroll position of the controls, kept when the controls are built again (Refresh Interface).
    scroll: ScrollHandle,
}

impl PropertiesEditor {
    /// An editor that asks the service for the properties of \`folder\`.
    pub fn new(folder: &str, title: &str, link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // The view is only ever the root of the editor window, which closes itself on a close request (close.rs).
        window.on_window_should_close(cx, |window, cx| {
            close_window(window, cx);
            false
        });
        let mut editor = Self {
            folder: String::new(),
            title: SharedString::default(),
            link,
            content: Content::Loading,
            view: None,
            reassembler: Reassembler::new(),
            properties: None,
            sliders: Vec::new(),
            fields: Vec::new(),
            subscriptions: Vec::new(),
            focus,
            scroll: ScrollHandle::new(),
        };
        editor.show(folder, title, window, cx);
        editor
    }

    /// Shows the properties of \`folder\`: the document of the theme shown before is dropped (and the service writes its
    /// working copy), and the new one is asked for. The same theme again asks again, which refreshes the controls.
    pub fn show(&mut self, folder: &str, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        if !self.folder.is_empty() {
            self.link.send(PortalRequest::CloseProperties {
                folder: self.folder.clone(),
            });
        }
        folder.clone_into(&mut self.folder);
        self.title = SharedString::from(title.to_owned());
        self.drop_document();
        self.link.send(PortalRequest::OpenProperties {
            folder: self.folder.clone(),
        });
        cx.notify();
    }

    /// Forgets the document and its controls: the window shows the Skeleton until the next one arrives.
    fn drop_document(&mut self) {
        self.content = Content::Loading;
        self.view = None;
        self.reassembler = Reassembler::new();
        self.properties = None;
        self.sliders.clear();
        self.fields.clear();
        self.subscriptions.clear();
    }

    /// Whether the header buttons work: not while the document is on its way.
    fn actions_enabled(&self) -> bool {
        self.content != Content::Loading
    }

    /// Restore Default: asks the service to make the working copy its source again, at once and without a question; the
    /// controls refresh when the document comes back.
    pub(super) fn restore_defaults(&mut self, cx: &mut Context<Self>) {
        if !self.actions_enabled() {
            return;
        }
        self.link.send(PortalRequest::RestoreProperties {
            folder: self.folder.clone(),
        });
        cx.notify();
    }

    /// Refresh Interface: asks for the working copy again. The controls stay where they are until the new document
    /// arrives and are then built again, so the scroll position holds.
    pub(super) fn refresh_interface(&mut self, cx: &mut Context<Self>) {
        if !self.actions_enabled() {
            return;
        }
        self.link.send(PortalRequest::OpenProperties {
            folder: self.folder.clone(),
        });
        cx.notify();
    }

    /// Delete Copy asks first: the working copy is removed only on the confirm button.
    pub(super) fn ask_delete_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.actions_enabled() {
            return;
        }
        let name = self.title.to_string();
        let editor = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, window, _cx| {
            let editor = editor.clone();
            dialog
                .title(tr("Property.DeleteCopy.Title"))
                .w(px(DIALOG_WIDTH))
                .child(body(
                    window,
                    [div()
                        .text_sm()
                        .child(tr_with("Property.DeleteCopy.Body", &[("theme", &name)]))
                        .into_any_element()],
                ))
                .footer(
                    footer()
                        .child(
                            Button::new("delete-copy-keep")
                                .outline()
                                .label(tr("Property.DeleteCopy.Keep"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("delete-copy-confirm")
                                .danger()
                                .label(tr("Property.DeleteCopy.Confirm"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    editor.update(cx, |editor, cx| editor.delete_copy(cx)).ok();
                                }),
                        ),
                )
        });
    }

    /// Delete Copy confirmed: the service removes the copy and starts the wallpaper again on the source; the window shows
    /// the Skeleton until the new document arrives.
    pub(super) fn delete_copy(&mut self, cx: &mut Context<Self>) {
        self.drop_document();
        self.link.send(PortalRequest::DeletePropertyCopy {
            folder: self.folder.clone(),
        });
        cx.notify();
    }

    /// The legacy dialog for a file action that failed (File in Use, Access Warning) or a file the control does not accept.
    fn show_file_outcome(&mut self, outcome: PropertyFileOutcome, window: &mut Window, cx: &mut Context<Self>) {
        let Some([title, message, close]) = controls::file_dialog_keys(outcome) else {
            return;
        };
        window.open_dialog(cx, move |dialog, window, _cx| {
            dialog
                .title(tr(title))
                .w(px(DIALOG_WIDTH))
                .child(body(window, [div().text_sm().child(tr(message)).into_any_element()]))
                .footer(close_footer(tr(close)))
        });
    }

    /// The folder of the theme the window shows.
    #[cfg(test)]
    fn folder(&self) -> &str {
        &self.folder
    }

    /// One event of the service that may concern this window: the answer to the open request.
    pub fn on_event(&mut self, event: PortalEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PortalEvent::Properties(view) if view.folder == self.folder => {
                self.reassembler = Reassembler::new();
                self.view = Some(view);
            }
            PortalEvent::PropertiesBlob { id, seq, total, bytes } => {
                if self.view.as_ref().map(|view| view.blob_id) != Some(id) {
                    return;
                }
                match self.reassembler.push(id, seq, total, &bytes) {
                    Outcome::Done(_, document) => self.load(&document, window, cx),
                    Outcome::Pending | Outcome::Ignored => {}
                    Outcome::Dropped(_, reason) => {
                        tracing::warn!(?reason, "the properties document was dropped");
                        self.content = Content::Failed(PropertiesFailure::Unreadable);
                    }
                }
            }
            PortalEvent::PropertiesFailed { folder, reason } if folder == self.folder => {
                self.content = Content::Failed(reason);
            }
            PortalEvent::PropertyFileResult { folder, outcome, .. } if folder == self.folder => {
                self.show_file_outcome(outcome, window, cx);
            }
            _ => return,
        }
        cx.notify();
    }

    /// Builds the controls from the document text.
    fn load(&mut self, document: &[u8], window: &mut Window, cx: &mut Context<Self>) {
        let parsed = std::str::from_utf8(document)
            .map_err(|_| ())
            .and_then(|text| parse_properties(text).map_err(|_| ()));
        let Ok(properties) = parsed else {
            self.content = Content::Failed(PropertiesFailure::Unreadable);
            return;
        };
        let offset = self.scroll.offset();
        self.sliders.clear();
        self.fields.clear();
        self.subscriptions.clear();
        self.build_fields(&properties, window, cx);
        for (key, control) in &properties.list {
            let ControlKind::Slider { min, max, step, value } = &control.kind else {
                continue;
            };
            let step = if *step > 0.0 { *step } else { 1.0 };
            let state = cx.new(|_| {
                SliderState::new()
                    .min(*min as f32)
                    .max(*max as f32)
                    .step(step as f32)
                    .default_value(*value as f32)
            });
            let index = self.sliders.len();
            self.subscriptions.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, event: &SliderEvent, window, cx| {
                    this.on_slider(index, event, window, cx);
                },
            ));
            self.sliders.push(SliderRow {
                key: key.clone(),
                state,
                min: *min,
                max: *max,
                step,
                value: snapped(*value, *min, *max, step),
                pending: None,
                gate: SendGate::default(),
                trailing: None,
            });
        }
        self.content = if properties.list.is_empty() {
            Content::Empty
        } else {
            Content::Ready
        };
        self.properties = Some(properties);
        self.scroll.set_offset(offset);
    }

    /// A slider moved: a drag sends at most every [`SEND_INTERVAL`], the release always sends.
    fn on_slider(&mut self, index: usize, event: &SliderEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.sliders.get_mut(index) else {
            return;
        };
        let (raw, release) = match event {
            SliderEvent::Change(value) => (f64::from(value.start()), false),
            SliderEvent::Release(value) => (f64::from(value.start()), true),
        };
        let value = snapped(raw, row.min, row.max, row.step);
        row.value = value;
        row.pending = Some(value);
        let now = Instant::now();
        if release {
            row.trailing = None;
            row.gate.sent(now);
            self.send_pending(index);
        } else {
            match row.gate.offer(now) {
                Gate::Send => self.send_pending(index),
                Gate::Wait(wait) => {
                    if row.trailing.is_none() {
                        row.trailing = Some(cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor().timer(wait).await;
                            this.update_in(cx, |this, _, cx| this.send_trailing(index, cx)).ok();
                        }));
                    }
                }
            }
        }
        cx.notify();
    }

    /// The wait of a drag is over: the newest value goes out.
    fn send_trailing(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = self.sliders.get_mut(index) else {
            return;
        };
        row.trailing = None;
        row.gate.sent(Instant::now());
        self.send_pending(index);
        cx.notify();
    }

    /// Sends the newest value of a slider, if one waits: the control as the file holds it with the new value.
    fn send_pending(&mut self, index: usize) {
        let Some(row) = self.sliders.get_mut(index) else {
            return;
        };
        let Some(value) = row.pending.take() else {
            return;
        };
        let key = row.key.clone();
        let Some(properties) = &mut self.properties else {
            return;
        };
        let Some((_, control)) = properties.list.iter_mut().find(|(name, _)| *name == key) else {
            return;
        };
        if let ControlKind::Slider { value: stored, .. } = &mut control.kind {
            *stored = value;
        }
        let text = control.to_json_value().to_string();
        self.link.send(PortalRequest::ChangeProperty {
            folder: self.folder.clone(),
            key,
            control: text,
        });
    }

    /// The label of a control: its text through the localization tables, else its key.
    fn label_of(&self, key: &str, control: &Control) -> String {
        let culture = self.view.as_ref().and_then(|view| view.culture.as_deref());
        match (&self.properties, control.text.as_deref()) {
            (Some(properties), Some(text)) if !text.is_empty() => localized(properties, culture, text),
            _ => key.to_owned(),
        }
    }

    /// The label of a control as it is drawn: the text of the properties file in its own direction (the drawn-line rule of
    /// [`crate::theme::own_direction`]), so an Arabic label ends with its period at the left. The accessible label keeps
    /// [`Self::label_of`].
    fn drawn_label(&self, key: &str, control: &Control) -> SharedString {
        crate::theme::own_direction(&self.label_of(key, control))
    }

    /// The chip under the title and the status line: where the wallpaper plays.
    fn live_monitors(&self) -> Option<String> {
        let view = self.view.as_ref()?;
        if view.live_on.is_empty() {
            return None;
        }
        Some(
            view.live_on
                .iter()
                .map(|device| monitor_number(device))
                .collect::<Vec<_>>()
                .join(", "),
        )
    }

    fn render_control(&self, key: &str, control: &Control, position: usize, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match &control.kind {
            ControlKind::Slider { .. } => {
                let Some(row) = self.sliders.iter().find(|row| row.key == key) else {
                    return div().into_any_element();
                };
                v_flex()
                    .id(("property-slider", position))
                    .w_full()
                    .gap_1()
                    .child(self.label_row(key, control, position, cx))
                    .child(
                        crate::theme::row()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .debug_selector(|| "property-slider-bar".to_owned())
                                    .child(Slider::new(&row.state).w(px(312.))),
                            )
                            .child(
                                div()
                                    .debug_selector(|| "property-slider-value".to_owned())
                                    .w(px(48.))
                                    .flex_none()
                                    .text_end()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{:.*}", decimals(row.step), row.value)),
                            ),
                    )
                    .into_any_element()
            }
            // The other types have their views in the controls module; a type nobody knows gets its muted line there.
            _ => self.render_field(key, control, position, cx),
        }
    }

    /// The language changed: the labels of the controls are looked up for `culture` (the stored language) again, the
    /// dropdowns hold their items in it and the window title follows. Values, scroll position and typed text stay.
    pub fn rebuild_labels(&mut self, culture: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.view.as_mut() {
            view.culture = culture.map(str::to_owned);
        }
        self.rebuild_dropdowns(culture, window, cx);
        window.set_window_title(&tr("Property.WindowTitle"));
        cx.notify();
    }

    /// The culture the file's texts are looked up for.
    fn culture(&self) -> Option<&str> {
        self.view.as_ref().and_then(|view| view.culture.as_deref())
    }
}

impl Drop for PropertiesEditor {
    /// Closing the window tells the service, which writes the working copy now instead of waiting for its timer.
    fn drop(&mut self) {
        if !self.folder.is_empty() {
            self.link.send(PortalRequest::CloseProperties {
                folder: std::mem::take(&mut self.folder),
            });
        }
        self.link.send(PortalRequest::EditorClosed);
    }
}

impl Render for PropertiesEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let monitors = self.live_monitors();
        let chip = monitors.as_ref().map_or_else(
            || tr("Property.Chip.NotRunning"),
            |monitors| tr_with("Property.Chip.Playing", &[("monitors", monitors)]),
        );
        let status = monitors.as_ref().map_or_else(
            || tr("Property.Status.NotRunning"),
            |monitors| tr_with("Property.Status.Live", &[("monitors", monitors)]),
        );
        let actions = self.actions_enabled();
        let controls: Vec<AnyElement> = match (&self.properties, self.content) {
            (Some(properties), Content::Ready) => properties
                .list
                .iter()
                .enumerate()
                .map(|(position, (key, control))| self.render_control(key, control, position, cx))
                .collect(),
            // The document is on its way (also while Delete Copy makes the copy again): three Skeleton rows.
            (_, Content::Loading) => (0..3_usize)
                .map(|row| {
                    div()
                        .id(("property-skeleton", row))
                        .w_full()
                        .h(px(40.))
                        .child(Skeleton::new().size_full().rounded(px(6.)))
                        .into_any_element()
                })
                .collect(),
            _ => Vec::new(),
        };
        let theme = cx.theme();
        let message = match self.content {
            Content::Loading => None,
            Content::Ready => None,
            Content::Empty => Some((tr("Property.Empty.Title"), Some(tr("Property.Empty.Body")))),
            Content::Failed(PropertiesFailure::NoProperties) => {
                Some((tr("Property.Empty.Title"), Some(tr("Property.Empty.Body"))))
            }
            Content::Failed(_) => Some((tr("Property.Unreadable"), None)),
        };
        v_flex()
            .id("properties-editor")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .key_context("PropertiesEditor")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // Escape closes an open popup first, then the window when no field has the focus.
                if event.keystroke.key == "escape" {
                    this.on_escape(window, cx);
                }
            }))
            .child(crate::theme::title_bar().child(crate::theme::title_text(tr("Property.WindowTitle"))))
            .child(
                crate::theme::row()
                    .h(px(56.))
                    .flex_none()
                    .px_4()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.title.clone()),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(chip),
                            ),
                    )
                    .child(
                        crate::theme::row()
                            .flex_none()
                            .gap_2()
                            .child(
                                // The Ukrainian label is wider than 260 px with the box's padding, so the tooltip is built
                                // by the helper (it wraps there) on a wrapper that owns the hover (G-05-3b).
                                div()
                                    .id("property-restore-tip")
                                    .child(
                                        Button::new("property-restore")
                                            .ghost()
                                            .w(px(32.))
                                            .h(px(32.))
                                            .icon(crate::theme::flip_icon(IconName::RotateCcw))
                                            .accessibility_label(tr("Property.RestoreTip"))
                                            .disabled(!actions)
                                            .on_click(cx.listener(|this, _, _, cx| this.restore_defaults(cx))),
                                    )
                                    .tooltip(crate::theme::text_tooltip(tr("Property.RestoreTip"))),
                            )
                            .child(
                                Button::new("property-refresh")
                                    .ghost()
                                    .w(px(32.))
                                    .h(px(32.))
                                    .icon(IconName::RefreshCw)
                                    .tooltip(tr("Property.RefreshTip")) // tooltip: Property.RefreshTip
                                    .accessibility_label(tr("Property.RefreshTip"))
                                    .disabled(!actions)
                                    .on_click(cx.listener(|this, _, _, cx| this.refresh_interface(cx))),
                            )
                            .child(
                                Button::new("property-delete-copy")
                                    .ghost()
                                    .w(px(32.))
                                    .h(px(32.))
                                    .icon(IconName::Trash)
                                    .tooltip(tr("Property.DeleteTip")) // tooltip: Property.DeleteTip
                                    .accessibility_label(tr("Property.DeleteTip"))
                                    .disabled(!actions)
                                    .on_click(cx.listener(|this, _, window, cx| this.ask_delete_copy(window, cx))),
                            ),
                    ),
            )
            .child(
                div()
                    .id("property-content")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_4()
                    .child(
                        v_flex()
                            .gap_4()
                            .children(controls)
                            .when_some(message, |column, (title, body)| {
                                column
                                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title))
                                    .when_some(body, |column, body| {
                                        column.child(div().text_xs().text_color(theme.muted_foreground).child(body))
                                    })
                            }),
                    ),
            )
            .child(
                crate::theme::row()
                    .h(px(32.))
                    .flex_none()
                    .px_4()
                    .gap_2()
                    .items_center()
                    .border_t_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(div().size(px(8.)).rounded_full().bg(if monitors.is_some() {
                        theme.primary
                    } else {
                        theme.muted_foreground
                    }))
                    .child(status),
            )
    }
}

/// The one editor window, if it is open.
#[derive(Default)]
struct EditorSlot(Option<(AnyWindowHandle, WeakEntity<PropertiesEditor>)>);

impl Global for EditorSlot {}

/// Whether the editor is the only window left: closing the Portal then ends the process.
#[must_use]
pub fn only_editor_left(cx: &App) -> bool {
    let Some(EditorSlot(Some((handle, _)))) = cx.try_global::<EditorSlot>() else {
        return false;
    };
    let windows = cx.windows();
    !windows.is_empty() && windows.iter().all(|window| window.window_id() == handle.window_id())
}

/// The language changed: the editor window, if it is open, shows its texts in it (`culture` is the stored language).
pub fn on_language_changed(culture: Option<&str>, cx: &mut App) {
    let Some(EditorSlot(Some((handle, view)))) = cx.try_global::<EditorSlot>() else {
        return;
    };
    let (handle, Some(view)) = (*handle, view.upgrade()) else {
        return;
    };
    let culture = culture.map(str::to_owned);
    handle
        .update(cx, move |_, window, cx| {
            view.update(cx, |editor, cx| editor.rebuild_labels(culture.as_deref(), window, cx));
        })
        .ok();
}

/// The editor window that is open, with the folder and the title it shows: for the tests of the paths that open it.
#[cfg(test)]
pub(crate) fn open_now(cx: &App) -> Option<(AnyWindowHandle, String, String)> {
    let EditorSlot(Some((handle, view))) = cx.try_global::<EditorSlot>()? else {
        return None;
    };
    let editor = view.upgrade()?;
    let editor = editor.read(cx);
    Some((*handle, editor.folder.clone(), editor.title.to_string()))
}

/// Makes `view` in the window `handle` the editor that language switches and events of the service reach.
pub(crate) fn track(handle: AnyWindowHandle, view: WeakEntity<PropertiesEditor>, cx: &mut App) {
    cx.set_global(EditorSlot(Some((handle, view))));
}

/// Hands an event of the service to the editor window, if it is open.
pub fn forward(event: &PortalEvent, cx: &mut App) {
    let Some(EditorSlot(Some((handle, view)))) = cx.try_global::<EditorSlot>() else {
        return;
    };
    let (handle, Some(view)) = (*handle, view.upgrade()) else {
        return;
    };
    let event = event.clone();
    handle
        .update(cx, move |_, window, cx| {
            view.update(cx, |editor, cx| editor.on_event(event, window, cx));
        })
        .ok();
}

/// Opens the editor window for `folder`, or, when it is open, shows `folder` in it. The new window goes to the corner
/// next to the taskbar of the monitor that holds `portal`, the Portal's own window, or of the primary monitor while that
/// window is hidden (`portal_shown` false, [`anchor_monitor`]).
///
/// The editor comes to the front and takes the keyboard when the Portal's window has it (a Portal started without focus
/// opens an editor without focus too), and always with `raise`: the user chose it outside the Portal, in the tray
/// menu, whose own window is the active one at that moment. Coming to the front restores a minimized editor.
pub fn open_editor(
    folder: &str,
    title: &str,
    link: &ServiceLink,
    raise: bool,
    portal_shown: bool,
    portal: &Window,
    cx: &mut App,
) {
    let focus = raise || portal.is_window_active();
    if let Some(EditorSlot(Some((handle, view)))) = cx.try_global::<EditorSlot>() {
        let (handle, view) = (*handle, view.upgrade());
        if let Some(view) = view {
            let (folder_text, title_text) = (folder.to_owned(), title.to_owned());
            let shown = handle.update(cx, move |_, window, cx| {
                view.update(cx, |editor, cx| editor.show(&folder_text, &title_text, window, cx));
                if focus {
                    window.activate_window();
                }
            });
            if shown.is_ok() {
                return;
            }
        }
    }
    let monitors = sucrose_platform::current().monitors();
    let scale = portal.scale_factor();
    let center = portal.bounds().center();
    let held = anchor_monitor(
        &monitors,
        portal_shown,
        (center.x.as_f32() * scale) as i32,
        (center.y.as_f32() * scale) as i32,
    );
    let placed = held.map(|monitor| (monitor, placement(monitor, crate::theme::direction().is_rtl())));
    let display_id = placed.as_ref().and_then(|(monitor, placed)| {
        cx.displays().into_iter().find_map(|display| {
            let origin = display.bounds().origin;
            let near =
                |logical: Pixels, physical: i32| (logical.as_f32() * placed.scale - physical as f32).abs() <= 1.5;
            (near(origin.x, monitor.rect.left) && near(origin.y, monitor.rect.top)).then(|| display.id())
        })
    });
    let mut options = WindowOptions {
        window_min_size: Some(size(px(EDITOR_WIDTH), px(EDITOR_MIN_HEIGHT))),
        focus,
        is_resizable: false,
        display_id,
        titlebar: Some(TitlebarOptions {
            title: Some(tr("Property.WindowTitle")),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    };
    if let Some((_, placed)) = &placed {
        options.window_bounds = Some(WindowBounds::Windowed(placed.bounds()));
    }
    let (folder, title, link) = (folder.to_owned(), title.to_owned(), link.clone());
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| PropertiesEditor::new(&folder, &title, link, window, cx))
    });
    let placed = placed.map(|(_, placed)| placed);
    // gpui-pre 0.3.16 opens a window asynchronously (D-056): the task resolves once the window is open, and the editor is
    // tracked, raised and moved from it.
    // GPUI has shown the window but not drawn it: its first frame comes with a paint message, and Windows delivers a paint
    // only when no posted message waits, such as the one that runs this task (a click opens the editor from an input
    // message, outside GPUI's task loop). The move runs from the task because nothing of the app is borrowed there: what
    // the move sends to the window reaches GPUI's handlers before it returns. The window reports its bounds once the OS
    // has moved it; the placement is checked against them a moment later.
    cx.spawn(async move |cx| {
        let (handle, view) = match opened.await {
            Ok(opened) => opened,
            Err(error) => {
                tracing::error!(error = %crate::error_chain(&error), "cannot open the properties editor");
                return;
            }
        };
        cx.update(|cx| track(handle, view.downgrade(), cx));
        if raise {
            // `focus` only chooses how the OS shows the new window; over the windows of another application it comes to
            // the front when it is activated.
            handle.update(cx, |_, window, _| window.activate_window()).ok();
        }
        let Some(placed) = placed else {
            tracing::info!("editor placed by the OS: the monitors are not known");
            return;
        };
        // Not `window.window_handle()`: that is GPUI's own handle.
        let native = handle
            .update(cx, |_, window, _| {
                HasWindowHandle::window_handle(window)
                    .ok()
                    .map(|native| native.as_raw())
            })
            .ok()
            .flatten();
        if let Some(native) = native {
            match sucrose_platform::current().place_client(native, placed.origin) {
                Ok(()) | Err(PlatformError::Unsupported(_)) => {}
                Err(error) => tracing::warn!(%error, "the editor window cannot be moved onto its corner"),
            }
        }
        cx.background_executor().timer(Duration::from_millis(300)).await;
        let read = handle.update(cx, |_, window, _| (window.bounds(), window.scale_factor()));
        if let Ok((bounds, scale)) = read {
            let read_back = (
                (bounds.origin.x.as_f32() * scale).round() as i32,
                (bounds.origin.y.as_f32() * scale).round() as i32,
            );
            let off = (placed.origin.0 - read_back.0, placed.origin.1 - read_back.1);
            let agree = off.0.abs() <= 2 && off.1.abs() <= 2;
            tracing::info!(
                origin = ?placed.origin,
                size = ?placed.size,
                bounds = ?(read_back, (bounds.size.width.as_f32() * scale).round() as i32, (bounds.size.height.as_f32() * scale).round() as i32),
                edge = ?placed.edge,
                scale = placed.scale,
                monitor = %placed.monitor,
                agree,
                "editor placed"
            );
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    // Not `use super::*`: the module glob-imports GPUI, whose `test` macro would shadow the built-in attribute.
    use crate::close::HIDDEN_BEFORE_CLOSE;
    use crate::i18n::test_log;

    use super::{
        Content, Gate, MonitorInfo, PortalEvent, PortalRequest, PropertiesEditor, PropertiesFailure, PropertiesView,
        PropertyFileOutcome, RectPx, SEND_INTERVAL, SendGate, ServiceLink, SliderEvent, TaskbarEdge, anchor_monitor,
        controls, decimals, editor_height, editor_origin, localized, monitor_holding, monitor_number, parse_properties,
        placement, snapped, taskbar_edge,
    };
    use gpui_kit::component::{WindowExt as _, input::InputState};
    use gpui_kit::{AppContext as _, Bounds, Entity, Pixels, TestAppContext, VisualTestContext, point, px, size};
    use std::time::{Duration, Instant};
    use sucrose_core::language::{Language, Source};

    const RECT: RectPx = RectPx {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn work(left: i32, top: i32, right: i32, bottom: i32) -> RectPx {
        RectPx {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn the_taskbar_edge_is_the_side_where_the_work_area_is_smaller() {
        assert_eq!(taskbar_edge(RECT, work(0, 0, 1920, 1032)), TaskbarEdge::Bottom);
        assert_eq!(taskbar_edge(RECT, work(48, 0, 1920, 1080)), TaskbarEdge::Left);
        assert_eq!(taskbar_edge(RECT, work(0, 0, 1872, 1080)), TaskbarEdge::Right);
        assert_eq!(taskbar_edge(RECT, work(0, 48, 1920, 1080)), TaskbarEdge::Top);
        assert_eq!(taskbar_edge(RECT, RECT), TaskbarEdge::None);
    }

    #[test]
    fn the_editor_goes_to_the_corner_next_to_the_taskbar() {
        let bottom = work(0, 0, 1920, 1032);
        assert_eq!(
            editor_origin(bottom, TaskbarEdge::Bottom, (400, 600), false, 16),
            (1504, 416)
        );
        assert_eq!(
            editor_origin(bottom, TaskbarEdge::Bottom, (400, 600), true, 16),
            (16, 416)
        );
        let left = work(48, 0, 1920, 1080);
        assert_eq!(editor_origin(left, TaskbarEdge::Left, (400, 600), false, 16), (64, 464));
        assert_eq!(
            editor_origin(left, TaskbarEdge::Left, (400, 600), true, 16),
            (64, 464),
            "next to the bar in RTL too"
        );
        let right = work(0, 0, 1872, 1080);
        assert_eq!(
            editor_origin(right, TaskbarEdge::Right, (400, 600), false, 16),
            (1456, 464)
        );
        assert_eq!(
            editor_origin(right, TaskbarEdge::Right, (400, 600), true, 16),
            (1456, 464)
        );
        let top = work(0, 48, 1920, 1080);
        assert_eq!(editor_origin(top, TaskbarEdge::Top, (400, 600), false, 16), (1504, 64));
        assert_eq!(editor_origin(top, TaskbarEdge::Top, (400, 600), true, 16), (16, 64));
        assert_eq!(
            editor_origin(RECT, TaskbarEdge::None, (400, 600), false, 16),
            (1504, 464)
        );
        assert_eq!(editor_origin(RECT, TaskbarEdge::None, (400, 600), true, 16), (16, 464));
    }

    #[test]
    fn the_editor_height_stays_between_the_minimum_and_the_work_area_minus_32() {
        assert!((editor_height(100.0, 1000.0) - 320.0).abs() < f32::EPSILON);
        assert!((editor_height(600.0, 1000.0) - 600.0).abs() < f32::EPSILON);
        assert!((editor_height(2000.0, 1000.0) - 968.0).abs() < f32::EPSILON);
        assert!(
            (editor_height(2000.0, 300.0) - 320.0).abs() < f32::EPSILON,
            "a tiny work area keeps the minimum"
        );
    }

    fn monitor(id: &str, rect: RectPx, work: RectPx, dpi: u32, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: id.to_owned(),
            device_path: None,
            edid: None,
            friendly: None,
            rect,
            work,
            dpi,
            primary,
        }
    }

    #[test]
    fn the_monitor_that_holds_the_portal_is_found_by_its_centre_and_the_primary_stands_in() {
        let first = monitor("\\\\.\\DISPLAY1", RECT, work(0, 0, 1920, 1032), 96, true);
        let second = monitor(
            "\\\\.\\DISPLAY9",
            work(1920, 0, 3840, 1080),
            work(1920, 0, 3840, 1080),
            96,
            false,
        );
        let both = [first.clone(), second.clone()];

        assert_eq!(monitor_holding(&both, 100, 100), Some(&first));
        assert_eq!(monitor_holding(&both, 2500, 500), Some(&second));
        assert_eq!(
            monitor_holding(&both, -50, 0),
            Some(&first),
            "outside every monitor: the primary"
        );
        assert_eq!(monitor_holding(&[], 0, 0), None);
    }

    #[test]
    fn editor_only_anchors_the_editor_on_the_primary_monitor_while_the_portal_window_is_hidden() {
        let first = monitor("\\\\.\\DISPLAY1", RECT, work(0, 0, 1920, 1032), 96, true);
        let second = monitor(
            "\\\\.\\DISPLAY9",
            work(1920, 0, 3840, 1080),
            work(1920, 0, 3840, 1080),
            96,
            false,
        );
        let both = [second.clone(), first.clone()];

        // The hidden window reports a centre on the second monitor: it says nothing about where the user is.
        assert_eq!(anchor_monitor(&both, false, 2500, 500), Some(&first));
        // Once the window is shown, the monitor that holds its centre is the one.
        assert_eq!(anchor_monitor(&both, true, 2500, 500), Some(&second));
        assert_eq!(anchor_monitor(&both, true, 100, 100), Some(&first));
        // No monitor is flagged primary: today's rule decides.
        let none = [
            monitor("a", RECT, RECT, 96, false),
            monitor("b", work(1920, 0, 3840, 1080), work(1920, 0, 3840, 1080), 96, false),
        ];
        assert_eq!(anchor_monitor(&none, false, 2500, 500), Some(&none[1]));
        assert_eq!(anchor_monitor(&[], false, 0, 0), None);
    }

    #[test]
    fn the_placement_follows_the_monitor_dpi_and_the_taskbar() {
        let at_100 = monitor("\\\\.\\DISPLAY1", RECT, work(0, 0, 1920, 1032), 96, true);
        let placed = placement(&at_100, false);
        assert_eq!(placed.edge, TaskbarEdge::Bottom);
        assert_eq!(placed.size, (400, 480));
        assert_eq!(placed.origin, (1920 - 16 - 400, 1032 - 16 - 480));
        let bounds = placed.bounds();
        assert!((bounds.origin.x.as_f32() - 1504.0).abs() < 0.01);
        assert!(
            (bounds.origin.y.as_f32() - 536.0).abs() < 0.01,
            "no shift: the platform layer moves the window"
        );
        assert!((bounds.size.width.as_f32() - 400.0).abs() < 0.01);

        // At 150 % the monitor has 3840 x 2160 physical pixels: the window is 600 x 720 physical, 400 x 480 logical.
        let at_150 = monitor(
            "\\\\.\\DISPLAY2",
            work(0, 0, 3840, 2160),
            work(0, 0, 3840, 2064),
            144,
            false,
        );
        let placed = placement(&at_150, false);
        assert_eq!(placed.size, (600, 720));
        assert_eq!(
            placed.origin,
            (3840 - 24 - 600, 2064 - 24 - 720),
            "the inset scales too"
        );
        let bounds = placed.bounds();
        assert!((bounds.size.width.as_f32() - 400.0).abs() < 0.01);
        assert!((bounds.size.height.as_f32() - 480.0).abs() < 0.01);
        assert!((bounds.origin.x.as_f32() * placed.scale - placed.origin.0 as f32).abs() < 0.01);
    }

    #[test]
    fn the_placement_of_a_small_work_area_keeps_the_window_inside_it() {
        let small = monitor("\\\\.\\DISPLAY3", work(0, 0, 800, 440), work(0, 0, 800, 400), 96, true);

        let placed = placement(&small, false);

        assert_eq!(placed.size.1, 368, "work height minus 32");
        assert_eq!(placed.origin, (800 - 16 - 400, 400 - 16 - 368));
    }

    #[test]
    fn a_drag_sends_at_most_one_change_per_interval_and_the_wait_ends_at_the_interval() {
        let start = Instant::now();
        let mut gate = SendGate::default();
        let mut sent = vec![];
        for millis in (0..=300).step_by(10) {
            let now = start + Duration::from_millis(millis);
            match gate.offer(now) {
                Gate::Send => sent.push(millis),
                Gate::Wait(wait) => assert!(wait <= SEND_INTERVAL && !wait.is_zero(), "{wait:?}"),
            }
        }

        assert_eq!(sent, [0, 50, 100, 150, 200, 250, 300]);
        assert_eq!(
            gate.offer(start + Duration::from_millis(310)),
            Gate::Wait(Duration::from_millis(40))
        );
        gate.sent(start + Duration::from_millis(350));
        assert_eq!(
            gate.offer(start + Duration::from_millis(360)),
            Gate::Wait(Duration::from_millis(40))
        );
    }

    #[test]
    fn a_value_is_held_inside_its_bounds_and_snapped_to_the_step() {
        assert!((snapped(2.3, -5.0, 5.0, 0.5) - 2.5).abs() < 1e-9);
        assert!((snapped(2.2, -5.0, 5.0, 0.5) - 2.0).abs() < 1e-9);
        assert!((snapped(99.0, -5.0, 5.0, 0.5) - 5.0).abs() < 1e-9);
        assert!((snapped(-99.0, -5.0, 5.0, 0.5) + 5.0).abs() < 1e-9);
        assert!((snapped(0.30000000000000004, 0.0, 1.0, 0.1) - 0.3).abs() < 1e-12);
        assert!(
            (snapped(3.7, 0.0, 10.0, 0.0) - 3.7).abs() < 1e-9,
            "no step: only the bounds"
        );
        assert!(
            (snapped(1.0, 5.0, -5.0, 1.0) - 1.0).abs() < 1e-9,
            "reversed bounds are read the other way round"
        );
    }

    #[test]
    fn the_readout_has_the_decimals_of_the_step() {
        assert_eq!(decimals(1.0), 0);
        assert_eq!(decimals(0.5), 1);
        assert_eq!(decimals(0.25), 2);
        assert_eq!(decimals(0.001), 3);
    }

    #[test]
    fn a_text_is_looked_up_for_the_culture_then_the_first_table_and_otherwise_stays() {
        let properties = parse_properties(
            r#"{"PropertyListener":"L({0},{1})","PropertyList":{},"PropertyLocalization":{
                "en":{"amount":"Amount","only-en":"Only English"},
                "tr":{"amount":"Miktar"}}}"#,
        )
        .expect("parse");

        assert_eq!(localized(&properties, Some("TR"), "amount"), "Miktar");
        assert_eq!(
            localized(&properties, Some("de"), "amount"),
            "Amount",
            "the first table"
        );
        assert_eq!(
            localized(&properties, Some("tr"), "only-en"),
            "Only English",
            "the culture's table lacks it: the first table has it"
        );
        assert_eq!(localized(&properties, Some("tr"), "unknown"), "unknown");
        assert_eq!(localized(&properties, None, "plain text"), "plain text");
    }

    #[test]
    fn a_monitor_number_is_the_digits_at_the_end_of_its_device_name() {
        assert_eq!(monitor_number("\\\\.\\DISPLAY9"), "9");
        assert_eq!(monitor_number("\\\\.\\DISPLAY12"), "12");
        assert_eq!(monitor_number("eDP"), "eDP");
    }

    const DOCUMENT: &str = r#"{
      "PropertyListener": "SucrosePropertyListener('{0}', {1});",
      "PropertyList": {
        "title": { "type": "label", "text": "Calls", "value": "Calls" },
        "amount": { "type": "slider", "text": "Amount", "help": "How much", "min": -5, "max": 5, "step": 0.5, "value": 1 },
        "name": { "type": "textbox", "text": "Name", "value": "x" }
      }
    }"#;

    fn view(folder: &str, blob_id: u32) -> PropertiesView {
        PropertiesView {
            folder: folder.to_owned(),
            kind: "Base".to_owned(),
            blob_id,
            culture: None,
            live_on: vec!["\\\\.\\DISPLAY1".to_owned()],
            engine: None,
        }
    }

    /// Gives the editor the answer of the service for \`folder\`: the view and the document in chunks of \`chunk\` bytes.
    fn answer(editor: &Entity<PropertiesEditor>, folder: &str, blob: u32, text: &str, window: &mut VisualTestContext) {
        let parts: Vec<&[u8]> = text.as_bytes().chunks(60).collect();
        let total = u16::try_from(parts.len()).expect("a few chunks");
        editor.update_in(window, |editor, window, cx| {
            editor.on_event(PortalEvent::Properties(view(folder, blob)), window, cx);
            for (seq, part) in (0..).zip(parts) {
                editor.on_event(
                    PortalEvent::PropertiesBlob {
                        id: blob,
                        seq,
                        total,
                        bytes: part.to_vec(),
                    },
                    window,
                    cx,
                );
            }
        });
    }

    fn requests(queue: &crossbeam_channel::Receiver<PortalRequest>) -> Vec<PortalRequest> {
        queue.try_iter().collect()
    }

    /// The editor over [`DOCUMENT`] drawn in the language of `code` in a window of 400 x 600, with the queue of the
    /// requests it sends.
    fn drawn_editor<'a>(
        code: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<PropertiesEditor>,
        &'a mut VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        drawn_editor_over(code, DOCUMENT, cx)
    }

    /// [`drawn_editor`] over the properties document `document`.
    fn drawn_editor_over<'a>(
        code: &str,
        document: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<PropertiesEditor>,
        &'a mut VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            crate::i18n::apply_language(language, Source::Settings, cx);
        });
        let (link, queue) = ServiceLink::recording();
        let (editor, window) =
            cx.add_window_view(move |window, cx| PropertiesEditor::new("calls", "Calls", link, window, cx));
        window.simulate_resize(size(px(400.), px(600.)));
        answer(&editor, "calls", 1, document, window);
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        (editor, window, queue)
    }

    /// The bounds of the label of the slider control, its bar and its value in the editor drawn in the language of `code`,
    /// and the middle of the window.
    fn editor_parts(code: &str, cx: &mut TestAppContext) -> ([Bounds<Pixels>; 3], Pixels) {
        let (_editor, window, _queue) = drawn_editor(code, cx);
        let parts = ["property-label-text", "property-slider-bar", "property-slider-value"].map(|selector| {
            window
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{code}: the editor has {selector}"))
        });
        (parts, px(200.))
    }

    /// A properties document whose texts are the kind a theme file holds: an Arabic label and help ending in a period (a
    /// textbox and a checkbox with help), a checkbox without help, and a Turkish label.
    const THEME_TEXTS: &str = r#"{
      "PropertyListener": "SucrosePropertyListener('{0}', {1});",
      "PropertyList": {
        "name": { "type": "textbox", "text": "اسم المستخدم هنا.", "help": "هذا نص مساعدة طويل.", "value": "x" },
        "agree": { "type": "checkbox", "text": "أوافق على الشروط.", "help": "هذا نص مساعدة طويل.", "value": true },
        "plain": { "type": "checkbox", "text": "Plain", "value": false },
        "go": { "type": "textbox", "text": "Başlat", "value": "y" }
      }
    }"#;

    const ARABIC_HELP: &str = "هذا نص مساعدة طويل.";

    /// The key and the text of the tooltips that come up when the pointer rests on `selector`'s element.
    fn tooltip_on(selector: &'static str, window: &mut VisualTestContext) -> (Vec<String>, Vec<String>) {
        use gpui_kit::Modifiers;
        let at = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("the editor has {selector}"))
            .center();
        test_log::start();
        window.simulate_mouse_move(at, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = test_log::take();
        let of = |key: &str| -> Vec<String> {
            log.iter()
                .filter(|(logged, _)| logged == key)
                .map(|(_, text)| text.clone())
                .collect()
        };
        (of("tooltip"), of("tooltip-align"))
    }

    #[gpui_kit::test]
    fn editor_help_tooltips_carry_the_help_in_its_own_direction(cx: &mut TestAppContext) {
        let drawn = crate::theme::own_direction(ARABIC_HELP);
        assert!(drawn.starts_with('\u{202B}') && drawn.ends_with('\u{202C}'));
        for code in ["en", "ar"] {
            let (_editor, window, _queue) = drawn_editor_over(code, THEME_TEXTS, cx);
            // The help icon of the textbox and the wrapper of the checkbox with help: each hands the tooltip the help in its
            // own direction, aligned by its first letter, in an English Portal as in an Arabic one.
            for selector in ["property-help", "property-checkbox-help"] {
                let (texts, aligns) = tooltip_on(selector, window);
                assert_eq!(texts, vec![drawn.to_string()], "{code}: {selector}");
                assert_eq!(aligns, vec!["right".to_owned()], "{code}: {selector}");
            }
        }
        // A checkbox without help has no wrapper, so no tooltip.
        let plain = r#"{ "PropertyListener": "", "PropertyList": {
            "plain": { "type": "checkbox", "text": "Plain", "value": false } } }"#;
        let (_editor, window, _queue) = drawn_editor_over("en", plain, cx);
        assert!(window.debug_bounds("property-checkbox-help").is_none());
        assert!(window.debug_bounds("property-help").is_none());
        test_log::set_locale("en");
    }

    #[gpui_kit::test]
    fn editor_draws_labels_in_their_own_direction(cx: &mut TestAppContext) {
        for code in ["en", "ar"] {
            let (editor, window, _queue) = drawn_editor_over(code, THEME_TEXTS, cx);
            let labels = editor.read_with(window, |editor, _| {
                let properties = editor.properties.as_ref().expect("document");
                ["name", "agree", "go"].map(|key| {
                    let control = &properties.list.iter().find(|(name, _)| name == key).expect("control").1;
                    (
                        editor.label_of(key, control),
                        editor.drawn_label(key, control).to_string(),
                    )
                })
            });
            let [(name, drawn_name), (agree, drawn_agree), (go, drawn_go)] = labels;
            assert_eq!(name, "اسم المستخدم هنا.", "{code}: the plain label stays plain");
            assert_eq!(drawn_name, format!("\u{202B}{name}\u{202C}"), "{code}");
            assert_eq!(
                drawn_agree,
                format!("\u{202B}{agree}\u{202C}"),
                "{code}: a checkbox label"
            );
            assert_eq!(go, "Başlat", "{code}");
            assert_eq!(
                drawn_go, "\u{202A}Başlat\u{202C}",
                "{code}: a Turkish label is left to right"
            );
        }
        test_log::set_locale("en");
    }

    /// The real text system of Windows given the label of an Arabic control as the properties file holds it and as the
    /// editor draws it: drawn, the period stands left of every letter and the first letter is the rightmost; plain, the
    /// period is at the right end, which is the gap (maintainer 2026-12-08, "Ekle"). Windows only.
    #[cfg(target_os = "windows")]
    #[gpui_kit::test]
    fn rtl_the_windows_text_system_draws_an_editor_label_with_its_period_at_the_left(cx: &mut TestAppContext) {
        use crate::theme::tests::marks_of;
        let (editor, window, _queue) = drawn_editor_over("ar", THEME_TEXTS, cx);
        let (plain, drawn) = editor.read_with(window, |editor, _| {
            let properties = editor.properties.as_ref().expect("document");
            let control = &properties
                .list
                .iter()
                .find(|(name, _)| name == "name")
                .expect("control")
                .1;
            (
                editor.label_of("name", control),
                editor.drawn_label("name", control).to_string(),
            )
        });
        let marks = marks_of(&plain);
        assert!(
            marks.letters.iter().all(|x| marks.period > *x),
            "the plain period at {:?} is not right of every letter",
            marks.period
        );
        let marks = marks_of(&drawn);
        assert!(
            marks.letters.iter().all(|x| marks.period < *x),
            "the drawn period at {:?} is not left of every letter {:?}",
            marks.period,
            marks.letters
        );
        assert!(
            marks.letters.iter().all(|x| marks.first >= *x),
            "the first letter at {:?} is not the rightmost {:?}",
            marks.first,
            marks.letters
        );
    }

    #[gpui_kit::test]
    fn rtl_editor_controls_mirror(cx: &mut TestAppContext) {
        let ([label, bar, value], middle) = editor_parts("EN", cx);
        assert!(label.left() < middle, "English: the label {label:?} starts at the left");
        assert!(
            bar.right() <= value.left(),
            "English: the slider bar {bar:?} is left of its value {value:?}"
        );
        for code in ["AR", "HE"] {
            let ([label, bar, value], middle) = editor_parts(code, cx);
            assert!(
                label.right() > middle,
                "{code}: the label {label:?} starts at the right"
            );
            assert!(
                value.right() <= bar.left(),
                "{code}: the slider value {value:?} is left of its bar {bar:?}"
            );
        }
    }

    /// The value the slider of [`DOCUMENT`] (-5 to 5 in steps of 0.5, 1 before the press) takes when the mouse is pressed
    /// a quarter of the bar in from its left edge, in the editor drawn in the language of `code`.
    fn pressed_a_quarter_in(code: &str, cx: &mut TestAppContext) -> f64 {
        use gpui_kit::{Modifiers, MouseButton};

        let (editor, window, _queue) = drawn_editor(code, cx);
        let bar = window
            .debug_bounds("property-slider-bar")
            .unwrap_or_else(|| panic!("{code}: the editor has its slider bar"));
        let at = point(bar.left() + bar.size.width / 4., bar.center().y);
        window.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        window.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        window.run_until_parked();
        editor.read_with(window, |editor, _| editor.sliders[0].value)
    }

    /// The slider itself follows the direction, not only the row around it: gpui-component places its fill and thumb
    /// by the logical edges and gpui-base maps the pointer from the start edge, both from the layout direction that
    /// `apply_language` sets. The Portal adds nothing to the slider; this shows that its direction reaches the component.
    #[gpui_kit::test]
    fn rtl_editor_slider_grows_from_the_start_edge(cx: &mut TestAppContext) {
        let english = pressed_a_quarter_in("EN", cx);
        assert!(
            english < 0.0,
            "English: a quarter in from the left is below the middle of the range, got {english}"
        );
        for code in ["AR", "HE"] {
            let value = pressed_a_quarter_in(code, cx);
            // Not only above the middle: the slider shows 1 before the press, so a press that changed nothing would be
            // above the middle too. A quarter in from the left is three quarters of the range from the right edge.
            assert!(
                (value - 2.5).abs() < 1e-9,
                "{code}: a quarter in from the left is 2.5, the slider grows from the right; got {value}"
            );
        }
    }

    #[gpui_kit::test]
    fn the_editor_asks_for_its_document_builds_the_slider_and_shows_a_second_theme_in_the_same_window(
        cx: &mut TestAppContext,
    ) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (editor, window) = {
            let link = link.clone();
            cx.add_window_view(move |window, cx| PropertiesEditor::new("calls", "Calls", link, window, cx))
        };
        let editor = editor;
        assert_eq!(
            requests(&queue),
            [PortalRequest::OpenProperties {
                folder: "calls".to_owned()
            }]
        );

        answer(&editor, "calls", 1, DOCUMENT, window);
        window.run_until_parked();

        editor.read_with(window, |editor, _| {
            assert_eq!(editor.content, Content::Ready);
            assert_eq!(
                editor.sliders.len(),
                1,
                "one slider; the textbox waits for a later plan"
            );
            assert_eq!(editor.sliders[0].key, "amount");
            assert_eq!(editor.folder(), "calls");
        });
        assert!(requests(&queue).is_empty(), "opening sends nothing else");

        // Another theme replaces the content: the first is closed (the service saves it) and the second asked for.
        editor.update_in(window, |editor, window, cx| editor.show("rain", "Rain", window, cx));
        assert_eq!(
            requests(&queue),
            [
                PortalRequest::CloseProperties {
                    folder: "calls".to_owned()
                },
                PortalRequest::OpenProperties {
                    folder: "rain".to_owned()
                }
            ]
        );
        editor.read_with(window, |editor, _| {
            assert_eq!(editor.content, Content::Loading);
            assert!(
                editor.sliders.is_empty() && editor.properties.is_none(),
                "the controls are dropped"
            );
        });
        // A late chunk of the first document is ignored.
        answer(&editor, "calls", 1, DOCUMENT, window);
        editor.read_with(window, |editor, _| assert_eq!(editor.content, Content::Loading));

        drop(editor);
    }

    #[gpui_kit::test]
    fn the_release_of_a_slider_sends_the_snapped_value_as_a_whole_control(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (editor, window) = {
            let link = link.clone();
            cx.add_window_view(move |window, cx| PropertiesEditor::new("calls", "Calls", link, window, cx))
        };
        answer(&editor, "calls", 1, DOCUMENT, window);
        window.run_until_parked();
        let _ = requests(&queue);
        let state = editor.read_with(window, |editor, _| editor.sliders[0].state.clone());

        state.update_in(window, |state, window, cx| {
            state.set_value(2.3, window, cx);
        });
        editor.update_in(window, |editor, window, cx| {
            editor.on_slider(0, &SliderEvent::Release(2.3.into()), window, cx);
        });

        let sent = requests(&queue);
        assert_eq!(sent.len(), 1, "{sent:?}");
        let PortalRequest::ChangeProperty { folder, key, control } = &sent[0] else {
            panic!("not a change: {sent:?}");
        };
        assert_eq!((folder.as_str(), key.as_str()), ("calls", "amount"));
        let control: serde_json::Value = serde_json::from_str(control).expect("the control is JSON");
        assert_eq!(control["type"], "slider");
        assert_eq!(control["value"], 2.5, "snapped to the step of 0.5");
        assert_eq!(control["min"], -5.0);
        // A release with no new value sends nothing twice.
        editor.update_in(window, |editor, window, cx| {
            editor.on_slider(0, &SliderEvent::Release(2.3.into()), window, cx);
        });
        assert_eq!(requests(&queue).len(), 1, "the same value is the same change");
    }

    /// The fixture with one control of each type, an unknown one, and EN and TR texts.
    const ALL_CONTROLS: &str =
        include_str!("../../../../crates/sucrose-core/tests/fixtures/properties/all-controls.json");

    /// An editor for the theme `typed` inside a Root, as in the real window: the dialog layer lives there.
    fn rooted_editor(cx: &mut TestAppContext, link: ServiceLink) -> (Entity<PropertiesEditor>, &mut VisualTestContext) {
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<PropertiesEditor>>>> = std::rc::Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let editor = cx.new(|cx| PropertiesEditor::new("typed", "Typed", link, window, cx));
            *handed.borrow_mut() = Some(editor.clone());
            gpui_kit::base::Root::new(editor, window, cx)
        });
        let editor = slot.borrow().clone().expect("the editor was built with the window");
        (editor, window)
    }

    /// An editor over the all-controls fixture for culture `culture`, with the opening request already read.
    fn all_controls_editor<'a>(
        cx: &'a mut TestAppContext,
        culture: Option<&str>,
    ) -> (
        Entity<PropertiesEditor>,
        &'a mut VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (editor, window) = rooted_editor(cx, link);
        answer(&editor, "typed", 1, ALL_CONTROLS, window);
        window.run_until_parked();
        let culture = culture.map(str::to_owned);
        editor.update_in(window, |editor, _, _| {
            if let Some(view) = editor.view.as_mut() {
                view.culture = culture;
            }
        });
        let _ = requests(&queue);
        (editor, window, queue)
    }

    /// The Portal window over `link` once the service has reported `settings` (the Welcome that was ready before the
    /// window opened). The sender keeps the channel of the link's events open, as a connected Portal has it.
    fn portal_window(
        cx: &mut TestAppContext,
        link: ServiceLink,
        settings: sucrose_ipc::portal::PortalSettings,
    ) -> (
        Entity<crate::app::PortalApp>,
        &mut VisualTestContext,
        async_channel::Sender<crate::ipc::LinkEvent>,
    ) {
        use crate::{app::PortalApp, ipc::LinkEvent};
        use std::{cell::RefCell, rc::Rc};
        use sucrose_ipc::portal::{PortalPage, RuleState, RuntimeState};

        let runtime = RuntimeState {
            selected: None,
            running: false,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: false,
            running_engines: Vec::new(),
            displays: Vec::new(),
        };
        let early = vec![LinkEvent::Event(PortalEvent::Welcome { settings, runtime })];
        let (sender, events) = async_channel::bounded(1);
        let slot: Rc<RefCell<Option<Entity<PortalApp>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let app = cx.new(|cx| PortalApp::new(PortalPage::Library, link, false, false, early, events, window, cx));
            *handed.borrow_mut() = Some(app.clone());
            gpui_kit::base::Root::new(app, window, cx)
        });
        let app = slot.borrow().clone().expect("the app was built with the window");
        window.run_until_parked();
        (app, window, sender)
    }

    /// Lets the pending work run and draws one frame of the window.
    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    /// The language switch of the whole Portal (UI-06): after it nothing is left in the old language, and the selected
    /// page, the focus, the typed text and the scroll offset the General page holds are what they were. The scroll
    /// position of the page on screen is `live_switch_keeps_the_scroll_position_of_the_shown_general_page`.
    #[gpui_kit::test]
    fn live_switch_relabels_every_page(cx: &mut TestAppContext) {
        use crate::{
            i18n::test_log,
            ipc::LinkEvent,
            settings::{Mode, SettingsTab, general, performance, personal, row::Choice, wallpaper},
        };
        use gpui_kit::Focusable as _;
        use sucrose_core::language::{ENGLISH, Language};
        use sucrose_ipc::portal::{PortalSettings, SettingChange};

        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, _queue) = ServiceLink::recording();

        // The editor window, open on the all-controls theme and known to the language switch.
        let (editor, editor_window) = rooted_editor(cx, link.clone());
        answer(&editor, "typed", 1, ALL_CONTROLS, editor_window);
        editor_window.run_until_parked();
        let editor_handle = editor_window.windows()[0];
        cx.update(|cx| super::track(editor_handle, editor.downgrade(), cx));

        // The Portal window, with the settings the service reported (the developer port field shows).
        // The stored language is English, so the run does not depend on the OS language of the machine.
        let mut settings = PortalSettings {
            developer_mode: true,
            culture: Some("EN".to_owned()),
            ..PortalSettings::default()
        };
        // The default view has no unit, and a select with no value could not show that the switch keeps it.
        settings.performance.upload_type = "Megabyte".to_owned();
        settings.performance.download_type = "Kilobyte".to_owned();
        let (app, window, _events) = portal_window(cx, link, settings);
        assert_eq!(
            app.read_with(window, |app, cx| app.general.read(cx).language_snapshot(cx)),
            Some(ENGLISH),
            "the Welcome applied the stored language"
        );

        let show = |window: &mut VisualTestContext, mode: Mode| {
            app.update_in(window, |app, window, cx| app.set_mode(mode, window, cx));
            draw(window);
        };

        // The state the switch must not touch: text typed in the search box (library), a scroll offset in the handle
        // of the General page, the developer port field with the keyboard in it. The keyboard is on the Other page, so
        // the General page is not drawn between here and the comparison: this is its handle's value only.
        let search = app.read_with(window, |app, cx| app.header.read(cx).search_box().clone());
        search.update_in(window, |state, window, cx| state.set_value("abc", window, cx));
        show(window, Mode::Settings(SettingsTab::General));
        app.read_with(window, |app, cx| {
            let scroll = app.general.read(cx).scroll_handle();
            scroll.set_offset(point(px(0.), px(-40.)));
        });
        show(window, Mode::Settings(SettingsTab::Other));
        let port = app.read_with(window, |app, cx| app.other.read(cx).port_state().clone());
        port.update_in(window, |state, window, cx| state.set_value("9333", window, cx));
        let focus = port.read_with(window, |state, cx| state.focus_handle(cx));
        window.update(|window, cx| window.focus(&focus, cx));
        draw(window);
        assert!(
            window.update(|window, _| focus.is_focused(window)),
            "the port field has the keyboard"
        );

        #[derive(Debug, PartialEq)]
        struct Kept {
            mode: Mode,
            focused: bool,
            search: String,
            port: String,
            scroll: gpui_kit::Point<gpui_kit::Pixels>,
            selections: Vec<String>,
            dropdowns: Vec<String>,
        }
        let keep = |window: &mut VisualTestContext| Kept {
            mode: app.read_with(window, |app, _| app.mode),
            focused: window.update(|window, _| focus.is_focused(window)),
            search: search.read_with(window, |state, _| state.value().to_string()),
            port: port.read_with(window, |state, _| state.value().to_string()),
            // Read from the page each time: a handle the switch replaced would read zero.
            scroll: app.read_with(window, |app, cx| app.general.read(cx).scroll_handle().offset()),
            selections: app.read_with(window, |app, cx| {
                let mut shown = app.general.read(cx).selection_snapshot(cx);
                shown.extend(app.personal.read(cx).selection_snapshot(cx));
                shown.extend(app.performance.read(cx).selection_snapshot(cx));
                shown.extend(app.wallpaper.read(cx).selection_snapshot(cx));
                shown
            }),
            dropdowns: editor.read_with(window, |editor, cx| {
                editor
                    .fields
                    .iter()
                    .filter_map(|field| match &field.state {
                        controls::FieldState::Dropdown(select) => {
                            Some(format!("{:?}", select.read(cx).selected_value()))
                        }
                        _ => None,
                    })
                    .collect()
            }),
        };
        let before = keep(window);
        assert_eq!(before.search, "abc");
        assert_eq!(before.port, "9333");
        assert!(
            before.scroll.y != px(0.),
            "the General page holds a scroll offset: {:?}",
            before.scroll
        );
        assert!(!before.dropdowns.is_empty(), "the editor has its dropdown");
        assert!(
            before.selections.iter().all(|shown| shown != "None"),
            "every select shows its value: {:?}",
            before.selections
        );

        // The titles of every select, built from the keys now (English) and later (German).
        fn titles<T: Clone + PartialEq + 'static>(choices: Vec<Choice<T>>) -> String {
            choices
                .iter()
                .map(|choice| choice.title.to_string())
                .collect::<Vec<_>>()
                .join("|")
        }
        let lists = || {
            vec![
                titles(general::theme_choices()),
                titles(general::startup_options(true, true)),
                titles(general::notify_choices()),
                titles(general::backdrop_choices(false)),
                titles(general::stretch_choices()),
                titles(personal::sort_mode_choices()),
                titles(personal::sort_kind_choices()),
                titles(performance::pause_choices()),
                titles(performance::scope_choices()),
                titles(performance::action_choices()),
                titles(performance::adapter_choices(
                    &[],
                    "Portal.PerformanceSettingPage.Graphic.GraphicAdapter.Empty",
                )),
                titles(performance::unit_choices()),
                titles(wallpaper::input_type_choices()),
                titles(wallpaper::input_module_choices()),
                titles(wallpaper::screen_layout_choices()),
                titles(wallpaper::stretch_choices()),
            ]
        };
        let english = lists();

        // The switch, as the service's broadcast of the stored language brings it.
        test_log::start();
        app.update_in(window, |app, window, cx| {
            let change = SettingChange::Culture(Some("DE".to_owned()));
            app.on_link_event(LinkEvent::Event(PortalEvent::Changed(change)), window, cx);
        });
        let during = test_log::take();
        let german = lists();
        test_log::take();

        // The language select shows the new language; nothing the switch must keep has moved.
        assert_eq!(
            app.read_with(window, |app, cx| app.general.read(cx).language_snapshot(cx)),
            Language::from_code("de")
        );
        assert_eq!(
            keep(window),
            before,
            "the page, the held scroll offset, the focus, the typed text and the selections"
        );

        // Every select holds its options in German again.
        let built: Vec<&str> = during
            .iter()
            .filter(|(key, _)| key == "select-items")
            .map(|(_, text)| text.as_str())
            .collect();
        for (new, old) in german.iter().zip(&english) {
            assert!(
                built.contains(&new.as_str()),
                "a select still lists {old:?}; the German list is {new:?}"
            );
        }
        // Two selects hold the units (upload and download): one list given once would leave the other in the old language.
        let units = titles(performance::unit_choices());
        assert_eq!(
            built.iter().filter(|list| **list == units).count(),
            2,
            "the upload and the download unit select each get their options again: {built:?}"
        );
        // German has texts of its own for the legacy keys and, since 05-14, for the Rust-only keys; a list of byte units or
        // names can read the same in both languages, so several lists must differ, not all.
        let translated = german.iter().zip(&english).filter(|(new, old)| new != old).count();
        assert!(
            translated >= 3,
            "the German option lists are {german:?}, the English ones {english:?}"
        );

        // The hint of the search box, and the editor: its window title and its dropdowns were built again, its labels
        // follow the stored language.
        let de = |key: &str| rust_i18n::t!(key, locale = "de").to_string();
        let en = |key: &str| rust_i18n::t!(key, locale = "en").to_string();
        let hint = "Portal.MainWindow.SearchBoxHint";
        assert_ne!(de(hint), en(hint));
        assert!(
            during.iter().any(|(key, text)| key == hint && *text == de(hint)),
            "the search hint was not built again"
        );
        assert_eq!(
            editor.read_with(window, |editor, _| editor.culture().map(str::to_owned)),
            Some("DE".to_owned())
        );
        window
            .update_window(editor_handle, |_, window, cx| {
                _ = window.draw(cx);
            })
            .expect("the editor window draws");
        let drawn = test_log::take();
        let status = "Property.RestoreTip";
        assert_ne!(de(status), en(status));
        assert!(
            drawn.iter().any(|(key, text)| key == status && *text == de(status)),
            "the editor drew {drawn:?}"
        );

        // The first row of every page and the Library tab are translated by the draw that follows the switch.
        for (mode, key) in [
            (Mode::Library, "Portal.MainWindow.MenuLibrary"),
            (
                Mode::Settings(SettingsTab::General),
                "Portal.GeneralSettingPage.ApplicationLanguage",
            ),
            (
                Mode::Settings(SettingsTab::Personal),
                "Portal.PersonalSettingPage.Delete",
            ),
            (
                Mode::Settings(SettingsTab::Performance),
                "Portal.PerformanceSettingPage.Counter",
            ),
            (
                Mode::Settings(SettingsTab::Wallpaper),
                "Portal.WallpaperSettingPage.InputMode",
            ),
            (Mode::Settings(SettingsTab::Other), "Portal.OtherSettingPage.Developer"),
        ] {
            show(window, mode);
            let drawn = test_log::take();
            assert_ne!(de(key), en(key), "{key} is not translated in German");
            assert!(
                drawn
                    .iter()
                    .any(|(drawn_key, text)| drawn_key == key && *text == de(key)),
                "{mode:?}: {key} was not drawn in German"
            );
            assert!(
                !drawn
                    .iter()
                    .any(|(drawn_key, text)| drawn_key == key && *text == en(key)),
                "{mode:?}: {key} was drawn in English"
            );
        }

        // The editor's labels come from the table of the stored language: Turkish has its own.
        app.update_in(window, |app, window, cx| {
            let change = SettingChange::Culture(Some("TR".to_owned()));
            app.on_link_event(LinkEvent::Event(PortalEvent::Changed(change)), window, cx);
        });
        editor.read_with(window, |editor, _| {
            let properties = editor.properties.as_ref().expect("document");
            let control = &properties
                .list
                .iter()
                .find(|(name, _)| name == "go")
                .expect("control")
                .1;
            assert_eq!(editor.label_of("go", control), "Başlat");
        });
    }

    /// The language switch reaches the library page, its pagination bar, the connection banner, the status bar, the toasts
    /// and the dialogs (UI-06, D-23): the first frame after it asks for every label in the new language, with no rebuild
    /// call, a toast already on screen is left alone, and a dialog opened afterwards is built in the new language.
    #[gpui_kit::test]
    fn live_switch_relabels_library_and_chrome(cx: &mut TestAppContext) {
        use crate::{
            dialogs::help,
            i18n::test_log,
            ipc::{ConnectionState, LinkEvent},
            toast,
        };
        use sucrose_ipc::portal::{PortalSettings, SettingChange};

        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, _queue) = ServiceLink::recording();
        // The library of the core fixtures, one theme to a page, so the pagination bar shows. The folder is only read.
        let fixtures =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/sucrose-core/tests/fixtures/library");
        let settings = PortalSettings {
            culture: Some("EN".to_owned()),
            library_location: fixtures.to_string_lossy().into_owned(),
            library_pagination: 1,
            ..PortalSettings::default()
        };
        let (app, window, _events) = portal_window(cx, link, settings);
        window.simulate_resize(gpui_kit::size(px(1100.), px(700.)));
        app.update_in(window, |app, _, cx| {
            app.state = ConnectionState::Lost { attempt: 1 };
            cx.notify();
        });
        window.update(|window, cx| toast::show_info(crate::i18n::tr("Portal.Setting.SaveFailed"), window, cx));
        draw(window);
        let notifications = |window: &mut VisualTestContext| window.update(|window, cx| window.notifications(cx).len());
        assert_eq!(notifications(window), 1);

        let de = |key: &str| rust_i18n::t!(key, locale = "de").to_string();
        let en = |key: &str| rust_i18n::t!(key, locale = "en").to_string();
        let jump = "Portal.Pagination.PageJump";
        assert_ne!(de(jump), en(jump), "the jump label is translated in German");

        // Before the switch the frame is in English.
        test_log::start();
        draw(window);
        let before = test_log::take();
        assert!(
            before.iter().any(|(key, text)| key == jump && *text == en(jump)),
            "the pagination bar is on screen in English: {before:?}"
        );

        test_log::start();
        app.update_in(window, |app, window, cx| {
            let change = SettingChange::Culture(Some("DE".to_owned()));
            app.on_link_event(LinkEvent::Event(PortalEvent::Changed(change)), window, cx);
        });
        draw(window);
        let after = test_log::take();
        let drawn = |key: &str| {
            after
                .iter()
                .filter(|(drawn_key, _)| drawn_key == key)
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>()
        };

        // The pagination bar of the library page is built again in German.
        assert!(
            drawn(jump).contains(&de(jump).as_str()),
            "the pagination bar: {after:?}"
        );
        assert!(
            !drawn(jump).contains(&en(jump).as_str()),
            "the pagination bar still says {:?}",
            en(jump)
        );
        // The banner, the status bar and the quote ask again at the draw. The Rust-only Portal.Connection.Lost has a German
        // text of its own since 05-14, but the legacy German file keeps Portal.Copyright and Portal.Release in English, so
        // what proves the switch is that each key is asked for in the new locale at all.
        for key in ["Portal.Connection.Lost", "Portal.Copyright", "Portal.Release"] {
            assert!(
                drawn(key).contains(&de(key).as_str()),
                "{key} was not drawn after the switch: {after:?}"
            );
        }
        assert!(
            after
                .iter()
                .any(|(key, text)| key.starts_with("Portal.Quoting") && *text == de(key)),
            "the quote of the status bar was not asked for again: {after:?}"
        );
        // A toast that is on screen keeps its text: the frame after the switch did not ask for its key again (the message
        // of a notification cannot be read from outside its crate), and it is still the one toast. One raised now asks
        // for its text in German.
        assert!(
            drawn("Portal.Setting.SaveFailed").is_empty(),
            "the toast on screen was asked for again: {after:?}"
        );
        assert_eq!(notifications(window), 1);
        app.update_in(window, |app, window, cx| {
            let refusal = PortalEvent::Rejected {
                change: SettingChange::Culture(Some("DE".to_owned())),
                reason: String::new(),
            };
            app.on_link_event(LinkEvent::Event(refusal), window, cx);
        });
        assert_eq!(notifications(window), 2);
        assert!(
            test_log::take()
                .iter()
                .any(|(key, text)| key == "Portal.Setting.SaveFailed" && *text == de(key)),
            "the new toast did not ask for its text in German"
        );

        // A dialog is built when it opens: the one opened now has its title in German.
        let title = "Portal.OtherHelp.Title";
        assert_ne!(de(title), en(title));
        test_log::start();
        window.update(help::open);
        draw(window);
        let help = test_log::take();
        assert!(
            help.iter().any(|(key, text)| key == title && *text == de(title)),
            "the Help dialog was not built in German: {help:?}"
        );
    }

    /// The language row is on the General page, so that page is on screen when the language changes: it is drawn again
    /// in the new language and stays where it was scrolled to. The permission banner follows the language with it, and so
    /// does the note of its Sound group that takes the place of the dismissed banner (06-62).
    #[gpui_kit::test]
    fn live_switch_keeps_the_scroll_position_of_the_shown_general_page(cx: &mut TestAppContext) {
        use crate::{
            ipc::LinkEvent,
            settings::{Mode, SettingsTab},
        };
        use sucrose_core::language::Language;
        use sucrose_ipc::portal::{PermissionCause, PermissionsView, PortalSettings, SettingChange};

        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, _queue) = ServiceLink::recording();
        // The stored language is English, so the run does not depend on the OS language of the machine.
        let settings = PortalSettings {
            culture: Some("EN".to_owned()),
            ..PortalSettings::default()
        };
        let (app, window, _events) = portal_window(cx, link, settings);
        // A window too short for the page, so its column scrolls.
        window.simulate_resize(gpui_kit::size(px(1000.), px(480.)));
        let general = Mode::Settings(SettingsTab::General);
        app.update_in(window, |app, window, cx| app.set_mode(general, window, cx));
        app.update_in(window, |app, window, cx| {
            app.general.update(cx, |page, _| page.as_on("macos"));
            let view = PermissionsView {
                causes: vec![PermissionCause::SystemAudioDenied],
            };
            app.on_link_event(LinkEvent::Event(PortalEvent::Permissions(view)), window, cx);
        });
        draw(window);
        let noted = |window: &mut VisualTestContext| {
            ["permission-banner", "sound-audio-note"].map(|selector| window.debug_bounds(selector).is_some())
        };
        assert_eq!(
            noted(window),
            [true, false],
            "the banner is there, and the note leaves it the sentence"
        );
        let offset = |window: &mut VisualTestContext| {
            app.read_with(window, |app, cx| app.general.read(cx).scroll_handle().offset())
        };
        let scrolled = point(px(0.), px(-40.));
        app.read_with(window, |app, cx| {
            app.general.read(cx).scroll_handle().set_offset(scrolled)
        });
        draw(window);
        // A frame cuts the offset of a column that does not scroll back to zero, so this proves the page is scrolled.
        assert_eq!(offset(window), scrolled, "the drawn page is scrolled");

        crate::i18n::test_log::start();
        app.update_in(window, |app, window, cx| {
            let change = SettingChange::Culture(Some("DE".to_owned()));
            app.on_link_event(LinkEvent::Event(PortalEvent::Changed(change)), window, cx);
        });
        draw(window);

        assert_eq!(
            window.update(|_, cx| crate::i18n::applied_language(cx)),
            Language::from_code("de").expect("German is one of the 25")
        );
        assert_eq!(noted(window), [true, false], "and stays through the switch");
        let shown = crate::i18n::test_log::take();
        for key in [
            "Portal.Crash.Dismiss",
            "Portal.Permission.OpenSettings",
            "Portal.Permission.SystemAudio.Denied",
        ] {
            assert!(
                shown.iter().any(|(shown, _)| shown == key),
                "{key} is built again in German"
            );
        }
        assert_eq!(app.read_with(window, |app, _| app.mode), general);
        assert_eq!(
            offset(window),
            scrolled,
            "the frame after the switch shows the page where it was"
        );
    }

    /// A stored language that names the language already shown (none was stored, so the OS language was followed)
    /// changes no text of the Portal. The open editor looks the texts of the theme file up by the stored code, so it
    /// gets the code on that path too.
    #[gpui_kit::test]
    fn live_switch_to_the_code_of_the_shown_language_reaches_the_open_editor(cx: &mut TestAppContext) {
        use crate::{
            i18n::{self, test_log},
            ipc::LinkEvent,
        };
        use sucrose_core::language::{Language, Source};
        use sucrose_ipc::portal::{PortalSettings, SettingChange};

        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, _queue) = ServiceLink::recording();
        // The editor window, opened while no language is stored: the service sent no culture with the document.
        let (editor, editor_window) = rooted_editor(cx, link.clone());
        answer(&editor, "typed", 1, ALL_CONTROLS, editor_window);
        editor_window.run_until_parked();
        let editor_handle = editor_window.windows()[0];
        cx.update(|cx| super::track(editor_handle, editor.downgrade(), cx));
        let (app, window, _events) = portal_window(cx, link, PortalSettings::default());
        // The Portal follows the OS language: Turkish here, whatever the machine of the run speaks.
        let turkish = Language::from_code("tr").expect("Turkish is one of the 25");
        window.update(|_, cx| i18n::apply_language(turkish, Source::Os, cx));
        let culture =
            |window: &mut VisualTestContext| editor.read_with(window, |editor, _| editor.culture().map(str::to_owned));
        let go = |window: &mut VisualTestContext| {
            editor.read_with(window, |editor, _| {
                let properties = editor.properties.as_ref().expect("document");
                let control = &properties
                    .list
                    .iter()
                    .find(|(name, _)| name == "go")
                    .expect("control")
                    .1;
                editor.label_of("go", control)
            })
        };
        assert_eq!(culture(window), None);
        assert_eq!(go(window), "Go", "no stored language: the first table of the file");

        // The user confirms Turkish in the language select: the service stores TR and broadcasts it.
        test_log::start();
        app.update_in(window, |app, window, cx| {
            let change = SettingChange::Culture(Some("TR".to_owned()));
            app.on_link_event(LinkEvent::Event(PortalEvent::Changed(change)), window, cx);
        });
        let during = test_log::take();

        assert_eq!(
            window.update(|_, cx| i18n::applied_language(cx)),
            turkish,
            "the language of the Portal is the one it was"
        );
        assert_eq!(culture(window), Some("TR".to_owned()));
        assert_eq!(go(window), "Başlat", "the Turkish table of the file");
        // The editor's dropdown holds its options again; no select of a page was built again for a language that stayed.
        let built: Vec<&str> = during
            .iter()
            .filter(|(key, _)| key == "select-items")
            .map(|(_, text)| text.as_str())
            .collect();
        assert_eq!(built, ["Düz|Dikey|Yatay"]);
    }

    /// The Portal in English with German picked in the language select, as it stands while the request is on its way.
    fn portal_with_german_picked(
        cx: &mut TestAppContext,
    ) -> (
        Entity<crate::app::PortalApp>,
        &mut VisualTestContext,
        async_channel::Sender<crate::ipc::LinkEvent>,
    ) {
        use sucrose_core::language::{ENGLISH, Language};
        use sucrose_ipc::portal::PortalSettings;

        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, _queue) = ServiceLink::recording();
        // The stored language is English, so the run does not depend on the OS language of the machine.
        let settings = PortalSettings {
            culture: Some("EN".to_owned()),
            ..PortalSettings::default()
        };
        let (app, window, events) = portal_window(cx, link, settings);
        let german = Language::from_code("de").expect("German is one of the 25");
        let select = app.read_with(window, |app, cx| app.general.read(cx).language_select().clone());
        select.update_in(window, |state, window, cx| {
            state.set_selected_value(&german, window, cx)
        });
        window.run_until_parked();
        assert_eq!(
            app.read_with(window, |app, cx| app.general.read(cx).language_snapshot(cx)),
            Some(german),
            "the select shows the pick"
        );
        assert_eq!(window.update(|_, cx| crate::i18n::applied_language(cx)), ENGLISH);
        assert!(window.update(|window, cx| window.notifications(cx).is_empty()));
        (app, window, events)
    }

    /// The service refuses the picked language: the select shows the language of the Portal again and a toast says that
    /// the setting was not saved (UI-SPEC E1, error).
    #[gpui_kit::test]
    fn language_refused_by_the_service_returns_the_select_and_raises_the_save_failed_toast(cx: &mut TestAppContext) {
        use crate::{i18n::test_log, ipc::LinkEvent};
        use sucrose_core::language::ENGLISH;
        use sucrose_ipc::portal::SettingChange;

        let (app, window, _events) = portal_with_german_picked(cx);

        test_log::start();
        app.update_in(window, |app, window, cx| {
            let refusal = PortalEvent::Rejected {
                change: SettingChange::Culture(Some("DE".to_owned())),
                reason: String::new(),
            };
            app.on_link_event(LinkEvent::Event(refusal), window, cx);
        });
        let during = test_log::take();

        assert_eq!(
            app.read_with(window, |app, cx| app.general.read(cx).language_snapshot(cx)),
            Some(ENGLISH)
        );
        assert_eq!(window.update(|_, cx| crate::i18n::applied_language(cx)), ENGLISH);
        assert!(
            during.iter().any(|(key, _)| key == "Portal.Setting.SaveFailed"),
            "the toast text was not asked for: {during:?}"
        );
        assert_eq!(window.update(|window, cx| window.notifications(cx).len()), 1);
    }

    /// The service stored a language this Portal has no texts for: the Portal stays in the language it had, the select
    /// shows that one again and the same toast appears (UI-SPEC E1, error).
    #[gpui_kit::test]
    fn language_without_texts_leaves_the_portal_in_the_one_it_had(cx: &mut TestAppContext) {
        use crate::{i18n::test_log, ipc::LinkEvent};
        use sucrose_core::language::ENGLISH;
        use sucrose_ipc::portal::SettingChange;

        let (app, window, _events) = portal_with_german_picked(cx);
        let _no_german = test_log::without("de");

        test_log::start();
        app.update_in(window, |app, window, cx| {
            let change = SettingChange::Culture(Some("DE".to_owned()));
            app.on_link_event(LinkEvent::Event(PortalEvent::Changed(change)), window, cx);
        });
        let during = test_log::take();

        assert_eq!(window.update(|_, cx| crate::i18n::applied_language(cx)), ENGLISH);
        assert_eq!(
            app.read_with(window, |app, cx| app.general.read(cx).language_snapshot(cx)),
            Some(ENGLISH)
        );
        assert!(
            !during.iter().any(|(key, _)| key == "select-items"),
            "no select was built again for a language that was not applied: {during:?}"
        );
        let failed = "Portal.Setting.SaveFailed";
        let english = rust_i18n::t!(failed, locale = "en").to_string();
        assert!(
            during.iter().any(|(key, text)| key == failed && *text == english),
            "the toast text was not asked for in English: {during:?}"
        );
        assert_eq!(window.update(|window, cx| window.notifications(cx).len()), 1);
    }

    #[gpui_kit::test]
    fn the_all_controls_fixture_builds_every_control_in_file_order(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, Some("TR"));
        editor.read_with(window, |editor, _| {
            assert_eq!(editor.content, Content::Ready);
            let properties = editor.properties.as_ref().expect("document");
            let types: Vec<&str> = properties
                .list
                .iter()
                .map(|(_, control)| control.kind.type_name())
                .collect();
            assert_eq!(
                types,
                [
                    "label",
                    "button",
                    "slider",
                    "textbox",
                    "checkbox",
                    "dropdown",
                    "numberbox",
                    "passwordbox",
                    "filedropdown",
                    "colorpicker",
                    "knob"
                ]
            );
            assert_eq!(editor.sliders.len(), 1);
            assert!(
                editor.fields.iter().any(|field| field.key == "mode"),
                "the dropdown has its select"
            );
        });
        assert!(requests(&queue).is_empty(), "showing the controls sends nothing");
    }

    #[gpui_kit::test]
    fn a_label_comes_from_the_culture_table_and_falls_back_to_the_first_table(cx: &mut TestAppContext) {
        let (editor, window, _queue) = all_controls_editor(cx, Some("tr"));
        editor.read_with(window, |editor, _| {
            let properties = editor.properties.as_ref().expect("document");
            let control = |key: &str| &properties.list.iter().find(|(name, _)| name == key).expect("control").1;
            assert_eq!(
                editor.label_of("go", control("go")),
                "Başlat",
                "any letter case of the culture"
            );
            assert_eq!(editor.label_of("şarkıİsmi", control("şarkıİsmi")), "Şarkı İsmi");
            assert_eq!(
                editor.label_of("knob", control("knob")),
                "Knob",
                "TR has no table entry: the first table's"
            );
        });
        editor.update_in(window, |editor, _, _| {
            editor.view.as_mut().expect("view").culture = Some("DE".to_owned());
        });
        editor.read_with(window, |editor, _| {
            let properties = editor.properties.as_ref().expect("document");
            let control = &properties
                .list
                .iter()
                .find(|(name, _)| name == "go")
                .expect("control")
                .1;
            assert_eq!(
                editor.label_of("go", control),
                "Go",
                "a culture the file lacks: the first table"
            );
        });
    }

    #[gpui_kit::test]
    fn a_dropdown_choice_sends_one_whole_control_with_the_turkish_items_byte_exact(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, Some("TR"));
        editor.update_in(window, |editor, _, cx| editor.on_dropdown("mode", 2, cx));

        let sent = requests(&queue);
        assert_eq!(sent.len(), 1, "{sent:?}");
        let PortalRequest::ChangeProperty { folder, key, control } = &sent[0] else {
            panic!("not a change: {sent:?}");
        };
        assert_eq!((folder.as_str(), key.as_str()), ("typed", "mode"));
        assert!(
            control.contains("Düz") && control.contains("Yatay"),
            "no lossy escape: {control}"
        );
        let value: serde_json::Value = serde_json::from_str(control).expect("JSON");
        assert_eq!(value["type"], "dropdown");
        assert_eq!(value["value"], 2);
        assert_eq!(value["valuetext"], "Yatay");
        assert_eq!(value["items"], serde_json::json!(["Düz", "Dikey", "Yatay"]));
    }

    #[gpui_kit::test]
    fn a_checkbox_and_a_button_send_their_control_at_once(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        editor.update_in(window, |editor, _, cx| editor.on_checkbox("enabled", false, cx));
        editor.update_in(window, |editor, _, cx| editor.on_button("go", cx));

        let sent = requests(&queue);
        assert_eq!(sent.len(), 2, "{sent:?}");
        let PortalRequest::ChangeProperty { key, control, .. } = &sent[0] else {
            panic!("not a change: {sent:?}");
        };
        let checkbox: serde_json::Value = serde_json::from_str(control).expect("JSON");
        assert_eq!(
            (key.as_str(), &checkbox["value"]),
            ("enabled", &serde_json::json!(false))
        );
        let PortalRequest::ChangeProperty { key, control, .. } = &sent[1] else {
            panic!("not a change: {sent:?}");
        };
        let button: serde_json::Value = serde_json::from_str(control).expect("JSON");
        assert_eq!(
            (key.as_str(), &button["type"], &button["value"]),
            ("go", &"button".into(), &"Go".into())
        );
    }

    /// The input of the text, number or password field of `key`.
    fn text_input(editor: &Entity<PropertiesEditor>, key: &str, window: &mut VisualTestContext) -> Entity<InputState> {
        editor.read_with(window, |editor, _| {
            editor
                .fields
                .iter()
                .find_map(|field| match &field.state {
                    controls::FieldState::Text(text) if field.key == key => Some(text.state.clone()),
                    _ => None,
                })
                .expect("the field exists")
        })
    }

    fn type_text(
        editor: &Entity<PropertiesEditor>,
        key: &str,
        text: &str,
        window: &mut VisualTestContext,
    ) -> Entity<InputState> {
        let input = text_input(editor, key, window);
        input.update_in(window, |state, window, cx| state.set_value(text.to_owned(), window, cx));
        editor.update_in(window, |editor, window, cx| editor.schedule_text(key, window, cx));
        input
    }

    fn change_values(queue: &crossbeam_channel::Receiver<PortalRequest>) -> Vec<(String, serde_json::Value)> {
        requests(queue)
            .into_iter()
            .map(|request| match request {
                PortalRequest::ChangeProperty { key, control, .. } => {
                    (key, serde_json::from_str(&control).expect("the control is JSON"))
                }
                other => panic!("not a change: {other:?}"),
            })
            .collect()
    }

    #[gpui_kit::test]
    fn a_text_field_sends_once_300_ms_after_the_last_key_and_at_once_on_enter(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        type_text(&editor, "şarkıİsmi", "Işık", window);
        window.executor().advance_clock(Duration::from_millis(200));
        type_text(&editor, "şarkıİsmi", "Işık ğ", window);
        window.executor().advance_clock(Duration::from_millis(250));
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "the second key restarted the 300 ms");

        window.executor().advance_clock(Duration::from_millis(60));
        window.run_until_parked();
        let sent = change_values(&queue);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].0, "şarkıİsmi");
        assert_eq!(sent[0].1["value"], "Işık ğ", "byte exact");

        // Enter sends at once and the timer that was running sends nothing more.
        type_text(&editor, "şarkıİsmi", "🎵", window);
        editor.update_in(window, |editor, window, cx| editor.commit_text("şarkıİsmi", window, cx));
        assert_eq!(change_values(&queue)[0].1["value"], "🎵");
        window.executor().advance_clock(Duration::from_millis(400));
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "the same text is not sent twice");
    }

    #[gpui_kit::test]
    fn a_numberbox_commits_inside_its_bounds_with_its_places_and_an_empty_field_reverts(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        let input = type_text(&editor, "count", "7.456", window);
        editor.update_in(window, |editor, window, cx| editor.commit_text("count", window, cx));
        let sent = change_values(&queue);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].1["value"], 5.0, "clamped to the maximum");
        assert_eq!(input.read_with(window, |state, _| state.value().to_string()), "5.00");

        input.update_in(window, |state, window, cx| state.set_value(String::new(), window, cx));
        editor.update_in(window, |editor, window, cx| editor.commit_text("count", window, cx));
        assert!(requests(&queue).is_empty(), "an empty field sends nothing");
        assert_eq!(
            input.read_with(window, |state, _| state.value().to_string()),
            "5.00",
            "and goes back to the last value"
        );
    }

    #[gpui_kit::test]
    fn a_passwordbox_starts_masked_every_time_and_its_text_stays_out_of_the_log(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        editor.read_with(window, |editor, _| assert_eq!(editor.revealed("secret"), Some(false)));
        editor.update_in(window, |editor, window, cx| editor.toggle_reveal("secret", window, cx));
        editor.read_with(window, |editor, _| assert_eq!(editor.revealed("secret"), Some(true)));
        assert!(requests(&queue).is_empty(), "revealing sends nothing");

        // The window shows a theme again (it was closed and opened): the field is masked.
        editor.update_in(window, |editor, window, cx| editor.show("typed", "Typed", window, cx));
        answer(&editor, "typed", 2, ALL_CONTROLS, window);
        window.run_until_parked();
        editor.read_with(window, |editor, _| assert_eq!(editor.revealed("secret"), Some(false)));
    }

    #[gpui_kit::test]
    fn the_colorpicker_applies_a_color_only_with_apply_color(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        // Picking a color in the popover and discarding it sends nothing.
        editor.update_in(window, |editor, _, cx| {
            editor.set_color_open("tint", true, cx);
            editor.on_color_draft("tint", "#FF00FF00".to_owned(), cx);
        });
        editor.update_in(window, |editor, _, cx| editor.set_color_open("tint", false, cx));
        assert!(requests(&queue).is_empty(), "Discard Color sends nothing");

        // Apply Color sends one change.
        editor.update_in(window, |editor, window, cx| {
            editor.set_color_open("tint", true, cx);
            editor.on_color_draft("tint", "#FF00FF00".to_owned(), cx);
            editor.on_color_apply("tint", window, cx);
        });
        let sent = change_values(&queue);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].1["value"], "#FF00FF00");
        editor.read_with(window, |editor, _| assert!(!editor.popup_open()));

        // The hex input takes #RRGGBB and #AARRGGBB; the page gets #AARRGGBB.
        for (typed, sent_as) in [("#336699", "#FF336699"), ("#80ff0000", "#80FF0000")] {
            let input = editor.read_with(window, |editor, _| {
                editor
                    .fields
                    .iter()
                    .find_map(|field| match &field.state {
                        controls::FieldState::Color(color) => Some(color.input.clone()),
                        _ => None,
                    })
                    .expect("the color field")
            });
            input.update_in(window, |state, window, cx| {
                state.set_value(typed.to_owned(), window, cx)
            });
            editor.update_in(window, |editor, window, cx| {
                editor.commit_color_text("tint", window, cx)
            });
            let sent = change_values(&queue);
            assert_eq!(sent.len(), 1, "{typed}: {sent:?}");
            assert_eq!(sent[0].1["value"], sent_as);
        }
        // Something that is no color goes back to the stored value and sends nothing.
        let input = editor.read_with(window, |editor, _| {
            editor
                .fields
                .iter()
                .find_map(|field| match &field.state {
                    controls::FieldState::Color(color) => Some(color.input.clone()),
                    _ => None,
                })
                .expect("the color field")
        });
        input.update_in(window, |state, window, cx| {
            state.set_value("#12".to_owned(), window, cx)
        });
        editor.update_in(window, |editor, window, cx| {
            editor.commit_color_text("tint", window, cx)
        });
        assert!(requests(&queue).is_empty());
        assert_eq!(
            input.read_with(window, |state, _| state.value().to_string()),
            "#80FF0000"
        );
    }

    #[gpui_kit::test]
    fn a_filedropdown_without_files_shows_an_empty_select_and_one_with_files_lists_them(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        editor.read_with(window, |editor, _| {
            let file = editor
                .fields
                .iter()
                .find_map(|field| match &field.state {
                    controls::FieldState::File(file) => Some(file),
                    _ => None,
                })
                .expect("the file field");
            assert!(file.files.is_empty(), "the fixture lists no file: an empty select");
        });

        let document = ALL_CONTROLS.replace(
            r#""filter": "*.png|*.jpg""#,
            r#""filter": "*.png|*.jpg", "files": ["a.png", "b.jpg"]"#,
        );
        editor.update_in(window, |editor, window, cx| editor.show("typed", "Typed", window, cx));
        answer(&editor, "typed", 3, &document, window);
        window.run_until_parked();
        let _ = requests(&queue);
        editor.read_with(window, |editor, _| {
            let listed = editor.fields.iter().find_map(|field| match &field.state {
                controls::FieldState::File(file) => Some(file.files.clone()),
                _ => None,
            });
            assert_eq!(listed, Some(vec!["a.png".to_owned(), "b.jpg".to_owned()]));
        });
        editor.update_in(window, |editor, _, cx| {
            editor.on_file("picture", "b.jpg".to_owned(), cx)
        });
        let sent = change_values(&queue);
        assert_eq!(
            (sent[0].0.as_str(), &sent[0].1["value"]),
            ("picture", &serde_json::json!("b.jpg"))
        );
    }

    #[test]
    fn a_number_is_clamped_rounded_and_an_empty_text_reverts() {
        use controls::{commit_number, format_number};
        assert_eq!(commit_number("7.456", 0.0, 5.0, 2), Some(5.0));
        assert_eq!(commit_number("2.456", 0.0, 5.0, 2), Some(2.46));
        assert_eq!(commit_number("-3", 0.0, 5.0, 2), Some(0.0));
        assert_eq!(commit_number(" 1,5 ", 0.0, 5.0, 1), Some(1.5), "a decimal comma");
        assert_eq!(commit_number("", 0.0, 5.0, 2), None);
        assert_eq!(commit_number("-", 0.0, 5.0, 2), None);
        assert_eq!(commit_number("1e999", 0.0, 5.0, 2), None, "infinite");
        assert_eq!(format_number(5.0, 2), "5.00");
        assert_eq!(format_number(3.0, 0), "3");
    }

    #[test]
    fn a_color_text_is_aarrggbb_or_rrggbb_and_is_shown_as_aarrggbb() {
        use controls::{color_text, palette, parse_color};
        assert_eq!(parse_color("#80FF0000"), Some([0x80, 0xFF, 0, 0]));
        assert_eq!(parse_color("#336699"), Some([0xFF, 0x33, 0x66, 0x99]));
        assert_eq!(parse_color("#ff00aa"), Some([0xFF, 0xFF, 0x00, 0xAA]));
        for bad in ["", "#", "red", "336699", "#12345", "#GG0000", "#ÇÇÇÇÇÇ", "#1234567890"] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
        assert_eq!(color_text([0x80, 0xFF, 0, 0x0A]), "#80FF000A");
        let colors = palette();
        assert_eq!(colors.len(), 48);
        assert!(colors.iter().all(|color| parse_color(color).is_some()));
    }

    #[test]
    fn escape_closes_a_popup_first_then_the_window_when_no_field_has_the_focus() {
        use controls::{EscapeAction, escape_action};
        assert_eq!(escape_action(true, true), EscapeAction::ClosePopup);
        assert_eq!(escape_action(true, false), EscapeAction::ClosePopup);
        assert_eq!(escape_action(false, true), EscapeAction::Nothing);
        assert_eq!(escape_action(false, false), EscapeAction::CloseWindow);
    }

    #[gpui_kit::test]
    fn a_failed_document_and_an_unreadable_one_show_their_message(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (link, _queue) = ServiceLink::recording();
        let (editor, window) =
            cx.add_window_view(move |window, cx| PropertiesEditor::new("calls", "Calls", link, window, cx));

        editor.update_in(window, |editor, window, cx| {
            editor.on_event(
                PortalEvent::PropertiesFailed {
                    folder: "calls".to_owned(),
                    reason: PropertiesFailure::NoProperties,
                },
                window,
                cx,
            );
        });
        editor.read_with(window, |editor, _| {
            assert_eq!(editor.content, Content::Failed(PropertiesFailure::NoProperties));
        });
        window.run_until_parked();
        answer(&editor, "calls", 2, "{ not json", window);
        editor.read_with(window, |editor, _| {
            assert_eq!(editor.content, Content::Failed(PropertiesFailure::Unreadable));
        });
        window.run_until_parked();
    }

    /// The fixture with a file list on its filedropdown, as the service serves it.
    fn with_files() -> String {
        ALL_CONTROLS.replace(
            r#""filter": "*.png|*.jpg""#,
            r#""filter": "*.png|*.jpg", "files": ["a.png", "b.jpg"]"#,
        )
    }

    fn has_dialog(window: &mut VisualTestContext) -> bool {
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    #[gpui_kit::test]
    fn restore_default_sends_at_once_with_no_question_and_the_controls_stay_until_the_document_returns(
        cx: &mut TestAppContext,
    ) {
        let (editor, window, queue) = all_controls_editor(cx, None);

        editor.update_in(window, |editor, _, cx| editor.restore_defaults(cx));

        assert_eq!(
            requests(&queue),
            [PortalRequest::RestoreProperties {
                folder: "typed".to_owned()
            }]
        );
        assert!(!has_dialog(window), "Restore Default asks nothing");
        editor.read_with(window, |editor, _| assert_eq!(editor.content, Content::Ready));
        answer(&editor, "typed", 2, ALL_CONTROLS, window);
        window.run_until_parked();
        editor.read_with(window, |editor, _| assert_eq!(editor.content, Content::Ready));
    }

    #[gpui_kit::test]
    fn refresh_interface_asks_again_keeps_the_controls_and_the_scroll_position(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        let offset = point(px(0.), px(-40.));
        // The whole round trip runs inside one update: the test window has too little content to scroll, and a drawn
        // frame between the steps would clamp the offset to zero.
        editor.update_in(window, |editor, window, cx| {
            editor.scroll.set_offset(offset);
            editor.refresh_interface(cx);
            assert_eq!(
                editor.content,
                Content::Ready,
                "the controls stay while the answer is on its way"
            );
            editor.on_event(PortalEvent::Properties(view("typed", 2)), window, cx);
            editor.on_event(
                PortalEvent::PropertiesBlob {
                    id: 2,
                    seq: 0,
                    total: 1,
                    bytes: ALL_CONTROLS.as_bytes().to_vec(),
                },
                window,
                cx,
            );
            assert_eq!(editor.content, Content::Ready);
            assert_eq!(editor.scroll.offset(), offset, "the scroll position holds");
        });
        assert_eq!(
            requests(&queue),
            [PortalRequest::OpenProperties {
                folder: "typed".to_owned()
            }]
        );
    }

    #[gpui_kit::test]
    fn delete_copy_asks_first_and_sends_only_after_the_confirm_then_shows_the_skeleton(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);

        editor.update_in(window, |editor, window, cx| editor.ask_delete_copy(window, cx));
        window.run_until_parked();
        assert!(has_dialog(window), "the confirmation is open");
        assert!(requests(&queue).is_empty(), "nothing is sent before the confirm");
        editor.read_with(window, |editor, _| assert_eq!(editor.content, Content::Ready));

        editor.update_in(window, |editor, _, cx| editor.delete_copy(cx));

        assert_eq!(
            requests(&queue),
            [PortalRequest::DeletePropertyCopy {
                folder: "typed".to_owned()
            }]
        );
        editor.read_with(window, |editor, _| {
            assert_eq!(editor.content, Content::Loading, "the Skeleton shows");
            assert!(!editor.actions_enabled(), "the header buttons wait");
        });
        answer(&editor, "typed", 3, ALL_CONTROLS, window);
        window.run_until_parked();
        editor.read_with(window, |editor, _| assert_eq!(editor.content, Content::Ready));
    }

    #[gpui_kit::test]
    fn the_header_actions_do_nothing_while_the_document_is_on_its_way(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (editor, window) = rooted_editor(cx, link);
        let _ = requests(&queue);

        editor.update_in(window, |editor, window, cx| {
            editor.restore_defaults(cx);
            editor.refresh_interface(cx);
            editor.ask_delete_copy(window, cx);
        });
        window.run_until_parked();

        assert!(requests(&queue).is_empty());
        assert!(!has_dialog(window));
    }

    #[gpui_kit::test]
    fn the_folder_button_opens_the_picker_and_sends_the_chosen_path_and_a_cancelled_picker_sends_nothing(
        cx: &mut TestAppContext,
    ) {
        let (editor, window, queue) = all_controls_editor(cx, None);

        editor.update_in(window, |editor, window, cx| editor.pick_file("picture", window, cx));
        assert!(window.did_prompt_for_paths(), "the native picker was asked for");
        window.simulate_path_prompt_response(|_| None);
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "cancelled");

        editor.update_in(window, |editor, window, cx| editor.pick_file("picture", window, cx));
        window.simulate_path_prompt_response(|options| {
            assert!(options.files && !options.directories && !options.multiple);
            Some(vec![std::path::PathBuf::from("C:\\Pictures\\sky.png")])
        });
        window.run_until_parked();

        assert_eq!(
            requests(&queue),
            [PortalRequest::AddPropertyFile {
                folder: "typed".to_owned(),
                key: "picture".to_owned(),
                path: "C:\\Pictures\\sky.png".to_owned(),
            }]
        );
        editor.update_in(window, |editor, window, cx| editor.pick_file("amount", window, cx));
        assert!(!window.did_prompt_for_paths(), "a slider has no picker");
    }

    #[gpui_kit::test]
    fn the_trash_button_needs_a_selected_file_asks_first_and_sends_after_delete_file(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        editor.update_in(window, |editor, window, cx| {
            editor.ask_delete_file("picture", window, cx)
        });
        window.run_until_parked();
        assert!(!has_dialog(window), "no listed file, no question");

        editor.update_in(window, |editor, window, cx| editor.show("typed", "Typed", window, cx));
        answer(&editor, "typed", 4, &with_files(), window);
        window.run_until_parked();
        let _ = requests(&queue);
        editor.read_with(window, |editor, _| {
            assert_eq!(editor.selected_file("picture").as_deref(), Some("a.png"));
        });

        editor.update_in(window, |editor, window, cx| {
            editor.ask_delete_file("picture", window, cx)
        });
        window.run_until_parked();
        assert!(has_dialog(window), "Delete File asks first");
        assert!(requests(&queue).is_empty());

        editor.update_in(window, |editor, _, cx| editor.delete_file("picture", "a.png", cx));
        assert_eq!(
            requests(&queue),
            [PortalRequest::DeletePropertyFile {
                folder: "typed".to_owned(),
                key: "picture".to_owned(),
                file: "a.png".to_owned(),
            }]
        );
    }

    #[gpui_kit::test]
    fn a_failed_file_action_opens_its_legacy_dialog_and_a_successful_one_none(cx: &mut TestAppContext) {
        let (editor, window, _queue) = all_controls_editor(cx, None);
        for outcome in [PropertyFileOutcome::Added, PropertyFileOutcome::Deleted] {
            editor.update_in(window, |editor, window, cx| {
                editor.on_event(
                    PortalEvent::PropertyFileResult {
                        folder: "typed".to_owned(),
                        key: "picture".to_owned(),
                        outcome,
                    },
                    window,
                    cx,
                );
            });
            window.run_until_parked();
            assert!(!has_dialog(window), "{outcome:?}");
        }

        editor.update_in(window, |editor, window, cx| {
            editor.on_event(
                PortalEvent::PropertyFileResult {
                    folder: "typed".to_owned(),
                    key: "picture".to_owned(),
                    outcome: PropertyFileOutcome::InUse,
                },
                window,
                cx,
            );
        });
        window.run_until_parked();
        assert!(has_dialog(window), "File in Use");
    }

    #[test]
    fn the_file_dialogs_use_the_legacy_texts() {
        assert_eq!(
            controls::file_dialog_keys(PropertyFileOutcome::InUse),
            Some([
                "Property.FileDropDown.Lock.Title",
                "Property.FileDropDown.Lock.Message",
                "Property.FileDropDown.Lock.Close"
            ])
        );
        let access = controls::file_dialog_keys(PropertyFileOutcome::AccessDenied).expect("access dialog");
        assert_eq!(
            access.map(|key| crate::i18n::tr(key).to_string()),
            [
                "Access Warning",
                "You do not have permission to access the selected file.",
                "Got It"
            ]
        );
        assert_eq!(
            crate::i18n::tr("Property.FileDropDown.Lock.Title").to_string(),
            "File in Use"
        );
        assert!(controls::file_dialog_keys(PropertyFileOutcome::Added).is_none());
    }

    #[gpui_kit::test]
    fn a_close_request_removes_the_editor_window_through_gpui(cx: &mut TestAppContext) {
        // The X button, Alt+F4 and the taskbar ask the window to close. Were the OS to destroy it, gpui-pre-windows
        // could no longer revoke its drop target and the renderer and atlas would stay in memory (docs/GPUI.md).
        let (editor, window, queue) = all_controls_editor(cx, None);
        drop(editor);

        assert!(!window.simulate_close(), "the OS must not destroy the window");
        window.executor().advance_clock(HIDDEN_BEFORE_CLOSE);
        window.run_until_parked();

        assert!(window.windows().is_empty(), "GPUI removed the window");
        let sent = requests(&queue);
        assert!(sent.contains(&PortalRequest::EditorClosed), "{sent:?}");
    }

    #[gpui_kit::test]
    fn escape_closes_the_editor_window_the_same_way(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        drop(editor);

        window.simulate_keystrokes("escape");
        // Hidden first and removed afterwards (close.rs): an immediate removal logs "window not found" on Windows.
        assert_eq!(
            window.windows().len(),
            1,
            "not removed while it may still be the active window"
        );
        window.executor().advance_clock(HIDDEN_BEFORE_CLOSE);
        window.run_until_parked();

        assert!(window.windows().is_empty(), "GPUI removed the window");
        let sent = requests(&queue);
        assert!(sent.contains(&PortalRequest::EditorClosed), "{sent:?}");
    }

    #[gpui_kit::test]
    fn closing_the_editor_window_sends_editor_closed(cx: &mut TestAppContext) {
        let (editor, window, queue) = all_controls_editor(cx, None);
        drop(editor);

        window.update(|window, _| window.remove_window());
        window.run_until_parked();

        let sent = requests(&queue);
        assert!(sent.contains(&PortalRequest::EditorClosed), "{sent:?}");
        assert!(
            sent.contains(&PortalRequest::CloseProperties {
                folder: "typed".to_owned()
            }),
            "{sent:?}"
        );
    }
}

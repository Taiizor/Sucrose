//! The Wallpaper Cycling dialog (SVC-01, UI-SPEC "Wallpaper Cycling dialog (Round D)", E13, D-20, D-21): the switch, the time
//! interval with its "= {human}" line, the transition mode, the several-screens choice and the cycle list with Reset Cycle List,
//! and a status line while cycling is on. The dialog changes nothing itself (D-11, D-32): every control sends a
//! [`SettingChange`] and shows only what the service broadcast; a rejected change puts the broadcast value back.
//!
//! What the dialog says is plain functions of the broadcast values ([`human_time`], [`status`], [`monitors_hint`]), so every rule
//! is tested without a window; [`CyclingDialog`] draws them. Times are written as numbers with unit keys ("1 h 30 min"), so no
//! language needs a plural rule (UI-SPEC "Numbers, dates, plurals", planner confirmation 3).

use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::Button,
    input::{Input, InputEvent},
    skeleton::Skeleton,
    switch::Switch,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::settings::{CycleMonitorType, DisplayScreenType, RuleCondition, TransitionCycleType};
use sucrose_ipc::portal::{CyclingView, DisplayView, PortalRequest, PortalSettings, RuntimeState, SettingChange};

use super::{DIALOG_WIDTH, body, close_footer, display::target_index};
use crate::{
    i18n::{composed_line, tr, tr_plain, tr_with},
    ipc::ServiceLink,
    settings::{
        performance::rule_keys,
        row::{
            Choice, ChoiceSelect, ControlState, NUMBER_WIDTH, NumberField, SELECT_WIDTH, choice_select, control_state,
            on_choice, select_box, set_choices, show_choice,
        },
    },
    theme::{self, Mirror as _, text_tooltip},
};

/// The least and the most seconds between two wallpapers (the service clamps the same way).
pub const TIME_RANGE: (u32, u32) = (10, 99_999);

/// What the dialog shows of the broadcast settings: the cycling values and the placement, which decides whether the screens
/// choice has any meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    active: bool,
    time: u32,
    mode: TransitionCycleType,
    monitors: CycleMonitorType,
    skipped: usize,
    placement: DisplayScreenType,
    target: String,
}

impl Shown {
    fn from_portal(settings: &PortalSettings) -> Self {
        Self {
            active: settings.cycling_active,
            time: settings.cycling_time,
            mode: settings.cycling_mode,
            monitors: settings.cycling_monitors,
            skipped: settings.cycling_exclusion.len(),
            placement: settings.display_screen_type,
            target: settings.screen_device.clone(),
        }
    }
}

/// An interval as numbers with units: the hours, minutes and seconds that are not zero ("30 min", "1 h 30 min", "45 s"). The
/// units are the keys `Portal.WallpaperCycling.Unit.*`; no plural rule is needed in any language.
pub fn human_time(seconds: u32) -> String {
    let parts = [
        (seconds / 3600, "Portal.WallpaperCycling.Unit.Hours"),
        (seconds % 3600 / 60, "Portal.WallpaperCycling.Unit.Minutes"),
        (seconds % 60, "Portal.WallpaperCycling.Unit.Seconds"),
    ];
    let mut text: Vec<String> = parts
        .iter()
        .filter(|(value, _)| *value > 0)
        .map(|(value, unit)| format!("{value} {}", tr_plain(unit)))
        .collect();
    if text.is_empty() {
        text.push(format!("0 {}", tr_plain("Portal.WallpaperCycling.Unit.Seconds")));
    }
    text.join(" ")
}

/// The muted line under the interval field: "= 1 h 30 min". One run in Arabic and Hebrew, so the sign stays before the number.
pub fn interval_line(seconds: u32) -> String {
    composed_line(&format!("= {}", human_time(seconds)))
}

/// The whole seconds left of a countdown that had `next_in_ms` when the view arrived and `elapsed` since, rounded up so the line
/// never reads "0 s" before the change happened and never goes below zero.
pub fn remaining_seconds(next_in_ms: u32, elapsed: Duration) -> u32 {
    let passed = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    let left = u64::from(next_in_ms).saturating_sub(passed);
    u32::try_from(left.div_ceil(1000)).unwrap_or(u32::MAX)
}

/// The status line at the top of the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The next change comes in this many seconds.
    Next(u32),
    /// A performance rule holds the wallpaper, and with it the clock.
    Paused(RuleCondition),
    /// Fewer than two themes can be cycled.
    Few,
}

/// The status line for what the service said: nothing while cycling is off or the service has said nothing yet. A held clock says
/// why it stands before anything else; too few themes says what to do instead of a countdown that leads nowhere.
pub fn status(active: bool, view: &CyclingView, elapsed: Duration) -> Option<Status> {
    if !active {
        return None;
    }
    if let Some(condition) = view.paused_by {
        return Some(Status::Paused(condition));
    }
    if view.too_few {
        return Some(Status::Few);
    }
    view.next_in_ms
        .map(|next| Status::Next(remaining_seconds(next, elapsed)))
}

impl Status {
    /// The localized line.
    pub fn text(self) -> SharedString {
        match self {
            Self::Next(seconds) => tr_with("Portal.WallpaperCycling.Status.Next", &[("time", &human_time(seconds))]),
            Self::Paused(condition) => tr_with(
                "Portal.WallpaperCycling.Status.Paused",
                &[("condition", &tr_plain(rule_keys(condition).0))],
            ),
            Self::Few => tr("Portal.WallpaperCycling.Status.Few"),
        }
    }
}

/// The name of a monitor as Display Preferences shows it: its number and device name.
fn monitor_name(display: &DisplayView) -> SharedString {
    tr_with(
        "Portal.DisplayPreferences.Monitor",
        &[
            ("number", &display.number.to_string()),
            ("device", &display.device_name),
        ],
    )
}

/// The hint under the screens select for the chosen value: one connected screen says all three choices are the same; Only the target
/// monitor names the target; All monitors says they switch together; Each monitor in its own order needs no hint. `runtime` is what
/// the service reported about the monitors, none before its first report (then the dialog does not claim one screen).
pub fn monitors_hint(
    choice: CycleMonitorType,
    runtime: Option<&RuntimeState>,
    target_device: &str,
) -> Option<SharedString> {
    let connected: Vec<&DisplayView> = runtime
        .map(|runtime| runtime.displays.iter().filter(|display| display.connected).collect())
        .unwrap_or_default();
    if runtime.is_some() && connected.len() == 1 {
        return Some(tr("Portal.WallpaperCycling.Monitors.HintOne"));
    }
    match choice {
        CycleMonitorType::Own => None,
        CycleMonitorType::Same => Some(tr("Portal.WallpaperCycling.Monitors.HintSame")),
        CycleMonitorType::Target => {
            let target = target_index(&connected, target_device).and_then(|index| connected.get(index))?;
            Some(tr_with(
                "Portal.WallpaperCycling.Monitors.HintTarget",
                &[("monitor", &monitor_name(target))],
            ))
        }
    }
}

/// The options of the transition select.
fn mode_choices() -> Vec<Choice<TransitionCycleType>> {
    vec![
        Choice::new(
            TransitionCycleType::Random,
            tr("Portal.Enum.TransitionCycleType.Random"),
        ),
        Choice::new(
            TransitionCycleType::Sequential,
            tr("Portal.Enum.TransitionCycleType.Sequential"),
        ),
    ]
}

/// The options of the several-screens select.
fn monitor_choices() -> Vec<Choice<CycleMonitorType>> {
    vec![
        Choice::new(CycleMonitorType::Own, tr("Portal.WallpaperCycling.Monitors.Own")),
        Choice::new(CycleMonitorType::Same, tr("Portal.WallpaperCycling.Monitors.Same")),
        Choice::new(CycleMonitorType::Target, tr("Portal.WallpaperCycling.Monitors.Target")),
    ]
}

/// Held by the open dialog: when it is dropped the dialog is gone, however it was closed.
struct CloseGuard;

/// The dialog's state: what the service broadcast and the controls that show it.
pub struct CyclingDialog {
    /// Sends the changes.
    link: ServiceLink,
    /// Whether the service is connected: the controls refuse input while it is not.
    connected: bool,
    /// The broadcast settings; none before the Welcome.
    shown: Option<Shown>,
    /// What the service reported about the monitors.
    runtime: Option<RuntimeState>,
    /// Where cycling is, and when that arrived (the countdown counts from there).
    view: CyclingView,
    view_at: Instant,
    /// The time interval field.
    interval: NumberField,
    /// The transition mode select.
    mode: ChoiceSelect<TransitionCycleType>,
    /// The several-screens select.
    monitors: ChoiceSelect<CycleMonitorType>,
    /// Whether the dialog is open.
    open: bool,
    /// The one-second tick of the countdown; only while the dialog is open.
    ticker: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl CyclingDialog {
    /// A dialog that shows the loading state until the service reports.
    pub fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let interval = NumberField::new(TIME_RANGE.0, TIME_RANGE.1, window, cx);
        let mode = choice_select(mode_choices(), None, window, cx);
        let monitors = choice_select(monitor_choices(), None, window, cx);
        let subscriptions = vec![
            // Enter and leaving the field commit what was typed (UI-SPEC: not per keystroke).
            cx.subscribe_in(&interval.state, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_interval(window, cx);
                }
            }),
            on_choice(&mode, window, cx, |this, value, _, _| {
                if this.shown.as_ref().is_some_and(|shown| shown.mode != value) {
                    this.send(SettingChange::CyclingMode(value));
                }
            }),
            on_choice(&monitors, window, cx, |this, value, _, _| {
                if this.shown.as_ref().is_some_and(|shown| shown.monitors != value) {
                    this.send(SettingChange::CyclingMonitors(value));
                }
            }),
        ];
        Self {
            link,
            connected: false,
            shown: None,
            runtime: None,
            view: CyclingView::default(),
            view_at: Instant::now(),
            interval,
            mode,
            monitors,
            open: false,
            ticker: None,
            _subscriptions: subscriptions,
        }
    }

    /// The Welcome of the service: the settings and what the monitors show.
    pub fn load(
        &mut self,
        settings: &PortalSettings,
        runtime: &RuntimeState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.runtime = Some(runtime.clone());
        self.show(settings, window, cx);
    }

    /// The service's link came up or went down.
    pub fn set_connected(&mut self, connected: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.connected == connected {
            return;
        }
        self.connected = connected;
        if !connected && let Some(shown) = &self.shown {
            // The field returns to the broadcast value: what was typed while the service was away is not a change.
            self.interval.show(shown.time, window, cx);
        }
        cx.notify();
    }

    /// What the monitors show changed.
    pub fn set_runtime(&mut self, runtime: RuntimeState, cx: &mut Context<Self>) {
        self.runtime = Some(runtime);
        cx.notify();
    }

    /// Where cycling is, from the service: the countdown restarts from this moment.
    pub fn set_view(&mut self, view: CyclingView, cx: &mut Context<Self>) {
        self.view = view;
        self.view_at = Instant::now();
        cx.notify();
    }

    /// The service applied a setting, or refused one (then `settings` still holds the broadcast value and the control that sent it
    /// shows it again). Only the cycling settings and the placement are the dialog's.
    pub fn on_setting(
        &mut self,
        settings: &PortalSettings,
        change: &SettingChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            change,
            SettingChange::CyclingActive(_)
                | SettingChange::CyclingTime(_)
                | SettingChange::CyclingMode(_)
                | SettingChange::CyclingMonitors(_)
                | SettingChange::CyclingExclude { .. }
                | SettingChange::CyclingResetList
                | SettingChange::DisplayScreenType(_)
                | SettingChange::ScreenDevice(_)
        ) {
            self.show(settings, window, cx);
        }
    }

    /// The language changed: the options of the selects are in the new language.
    pub fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        set_choices(&self.mode, mode_choices(), window, cx);
        set_choices(&self.monitors, monitor_choices(), window, cx);
        cx.notify();
    }

    /// Shows the broadcast values in every control, without telling anyone.
    fn show(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        let shown = Shown::from_portal(settings);
        self.interval.show(shown.time, window, cx);
        show_choice(&self.mode, &shown.mode, window, cx);
        show_choice(&self.monitors, &shown.monitors, window, cx);
        self.shown = Some(shown);
        cx.notify();
    }

    /// What the controls can do now.
    fn state(&self) -> ControlState {
        control_state(self.shown.is_some(), self.connected)
    }

    /// Sends a change; nothing leaves while the service is away.
    fn send(&self, change: SettingChange) {
        if self.state() == ControlState::Enabled {
            self.link.send(PortalRequest::Change(change));
        }
    }

    /// Commits the interval field: the clamped value is shown and sent when it differs from the broadcast one; an empty field
    /// returns to the broadcast value.
    fn commit_interval(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else { return };
        let previous = shown.time;
        if self.state() != ControlState::Enabled {
            self.interval.show(previous, window, cx);
            return;
        }
        if let Some(value) = self.interval.commit(previous, window, cx) {
            self.send(SettingChange::CyclingTime(value));
        }
    }

    /// Whether the screens choice has a meaning: only with one wallpaper per screen (Span and Duplicate show one theme everywhere).
    fn screens_matter(&self) -> bool {
        self.shown
            .as_ref()
            .is_none_or(|shown| shown.placement == DisplayScreenType::PerDisplay)
    }

    /// The status line now.
    fn status_now(&self) -> Option<Status> {
        let shown = self.shown.as_ref()?;
        status(shown.active, &self.view, self.view_at.elapsed())
    }

    /// The dialog opened: the countdown ticks once a second until it closes.
    fn on_opened(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        self.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this
                    .update(cx, |this, cx| {
                        if matches!(this.status_now(), Some(Status::Next(_))) {
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        }));
    }

    /// The dialog closed: the countdown stops.
    fn on_closed(&mut self) {
        self.open = false;
        self.ticker = None;
    }
}

/// Opens the Wallpaper Cycling dialog over the window (not a second one while it is open). The countdown ticks while it is open.
pub fn open_cycling(dialog: &Entity<CyclingDialog>, window: &mut Window, cx: &mut App) {
    if dialog.read(cx).open {
        return;
    }
    dialog.update(cx, |dialog, cx| dialog.on_opened(cx));
    let guard = watch_close(dialog, cx);
    let content = dialog.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        // The guard lives as long as the dialog's builder does.
        let _ = &guard;
        dialog
            .title(tr("Portal.WallpaperCycling.Title"))
            .w(px(DIALOG_WIDTH))
            .child(content.clone())
            .footer(close_footer(tr("Portal.WallpaperCycling.Close")))
    });
}

/// A guard whose release tells the model that its dialog is gone, however the dialog was closed (Close, Escape, a click outside).
fn watch_close(dialog: &Entity<CyclingDialog>, cx: &mut App) -> Entity<CloseGuard> {
    let dialog = dialog.downgrade();
    cx.new(move |cx| {
        cx.on_release(move |_, cx| {
            dialog.update(cx, |dialog, _| dialog.on_closed()).ok();
        })
        .detach();
        CloseGuard
    })
}

impl Render for CyclingDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state();
        let mut rows: Vec<AnyElement> = Vec::new();
        if let Some(status) = self.status_now() {
            rows.push(status_line(status, cx));
        }
        rows.push(self.active_row(state, cx));
        rows.push(self.interval_row(state, cx));
        rows.push(self.mode_row(state, cx));
        rows.push(self.monitors_row(state, cx));
        rows.push(self.list_row(state, cx));
        body(window, [v_flex().gap_4().children(rows).into_any_element()])
    }
}

/// The status line: the Info icon and a muted text that wraps.
fn status_line(status: Status, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    theme::row()
        .w_full()
        .gap_2()
        .items_start()
        .text_start()
        .debug_selector(|| "cycling-status".to_owned())
        .child(
            div()
                .flex_none()
                .mt_0p5()
                .text_color(muted)
                .child(Icon::new(IconName::Info).small()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(muted)
                .child(status.text()),
        )
        .into_any_element()
}

/// One row of the dialog (UI-SPEC: no border between rows): the title over a muted description at the start edge, the control at
/// the end edge, and the lines that belong under the description. A skeleton stands where the control will be while loading.
fn dialog_row(
    title: SharedString,
    description: Option<SharedString>,
    lines: Vec<AnyElement>,
    control: AnyElement,
    loading: bool,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let texts = v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .text_start()
        .child(div().text_sm().font_semibold().child(title))
        .when_some(description, |column, description| {
            column.child(div().text_xs().text_color(muted).child(description))
        })
        .children(lines);
    let control = if loading {
        Skeleton::new()
            .flex_none()
            .w(px(SELECT_WIDTH))
            .h(px(32.))
            .rounded(px(6.))
            .into_any_element()
    } else {
        div().flex_none().w(px(SELECT_WIDTH)).child(control).into_any_element()
    };
    theme::row()
        .w_full()
        .gap_4()
        .items_center()
        .child(texts)
        .child(control)
        .into_any_element()
}

/// A row whose children sit at the end edge: the right in LTR, the left in RTL.
fn end_row() -> Div {
    gpui_kit::base::LogicalStyledExt::justify_flex_end(theme::row().w_full())
}

/// A muted line under a description.
fn muted_line(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
        .into_any_element()
}

impl CyclingDialog {
    /// Automatic Wallpaper Cycling: the switch.
    fn active_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let title = tr("Portal.WallpaperCycling.Cycling");
        let checked = self.shown.as_ref().is_some_and(|shown| shown.active);
        let switch = Switch::new("cycling-active")
            .checked(checked)
            .disabled(state.disabled())
            .accessibility_label(title.clone())
            .on_click(cx.listener(|this, value: &bool, _, _| this.send(SettingChange::CyclingActive(*value))));
        dialog_row(
            title,
            Some(tr("Portal.WallpaperCycling.Cycling.Description")),
            Vec::new(),
            div()
                .debug_selector(|| "cycling-switch".to_owned())
                .child(switch)
                .into_any_element(),
            state == ControlState::Loading,
            cx,
        )
    }

    /// Time Interval: a number field and, under it, what it comes to in hours, minutes and seconds.
    fn interval_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let time = self.shown.as_ref().map_or(TIME_RANGE.0, |shown| shown.time);
        let muted = cx.theme().muted_foreground;
        let control = v_flex()
            .w_full()
            .gap_1()
            .child(
                end_row().child(
                    div()
                        .w(px(NUMBER_WIDTH))
                        .debug_selector(|| "cycling-interval".to_owned())
                        .child(Input::new(&self.interval.state).disabled(state.disabled())),
                ),
            )
            .child(
                end_row().child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .debug_selector(|| "cycling-human".to_owned())
                        .child(SharedString::from(interval_line(time))),
                ),
            )
            .into_any_element();
        dialog_row(
            tr("Portal.WallpaperCycling.Time"),
            Some(tr("Portal.WallpaperCycling.Time.Description")),
            Vec::new(),
            control,
            state == ControlState::Loading,
            cx,
        )
    }

    /// Transition Mode: Random or Sequential.
    fn mode_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        dialog_row(
            tr("Portal.WallpaperCycling.Transition"),
            Some(tr("Portal.WallpaperCycling.Transition.Description")),
            Vec::new(),
            div()
                .debug_selector(|| "cycling-mode".to_owned())
                .child(select_box(&self.mode, state.disabled()))
                .into_any_element(),
            state == ControlState::Loading,
            cx,
        )
    }

    /// Cycling on Several Screens: the select, the hint of the chosen value, and the reason while it has no meaning.
    fn monitors_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let matters = self.screens_matter();
        let choice = self.shown.as_ref().map(|shown| shown.monitors).unwrap_or_default();
        let target = self
            .shown
            .as_ref()
            .map(|shown| shown.target.clone())
            .unwrap_or_default();
        let hint = if matters {
            monitors_hint(choice, self.runtime.as_ref(), &target)
        } else {
            None
        };
        let select = select_box(&self.monitors, state.disabled() || !matters);
        let control = if matters {
            div()
                .debug_selector(|| "cycling-monitors".to_owned())
                .child(select)
                .into_any_element()
        } else {
            // The select's own value tooltip would hide the reason, so a layer over the select (it is disabled anyway) carries the
            // reason for the whole row control.
            div()
                .relative()
                .debug_selector(|| "cycling-monitors".to_owned())
                .child(select)
                .child(
                    div()
                        .id("cycling-monitors-reason")
                        .absolute()
                        .top_0()
                        .size_full()
                        .occlude()
                        .tooltip(text_tooltip(tr("Portal.WallpaperCycling.Monitors.Disabled"))),
                )
                .into_any_element()
        };
        let lines: Vec<AnyElement> = hint
            .map(|hint| {
                div()
                    .debug_selector(|| "cycling-monitors-hint".to_owned())
                    .child(muted_line(hint, cx))
                    .into_any_element()
            })
            .into_iter()
            .collect();
        dialog_row(
            tr("Portal.WallpaperCycling.Monitors"),
            Some(tr("Portal.WallpaperCycling.Monitors.Description")),
            lines,
            control,
            state == ControlState::Loading,
            cx,
        )
    }

    /// Cycle List: how many themes are skipped and Reset Cycle List.
    fn list_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let skipped = self.shown.as_ref().map_or(0, |shown| shown.skipped);
        let none = skipped == 0;
        let summary = if none {
            tr("Portal.WallpaperCycling.List.None")
        } else {
            tr_with("Portal.WallpaperCycling.List.Count", &[("count", &skipped.to_string())])
        };
        let reset = Button::new("cycling-reset")
            .outline()
            .label(tr("Portal.WallpaperCycling.List.Reset"))
            .disabled(state.disabled() || none)
            .on_click(cx.listener(|this, _: &ClickEvent, _, _| this.send(SettingChange::CyclingResetList)));
        // A disabled button shows no tooltip of its own: the wrapper says why there is nothing to reset.
        let control = div()
            .id("cycling-reset-wrapper")
            .debug_selector(|| "cycling-reset".to_owned())
            .when(none, |wrapper| wrapper.tooltip(text_tooltip(summary.clone())))
            .child(reset);
        dialog_row(
            tr("Portal.WallpaperCycling.List"),
            Some(tr("Portal.WallpaperCycling.List.Description")),
            vec![muted_line(summary, cx)],
            control.into_any_element(),
            state == ControlState::Loading,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc, time::Duration};

    use crossbeam_channel::Receiver;
    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, Modifiers, Render, TestAppContext, VisualTestContext, Window,
        div, px, size,
    };
    use sucrose_core::{
        language::{Language, Source},
        settings::{CycleMonitorType, DisplayScreenType, RuleCondition},
    };
    use sucrose_ipc::portal::{
        CyclingView, DisplayView, PortalRequest, PortalSettings, RuleState, RuntimeState, SettingChange,
    };

    use super::{
        CyclingDialog, Status, TIME_RANGE, human_time, interval_line, monitors_hint, open_cycling, remaining_seconds,
        status,
    };
    use crate::{
        i18n::{self, test_log, tr_plain},
        ipc::ServiceLink,
        settings::{performance::rule_keys, row::commit_number},
    };

    const DISPLAY1: &str = "\\\\.\\DISPLAY1";
    const DISPLAY9: &str = "\\\\.\\DISPLAY9";

    fn monitor(device: &str, number: u8, connected: bool) -> DisplayView {
        DisplayView {
            monitor_id: format!("id-{number}"),
            device_name: device.to_owned(),
            number,
            rect: [0, 0, 1920, 1080],
            primary: number == 1,
            connected,
            theme: None,
            running: false,
            engine: None,
        }
    }

    fn runtime(displays: Vec<DisplayView>) -> RuntimeState {
        RuntimeState {
            selected: None,
            running: false,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: false,
            running_engines: Vec::new(),
            displays,
        }
    }

    fn two() -> RuntimeState {
        runtime(vec![monitor(DISPLAY1, 1, true), monitor(DISPLAY9, 9, true)])
    }

    fn settings(active: bool, skipped: usize) -> PortalSettings {
        PortalSettings {
            cycling_active: active,
            cycling_time: 1800,
            cycling_exclusion: (0..skipped).map(|index| format!("folder-{index}")).collect(),
            screen_device: DISPLAY9.to_owned(),
            ..PortalSettings::default()
        }
    }

    /// A view with nothing in it; the dialog opens over it.
    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    /// A window in the language of `code` with the dialog open over it, fed with `settings` and `state`, the service connected.
    fn open_window<'a>(
        cx: &'a mut TestAppContext,
        code: &str,
        settings: &PortalSettings,
        state: &RuntimeState,
    ) -> (
        Entity<CyclingDialog>,
        &'a mut VisualTestContext,
        Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (link, requests) = ServiceLink::recording();
        let slot: Rc<RefCell<Option<Entity<CyclingDialog>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let dialog = cx.new(|cx| CyclingDialog::new(link, window, cx));
            *handed.borrow_mut() = Some(dialog);
            let blank = cx.new(|_| Blank);
            Root::new(blank, window, cx)
        });
        let dialog = slot.borrow().clone().expect("the dialog was built with the window");
        window.simulate_resize(size(px(1000.), px(1300.)));
        dialog.update_in(window, |dialog, window, cx| {
            dialog.set_connected(true, window, cx);
            dialog.load(settings, state, window, cx);
        });
        window.update(|window, cx| open_cycling(&dialog, window, cx));
        window.run_until_parked();
        window.update(|window, _| window.refresh());
        window.run_until_parked();
        (dialog, window, requests)
    }

    fn sent(requests: &Receiver<PortalRequest>) -> Vec<SettingChange> {
        requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::Change(change) => Some(change),
                _ => None,
            })
            .collect()
    }

    fn click(window: &mut VisualTestContext, selector: &'static str) {
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element tagged {selector}"));
        window.simulate_click(bounds.center(), Modifiers::none());
        window.run_until_parked();
    }

    /// What the tooltip of the element tagged `selector` says after the pointer rests on it.
    fn tooltips_of(window: &mut VisualTestContext, selector: &'static str) -> Vec<String> {
        let at = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element tagged {selector}"))
            .center();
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
    fn cycling_dialog_interval_clamps_and_shows_the_human_time(cx: &mut TestAppContext) {
        let (dialog, window, requests) = open_window(cx, "EN", &settings(true, 0), &two());
        let field = dialog.read_with(window, |dialog, _| dialog.interval.state.clone());
        let commit = |window: &mut VisualTestContext| {
            dialog.update_in(window, |dialog, window, cx| dialog.commit_interval(window, cx));
        };
        let shown = |window: &mut VisualTestContext| field.read_with(window, |state, _| state.value().to_string());
        assert_eq!(shown(window), "1800", "the field shows the broadcast value");

        field.update_in(window, |state, window, cx| state.set_value("5", window, cx));
        commit(window);
        assert_eq!(
            sent(&requests),
            [SettingChange::CyclingTime(TIME_RANGE.0)],
            "5 becomes 10"
        );
        assert_eq!(shown(window), "10");

        // The box takes at most five digits, so a longer number is clamped by the rule itself.
        assert_eq!(commit_number("100000", TIME_RANGE.0, TIME_RANGE.1, 1800), TIME_RANGE.1);
        field.update_in(window, |state, window, cx| state.set_value("99999", window, cx));
        commit(window);
        assert_eq!(
            sent(&requests),
            [SettingChange::CyclingTime(TIME_RANGE.1)],
            "99999 is the most"
        );
        assert_eq!(shown(window), "99999");

        // An empty commit reverts to the broadcast value and sends nothing.
        field.update_in(window, |state, window, cx| state.set_value("", window, cx));
        commit(window);
        assert!(sent(&requests).is_empty());
        assert_eq!(shown(window), "1800");

        // The broadcast value typed again is no change.
        field.update_in(window, |state, window, cx| state.set_value("1800", window, cx));
        commit(window);
        assert!(sent(&requests).is_empty());

        // The line under the field: numbers with units, the parts that are not zero.
        assert_eq!(interval_line(1800), "= 30 min");
        assert_eq!(human_time(5400), "1 h 30 min");
        assert_eq!(human_time(45), "45 s");
        assert_eq!(human_time(3600), "1 h");
        assert_eq!(human_time(99_999), "27 h 46 min 39 s");
        assert!(
            window.debug_bounds("cycling-human").is_some(),
            "the dialog draws the line"
        );
    }

    #[gpui_kit::test]
    fn cycling_dialog_screens_row_hints_and_is_disabled_in_span_and_duplicate(cx: &mut TestAppContext) {
        // The hints are the chosen value's: Own has none, Same and Target have theirs, one screen overrides them all.
        let state = two();
        assert_eq!(monitors_hint(CycleMonitorType::Own, Some(&state), DISPLAY9), None);
        assert_eq!(
            monitors_hint(CycleMonitorType::Same, Some(&state), DISPLAY9).as_deref(),
            Some("Every screen switches to the same theme at the same time.")
        );
        let target = monitors_hint(CycleMonitorType::Target, Some(&state), DISPLAY9).expect("the target hint");
        assert!(
            target.starts_with("Only Monitor 9")
                && target.ends_with(" changes. Choose another target in Display Preferences."),
            "{target}"
        );
        let one = runtime(vec![monitor(DISPLAY1, 1, true), monitor(DISPLAY9, 9, false)]);
        for choice in [CycleMonitorType::Own, CycleMonitorType::Same, CycleMonitorType::Target] {
            assert_eq!(
                monitors_hint(choice, Some(&one), DISPLAY1).as_deref(),
                Some("You have one screen, so all three choices behave the same.")
            );
        }
        assert_eq!(
            monitors_hint(CycleMonitorType::Own, None, DISPLAY1),
            None,
            "before the first report nothing claims one screen"
        );

        // Per screen: the select works and the Target hint is drawn.
        let mut per_screen = settings(true, 0);
        per_screen.cycling_monitors = CycleMonitorType::Target;
        let (dialog, window, requests) = open_window(cx, "EN", &per_screen, &two());
        assert!(
            window.debug_bounds("cycling-monitors-hint").is_some(),
            "the hint of the chosen value"
        );
        assert!(
            tooltips_of(window, "cycling-monitors")
                .iter()
                .all(|tip| !tip.starts_with("Expand Across")),
            "a working select has no reason tooltip"
        );
        // A choice in the select sends the change and the select keeps showing the broadcast value until the service says so.
        let select = dialog.read_with(window, |dialog, _| dialog.monitors.clone());
        select.update_in(window, |state, window, cx| {
            state.set_selected_value(&CycleMonitorType::Same, window, cx);
            cx.emit(gpui_kit::component::select::SelectEvent::Confirm(Some(
                CycleMonitorType::Same,
            )));
        });
        window.run_until_parked();
        assert_eq!(
            sent(&requests),
            [SettingChange::CyclingMonitors(CycleMonitorType::Same)]
        );

        // Span and Duplicate: the select is disabled, the row says why, and no hint is drawn.
        for placement in [DisplayScreenType::SpanAcross, DisplayScreenType::SameDuplicate] {
            let mut one_wallpaper = settings(true, 0);
            one_wallpaper.display_screen_type = placement;
            one_wallpaper.cycling_monitors = CycleMonitorType::Target;
            let (_dialog, window, _requests) = open_window(cx, "EN", &one_wallpaper, &two());
            assert!(
                window.debug_bounds("cycling-monitors-hint").is_none(),
                "{placement:?}: a hint for a choice that has no meaning"
            );
            let tips = tooltips_of(window, "cycling-monitors");
            assert!(
                tips.iter().any(|tip| tip.starts_with(
                    "Expand Across Screens and Duplicate Same Wallpaper show one wallpaper on every screen"
                )),
                "{placement:?}: {tips:?}"
            );
        }
    }

    #[test]
    fn cycling_dialog_status_line_says_next_change_paused_or_too_few() {
        let running = CyclingView {
            next_in_ms: Some(90_000),
            ..CyclingView::default()
        };
        // Cycling off: no line, whatever the service said.
        assert_eq!(status(false, &running, Duration::ZERO), None);
        // On, nothing said yet: no line.
        assert_eq!(status(true, &CyclingView::default(), Duration::ZERO), None);
        // The countdown counts from the moment the view arrived and rounds up.
        assert_eq!(status(true, &running, Duration::ZERO), Some(Status::Next(90)));
        assert_eq!(status(true, &running, Duration::from_secs(30)), Some(Status::Next(60)));
        assert_eq!(
            status(true, &running, Duration::from_millis(30_001)),
            Some(Status::Next(60))
        );
        assert_eq!(status(true, &running, Duration::from_secs(95)), Some(Status::Next(0)));
        assert_eq!(remaining_seconds(1, Duration::ZERO), 1);
        assert_eq!(Status::Next(90).text(), "Next change in 1 min 30 s.");
        // A held clock says why it stands, also with a time left.
        let held = CyclingView {
            paused_by: Some(RuleCondition::Processor),
            ..running
        };
        let paused = status(true, &held, Duration::ZERO);
        assert_eq!(paused, Some(Status::Paused(RuleCondition::Processor)));
        let condition = tr_plain(rule_keys(RuleCondition::Processor).0);
        assert_eq!(
            paused.expect("a line").text(),
            format!("Paused while {condition}. Cycling continues when it recovers.")
        );
        // Too few themes asks for another one instead of counting down.
        let few = CyclingView {
            too_few: true,
            ..running
        };
        assert_eq!(status(true, &few, Duration::ZERO), Some(Status::Few));
        assert_eq!(
            Status::Few.text(),
            "Add at least one more theme to your library to start cycling."
        );
    }

    #[gpui_kit::test]
    fn cycling_dialog_status_line_is_drawn_only_while_cycling_is_on(cx: &mut TestAppContext) {
        let (dialog, window, _requests) = open_window(cx, "EN", &settings(false, 0), &two());
        dialog.update(window, |dialog, cx| {
            dialog.set_view(
                CyclingView {
                    next_in_ms: Some(90_000),
                    ..CyclingView::default()
                },
                cx,
            );
        });
        window.run_until_parked();
        assert!(
            window.debug_bounds("cycling-status").is_none(),
            "off: no line, the other rows stay"
        );
        assert!(window.debug_bounds("cycling-interval").is_some());
        dialog.update_in(window, |dialog, window, cx| {
            let on = settings(true, 0);
            dialog.on_setting(&on, &SettingChange::CyclingActive(true), window, cx);
        });
        window.run_until_parked();
        assert!(
            window.debug_bounds("cycling-status").is_some(),
            "on: the line is at the top"
        );
    }

    #[gpui_kit::test]
    fn cycling_dialog_reset_cycle_list_is_disabled_when_nothing_is_skipped(cx: &mut TestAppContext) {
        let (_dialog, window, requests) = open_window(cx, "EN", &settings(true, 0), &two());
        let _ = sent(&requests);
        click(window, "cycling-reset");
        assert!(
            sent(&requests).is_empty(),
            "nothing is skipped: the button does nothing"
        );
        assert!(
            tooltips_of(window, "cycling-reset")
                .iter()
                .any(|tip| tip == "No themes are skipped."),
            "the line is the reason"
        );
        // Two skipped themes: the count, and the button sends the reset.
        test_log::start();
        let (_dialog, window, requests) = open_window(cx, "EN", &settings(true, 2), &two());
        let log = test_log::take();
        assert!(
            log.iter().any(|(_, text)| text == "Skipped themes: 2"),
            "a count, not a list: {log:?}"
        );
        click(window, "cycling-reset");
        assert_eq!(sent(&requests), [SettingChange::CyclingResetList]);
    }

    #[gpui_kit::test]
    fn rtl_cycling_dialog_mirrors(cx: &mut TestAppContext) {
        let center = |code: &str, cx: &mut TestAppContext| {
            let (_dialog, window, _requests) = open_window(cx, code, &settings(true, 0), &two());
            let control = window.debug_bounds("cycling-switch").expect("the switch");
            let interval = window.debug_bounds("cycling-interval").expect("the interval field");
            (f32::from(control.center().x), f32::from(interval.center().x))
        };
        // The window is 1000 px wide and the dialog is centered: the controls are at the end edge.
        let (switch, interval) = center("EN", cx);
        assert!(
            switch > 500. && interval > 500.,
            "English: the controls are at the right {switch} {interval}"
        );
        for code in ["AR", "HE"] {
            let (switch, interval) = center(code, cx);
            assert!(
                switch < 500. && interval < 500.,
                "{code}: the controls are at the left {switch} {interval}"
            );
        }
    }
}

//! The Lock Screen dialog (DESK-10, UI-SPEC "Lock Screen dialog (Round F)", E14, legacy `ThemeLockScreen`): opened from the Lock Screen item
//! of a Video or GIF card. It shows what the service said about the lock screen ([`LockScreenView`]) and sends the choice as one
//! [`PortalRequest::ApplyLockScreen`] when Apply to Lock Screen is pressed. The dialog changes nothing itself: no file, registry or
//! picture call lives here (D-032); the elevated step, its prompt and the files are the service's and Windows' own.
//!
//! What the dialog says is a plain function of the view and the choices ([`rows_for`], [`notes_for`]), so every rule is tested without
//! a window; [`LockScreenDialog`] draws it and follows the service's events: Waiting, Applying, then the outcome. While an Apply runs
//! the primary shows a Spinner and the dialog ignores Escape. A refused or failed Apply keeps the dialog open with its line and the
//! controls back at what the service says; an applied one shows the toast and closes the dialog.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    switch::Switch,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::theme::WallpaperType;
use sucrose_ipc::portal::{
    LiveSupportView, LockApplyOutcome, LockFitView, LockModeView, LockProgressView, LockScreenChoice, LockScreenView,
    PortalRequest,
};

use super::{ABOUT_WIDTH, body, footer};
use crate::{
    i18n::tr,
    ipc::ServiceLink,
    settings::row::{Choice, ChoiceSelect, SettingRow, choice_select, on_choice, select_box, show_choice},
    theme::{self, Mirror as _, own_direction, own_direction_tooltip},
    toast,
};

/// The thumbnail of the identity card (UI-SPEC: 112 x 72).
const THUMB_SIZE: (f32, f32) = (112.0, 72.0);
/// The width of the switch cell of a row (only a skeleton uses it; the dialog has no loading state of its own).
const SWITCH_WIDTH: f32 = 44.0;

/// What the dialog shows of the theme it was opened for, taken from the library scan so it reads no file.
#[derive(Clone)]
pub struct LockTheme {
    /// The library folder name: what the request names.
    pub folder: String,
    /// The title as the card shows it.
    pub title: String,
    /// The description, when the theme has one.
    pub description: Option<String>,
    /// The wallpaper type: Video or Gif (the item is offered for no other).
    pub kind: WallpaperType,
    /// The decoded cover the library still holds, when it does.
    pub thumbnail: Option<Arc<RenderImage>>,
    /// Whether the theme names no medium file at all (an empty Source): Apply is disabled with its line. A file that is missing
    /// on disk is found by the service and comes back as [`LockApplyOutcome::MediumMissing`].
    pub medium_missing: bool,
}

/// Which rows the dialog draws and in which words, for what the platform offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rows {
    /// The Enable row says Set as Lock Screen Picture: only a still picture can be set here.
    pub picture: bool,
    /// The Mute row stands (a still picture has no sound).
    pub mute: bool,
    /// The Info alert about the missing live playback stands at the top.
    pub alert: bool,
}

/// The rows for the live playback the service reports; none yet is the live wording (nothing is claimed before the service speaks).
pub fn rows_for(live: Option<LiveSupportView>) -> Rows {
    let still = live == Some(LiveSupportView::StillImageOnly);
    Rows {
        picture: still,
        mute: !still,
        alert: still,
    }
}

/// A muted note under the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// No lock has been checked on this Windows build: live playback may still turn out not to work.
    Checking,
    /// Turning the live lock screen off removes it from the sign-in screen, behind Windows' prompt.
    TurnOff,
    /// The person's own picture was not kept: turning the still picture off leaves this one.
    PreviousUnknown,
    /// Windows asks for administrator permission: always shown.
    Permission,
}

impl Note {
    /// The key of the note's text.
    pub fn key(self) -> &'static str {
        match self {
            Self::Checking => "Portal.ThemeLockScreen.Checking",
            Self::TurnOff => "Portal.ThemeLockScreen.TurnOff",
            Self::PreviousUnknown => "Portal.ThemeLockScreen.PreviousUnknown",
            Self::Permission => "Portal.ThemeLockScreen.Permission",
        }
    }

    /// The name the dialog's test selector carries.
    fn selector(self) -> &'static str {
        match self {
            Self::Checking => "lock-note-checking",
            Self::TurnOff => "lock-note-turn-off",
            Self::PreviousUnknown => "lock-note-previous-unknown",
            Self::Permission => "lock-note-permission",
        }
    }
}

/// Whether the theme in `folder` is the lock screen's medium now: the service says a Sucrose lock screen is on and names it.
fn is_current(view: Option<&LockScreenView>, folder: &str) -> bool {
    view.is_some_and(|view| view.enabled && view.theme == folder)
}

/// The notes under the rows, in order, for what the service said and the Enable choice. The permission note is always last.
pub fn notes_for(view: Option<&LockScreenView>, folder: &str, enable: bool) -> Vec<Note> {
    let mut notes = Vec::new();
    if let Some(view) = view {
        if view.live == LiveSupportView::NotChecked {
            notes.push(Note::Checking);
        }
        if is_current(Some(view), folder) {
            if view.mode == LockModeView::Live && !enable {
                notes.push(Note::TurnOff);
            }
            if view.mode == LockModeView::Picture && !view.previous_picture_kept {
                notes.push(Note::PreviousUnknown);
            }
        }
    }
    notes.push(Note::Permission);
    notes
}

/// Where an Apply stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// No Apply runs.
    Idle,
    /// The request was sent; Windows' prompt is up or about to be.
    Waiting,
    /// The helper is applying.
    Applying,
}

/// Why the last Apply changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Problem {
    /// The person did not allow Windows' prompt.
    Refused,
    /// The helper or the connection failed.
    Failed,
}

impl Problem {
    fn key(self) -> &'static str {
        match self {
            Self::Refused => "Portal.ThemeLockScreen.Refused",
            Self::Failed => "Portal.ThemeLockScreen.Failed",
        }
    }
}

/// The options of the Fit Mode select, in the order of the dialog.
fn fit_choices() -> Vec<Choice<LockFitView>> {
    vec![
        Choice::new(LockFitView::Cover, tr("Portal.ThemeLockScreen.Fit.Cover")),
        Choice::new(LockFitView::Fill, tr("Portal.ThemeLockScreen.Fit.Fill")),
        Choice::new(LockFitView::Fit, tr("Portal.ThemeLockScreen.Fit.Fit")),
        Choice::new(LockFitView::Center, tr("Portal.ThemeLockScreen.Fit.Center")),
    ]
}

/// Held by the open dialog: when it is dropped the dialog is gone, however it was closed.
pub struct LockScreenDialog {
    /// Sends the request.
    link: ServiceLink,
    /// The theme the dialog was opened for.
    theme: LockTheme,
    /// Whether the service is connected: Apply is off while it is not.
    connected: bool,
    /// What the service said about the lock screen; none before its answer.
    view: Option<LockScreenView>,
    /// The choices of the controls.
    enable: bool,
    fit: LockFitView,
    mute: bool,
    sync: bool,
    /// The Fit Mode select.
    fit_select: ChoiceSelect<LockFitView>,
    /// Where an Apply stands.
    stage: Stage,
    /// Why the last Apply changed nothing.
    problem: Option<Problem>,
    /// Whether the service said the theme has no playable medium file.
    reported_missing: bool,
    /// Whether the person changed a control since the service's view was taken over: an answer that arrives later does not overwrite.
    touched: bool,
    _subscriptions: Vec<Subscription>,
}

impl LockScreenDialog {
    /// A dialog for `theme` that takes over `view` when there is one.
    pub fn new(
        link: ServiceLink,
        theme: LockTheme,
        connected: bool,
        view: Option<LockScreenView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fit_select = choice_select(fit_choices(), Some(&LockFitView::Cover), window, cx);
        let subscriptions = vec![on_choice(&fit_select, window, cx, |this, value, _, cx| {
            if this.fit != value {
                this.fit = value;
                this.touch();
                cx.notify();
            }
        })];
        let mut dialog = Self {
            link,
            theme,
            connected,
            view: None,
            enable: false,
            fit: LockFitView::Cover,
            mute: false,
            sync: false,
            fit_select,
            stage: Stage::Idle,
            problem: None,
            reported_missing: false,
            touched: false,
            _subscriptions: subscriptions,
        };
        if let Some(view) = view {
            dialog.take_view(view, window, cx);
        }
        dialog
    }

    /// The service's view: stored, and shown in the controls unless the person already changed one or an Apply runs.
    pub fn on_view(&mut self, view: LockScreenView, window: &mut Window, cx: &mut Context<Self>) {
        self.take_view(view, window, cx);
        window.refresh();
    }

    fn take_view(&mut self, view: LockScreenView, window: &mut Window, cx: &mut Context<Self>) {
        self.view = Some(view);
        if self.stage == Stage::Idle && !self.touched {
            self.show_view(window, cx);
        }
        cx.notify();
    }

    /// Puts the stored view's values in the controls, without telling anyone.
    fn show_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = &self.view else { return };
        self.enable = is_current(Some(view), &self.theme.folder);
        self.fit = view.fit;
        self.mute = view.mute;
        self.sync = view.sync;
        show_choice(&self.fit_select, &self.fit, window, cx);
    }

    /// Where the Apply is, from the service.
    pub fn on_progress(&mut self, progress: LockProgressView, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage == Stage::Idle {
            return;
        }
        self.stage = match progress {
            LockProgressView::Waiting => Stage::Waiting,
            LockProgressView::Applying => Stage::Applying,
        };
        cx.notify();
        window.refresh();
    }

    /// How the Apply ended. Applied shows the toast and closes the dialog; the other outcomes keep it open with their line and put
    /// the controls back at what the service says (nothing was changed).
    pub fn on_applied(&mut self, outcome: LockApplyOutcome, window: &mut Window, cx: &mut Context<Self>) {
        if self.stage == Stage::Idle {
            // Another Portal's Apply: this dialog did not ask for it.
            return;
        }
        self.stage = Stage::Idle;
        match outcome {
            LockApplyOutcome::Applied => {
                toast::show_info(tr("Portal.ThemeLockScreen.Applied"), window, cx);
                window.close_dialog(cx);
                return;
            }
            LockApplyOutcome::Refused => self.problem = Some(Problem::Refused),
            // Busy means another Apply holds the worker: nothing was changed here either.
            LockApplyOutcome::Failed | LockApplyOutcome::Busy => self.problem = Some(Problem::Failed),
            LockApplyOutcome::MediumMissing => {
                self.problem = None;
                self.reported_missing = true;
            }
        }
        self.touched = false;
        self.show_view(window, cx);
        cx.notify();
        window.refresh();
    }

    /// The service's link came up or went down. An Apply that was on its way is lost with the connection.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected == connected {
            return;
        }
        self.connected = connected;
        if !connected && self.stage != Stage::Idle {
            self.stage = Stage::Idle;
            self.problem = Some(Problem::Failed);
        }
        cx.notify();
    }

    /// A control changed: the last Apply's line is about something else now.
    fn touch(&mut self) {
        self.touched = true;
        self.problem = None;
    }

    /// Whether an Apply runs: Escape, Close and a click outside are ignored meanwhile.
    pub fn busy(&self) -> bool {
        self.stage != Stage::Idle
    }

    /// Whether the chosen medium can be refused before asking: the theme names none, or the service found its file missing. Turning
    /// the lock screen off needs no medium, and Sync with Desktop may take the desktop's theme instead of this one.
    fn medium_blocked(&self) -> bool {
        self.enable && ((self.theme.medium_missing && !self.sync) || self.reported_missing)
    }

    /// Whether the controls can be used: the service answered and nothing runs.
    fn live_controls(&self) -> bool {
        self.connected
            && !self.busy()
            && self
                .view
                .as_ref()
                .is_some_and(|view| view.live != LiveSupportView::Unsupported)
    }

    /// Whether Apply to Lock Screen can be pressed.
    pub fn can_apply(&self) -> bool {
        self.live_controls() && !self.medium_blocked()
    }

    /// Sends the choice and waits for the service's events.
    pub fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_apply() {
            return;
        }
        self.stage = Stage::Waiting;
        self.problem = None;
        self.link.send(PortalRequest::ApplyLockScreen(LockScreenChoice {
            theme: self.theme.folder.clone(),
            enable: self.enable,
            fit: self.fit,
            mute: self.mute,
            sync: self.sync,
        }));
        cx.notify();
        window.refresh();
    }

    /// The line of the stage that runs, if one does.
    fn stage_key(&self) -> Option<&'static str> {
        match self.stage {
            Stage::Idle => None,
            Stage::Waiting => Some("Portal.ThemeLockScreen.Waiting"),
            Stage::Applying => Some("Portal.ThemeLockScreen.Applying"),
        }
    }
}

/// Opens the Lock Screen dialog of `theme` over the window. The dialog asks the service for the lock screen first (a read; nothing is
/// changed) and shows what it answers; `view` is the last answer the Portal holds, shown meanwhile.
pub fn open_lock_screen(
    theme: LockTheme,
    view: Option<LockScreenView>,
    link: ServiceLink,
    connected: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<LockScreenDialog> {
    if connected {
        link.send(PortalRequest::GetLockScreen);
    }
    let dialog = cx.new(|cx| LockScreenDialog::new(link, theme, connected, view, window, cx));
    let content = dialog.clone();
    window.open_dialog(cx, move |shell, _, cx| {
        let (busy, can_apply) = {
            let dialog = content.read(cx);
            (dialog.busy(), dialog.can_apply())
        };
        let apply = content.clone();
        shell
            .title(tr("Portal.ThemeLockScreen.Title"))
            .w(px(ABOUT_WIDTH))
            .keyboard(!busy)
            .overlay_closable(!busy)
            .close_button(!busy)
            .child(content.clone())
            .footer(
                footer()
                    .child(
                        div().debug_selector(|| "lock-close".to_owned()).child(
                            Button::new("lock-close")
                                .label(tr("Portal.ThemeLockScreen.Close"))
                                .disabled(busy)
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "lock-apply".to_owned()).child(
                            Button::new("lock-apply")
                                .primary()
                                .label(tr("Portal.ThemeLockScreen.Save"))
                                .loading(busy)
                                .disabled(!can_apply)
                                .on_click(move |_, window, cx| {
                                    apply.update(cx, |dialog, cx| dialog.apply(window, cx));
                                }),
                        ),
                    ),
            )
    });
    dialog
}

impl LockScreenDialog {
    /// The identity card: thumbnail, title on one line, description on two, type icon.
    fn identity(&self, cx: &App) -> AnyElement {
        let colors = cx.theme();
        let (muted, secondary) = (colors.muted_foreground, colors.secondary);
        let frame = div()
            .debug_selector(|| "lock-thumbnail".to_owned())
            .flex_none()
            .w(px(THUMB_SIZE.0))
            .h(px(THUMB_SIZE.1))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(secondary);
        let frame = match &self.theme.thumbnail {
            Some(image) => frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover)),
            None => frame,
        };
        let title = SharedString::from(self.theme.title.clone());
        let icon = if self.theme.kind == WallpaperType::Gif {
            IconName::Image
        } else {
            IconName::Video
        };
        theme::row()
            .debug_selector(|| "lock-identity".to_owned())
            .w_full()
            .gap_4()
            .p_4()
            .items_center()
            .rounded(px(8.))
            .bg(secondary)
            .child(frame)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .text_start()
                    .child(
                        div()
                            .id("lock-title")
                            .debug_selector(|| "lock-title".to_owned())
                            .w_full()
                            .text_size(px(16.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_clamp(1)
                            .child(own_direction(&title))
                            .tooltip(own_direction_tooltip(&title)),
                    )
                    .when_some(self.theme.description.as_ref(), |column, text| {
                        column.child(
                            div()
                                .debug_selector(|| "lock-description".to_owned())
                                .w_full()
                                .text_xs()
                                .text_color(muted)
                                .line_clamp(2)
                                .child(own_direction(text)),
                        )
                    }),
            )
            .child(
                div()
                    .debug_selector(|| "lock-type".to_owned())
                    .flex_none()
                    .text_color(muted)
                    .child(Icon::new(icon).small()),
            )
            .into_any_element()
    }

    /// A row of the dialog: the icon, the texts and the control, named for the tests.
    fn row(
        name: &'static str,
        icon: IconName,
        title: SharedString,
        description: SharedString,
        control: impl IntoElement,
        cx: &App,
    ) -> AnyElement {
        div()
            .debug_selector(move || format!("lock-row-{name}"))
            .w_full()
            .child(
                SettingRow::new(title, Some(description))
                    .icon(icon)
                    .control(control, SWITCH_WIDTH)
                    .build(cx),
            )
            .into_any_element()
    }

    /// A switch row.
    #[allow(
        clippy::too_many_arguments,
        reason = "one flat call per row reads better than a spec struct for eight values"
    )]
    fn switch_row(
        &self,
        name: &'static str,
        icon: IconName,
        title: SharedString,
        description: SharedString,
        checked: bool,
        disabled: bool,
        on_change: impl Fn(&mut Self, bool) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let switch = Switch::new(SharedString::from(format!("lock-switch-{name}")))
            .checked(checked)
            .disabled(disabled)
            .accessibility_label(title.clone())
            .on_click(cx.listener(move |this, value: &bool, _, cx| {
                on_change(this, *value);
                cx.notify();
            }));
        let control = div()
            .debug_selector(move || format!("lock-switch-{name}"))
            .child(switch);
        Self::row(name, icon, title, description, control, cx)
    }
}

impl Render for LockScreenDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let live = self.view.as_ref().map(|view| view.live);
        let rows = rows_for(live);
        let off = !self.enable;
        let usable = self.live_controls();
        let (colors_muted, danger) = {
            let colors = cx.theme();
            (colors.muted_foreground, colors.danger)
        };
        let mut column: Vec<AnyElement> = Vec::new();
        if rows.alert {
            column.push(
                div()
                    .debug_selector(|| "lock-alert".to_owned())
                    .w_full()
                    .child(Alert::info(
                        "lock-unsupported",
                        tr("Portal.ThemeLockScreen.Unsupported"),
                    ))
                    .into_any_element(),
            );
        }
        column.push(self.identity(cx));
        let (enable_title, enable_desc) = if rows.picture {
            (
                "Portal.ThemeLockScreen.PictureTitle",
                "Portal.ThemeLockScreen.PictureDesc",
            )
        } else {
            (
                "Portal.ThemeLockScreen.EnableTitle",
                "Portal.ThemeLockScreen.EnableDesc",
            )
        };
        column.push(self.switch_row(
            "enable",
            IconName::Lock,
            tr(enable_title),
            tr(enable_desc),
            self.enable,
            !usable,
            |this, value| {
                this.enable = value;
                this.touch();
            },
            cx,
        ));
        column.push(Self::row(
            "fit",
            IconName::Maximize,
            tr("Portal.ThemeLockScreen.FitTitle"),
            tr("Portal.ThemeLockScreen.FitDesc"),
            div()
                .debug_selector(|| "lock-fit".to_owned())
                .child(select_box(&self.fit_select, !usable || off)),
            cx,
        ));
        if rows.mute {
            column.push(self.switch_row(
                "mute",
                IconName::VolumeX,
                tr("Portal.ThemeLockScreen.MuteTitle"),
                tr("Portal.ThemeLockScreen.MuteDesc"),
                self.mute,
                !usable || off,
                |this, value| {
                    this.mute = value;
                    this.touch();
                },
                cx,
            ));
        }
        column.push(self.switch_row(
            "sync",
            IconName::Monitor,
            tr("Portal.ThemeLockScreen.MatchDesktopTitle"),
            tr("Portal.ThemeLockScreen.SyncManual"),
            self.sync,
            !usable || off,
            |this, value| {
                this.sync = value;
                this.touch();
                // The desktop's theme may play where this one cannot: the service decides again.
                this.reported_missing = false;
            },
            cx,
        ));
        if let Some(key) = self.stage_key() {
            column.push(
                div()
                    .debug_selector(|| "lock-status".to_owned())
                    .w_full()
                    .text_sm()
                    .text_start()
                    .child(tr(key))
                    .into_any_element(),
            );
        }
        if let Some(problem) = self.problem {
            column.push(error_line("lock-problem", tr(problem.key()), danger));
        }
        if self.medium_blocked() {
            column.push(error_line(
                "lock-missing",
                tr("Portal.ThemeLockScreen.MediaMissing"),
                danger,
            ));
        }
        for note in notes_for(self.view.as_ref(), &self.theme.folder, self.enable) {
            column.push(
                div()
                    .debug_selector(move || note.selector().to_owned())
                    .w_full()
                    .text_xs()
                    .text_color(colors_muted)
                    .text_start()
                    .child(tr(note.key()))
                    .into_any_element(),
            );
        }
        body(window, [v_flex().gap_3().children(column).into_any_element()])
    }
}

/// An error line of the dialog: the text in the danger color, wrapping.
fn error_line(name: &'static str, text: SharedString, color: Hsla) -> AnyElement {
    div()
        .debug_selector(move || name.to_owned())
        .w_full()
        .text_sm()
        .text_color(color)
        .text_start()
        .child(text)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use crossbeam_channel::Receiver;
    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, Modifiers, Render, TestAppContext, VisualTestContext, Window,
        div, px, size,
    };
    use sucrose_core::{
        language::{Language, Source},
        theme::WallpaperType,
    };
    use sucrose_ipc::portal::{
        LiveSupportView, LockFitView, LockModeView, LockScreenChoice, LockScreenView, PortalRequest,
    };

    use super::{LockScreenDialog, LockTheme, open_lock_screen};
    use crate::{i18n, ipc::ServiceLink};

    const FOLDER: &str = "m4Tc7Vb2Xn9Qe5Lz3Kw8Hd1RsP";

    fn theme() -> LockTheme {
        LockTheme {
            folder: FOLDER.to_owned(),
            title: "Rain at Night".to_owned(),
            description: Some("A quiet loop of rain on a window.".to_owned()),
            kind: WallpaperType::Video,
            thumbnail: None,
            medium_missing: false,
        }
    }

    /// What the service says: `mode` is on for the theme of the dialog (or nothing is on), `live` playback on offer.
    fn view(mode: LockModeView, live: LiveSupportView) -> LockScreenView {
        LockScreenView {
            enabled: mode != LockModeView::Off,
            theme: if mode == LockModeView::Off {
                String::new()
            } else {
                FOLDER.to_owned()
            },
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

    /// A view with nothing in it; the dialog opens over it.
    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    /// A window in the language of `code` with the dialog open over it, fed with `view`, the service connected.
    fn open_window<'a>(
        cx: &'a mut TestAppContext,
        code: &str,
        view: Option<LockScreenView>,
        lock_theme: LockTheme,
    ) -> (
        Entity<LockScreenDialog>,
        &'a mut VisualTestContext,
        Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (link, requests) = ServiceLink::recording();
        let (_, window) = cx.add_window_view(|window, cx| {
            let blank = cx.new(|_| Blank);
            Root::new(blank, window, cx)
        });
        window.simulate_resize(size(px(1000.), px(1300.)));
        let slot: Rc<RefCell<Option<Entity<LockScreenDialog>>>> = Rc::default();
        let handed = slot.clone();
        window.update(move |window, cx| {
            *handed.borrow_mut() = Some(open_lock_screen(lock_theme, view, link, true, window, cx));
        });
        window.run_until_parked();
        window.update(|window, _| window.refresh());
        window.run_until_parked();
        let dialog = slot.borrow().clone().expect("the dialog was opened");
        (dialog, window, requests)
    }

    fn click(window: &mut VisualTestContext, selector: &'static str) {
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element tagged {selector}"));
        window.simulate_click(bounds.center(), Modifiers::none());
        window.run_until_parked();
        window.update(|window, _| window.refresh());
        window.run_until_parked();
    }

    fn has(window: &mut VisualTestContext, selector: &'static str) -> bool {
        window.debug_bounds(selector).is_some()
    }

    /// The requests that apply something: the dialog's own reads are not among them.
    fn applied(requests: &Receiver<PortalRequest>) -> Vec<LockScreenChoice> {
        requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::ApplyLockScreen(choice) => Some(choice),
                _ => None,
            })
            .collect()
    }

    #[gpui_kit::test]
    fn the_dialog_shows_the_four_rows_and_dims_the_three_when_enable_is_off(cx: &mut TestAppContext) {
        let mut shown = view(LockModeView::Live, LiveSupportView::Supported);
        shown.fit = LockFitView::Fill;
        shown.mute = true;
        let (dialog, window, _) = open_window(cx, "EN", Some(shown), theme());
        for row in [
            "lock-row-enable",
            "lock-row-fit",
            "lock-row-mute",
            "lock-row-sync",
            "lock-identity",
        ] {
            assert!(has(window, row), "the dialog draws {row}");
        }
        assert!(
            has(window, "lock-note-permission"),
            "the permission note is always there"
        );
        let state = |window: &mut VisualTestContext| {
            dialog.read_with(window, |dialog, _| (dialog.enable, dialog.mute, dialog.sync))
        };
        assert_eq!(
            state(window),
            (true, true, false),
            "the controls show what the service says"
        );

        // Enable on: Mute and Sync answer a click.
        click(window, "lock-switch-sync");
        assert_eq!(state(window), (true, true, true));
        click(window, "lock-switch-sync");
        click(window, "lock-switch-mute");
        assert_eq!(state(window), (true, false, false));

        // Enable off: the three rows are disabled and a click changes nothing.
        click(window, "lock-switch-enable");
        assert_eq!(state(window), (false, false, false), "Enable is the one decision");
        click(window, "lock-switch-mute");
        click(window, "lock-switch-sync");
        assert_eq!(
            state(window),
            (false, false, false),
            "Mute and Sync are disabled while Enable is off"
        );
        // The Fit select is disabled too: a click on it keeps the value (Fill, as the service said).
        click(window, "lock-fit");
        assert_eq!(dialog.read_with(window, |dialog, _| dialog.fit), LockFitView::Fill);

        // Enable on again: they answer again.
        click(window, "lock-switch-enable");
        click(window, "lock-switch-mute");
        assert_eq!(state(window), (true, true, false));
    }

    #[gpui_kit::test]
    fn apply_sends_the_choice_of_the_dialog(cx: &mut TestAppContext) {
        let shown = view(LockModeView::Off, LiveSupportView::Supported);
        let (dialog, window, requests) = open_window(cx, "EN", Some(shown), theme());
        let asked: Vec<PortalRequest> = requests.try_iter().collect();
        assert_eq!(
            asked,
            [PortalRequest::GetLockScreen],
            "opening asks the service and applies nothing"
        );

        click(window, "lock-switch-enable");
        click(window, "lock-switch-mute");
        click(window, "lock-switch-sync");
        click(window, "lock-apply");
        assert_eq!(
            applied(&requests),
            [LockScreenChoice {
                theme: FOLDER.to_owned(),
                enable: true,
                fit: LockFitView::Cover,
                mute: true,
                sync: true,
            }],
            "one request with the choices of the dialog"
        );
        assert!(
            dialog.read_with(window, |dialog, _| dialog.busy()),
            "the dialog waits for the service"
        );
        // A second press while it waits sends nothing more.
        click(window, "lock-apply");
        assert!(applied(&requests).is_empty());
    }
}

//! The Wallpaper page (UI-SPEC "Settings pages: Wallpaper"): the Wallpaper group (Interaction Method, Screen Layout,
//! Stretch Mode, Loop Mode, Shuffle Mode and Hardware Acceleration), the Extensions group with the Video
//! Player and the Engines group with the Web Engine. Later plans add the other engine rows and the Web Engine Settings.
//! Every control sends a SettingChange and shows only what the service broadcast; the engine choices come from the
//! engine report (the Portal never decides which engines exist), plus the stored engine when the report does not offer it.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, button::Button, checkbox::Checkbox, spinner::Spinner,
    switch::Switch,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::{
    settings::{EngineType, InputModuleType, InputType, ScreenArea, Stretch},
    theme::WallpaperType,
};
use sucrose_ipc::portal::{
    EngineReportView, EngineState, FallbackCauseView, HintView, PermissionCause, PermissionsView, PortalRequest,
    PortalSettings, PrerequisiteView, RuntimeState, SettingChange, SwitchView,
};
use sucrose_platform::SettingsPane;

use super::arguments::{ArgumentsEditor, saved_list};
use super::general::os_display;
use super::row::{
    Choice, ChoiceSelect, ControlState, NoteButton, NoteLook, SELECT_WIDTH, SettingRow, accessibility_line,
    choice_select, control_state, footer_line, label_text, named, not_supported_text, note_stack, on_choice,
    permission_note, select_box, set_choices, show_choice,
};
use crate::{
    banner::permission_text,
    dialogs::{
        background_image::BackgroundImageDialog,
        desktop_icons::DesktopIconsDialog,
        install::open_install_dialog,
        open_link,
        restart::{RestartSetting, affected_engines, open_restart_prompt, should_prompt},
        urls,
    },
    i18n::{composed_line, tr, tr_with},
    ipc::ServiceLink,
    theme,
};

/// The engine rows of the page, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineRow {
    /// Gif Player, in the Extensions group.
    Gif,
    /// Video Player, in the Extensions group.
    Video,
    /// Url Engine, in the Engines group.
    Url,
    /// Web Engine, in the Engines group.
    Web,
    /// YouTube Engine, in the Engines group.
    YouTube,
    /// Application Engine, in the Engines group.
    Application,
}

impl EngineRow {
    /// Every row, in the order of `WallpaperPage::selects` (the legacy page order: Gif and Video in Extensions, then Url,
    /// Web, YouTube and Application in Engines).
    pub const ALL: [Self; 6] = [
        Self::Gif,
        Self::Video,
        Self::Url,
        Self::Web,
        Self::YouTube,
        Self::Application,
    ];

    /// The wallpaper type whose engine the row sets.
    pub fn kind(self) -> WallpaperType {
        match self {
            Self::Gif => WallpaperType::Gif,
            Self::Video => WallpaperType::Video,
            Self::Url => WallpaperType::Url,
            Self::Web => WallpaperType::Web,
            Self::YouTube => WallpaperType::YouTube,
            Self::Application => WallpaperType::Application,
        }
    }

    /// The engines the legacy app lets this type use, in the legacy order.
    pub fn allowed(self) -> &'static [EngineType] {
        match self {
            Self::Gif => EngineType::GIF,
            Self::Video => EngineType::VIDEO,
            Self::Url => EngineType::URL,
            Self::Web => EngineType::WEB,
            Self::YouTube => EngineType::YOUTUBE,
            Self::Application => EngineType::APPLICATION,
        }
    }

    /// The engine the service reported for this type. The legacy names of the built-in GIF renderer are one choice
    /// (D-10): a stored `VexanaLive` is shown as `XavierLive`, the name the Portal writes.
    pub fn value(self, settings: &PortalSettings) -> EngineType {
        match self {
            Self::Gif => match settings.gif_engine {
                EngineType::VexanaLive => EngineType::XavierLive,
                engine => engine,
            },
            Self::Video => settings.video_engine,
            Self::Url => settings.url_engine,
            Self::Web => settings.web_engine,
            Self::YouTube => settings.youtube_engine,
            Self::Application => settings.application_engine,
        }
    }

    /// The change that sets this row to `engine`.
    pub fn change(self, engine: EngineType) -> SettingChange {
        match self {
            Self::Gif => SettingChange::GifEngine(engine),
            Self::Video => SettingChange::VideoEngine(engine),
            Self::Url => SettingChange::UrlEngine(engine),
            Self::Web => SettingChange::WebEngine(engine),
            Self::YouTube => SettingChange::YouTubeEngine(engine),
            Self::Application => SettingChange::ApplicationEngine(engine),
        }
    }

    /// The row a change belongs to, if it belongs to one.
    pub fn of(change: &SettingChange) -> Option<Self> {
        match change {
            SettingChange::GifEngine(_) => Some(Self::Gif),
            SettingChange::VideoEngine(_) => Some(Self::Video),
            SettingChange::UrlEngine(_) => Some(Self::Url),
            SettingChange::WebEngine(_) => Some(Self::Web),
            SettingChange::YouTubeEngine(_) => Some(Self::YouTube),
            SettingChange::ApplicationEngine(_) => Some(Self::Application),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Gif => 0,
            Self::Video => 1,
            Self::Url => 2,
            Self::Web => 3,
            Self::YouTube => 4,
            Self::Application => 5,
        }
    }

    /// The legacy keys of the row's title and description.
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Self::Gif => (
                "Portal.WallpaperSettingPage.GifPlayer",
                "Portal.WallpaperSettingPage.GifPlayer.Description",
            ),
            Self::Video => (
                "Portal.WallpaperSettingPage.VideoPlayer",
                "Portal.WallpaperSettingPage.VideoPlayer.Description",
            ),
            Self::Url => (
                "Portal.WallpaperSettingPage.UrlPlayer",
                "Portal.WallpaperSettingPage.UrlPlayer.Description",
            ),
            Self::Web => (
                "Portal.WallpaperSettingPage.WebPlayer",
                "Portal.WallpaperSettingPage.WebPlayer.Description",
            ),
            Self::YouTube => (
                "Portal.WallpaperSettingPage.YouTubePlayer",
                "Portal.WallpaperSettingPage.YouTubePlayer.Description",
            ),
            Self::Application => (
                "Portal.WallpaperSettingPage.ApplicationPlayer",
                "Portal.WallpaperSettingPage.ApplicationPlayer.Description",
            ),
        }
    }
}

/// What the Hide desktop icons checkbox knows: whether the desktop shows its icons, as the service last read it from the OS
/// (DESK-08). The state is the desktop's and is never stored, so the checkbox is drawn from this and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DesktopIcons {
    /// `None` until the service answered, and where the OS has no such state or it cannot be read.
    visible: Option<bool>,
}

impl DesktopIcons {
    /// Takes the service's answer to a read or a change. Returns whether the user must hear that their change was not
    /// carried out: the checkbox then shows the state the desktop is really in, which `visible` is.
    pub fn answer(&mut self, visible: Option<bool>, failed: bool) -> bool {
        self.visible = visible;
        failed
    }

    /// Whether the checkbox is ticked: the icons are hidden. An unknown state shows it unticked.
    pub fn hidden(self) -> bool {
        self.visible == Some(false)
    }

    /// Whether the checkbox can be used: only a state that was read can be turned over.
    pub fn known(self) -> bool {
        self.visible.is_some()
    }

    /// The request that sets the icons hidden (`hide`) or shown.
    pub fn request(hide: bool) -> PortalRequest {
        PortalRequest::SetDesktopIcons(!hide)
    }
}

/// `element` under a mark the view tests press it by; outside the tests it is the element itself.
#[cfg(not(test))]
fn marked(_: &'static str, element: impl IntoElement) -> AnyElement {
    element.into_any_element()
}

/// `element` under the mark `selector`, which the view tests press it by.
#[cfg(test)]
fn marked(selector: &'static str, element: impl IntoElement) -> AnyElement {
    div()
        .debug_selector(move || selector.to_string())
        .child(element)
        .into_any_element()
}

/// The key of the line under the Hide desktop icons checkbox on the OS `os` (a value of `std::env::consts::OS`): macOS also
/// gives the icons back when Sucrose quits, and says so (D-42).
pub fn icons_hint_key(os: &str) -> &'static str {
    if os == "macos" {
        "Portal.WallpaperSettingPage.DesktopIcons.HintMac"
    } else {
        "Portal.WallpaperSettingPage.DesktopIcons.Hint"
    }
}

/// The switch rows of the Wallpaper group, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// Loop Mode: running wallpapers follow at once.
    Loop,
    /// Shuffle Mode: running web pages follow at once.
    Shuffle,
    /// Hardware Acceleration: read the next time a wallpaper starts.
    HardwareAcceleration,
}

impl Flag {
    /// Every switch, in the legacy order.
    pub const ALL: [Self; 3] = [Self::Loop, Self::Shuffle, Self::HardwareAcceleration];

    /// The value the service reported for this switch.
    pub fn value(self, settings: &PortalSettings) -> bool {
        match self {
            Self::Loop => settings.wallpaper_loop,
            Self::Shuffle => settings.wallpaper_shuffle,
            Self::HardwareAcceleration => settings.hardware_acceleration,
        }
    }

    /// The change that sets this switch to `on`.
    pub fn change(self, on: bool) -> SettingChange {
        match self {
            Self::Loop => SettingChange::WallpaperLoop(on),
            Self::Shuffle => SettingChange::WallpaperShuffle(on),
            Self::HardwareAcceleration => SettingChange::HardwareAcceleration(on),
        }
    }

    /// The element id of the switch and the legacy keys of the row's title and description.
    fn keys(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Loop => (
                "wallpaper-loop",
                "Portal.WallpaperSettingPage.LoopMode",
                "Portal.WallpaperSettingPage.LoopMode.Description",
            ),
            Self::Shuffle => (
                "wallpaper-shuffle",
                "Portal.WallpaperSettingPage.ShuffleMode",
                "Portal.WallpaperSettingPage.ShuffleMode.Description",
            ),
            Self::HardwareAcceleration => (
                "wallpaper-hardware-acceleration",
                "Portal.WallpaperSettingPage.HardwareAcceleration",
                "Portal.WallpaperSettingPage.HardwareAcceleration.Description",
            ),
        }
    }
}

/// The key of an interaction method's label.
pub fn input_type_label_key(input: InputType) -> &'static str {
    match input {
        InputType::Close => "Portal.Enum.InputType.Close",
        InputType::OnlyMouse => "Portal.Enum.InputType.OnlyMouse",
        InputType::OnlyKeyboard => "Portal.Enum.InputType.OnlyKeyboard",
        InputType::MouseKeyboard => "Portal.Enum.InputType.MouseKeyboard",
    }
}

/// The options of the Interaction Method select, in the legacy order.
pub fn input_type_choices() -> Vec<Choice<InputType>> {
    [
        InputType::Close,
        InputType::OnlyMouse,
        InputType::OnlyKeyboard,
        InputType::MouseKeyboard,
    ]
    .into_iter()
    .map(|input| Choice::new(input, tr(input_type_label_key(input))))
    .collect()
}

/// The key of a screen layout's label.
pub fn screen_layout_label_key(area: ScreenArea) -> &'static str {
    match area {
        ScreenArea::WorkingArea => "Portal.Enum.ScreenType.WorkingArea",
        ScreenArea::DisplayBound => "Portal.Enum.ScreenType.DisplayBound",
    }
}

/// The options of the Screen Layout select, in the legacy order.
pub fn screen_layout_choices() -> Vec<Choice<ScreenArea>> {
    [ScreenArea::WorkingArea, ScreenArea::DisplayBound]
        .into_iter()
        .map(|area| Choice::new(area, tr(screen_layout_label_key(area))))
        .collect()
}

/// The key of a stretch mode's label.
pub fn stretch_label_key(stretch: Stretch) -> &'static str {
    match stretch {
        Stretch::None => "Portal.Enum.Stretch.None",
        Stretch::Fill => "Portal.Enum.Stretch.Fill",
        Stretch::Uniform => "Portal.Enum.Stretch.Uniform",
        Stretch::UniformToFill => "Portal.Enum.Stretch.UniformToFill",
    }
}

/// The options of the Stretch Mode select, in the legacy order.
pub fn stretch_choices() -> Vec<Choice<Stretch>> {
    [Stretch::None, Stretch::Fill, Stretch::Uniform, Stretch::UniformToFill]
        .into_iter()
        .map(|stretch| Choice::new(stretch, tr(stretch_label_key(stretch))))
        .collect()
}

/// The options of the Interaction Module select: RawInput is the only module (the legacy Native one is not ported).
pub fn input_module_choices() -> Vec<Choice<InputModuleType>> {
    vec![Choice::new(
        InputModuleType::RawInput,
        tr("Portal.Enum.InputModuleType.RawInput"),
    )]
}

/// The key of an engine's label on the OS `os` (a value of `std::env::consts::OS`): the web view of the OS is WKWebView on
/// macOS and WebView2 elsewhere (D-21). The stored value is `WebViewLive` on every OS.
pub fn engine_label_key(engine: EngineType, os: &str) -> &'static str {
    match engine {
        EngineType::VexanaLive | EngineType::XavierLive => "Portal.Enum.EngineType.BuiltInGif",
        EngineType::NebulaLive => "Portal.Enum.EngineType.BuiltInVideo",
        EngineType::WebViewLive if os == "macos" => "Portal.Enum.EngineType.WebKit",
        EngineType::WebViewLive => "Portal.Enum.EngineType.WebView2",
        EngineType::CefSharpLive => "Portal.Enum.EngineType.Cef",
        EngineType::MpvPlayerLive => "Portal.Enum.EngineType.MpvPlayer",
        EngineType::VlcPlayerLive => "Portal.Enum.EngineType.VlcPlayer",
        EngineType::AuroraLive => "Portal.Enum.EngineType.Aurora",
    }
}

/// The options of a row's select: the engines of the type's legacy list that the report offers (installed or not), plus
/// the stored engine when it is not among them, in the legacy order. An engine that is not installed carries the muted
/// "Not installed" suffix and stays selectable (D-11). Before the report arrives only the stored engine is listed.
pub fn engine_choices(
    row: EngineRow,
    report: Option<&EngineReportView>,
    stored: EngineType,
    os: &str,
) -> Vec<Choice<EngineType>> {
    let offered: &[EngineType] = report
        .and_then(|report| report.offered.iter().find(|offered| offered.kind == row.kind()))
        .map_or(&[], |offered| offered.engines.as_slice());
    row.allowed()
        .iter()
        .copied()
        // VexanaLive is the same renderer as XavierLive (D-10); the list shows it once, under the name the Portal writes.
        .filter(|engine| *engine != EngineType::VexanaLive)
        .filter(|engine| offered.contains(engine) || *engine == stored)
        .map(|engine| {
            let choice = Choice::new(engine, tr(engine_label_key(engine, os)));
            // Without a report nothing is known to be missing.
            let installed = report.is_none_or(|report| {
                report
                    .engines
                    .iter()
                    .any(|known| known.engine == engine && matches!(known.state, EngineState::Ready { .. }))
            });
            if installed {
                choice
            } else {
                choice.with_suffix(tr("Portal.WallpaperSettingPage.Engine.NotInstalled"))
            }
        })
        .collect()
}

/// The key of a wallpaper type's name in the engine alert.
pub fn type_label_key(kind: WallpaperType) -> &'static str {
    match kind {
        WallpaperType::Gif => "Portal.WallpaperSettingPage.Type.Gif",
        WallpaperType::Url => "Portal.WallpaperSettingPage.Type.Url",
        WallpaperType::Web => "Portal.WallpaperSettingPage.Type.Web",
        WallpaperType::Video => "Portal.WallpaperSettingPage.Type.Video",
        WallpaperType::YouTube => "Portal.WallpaperSettingPage.Type.YouTube",
        WallpaperType::Application => "Portal.WallpaperSettingPage.Type.Application",
    }
}

/// Whether the OS `os` says of `state` that the package has the engine's files without code for this processor: macOS
/// does, whose packages come per processor (D-05). Windows and Linux treat it as any engine this build does not include.
fn lacks_a_build(state: &EngineState, os: &str) -> bool {
    os == "macos" && matches!(state, EngineState::Unsupported { architecture: true })
}

/// What the user can do about an engine that cannot be used (UI-SPEC Copywriting: Hints). An engine this build does not
/// include has no hint, except on macOS one without a build for this Mac ([`architecture_hint`]).
pub fn hint_text(engine: EngineType, state: &EngineState, os: &str) -> Option<SharedString> {
    if lacks_a_build(state, os) {
        return Some(architecture_hint(engine, std::env::consts::ARCH));
    }
    let hint = match state {
        EngineState::Missing { hint, .. } | EngineState::NotLoadable { hint, .. } => hint,
        EngineState::Ready { .. } | EngineState::Unsupported { .. } => return None,
    };
    let name = tr(engine_label_key(engine, os));
    Some(match hint {
        HintView::FilesMissing => tr_with(
            "Portal.WallpaperSettingPage.Engine.Hint.FilesMissing",
            &[("engine", &name)],
        ),
        HintView::VcRedistMissing { needed } => tr_with(
            "Portal.WallpaperSettingPage.Engine.Hint.VcMissing",
            &[("needed", needed)],
        ),
        HintView::RuntimeMissing => tr("Portal.WallpaperSettingPage.Engine.Hint.RuntimeMissing"),
        HintView::RuntimeOutdated { found, needed } => tr_with(
            "Portal.WallpaperSettingPage.Engine.Hint.RuntimeOutdated",
            &[("found", found), ("needed", needed)],
        ),
    })
}

/// What an engine of a Mac says whose files are there without code for the processor `arch` (a value of
/// `std::env::consts::ARCH`: "aarch64" or "x86_64"): a package that has it is on the release page.
pub fn architecture_hint(engine: EngineType, arch: &str) -> SharedString {
    let processor = tr(if arch == "aarch64" {
        "Portal.WallpaperSettingPage.Engine.Architecture.AppleSilicon"
    } else {
        "Portal.WallpaperSettingPage.Engine.Architecture.Intel"
    });
    tr_with(
        "Portal.WallpaperSettingPage.Engine.Hint.Architecture",
        &[
            ("engine", &tr(engine_label_key(engine, "macos"))),
            ("architecture", &processor),
        ],
    )
}

/// The persistent warning under the row of a type whose chosen engine cannot be used (UI-SPEC E1, E3): which engine,
/// what plays instead (when something can) and the hint.
pub fn alert_text(
    kind: WallpaperType,
    engine: EngineType,
    fallback: Option<EngineType>,
    state: &EngineState,
    os: &str,
) -> SharedString {
    let engine_name = tr(engine_label_key(engine, os));
    let type_name = tr(type_label_key(kind));
    let sentence = match fallback {
        Some(fallback) => tr_with(
            "Portal.WallpaperSettingPage.Engine.Fallback",
            &[
                ("engine", &engine_name),
                ("type", &type_name),
                ("fallback", &tr(engine_label_key(fallback, os))),
            ],
        ),
        None => tr_with(
            "Portal.WallpaperSettingPage.Engine.NoFallback",
            &[("engine", &engine_name), ("type", &type_name)],
        ),
    };
    match hint_text(engine, state, os) {
        // The sentence and the hint are texts of their own: put together they are one right-to-left run in Arabic and
        // Hebrew, or the hint would stand at the left of the sentence it follows.
        Some(hint) => SharedString::from(composed_line(&format!("{sentence} {hint}"))),
        None => sentence,
    }
}

/// What the status line of a web-engine row shows (UI-SPEC E2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusLine {
    /// The service has not reported yet.
    Checking,
    /// The engine can be used.
    Ready {
        /// "CEF is ready."
        text: String,
        /// The version, when the report carries one.
        version: Option<String>,
    },
    /// The engine cannot be used: the hint, or the plain sentence when there is none.
    Warning {
        /// What the user reads.
        text: String,
    },
}

/// The status line of `engine` from its state in the report (`None` until the first report).
pub fn status_line(engine: EngineType, state: Option<&EngineState>, os: &str) -> StatusLine {
    let name = tr(engine_label_key(engine, os));
    match state {
        None => StatusLine::Checking,
        Some(EngineState::Ready { version }) => StatusLine::Ready {
            // The built-in player of macOS is the system's own and says which one it is (06-CONTEXT D-20).
            text: if os == "macos" && engine == EngineType::NebulaLive {
                tr("Portal.WallpaperSettingPage.Engine.BuiltIn.Ready").to_string()
            } else {
                tr_with("Portal.WallpaperSettingPage.Engine.Ready", &[("engine", &name)]).to_string()
            },
            version: version.as_deref().map(|version| {
                tr_with("Portal.WallpaperSettingPage.Engine.Version", &[("version", version)]).to_string()
            }),
        },
        Some(state) => StatusLine::Warning {
            text: hint_text(engine, state, os)
                .unwrap_or_else(|| tr_with("Portal.FallbackToast.Title", &[("engine", &name)]))
                .to_string(),
        },
    }
}

/// The state of `engine` in the report, when the report lists it.
fn state_of(report: Option<&EngineReportView>, engine: EngineType) -> Option<&EngineState> {
    report?
        .engines
        .iter()
        .find(|known| known.engine == engine)
        .map(|known| &known.state)
}

/// What plays `kind` while its engine `chosen` cannot be used: the fallback the service runs now, else the first
/// installed engine of those the report offers for the type, in the service's order.
fn fallback_engine(report: &EngineReportView, kind: WallpaperType, chosen: EngineType) -> Option<EngineType> {
    if let Some(running) = report.fallbacks.iter().find(|fallback| fallback.kind == kind) {
        return Some(running.playing);
    }
    report
        .offered
        .iter()
        .find(|offered| offered.kind == kind)?
        .engines
        .iter()
        .copied()
        .find(|engine| *engine != chosen && matches!(state_of(Some(report), *engine), Some(EngineState::Ready { .. })))
}

/// The alert under the row of `row`, when the engine the settings chose for its type cannot be used. It has no snooze:
/// it stays until the engine is available (D-16). Nothing shows before the report arrives or for an engine it does not
/// list, nor while another engine plays only because the chosen one cannot decode the wallpaper's file: the engine is
/// there, and the codec toast and the row's codec note say so (06-CONTEXT D-57 (2)).
pub fn row_alert(
    row: EngineRow,
    settings: &PortalSettings,
    report: Option<&EngineReportView>,
    os: &str,
) -> Option<SharedString> {
    let chosen = row.value(settings);
    let state = state_of(report, chosen)?;
    let undecodable = report.is_some_and(|report| {
        report.fallbacks.iter().any(|fallback| {
            fallback.kind == row.kind() && fallback.configured == chosen && fallback.cause == FallbackCauseView::Codec
        })
    });
    if undecodable || matches!(state, EngineState::Ready { .. }) {
        return None;
    }
    let fallback = report.and_then(|report| fallback_engine(report, row.kind(), chosen));
    Some(alert_text(row.kind(), chosen, fallback, state, os))
}

/// What the Install or Repair button of an engine alert or fallback toast does (UI-SPEC E3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallAction {
    /// The part the install dialog installs.
    pub prerequisite: PrerequisiteView,
    /// `true` when the part is there but outdated, so the button says Repair instead of Install.
    pub repair: bool,
}

/// The install action of an engine in `state`, only when the service says it can install the missing part itself
/// (the VC++ Redistributable in Round A, the WebView2 Runtime in Round B). A missing file of the engine itself has no
/// button: it shows the reinstall hint alone (UI-SPEC E3 partial).
pub fn install_action(state: Option<&EngineState>) -> Option<InstallAction> {
    let EngineState::Missing {
        hint,
        installable: true,
    } = state?
    else {
        return None;
    };
    match hint {
        HintView::VcRedistMissing { .. } => Some(InstallAction {
            prerequisite: PrerequisiteView::VcRedist,
            repair: false,
        }),
        HintView::RuntimeMissing => Some(InstallAction {
            prerequisite: PrerequisiteView::WebView2Runtime,
            repair: false,
        }),
        HintView::RuntimeOutdated { .. } => Some(InstallAction {
            prerequisite: PrerequisiteView::WebView2Runtime,
            repair: true,
        }),
        HintView::FilesMissing => None,
    }
}

/// The install action of `engine` in the service's report.
pub fn engine_install_action(report: Option<&EngineReportView>, engine: EngineType) -> Option<InstallAction> {
    install_action(state_of(report, engine))
}

/// The install action under the row of `row`: the one of the engine the settings chose, when that engine cannot be used.
pub fn row_install_action(
    row: EngineRow,
    settings: &PortalSettings,
    report: Option<&EngineReportView>,
) -> Option<InstallAction> {
    engine_install_action(report, row.value(settings))
}

/// The label of an Install or Repair button.
pub fn install_label(action: InstallAction) -> SharedString {
    tr(if action.repair {
        "Portal.WallpaperSettingPage.Engine.Repair"
    } else {
        "Portal.WallpaperSettingPage.Engine.Install"
    })
}

/// Whether a change moves a select of this page, so the selects must show the broadcast value again (the switches are
/// drawn from the settings and need nothing).
fn needs_refresh(change: &SettingChange) -> bool {
    EngineRow::of(change).is_some()
        || matches!(
            change,
            SettingChange::InputType(_)
                | SettingChange::InputModuleType(_)
                | SettingChange::ScreenType(_)
                | SettingChange::StretchType(_)
        )
}

/// The setting a committed change belongs to when a renderer reads it only when it starts, with the committed value and the
/// value that was stored before; `None` for every other change. The restart prompt follows from these (E12).
pub fn restart_trigger(
    change: &SettingChange,
    previous: &PortalSettings,
    now: &PortalSettings,
) -> Option<(RestartSetting, bool, bool)> {
    match change {
        SettingChange::AllowInvalidCertificates(_) => Some((
            RestartSetting::Certificates,
            now.allow_invalid_certificates,
            previous.allow_invalid_certificates,
        )),
        SettingChange::HardwareAcceleration(_) => Some((
            RestartSetting::HardwareAcceleration,
            now.hardware_acceleration,
            previous.hardware_acceleration,
        )),
        SettingChange::WebViewSmartScreen(_) => Some((
            RestartSetting::SmartScreen,
            now.webview_smartscreen,
            previous.webview_smartscreen,
        )),
        _ => None,
    }
}

/// Whether a committed change moves what Sucrose's own switches are computed from (Hardware Acceleration and the
/// WebView2 SmartScreen setting), so the Arguments editors must ask for their read-only rows again.
fn refreshes_own_switches(change: &SettingChange) -> bool {
    matches!(
        change,
        SettingChange::HardwareAcceleration(_) | SettingChange::WebViewSmartScreen(_)
    )
}

impl EventEmitter<NoteButton> for WallpaperPage {}

/// The Wallpaper settings page.
pub struct WallpaperPage {
    link: ServiceLink,
    settings: Option<PortalSettings>,
    engines: Option<EngineReportView>,
    /// The engine of each wallpaper that runs now, as the service last reported: which settings need the restart prompt.
    running: Vec<EngineType>,
    /// The Arguments editor in the CEF row's footer.
    arguments: Entity<ArgumentsEditor>,
    /// The Arguments editor in the WebView2 row's footer.
    web_arguments: Entity<ArgumentsEditor>,
    connected: bool,
    /// One select per [`EngineRow`], in the order of [`EngineRow::ALL`].
    selects: [ChoiceSelect<EngineType>; EngineRow::ALL.len()],
    /// The Interaction Method select.
    input_type: ChoiceSelect<InputType>,
    /// The Interaction Module select (RawInput only).
    input_module: ChoiceSelect<InputModuleType>,
    /// The Screen Layout select.
    screen_layout: ChoiceSelect<ScreenArea>,
    /// The Stretch Mode select.
    stretch: ChoiceSelect<Stretch>,
    /// The state of the desktop icons, as the service last read it.
    icons: DesktopIcons,
    /// The OS the page is drawn for, a value of `std::env::consts::OS`: which texts and lines it shows.
    os: &'static str,
    /// Whether a change of the desktop icons is asked about first: the OS applies it by restarting its file manager
    /// (`Platform::desktop_icons_setting` answers), which macOS does (D-42).
    icons_confirm: bool,
    /// Whether this OS can hide the desktop icons (`Capabilities::desktop_icons`).
    icons_supported: bool,
    /// Whether this OS can keep the system awake (`Capabilities::keep_awake`).
    awake_supported: bool,
    /// Whether this OS can set the desktop picture (`Capabilities::os_wallpaper`).
    os_wallpaper_supported: bool,
    /// Whether this OS can turn its desktop slideshow off (`Capabilities::os_slideshow`).
    slideshow_supported: bool,
    /// What the service told the OS has not allowed (06-69); the notes under Interaction Method follow it.
    permissions: PermissionsView,
    /// Whether the desktop picture that shows now can be brought back (`Platform::os_wallpaper_restorable`), asked when
    /// Background Image is turned on.
    restorable: fn() -> bool,
    _subscriptions: Vec<Subscription>,
}

impl WallpaperPage {
    /// A page that shows skeletons until the service reports the settings.
    pub fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let selects = EngineRow::ALL.map(|_| choice_select(Vec::new(), None, window, cx));
        let arguments = {
            let link = link.clone();
            cx.new(|_| ArgumentsEditor::new(link, EngineType::CefSharpLive))
        };
        let web_arguments = {
            let link = link.clone();
            cx.new(|_| ArgumentsEditor::new(link, EngineType::WebViewLive))
        };
        let input_type = choice_select(input_type_choices(), None, window, cx);
        let input_module = choice_select(input_module_choices(), None, window, cx);
        let screen_layout = choice_select(screen_layout_choices(), None, window, cx);
        let stretch = choice_select(stretch_choices(), None, window, cx);
        // Read once, like the other capabilities: where this OS cannot do a thing, its row says so (D-002).
        let capabilities = sucrose_platform::current().capabilities();
        let mut subscriptions: Vec<Subscription> = EngineRow::ALL
            .into_iter()
            .map(|row| {
                on_choice(&selects[row.index()], window, cx, move |this, engine, _, _| {
                    this.send(row.change(engine));
                })
            })
            .collect();
        subscriptions.push(on_choice(&input_type, window, cx, |this, input, _, _| {
            this.send(SettingChange::InputType(input));
        }));
        subscriptions.push(on_choice(&input_module, window, cx, |this, module, _, _| {
            this.send(SettingChange::InputModuleType(module));
        }));
        subscriptions.push(on_choice(&screen_layout, window, cx, |this, area, _, _| {
            this.send(SettingChange::ScreenType(area));
        }));
        subscriptions.push(on_choice(&stretch, window, cx, |this, stretch, _, _| {
            this.send(SettingChange::StretchType(stretch));
        }));
        Self {
            link,
            settings: None,
            engines: None,
            running: Vec::new(),
            arguments,
            web_arguments,
            connected: false,
            selects,
            input_type,
            input_module,
            screen_layout,
            stretch,
            icons: DesktopIcons::default(),
            os: std::env::consts::OS,
            icons_confirm: sucrose_platform::current().desktop_icons_setting().is_some(),
            icons_supported: capabilities.desktop_icons,
            awake_supported: capabilities.keep_awake,
            os_wallpaper_supported: capabilities.os_wallpaper,
            slideshow_supported: capabilities.os_slideshow,
            permissions: PermissionsView::default(),
            restorable: || sucrose_platform::current().os_wallpaper_restorable(),
            _subscriptions: subscriptions,
        }
    }

    /// The page as it is on the OS `os`, whatever machine the test runs on: the capabilities that OS reports, whether it
    /// asks before it hides the desktop icons, and a desktop picture that can be brought back.
    #[cfg(test)]
    pub(crate) fn as_on(&mut self, os: &'static str) {
        self.os = os;
        self.icons_supported = os != "linux";
        self.awake_supported = os != "linux";
        self.os_wallpaper_supported = os != "linux";
        self.slideshow_supported = os == "windows";
        self.icons_confirm = os == "macos";
        self.restorable = || true;
    }

    /// A text that names the OS: Windows keeps the key it always had, macOS and Linux have one of their own that is
    /// filled with the name of the OS (D-52 item 8).
    pub fn os_text(&self, windows_key: &str, os_key: &str) -> SharedString {
        if self.os == "windows" {
            tr(windows_key)
        } else {
            tr_with(os_key, &[("os", &os_display(self.os))])
        }
    }

    /// The line a row carries where this OS lacks its feature.
    fn unsupported_text(&self) -> SharedString {
        tr_with(
            "Portal.WallpaperSettingPage.NotSupported",
            &[("os", &os_display(self.os))],
        )
    }

    /// Whether the service is connected.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected != connected {
            self.connected = connected;
            for editor in self.editors() {
                editor.update(cx, |editor, cx| editor.set_connected(connected, cx));
            }
            cx.notify();
        }
    }

    /// The service reported what runs (Welcome and Runtime): the engines whose wallpapers a restart prompt may name.
    pub fn set_runtime(&mut self, runtime: &RuntimeState, cx: &mut Context<Self>) {
        self.running = runtime.running_engines.iter().map(|(_, engine)| *engine).collect();
        for editor in self.editors() {
            let running = self.running.clone();
            editor.update(cx, |editor, _| editor.set_running(running));
        }
    }

    /// The Arguments editors of the page: CEF's, then WebView2's.
    fn editors(&self) -> [&Entity<ArgumentsEditor>; 2] {
        [&self.arguments, &self.web_arguments]
    }

    /// The editor of the switches of `engine`, when the engine has one.
    fn editor_of(&self, engine: EngineType) -> Option<&Entity<ArgumentsEditor>> {
        match engine {
            EngineType::CefSharpLive => Some(&self.arguments),
            EngineType::WebViewLive => Some(&self.web_arguments),
            _ => None,
        }
    }

    /// The service sent the switches of an engine: the editor of that engine shows them.
    pub fn on_arguments(
        &mut self,
        engine: EngineType,
        lists: [Vec<SwitchView>; 3],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let [user, sucrose, defaults] = lists;
        if let Some(editor) = self.editor_of(engine) {
            editor.update(cx, |editor, cx| {
                editor.on_arguments(user, sucrose, defaults, window, cx)
            });
        }
    }

    /// The service stored a list of switches of `engine` (Changed): its draft shows it and the restart prompt may follow.
    pub fn on_arguments_saved(
        &mut self,
        engine: EngineType,
        list: &[SwitchView],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = self.editor_of(engine) {
            editor.update(cx, |editor, cx| editor.on_saved(list, window, cx));
        }
    }

    /// The service refused a change: a list of switches that was sent stays in the draft.
    pub fn on_rejected(&mut self, change: &SettingChange, cx: &mut Context<Self>) {
        if let Some((engine, _)) = saved_list(change)
            && let Some(editor) = self.editor_of(engine)
        {
            editor.update(cx, |editor, cx| editor.on_rejected(cx));
        }
    }

    /// What the service told the OS has not allowed; the notes under Interaction Method follow it.
    pub fn set_permissions(&mut self, view: &PermissionsView, cx: &mut Context<Self>) {
        if self.permissions != *view {
            self.permissions = view.clone();
            cx.notify();
        }
    }

    /// The notes of input and focus under Interaction Method, on macOS (D-11, D-13, D-26), in the order of the table of
    /// the UI-SPEC: Input Monitoring while the method the page shows has the keyboard, the offer about Accessibility or
    /// the granted line, and the reveal of the desktop while the method has the mouse. The method counts as the page
    /// shows it, so a change takes a note away before the service tells the causes again.
    fn permission_notes(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notes = Vec::new();
        if self.os != "macos" {
            return notes;
        }
        let method = self.settings.as_ref().map(|settings| settings.input_type);
        let keyboard = matches!(method, Some(InputType::OnlyKeyboard | InputType::MouseKeyboard));
        let mouse = matches!(method, Some(InputType::OnlyMouse | InputType::MouseKeyboard));
        let causes = &self.permissions.causes;
        let holds = |cause| causes.contains(&cause);
        let id = "wallpaper-input-monitoring-note";
        if keyboard && holds(PermissionCause::InputMonitoringDenied) {
            let open = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NoteButton(SettingsPane::InputMonitoring)));
            notes.push(permission_note(
                id,
                NoteLook::Warning,
                permission_text(PermissionCause::InputMonitoringDenied),
                Some((tr("Portal.Permission.OpenSettings"), Box::new(open))),
                window,
                cx,
            ));
        } else if keyboard && holds(PermissionCause::InputMonitoringNotAsked) {
            notes.push(permission_note(
                id,
                NoteLook::Info,
                permission_text(PermissionCause::InputMonitoringNotAsked),
                None,
                window,
                cx,
            ));
        }
        let grant = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NoteButton(SettingsPane::Accessibility)));
        notes.extend(accessibility_line(
            "wallpaper-accessibility-note",
            causes,
            Box::new(grant),
            window,
            cx,
        ));
        if mouse && holds(PermissionCause::RevealDesktop) {
            let open = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NoteButton(SettingsPane::DesktopAndDock)));
            notes.push(permission_note(
                "wallpaper-reveal-note",
                NoteLook::Info,
                permission_text(PermissionCause::RevealDesktop),
                Some((tr("Portal.Permission.OpenSettings"), Box::new(open))),
                window,
                cx,
            ));
        }
        notes
    }

    /// The service reported every setting (Welcome): every select shows its engine.
    pub fn load(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(settings.clone());
        for editor in self.editors() {
            editor.update(cx, |editor, _| editor.request());
        }
        self.refresh(window, cx);
        cx.notify();
    }

    /// A setting changed or its change was refused: the select of `change` shows its broadcast value again.
    pub fn on_setting(
        &mut self,
        settings: &PortalSettings,
        change: &SettingChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.settings.replace(settings.clone());
        // The change is saved before the prompt opens, whatever the answer (UI-SPEC). A refused change leaves the
        // settings as they were, so it never prompts.
        if let Some(previous) = previous
            && let Some((setting, committed, stored)) = restart_trigger(change, &previous, settings)
            && should_prompt(setting, &committed, &stored, &self.running)
        {
            let engines = affected_engines(setting, &self.running);
            open_restart_prompt(setting, engines, self.link.clone(), window, cx);
        }
        if needs_refresh(change) {
            self.refresh(window, cx);
        }
        // Sucrose's own switches follow Hardware Acceleration and the SmartScreen setting (the read-only rows of the
        // editor).
        if refreshes_own_switches(change) {
            for editor in self.editors() {
                editor.update(cx, |editor, _| editor.request());
            }
        }
        // The switches and the checkbox are drawn from `settings`, so they show the broadcast value again by themselves.
        cx.notify();
    }

    /// The service sent the engine report: the choices follow it.
    pub fn set_engines(&mut self, report: &EngineReportView, window: &mut Window, cx: &mut Context<Self>) {
        self.engines = Some(report.clone());
        self.refresh(window, cx);
        cx.notify();
    }

    /// The service answered the question about the desktop icons or a change of them. Returns whether the Portal must tell
    /// the user the change was not carried out (the checkbox shows the real state).
    pub fn on_desktop_icons(&mut self, visible: Option<bool>, failed: bool, cx: &mut Context<Self>) -> bool {
        let tell = self.icons.answer(visible, failed);
        cx.notify();
        tell
    }

    /// What the Hide desktop icons checkbox is drawn from now, for the tests of the event routing.
    #[cfg(test)]
    pub fn desktop_icons(&self) -> DesktopIcons {
        self.icons
    }

    /// The page was opened: look at the engines again, so an engine installed meanwhile shows as installed, and read the
    /// state of the desktop icons, which the user can change outside Sucrose.
    pub fn on_opened(&self, cx: &App) {
        if self.state() == ControlState::Enabled {
            if self.icons_supported {
                self.link.send(PortalRequest::GetDesktopIcons);
            }
            self.link.send(PortalRequest::DetectEngines);
            for editor in self.editors() {
                editor.read(cx).request();
            }
        }
    }

    /// Whether the keyboard is in a select of this page (Escape then belongs to the select).
    pub fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.selects
            .iter()
            .any(|select| select.read(cx).focus_handle(cx).contains_focused(window, cx))
            || self.input_type.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.input_module.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self
                .screen_layout
                .read(cx)
                .focus_handle(cx)
                .contains_focused(window, cx)
            || self.stretch.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.editors().iter().any(|editor| editor.read(cx).focused(window, cx))
    }

    /// The language changed: every select holds its options in the new language again, with the same value chosen, and the
    /// boxes of the argument editors carry their hints in it.
    pub fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        set_choices(&self.input_type, input_type_choices(), window, cx);
        set_choices(&self.input_module, input_module_choices(), window, cx);
        set_choices(&self.screen_layout, screen_layout_choices(), window, cx);
        set_choices(&self.stretch, stretch_choices(), window, cx);
        self.refresh(window, cx);
        for editor in [&self.arguments, &self.web_arguments] {
            editor.update(cx, |editor, cx| editor.rebuild_labels(window, cx));
        }
        cx.notify();
    }

    /// The values the selects show now, for the live switch test.
    #[cfg(test)]
    pub fn selection_snapshot(&self, cx: &App) -> Vec<String> {
        let mut shown: Vec<String> = self
            .selects
            .iter()
            .map(|select| format!("{:?}", select.read(cx).selected_value()))
            .collect();
        shown.extend([
            format!("{:?}", self.input_type.read(cx).selected_value()),
            format!("{:?}", self.input_module.read(cx).selected_value()),
            format!("{:?}", self.screen_layout.read(cx).selected_value()),
            format!("{:?}", self.stretch.read(cx).selected_value()),
        ]);
        shown
    }

    /// Puts the choices and the broadcast engine into every select, without telling anyone.
    fn refresh(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        for row in EngineRow::ALL {
            let stored = row.value(settings);
            let items = engine_choices(row, self.engines.as_ref(), stored, self.os);
            let select = &self.selects[row.index()];
            set_choices(select, items, window, cx);
            show_choice(select, &stored, window, cx);
        }
        show_choice(&self.input_type, &settings.input_type, window, cx);
        show_choice(&self.input_module, &settings.input_module_type, window, cx);
        show_choice(&self.screen_layout, &settings.screen_type, window, cx);
        show_choice(&self.stretch, &settings.stretch, window, cx);
    }

    /// Sends `change`; the selects keep showing the broadcast value until the service answers.
    fn send(&self, change: SettingChange) {
        if self.state() == ControlState::Enabled {
            self.link.send(PortalRequest::Change(change));
        }
    }

    fn state(&self) -> ControlState {
        control_state(self.settings.is_some(), self.connected)
    }

    /// Asks the service to turn Windows Slideshow (the legacy `DisableSlideshowLive`) on or off. The switch shows the
    /// broadcast value, so a refused change shows it off again.
    pub fn request_windows_slideshow(&self, on: bool) {
        if self.slideshow_supported {
            self.send(SettingChange::DisableSlideshowLive(on));
        }
    }

    /// Asks the service to turn Background Image on or off.
    pub fn request_background_image(&self, on: bool) {
        if self.os_wallpaper_supported {
            self.send(SettingChange::WallpaperBackgroundImage(on));
        }
    }

    /// Asks the service to store the Disable Windows slideshow checkbox of Background Image (its own key).
    pub fn request_disable_slideshow(&self, on: bool) {
        if self.slideshow_supported {
            self.send(SettingChange::DisableSlideshow(on));
        }
    }

    /// What the Windows Slideshow switch shows now, for the tests of the event routing.
    #[cfg(test)]
    pub fn windows_slideshow(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.disable_slideshow_live)
    }

    /// What the Background Image switch shows now, for the tests of the event routing.
    #[cfg(test)]
    pub fn background_image(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.wallpaper_background_image)
    }

    /// A switch that shows `checked` and sends the change of `flag`.
    fn switch(&self, flag: Flag, checked: bool, cx: &mut Context<Self>) -> Switch {
        let (id, title, _) = flag.keys();
        Switch::new(id)
            .checked(checked)
            .disabled(self.state().disabled())
            .accessibility_label(label_text(title))
            .on_click(cx.listener(move |this, value: &bool, _, _| this.send(flag.change(*value))))
    }

    /// The Wallpaper group: Interaction Method with its module and desktop-focus options in the footer, the Screen
    /// Layout and Stretch Mode selects, then the Loop Mode, Shuffle Mode and Hardware Acceleration switches (the legacy
    /// order). Both selects apply to the running wallpaper at once.
    fn wallpaper_group(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state();
        let settings = self.settings.clone();
        let input_desktop = tr("Portal.WallpaperSettingPage.InputMode.InputDesktop");
        let mut interaction = SettingRow::new(
            tr("Portal.WallpaperSettingPage.InputMode"),
            Some(tr("Portal.WallpaperSettingPage.InputMode.Description")),
        )
        .control(select_box(&self.input_type, state.disabled()), SELECT_WIDTH)
        .footer(footer_line(
            label_text("Portal.WallpaperSettingPage.InputMode.InputModule"),
            select_box(&self.input_module, state.disabled()),
        ))
        .footer(named(
            &input_desktop,
            Checkbox::new("wallpaper-input-desktop")
                // The mark is for the view tests, which look where the box stands.
                .debug_selector(|| "wallpaper-input-desktop".to_owned())
                .label(input_desktop.clone())
                .checked(settings.as_ref().is_some_and(|s| s.input_desktop))
                .disabled(state.disabled())
                .on_click(cx.listener(|this, value: &bool, _, _| this.send(SettingChange::InputDesktop(*value)))),
        ));
        // Right under the checkbox that asks whether the desktop has the focus.
        if let Some(notes) = note_stack(self.permission_notes(window, cx)) {
            interaction = interaction.footer(notes);
        }
        let interaction = interaction
            .footer(self.desktop_icons_checkbox(state, cx))
            .footer(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if self.icons_supported {
                        tr(icons_hint_key(self.os))
                    } else {
                        self.unsupported_text()
                    }),
            )
            .state(state)
            .build(cx);
        let screen_layout = SettingRow::new(
            tr("Portal.WallpaperSettingPage.ScreenLayout"),
            Some(tr("Portal.WallpaperSettingPage.ScreenLayout.Description")),
        )
        .control(select_box(&self.screen_layout, state.disabled()), SELECT_WIDTH)
        .state(state)
        .build(cx);
        let stretch = SettingRow::new(
            tr("Portal.WallpaperSettingPage.StretchMode"),
            Some(tr("Portal.WallpaperSettingPage.StretchMode.Description")),
        )
        .control(select_box(&self.stretch, state.disabled()), SELECT_WIDTH)
        .state(state)
        .build(cx);
        let stay_awake = self.stay_awake_row(state, cx);
        let mut rows = vec![interaction, screen_layout, stretch, stay_awake];
        for flag in Flag::ALL {
            let (_, title, description) = flag.keys();
            let on = settings.as_ref().is_some_and(|s| flag.value(s));
            // Windows Slideshow and Background Image sit between Shuffle Mode and Hardware Acceleration (DESK-09).
            if flag == Flag::HardwareAcceleration {
                rows.push(self.windows_slideshow_row(state, cx));
                rows.push(self.background_image_row(state, cx));
            }
            let mut row = SettingRow::new(tr(title), Some(tr(description)))
                .control(self.switch(flag, on, cx), 40.)
                .state(state);
            if flag == Flag::HardwareAcceleration && self.web_view_manages_acceleration() {
                row = row.footer(muted_line(
                    "wallpaper-webkit-acceleration",
                    tr("Portal.WallpaperSettingPage.HardwareAcceleration.WebKit"),
                    cx,
                ));
            }
            rows.push(row.build(cx));
        }
        super::group(tr("Portal.SettingsPage.GroupWallpaper"), rows)
    }

    /// The Hide desktop icons checkbox: ticked while the desktop hides its icons, as the service read it. A click asks the
    /// service to hide or show them, on macOS only after the question about the Finder restart ([`DesktopIconsDialog`]);
    /// the box changes only when the answer comes, so a change that failed shows the real state again.
    fn desktop_icons_checkbox(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let usable = self.icons_supported && self.icons.known();
        let label = tr("Portal.WallpaperSettingPage.InputMode.DesktopIcon");
        named(
            &label,
            Checkbox::new("wallpaper-desktop-icons")
                .label(label.clone())
                .checked(self.icons.hidden())
                .disabled(state.disabled() || !usable)
                // The mark is for the view tests, which press the box with the pointer.
                .debug_selector(|| "wallpaper-desktop-icons".to_string())
                .on_click(cx.listener(|this, value: &bool, window, cx| this.choose_desktop_icons(*value, window, cx))),
        )
    }

    /// The user turned the Hide desktop icons checkbox: ask first where the change restarts Finder, else send it.
    fn choose_desktop_icons(&mut self, hide: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.state() != ControlState::Enabled {
            return;
        }
        if !self.icons_confirm {
            self.send_desktop_icons(hide);
            return;
        }
        let page = cx.weak_entity();
        DesktopIconsDialog::open(hide, window, cx, move |_, cx| {
            page.update(cx, |page, _| page.send_desktop_icons(hide)).ok();
        });
    }

    /// Asks the service to hide (`hide`) or show the desktop icons.
    fn send_desktop_icons(&self, hide: bool) {
        if self.state() == ControlState::Enabled {
            self.link.send(DesktopIcons::request(hide));
        }
    }

    /// The slideshow row: a switch that saves at once. Where this OS has no call that turns its slideshow off the switch is
    /// shown off and the row says so; the stored value stays.
    fn windows_slideshow_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.as_ref().is_some_and(|s| s.disable_slideshow_live);
        let key = "Portal.WallpaperSettingPage.DisableSlideshowLive";
        let title = self.os_text(key, "Portal.WallpaperSettingPage.Slideshow.Os.Title");
        let description = self.os_text(
            "Portal.WallpaperSettingPage.DisableSlideshowLive.Description",
            "Portal.WallpaperSettingPage.Slideshow.Os.Description",
        );
        let switch = Switch::new("wallpaper-windows-slideshow")
            .checked(on && self.slideshow_supported)
            .disabled(state.disabled() || !self.slideshow_supported)
            .accessibility_label(if self.os == "windows" {
                label_text(key)
            } else {
                title.clone()
            })
            .on_click(cx.listener(|this, value: &bool, _, _| this.request_windows_slideshow(*value)));
        let mut row = SettingRow::new(title, Some(description))
            .control(marked("wallpaper-windows-slideshow", switch), 40.)
            .state(state);
        if !self.slideshow_supported {
            row = row.status(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.unsupported_text()),
            );
        }
        row.build(cx)
    }

    /// The Background Image row: a switch that saves at once, on macOS after a warning when the picture that shows cannot
    /// be brought back, with the Disable slideshow checkbox in its footer (a key of its own). Where this OS cannot set the
    /// desktop picture both are off and the row says so; where it only has no call for its slideshow the checkbox is off
    /// with that line below it. macOS also says what its lock screen shows (D-24).
    fn background_image_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.settings.as_ref();
        let on = settings.is_some_and(|s| s.wallpaper_background_image);
        let title = "Portal.WallpaperSettingPage.BackgroundImage";
        let switch = Switch::new("wallpaper-background-image")
            .checked(on && self.os_wallpaper_supported)
            .disabled(state.disabled() || !self.os_wallpaper_supported)
            .accessibility_label(label_text(title))
            .on_click(cx.listener(|this, value: &bool, window, cx| this.choose_background_image(*value, window, cx)));
        let label = self.os_text(
            "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow",
            "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow.Os",
        );
        let checkbox = named(
            &label,
            Checkbox::new("wallpaper-background-disable-slideshow")
                .label(label.clone())
                .checked(settings.is_some_and(|s| s.disable_slideshow) && self.slideshow_supported)
                .disabled(state.disabled() || !self.slideshow_supported)
                .debug_selector(|| "wallpaper-background-disable-slideshow".to_string())
                .on_click(cx.listener(|this, value: &bool, _, _| this.request_disable_slideshow(*value))),
        );
        let muted = cx.theme().muted_foreground;
        let mut row = SettingRow::new(
            tr(title),
            Some(tr("Portal.WallpaperSettingPage.BackgroundImage.Description")),
        )
        .control(marked("wallpaper-background-image", switch), 40.)
        .footer(checkbox)
        .state(state);
        if !self.os_wallpaper_supported {
            row = row.status(div().text_xs().text_color(muted).child(self.unsupported_text()));
        } else if !self.slideshow_supported {
            row = row.footer(div().text_xs().text_color(muted).child(self.unsupported_text()));
        }
        if self.os == "macos" {
            row = row.footer(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(tr("Portal.WallpaperSettingPage.BackgroundImage.LockHint")),
            );
        }
        row.build(cx)
    }

    /// The user turned the Background Image switch. Turning it on over a picture the OS cannot bring back asks first
    /// (D-25, [`BackgroundImageDialog`]); every other turn is sent at once.
    fn choose_background_image(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let asks = on && self.os_wallpaper_supported && self.state() == ControlState::Enabled && !(self.restorable)();
        if !asks {
            self.request_background_image(on);
            return;
        }
        let page = cx.weak_entity();
        BackgroundImageDialog::open(window, cx, move |_, cx| {
            page.update(cx, |page, _| page.request_background_image(true)).ok();
        });
    }

    /// The Stay Awake row: a switch that saves at once. Where this OS cannot keep the system awake the switch is off and
    /// the row says so.
    fn stay_awake_row(&self, state: ControlState, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.as_ref().is_some_and(|s| s.stay_awake);
        let title = "Portal.WallpaperSettingPage.StayAwake";
        let switch = Switch::new("wallpaper-stay-awake")
            .checked(on && self.awake_supported)
            .disabled(state.disabled() || !self.awake_supported)
            .accessibility_label(label_text(title))
            .on_click(cx.listener(|this, value: &bool, _, _| this.send(SettingChange::StayAwake(*value))));
        let mut row = SettingRow::new(tr(title), Some(tr("Portal.WallpaperSettingPage.StayAwake.Description")))
            .control(switch, 40.)
            .state(state);
        if !self.awake_supported {
            row = row.status(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(not_supported_text()),
            );
        }
        row.build(cx)
    }

    /// The row of `row`: title, description and the engine select; when the chosen engine cannot be used the footer
    /// opens by itself with the Warning alert.
    fn engine_row(&self, row: EngineRow, cx: &App) -> AnyElement {
        let state = self.state();
        let (title, description) = row.keys();
        let mut built = SettingRow::new(tr(title), Some(tr(description)))
            .control(select_box(&self.selects[row.index()], state.disabled()), SELECT_WIDTH)
            .state(state);
        let alert = self
            .settings
            .as_ref()
            .and_then(|settings| row_alert(row, settings, self.engines.as_ref(), self.os));
        if let Some(text) = alert {
            built = built.footer(warning_alert(row, text, self.alert_button(row), cx));
        }
        if row == EngineRow::Video && self.chose_built_in_video_on_macos() {
            // The status line only while the player is ready: the alert above speaks for every other state.
            let line = status_line(
                EngineType::NebulaLive,
                state_of(self.engines.as_ref(), EngineType::NebulaLive),
                self.os,
            );
            if matches!(line, StatusLine::Ready { .. }) {
                built = built.status(status_view(&line, cx));
            }
            built = built.footer(marked(
                "wallpaper-codec-note",
                label_info_alert(tr("Portal.WallpaperSettingPage.Engine.Hint.CodecBuiltIn"), cx),
            ));
        }
        built.build(cx)
    }

    /// Whether the Video Player is the built-in one of a Mac, which cannot decode every video (UI-SPEC, Engines on macOS).
    fn chose_built_in_video_on_macos(&self) -> bool {
        self.os == "macos"
            && self
                .settings
                .as_ref()
                .is_some_and(|settings| settings.video_engine == EngineType::NebulaLive)
    }

    /// The button the alert of `row` ends in: Open Release Page for an engine without a build for this Mac, else Install or
    /// Repair when the service can install the missing part (UI-SPEC E3).
    fn alert_button(&self, row: EngineRow) -> Option<AnyElement> {
        let settings = self.settings.as_ref()?;
        let state = state_of(self.engines.as_ref(), row.value(settings))?;
        if lacks_a_build(state, self.os) {
            return Some(release_page_button(row));
        }
        let action = row_install_action(row, settings, self.engines.as_ref())?;
        let link = self.link.clone();
        let button = Button::new(match row {
            EngineRow::Gif => "engine-install-gif",
            EngineRow::Video => "engine-install-video",
            EngineRow::Url => "engine-install-url",
            EngineRow::Web => "engine-install-web",
            EngineRow::YouTube => "engine-install-youtube",
            EngineRow::Application => "engine-install-application",
        })
        .small()
        .outline()
        .label(install_label(action))
        .on_click(move |_, window, cx| {
            open_install_dialog(action.prerequisite, link.clone(), window, cx);
        });
        Some(button.into_any_element())
    }

    /// The Allow invalid certificates row: one global switch for both web engines, off by default, with the info hint
    /// that turning it on matches the classic app and is less secure (D-12). The service saves it; the restart prompt
    /// follows the broadcast.
    fn certificates_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state();
        let on = self.settings.as_ref().is_some_and(|s| s.allow_invalid_certificates);
        let switch = Switch::new("web-certificates")
            .checked(on)
            .disabled(state.disabled())
            .accessibility_label(tr("Portal.WallpaperSettingPage.Certificates"))
            .on_click(cx.listener(|this, value: &bool, _, _| {
                this.send(SettingChange::AllowInvalidCertificates(*value));
            }));
        SettingRow::new(
            tr("Portal.WallpaperSettingPage.Certificates"),
            Some(tr("Portal.WallpaperSettingPage.Certificates.Description")),
        )
        .control(switch, 40.)
        .footer(info_alert(tr("Portal.WallpaperSettingPage.Certificates.Hint"), cx))
        .state(state)
        .build(cx)
    }

    /// The WebView2 SmartScreen row (D-041): a switch under the WebView2 row, off by default, with the info hint that on
    /// sends the wallpaper's address to Microsoft and can make a quick switch slow. The service saves it; the restart
    /// prompt follows the broadcast. SmartScreen is a part of Windows: on macOS the switch is off limits, shows the stored
    /// value and the row says so in place of the hint (D-22).
    fn smartscreen_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state();
        let mac = self.os == "macos";
        let on = self.settings.as_ref().is_some_and(|s| s.webview_smartscreen);
        let switch = Switch::new("web-smartscreen")
            .checked(on)
            .disabled(state.disabled() || mac)
            .accessibility_label(tr("Portal.WallpaperSettingPage.SmartScreen"))
            .on_click(cx.listener(|this, value: &bool, _, _| {
                this.send(SettingChange::WebViewSmartScreen(*value));
            }));
        let footer = if mac {
            muted_line("wallpaper-smartscreen-unsupported", self.unsupported_text(), cx)
        } else {
            info_alert(tr("Portal.WallpaperSettingPage.SmartScreen.Hint"), cx)
        };
        SettingRow::new(
            tr("Portal.WallpaperSettingPage.SmartScreen"),
            Some(tr("Portal.WallpaperSettingPage.SmartScreen.Description")),
        )
        .control(marked("wallpaper-smartscreen", switch), 40.)
        .footer(footer)
        .state(state)
        .build(cx)
    }

    /// The row of one web engine: its title, its status line and its Arguments editor (UI-SPEC E2, E4). WKWebView takes no
    /// switches (D-22): its row says what it is and that there is nothing to edit, in place of the editor. The stored list
    /// of the WebView2 switches is left as it is.
    fn web_engine_row(&self, engine: EngineType, editor: &Entity<ArgumentsEditor>, cx: &App) -> AnyElement {
        let line = status_line(engine, state_of(self.engines.as_ref(), engine), self.os);
        let row = SettingRow::new(tr(engine_label_key(engine, self.os)), None)
            .status(status_view(&line, cx))
            .state(self.state());
        let row = if engine == EngineType::WebViewLive && self.os == "macos" {
            row.footer(muted_line(
                "wallpaper-webkit-note",
                tr("Portal.WallpaperSettingPage.Engine.WebKit.Note"),
                cx,
            ))
            .footer(muted_line(
                "wallpaper-webkit-no-arguments",
                tr("Portal.WallpaperSettingPage.Engine.WebKit.NoArguments"),
                cx,
            ))
        } else {
            row.footer(editor.clone())
        };
        row.build(cx)
    }

    /// Whether a WKWebView wallpaper can run on a Mac: a type whose engine setting is WKWebView, which the report offers for
    /// it. WKWebView has no switch for hardware acceleration.
    fn web_view_manages_acceleration(&self) -> bool {
        let (Some(settings), Some(report)) = (&self.settings, &self.engines) else {
            return false;
        };
        self.os == "macos"
            && EngineRow::ALL.into_iter().any(|row| {
                row.value(settings) == EngineType::WebViewLive
                    && report
                        .offered
                        .iter()
                        .any(|offered| offered.kind == row.kind() && offered.engines.contains(&EngineType::WebViewLive))
            })
    }

    /// The Web Engine Settings group: the certificate switch, then the WebView2 row, the WebView2 SmartScreen switch
    /// directly under it, and the CEF row; each engine row has its status line and its own Arguments editor.
    fn web_engines_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let certificates = self.certificates_row(cx);
        let webview2 = self.web_engine_row(EngineType::WebViewLive, &self.web_arguments, cx);
        let smartscreen = self.smartscreen_row(cx);
        let cef = self.web_engine_row(EngineType::CefSharpLive, &self.arguments, cx);
        super::group(
            tr("Portal.WallpaperSettingPage.WebEngines"),
            vec![certificates, webview2, smartscreen, cef],
        )
    }
}

/// The button of an alert about an engine without a build for this Mac: it opens the release page in the browser. The
/// address is a constant of the Portal, never a text of the report.
fn release_page_button(row: EngineRow) -> AnyElement {
    let id = match row {
        EngineRow::Gif => "wallpaper-release-page-gif",
        EngineRow::Video => "wallpaper-release-page-video",
        EngineRow::Url => "wallpaper-release-page-url",
        EngineRow::Web => "wallpaper-release-page-web",
        EngineRow::YouTube => "wallpaper-release-page-youtube",
        EngineRow::Application => "wallpaper-release-page-application",
    };
    let button = Button::new(id)
        .small()
        .outline()
        .label(tr("Portal.WallpaperSettingPage.Engine.Hint.OpenRelease"))
        .on_click(|_, _, cx| open_link(urls::RELEASES, cx));
    marked(id, button)
}

/// The Warning alert of an engine row: the warning icon and the text on the warning fill (UI-SPEC E1).
/// It ends in `button` when there is something the user can do there ([`WallpaperPage::alert_button`]).
fn warning_alert(row: EngineRow, text: SharedString, button: Option<AnyElement>, cx: &App) -> AnyElement {
    let colors = theme::warning_colors(cx);
    let id = match row {
        EngineRow::Gif => "engine-alert-gif",
        EngineRow::Video => "engine-alert-video",
        EngineRow::Url => "engine-alert-url",
        EngineRow::Web => "engine-alert-web",
        EngineRow::YouTube => "engine-alert-youtube",
        EngineRow::Application => "engine-alert-application",
    };
    crate::theme::row()
        .id(id)
        .w_full()
        .gap_2()
        .items_start()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.background)
        .child(
            div().flex_none().child(
                Icon::new(IconName::TriangleAlert)
                    .with_size(px(16.))
                    .text_color(colors.icon),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .text_color(cx.theme().foreground)
                .child(text),
        )
        .when_some(button, |alert, button| alert.child(div().flex_none().child(button)))
        .into_any_element()
}

/// A muted line of a row that says what the engine or the OS does not let the user change. `selector` finds it in a view
/// test.
fn muted_line(selector: &'static str, text: SharedString, cx: &App) -> AnyElement {
    marked(
        selector,
        div()
            .w_full()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(text),
    )
}

/// An info alert: the info icon and the text on a quiet fill (UI-SPEC "alert style, info").
pub(super) fn info_alert(text: SharedString, cx: &App) -> AnyElement {
    info_box(text, false, cx)
}

/// [`info_alert`] with its text in the Label size (06-UI-SPEC "Permission note", the Info look).
fn label_info_alert(text: SharedString, cx: &App) -> AnyElement {
    info_box(text, true, cx)
}

fn info_box(text: SharedString, label: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    crate::theme::row()
        .id("info-alert")
        .w_full()
        .gap_2()
        .items_start()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .child(
            div()
                .flex_none()
                .child(Icon::new(IconName::Info).with_size(px(16.)).text_color(theme.info)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .map(|body| if label { body.text_xs() } else { body.text_sm() })
                .text_color(theme.foreground)
                .child(text),
        )
        .into_any_element()
}

/// The status line under a web-engine row title: icon and text, with the version muted (UI-SPEC E2).
fn status_view(line: &StatusLine, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let row = crate::theme::row()
        .gap_2()
        .items_center()
        .text_xs()
        .text_color(theme.muted_foreground);
    match line {
        StatusLine::Checking => row
            .child(Spinner::new().with_size(px(16.)).color(theme.primary))
            .child(tr("Portal.WallpaperSettingPage.Engine.Checking"))
            .into_any_element(),
        StatusLine::Ready { text, version } => row
            .child(
                Icon::new(IconName::CircleCheck)
                    .with_size(px(16.))
                    .text_color(theme.success),
            )
            .child(div().text_color(theme.foreground).child(text.clone()))
            .children(version.clone())
            .into_any_element(),
        StatusLine::Warning { text } => row
            .child(
                Icon::new(IconName::TriangleAlert)
                    .with_size(px(16.))
                    .text_color(theme::warning_colors(cx).icon),
            )
            .child(div().flex_1().min_w_0().child(text.clone()))
            .into_any_element(),
    }
}

impl Render for WallpaperPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::column(
            "settings-wallpaper",
            vec![
                self.wallpaper_group(window, cx),
                super::group(
                    tr("Portal.Area.Extensions"),
                    vec![
                        self.engine_row(EngineRow::Gif, cx),
                        self.engine_row(EngineRow::Video, cx),
                    ],
                ),
                super::group(
                    tr("Portal.Area.Engines"),
                    vec![
                        self.engine_row(EngineRow::Url, cx),
                        self.engine_row(EngineRow::Web, cx),
                        self.engine_row(EngineRow::YouTube, cx),
                        self.engine_row(EngineRow::Application, cx),
                    ],
                ),
                self.web_engines_group(cx),
            ],
        )
    }
}

/// The legacy keys of the rows this page shows, in the order of its rows (`rows::SETTING_ROWS` is checked against it).
#[cfg(test)]
pub const KEYS: &[&str] = &[
    "Portal.WallpaperSettingPage.InputMode",
    "Portal.WallpaperSettingPage.InputMode.InputModule",
    "Portal.WallpaperSettingPage.InputMode.InputDesktop",
    "Portal.WallpaperSettingPage.InputMode.DesktopIcon",
    "Portal.WallpaperSettingPage.ScreenLayout",
    "Portal.WallpaperSettingPage.StretchMode",
    "Portal.WallpaperSettingPage.StayAwake",
    "Portal.WallpaperSettingPage.LoopMode",
    "Portal.WallpaperSettingPage.ShuffleMode",
    "Portal.WallpaperSettingPage.DisableSlideshowLive",
    "Portal.WallpaperSettingPage.BackgroundImage",
    "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow",
    "Portal.WallpaperSettingPage.HardwareAcceleration",
    "Portal.WallpaperSettingPage.GifPlayer",
    "Portal.WallpaperSettingPage.VideoPlayer",
    "Portal.WallpaperSettingPage.UrlPlayer",
    "Portal.WallpaperSettingPage.WebPlayer",
    "Portal.WallpaperSettingPage.YouTubePlayer",
    "Portal.WallpaperSettingPage.ApplicationPlayer",
    "Portal.WallpaperSettingPage.Certificates",
    "Portal.Enum.EngineType.WebView2",
    "Portal.WallpaperSettingPage.SmartScreen",
    "Portal.Enum.EngineType.Cef",
];

#[cfg(test)]
mod tests {
    use sucrose_core::{settings::EngineType, theme::WallpaperType};
    use sucrose_ipc::portal::{
        EngineReportView, EngineState, EngineStateView, OfferedView, PortalRequest, SettingChange,
    };

    use sucrose_core::settings::{InputModuleType, InputType, ScreenArea, Stretch};
    use sucrose_ipc::portal::PortalSettings;

    use super::{
        DesktopIcons, EngineRow, Flag, RestartSetting, StatusLine, alert_text, engine_choices, hint_text,
        input_module_choices, input_type_choices, needs_refresh, refreshes_own_switches, restart_trigger, row_alert,
        row_install_action, screen_layout_choices, should_prompt, status_line, stretch_choices,
    };
    use sucrose_ipc::portal::{FallbackCauseView, FallbackView, HintView};

    fn state(engine: EngineType, state: EngineState) -> EngineStateView {
        EngineStateView { engine, state }
    }

    fn ready() -> EngineState {
        EngineState::Ready { version: None }
    }

    fn missing() -> EngineState {
        EngineState::Missing {
            hint: sucrose_ipc::portal::HintView::FilesMissing,
            installable: false,
        }
    }

    /// A report where mpv and CEF are installed and nothing else is in this build.
    fn round_a() -> EngineReportView {
        EngineReportView {
            engines: vec![
                state(EngineType::MpvPlayerLive, ready()),
                state(EngineType::CefSharpLive, ready()),
                state(
                    EngineType::WebViewLive,
                    EngineState::Unsupported { architecture: false },
                ),
            ],
            supported: vec![WallpaperType::Video, WallpaperType::Web],
            playable: vec![WallpaperType::Video, WallpaperType::Web],
            offered: vec![
                OfferedView {
                    kind: WallpaperType::Video,
                    engines: vec![EngineType::MpvPlayerLive],
                },
                OfferedView {
                    kind: WallpaperType::Web,
                    engines: vec![EngineType::CefSharpLive],
                },
            ],
            fallbacks: Vec::new(),
        }
    }

    /// What a select shows for each option: the label, and the suffix in brackets when there is one.
    fn shown(choices: &[super::Choice<EngineType>]) -> Vec<(EngineType, String, bool)> {
        choices
            .iter()
            .map(|choice| (choice.value, choice.title.to_string(), choice.suffix.is_some()))
            .collect()
    }

    fn settings() -> PortalSettings {
        PortalSettings {
            wallpaper_shuffle: false,
            ..PortalSettings::default()
        }
    }

    #[test]
    fn restart_trigger_of_the_smartscreen_switch_names_it_and_both_values() {
        let before = settings();
        let mut after = settings();
        after.webview_smartscreen = true;

        assert_eq!(
            restart_trigger(&SettingChange::WebViewSmartScreen(true), &before, &after),
            Some((RestartSetting::SmartScreen, true, false))
        );
        assert_eq!(
            restart_trigger(&SettingChange::WebViewSmartScreen(false), &after, &before),
            Some((RestartSetting::SmartScreen, false, true))
        );
    }

    #[test]
    fn own_switches_are_asked_again_after_hardware_acceleration_or_smartscreen_changes() {
        assert!(refreshes_own_switches(&SettingChange::HardwareAcceleration(false)));
        assert!(refreshes_own_switches(&SettingChange::WebViewSmartScreen(true)));
        assert!(!refreshes_own_switches(&SettingChange::AllowInvalidCertificates(true)));
    }

    #[test]
    fn restart_trigger_names_the_setting_and_both_values_of_a_committed_switch() {
        let before = settings();
        let mut after = settings();
        after.allow_invalid_certificates = true;
        after.hardware_acceleration = false;

        assert_eq!(
            restart_trigger(&SettingChange::AllowInvalidCertificates(true), &before, &after),
            Some((RestartSetting::Certificates, true, false))
        );
        assert_eq!(
            restart_trigger(&SettingChange::HardwareAcceleration(false), &before, &after),
            Some((RestartSetting::HardwareAcceleration, false, true))
        );
        assert_eq!(
            restart_trigger(&SettingChange::WallpaperLoop(false), &before, &after),
            None
        );
        assert_eq!(
            restart_trigger(&SettingChange::WebEngine(EngineType::CefSharpLive), &before, &after),
            None
        );
    }

    #[test]
    fn restart_trigger_of_a_refused_change_carries_equal_values_so_nothing_prompts() {
        let same = settings();
        let (setting, committed, stored) =
            restart_trigger(&SettingChange::AllowInvalidCertificates(true), &same, &same).expect("a trigger");

        assert!(!should_prompt(
            setting,
            &committed,
            &stored,
            &[EngineType::CefSharpLive]
        ));
    }

    #[test]
    fn wallpaper_group_the_interaction_method_lists_the_four_legacy_values_in_the_legacy_order() {
        let shown: Vec<(InputType, String)> = input_type_choices()
            .iter()
            .map(|choice| (choice.value, choice.title.to_string()))
            .collect();

        assert_eq!(
            shown,
            [
                (InputType::Close, "Closed".to_owned()),
                (InputType::OnlyMouse, "Mouse Only".to_owned()),
                (InputType::OnlyKeyboard, "Keyboard Only".to_owned()),
                (InputType::MouseKeyboard, "Mouse & Keyboard".to_owned()),
            ]
        );
    }

    #[test]
    fn wallpaper_group_screen_layout_lists_working_area_then_display_bound_and_sends_its_own_change() {
        let shown: Vec<(ScreenArea, String)> = screen_layout_choices()
            .iter()
            .map(|choice| (choice.value, choice.title.to_string()))
            .collect();

        assert_eq!(
            shown,
            [
                (ScreenArea::WorkingArea, "Working Area".to_owned()),
                (ScreenArea::DisplayBound, "Display Bound".to_owned()),
            ]
        );
        assert!(needs_refresh(&SettingChange::ScreenType(ScreenArea::WorkingArea)));
    }

    #[test]
    fn wallpaper_group_stretch_mode_lists_the_four_legacy_values_in_the_legacy_order_and_refreshes_its_select() {
        let shown: Vec<(Stretch, String)> = stretch_choices()
            .iter()
            .map(|choice| (choice.value, choice.title.to_string()))
            .collect();

        assert_eq!(
            shown,
            [
                (Stretch::None, "None".to_owned()),
                (Stretch::Fill, "Fill".to_owned()),
                (Stretch::Uniform, "Uniform".to_owned()),
                (Stretch::UniformToFill, "Uniform to Fill".to_owned()),
            ]
        );
        assert!(needs_refresh(&SettingChange::StretchType(Stretch::Fill)));
        assert!(!needs_refresh(&SettingChange::WallpaperShuffle(true)));
    }

    #[test]
    fn wallpaper_group_the_interaction_module_select_offers_rawinput_only() {
        let shown: Vec<(InputModuleType, String)> = input_module_choices()
            .iter()
            .map(|choice| (choice.value, choice.title.to_string()))
            .collect();

        assert_eq!(shown, [(InputModuleType::RawInput, "RawInput".to_owned())]);
    }

    #[test]
    fn wallpaper_group_the_switches_follow_the_legacy_order_and_send_their_own_change() {
        assert_eq!(
            Flag::ALL,
            [Flag::Loop, Flag::Shuffle, Flag::HardwareAcceleration],
            "Loop Mode, Shuffle Mode, Hardware Acceleration"
        );
        assert_eq!(Flag::Loop.change(false), SettingChange::WallpaperLoop(false));
        assert_eq!(Flag::Shuffle.change(true), SettingChange::WallpaperShuffle(true));
        assert_eq!(
            Flag::HardwareAcceleration.change(false),
            SettingChange::HardwareAcceleration(false)
        );
    }

    #[test]
    fn desktop_icons_failure_reverts_with_toast() {
        let mut icons = DesktopIcons::default();
        assert!(!icons.known(), "nothing is known before the service answers");
        assert!(!icons.hidden());

        // The page opens and reads the desktop: icons shown, so the box is not ticked.
        assert!(!icons.answer(Some(true), false));
        assert!(icons.known() && !icons.hidden());

        // The user ticks it: the box waits for the answer (it is drawn from the state), and a success shows hidden.
        assert!(!icons.answer(Some(false), false));
        assert!(icons.hidden());

        // The next change fails, and its answer carries another state than the box holds (the icons are shown): the box
        // takes the state the desktop is really in although the change failed, and the user is told.
        assert!(
            icons.answer(Some(true), true),
            "a failed change is reported with a toast"
        );
        assert!(
            icons.known() && !icons.hidden(),
            "the box shows the state the answer carried, not the one it held"
        );

        // A desktop whose state cannot be read leaves the box unticked and unusable.
        assert!(!icons.answer(None, false));
        assert!(!icons.known() && !icons.hidden());
    }

    #[test]
    fn desktop_icons_a_click_asks_for_the_opposite_visibility() {
        // Ticking the box hides the icons: visible becomes false.
        assert_eq!(DesktopIcons::request(true), PortalRequest::SetDesktopIcons(false));
        assert_eq!(DesktopIcons::request(false), PortalRequest::SetDesktopIcons(true));
    }

    #[test]
    fn wallpaper_group_each_switch_shows_the_value_the_service_reported() {
        let settings = settings();

        assert!(Flag::Loop.value(&settings));
        assert!(!Flag::Shuffle.value(&settings));
        assert!(Flag::HardwareAcceleration.value(&settings));
    }

    #[test]
    fn wallpaper_group_only_the_changes_of_a_select_refresh_the_selects() {
        assert!(needs_refresh(&SettingChange::InputType(InputType::Close)));
        assert!(needs_refresh(&SettingChange::InputModuleType(
            InputModuleType::RawInput
        )));
        assert!(needs_refresh(&SettingChange::VideoEngine(EngineType::MpvPlayerLive)));
        assert!(!needs_refresh(&SettingChange::WallpaperLoop(false)));
        assert!(!needs_refresh(&SettingChange::InputDesktop(true)));
        assert!(!needs_refresh(&SettingChange::LibraryPagination(5)));
    }

    /// A report of Round B: the built-in GIF renderer, mpv, WebView2 and CEF are in this build and installed; libVLC is not.
    fn round_b() -> EngineReportView {
        let both_web = vec![EngineType::WebViewLive, EngineType::CefSharpLive];
        EngineReportView {
            engines: vec![
                state(EngineType::XavierLive, ready()),
                state(EngineType::MpvPlayerLive, ready()),
                state(EngineType::WebViewLive, ready()),
                state(EngineType::CefSharpLive, ready()),
                state(
                    EngineType::VlcPlayerLive,
                    EngineState::Unsupported { architecture: false },
                ),
            ],
            supported: vec![
                WallpaperType::Gif,
                WallpaperType::Video,
                WallpaperType::Url,
                WallpaperType::Web,
                WallpaperType::YouTube,
            ],
            playable: vec![
                WallpaperType::Gif,
                WallpaperType::Video,
                WallpaperType::Url,
                WallpaperType::Web,
                WallpaperType::YouTube,
            ],
            offered: vec![
                OfferedView {
                    kind: WallpaperType::Gif,
                    engines: vec![
                        EngineType::XavierLive,
                        EngineType::MpvPlayerLive,
                        EngineType::WebViewLive,
                        EngineType::CefSharpLive,
                    ],
                },
                OfferedView {
                    kind: WallpaperType::Video,
                    engines: vec![
                        EngineType::MpvPlayerLive,
                        EngineType::WebViewLive,
                        EngineType::CefSharpLive,
                    ],
                },
                OfferedView {
                    kind: WallpaperType::Url,
                    engines: both_web.clone(),
                },
                OfferedView {
                    kind: WallpaperType::Web,
                    engines: both_web.clone(),
                },
                OfferedView {
                    kind: WallpaperType::YouTube,
                    engines: both_web,
                },
            ],
            fallbacks: Vec::new(),
        }
    }

    #[test]
    fn wallpaper_the_rows_follow_the_legacy_page_order_and_each_one_owns_its_type() {
        assert_eq!(
            EngineRow::ALL.as_slice(),
            [
                EngineRow::Gif,
                EngineRow::Video,
                EngineRow::Url,
                EngineRow::Web,
                EngineRow::YouTube,
                EngineRow::Application
            ]
            .as_slice()
        );
        let kinds: Vec<WallpaperType> = EngineRow::ALL.into_iter().map(EngineRow::kind).collect();
        assert_eq!(
            kinds,
            vec![
                WallpaperType::Gif,
                WallpaperType::Video,
                WallpaperType::Url,
                WallpaperType::Web,
                WallpaperType::YouTube,
                WallpaperType::Application
            ]
        );
        let mut indexes: Vec<usize> = EngineRow::ALL.into_iter().map(EngineRow::index).collect();
        indexes.sort_unstable();
        assert_eq!(
            indexes,
            vec![0, 1, 2, 3, 4, 5],
            "each row has its own select, in the order of ALL"
        );
        for (position, row) in EngineRow::ALL.into_iter().enumerate() {
            assert_eq!(row.index(), position);
        }
    }

    #[test]
    fn wallpaper_the_new_rows_read_and_send_their_own_engine() {
        let mut settings = settings();
        settings.gif_engine = EngineType::XavierLive;
        settings.url_engine = EngineType::WebViewLive;
        settings.youtube_engine = EngineType::CefSharpLive;
        assert_eq!(EngineRow::Gif.value(&settings), EngineType::XavierLive);
        assert_eq!(EngineRow::Url.value(&settings), EngineType::WebViewLive);
        assert_eq!(EngineRow::YouTube.value(&settings), EngineType::CefSharpLive);
        assert_eq!(
            EngineRow::Gif.change(EngineType::XavierLive),
            SettingChange::GifEngine(EngineType::XavierLive)
        );
        assert_eq!(
            EngineRow::Url.change(EngineType::WebViewLive),
            SettingChange::UrlEngine(EngineType::WebViewLive)
        );
        assert_eq!(
            EngineRow::YouTube.change(EngineType::CefSharpLive),
            SettingChange::YouTubeEngine(EngineType::CefSharpLive)
        );
        assert_eq!(EngineRow::Gif.allowed(), EngineType::GIF);
        assert_eq!(EngineRow::Url.allowed(), EngineType::URL);
        assert_eq!(EngineRow::YouTube.allowed(), EngineType::YOUTUBE);
        assert_eq!(
            EngineRow::Gif.keys().0,
            "Portal.WallpaperSettingPage.GifPlayer",
            "the legacy title keys"
        );
        assert_eq!(EngineRow::Url.keys().0, "Portal.WallpaperSettingPage.UrlPlayer");
        assert_eq!(EngineRow::YouTube.keys().0, "Portal.WallpaperSettingPage.YouTubePlayer");
    }

    #[test]
    fn wallpaper_the_gif_player_lists_built_in_webview2_cef_and_mpv_without_a_suffix() {
        let choices = engine_choices(EngineRow::Gif, Some(&round_b()), EngineType::MpvPlayerLive, "windows");

        assert_eq!(
            shown(&choices),
            [
                (EngineType::XavierLive, "Built-in".to_owned(), false),
                (EngineType::WebViewLive, "WebView2".to_owned(), false),
                (EngineType::CefSharpLive, "CEF".to_owned(), false),
                (EngineType::MpvPlayerLive, "mpv".to_owned(), false),
            ],
            "the legacy order of the type, libVLC is not in this build"
        );
    }

    #[test]
    fn wallpaper_the_gif_player_adds_a_stored_libvlc_with_the_not_installed_suffix() {
        let choices = engine_choices(EngineRow::Gif, Some(&round_b()), EngineType::VlcPlayerLive, "windows");

        assert_eq!(
            shown(&choices).last(),
            Some(&(EngineType::VlcPlayerLive, "libVLC".to_owned(), true))
        );
        assert_eq!(choices.len(), 5);
        assert_eq!(choices[4].suffix.as_deref(), Some("Not installed"));
    }

    #[test]
    fn wallpaper_the_gif_player_shows_the_two_legacy_built_in_names_as_one_choice() {
        // Vexana and Xavier are the same renderer (D-10); the Portal writes Xavier, a stored Vexana shows as it.
        let mut settings = settings();
        settings.gif_engine = EngineType::VexanaLive;
        assert_eq!(EngineRow::Gif.value(&settings), EngineType::XavierLive);

        let choices = engine_choices(
            EngineRow::Gif,
            Some(&round_b()),
            EngineRow::Gif.value(&settings),
            "windows",
        );
        assert_eq!(
            shown(&choices)[0],
            (EngineType::XavierLive, "Built-in".to_owned(), false)
        );
        assert_eq!(
            choices
                .iter()
                .filter(|choice| choice.title.as_ref() == "Built-in")
                .count(),
            1
        );
        assert_eq!(row_alert(EngineRow::Gif, &settings, Some(&round_b()), "windows"), None);
    }

    #[test]
    fn wallpaper_the_application_row_follows_youtube_and_reads_and_sends_its_own_engine() {
        assert_eq!(
            EngineRow::ALL.last().copied(),
            Some(EngineRow::Application),
            "the Application Engine row is the last of the Engines group, after YouTube Engine"
        );
        assert_eq!(EngineRow::Application.kind(), WallpaperType::Application);
        assert_eq!(EngineRow::Application.allowed(), EngineType::APPLICATION);
        let mut settings = settings();
        settings.application_engine = EngineType::AuroraLive;
        assert_eq!(EngineRow::Application.value(&settings), EngineType::AuroraLive);
        assert_eq!(
            EngineRow::Application.change(EngineType::AuroraLive),
            SettingChange::ApplicationEngine(EngineType::AuroraLive)
        );
        assert_eq!(
            EngineRow::of(&SettingChange::ApplicationEngine(EngineType::AuroraLive)),
            Some(EngineRow::Application)
        );
        assert_eq!(
            EngineRow::Application.keys(),
            (
                "Portal.WallpaperSettingPage.ApplicationPlayer",
                "Portal.WallpaperSettingPage.ApplicationPlayer.Description"
            ),
            "the legacy title and description keys"
        );
    }

    #[test]
    fn wallpaper_the_application_row_lists_the_application_embedder_as_its_only_choice() {
        // E1 zero-one-many: a type with a single choice still renders its select.
        let without_report = shown(&engine_choices(
            EngineRow::Application,
            None,
            EngineType::AuroraLive,
            "windows",
        ));
        assert_eq!(
            without_report,
            [(EngineType::AuroraLive, "Application embedder".to_owned(), false)]
        );
        let mut report = round_b();
        report.engines.push(state(EngineType::AuroraLive, ready()));
        report.offered.push(OfferedView {
            kind: WallpaperType::Application,
            engines: vec![EngineType::AuroraLive],
        });
        let choices = engine_choices(EngineRow::Application, Some(&report), EngineType::AuroraLive, "windows");
        assert_eq!(
            shown(&choices),
            [(EngineType::AuroraLive, "Application embedder".to_owned(), false)],
            "one choice, installed, no suffix"
        );
    }

    #[test]
    fn wallpaper_the_video_url_and_youtube_rows_list_what_the_report_offers() {
        let report = round_b();
        assert_eq!(
            shown(&engine_choices(
                EngineRow::Video,
                Some(&report),
                EngineType::MpvPlayerLive,
                "windows"
            )),
            [
                (EngineType::WebViewLive, "WebView2".to_owned(), false),
                (EngineType::CefSharpLive, "CEF".to_owned(), false),
                (EngineType::MpvPlayerLive, "mpv".to_owned(), false),
            ]
        );
        for row in [EngineRow::Url, EngineRow::Web, EngineRow::YouTube] {
            assert_eq!(
                shown(&engine_choices(row, Some(&report), EngineType::CefSharpLive, "windows")),
                [
                    (EngineType::WebViewLive, "WebView2".to_owned(), false),
                    (EngineType::CefSharpLive, "CEF".to_owned(), false),
                ],
                "{row:?}"
            );
        }
    }

    #[test]
    fn wallpaper_alert_a_gif_set_to_libvlc_names_the_built_in_fallback_the_service_runs() {
        let mut settings = settings();
        settings.gif_engine = EngineType::VlcPlayerLive;
        let mut report = round_b();
        report.fallbacks = vec![FallbackView {
            kind: WallpaperType::Gif,
            configured: EngineType::VlcPlayerLive,
            playing: EngineType::XavierLive,
            notify: true,
            cause: FallbackCauseView::Unavailable,
        }];

        let alert = row_alert(EngineRow::Gif, &settings, Some(&report), "windows");

        assert_eq!(
            alert.as_deref(),
            Some("libVLC isn't available, so GIF wallpapers play with Built-in for now.")
        );
        assert_eq!(
            row_install_action(EngineRow::Gif, &settings, Some(&report)),
            None,
            "a build without libVLC has nothing to install"
        );
    }

    /// Settings with the built-in video player, and what the service says where mpv and it are installed.
    fn built_in_for_video(state_of_built_in: EngineState) -> (PortalSettings, EngineReportView) {
        let mut settings = settings();
        settings.video_engine = EngineType::NebulaLive;
        let mut report = round_a();
        report.engines.push(state(EngineType::NebulaLive, state_of_built_in));
        (settings, report)
    }

    #[test]
    fn wallpaper_a_codec_fallback_is_no_missing_engine() {
        let running = |cause| {
            vec![FallbackView {
                kind: WallpaperType::Video,
                configured: EngineType::NebulaLive,
                playing: EngineType::MpvPlayerLive,
                notify: true,
                cause,
            }]
        };
        let absent = EngineState::Unsupported { architecture: false };
        for state_of_built_in in [ready(), absent.clone()] {
            let (settings, mut report) = built_in_for_video(state_of_built_in);
            report.fallbacks = running(FallbackCauseView::Codec);
            for os in ["macos", "windows"] {
                assert_eq!(row_alert(EngineRow::Video, &settings, Some(&report), os), None);
            }
        }
        let (settings, mut report) = built_in_for_video(absent);
        report.fallbacks = running(FallbackCauseView::Unavailable);

        assert_eq!(
            row_alert(EngineRow::Video, &settings, Some(&report), "macos").as_deref(),
            Some("Built-in isn't available, so Video wallpapers play with mpv for now.")
        );
    }

    #[test]
    fn wallpaper_rows_set_their_own_engine() {
        assert_eq!(
            EngineRow::Web.change(EngineType::CefSharpLive),
            SettingChange::WebEngine(EngineType::CefSharpLive)
        );
        assert_eq!(
            EngineRow::Video.change(EngineType::MpvPlayerLive),
            SettingChange::VideoEngine(EngineType::MpvPlayerLive)
        );
        for row in EngineRow::ALL {
            assert_eq!(EngineRow::of(&row.change(EngineType::default())), Some(row));
        }
        assert_eq!(EngineRow::of(&SettingChange::AppExit(true)), None);
    }

    #[test]
    fn wallpaper_a_type_with_one_installed_engine_still_lists_it() {
        let choices = engine_choices(EngineRow::Web, Some(&round_a()), EngineType::CefSharpLive, "windows");

        assert_eq!(shown(&choices), [(EngineType::CefSharpLive, "CEF".to_owned(), false)]);
    }

    #[test]
    fn wallpaper_the_stored_engine_is_listed_with_the_not_installed_suffix_when_the_build_has_no_such_engine() {
        let choices = engine_choices(EngineRow::Web, Some(&round_a()), EngineType::WebViewLive, "windows");

        assert_eq!(
            shown(&choices),
            [
                (EngineType::WebViewLive, "WebView2".to_owned(), true),
                (EngineType::CefSharpLive, "CEF".to_owned(), false),
            ],
            "the legacy order, the stored engine marked"
        );
        assert_eq!(choices[0].suffix.as_deref(), Some("Not installed"));
    }

    #[test]
    fn wallpaper_an_offered_engine_that_is_missing_stays_selectable_with_the_suffix() {
        let mut report = round_a();
        report.engines[1].state = missing();
        report.offered[1].engines = vec![EngineType::WebViewLive, EngineType::CefSharpLive];
        report.engines[2].state = ready();

        let choices = engine_choices(EngineRow::Web, Some(&report), EngineType::WebViewLive, "windows");

        assert_eq!(
            shown(&choices),
            [
                (EngineType::WebViewLive, "WebView2".to_owned(), false),
                (EngineType::CefSharpLive, "CEF".to_owned(), true),
            ]
        );
        assert!(
            choices.iter().all(|choice| choice.reason.is_none()),
            "nothing is disabled"
        );
    }

    #[test]
    fn wallpaper_the_video_player_lists_what_the_report_offers_in_the_legacy_order() {
        let mut report = round_a();
        report.offered[0].engines = vec![EngineType::MpvPlayerLive, EngineType::NebulaLive];
        report.engines.push(state(EngineType::NebulaLive, ready()));

        let choices = engine_choices(EngineRow::Video, Some(&report), EngineType::MpvPlayerLive, "windows");

        assert_eq!(
            shown(&choices),
            [
                (EngineType::NebulaLive, "Built-in".to_owned(), false),
                (EngineType::MpvPlayerLive, "mpv".to_owned(), false),
            ]
        );
    }

    #[test]
    fn wallpaper_before_the_report_only_the_stored_engine_is_listed_without_a_suffix() {
        let choices = engine_choices(EngineRow::Video, None, EngineType::MpvPlayerLive, "windows");

        assert_eq!(shown(&choices), [(EngineType::MpvPlayerLive, "mpv".to_owned(), false)]);
    }

    #[test]
    fn wallpaper_an_engine_the_type_never_allowed_is_not_listed_even_when_stored() {
        let choices = engine_choices(EngineRow::Web, Some(&round_a()), EngineType::MpvPlayerLive, "windows");

        assert_eq!(shown(&choices), [(EngineType::CefSharpLive, "CEF".to_owned(), false)]);
    }

    fn vc_missing() -> EngineState {
        EngineState::Missing {
            hint: HintView::VcRedistMissing {
                needed: "14.40.33816.0".to_owned(),
            },
            installable: true,
        }
    }

    #[test]
    fn wallpaper_alert_a_type_set_to_an_engine_this_build_lacks_names_the_fallback_and_has_no_hint() {
        let mut settings = settings();
        settings.web_engine = EngineType::WebViewLive;

        let alert = row_alert(EngineRow::Web, &settings, Some(&round_a()), "windows");

        assert_eq!(
            alert.as_deref(),
            Some("WebView2 isn't available, so Web wallpapers play with CEF for now.")
        );
    }

    #[test]
    fn wallpaper_alert_the_running_fallback_wins_over_the_guess() {
        let mut settings = settings();
        settings.web_engine = EngineType::WebViewLive;
        let mut report = round_a();
        report.engines.push(state(EngineType::VlcPlayerLive, ready()));
        report.offered[1].engines = vec![EngineType::VlcPlayerLive, EngineType::CefSharpLive];
        report.fallbacks = vec![FallbackView {
            kind: WallpaperType::Web,
            configured: EngineType::WebViewLive,
            playing: EngineType::CefSharpLive,
            notify: true,
            cause: FallbackCauseView::Unavailable,
        }];

        let alert = row_alert(EngineRow::Web, &settings, Some(&report), "windows");

        assert_eq!(
            alert.as_deref(),
            Some("WebView2 isn't available, so Web wallpapers play with CEF for now.")
        );
    }

    #[test]
    fn wallpaper_alert_a_missing_prerequisite_adds_its_hint_and_nothing_plays_instead() {
        let mut report = round_a();
        report.engines[1].state = vc_missing();
        let settings = settings();

        let alert = row_alert(EngineRow::Web, &settings, Some(&report), "windows");

        assert_eq!(
            alert.as_deref(),
            Some(
                "CEF isn't available, and no installed engine can play Web wallpapers for now. CEF needs the Microsoft Visual C++ Redistributable 14.40.33816.0 or newer. Install it to use CEF."
            )
        );
    }

    #[test]
    fn wallpaper_alert_the_texts_of_the_other_hints() {
        let files = EngineState::NotLoadable {
            reason: "x".to_owned(),
            hint: HintView::FilesMissing,
        };
        assert_eq!(
            hint_text(EngineType::MpvPlayerLive, &files, "windows").as_deref(),
            Some("The mpv files are missing or can't be loaded. Reinstall Sucrose to repair them.")
        );
        let outdated = EngineState::Missing {
            hint: HintView::RuntimeOutdated {
                found: "100.0".to_owned(),
                needed: "120.0".to_owned(),
            },
            installable: true,
        };
        assert_eq!(
            hint_text(EngineType::WebViewLive, &outdated, "windows").as_deref(),
            Some("The WebView2 Runtime 100.0 is older than the required 120.0. Update it to use WebView2.")
        );
        assert_eq!(hint_text(EngineType::CefSharpLive, &ready(), "windows"), None);
        assert_eq!(
            hint_text(
                EngineType::WebViewLive,
                &EngineState::Unsupported { architecture: false },
                "windows"
            ),
            None
        );
        assert_eq!(
            alert_text(
                WallpaperType::Video,
                EngineType::MpvPlayerLive,
                Some(EngineType::VlcPlayerLive),
                &files,
                "windows"
            ),
            "mpv isn't available, so Video wallpapers play with libVLC for now. The mpv files are missing or can't be loaded. Reinstall Sucrose to repair them."
        );
    }

    #[test]
    fn rtl_the_engine_alert_with_its_hint_is_one_right_to_left_line() {
        use super::{engine_label_key, type_label_key};
        use crate::i18n::{test_log, tr, tr_with};
        let (kind, engine, fallback) = (
            WallpaperType::Video,
            EngineType::MpvPlayerLive,
            EngineType::VlcPlayerLive,
        );
        let files = EngineState::NotLoadable {
            reason: "x".to_owned(),
            hint: HintView::FilesMissing,
        };
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            let sentence = tr_with(
                "Portal.WallpaperSettingPage.Engine.Fallback",
                &[
                    ("engine", &tr(engine_label_key(engine, "windows"))),
                    ("type", &tr(type_label_key(kind))),
                    ("fallback", &tr(engine_label_key(fallback, "windows"))),
                ],
            );
            let hint = hint_text(engine, &files, "windows").expect("missing files have a hint");
            // The sentence and the hint are each a run of their own; the line around them is one right-to-left run, so
            // the hint follows the sentence from the right.
            assert_eq!(
                alert_text(kind, engine, Some(fallback), &files, "windows").as_ref(),
                format!("\u{202B}{sentence} {hint}\u{202C}"),
                "{locale}"
            );
            // Without a hint the alert is the sentence, which is a run already.
            assert_eq!(
                alert_text(
                    kind,
                    engine,
                    Some(fallback),
                    &EngineState::Unsupported { architecture: false },
                    "windows"
                ),
                sentence,
                "{locale}"
            );
        }
        test_log::set_locale("en");
    }

    #[test]
    fn wallpaper_install_a_missing_vc_redist_the_service_can_install_gets_an_install_button() {
        let action = super::install_action(Some(&vc_missing()));

        assert_eq!(
            action,
            Some(super::InstallAction {
                prerequisite: sucrose_ipc::portal::PrerequisiteView::VcRedist,
                repair: false
            })
        );
        assert_eq!(super::install_label(action.expect("an action")).as_ref(), "Install");
    }

    #[test]
    fn wallpaper_install_an_outdated_runtime_says_repair_and_missing_files_have_no_button() {
        let outdated = EngineState::Missing {
            hint: HintView::RuntimeOutdated {
                found: "1".to_owned(),
                needed: "2".to_owned(),
            },
            installable: true,
        };
        let action = super::install_action(Some(&outdated)).expect("an action");

        assert!(action.repair);
        assert_eq!(super::install_label(action).as_ref(), "Repair");
        assert_eq!(
            super::install_action(Some(&missing())),
            None,
            "FilesMissing: hint alone"
        );
        let files_but_installable = EngineState::Missing {
            hint: HintView::FilesMissing,
            installable: true,
        };
        assert_eq!(super::install_action(Some(&files_but_installable)), None);
    }

    #[test]
    fn wallpaper_install_a_missing_or_outdated_webview2_runtime_gets_install_or_repair_and_a_ready_one_nothing() {
        use sucrose_ipc::portal::PrerequisiteView;

        let missing_runtime = EngineState::Missing {
            hint: HintView::RuntimeMissing,
            installable: true,
        };
        let action = super::install_action(Some(&missing_runtime));
        assert_eq!(
            action,
            Some(super::InstallAction {
                prerequisite: PrerequisiteView::WebView2Runtime,
                repair: false
            })
        );
        assert_eq!(super::install_label(action.expect("an action")).as_ref(), "Install");

        let outdated = EngineState::Missing {
            hint: HintView::RuntimeOutdated {
                found: "100.0".to_owned(),
                needed: "131.0.2903.70".to_owned(),
            },
            installable: true,
        };
        let action = super::install_action(Some(&outdated)).expect("an action");
        assert_eq!(action.prerequisite, PrerequisiteView::WebView2Runtime);
        assert_eq!(super::install_label(action).as_ref(), "Repair");

        assert_eq!(
            super::install_action(Some(&ready())),
            None,
            "a ready runtime offers nothing"
        );
        let without_download = EngineState::Missing {
            hint: HintView::RuntimeMissing,
            installable: false,
        };
        assert_eq!(super::install_action(Some(&without_download)), None);
    }

    #[test]
    fn wallpaper_install_nothing_is_offered_for_a_ready_engine_an_unsupported_one_or_no_report() {
        assert_eq!(super::install_action(Some(&ready())), None);
        assert_eq!(
            super::install_action(Some(&EngineState::Unsupported { architecture: false })),
            None
        );
        assert_eq!(super::install_action(None), None);
        let not_installable = EngineState::Missing {
            hint: HintView::VcRedistMissing { needed: String::new() },
            installable: false,
        };
        assert_eq!(super::install_action(Some(&not_installable)), None);
    }

    #[test]
    fn wallpaper_install_the_row_follows_the_engine_the_settings_chose() {
        let mut report = round_a();
        report.engines[1] = state(EngineType::CefSharpLive, vc_missing());

        assert!(super::engine_install_action(Some(&report), EngineType::CefSharpLive).is_some());
        assert_eq!(
            super::engine_install_action(Some(&report), EngineType::MpvPlayerLive),
            None
        );
    }

    #[test]
    fn wallpaper_alert_is_gone_when_the_engine_is_ready_and_absent_before_the_report() {
        let settings = settings();

        assert_eq!(row_alert(EngineRow::Web, &settings, Some(&round_a()), "windows"), None);
        assert_eq!(row_alert(EngineRow::Web, &settings, None, "windows"), None);
        let mut other = settings.clone();
        other.web_engine = EngineType::VlcPlayerLive;
        assert_eq!(
            row_alert(EngineRow::Web, &other, Some(&round_a()), "windows"),
            None,
            "an engine the report does not list is not claimed missing"
        );
    }

    #[test]
    fn wallpaper_webview2_status_line_names_the_runtime_version_or_the_hint() {
        let web = EngineType::WebViewLive;

        assert_eq!(status_line(web, None, "windows"), StatusLine::Checking);
        assert_eq!(
            status_line(
                web,
                Some(&EngineState::Ready {
                    version: Some("158.0.4370.33".to_owned())
                }),
                "windows"
            ),
            StatusLine::Ready {
                text: "WebView2 is ready.".to_owned(),
                version: Some("Version 158.0.4370.33".to_owned())
            }
        );
        assert_eq!(
            status_line(
                web,
                Some(&EngineState::Missing {
                    hint: HintView::RuntimeMissing,
                    installable: false
                }),
                "windows"
            ),
            StatusLine::Warning {
                text: "Install the WebView2 Runtime to use WebView2.".to_owned()
            }
        );
        let StatusLine::Warning { text } = status_line(
            web,
            Some(&EngineState::Missing {
                hint: HintView::RuntimeOutdated {
                    found: "100.0".to_owned(),
                    needed: "120.0".to_owned(),
                },
                installable: true,
            }),
            "windows",
        ) else {
            panic!("an outdated runtime is a warning");
        };
        assert!(text.contains("100.0") && text.contains("120.0"), "{text}");
    }

    #[test]
    fn wallpaper_status_line_is_checking_until_the_report_then_ready_with_the_version_or_the_hint() {
        let cef = EngineType::CefSharpLive;

        assert_eq!(status_line(cef, None, "windows"), StatusLine::Checking);
        assert_eq!(
            status_line(
                cef,
                Some(&EngineState::Ready {
                    version: Some("156.0".to_owned())
                }),
                "windows"
            ),
            StatusLine::Ready {
                text: "CEF is ready.".to_owned(),
                version: Some("Version 156.0".to_owned())
            }
        );
        assert_eq!(
            status_line(cef, Some(&ready()), "windows"),
            StatusLine::Ready {
                text: "CEF is ready.".to_owned(),
                version: None
            }
        );
        assert_eq!(
            status_line(cef, Some(&vc_missing()), "windows"),
            StatusLine::Warning {
                text:
                    "CEF needs the Microsoft Visual C++ Redistributable 14.40.33816.0 or newer. Install it to use CEF."
                        .to_owned()
            }
        );
        assert_eq!(
            status_line(cef, Some(&EngineState::Unsupported { architecture: true }), "windows"),
            StatusLine::Warning {
                text: "CEF isn't available.".to_owned()
            }
        );
    }
}

/// What the page does per OS: the view tests of Hide desktop icons and Background Image (06-20) and of the web engines of a
/// Mac (06-40). The page is put on an OS with `as_on`, so macOS is tested on every machine; no test touches a real desktop
/// or opens a browser.
#[cfg(test)]
mod desktop_tests {
    use std::{cell::RefCell, rc::Rc, time::Duration};

    use gpui_kit::component::WindowExt as _;
    use gpui_kit::{
        AppContext as _, Entity, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point, px, size,
    };
    use sucrose_core::{
        language::{Language, Source},
        settings::{EngineType, InputType},
        theme::WallpaperType,
    };
    use sucrose_ipc::portal::{
        EngineReportView, EngineState, EngineStateView, OfferedView, PermissionCause, PermissionsView, PortalRequest,
        PortalSettings, SettingChange,
    };
    use sucrose_platform::SettingsPane;

    use super::{
        EngineRow, StatusLine, WallpaperPage, architecture_hint, engine_choices, engine_label_key, icons_hint_key,
        row_alert, status_line,
    };
    use crate::{
        i18n::{self, test_log},
        ipc::ServiceLink,
        settings::row::NoteButton,
    };

    const CONFIRM: &str = "Portal.WallpaperSettingPage.DesktopIcons.Confirm.";

    type Requests = crossbeam_channel::Receiver<PortalRequest>;

    /// The Wallpaper page as it is on `os`, in a window that shows dialogs: connected, the default settings loaded and the
    /// desktop showing its icons. The window is tall enough that every row of the Wallpaper group can be pressed.
    fn page_on<'a>(
        os: &'static str,
        cx: &'a mut TestAppContext,
    ) -> (Entity<WallpaperPage>, &'a mut VisualTestContext, Requests) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let slot: Rc<RefCell<Option<Entity<WallpaperPage>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let page = cx.new(|cx| WallpaperPage::new(link, window, cx));
            *handed.borrow_mut() = Some(page.clone());
            gpui_kit::base::Root::new(page, window, cx)
        });
        let page = slot.borrow().clone().expect("the page was built with the window");
        page.update_in(window, |page, window, cx| {
            page.as_on(os);
            page.set_connected(true, cx);
            page.load(&PortalSettings::default(), window, cx);
            page.on_desktop_icons(Some(true), false, cx);
        });
        window.simulate_resize(size(px(1200.), px(3000.)));
        window.run_until_parked();
        let _ = sent(&queue);
        (page, window, queue)
    }

    fn sent(queue: &Requests) -> Vec<PortalRequest> {
        queue.try_iter().collect()
    }

    fn frame(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
    }

    fn click_at(window: &mut VisualTestContext, at: Point<Pixels>) {
        window.simulate_click(at, Modifiers::none());
        window.run_until_parked();
    }

    /// Presses the element marked `selector` in its middle, as the last frame drew it.
    fn click(window: &mut VisualTestContext, selector: &'static str) {
        frame(window);
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element marked {selector}"));
        click_at(window, bounds.center());
    }

    /// The open dialog ends its entrance and moves the focus to its safe button, which it does in the frame after its
    /// first (docs/GPUI.md).
    fn settle_dialog(window: &mut VisualTestContext) {
        for _ in 0..2 {
            window.update(|window, cx| {
                window.draw(cx).clear(cx);
                window.simulate_next_frame(cx);
            });
            window.run_until_parked();
        }
        window.executor().advance_clock(Duration::from_secs(1));
        frame(window);
    }

    fn dialog_open(window: &mut VisualTestContext) -> bool {
        // A dialog leaves with a short exit transition.
        window.run_until_parked();
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    /// The keys of the texts drawn since the log started.
    fn keys() -> Vec<String> {
        test_log::take().into_iter().map(|(key, _)| key).collect()
    }

    fn hidden(page: &Entity<WallpaperPage>, window: &mut VisualTestContext) -> bool {
        page.read_with(window, |page, _| page.desktop_icons().hidden())
    }

    /// Presses the checkbox and waits for the dialog; returns the keys drawn for it.
    fn ask(window: &mut VisualTestContext) -> Vec<String> {
        test_log::start();
        click(window, "wallpaper-desktop-icons");
        settle_dialog(window);
        keys()
    }

    #[gpui_kit::test]
    fn icons_dialog_hide_sends_only_after_the_confirm_button(cx: &mut TestAppContext) {
        let (page, window, queue) = page_on("macos", cx);

        let drawn = ask(window);
        for part in ["HideTitle", "HideBody", "HideButton", "HideKeep"] {
            assert!(drawn.contains(&format!("{CONFIRM}{part}")), "{part}: {drawn:?}");
        }
        assert!(
            !drawn.iter().any(|key| key.starts_with(&format!("{CONFIRM}Show"))),
            "{drawn:?}"
        );
        assert!(sent(&queue).is_empty(), "nothing is sent before the answer");
        assert!(!hidden(&page, window), "the box changes only with the service's answer");

        click(window, "icons-confirm");
        assert_eq!(sent(&queue), [PortalRequest::SetDesktopIcons(false)]);
        assert!(!dialog_open(window));
        assert!(!hidden(&page, window));

        // The keyboard reaches the button too: from the safe button, Tab and then Enter.
        let _ = ask(window);
        window.simulate_keystrokes("tab enter");
        window.run_until_parked();
        assert_eq!(sent(&queue), [PortalRequest::SetDesktopIcons(false)]);
        assert!(!dialog_open(window));
    }

    #[gpui_kit::test]
    fn icons_dialog_escape_and_keep_send_nothing(cx: &mut TestAppContext) {
        let (page, window, queue) = page_on("macos", cx);
        let nothing_happened = |window: &mut VisualTestContext, way: &str| {
            assert!(!dialog_open(window), "{way} closes the dialog");
            assert!(sent(&queue).is_empty(), "{way} sends nothing");
            assert!(!hidden(&page, window), "{way} leaves the box as it was");
        };

        // The focus starts on the button that changes nothing, so an Enter nobody aimed keeps the icons.
        let _ = ask(window);
        window.simulate_keystrokes("enter");
        nothing_happened(window, "Enter");

        let _ = ask(window);
        window.simulate_keystrokes("escape");
        nothing_happened(window, "Escape");

        let _ = ask(window);
        click(window, "icons-keep");
        nothing_happened(window, "Keep Icons Visible");

        let _ = ask(window);
        let surface = window.debug_bounds("dialog-0").expect("the dialog is drawn");
        assert!(
            surface.left() > px(16.),
            "the window is wider than the dialog: {surface:?}"
        );
        click_at(window, point(surface.left() / 2., surface.center().y));
        nothing_happened(window, "a click outside");
    }

    #[gpui_kit::test]
    fn icons_dialog_show_uses_its_own_texts(cx: &mut TestAppContext) {
        let (page, window, queue) = page_on("macos", cx);
        page.update_in(window, |page, _, cx| {
            page.on_desktop_icons(Some(false), false, cx);
        });

        let drawn = ask(window);
        for part in ["ShowTitle", "ShowBody", "ShowButton", "ShowKeep"] {
            assert!(drawn.contains(&format!("{CONFIRM}{part}")), "{part}: {drawn:?}");
        }
        assert!(
            !drawn.iter().any(|key| key.starts_with(&format!("{CONFIRM}Hide"))),
            "{drawn:?}"
        );
        click(window, "icons-keep");
        assert!(!dialog_open(window));
        assert!(sent(&queue).is_empty(), "Keep Icons Hidden sends nothing");

        let _ = ask(window);
        click(window, "icons-confirm");
        assert_eq!(sent(&queue), [PortalRequest::SetDesktopIcons(true)]);
        assert!(hidden(&page, window), "the box changes only with the service's answer");
    }

    #[gpui_kit::test]
    fn the_icons_checkbox_acts_at_once_where_no_restart_is_needed(cx: &mut TestAppContext) {
        let (_page, window, queue) = page_on("windows", cx);

        click(window, "wallpaper-desktop-icons");

        assert_eq!(sent(&queue), [PortalRequest::SetDesktopIcons(false)]);
        assert!(!dialog_open(window), "no question on Windows");
    }

    /// Tells the page, as on `os`, the causes that hold and draws it.
    fn told(
        page: &Entity<WallpaperPage>,
        os: &'static str,
        causes: &[PermissionCause],
        window: &mut VisualTestContext,
    ) {
        page.update_in(window, |page, _, cx| {
            page.as_on(os);
            page.set_permissions(
                &PermissionsView {
                    causes: causes.to_vec(),
                },
                cx,
            );
            cx.notify();
        });
        frame(window);
    }

    /// The buttons of the page's notes that are pressed from now on.
    fn pressed_buttons(page: &Entity<WallpaperPage>, window: &mut VisualTestContext) -> Rc<RefCell<Vec<NoteButton>>> {
        let pressed: Rc<RefCell<Vec<NoteButton>>> = Rc::default();
        let seen = pressed.clone();
        window.update(|_, cx| {
            cx.subscribe(page, move |_, button: &NoteButton, _| seen.borrow_mut().push(*button))
                .detach();
        });
        pressed
    }

    fn part(window: &mut VisualTestContext, selector: &'static str) -> gpui_kit::Bounds<Pixels> {
        window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element marked {selector}"))
    }

    /// Whether `one` and `other` are the same length, to the pixel.
    fn same(one: Pixels, other: Pixels) -> bool {
        (one - other).abs() < px(1.)
    }

    const INPUT_NOTE: &str = "wallpaper-input-monitoring-note";
    const OFFER: &str = "wallpaper-accessibility-note";
    const GRANTED: &str = "permission-granted";
    const REVEAL: &str = "wallpaper-reveal-note";

    /// The selectors of the notes under Interaction Method that the last frame drew.
    fn notes(window: &mut VisualTestContext) -> Vec<&'static str> {
        [INPUT_NOTE, OFFER, GRANTED, REVEAL]
            .into_iter()
            .filter(|selector| window.debug_bounds(selector).is_some())
            .collect()
    }

    fn with_method(input_type: InputType) -> PortalSettings {
        PortalSettings {
            input_type,
            ..PortalSettings::default()
        }
    }

    #[gpui_kit::test]
    fn the_interaction_row_explains_what_macos_does(cx: &mut TestAppContext) {
        use PermissionCause::{
            AccessibilityGranted, AccessibilityMissing, InputMonitoringDenied, InputMonitoringNotAsked, RevealDesktop,
        };
        let (page, window, queue) = page_on("macos", cx);
        load(&page, window, with_method(InputType::MouseKeyboard), &queue);
        let pressed = pressed_buttons(&page, window);
        // Presses the button of the note `selector` and returns what the page said.
        let press = |window: &mut VisualTestContext, selector: &'static str| {
            pressed.borrow_mut().clear();
            click(window, selector);
            pressed.borrow().clone()
        };
        told(&page, "macos", &[], window);
        assert_eq!(notes(window), Vec::<&str>::new());
        assert!(window.debug_bounds("note-stack").is_none(), "no cause, no stack");

        // Each cause alone.
        test_log::start();
        told(&page, "macos", &[InputMonitoringNotAsked], window);
        assert!(keys().contains(&"Portal.Permission.InputMonitoring.Info".to_owned()));
        assert_eq!(notes(window), [INPUT_NOTE]);
        assert!(
            window.debug_bounds("wallpaper-input-monitoring-note-button").is_none(),
            "the explanation has no button"
        );
        test_log::start();
        told(&page, "macos", &[InputMonitoringDenied], window);
        assert!(keys().contains(&"Portal.Permission.InputMonitoring.Denied".to_owned()));
        assert_eq!(notes(window), [INPUT_NOTE]);
        assert_eq!(
            press(window, "wallpaper-input-monitoring-note-button"),
            [NoteButton(SettingsPane::InputMonitoring)]
        );
        told(&page, "macos", &[AccessibilityMissing], window);
        assert_eq!(notes(window), [OFFER]);
        assert_eq!(
            press(window, "wallpaper-accessibility-note-button"),
            [NoteButton(SettingsPane::Accessibility)]
        );
        told(&page, "macos", &[AccessibilityGranted], window);
        assert_eq!(notes(window), [GRANTED]);
        told(&page, "macos", &[RevealDesktop], window);
        assert_eq!(notes(window), [REVEAL]);
        assert_eq!(
            press(window, "wallpaper-reveal-note-button"),
            [NoteButton(SettingsPane::DesktopAndDock)]
        );
        assert!(sent(&queue).is_empty(), "the page itself asks nothing");

        // All of them, in the order of the table, 8 px apart, directly under the checkbox about the desktop.
        for (causes, middle) in [
            ([InputMonitoringDenied, AccessibilityMissing, RevealDesktop], OFFER),
            ([InputMonitoringNotAsked, AccessibilityGranted, RevealDesktop], GRANTED),
        ] {
            told(&page, "macos", &causes, window);
            assert_eq!(notes(window), [INPUT_NOTE, middle, REVEAL]);
            let checkbox = part(window, "wallpaper-input-desktop");
            let (first, second, third) = (part(window, INPUT_NOTE), part(window, middle), part(window, REVEAL));
            assert!(same(first.top() - checkbox.bottom(), px(8.)), "{checkbox:?} {first:?}");
            assert!(same(second.top() - first.bottom(), px(8.)), "{first:?} {second:?}");
            assert!(same(third.top() - second.bottom(), px(8.)), "{second:?} {third:?}");
            assert!(third.bottom() <= part(window, "wallpaper-desktop-icons").top());
        }

        // The keyboard's and the mouse's note only with that part of the method the page shows; the desktop's rule hangs
        // on neither. The method the service broadcast counts at once, before it tells the causes again.
        let all = [InputMonitoringDenied, AccessibilityMissing, RevealDesktop];
        told(&page, "macos", &all, window);
        for (method, shown) in [
            (InputType::OnlyMouse, vec![OFFER, REVEAL]),
            (InputType::OnlyKeyboard, vec![INPUT_NOTE, OFFER]),
            (InputType::Close, vec![OFFER]),
            (InputType::MouseKeyboard, vec![INPUT_NOTE, OFFER, REVEAL]),
        ] {
            page.update_in(window, |page, window, cx| {
                page.on_setting(&with_method(method), &SettingChange::InputType(method), window, cx);
            });
            frame(window);
            assert_eq!(notes(window), shown, "{method:?}");
        }

        // The notes stay and their buttons work without the service.
        page.update(window, |page, cx| page.set_connected(false, cx));
        frame(window);
        assert_eq!(notes(window), [INPUT_NOTE, OFFER, REVEAL]);
        assert_eq!(
            press(window, "wallpaper-reveal-note-button"),
            [NoteButton(SettingsPane::DesktopAndDock)]
        );

        for os in ["windows", "linux"] {
            told(&page, os, &all, window);
            assert_eq!(notes(window), Vec::<&str>::new(), "{os}");
            assert!(window.debug_bounds("note-stack").is_none(), "{os}");
        }
    }

    #[gpui_kit::test]
    fn the_offer_and_the_granted_line_never_show_together_on_wallpaper(cx: &mut TestAppContext) {
        use PermissionCause::{AccessibilityGranted, AccessibilityMissing};
        let (page, window, _queue) = page_on("macos", cx);
        frame(window);
        assert_eq!(notes(window), Vec::<&str>::new(), "nothing before the service told");
        for (causes, shown) in [
            (vec![AccessibilityMissing], vec![OFFER]),
            (vec![AccessibilityGranted], vec![GRANTED]),
            (vec![AccessibilityMissing, AccessibilityGranted], vec![OFFER]),
            (vec![], vec![]),
        ] {
            told(&page, "macos", &causes, window);
            assert_eq!(notes(window), shown, "{causes:?}");
        }
        for os in ["windows", "linux"] {
            for cause in [AccessibilityMissing, AccessibilityGranted] {
                told(&page, os, &[cause], window);
                assert_eq!(notes(window), Vec::<&str>::new(), "{os} {cause:?}");
            }
        }
    }

    /// The notes wrap, mirror and follow a switch of the language: nothing of them is cut at 480 px or at 300 px.
    #[gpui_kit::test]
    fn the_notes_follow_a_language_switch_and_mirror(cx: &mut TestAppContext) {
        use PermissionCause::{AccessibilityGranted, AccessibilityMissing, InputMonitoringDenied, RevealDesktop};
        let (page, window, queue) = page_on("macos", cx);
        load(&page, window, with_method(InputType::MouseKeyboard), &queue);
        // Each note with its button and the button's label.
        let parts = [
            [
                INPUT_NOTE,
                "wallpaper-input-monitoring-note-text",
                "wallpaper-input-monitoring-note-button",
                "wallpaper-input-monitoring-note-button-label",
            ],
            [
                OFFER,
                "wallpaper-accessibility-note-text",
                "wallpaper-accessibility-note-button",
                "wallpaper-accessibility-note-button-label",
            ],
            [
                REVEAL,
                "wallpaper-reveal-note-text",
                "wallpaper-reveal-note-button",
                "wallpaper-reveal-note-button-label",
            ],
        ];
        // The texts the page draws with `causes`, by key.
        let texts = |window: &mut VisualTestContext, causes: &[PermissionCause]| {
            test_log::start();
            told(&page, "macos", causes, window);
            test_log::take()
                .into_iter()
                .filter(|(key, _)| key.starts_with("Portal.Permission."))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let causes = [InputMonitoringDenied, AccessibilityMissing, RevealDesktop];
        let mut english = None;
        for code in ["EN", "AR", "EN"] {
            window.update(|_, cx| {
                let language = Language::from_code(code).expect("one of the 25 languages");
                i18n::apply_language(language, Source::Settings, cx);
            });
            for width in [480.0, 300.0] {
                window.simulate_resize(size(px(width), px(3000.)));
                let drawn = texts(window, &causes);
                assert_eq!(drawn.len(), 5, "{code}: three texts and two button texts: {drawn:?}");
                let english = english.get_or_insert_with(|| drawn.clone());
                for (key, text) in &drawn {
                    assert_eq!(code == "EN", *text == english[key], "{code}: {key} is {text:?}");
                }
                for [note, text, button, label] in parts {
                    let which = format!("{code} {width} {note}");
                    let note_is_offer = note == OFFER;
                    let (note, text, button, label) = (
                        part(window, note),
                        part(window, text),
                        part(window, button),
                        part(window, label),
                    );
                    let inside = |inner: gpui_kit::Bounds<Pixels>, outer: gpui_kit::Bounds<Pixels>| {
                        inner.left() >= outer.left() - px(0.5)
                            && inner.right() <= outer.right() + px(0.5)
                            && inner.top() >= outer.top() - px(0.5)
                            && inner.bottom() <= outer.bottom() + px(0.5)
                    };
                    assert!(note.left() >= px(0.) && note.right() <= px(width), "{which}: {note:?}");
                    assert!(inside(text, note), "{which}: the text {text:?} in {note:?}");
                    assert!(inside(button, note), "{which}: the button {button:?} in {note:?}");
                    assert!(inside(label, button), "{which}: the label {label:?} in {button:?}");
                    // The sentence wraps. The long label of the offer is wider than the narrow note: it wraps too and
                    // its button grows, where the other buttons stay 32 px high.
                    assert!(text.size.height >= px(36.), "{which}: {text:?}");
                    if note_is_offer && width < 400.0 {
                        assert!(button.size.height > px(33.), "{which}: {button:?} {label:?}");
                    } else if !note_is_offer {
                        assert!(same(button.size.height, px(32.)), "{which}: {button:?}");
                    }
                    // The icon stands at the start edge of the note and the button at its end edge.
                    if code == "AR" {
                        assert!(same(button.left() - note.left(), px(17.)), "{which}: {button:?}");
                    } else {
                        assert!(same(note.right() - button.right(), px(17.)), "{which}: {button:?}");
                    }
                }
                told(&page, "macos", &[AccessibilityGranted], window);
                let granted = part(window, GRANTED);
                assert!(
                    granted.left() >= px(0.) && granted.right() <= px(width),
                    "{code} {width}: {granted:?}"
                );
            }
        }
    }

    /// The change a switch of the Wallpaper group sends.
    fn change(change: SettingChange) -> PortalRequest {
        PortalRequest::Change(change)
    }

    /// The keys of one frame of the page, drawn again.
    fn frame_keys(page: &Entity<WallpaperPage>, window: &mut VisualTestContext) -> Vec<String> {
        test_log::start();
        page.update_in(window, |_, _, cx| cx.notify());
        frame(window);
        keys()
    }

    /// Loads `settings` into the page, as a broadcast of the service does, and drops what the Arguments editors ask for
    /// at that.
    fn load(page: &Entity<WallpaperPage>, window: &mut VisualTestContext, settings: PortalSettings, queue: &Requests) {
        page.update_in(window, |page, window, cx| page.load(&settings, window, cx));
        window.run_until_parked();
        let _ = sent(queue);
    }

    #[gpui_kit::test]
    fn background_image_over_an_aerial_asks_and_keep_it_off_sends_nothing(cx: &mut TestAppContext) {
        const ASK: &str = "Portal.WallpaperSettingPage.BackgroundImage.Aerial.";
        let (page, window, queue) = page_on("macos", cx);
        page.update_in(window, |page, _, _| page.restorable = || false);
        let ask = |window: &mut VisualTestContext| {
            test_log::start();
            click(window, "wallpaper-background-image");
            settle_dialog(window);
            keys()
        };
        let nothing_happened = |window: &mut VisualTestContext, way: &str| {
            assert!(!dialog_open(window), "{way} closes the dialog");
            assert!(sent(&queue).is_empty(), "{way} sends nothing");
            assert!(
                !page.read_with(window, |page, _| page.background_image()),
                "{way} leaves the switch off"
            );
        };

        let drawn = ask(window);
        for part in ["Title", "Body", "TurnOn", "KeepOff"] {
            assert!(drawn.contains(&format!("{ASK}{part}")), "{part}: {drawn:?}");
        }
        assert!(sent(&queue).is_empty(), "nothing is sent before the answer");
        // The focus starts on Keep It Off, so an Enter nobody aimed leaves the desktop alone.
        window.simulate_keystrokes("enter");
        nothing_happened(window, "Enter");

        let _ = ask(window);
        window.simulate_keystrokes("escape");
        nothing_happened(window, "Escape");

        let _ = ask(window);
        click(window, "background-keep");
        nothing_happened(window, "Keep It Off");

        let _ = ask(window);
        let surface = window.debug_bounds("dialog-0").expect("the dialog is drawn");
        assert!(
            surface.left() > px(16.),
            "the window is wider than the dialog: {surface:?}"
        );
        click_at(window, point(surface.left() / 2., surface.center().y));
        nothing_happened(window, "a click outside");

        let _ = ask(window);
        click(window, "background-confirm");
        assert_eq!(sent(&queue), [change(SettingChange::WallpaperBackgroundImage(true))]);
        assert!(!dialog_open(window));

        // Turning it off asks nothing, whatever shows.
        load(
            &page,
            window,
            PortalSettings {
                wallpaper_background_image: true,
                ..PortalSettings::default()
            },
            &queue,
        );
        click(window, "wallpaper-background-image");
        assert_eq!(sent(&queue), [change(SettingChange::WallpaperBackgroundImage(false))]);
        assert!(!dialog_open(window));
    }

    #[gpui_kit::test]
    fn background_image_over_a_plain_picture_acts_at_once(cx: &mut TestAppContext) {
        let (_page, window, queue) = page_on("macos", cx);

        click(window, "wallpaper-background-image");

        assert_eq!(sent(&queue), [change(SettingChange::WallpaperBackgroundImage(true))]);
        assert!(!dialog_open(window), "a picture that comes back needs no warning");
    }

    #[gpui_kit::test]
    fn the_lock_hint_shows_on_macos_only(cx: &mut TestAppContext) {
        const LOCK: &str = "Portal.WallpaperSettingPage.BackgroundImage.LockHint";
        let (page, window, _queue) = page_on("macos", cx);

        assert!(frame_keys(&page, window).iter().any(|key| key == LOCK));
        for os in ["windows", "linux"] {
            page.update_in(window, |page, _, _| page.as_on(os));
            let drawn = frame_keys(&page, window);
            assert!(!drawn.iter().any(|key| key == LOCK), "{os}: {drawn:?}");
        }
    }

    #[gpui_kit::test]
    fn the_slideshow_controls_are_off_and_say_why_without_the_capability(cx: &mut TestAppContext) {
        let (page, window, queue) = page_on("macos", cx);
        // Settings brought over from Windows: both slideshow wishes are stored.
        load(
            &page,
            window,
            PortalSettings {
                disable_slideshow_live: true,
                disable_slideshow: true,
                ..PortalSettings::default()
            },
            &queue,
        );

        let drawn = frame_keys(&page, window);
        for key in [
            "Portal.WallpaperSettingPage.Slideshow.Os.Title",
            "Portal.WallpaperSettingPage.Slideshow.Os.Description",
            "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow.Os",
        ] {
            assert!(drawn.iter().any(|drawn| drawn == key), "{key}: {drawn:?}");
        }
        for key in [
            "Portal.WallpaperSettingPage.DisableSlideshowLive",
            "Portal.WallpaperSettingPage.DisableSlideshowLive.Description",
            "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow",
        ] {
            assert!(!drawn.iter().any(|drawn| drawn == key), "no Windows wording: {key}");
        }
        // One line under the slideshow row and one under the checkbox, for each time the slideshow row was drawn, and one
        // under the SmartScreen row, which is a Windows setting.
        let count = |wanted: &str| drawn.iter().filter(|key| *key == wanted).count();
        assert_eq!(
            count("Portal.WallpaperSettingPage.NotSupported"),
            2 * count("Portal.WallpaperSettingPage.Slideshow.Os.Description")
                + count("Portal.WallpaperSettingPage.SmartScreen.Description"),
            "{drawn:?}"
        );

        click(window, "wallpaper-windows-slideshow");
        click(window, "wallpaper-background-disable-slideshow");
        page.read_with(window, |page, _| {
            page.request_windows_slideshow(false);
            page.request_disable_slideshow(false);
        });
        assert!(sent(&queue).is_empty(), "both controls are off");
        assert!(
            page.read_with(window, |page, _| page.windows_slideshow()),
            "the value stays"
        );
    }

    #[gpui_kit::test]
    fn the_wallpaper_page_on_windows_draws_and_sends_as_before(cx: &mut TestAppContext) {
        let (page, window, queue) = page_on("windows", cx);

        let drawn = frame_keys(&page, window);
        for key in [
            "Portal.WallpaperSettingPage.DesktopIcons.Hint",
            "Portal.WallpaperSettingPage.DisableSlideshowLive",
            "Portal.WallpaperSettingPage.DisableSlideshowLive.Description",
            "Portal.WallpaperSettingPage.BackgroundImage",
            "Portal.WallpaperSettingPage.BackgroundImage.Description",
            "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow",
        ] {
            assert!(drawn.iter().any(|drawn| drawn == key), "{key}: {drawn:?}");
        }
        let new = |key: &&String| {
            ["HintMac", ".Confirm.", ".Aerial.", ".LockHint", ".Os", "NotSupported"]
                .iter()
                .any(|part| key.contains(part))
        };
        assert_eq!(drawn.iter().filter(new).collect::<Vec<_>>(), Vec::<&String>::new());

        let stored = PortalSettings::default();
        for (control, request) in [
            ("wallpaper-desktop-icons", PortalRequest::SetDesktopIcons(false)),
            (
                "wallpaper-windows-slideshow",
                change(SettingChange::DisableSlideshowLive(!stored.disable_slideshow_live)),
            ),
            (
                "wallpaper-background-image",
                change(SettingChange::WallpaperBackgroundImage(
                    !stored.wallpaper_background_image,
                )),
            ),
            (
                "wallpaper-background-disable-slideshow",
                change(SettingChange::DisableSlideshow(!stored.disable_slideshow)),
            ),
        ] {
            click(window, control);
            assert_eq!(sent(&queue), [request], "{control}");
            assert!(!dialog_open(window), "{control} asks nothing");
        }
    }

    #[gpui_kit::test]
    fn the_icons_hint_follows_the_os(cx: &mut TestAppContext) {
        const HINT: &str = "Portal.WallpaperSettingPage.DesktopIcons.Hint";
        const HINT_MAC: &str = "Portal.WallpaperSettingPage.DesktopIcons.HintMac";
        assert_eq!(icons_hint_key("macos"), HINT_MAC);
        assert_eq!(icons_hint_key("windows"), HINT);

        let (page, window, _queue) = page_on("macos", cx);
        let drawn = |window: &mut VisualTestContext| {
            test_log::start();
            page.update_in(window, |_, _, cx| cx.notify());
            frame(window);
            keys()
        };
        let mac = drawn(window);
        assert!(
            mac.iter().any(|key| key == HINT_MAC) && !mac.iter().any(|key| key == HINT),
            "{mac:?}"
        );
        page.update_in(window, |page, _, _| page.as_on("windows"));
        let windows = drawn(window);
        assert!(
            windows.iter().any(|key| key == HINT) && !windows.iter().any(|key| key == HINT_MAC),
            "{windows:?}"
        );
    }

    /// What a Mac reports: mpv, CEF and WKWebView, the last two for every page type.
    fn mac_report(cef: EngineState) -> EngineReportView {
        let ready = |engine, version: Option<&str>| EngineStateView {
            engine,
            state: EngineState::Ready {
                version: version.map(str::to_owned),
            },
        };
        let both_web = vec![EngineType::WebViewLive, EngineType::CefSharpLive];
        let offered = |kind, engines| OfferedView { kind, engines };
        EngineReportView {
            engines: vec![
                ready(EngineType::MpvPlayerLive, None),
                ready(EngineType::WebViewLive, Some("15.5")),
                EngineStateView {
                    engine: EngineType::CefSharpLive,
                    state: cef,
                },
            ],
            supported: vec![WallpaperType::Video, WallpaperType::Url, WallpaperType::Web],
            playable: vec![WallpaperType::Video, WallpaperType::Url, WallpaperType::Web],
            offered: vec![
                offered(WallpaperType::Video, vec![EngineType::MpvPlayerLive]),
                offered(WallpaperType::Url, both_web.clone()),
                offered(WallpaperType::Web, both_web.clone()),
                offered(WallpaperType::YouTube, both_web),
            ],
            fallbacks: Vec::new(),
        }
    }

    fn cef_ready() -> EngineState {
        EngineState::Ready { version: None }
    }

    /// The default settings with WKWebView chosen for Web wallpapers.
    fn web_view_for_web() -> PortalSettings {
        PortalSettings {
            web_engine: EngineType::WebViewLive,
            ..PortalSettings::default()
        }
    }

    /// The (key, text) pairs of one frame of the page, drawn again.
    fn frame_texts(page: &Entity<WallpaperPage>, window: &mut VisualTestContext) -> Vec<(String, String)> {
        test_log::start();
        page.update_in(window, |_, _, cx| cx.notify());
        frame(window);
        test_log::take()
    }

    /// The titles of the rows among the texts of a frame.
    fn titles(drawn: &[(String, String)]) -> Vec<&str> {
        drawn
            .iter()
            .filter(|(note, _)| note == crate::settings::row::SHOWN_NOTE)
            .map(|(_, text)| text.as_str())
            .collect()
    }

    fn report(page: &Entity<WallpaperPage>, window: &mut VisualTestContext, report: &EngineReportView) {
        page.update_in(window, |page, window, cx| page.set_engines(report, window, cx));
        window.run_until_parked();
    }

    #[gpui_kit::test]
    fn wallpaper_the_os_web_view_is_named_by_its_os(cx: &mut TestAppContext) {
        let web_view = EngineType::WebViewLive;
        assert_eq!(engine_label_key(web_view, "macos"), "Portal.Enum.EngineType.WebKit");
        for os in ["windows", "linux"] {
            assert_eq!(
                engine_label_key(web_view, os),
                "Portal.Enum.EngineType.WebView2",
                "{os}"
            );
        }
        for os in ["macos", "windows"] {
            assert_eq!(
                engine_label_key(EngineType::CefSharpLive, os),
                "Portal.Enum.EngineType.Cef"
            );
        }

        let ready = EngineState::Ready {
            version: Some("15.5".to_owned()),
        };
        let mut without_web_view = mac_report(cef_ready());
        without_web_view.engines[1].state = EngineState::Unsupported { architecture: false };
        for (os, name) in [("macos", "WKWebView"), ("windows", "WebView2")] {
            assert_eq!(
                status_line(web_view, Some(&ready), os),
                StatusLine::Ready {
                    text: format!("{name} is ready."),
                    version: Some("Version 15.5".to_owned())
                }
            );
            assert_eq!(
                row_alert(EngineRow::Web, &web_view_for_web(), Some(&without_web_view), os).as_deref(),
                Some(format!("{name} isn't available, so Web wallpapers play with CEF for now.").as_str())
            );
            let choices = engine_choices(EngineRow::Web, Some(&mac_report(cef_ready())), web_view, os);
            assert_eq!(
                choices
                    .iter()
                    .map(|choice| choice.title.to_string())
                    .collect::<Vec<_>>(),
                [name, "CEF"]
            );
        }

        // The row of the Web Engine Settings group is titled with the same name.
        let (page, window, queue) = page_on("macos", cx);
        window.simulate_resize(size(px(1200.), px(6000.)));
        load(&page, window, web_view_for_web(), &queue);
        report(&page, window, &mac_report(cef_ready()));
        let drawn = frame_texts(&page, window);
        assert!(titles(&drawn).contains(&"WKWebView"), "{drawn:?}");
        assert!(!titles(&drawn).contains(&"WebView2"), "{drawn:?}");
        assert!(
            !drawn.iter().any(|(key, _)| key == "Portal.Enum.EngineType.WebView2"),
            "{drawn:?}"
        );
        page.update_in(window, |page, _, _| page.as_on("windows"));
        let drawn = frame_texts(&page, window);
        assert!(titles(&drawn).contains(&"WebView2"), "{drawn:?}");
        assert!(!titles(&drawn).contains(&"WKWebView"), "{drawn:?}");
    }

    #[gpui_kit::test]
    fn wallpaper_an_engine_without_a_build_for_this_mac_offers_the_release_page(cx: &mut TestAppContext) {
        const HINT: &str = "Portal.WallpaperSettingPage.Engine.Hint.Architecture";
        const OPEN: &str = "Portal.WallpaperSettingPage.Engine.Hint.OpenRelease";
        for (arch, processor) in [("aarch64", "Apple silicon"), ("x86_64", "Intel")] {
            assert_eq!(
                architecture_hint(EngineType::CefSharpLive, arch).as_ref(),
                format!(
                    "This Sucrose package has no CEF for {processor}. Download the universal Sucrose, or the \
                     {processor} one, from the release page."
                )
            );
        }
        let without_a_build = EngineState::Unsupported { architecture: true };

        let (page, window, queue) = page_on("macos", cx);
        window.simulate_resize(size(px(1200.), px(6000.)));
        load(&page, window, PortalSettings::default(), &queue);
        report(&page, window, &mac_report(without_a_build.clone()));
        let drawn = frame_texts(&page, window);
        for key in [HINT, OPEN] {
            assert!(drawn.iter().any(|(drawn, _)| drawn == key), "{key}: {drawn:?}");
        }
        // The choice stays: it is listed with its suffix and nothing is changed.
        let choices = engine_choices(
            EngineRow::Web,
            Some(&mac_report(without_a_build.clone())),
            EngineType::CefSharpLive,
            "macos",
        );
        let cef = choices
            .iter()
            .find(|choice| choice.value == EngineType::CefSharpLive)
            .expect("CEF stays in the select");
        assert!(cef.suffix.is_some());

        assert_eq!(window.opened_url(), None);
        click(window, "wallpaper-release-page-web");
        assert_eq!(window.opened_url().as_deref(), Some(crate::dialogs::urls::RELEASES));
        assert!(sent(&queue).is_empty(), "the button changes no setting");

        // Windows and Linux keep their words for such an engine.
        for os in ["windows", "linux"] {
            assert_eq!(
                status_line(EngineType::CefSharpLive, Some(&without_a_build), os),
                StatusLine::Warning {
                    text: "CEF isn't available.".to_owned()
                }
            );
            page.update_in(window, |page, _, _| page.as_on(os));
            let drawn = frame_texts(&page, window);
            for key in [HINT, OPEN] {
                assert!(!drawn.iter().any(|(drawn, _)| drawn == key), "{os} {key}: {drawn:?}");
            }
            assert!(window.debug_bounds("wallpaper-release-page-web").is_none(), "{os}");
        }
    }

    #[gpui_kit::test]
    fn wallpaper_the_wkwebview_row_explains_that_it_has_no_switches(cx: &mut TestAppContext) {
        const NOTES: [(&str, &str); 3] = [
            (
                "Portal.WallpaperSettingPage.Engine.WebKit.Note",
                "wallpaper-webkit-note",
            ),
            (
                "Portal.WallpaperSettingPage.Engine.WebKit.NoArguments",
                "wallpaper-webkit-no-arguments",
            ),
            (
                "Portal.WallpaperSettingPage.HardwareAcceleration.WebKit",
                "wallpaper-webkit-acceleration",
            ),
        ];
        const EDITOR: &str = "Portal.WallpaperSettingPage.Arguments.Description";
        let editors = |drawn: &[(String, String)]| {
            let mut texts: Vec<&str> = drawn
                .iter()
                .filter(|(key, _)| key == EDITOR)
                .map(|(_, text)| text.as_str())
                .collect();
            texts.sort_unstable();
            texts.dedup();
            texts.len()
        };

        let (page, window, queue) = page_on("macos", cx);
        window.simulate_resize(size(px(1200.), px(6000.)));
        load(&page, window, web_view_for_web(), &queue);
        report(&page, window, &mac_report(cef_ready()));
        let drawn = frame_texts(&page, window);
        for (key, selector) in NOTES {
            assert!(drawn.iter().any(|(drawn, _)| drawn == key), "{key}: {drawn:?}");
            assert!(window.debug_bounds(selector).is_some(), "{selector}");
        }
        assert_eq!(editors(&drawn), 1, "only CEF has an editor: {drawn:?}");

        // No type is set to WKWebView: it manages nothing that runs.
        load(&page, window, PortalSettings::default(), &queue);
        let drawn = frame_texts(&page, window);
        assert!(!drawn.iter().any(|(key, _)| key == NOTES[2].0), "{drawn:?}");
        load(&page, window, web_view_for_web(), &queue);

        // The long notes wrap inside the page, in a narrow window and from right to left.
        window.simulate_resize(size(px(520.), px(9000.)));
        for code in ["DE", "AR"] {
            window.update(|_, cx| {
                let language = Language::from_code(code).expect("one of the 25 languages");
                i18n::apply_language(language, Source::Settings, cx);
            });
            page.update_in(window, |page, window, cx| page.rebuild_labels(window, cx));
            frame(window);
            for (_, selector) in NOTES {
                let bounds = window.debug_bounds(selector).expect(selector);
                assert!(
                    bounds.left() >= px(0.) && bounds.right() <= px(520.),
                    "{code}: {selector} {bounds:?}"
                );
            }
            let short = window.debug_bounds(NOTES[2].1).expect("the short line").size.height;
            for (_, selector) in &NOTES[..2] {
                let height = window.debug_bounds(selector).expect(selector).size.height;
                assert!(height > short, "{code}: {selector} wraps: {height:?} <= {short:?}");
            }
        }
        window.update(|_, cx| {
            let english = Language::from_code("EN").expect("English");
            i18n::apply_language(english, Source::Settings, cx);
        });
        page.update_in(window, |page, window, cx| page.rebuild_labels(window, cx));

        window.simulate_resize(size(px(1200.), px(6000.)));
        page.update_in(window, |page, _, _| page.as_on("windows"));
        let drawn = frame_texts(&page, window);
        for (key, selector) in NOTES {
            assert!(!drawn.iter().any(|(drawn, _)| drawn == key), "{key}: {drawn:?}");
            assert!(window.debug_bounds(selector).is_none(), "{selector}");
        }
        assert_eq!(editors(&drawn), 2, "both engines have an editor: {drawn:?}");
    }

    #[gpui_kit::test]
    fn wallpaper_smartscreen_is_shown_disabled_on_macos(cx: &mut TestAppContext) {
        const HINT: &str = "Portal.WallpaperSettingPage.SmartScreen.Hint";
        const ROW: &str = "Portal.WallpaperSettingPage.SmartScreen";
        const OFF: &str = "Portal.WallpaperSettingPage.NotSupported";
        let (page, window, queue) = page_on("macos", cx);
        window.simulate_resize(size(px(1200.), px(6000.)));
        // Settings brought over from Windows, with the switch on.
        let stored = PortalSettings {
            webview_smartscreen: true,
            ..PortalSettings::default()
        };
        load(&page, window, stored.clone(), &queue);
        let drawn = frame_keys(&page, window);
        assert!(drawn.iter().any(|key| key == ROW), "{drawn:?}");
        assert!(drawn.iter().any(|key| key == OFF), "{drawn:?}");
        assert!(!drawn.iter().any(|key| key == HINT), "{drawn:?}");
        click(window, "wallpaper-smartscreen");
        assert!(sent(&queue).is_empty(), "the switch is off limits");
        assert_eq!(
            page.read_with(window, |page, _| page.settings.as_ref().map(|s| s.webview_smartscreen)),
            Some(true),
            "the value stays"
        );

        page.update_in(window, |page, _, _| page.as_on("windows"));
        let drawn = frame_keys(&page, window);
        assert!(drawn.iter().any(|key| key == HINT), "{drawn:?}");
        assert!(!drawn.iter().any(|key| key == OFF), "{drawn:?}");
        click(window, "wallpaper-smartscreen");
        assert_eq!(sent(&queue), [change(SettingChange::WebViewSmartScreen(false))]);
    }

    #[gpui_kit::test]
    fn wallpaper_the_built_in_player_of_macos_names_its_codecs(cx: &mut TestAppContext) {
        const READY: &str = "Portal.WallpaperSettingPage.Engine.BuiltIn.Ready";
        const NOTE: &str = "Portal.WallpaperSettingPage.Engine.Hint.CodecBuiltIn";
        let built_in = EngineState::Ready {
            version: Some("15.7.1".to_owned()),
        };
        assert_eq!(
            status_line(EngineType::NebulaLive, Some(&built_in), "macos"),
            StatusLine::Ready {
                text: "Built-in is ready. Uses macOS's own player (AVFoundation).".to_owned(),
                version: Some("Version 15.7.1".to_owned())
            }
        );
        assert_eq!(
            status_line(
                EngineType::NebulaLive,
                Some(&EngineState::Ready { version: None }),
                "windows"
            ),
            StatusLine::Ready {
                text: "Built-in is ready.".to_owned(),
                version: None
            }
        );

        let built_in_settings = PortalSettings {
            video_engine: EngineType::NebulaLive,
            ..PortalSettings::default()
        };
        let mut built_in_report = mac_report(cef_ready());
        built_in_report.engines.push(EngineStateView {
            engine: EngineType::NebulaLive,
            state: built_in,
        });
        let (page, window, queue) = page_on("macos", cx);
        window.simulate_resize(size(px(1200.), px(6000.)));
        let drawn_keys = |page: &Entity<WallpaperPage>, window: &mut VisualTestContext| {
            frame_texts(page, window)
                .into_iter()
                .map(|(key, _)| key)
                .collect::<Vec<_>>()
        };
        load(&page, window, built_in_settings.clone(), &queue);
        report(&page, window, &built_in_report);
        let drawn = drawn_keys(&page, window);
        for key in [READY, NOTE] {
            assert!(drawn.iter().any(|drawn| drawn == key), "{key}: {drawn:?}");
        }
        assert!(window.debug_bounds("wallpaper-codec-note").is_some());

        // Another player: the row says nothing of the built-in one.
        load(&page, window, PortalSettings::default(), &queue);
        let drawn = drawn_keys(&page, window);
        for key in [READY, NOTE] {
            assert!(!drawn.iter().any(|drawn| drawn == key), "{key}: {drawn:?}");
        }
        // Windows and Linux keep their row as it is.
        load(&page, window, built_in_settings, &queue);
        for os in ["windows", "linux"] {
            page.update_in(window, |page, _, _| page.as_on(os));
            let drawn = drawn_keys(&page, window);
            for key in [READY, NOTE] {
                assert!(!drawn.iter().any(|drawn| drawn == key), "{os} {key}: {drawn:?}");
            }
            assert!(window.debug_bounds("wallpaper-codec-note").is_none(), "{os}");
        }
    }
}

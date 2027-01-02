//! The General page (UI-SPEC E7, E8, E9): theme mode, notification area icon, window backdrop with its background image,
//! and the library location. Every control sends a SettingChange and shows only what the service broadcast.

use std::{path::Path, time::Duration};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::{Input, InputEvent},
    slider::{Slider, SliderEvent, SliderState},
};
use gpui_kit::*;
use sucrose_core::{
    language::{self, Language},
    settings::{Backdrop, Stretch, ThemeMode},
};
use sucrose_ipc::portal::{
    MoveOutcome, MoveRefusal, PermissionCause, PermissionsView, PortalRequest, PortalSettings, SettingChange,
    StartupInfo, StartupMode, StartupRefusal,
};
use sucrose_platform::{PlatformError, SettingsPane};

use super::row::{
    Choice, ChoiceSelect, ControlState, NUMBER_WIDTH, NoteButton, NoteLook, NumberField, SELECT_WIDTH, SLIDER_WIDTH,
    SettingRow, accessibility_line, choice_select, control_state, footer_line, label_text, named, not_supported_text,
    on_choice, permission_note, permission_note_below_banner, select_box, select_box_visible, set_choices, show_choice,
    slider_percent,
};
use crate::{
    background::{self, BackgroundError, BackgroundImage},
    banner,
    dialogs::{move_library, priority::PriorityDialog},
    i18n::{self, tr, tr_with},
    ipc::ServiceLink,
    library,
    theme::{Mirror as _, own_direction_tooltip},
    toast,
};

/// Why a backdrop cannot be chosen on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackdropReason {
    /// Windows before 11 (22H2) cannot show Mica, Acrylic or Tabbed.
    RequiresWindows11,
    /// Another operating system has no such material; carries its display name.
    UnavailableOn(String),
}

/// One option of the Window Backdrop select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackdropOption {
    /// The backdrop the option stands for.
    pub value: Backdrop,
    /// Why it cannot be chosen, if it cannot.
    pub reason: Option<BackdropReason>,
}

/// The options of Window Backdrop for a machine that can (`supported`) or cannot show the materials, running `os` (the
/// value of `std::env::consts::OS`).
pub fn backdrop_options(supported: bool, os: &str) -> Vec<BackdropOption> {
    let reason = if os == "windows" {
        BackdropReason::RequiresWindows11
    } else {
        BackdropReason::UnavailableOn(os_display(os))
    };
    Backdrop::ALL
        .iter()
        .map(|value| BackdropOption {
            value: *value,
            // None is the plain window: it works everywhere.
            reason: (!supported && *value != Backdrop::None).then(|| reason.clone()),
        })
        .collect()
}

/// The display name of an `std::env::consts::OS` value.
pub(super) fn os_display(os: &str) -> String {
    match os {
        "windows" => "Windows".to_owned(),
        "macos" => "macOS".to_owned(),
        "linux" => "Linux".to_owned(),
        other => other.to_owned(),
    }
}

/// The text that says why `reason` blocks a backdrop.
pub fn reason_text(reason: &BackdropReason) -> SharedString {
    match reason {
        BackdropReason::RequiresWindows11 => tr("Portal.GeneralSettingPage.WindowBackdrop.RequiresWin11"),
        BackdropReason::UnavailableOn(os) => {
            tr_with("Portal.GeneralSettingPage.WindowBackdrop.Unavailable", &[("os", os)])
        }
    }
}

/// Whether the file at `path` may be offered as the background image by its extension (the legacy file filter).
pub fn image_choice(path: &Path) -> Result<(), BackgroundError> {
    if background::supported_extension(path) {
        Ok(())
    } else {
        Err(BackgroundError::Unsupported)
    }
}

/// The checks a chosen file passes before it is sent to the service: its extension, then that it can be opened. It does
/// file I/O, so it runs on the background executor.
fn check_image_file(path: &Path) -> Result<(), BackgroundError> {
    image_choice(path)?;
    std::fs::File::open(path)
        .map(|_| ())
        .map_err(|error| background::classify_error(&error))
}

/// `path` cut to `max_chars` characters, keeping its end (the file name is what tells paths apart).
pub fn truncate_path(path: &str, max_chars: usize) -> String {
    let count = path.chars().count();
    if count <= max_chars || max_chars == 0 {
        return path.to_owned();
    }
    let keep = max_chars - 1;
    let tail: String = path.chars().skip(count - keep).collect();
    format!("\u{2026}{tail}")
}

/// Why a folder for the library is turned away: the Portal's quick checks and the service's refusals share these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationProblem {
    /// The folder holds files already and the themes are to move into it.
    NotEmpty,
    /// A file cannot be created in the folder.
    NoAccess,
    /// The folder is inside the library or around it.
    Nested,
    /// The folder does not exist.
    Missing,
    /// Another move or a theme change is still running.
    Busy,
    /// macOS keeps the folder from Sucrose (06-71, D-18).
    Denied,
}

impl LocationProblem {
    /// The key of the sentence that says why.
    pub fn text_key(self) -> &'static str {
        match self {
            Self::NotEmpty => "Portal.GeneralSettingPage.PrivateLibrary.LibraryLocation.Empty",
            Self::NoAccess => "Portal.GeneralSettingPage.PrivateLibrary.NoAccess",
            Self::Nested => "Portal.GeneralSettingPage.PrivateLibrary.Nested",
            Self::Missing => "Portal.GeneralSettingPage.PrivateLibrary.Missing",
            Self::Busy => "Portal.GeneralSettingPage.PrivateLibrary.Busy",
            Self::Denied => "Portal.Permission.Folders.MoveDenied",
        }
    }
}

/// What the Portal learns from a folder that passed its quick checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// The folder is the library in use: nothing to do.
    Same,
    /// The service is asked about it.
    Usable,
}

/// The quick checks on a folder the user picked, for immediate feedback; the service decides again (D-11). With the move
/// on the folder must be empty (legacy); either way a file must be creatable in it. It does file I/O, so it runs on the
/// background executor.
pub fn precheck_destination(current: &Path, destination: &Path, move_on: bool) -> Result<Picked, LocationProblem> {
    precheck_with(current, destination, move_on, sucrose_platform::folder_refused)
}

/// [`precheck_destination`] with the rule about a folder the OS keeps from Sucrose given.
fn precheck_with(
    current: &Path,
    destination: &Path,
    move_on: bool,
    refused: fn(&std::io::Error) -> bool,
) -> Result<Picked, LocationProblem> {
    // macOS's refusal has its own sentence; every other error of the folder keeps the general one.
    let problem = |error: std::io::Error| {
        if refused(&error) {
            tracing::warn!(%error, "macOS didn't let Sucrose use the picked folder");
            LocationProblem::Denied
        } else {
            LocationProblem::NoAccess
        }
    };
    if !destination.is_dir() {
        return Err(LocationProblem::Missing);
    }
    let resolved = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if resolved(current) == resolved(destination) {
        return Ok(Picked::Same);
    }
    if move_on && std::fs::read_dir(destination).map_err(problem)?.next().is_some() {
        return Err(LocationProblem::NotEmpty);
    }
    let probe = destination.join(format!(".sucrose-write-test-{}", std::process::id()));
    std::fs::write(&probe, b"")
        .and_then(|()| std::fs::remove_file(&probe))
        .map_err(problem)?;
    Ok(Picked::Usable)
}

/// What the Portal does with the answer of a MoveLibrary request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveEffect {
    /// The location changed: show it and load the library from it.
    Applied,
    /// The folder was turned away: say why under the row.
    Note(LocationProblem),
    /// The move failed and was rolled back: an error toast.
    Failed,
    /// Nothing to show.
    Nothing,
}

/// The effect of `outcome` on the page.
pub fn move_effect(outcome: &MoveOutcome) -> MoveEffect {
    match outcome {
        MoveOutcome::Moved | MoveOutcome::Changed => MoveEffect::Applied,
        MoveOutcome::Refused(refusal) => match refusal {
            MoveRefusal::NotEmpty => MoveEffect::Note(LocationProblem::NotEmpty),
            MoveRefusal::NotWritable => MoveEffect::Note(LocationProblem::NoAccess),
            MoveRefusal::Nested => MoveEffect::Note(LocationProblem::Nested),
            MoveRefusal::Busy => MoveEffect::Note(LocationProblem::Busy),
            MoveRefusal::Missing => MoveEffect::Note(LocationProblem::Missing),
            // The picked folder is the library in use: nothing changes, nothing to say.
            MoveRefusal::Same => MoveEffect::Nothing,
            MoveRefusal::Denied => MoveEffect::Note(LocationProblem::Denied),
        },
        MoveOutcome::Failed { .. } => MoveEffect::Failed,
    }
}

/// The error toast for `info`, the service's answer about startup, `None` when there is nothing to say. `asked` is the
/// mode of the request the answer belongs to; an answer that belongs to no request of this page (a refresh, the answer
/// to another Portal) is `None` and never shows a toast. A refusal has its own text, which names the stored mode, also
/// when the mode asked for is the stored one, and which follows the mode asked for where the way on differs
/// ([`startup_refusal_text`]); without a refusal an answer in another mode than the one asked for means the setting was
/// not saved.
pub fn startup_answer_toast(asked: Option<StartupMode>, info: &StartupInfo) -> Option<SharedString> {
    let asked = asked?;
    match info.refusal {
        Some(refusal) => Some(startup_refusal_text(refusal, asked, info.mode)),
        None if asked != info.mode => Some(tr("Portal.Setting.SaveFailed")),
        None => None,
    }
}

/// How long the sentence about a turned-away folder stays under the row (legacy: 3 s).
const NOTE_TIME: Duration = Duration::from_secs(3);

/// How many characters of a path the rows show before the end is cut; the row's own width cuts what is left.
const PATH_CHARS: usize = 64;
/// How long the opacity slider rests before its value is sent.
const SLIDER_REST: Duration = Duration::from_millis(150);

/// The titles of the page's groups, from the top (UI-SPEC: General).
pub const GROUP_TITLES: [&str; 3] = [
    "Portal.SettingsPage.GroupBehavior",
    "Portal.Area.Sound",
    "Portal.SettingsPage.GroupLibrary",
];

/// The least and the most of the sensitivity of the others-silent rule, in seconds (legacy: 1 to 10).
const SENSITIVITY_RANGE: (u32, u32) = (1, 10);

/// Width of the readout beside the volume slider.
const VOLUME_READOUT_WIDTH: f32 = 48.0;

/// The speaker that shows an Engine Volume of `percent`: crossed out at 0, then one more wave for each third.
pub fn volume_icon(percent: u8) -> IconName {
    match percent {
        0 => IconName::VolumeX,
        1..=33 => IconName::Volume,
        34..=66 => IconName::Volume1,
        _ => IconName::Volume2,
    }
}

pub(crate) fn theme_choices() -> Vec<Choice<ThemeMode>> {
    [
        (ThemeMode::Light, "Portal.GeneralSettingPage.ThemeMode.Light"),
        (ThemeMode::Dark, "Portal.GeneralSettingPage.ThemeMode.Dark"),
        (ThemeMode::System, "Portal.GeneralSettingPage.ThemeMode.System"),
    ]
    .into_iter()
    .map(|(mode, key)| Choice::new(mode, tr(key)))
    .collect()
}

/// The options of Startup at Application Launch. Priority is chosen through its confirmation ([`PriorityDialog`], D-36,
/// TRAY-04); Scheduler is the task `\Sucrose\Sucrose.Service` (D-35). `scheduler_startup` and `priority_startup` are
/// the platform's `Capabilities::scheduler_startup` and `Capabilities::priority_startup`: where this OS has no Task
/// Scheduler, or no Userinit value for Priority, the option stays visible and says so (D-002); an option with a reason
/// cannot be chosen, so it opens no dialog and sends nothing.
pub fn startup_options(scheduler_startup: bool, priority_startup: bool) -> Vec<Choice<StartupMode>> {
    // The shared sentence of a feature this OS lacks (the Wallpaper page rows use it too).
    let unavailable = not_supported_text;
    [
        (
            StartupMode::None,
            "Portal.GeneralSettingPage.ApplicationStartup.Startup.None",
            None,
        ),
        (
            StartupMode::Normal,
            "Portal.GeneralSettingPage.ApplicationStartup.Startup.Normal",
            None,
        ),
        (
            StartupMode::Priority,
            "Portal.GeneralSettingPage.ApplicationStartup.Startup.Priority",
            (!priority_startup).then(unavailable),
        ),
        (
            StartupMode::Scheduler,
            "Portal.GeneralSettingPage.ApplicationStartup.Startup.Scheduler",
            (!scheduler_startup).then(unavailable),
        ),
    ]
    .into_iter()
    .map(|(value, key, reason)| Choice {
        value,
        title: tr(key),
        reason,
        suffix: None,
    })
    .collect()
}

/// The key of the name of a startup mode.
fn startup_title_key(mode: StartupMode) -> &'static str {
    match mode {
        StartupMode::None => "Portal.GeneralSettingPage.ApplicationStartup.Startup.None",
        StartupMode::Normal => "Portal.GeneralSettingPage.ApplicationStartup.Startup.Normal",
        StartupMode::Priority => "Portal.GeneralSettingPage.ApplicationStartup.Startup.Priority",
        StartupMode::Scheduler => "Portal.GeneralSettingPage.ApplicationStartup.Startup.Scheduler",
    }
}

/// The toast for a request for `asked` that the service did not carry out: what went wrong, and the mode startup stays
/// on (`stored`). A refused Windows permission prompt has two texts, because the service asks for one in two cases: a
/// request for Priority asks to add its entry, and a request for any other mode asks to remove that entry when it is
/// there (the stored Priority, or an entry left next to another stored mode). "Choose Priority again" is the way on
/// only for the first.
pub fn startup_refusal_text(refusal: StartupRefusal, asked: StartupMode, stored: StartupMode) -> SharedString {
    let key = match refusal {
        StartupRefusal::UacRefused if asked != StartupMode::Priority => {
            "Portal.GeneralSettingPage.ApplicationStartup.UacRefusedLeave"
        }
        StartupRefusal::UacRefused => "Portal.GeneralSettingPage.ApplicationStartup.UacRefused",
        StartupRefusal::SchedulerFailed => "Portal.GeneralSettingPage.ApplicationStartup.SchedulerFailed",
        StartupRefusal::EntryNotKept => "Portal.GeneralSettingPage.ApplicationStartup.EntryNotKept",
    };
    let name = tr(startup_title_key(stored));
    tr_with(key, &[("mode", &name)])
}

/// The notes under the Startup row for what the service reported: why a stored mode does nothing, that the entry of
/// the stored mode is missing or turned off, and that the C# app also starts. Empty when there is nothing to say.
/// The Run value of Normal and the task of Scheduler have texts of their own, because the way back differs: Task
/// Manager's Startup apps turn the Run value off and on and never list the task, which is turned off in the Task
/// Scheduler and written again (and so turned on) by choosing Scheduler. `scheduler_startup` is the platform's
/// `Capabilities::scheduler_startup`: where this OS has no Task Scheduler the Scheduler option cannot be chosen
/// ([`startup_options`]), so a stored Scheduler gets the text that names Normal, the way that exists there.
/// `priority_startup` is `Capabilities::priority_startup`, with the same rule for a stored Priority. `os` is the value
/// of `std::env::consts::OS`: on macOS an item the OS turned off has no sentence here, because the row's footer shows
/// the note with its button ([`background_note_shown`]).
pub fn startup_note(
    mode: StartupMode,
    entry_present: bool,
    legacy: bool,
    disabled: bool,
    scheduler_startup: bool,
    priority_startup: bool,
    os: &str,
) -> String {
    let mut notes: Vec<SharedString> = Vec::new();
    match mode {
        // No Priority startup here (a setting carried over from Windows): there is no entry on this OS whatever was
        // reported, and "isn't available yet" would promise a mode that never comes; Normal is the way that exists.
        StartupMode::Priority if !priority_startup => {
            notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"));
        }
        // Priority is stored and its Userinit token is missing: the way back is Normal, which writes its own entry.
        StartupMode::Priority if !entry_present => {
            notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"));
        }
        StartupMode::Normal if !entry_present => {
            notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"));
        }
        StartupMode::Normal if disabled && os != "macos" => {
            notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.DisabledByOs"));
        }
        // No Task Scheduler here (a setting carried over from Windows): "Choose Scheduler again" cannot be done.
        StartupMode::Scheduler if !scheduler_startup && (!entry_present || disabled) => {
            notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"));
        }
        StartupMode::Scheduler if !entry_present => {
            notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.NoTask"));
        }
        StartupMode::Scheduler if disabled => {
            notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.TaskDisabled"));
        }
        // Present Priority has its Info alert in the row footer ([`priority_note_shown`]), not a sentence here.
        StartupMode::Priority | StartupMode::Normal | StartupMode::Scheduler | StartupMode::None => {}
    }
    if legacy {
        notes.push(tr("Portal.GeneralSettingPage.ApplicationStartup.LegacyEntry"));
    }
    notes.iter().map(|note| &**note).collect::<Vec<&str>>().join(" ")
}

/// Whether the Startup row's footer shows the permission note about Allow in the Background (D-19): on macOS, while
/// Normal is the stored mode and its login item is there but turned off by the user. A missing item has the NoEntry
/// sentence of [`startup_note`] instead.
pub fn background_note_shown(mode: StartupMode, entry_present: bool, disabled: bool, os: &str) -> bool {
    os == "macos" && mode == StartupMode::Normal && entry_present && disabled
}

/// Whether the Startup row's footer shows the Priority note: Priority is the stored mode, its Userinit token is there
/// and this OS has Priority startup. A stored Priority without its token has the NoEntry sentence of [`startup_note`]
/// instead, which says the opposite.
pub fn priority_note_shown(mode: StartupMode, entry_present: bool, priority_startup: bool) -> bool {
    mode == StartupMode::Priority && entry_present && priority_startup
}

/// The description of the Startup row with the notes of [`startup_note`] after it. The description and each note are
/// texts of their own, so with a note the description is a line put together from several texts: one right-to-left run
/// in Arabic and Hebrew, or the notes would stand at the left of the description they follow.
fn startup_description(note: &str) -> SharedString {
    let base = tr("Portal.GeneralSettingPage.ApplicationStartup.Description");
    if note.is_empty() {
        base
    } else {
        SharedString::from(i18n::composed_line(&format!("{base} {note}")))
    }
}

/// The options of the language row that show at once; the list scrolls beyond them.
const LANGUAGE_VISIBLE: usize = 8;

/// The languages whose texts are all reviewed by a person: no machine-translation note is shown for them (D-22).
const REVIEWED_LANGUAGES: [&str; 2] = ["EN", "TR"];

/// Whether the language row tells that the newer texts of `language` are machine translated.
fn machine_note_shown(language: Language) -> bool {
    !REVIEWED_LANGUAGES.contains(&language.code())
}

/// The keys of the texts of the row that says whether Sucrose's icon is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotifyKeys {
    pub title: &'static str,
    pub description: &'static str,
    /// The checkbox of its footer.
    pub notify_exit: &'static str,
    /// The line under the checkbox while the icon is Invisible, where the OS has one.
    pub hidden: Option<&'static str>,
}

/// The texts of the Notification Area Icon row on the OS `os` (the value of `std::env::consts::OS`): macOS has its menu
/// bar, and says how to get the window back while the icon is hidden (D-32); every other OS keeps the legacy texts.
pub fn notify_keys(os: &str) -> NotifyKeys {
    if os == "macos" {
        NotifyKeys {
            title: "Portal.GeneralSettingPage.NotifyIcon.Mac.Title",
            description: "Portal.GeneralSettingPage.NotifyIcon.Mac.Description",
            notify_exit: "Portal.GeneralSettingPage.NotifyIcon.Mac.NotifyExit",
            hidden: Some("Portal.GeneralSettingPage.NotifyIcon.Mac.Hidden"),
        }
    } else {
        NotifyKeys {
            title: "Portal.GeneralSettingPage.NotifyIcon",
            description: "Portal.GeneralSettingPage.NotifyIcon.Description",
            notify_exit: "Portal.GeneralSettingPage.NotifyIcon.NotifyExit",
            hidden: None,
        }
    }
}

pub(crate) fn notify_choices() -> Vec<Choice<bool>> {
    vec![
        Choice::new(true, tr("Portal.GeneralSettingPage.NotifyIcon.Notify.Show")),
        Choice::new(false, tr("Portal.GeneralSettingPage.NotifyIcon.Notify.Hide")),
    ]
}

pub(crate) fn backdrop_choices(supported: bool) -> Vec<Choice<Backdrop>> {
    backdrop_options(supported, std::env::consts::OS)
        .into_iter()
        .map(|option| {
            let key = match option.value {
                Backdrop::None => "Portal.Enum.WindowBackdropType.None",
                Backdrop::Mica => "Portal.Enum.WindowBackdropType.Mica",
                Backdrop::Acrylic => "Portal.Enum.WindowBackdropType.Acrylic",
                Backdrop::Tabbed => "Portal.Enum.WindowBackdropType.Tabbed",
            };
            Choice {
                value: option.value,
                title: tr(key),
                reason: option.reason.as_ref().map(reason_text),
                suffix: None,
            }
        })
        .collect()
}

pub(crate) fn stretch_choices() -> Vec<Choice<Stretch>> {
    [
        (Stretch::None, "Portal.Enum.Stretch.None"),
        (Stretch::Fill, "Portal.Enum.Stretch.Fill"),
        (Stretch::Uniform, "Portal.Enum.Stretch.Uniform"),
        (Stretch::UniformToFill, "Portal.Enum.Stretch.UniformToFill"),
    ]
    .into_iter()
    .map(|(stretch, key)| Choice::new(stretch, tr(key)))
    .collect()
}

/// The General settings page.
pub struct GeneralPage {
    link: ServiceLink,
    settings: Option<PortalSettings>,
    connected: bool,
    /// The scroll position of the page, kept while the labels are built again.
    scroll: ScrollHandle,
    /// Whether this OS can show a window backdrop; the Backdrop options are built from it again at a language switch.
    window_backdrop: bool,
    /// Whether this OS has a Task Scheduler; the Startup options are built from it again at a language switch.
    scheduler_startup: bool,
    /// Whether this OS has Priority startup (the Userinit value); read with `scheduler_startup` and used like it.
    priority_startup: bool,
    /// The OS the page is on (`std::env::consts::OS`); a field, so the macOS page is tested on every machine.
    os: &'static str,
    /// Opens a pane of the OS's settings for the button of a permission note.
    open_pane: fn(SettingsPane) -> Result<(), PlatformError>,
    /// What the service told the OS has not allowed; empty until it told.
    permissions: PermissionsView,
    /// Whether the banner above the page says that Sucrose can't hear the Mac's sound.
    audio_banner: bool,
    /// The background image layer, whose decode error the Background image row shows.
    background: Entity<BackgroundImage>,
    /// The Application Language select over the 25 languages.
    language: ChoiceSelect<Language>,
    /// The language the Portal shows now; the select shows it again when a change is refused or cannot be applied.
    language_shown: Language,
    theme: ChoiceSelect<ThemeMode>,
    startup: ChoiceSelect<StartupMode>,
    notify: ChoiceSelect<bool>,
    backdrop: ChoiceSelect<Backdrop>,
    stretch: ChoiceSelect<Stretch>,
    opacity: Entity<SliderState>,
    /// The send that waits for the slider to rest; replacing it cancels the one before.
    opacity_rest: Option<Task<()>>,
    /// The Engine Volume slider; it sends on release only.
    volume: Entity<SliderState>,
    /// The sensitivity of the others-silent rule, 1 to 10 seconds.
    sensitivity: NumberField,
    /// Why the image the user picked last was not used.
    image_error: Option<BackgroundError>,
    /// The folder a MoveLibrary request is on its way for; the answer says what became of it.
    pending_move: Option<String>,
    /// What the service last reported about the start entry; the notes under the row come from it.
    startup_info: Option<StartupInfo>,
    /// The mode a SetStartup request is on its way for; the answer says what became of it.
    pending_startup: Option<StartupMode>,
    /// The service reports that the library is being moved.
    moving: bool,
    /// Why the folder picked last was turned away; goes by itself after [`NOTE_TIME`].
    location_note: Option<LocationProblem>,
    /// Clears the note; replacing it cancels the one before.
    note_timer: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl GeneralPage {
    /// A page that shows skeletons until the service reports the settings; `window_backdrop` says whether this OS can show
    /// a window backdrop, `scheduler_startup` whether it has a Task Scheduler for Scheduler startup and
    /// `priority_startup` whether it has Priority startup.
    pub fn new(
        link: ServiceLink,
        window_backdrop: bool,
        scheduler_startup: bool,
        priority_startup: bool,
        background: Entity<BackgroundImage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let language_shown = i18n::applied_language(cx);
        let language = choice_select(Self::language_choices(), Some(&language_shown), window, cx);
        let theme = choice_select(theme_choices(), None, window, cx);
        let startup = choice_select(startup_options(scheduler_startup, priority_startup), None, window, cx);
        let notify = choice_select(notify_choices(), None, window, cx);
        let backdrop = choice_select(backdrop_choices(window_backdrop), None, window, cx);
        let stretch = choice_select(stretch_choices(), None, window, cx);
        let opacity = cx.new(|_| SliderState::new().min(0.0).max(100.0).step(1.0).default_value(100.0));
        let volume = cx.new(|_| SliderState::new().min(0.0).max(100.0).step(1.0).default_value(0.0));
        let sensitivity = NumberField::new(SENSITIVITY_RANGE.0, SENSITIVITY_RANGE.1, window, cx);
        let subscriptions = vec![
            // No confirmation: the language applies at once and the service keeps it (UI-06).
            on_choice(&language, window, cx, |this, language, _, _| {
                this.send(SettingChange::Culture(Some(language.code().to_owned())));
            }),
            on_choice(&theme, window, cx, |this, mode, _, _| {
                this.send(SettingChange::ThemeMode(mode));
            }),
            // The select shows the requested value at once; the answer of the service puts the stored one back.
            // Priority first asks its confirmation.
            on_choice(&startup, window, cx, |this, mode, window, cx| {
                this.choose_startup(mode, window, cx);
            }),
            on_choice(&notify, window, cx, |this, visible, _, _| {
                this.send(SettingChange::AppVisible(visible));
            }),
            on_choice(&backdrop, window, cx, |this, backdrop, _, _| {
                this.send(SettingChange::Backdrop(backdrop));
            }),
            on_choice(&stretch, window, cx, |this, stretch, _, _| {
                this.send(SettingChange::BackgroundStretch(stretch));
            }),
            // The slider sends on release, or when it has rested for a moment.
            cx.subscribe_in(&opacity, window, |this, _, event: &SliderEvent, _, cx| match event {
                SliderEvent::Change(value) => this.rest_then_send_opacity(slider_percent(value.start()), cx),
                SliderEvent::Release(value) => {
                    this.opacity_rest = None;
                    this.send_opacity(slider_percent(value.start()));
                }
            }),
            // Dragging the volume only moves the icon and the readout; the volume is sent once, on release.
            cx.subscribe_in(&volume, window, |this, _, event: &SliderEvent, _, cx| match event {
                SliderEvent::Change(_) => cx.notify(),
                SliderEvent::Release(value) => {
                    this.send_volume(slider_percent(value.start()));
                    cx.notify();
                }
            }),
            // Enter and leaving the field commit what was typed (UI-SPEC: not per keystroke).
            cx.subscribe_in(&sensitivity.state, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_sensitivity(window, cx);
                }
            }),
            // The layer's decode error shows in the row.
            cx.observe(&background, |_, _, cx| cx.notify()),
        ];
        Self {
            link,
            settings: None,
            connected: false,
            scroll: ScrollHandle::new(),
            window_backdrop,
            scheduler_startup,
            priority_startup,
            os: std::env::consts::OS,
            open_pane: |pane| sucrose_platform::current().open_settings_pane(pane),
            permissions: PermissionsView::default(),
            audio_banner: false,
            background,
            language,
            language_shown,
            theme,
            startup,
            notify,
            backdrop,
            stretch,
            opacity,
            opacity_rest: None,
            volume,
            sensitivity,
            image_error: None,
            pending_move: None,
            startup_info: None,
            pending_startup: None,
            moving: false,
            location_note: None,
            note_timer: None,
            _subscriptions: subscriptions,
        }
    }

    /// Whether the service is connected.
    pub fn set_connected(&mut self, connected: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.connected != connected {
            self.connected = connected;
            if !connected {
                // The answer of a request that was in flight is lost with the connection (the service ended while a
                // permission prompt was open, say): the Startup select shows the stored mode again and can be used.
                self.pending_move = None;
                if self.pending_startup.take().is_some() {
                    self.show_stored_startup(window, cx);
                }
            }
            cx.notify();
        }
    }

    /// The page as it is on the OS `os`, whatever machine the test runs on.
    #[cfg(test)]
    pub(crate) fn as_on(&mut self, os: &'static str) {
        self.os = os;
    }

    /// Where the button of a permission note opens its pane, replaced so that a test opens nothing.
    #[cfg(test)]
    pub(crate) fn set_pane_opener(&mut self, open: fn(SettingsPane) -> Result<(), PlatformError>) {
        self.open_pane = open;
    }

    /// What the service told the OS has not allowed (06-61); the notes of the rows follow it.
    pub fn set_permissions(&mut self, view: &PermissionsView, cx: &mut Context<Self>) {
        if self.permissions != *view {
            self.permissions = view.clone();
            cx.notify();
        }
    }

    /// Whether the banner above the page says the sentence of the audio note now; the note then steps aside.
    pub fn set_audio_banner(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.audio_banner != shown {
            self.audio_banner = shown;
            cx.notify();
        }
    }

    /// Whether the Sound group shows the note about the Mac's sound now: on macOS while the service tells the refusal and
    /// no banner says the same sentence above the page (the maintainer, 2027-01-02).
    fn shows_audio_note(&self) -> bool {
        self.os == "macos"
            && !self.audio_banner
            && self.permissions.causes.contains(&PermissionCause::SystemAudioDenied)
    }

    /// The service says whether the library is being moved: the row shows the progress text and its controls rest.
    pub fn set_moving(&mut self, moving: bool, cx: &mut Context<Self>) {
        if self.moving != moving {
            self.moving = moving;
            cx.notify();
        }
    }

    /// Whether the library location is being changed: a request is on its way or the service reports the move.
    fn changing_location(&self) -> bool {
        self.moving || self.pending_move.is_some()
    }

    /// The service answered a MoveLibrary request. Returns the new location when it was applied, so the app can load the
    /// library from it.
    pub fn on_move_result(
        &mut self,
        outcome: &MoveOutcome,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let destination = self.pending_move.take();
        let applied = match move_effect(outcome) {
            MoveEffect::Applied => {
                let location = destination?;
                if let Some(settings) = &mut self.settings {
                    settings.library_location.clone_from(&location);
                }
                self.location_note = None;
                Some(location)
            }
            MoveEffect::Note(problem) => {
                self.show_note(problem, cx);
                None
            }
            MoveEffect::Failed => {
                if let MoveOutcome::Failed { reason } = outcome {
                    tracing::warn!(%reason, "the service could not move the library");
                }
                toast::show_error(tr("Portal.GeneralSettingPage.PrivateLibrary.MoveFailed"), window, cx);
                None
            }
            MoveEffect::Nothing => None,
        };
        cx.notify();
        applied
    }

    /// Shows why a folder was turned away, for [`NOTE_TIME`].
    fn show_note(&mut self, problem: LocationProblem, cx: &mut Context<Self>) {
        self.location_note = Some(problem);
        self.note_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTE_TIME).await;
            this.update(cx, |this, cx| {
                this.location_note = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Asks the service to move the library to `destination`; the page waits for its answer.
    fn start_move(&mut self, destination: String, cx: &mut Context<Self>) {
        if self.state() != ControlState::Enabled || self.changing_location() {
            return;
        }
        self.location_note = None;
        self.pending_move = Some(destination.clone());
        self.link.send(PortalRequest::MoveLibrary { destination });
        cx.notify();
    }

    /// Opens the folder picker; the folder is checked on the background executor, then the confirmation opens (Move on)
    /// or the request goes straight to the service (Move off).
    fn choose_location(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        if self.changing_location() {
            return;
        }
        let (current, move_on) = (library::location_of(settings), settings.library_move);
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Portal.LibraryPage.ChangeLocation")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let checked = cx
                .background_executor()
                .spawn(async move {
                    let picked = precheck_destination(&current, &path, move_on)?;
                    let text = path.to_str().map(str::to_owned).ok_or(LocationProblem::Missing)?;
                    // Looked at only when the confirmation needs it; this is the background executor.
                    let classic = move_on && picked == Picked::Usable && move_library::classic_app_present();
                    Ok::<_, LocationProblem>((picked, text, classic))
                })
                .await;
            this.update_in(cx, |this, window, cx| this.on_picked(checked, move_on, window, cx))
                .ok();
        })
        .detach();
    }

    /// The picked folder passed or failed the quick checks.
    fn on_picked(
        &mut self,
        checked: Result<(Picked, String, bool), LocationProblem>,
        move_on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match checked {
            Err(problem) => self.show_note(problem, cx),
            Ok((Picked::Same, ..)) => {}
            // Move off changes the location only, so there is nothing to confirm (UI-SPEC Copywriting).
            Ok((Picked::Usable, text, _)) if !move_on => self.start_move(text, cx),
            Ok((Picked::Usable, text, classic)) => {
                let this = cx.weak_entity();
                let destination = text.clone();
                move_library::open(
                    text,
                    classic,
                    move |_, cx| {
                        this.update(cx, |page, cx| page.start_move(destination.clone(), cx))
                            .ok();
                    },
                    window,
                    cx,
                );
            }
        }
    }

    /// The service reported every setting (Welcome): every control shows its value.
    pub fn load(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(settings.clone());
        show_choice(&self.theme, &settings.theme_mode, window, cx);
        show_choice(
            &self.startup,
            &StartupMode::from_run_startup(settings.run_startup),
            window,
            cx,
        );
        show_choice(&self.notify, &settings.app_visible, window, cx);
        show_choice(&self.backdrop, &settings.backdrop, window, cx);
        show_choice(&self.stretch, &settings.background_stretch, window, cx);
        self.show_opacity(settings.background_opacity, window, cx);
        self.show_sound(settings, window, cx);
        cx.notify();
    }

    /// The options of the Application Language select: the 25 languages by their own names.
    /// Each is shown by its own name, never translated, in the legacy order.
    pub fn language_choices() -> Vec<Choice<Language>> {
        language::ALL
            .into_iter()
            .map(|language| Choice::new(language, SharedString::from(language.name())))
            .collect()
    }

    /// The language changed: every select holds its options in the new language again, with the same value chosen.
    pub fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        set_choices(&self.theme, theme_choices(), window, cx);
        set_choices(
            &self.startup,
            startup_options(self.scheduler_startup, self.priority_startup),
            window,
            cx,
        );
        set_choices(&self.notify, notify_choices(), window, cx);
        set_choices(&self.backdrop, backdrop_choices(self.window_backdrop), window, cx);
        set_choices(&self.stretch, stretch_choices(), window, cx);
        cx.notify();
    }

    /// The language the select shows, for the live switch test.
    #[cfg(test)]
    pub fn language_snapshot(&self, cx: &App) -> Option<Language> {
        self.language.read(cx).selected_value().copied()
    }

    /// The language select, for the tests that leave it where a pick in its list does.
    #[cfg(test)]
    pub fn language_select(&self) -> &ChoiceSelect<Language> {
        &self.language
    }

    /// The scroll position of the page, for the live switch test.
    #[cfg(test)]
    pub fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// The values the selects show now, for the live switch test.
    #[cfg(test)]
    pub fn selection_snapshot(&self, cx: &App) -> Vec<String> {
        fn shown<T: Clone + PartialEq + std::fmt::Debug + 'static>(select: &ChoiceSelect<T>, cx: &App) -> String {
            format!("{:?}", select.read(cx).selected_value())
        }
        vec![
            shown(&self.theme, cx),
            shown(&self.startup, cx),
            shown(&self.notify, cx),
            shown(&self.backdrop, cx),
            shown(&self.stretch, cx),
        ]
    }

    /// The Portal now shows `language`: the select shows it, and the machine-translation note follows it.
    pub fn show_language(&mut self, language: Language, window: &mut Window, cx: &mut Context<Self>) {
        self.language_shown = language;
        show_choice(&self.language, &language, window, cx);
        cx.notify();
    }

    /// The page was opened (or the service reported again while it is shown): ask the service about the start entries.
    /// They are read only now, never polled (D-08).
    pub fn on_opened(&mut self, cx: &mut Context<Self>) {
        // Not while a change is running: the service answers a read with the stored mode, which is not the answer of
        // the change the select waits for.
        if self.state() == ControlState::Enabled && self.pending_startup.is_none() {
            self.link.send(PortalRequest::RefreshStartup);
        }
        cx.notify();
    }

    /// The service answered with how Sucrose starts with the OS: the select shows the stored mode, and a request that
    /// did not end in the mode it asked for says so.
    pub fn on_startup(&mut self, info: &StartupInfo, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = startup_answer_toast(self.pending_startup.take(), info) {
            // The toast says why; the select returns to the stored mode below.
            toast::show_error(text, window, cx);
        }
        self.startup_info = Some(*info);
        show_choice(&self.startup, &info.mode, window, cx);
        cx.notify();
    }

    /// Whether the Startup row shows the permission note now: never before the service has answered.
    fn shows_background_note(&self) -> bool {
        self.startup_info
            .is_some_and(|info| background_note_shown(info.mode, info.entry_present, info.disabled_by_os, self.os))
    }

    /// The window became the active one: while the permission note shows, the startup state is read again, so a person
    /// who comes back from System Settings sees what they changed there. Without the note nothing is sent, and nothing
    /// is polled (D-19, D-008).
    pub fn on_window_active(&mut self, cx: &mut Context<Self>) {
        if self.shows_background_note() {
            self.on_opened(cx);
        }
    }

    /// The button of the note and of the banner about the Mac's sound: opens the pane where the person allows it.
    pub fn open_audio_pane(&self, cx: &mut Context<Self>) {
        self.open_settings_pane(SettingsPane::SystemAudio, cx);
    }

    /// The button of a permission note: opens `pane` off the UI thread. It changes nothing by itself and needs no
    /// service; a pane that does not open is logged and the note stays.
    pub(crate) fn open_settings_pane(&self, pane: SettingsPane, cx: &mut Context<Self>) {
        let open = self.open_pane;
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = open(pane) {
                    tracing::warn!(%error, ?pane, "the settings pane cannot be opened");
                }
            })
            .detach();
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
        match change {
            SettingChange::ThemeMode(_) => show_choice(&self.theme, &settings.theme_mode, window, cx),
            // The select shows the language that is applied; a refused change puts it back.
            SettingChange::Culture(_) => show_choice(&self.language, &self.language_shown, window, cx),
            SettingChange::AppVisible(_) => show_choice(&self.notify, &settings.app_visible, window, cx),
            SettingChange::Backdrop(_) => show_choice(&self.backdrop, &settings.backdrop, window, cx),
            SettingChange::BackgroundStretch(_) => {
                show_choice(&self.stretch, &settings.background_stretch, window, cx);
            }
            SettingChange::BackgroundOpacity(_) => self.show_opacity(settings.background_opacity, window, cx),
            SettingChange::WallpaperVolume(_) | SettingChange::VolumeSilentSensitivity(_) => {
                self.show_sound(settings, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// Whether the keyboard is in a select of this page (Escape then belongs to it).
    pub fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.language.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.theme.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.startup.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.notify.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.backdrop.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.stretch.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.sensitivity.focused(window, cx)
    }

    fn state(&self) -> ControlState {
        control_state(self.settings.is_some(), self.connected)
    }

    /// Sends `change`; the controls keep showing the broadcast value until the service answers.
    fn send(&self, change: SettingChange) {
        if self.state() == ControlState::Enabled {
            self.link.send(PortalRequest::Change(change));
        }
    }

    /// Asks the service for `mode`; the select already shows it, and the answer decides what stays.
    fn send_startup(&mut self, mode: StartupMode) {
        if self.state() == ControlState::Enabled {
            self.pending_startup = Some(mode);
            self.link.send(PortalRequest::SetStartup(mode));
        }
    }

    /// Whether the Startup select rests: a change is on its way and its answer has not come.
    fn startup_rests(&self) -> bool {
        self.pending_startup.is_some()
    }

    /// The mode startup is stored on, as the service last said; before its first answer, the setting.
    fn stored_startup(&self) -> Option<StartupMode> {
        self.startup_info.map(|info| info.mode).or_else(|| {
            self.settings
                .as_ref()
                .map(|settings| StartupMode::from_run_startup(settings.run_startup))
        })
    }

    /// The Startup select shows the stored mode again, without telling anyone.
    fn show_stored_startup(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mode) = self.stored_startup() {
            show_choice(&self.startup, &mode, window, cx);
        }
    }

    /// The user picked `mode` in the Startup select. Priority only opens its confirmation: nothing is sent until the
    /// user turns it on; every other mode goes to the service at once. While a change is running the select cannot be
    /// used, so a pick that still arrives is put back.
    fn choose_startup(&mut self, mode: StartupMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.state() != ControlState::Enabled {
            return;
        }
        if self.pending_startup.is_some() {
            self.show_stored_startup(window, cx);
            return;
        }
        if mode != StartupMode::Priority {
            self.send_startup(mode);
            return;
        }
        let confirm = cx.weak_entity();
        let keep = confirm.clone();
        PriorityDialog::open(
            window,
            cx,
            move |window, cx| {
                confirm.update(cx, |page, cx| page.confirm_priority(window, cx)).ok();
            },
            move |window, cx| {
                keep.update(cx, |page, cx| {
                    page.show_stored_startup(window, cx);
                    cx.notify();
                })
                .ok();
            },
        );
    }

    /// The user pressed Turn On Priority Startup: the service process may take the foreground for the Windows
    /// permission prompt it asks for, then the request goes out and the select waits for the answer.
    fn confirm_priority(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state() == ControlState::Enabled && self.pending_startup.is_none() {
            self.link.grant_service_foreground();
            self.send_startup(StartupMode::Priority);
        } else {
            // The service went away while the question was open: nothing is sent.
            self.show_stored_startup(window, cx);
        }
        cx.notify();
    }

    fn show_opacity(&self, percent: u8, window: &mut Window, cx: &mut App) {
        self.opacity
            .update(cx, |slider, cx| slider.set_value(f32::from(percent), window, cx));
    }

    /// The volume slider and the sensitivity field show the broadcast values.
    fn show_sound(&self, settings: &PortalSettings, window: &mut Window, cx: &mut App) {
        self.volume.update(cx, |slider, cx| {
            slider.set_value(f32::from(settings.sound.volume), window, cx)
        });
        self.sensitivity.show(u32::from(settings.sound.sensitivity), window, cx);
    }

    /// Sends the Engine Volume the slider was released on, unless it is the one the service reported.
    fn send_volume(&self, percent: u8) {
        if self.settings.as_ref().is_some_and(|s| s.sound.volume != percent) {
            self.send(SettingChange::WallpaperVolume(percent));
        }
    }

    /// Commits the sensitivity field: the clamped value is shown and sent when it differs from the broadcast one.
    fn commit_sensitivity(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let previous = u32::from(settings.sound.sensitivity);
        if self.state() != ControlState::Enabled {
            self.sensitivity.show(previous, window, cx);
            return;
        }
        if let Some(value) = self.sensitivity.commit(previous, window, cx) {
            let seconds = u8::try_from(value).unwrap_or(u8::try_from(SENSITIVITY_RANGE.1).unwrap_or(10));
            self.link
                .send(PortalRequest::Change(SettingChange::VolumeSilentSensitivity(seconds)));
        }
    }

    fn send_opacity(&self, percent: u8) {
        if self.settings.as_ref().is_some_and(|s| s.background_opacity != percent) {
            self.send(SettingChange::BackgroundOpacity(percent));
        }
    }

    fn rest_then_send_opacity(&mut self, percent: u8, cx: &mut Context<Self>) {
        self.opacity_rest = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLIDER_REST).await;
            this.update(cx, |this, cx| {
                this.send_opacity(percent);
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Opens the file picker; the chosen file is checked on the background executor and only then sent to the service.
    fn choose_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Title")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let checked = cx
                .background_executor()
                .spawn(async move {
                    check_image_file(&path)?;
                    path.to_str().map(str::to_owned).ok_or(BackgroundError::Unsupported)
                })
                .await;
            this.update_in(cx, |this, _, cx| {
                match checked {
                    Ok(path) => {
                        this.image_error = None;
                        this.send(SettingChange::BackgroundImage(path));
                    }
                    // The setting is not changed; the row says why.
                    Err(error) => this.image_error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn remove_image(&mut self, cx: &mut Context<Self>) {
        self.image_error = None;
        self.send(SettingChange::BackgroundImage(String::new()));
        cx.notify();
    }

    /// A switch-less checkbox that shows `checked` and sends the change `make` builds from the new value. Its label names a
    /// row of the settings completeness table.
    fn checkbox(
        &self,
        id: &'static str,
        checked: bool,
        label: SharedString,
        disabled: bool,
        make: fn(bool) -> SettingChange,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        named(
            &label,
            Checkbox::new(id)
                // The mark is for the view tests, which look where the box stands.
                .debug_selector(move || id.to_owned())
                .label(label.clone())
                .checked(checked)
                .disabled(disabled)
                .on_click(cx.listener(move |this, value: &bool, _, _| this.send(make(*value)))),
        )
    }
}

/// A path as a row shows it: cut from the front, ellipsis at the end by the row's width, the whole path as the tooltip.
fn path_text(id: &'static str, path: &str, width: Option<f32>, cx: &App) -> AnyElement {
    let full = SharedString::from(path.to_owned());
    let mut text = div()
        .id(id)
        .debug_selector(|| id.to_owned())
        .min_w_0()
        .truncate()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(truncate_path(path, PATH_CHARS));
    text = match width {
        Some(width) => text.w(px(width)).flex_none(),
        None => text.flex_1(),
    };
    text.tooltip(own_direction_tooltip(&full)).into_any_element()
}

impl EventEmitter<NoteButton> for GeneralPage {}

impl Render for GeneralPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state();
        let disabled = state.disabled();
        let settings = self.settings.clone();
        let muted = cx.theme().muted_foreground;

        let mut language_row = SettingRow::new(
            tr("Portal.GeneralSettingPage.ApplicationLanguage"),
            Some(tr("Portal.GeneralSettingPage.ApplicationLanguage.Description")),
        )
        .control(
            select_box_visible(&self.language, disabled, LANGUAGE_VISIBLE),
            SELECT_WIDTH,
        );
        // The legacy texts are human translations; only the newer ones are machine translated (D-22).
        if machine_note_shown(self.language_shown) {
            language_row = language_row.footer(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(tr("Portal.GeneralSettingPage.ApplicationLanguage.MachineNote")),
            );
        }
        let language_row = language_row.state(state).build(cx);

        let theme = SettingRow::new(
            tr("Portal.GeneralSettingPage.ThemeMode"),
            Some(tr("Portal.GeneralSettingPage.ThemeMode.Description")),
        )
        .control(select_box(&self.theme, disabled), SELECT_WIDTH)
        .state(state)
        .build(cx);

        // The notes are part of the description, so they wrap with it; they wait for the first answer of the service.
        let description = startup_description(&self.startup_info.map_or_else(String::new, |info| {
            startup_note(
                info.mode,
                info.entry_present,
                info.legacy_entry,
                info.disabled_by_os,
                self.scheduler_startup,
                self.priority_startup,
                self.os,
            )
        }));
        let priority_note = self
            .startup_info
            .is_some_and(|info| priority_note_shown(info.mode, info.entry_present, self.priority_startup));
        let mut startup = SettingRow::new(tr("Portal.GeneralSettingPage.ApplicationStartup"), Some(description))
            // The select rests while a change is on its way: the service answers a second request at once with the
            // stored mode, and a permission prompt can stay open for a long time.
            .control(
                select_box(&self.startup, disabled || self.startup_rests()),
                SELECT_WIDTH,
            );
        if priority_note {
            startup = startup.footer(Alert::info(
                "priority-note",
                tr("Portal.GeneralSettingPage.ApplicationStartup.PriorityNote"),
            ));
        }
        if self.shows_background_note() {
            let open = cx.listener(|this, _: &ClickEvent, _, cx| this.open_settings_pane(SettingsPane::LoginItems, cx));
            startup = startup.footer(permission_note(
                "startup-background-note",
                NoteLook::Warning,
                tr("Portal.GeneralSettingPage.ApplicationStartup.BackgroundOff"),
                Some((tr("Portal.Permission.OpenSettings"), Box::new(open))),
                window,
                cx,
            ));
        }
        let startup = startup.state(state).build(cx);

        let keys = notify_keys(self.os);
        let mut notify = SettingRow::new(tr(keys.title), Some(tr(keys.description)))
            .control(select_box(&self.notify, disabled), SELECT_WIDTH)
            .footer(self.checkbox(
                "app-exit",
                settings.as_ref().is_some_and(|s| s.app_exit),
                tr(keys.notify_exit),
                disabled,
                SettingChange::AppExit,
                cx,
            ));
        // The way back to a hidden icon stands there while the select shows Invisible.
        if let Some(key) = keys.hidden
            && self.notify.read(cx).selected_value() == Some(&false)
        {
            notify = notify.footer(
                div()
                    .text_start()
                    .text_xs()
                    .text_color(muted)
                    .debug_selector(|| "notify-hidden-line".to_owned())
                    .child(tr(key)),
            );
        }
        let notify = notify.state(state).build(cx);

        // The background image: pick, remove and the path; a picked file that cannot be used, or a stored one that cannot
        // be decoded, says so in its row and changes nothing.
        let image_path = settings
            .as_ref()
            .map(|s| s.background_image.clone())
            .unwrap_or_default();
        let image_error = self.image_error.or_else(|| self.background.read(cx).error());
        let image_line = crate::theme::row()
            .w_full()
            .gap_2()
            .items_center()
            .child({
                let select = tr("Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Select");
                named(
                    &select,
                    Button::new("background-select")
                        .primary()
                        .label(select.clone())
                        .disabled(disabled)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.choose_image(window, cx))),
                )
            })
            .child(
                Button::new("background-remove")
                    .label(tr("Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Remove"))
                    .disabled(disabled || image_path.is_empty())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.remove_image(cx))),
            )
            .child(if image_path.is_empty() {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(tr("Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.None"))
                    .into_any_element()
            } else {
                path_text("background-path", &image_path, None, cx)
            });
        let opacity = self.opacity.read(cx).value().start();
        let mut backdrop = SettingRow::new(
            tr("Portal.GeneralSettingPage.WindowBackdrop"),
            Some(tr("Portal.GeneralSettingPage.WindowBackdrop.Description")),
        )
        .control(select_box(&self.backdrop, disabled), SELECT_WIDTH)
        .footer(image_line);
        if let Some(error) = image_error {
            backdrop = backdrop.footer(
                div()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(tr(error.text_key())),
            );
        }
        let backdrop = backdrop
            .footer(footer_line(
                label_text("Portal.GeneralSettingPage.WindowBackdrop.BackdropStretch"),
                select_box(&self.stretch, disabled),
            ))
            .footer(footer_line(
                label_text("Portal.GeneralSettingPage.WindowBackdrop.BackdropOpacity"),
                crate::theme::row()
                    .gap_3()
                    .items_center()
                    .child(Slider::new(&self.opacity).w(px(SLIDER_WIDTH)).disabled(disabled))
                    .child(
                        div()
                            .w(px(40.))
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{}%", slider_percent(opacity))),
                    ),
            ))
            .state(state)
            .build(cx);

        // Library Location: the folder in use, the picker and the move switch. While the location changes the row shows the
        // progress text and rests.
        let changing = self.changing_location();
        let location = settings
            .as_ref()
            .map(|s| library::location_of(s).to_string_lossy().into_owned())
            .unwrap_or_default();
        let open_target = location.clone();
        let library_row = SettingRow::new(
            tr("Portal.GeneralSettingPage.PrivateLibrary"),
            Some(tr("Portal.GeneralSettingPage.PrivateLibrary.Description")),
        )
        .control(
            crate::theme::row()
                .gap_2()
                .items_center()
                .child(path_text("library-path", &location, Some(LOCATION_WIDTH), cx))
                .child({
                    let tip = tr("Portal.GeneralSettingPage.PrivateLibrary.OpenFolder");
                    Button::new("library-open")
                        .ghost()
                        .icon(IconName::FolderOpen)
                        .tooltip(tip.clone()) // tooltip: Portal.GeneralSettingPage.PrivateLibrary.OpenFolder
                        .accessibility_label(tip)
                        .on_click(move |_, _, cx| cx.reveal_path(Path::new(&open_target)))
                }),
            LOCATION_WIDTH,
        )
        .footer(
            crate::theme::row().w_full().gap_3().items_center().child(
                Button::new("library-change")
                    .primary()
                    .label(tr("Portal.LibraryPage.ChangeLocation"))
                    .disabled(disabled || changing)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.choose_location(window, cx))),
            ),
        )
        .footer(self.checkbox(
            "library-move",
            settings.as_ref().is_some_and(|s| s.library_move),
            tr("Portal.GeneralSettingPage.PrivateLibrary.LibraryMove"),
            disabled || changing,
            SettingChange::LibraryMove,
            cx,
        ));
        let library_row = if changing {
            library_row.footer(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(tr("Portal.GeneralSettingPage.PrivateLibrary.LibraryLocation.Move")),
            )
        } else {
            library_row
        };
        let library_row = match self.location_note {
            Some(problem) => library_row.footer(
                div()
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(tr(problem.text_key())),
            ),
            None => library_row,
        }
        .state(state)
        .build(cx);

        // Engine Volume: the level speaker, the slider and the number; the sound rules sit under it.
        let level = slider_percent(self.volume.read(cx).value().start());
        let mut sound_row = SettingRow::new(
            tr("Portal.GeneralSettingPage.EngineVolume"),
            Some(tr("Portal.GeneralSettingPage.EngineVolume.Description")),
        )
        .control(
            crate::theme::row()
                .gap_3()
                .items_center()
                .child(Icon::new(volume_icon(level)).small().text_color(muted))
                .child(Slider::new(&self.volume).w(px(SLIDER_WIDTH)).disabled(disabled))
                .child(
                    div()
                        .w(px(VOLUME_READOUT_WIDTH))
                        .text_xs()
                        .text_color(muted)
                        .child(format!("{level}%")),
                ),
            SLIDER_WIDTH + VOLUME_READOUT_WIDTH + 52.0,
        )
        .footer(self.checkbox(
            "volume-desktop",
            settings.as_ref().is_some_and(|s| s.sound.desktop),
            tr("Portal.GeneralSettingPage.EngineVolume.VolumeDesktop"),
            disabled,
            SettingChange::VolumeDesktop,
            cx,
        ));
        // Right under the checkbox that asks whether the desktop has the focus (D-13).
        if self.os == "macos" {
            let grant = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NoteButton(SettingsPane::Accessibility)));
            let causes = &self.permissions.causes;
            if let Some(line) = accessibility_line("general-accessibility-note", causes, Box::new(grant), window, cx) {
                sound_row = sound_row.footer(line);
            }
        }
        sound_row = sound_row.footer(self.checkbox(
            "volume-silent",
            settings.as_ref().is_some_and(|s| s.sound.silent),
            tr("Portal.GeneralSettingPage.EngineVolume.VolumeActive"),
            disabled,
            SettingChange::VolumeSilent,
            cx,
        ));
        sound_row = sound_row.footer(footer_line(
            label_text("Portal.GeneralSettingPage.EngineVolume.VolumeSensitivity"),
            div()
                .w(px(NUMBER_WIDTH))
                .child(Input::new(&self.sensitivity.state).disabled(disabled)),
        ));
        if self.shows_audio_note() {
            let open = cx.listener(|this, _: &ClickEvent, _, cx| this.open_audio_pane(cx));
            sound_row = sound_row.footer(permission_note_below_banner(
                "sound-audio-note",
                NoteLook::Warning,
                banner::permission_text(PermissionCause::SystemAudioDenied),
                Some((tr("Portal.Permission.OpenSettings"), Box::new(open))),
                window,
                cx,
            ));
        }
        let sound_row = sound_row.state(state).build(cx);

        super::column_tracked(
            "settings-general",
            &self.scroll,
            vec![
                super::group(
                    tr(GROUP_TITLES[0]),
                    vec![language_row, theme, startup, notify, backdrop],
                ),
                super::group(tr(GROUP_TITLES[1]), vec![sound_row]),
                super::group(tr(GROUP_TITLES[2]), vec![library_row]),
            ],
        )
    }
}

/// Width of the library path in its row.
const LOCATION_WIDTH: f32 = 300.0;

/// The legacy keys of the rows this page shows, in the order of its rows (`rows::SETTING_ROWS` is checked against it).
#[cfg(test)]
pub const KEYS: &[&str] = &[
    "Portal.GeneralSettingPage.ApplicationLanguage",
    "Portal.GeneralSettingPage.ThemeMode",
    "Portal.GeneralSettingPage.ApplicationStartup",
    "Portal.GeneralSettingPage.NotifyIcon",
    "Portal.GeneralSettingPage.NotifyIcon.NotifyExit",
    "Portal.GeneralSettingPage.WindowBackdrop",
    "Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Select",
    "Portal.GeneralSettingPage.WindowBackdrop.BackdropStretch",
    "Portal.GeneralSettingPage.WindowBackdrop.BackdropOpacity",
    "Portal.GeneralSettingPage.EngineVolume",
    "Portal.GeneralSettingPage.EngineVolume.VolumeDesktop",
    "Portal.GeneralSettingPage.EngineVolume.VolumeActive",
    "Portal.GeneralSettingPage.EngineVolume.VolumeSensitivity",
    "Portal.GeneralSettingPage.PrivateLibrary",
    "Portal.GeneralSettingPage.PrivateLibrary.LibraryMove",
];

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sucrose_core::settings::Backdrop;

    use sucrose_ipc::portal::{MoveOutcome, MoveRefusal, StartupInfo, StartupMode, StartupRefusal};

    use super::{
        BackdropReason, LocationProblem, MoveEffect, Picked, backdrop_options, image_choice, move_effect,
        precheck_destination, priority_note_shown, reason_text, startup_answer_toast, startup_description,
        startup_note, startup_options, startup_refusal_text, truncate_path,
    };
    use crate::{
        background::BackgroundError,
        i18n::{test_log, tr},
    };
    use gpui_kit::{Context, IntoElement, Modifiers, Render, TestAppContext, Window};
    use std::time::Duration;

    /// A window root with the path text of a row, 240 px wide.
    struct PathHost {
        path: String,
    }

    impl Render for PathHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            super::path_text("library-path", &self.path, Some(240.), cx)
        }
    }

    #[gpui_kit::test]
    fn settings_library_path_tooltip_is_in_its_own_direction(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let long = format!("D:\\Themes\\{}\\Library", "Folder".repeat(14));
        assert!(long.chars().count() > super::PATH_CHARS, "the row cuts this path");
        // (language of the Portal, path, the edge its tooltip is aligned to)
        for (code, path, align) in [
            ("en", long.clone(), "left"),
            ("ar", long.clone(), "left"),
            ("ar", "\u{0645}\u{0643}\u{062A}\u{0628}\u{0629}".to_owned(), "right"),
        ] {
            test_log::set_locale(code);
            let shown = path.clone();
            let (_, window) = cx.add_window_view(move |_, _| PathHost { path: shown });
            window.run_until_parked();
            window.update(|window, cx| _ = window.draw(cx));
            let at = window
                .debug_bounds("library-path")
                .unwrap_or_else(|| panic!("{code}: the row shows the path"))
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
            assert_eq!(
                of("tooltip"),
                vec![crate::theme::own_direction(&path).to_string()],
                "{code}: the whole path, in its own direction"
            );
            assert_eq!(of("tooltip-align"), vec![align.to_owned()], "{code}");
        }
        test_log::set_locale("en");
    }

    fn disabled(options: &[super::BackdropOption]) -> Vec<Backdrop> {
        options.iter().filter(|o| o.reason.is_some()).map(|o| o.value).collect()
    }

    #[test]
    fn settings_backdrop_options_list_the_four_materials_in_order() {
        let values: Vec<Backdrop> = backdrop_options(true, "windows").iter().map(|o| o.value).collect();
        assert_eq!(
            values,
            [Backdrop::None, Backdrop::Mica, Backdrop::Acrylic, Backdrop::Tabbed]
        );
        assert!(disabled(&backdrop_options(true, "windows")).is_empty());
    }

    #[test]
    fn settings_backdrop_options_before_windows_11_disable_everything_but_none() {
        let options = backdrop_options(false, "windows");
        assert_eq!(
            disabled(&options),
            [Backdrop::Mica, Backdrop::Acrylic, Backdrop::Tabbed]
        );
        assert_eq!(options[0].reason, None);
        for option in &options[1..] {
            assert_eq!(option.reason, Some(BackdropReason::RequiresWindows11));
        }
        assert_eq!(&*reason_text(&BackdropReason::RequiresWindows11), "Requires Windows 11");
    }

    #[test]
    fn settings_backdrop_options_on_other_systems_name_the_system() {
        for (os, name) in [("macos", "macOS"), ("linux", "Linux")] {
            let options = backdrop_options(false, os);
            assert_eq!(
                disabled(&options),
                [Backdrop::Mica, Backdrop::Acrylic, Backdrop::Tabbed],
                "{os}"
            );
            let reason = options[1].reason.clone().expect("a reason");
            assert_eq!(reason, BackdropReason::UnavailableOn(name.to_owned()));
            assert_eq!(&*reason_text(&reason), format!("Not available on {name}"));
        }
    }

    #[test]
    fn settings_image_choice_accepts_the_legacy_extensions_in_any_case() {
        for name in ["a.png", "a.JPG", "b.jpeg", "c.TIFF", "d.webp", "e.GiF"] {
            assert_eq!(image_choice(Path::new(name)), Ok(()), "{name}");
        }
    }

    #[test]
    fn settings_image_choice_refuses_other_extensions() {
        for name in ["a.bmp", "a.svg", "a", "a.png.exe", ".png"] {
            assert_eq!(
                image_choice(Path::new(name)),
                Err(BackgroundError::Unsupported),
                "{name}"
            );
        }
    }

    #[test]
    fn settings_path_keeps_the_end_of_a_long_path() {
        let path = "C:\\Users\\Someone\\Pictures\\Wallpapers\\mountains.png";
        let cut = truncate_path(path, 24);
        assert_eq!(cut.chars().count(), 24);
        assert!(cut.starts_with('\u{2026}'));
        assert!(cut.ends_with("\\mountains.png"));
    }

    #[test]
    fn settings_path_that_fits_is_left_alone_and_the_cut_counts_characters() {
        assert_eq!(truncate_path("C:\\a.png", 24), "C:\\a.png");
        let wide = "é".repeat(30);
        let cut = truncate_path(&wide, 10);
        assert_eq!(cut.chars().count(), 10);
    }

    /// A scratch folder of its own under the OS temp folder, removed when the test ends.
    pub(super) struct Scratch(std::path::PathBuf);

    impl Scratch {
        pub(super) fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-portal-general-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("the scratch folder can be created");
            Self(dir)
        }

        pub(super) fn folder(&self, name: &str) -> std::path::PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).expect("the folder can be created");
            dir
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn settings_location_a_missing_folder_is_turned_away() {
        let scratch = Scratch::new("missing");
        let current = scratch.folder("Library");

        assert_eq!(
            precheck_destination(&current, &scratch.0.join("nowhere"), true),
            Err(LocationProblem::Missing)
        );
    }

    #[test]
    fn settings_location_the_library_itself_changes_nothing() {
        let scratch = Scratch::new("same");
        let current = scratch.folder("Library");

        assert_eq!(precheck_destination(&current, &current, true), Ok(Picked::Same));
        assert_eq!(
            precheck_destination(&current, &current.join("..").join("Library"), false),
            Ok(Picked::Same)
        );
    }

    #[test]
    fn settings_location_a_folder_with_files_is_not_empty_only_when_the_move_is_on() {
        let scratch = Scratch::new("not-empty");
        let current = scratch.folder("Library");
        let full = scratch.folder("Full");
        std::fs::write(full.join("a.txt"), b"a").expect("the file can be written");

        assert_eq!(
            precheck_destination(&current, &full, true),
            Err(LocationProblem::NotEmpty)
        );
        assert_eq!(precheck_destination(&current, &full, false), Ok(Picked::Usable));
    }

    #[test]
    fn settings_location_an_empty_writable_folder_is_usable_and_the_probe_leaves_nothing() {
        let scratch = Scratch::new("usable");
        let current = scratch.folder("Library");
        let empty = scratch.folder("Empty");

        assert_eq!(precheck_destination(&current, &empty, true), Ok(Picked::Usable));
        assert_eq!(std::fs::read_dir(&empty).map(Iterator::count).ok(), Some(0));
    }

    #[test]
    fn settings_location_the_service_answers_lead_to_the_matching_effect() {
        assert_eq!(move_effect(&MoveOutcome::Moved), MoveEffect::Applied);
        assert_eq!(move_effect(&MoveOutcome::Changed), MoveEffect::Applied);
        assert_eq!(
            move_effect(&MoveOutcome::Refused(MoveRefusal::NotEmpty)),
            MoveEffect::Note(LocationProblem::NotEmpty)
        );
        assert_eq!(
            move_effect(&MoveOutcome::Refused(MoveRefusal::NotWritable)),
            MoveEffect::Note(LocationProblem::NoAccess)
        );
        assert_eq!(
            move_effect(&MoveOutcome::Refused(MoveRefusal::Nested)),
            MoveEffect::Note(LocationProblem::Nested)
        );
        assert_eq!(
            move_effect(&MoveOutcome::Refused(MoveRefusal::Busy)),
            MoveEffect::Note(LocationProblem::Busy)
        );
        assert_eq!(
            move_effect(&MoveOutcome::Refused(MoveRefusal::Missing)),
            MoveEffect::Note(LocationProblem::Missing)
        );
        assert_eq!(
            move_effect(&MoveOutcome::Refused(MoveRefusal::Same)),
            MoveEffect::Nothing
        );
        assert_eq!(
            move_effect(&MoveOutcome::Failed { reason: String::new() }),
            MoveEffect::Failed
        );
    }

    #[test]
    fn settings_location_the_sentences_are_the_ui_spec_texts() {
        assert_eq!(
            &*crate::i18n::tr(LocationProblem::NotEmpty.text_key()),
            "Please select an empty folder"
        );
        assert_eq!(
            &*crate::i18n::tr(LocationProblem::NoAccess.text_key()),
            "Unfortunately, you don't have access to the new location"
        );
    }

    const BOTH_APPS: &str = "The classic Sucrose app is also set to start at sign-in. Both apps will start together.";
    const NO_TASK: &str =
        "The Sucrose startup task is missing, so Sucrose won't start at sign-in. Choose Scheduler again to create it.";

    #[test]
    fn settings_startup_a_stored_scheduler_with_no_task_and_the_c_entry_gets_both_notes() {
        let note = startup_note(StartupMode::Scheduler, false, true, false, true, true, "windows");

        assert_eq!(note, format!("{NO_TASK} {BOTH_APPS}"));
        assert!(
            !note.contains("isn't available yet"),
            "Scheduler is available now: {note}"
        );
    }

    #[test]
    fn startup_note_scheduler_disabled_by_os() {
        let note = startup_note(StartupMode::Scheduler, true, false, true, true, true, "windows");

        assert_eq!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.TaskDisabled"));
        assert_eq!(
            note,
            "The Sucrose startup task is turned off, so Sucrose won't start at sign-in. Choose Scheduler again to turn it on."
        );
        // Task Manager's Startup apps list the Run value of Normal, never the task: the note must not send the user there.
        assert!(!note.contains("Task Manager"), "{note}");
        assert!(!note.contains("Normal"), "the way back is Scheduler itself: {note}");
    }

    #[test]
    fn startup_note_scheduler_without_its_task_notes_no_entry() {
        let note = startup_note(StartupMode::Scheduler, false, false, false, true, true, "windows");

        assert_eq!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.NoTask"));
        assert_eq!(note, NO_TASK);
        assert!(
            !note.contains("Choose Normal"),
            "the stored mode is Scheduler, so the note does not send the user to Normal: {note}"
        );
    }

    #[test]
    fn startup_note_scheduler_with_its_task_has_no_note() {
        assert_eq!(
            startup_note(StartupMode::Scheduler, true, false, false, true, true, "windows"),
            ""
        );
    }

    const NO_ENTRY: &str = "Sucrose isn't set to start at sign-in yet. Choose Normal to turn it on.";

    #[test]
    fn startup_note_scheduler_without_a_task_scheduler_points_to_normal() {
        // RunStartup 3 in the settings of an OS without a Task Scheduler: the service reports no entry there, and
        // the Scheduler option is turned off, so "Choose Scheduler again" names a way that does not exist.
        let note = startup_note(StartupMode::Scheduler, false, false, false, false, true, "windows");

        assert_eq!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"));
        assert_eq!(note, NO_ENTRY);
        assert_ne!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.NoTask"));
        assert!(!note.contains("Choose Scheduler"), "{note}");

        // An entry reported as turned off gets the same text there, not the one that says to choose Scheduler again.
        let turned_off = startup_note(StartupMode::Scheduler, true, false, true, false, true, "windows");
        assert_eq!(turned_off, NO_ENTRY);
        assert_ne!(
            turned_off,
            tr("Portal.GeneralSettingPage.ApplicationStartup.TaskDisabled")
        );

        // The C# entry is noted after it, as for every mode.
        assert_eq!(
            startup_note(StartupMode::Scheduler, false, true, false, false, true, "windows"),
            format!("{NO_ENTRY} {BOTH_APPS}")
        );
    }

    #[test]
    fn startup_note_of_the_other_modes_does_not_depend_on_the_task_scheduler() {
        for (mode, entry_present, legacy, disabled) in [
            (StartupMode::None, false, false, false),
            (StartupMode::None, false, true, false),
            (StartupMode::Normal, false, false, false),
            (StartupMode::Normal, true, false, true),
            (StartupMode::Normal, true, true, false),
            (StartupMode::Priority, false, false, false),
        ] {
            assert_eq!(
                startup_note(mode, entry_present, legacy, disabled, false, true, "windows"),
                startup_note(mode, entry_present, legacy, disabled, true, true, "windows"),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn startup_note_priority_without_priority_startup_points_to_normal() {
        // RunStartup 2 in the settings of an OS without Priority startup: the Priority option is turned off there for
        // good, so "isn't available yet" would promise a mode that never comes.
        let note = startup_note(StartupMode::Priority, false, false, false, true, false, "windows");

        assert_eq!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"));
        assert_eq!(note, NO_ENTRY);
        assert!(!note.contains("isn't available yet"), "{note}");
        assert!(
            !note.contains("Priority"),
            "the way that exists there is Normal: {note}"
        );

        // There is no entry of Priority on such an OS, whatever was reported about one.
        assert_eq!(
            startup_note(StartupMode::Priority, true, false, true, true, false, "windows"),
            NO_ENTRY
        );
        // The C# entry is noted after it, as for every mode.
        assert_eq!(
            startup_note(StartupMode::Priority, false, true, false, true, false, "windows"),
            format!("{NO_ENTRY} {BOTH_APPS}")
        );
        // Where Priority startup exists, a stored Priority without its token says the same (the way back is Normal).
        assert_eq!(
            startup_note(StartupMode::Priority, false, false, false, true, true, "windows"),
            NO_ENTRY
        );
    }

    #[test]
    fn priority_without_its_entry_notes_no_entry() {
        let note = startup_note(StartupMode::Priority, false, false, false, true, true, "windows");

        assert_eq!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"));
        assert!(
            !note.contains(&*tr("Portal.GeneralSettingPage.ApplicationStartup.PriorityNote")),
            "{note}"
        );
        assert!(!note.contains("isn't available yet"), "{note}");
        // The Info alert of the footer is for a Priority that is there, and for nothing else.
        assert!(!priority_note_shown(StartupMode::Priority, false, true));
    }

    #[test]
    fn priority_with_its_entry_shows_its_info_note_in_the_footer_and_no_sentence() {
        // The note sits in the row's footer as an Info alert (UI-SPEC), so the description gets no sentence.
        assert_eq!(
            startup_note(StartupMode::Priority, true, false, false, true, true, "windows"),
            ""
        );
        assert!(priority_note_shown(StartupMode::Priority, true, true));
        assert_eq!(
            &*tr("Portal.GeneralSettingPage.ApplicationStartup.PriorityNote"),
            "Priority startup runs Sucrose before the desktop appears, for every user of this computer."
        );
        // Only while Priority is the stored mode, and only where this OS has it.
        for mode in [StartupMode::None, StartupMode::Normal, StartupMode::Scheduler] {
            assert!(!priority_note_shown(mode, true, true), "{mode:?}");
        }
        assert!(!priority_note_shown(StartupMode::Priority, true, false));
        // The C# entry is noted after the Priority one, as for every mode.
        assert_eq!(
            startup_note(StartupMode::Priority, true, true, false, true, true, "windows"),
            BOTH_APPS
        );
    }

    #[test]
    fn startup_note_of_the_other_modes_does_not_depend_on_priority_startup() {
        for (mode, entry_present, legacy, disabled) in [
            (StartupMode::None, false, false, false),
            (StartupMode::None, false, true, false),
            (StartupMode::Normal, false, false, false),
            (StartupMode::Normal, true, false, true),
            (StartupMode::Scheduler, false, false, false),
            (StartupMode::Scheduler, true, false, true),
            (StartupMode::Scheduler, true, true, false),
        ] {
            for scheduler_startup in [false, true] {
                assert_eq!(
                    startup_note(
                        mode,
                        entry_present,
                        legacy,
                        disabled,
                        scheduler_startup,
                        false,
                        "windows"
                    ),
                    startup_note(
                        mode,
                        entry_present,
                        legacy,
                        disabled,
                        scheduler_startup,
                        true,
                        "windows"
                    ),
                    "{mode:?}"
                );
            }
        }
    }

    /// The service's answer with `mode` stored and `refusal`; the entry flags play no part in the toast.
    fn startup_answer(mode: StartupMode, refusal: Option<StartupRefusal>) -> StartupInfo {
        StartupInfo {
            mode,
            entry_present: mode != StartupMode::None,
            disabled_by_os: false,
            legacy_entry: false,
            refusal,
        }
    }

    #[test]
    fn settings_startup_a_refused_request_shows_the_refusal_with_the_stored_mode_named() {
        let info = startup_answer(StartupMode::Normal, Some(StartupRefusal::SchedulerFailed));

        let toast = startup_answer_toast(Some(StartupMode::Scheduler), &info);

        assert_eq!(
            toast.as_deref(),
            Some("The startup task couldn't be created, so startup stays Normal. Try again, or choose Normal.")
        );
    }

    #[test]
    fn settings_startup_a_refusal_shows_its_text_also_when_the_mode_asked_for_is_the_stored_one() {
        // Scheduler was chosen again while it was stored, and its task could not be written: the mode did not change,
        // and the user still has to learn that nothing was written.
        let info = startup_answer(StartupMode::Scheduler, Some(StartupRefusal::SchedulerFailed));

        let toast = startup_answer_toast(Some(StartupMode::Scheduler), &info);

        assert_eq!(
            toast,
            Some(startup_refusal_text(
                StartupRefusal::SchedulerFailed,
                StartupMode::Scheduler,
                StartupMode::Scheduler
            ))
        );
        let info = startup_answer(StartupMode::Normal, Some(StartupRefusal::EntryNotKept));
        assert_eq!(
            startup_answer_toast(Some(StartupMode::Normal), &info),
            Some(startup_refusal_text(
                StartupRefusal::EntryNotKept,
                StartupMode::Normal,
                StartupMode::Normal
            ))
        );
    }

    #[test]
    fn settings_startup_an_answer_in_another_mode_with_no_refusal_says_the_setting_was_not_saved() {
        let info = startup_answer(StartupMode::Normal, None);

        let toast = startup_answer_toast(Some(StartupMode::Scheduler), &info);

        assert_eq!(toast, Some(tr("Portal.Setting.SaveFailed")));
        assert_eq!(toast.as_deref(), Some("Your setting couldn't be saved. Try again."));
    }

    #[test]
    fn settings_startup_an_answer_in_the_mode_asked_for_shows_no_toast() {
        for mode in [
            StartupMode::None,
            StartupMode::Normal,
            StartupMode::Priority,
            StartupMode::Scheduler,
        ] {
            assert_eq!(
                startup_answer_toast(Some(mode), &startup_answer(mode, None)),
                None,
                "{mode:?}"
            );
        }
    }

    #[test]
    fn settings_startup_an_answer_to_no_request_of_this_page_shows_no_toast() {
        // A refresh, or the answer to a request of another Portal: even a refusal in it is not this page's to show.
        for refusal in [
            None,
            Some(StartupRefusal::SchedulerFailed),
            Some(StartupRefusal::EntryNotKept),
            Some(StartupRefusal::UacRefused),
        ] {
            assert_eq!(
                startup_answer_toast(None, &startup_answer(StartupMode::Normal, refusal)),
                None,
                "{refusal:?}"
            );
        }
    }

    #[test]
    fn settings_startup_every_refusal_has_its_text_with_the_stored_mode_named() {
        assert_eq!(
            &*startup_refusal_text(
                StartupRefusal::SchedulerFailed,
                StartupMode::Scheduler,
                StartupMode::Normal
            ),
            "The startup task couldn't be created, so startup stays Normal. Try again, or choose Normal."
        );
        assert_eq!(
            &*startup_refusal_text(
                StartupRefusal::EntryNotKept,
                StartupMode::Normal,
                StartupMode::Scheduler
            ),
            "Windows didn't keep the startup change, so Sucrose restored the previous setting. Startup stays Scheduler."
        );
        assert_eq!(
            &*startup_refusal_text(StartupRefusal::UacRefused, StartupMode::Priority, StartupMode::None),
            "Priority startup needs administrator permission, so startup stays None. Choose Priority again and allow the Windows prompt to turn it on."
        );
    }

    #[test]
    fn settings_startup_a_refused_prompt_has_the_text_of_the_direction_asked_for() {
        const ENTER: &str = "Priority startup needs administrator permission, so startup stays Normal. Choose Priority again and allow the Windows prompt to turn it on.";
        const LEAVE: &str = "Turning off Priority startup needs administrator permission, so startup stays Priority. Choose the startup mode again and allow the Windows prompt.";
        let refused = |stored| startup_answer(stored, Some(StartupRefusal::UacRefused));

        // Entering Priority: the refused prompt was the one that turns it on (UI-SPEC "UAC refused").
        assert_eq!(
            startup_answer_toast(Some(StartupMode::Priority), &refused(StartupMode::Normal)).as_deref(),
            Some(ENTER)
        );

        // Leaving Priority: the refused prompt was the removal of its entry, and Priority is still on. Choosing
        // Priority again asks nothing and changes nothing, so the toast must not say so.
        for asked in [StartupMode::None, StartupMode::Normal, StartupMode::Scheduler] {
            let toast = startup_answer_toast(Some(asked), &refused(StartupMode::Priority)).expect("a refusal is said");
            assert_eq!(&*toast, LEAVE, "{asked:?}");
            assert!(!toast.contains("Choose Priority again"), "{asked:?}: {toast}");
        }

        // An entry of Priority left next to another stored mode takes the same prompt: the mode asked for decides the
        // text, and the stored mode is only named in it.
        let toast = startup_answer_toast(Some(StartupMode::Scheduler), &refused(StartupMode::Normal));
        assert_eq!(
            toast.as_deref(),
            Some(
                "Turning off Priority startup needs administrator permission, so startup stays Normal. Choose the startup mode again and allow the Windows prompt."
            )
        );
        let toast = startup_answer_toast(Some(StartupMode::None), &refused(StartupMode::Scheduler)).expect("said");
        assert!(toast.starts_with("Turning off Priority startup"), "{toast}");
        assert!(toast.contains("so startup stays Scheduler."), "{toast}");

        // The texts without a prompt do not depend on the mode asked for.
        for refusal in [StartupRefusal::SchedulerFailed, StartupRefusal::EntryNotKept] {
            assert_eq!(
                startup_refusal_text(refusal, StartupMode::Priority, StartupMode::Normal),
                startup_refusal_text(refusal, StartupMode::None, StartupMode::Normal),
                "{refusal:?}"
            );
        }
    }

    #[test]
    fn settings_startup_an_entry_task_manager_turned_off_says_so() {
        let note = startup_note(StartupMode::Normal, true, false, true, true, true, "windows");

        assert_eq!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.DisabledByOs"));
        assert!(note.contains("Task Manager"), "{note}");
        assert!(!note.contains(BOTH_APPS), "{note}");
    }

    #[test]
    fn settings_startup_normal_with_its_entry_and_nothing_else_has_no_note() {
        assert_eq!(
            startup_note(StartupMode::Normal, true, false, false, true, true, "windows"),
            ""
        );
        assert_eq!(
            startup_note(StartupMode::None, false, false, false, true, true, "windows"),
            ""
        );
    }

    #[test]
    fn settings_startup_normal_without_an_entry_says_it_will_not_start() {
        let note = startup_note(StartupMode::Normal, false, false, false, true, true, "windows");

        assert!(note.contains("isn't set to start at sign-in"), "{note}");
        assert!(note.contains("Choose Normal"), "{note}");
    }

    #[test]
    fn settings_startup_the_c_entry_is_noted_for_every_mode() {
        for mode in [StartupMode::None, StartupMode::Normal] {
            assert!(
                startup_note(mode, true, true, false, true, true, "windows").contains(BOTH_APPS),
                "{mode:?}"
            );
        }
        assert_eq!(
            startup_note(StartupMode::None, false, true, false, true, true, "windows"),
            BOTH_APPS
        );
    }

    #[test]
    fn rtl_the_startup_description_and_its_notes_are_one_right_to_left_line() {
        use crate::i18n::{test_log, tr};
        const DESCRIPTION: &str = "Portal.GeneralSettingPage.ApplicationStartup.Description";
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            // Two notes. Each text is a run of its own; the notes themselves stay plain text joined by a space.
            let note = startup_note(StartupMode::Normal, false, true, false, true, true, "windows");
            assert_eq!(
                note,
                format!(
                    "{} {}",
                    tr("Portal.GeneralSettingPage.ApplicationStartup.NoEntry"),
                    tr("Portal.GeneralSettingPage.ApplicationStartup.LegacyEntry")
                ),
                "{locale}"
            );
            // The line around the description and its notes is one right-to-left run, so the notes follow the
            // description from the right.
            assert_eq!(
                startup_description(&note).as_ref(),
                format!("\u{202B}{} {note}\u{202C}", tr(DESCRIPTION)),
                "{locale}"
            );
            // Without a note the description is the text of its key, which is a run already.
            assert_eq!(startup_description(""), tr(DESCRIPTION), "{locale}");
        }
        test_log::set_locale("en");
        assert_eq!(
            startup_description(BOTH_APPS).as_ref(),
            format!("{} {BOTH_APPS}", tr(DESCRIPTION))
        );
    }

    #[test]
    fn settings_startup_options_without_a_task_scheduler_say_why_scheduler_cannot_be_chosen() {
        let options = startup_options(false, true);
        let reasons: Vec<Option<&str>> = options.iter().map(|option| option.reason.as_deref()).collect();
        let unavailable = format!("Not available on {}.", super::os_display(std::env::consts::OS));
        assert_eq!(
            reasons,
            [None, None, None, Some(unavailable.as_str())],
            "None, Normal and Priority work where this OS has them; Scheduler says why it cannot be chosen"
        );
        let values: Vec<StartupMode> = options.iter().map(|option| option.value).collect();
        assert_eq!(values.last(), Some(&StartupMode::Scheduler), "the option stays visible");
    }

    #[test]
    fn settings_startup_options_without_priority_startup_say_why_priority_cannot_be_chosen() {
        let unavailable = format!("Not available on {}.", super::os_display(std::env::consts::OS));

        let options = startup_options(true, false);
        let reasons: Vec<Option<&str>> = options.iter().map(|option| option.reason.as_deref()).collect();
        assert_eq!(
            reasons,
            [None, None, Some(unavailable.as_str()), None],
            "Priority says why it cannot be chosen, not that it comes later"
        );
        let values: Vec<StartupMode> = options.iter().map(|option| option.value).collect();
        assert_eq!(
            values,
            [
                StartupMode::None,
                StartupMode::Normal,
                StartupMode::Priority,
                StartupMode::Scheduler
            ],
            "the option stays visible"
        );

        // An OS with neither (macOS and Linux): both options say why, and None and Normal work.
        let neither = startup_options(false, false);
        let reasons: Vec<Option<&str>> = neither.iter().map(|option| option.reason.as_deref()).collect();
        assert_eq!(
            reasons,
            [None, None, Some(unavailable.as_str()), Some(unavailable.as_str())]
        );
    }

    #[test]
    fn settings_startup_options_can_all_be_chosen_where_the_os_has_them() {
        let options = startup_options(true, true);
        let titles: Vec<&str> = options.iter().map(|option| &*option.title).collect();
        assert_eq!(titles, ["None", "Normal", "Priority", "Scheduler"]);
        let values: Vec<StartupMode> = options.iter().map(|option| option.value).collect();
        assert_eq!(
            values,
            [
                StartupMode::None,
                StartupMode::Normal,
                StartupMode::Priority,
                StartupMode::Scheduler
            ]
        );
        let reasons: Vec<Option<&str>> = options.iter().map(|option| option.reason.as_deref()).collect();
        assert_eq!(
            reasons,
            [None, None, None, None],
            "no option carries a later tip any more"
        );
    }
}

#[cfg(test)]
mod sound_tests {
    use gpui_kit::{AppContext as _, TestAppContext};
    use sucrose_ipc::portal::{
        MoveOutcome, MoveRefusal, PermissionCause, PermissionsView, PortalRequest, PortalSettings, SettingChange,
        SoundView, StartupInfo, StartupMode, StartupRefusal,
    };

    use gpui_kit::component::{WindowExt as _, select::SelectEvent};
    use sucrose_platform::{PlatformError, SettingsPane};

    use super::{
        GROUP_TITLES, GeneralPage, IconName, LocationProblem, MoveEffect, SliderEvent, background_note_shown,
        move_effect, notify_keys, precheck_with, startup_note, tests::Scratch, volume_icon,
    };
    use crate::{
        background::BackgroundImage, banner::permission_text, i18n::tr, ipc::ServiceLink, settings::row::NoteButton,
    };

    fn settings() -> PortalSettings {
        PortalSettings {
            app_exit: false,
            background_opacity: 0,
            library_pagination: 1,
            library_move: false,
            hint_tray_icon: false,
            gif_engine: sucrose_core::settings::EngineType::default(),
            url_engine: sucrose_core::settings::EngineType::default(),
            web_engine: sucrose_core::settings::EngineType::default(),
            video_engine: sucrose_core::settings::EngineType::default(),
            youtube_engine: sucrose_core::settings::EngineType::default(),
            application_engine: sucrose_core::settings::EngineType::default(),
            ..PortalSettings::default()
        }
    }

    fn sound(volume: u8, desktop: bool, silent: bool, sensitivity: u8) -> PortalSettings {
        PortalSettings {
            sound: SoundView {
                volume,
                desktop,
                silent,
                sensitivity,
            },
            ..settings()
        }
    }

    /// A page the service reported `settings` to, connected or not, and the requests it sends.
    fn page<'a>(
        cx: &'a mut TestAppContext,
        settings: &PortalSettings,
        connected: bool,
    ) -> (
        gpui_kit::Entity<GeneralPage>,
        &'a mut gpui_kit::VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (page, window) = cx.add_window_view(move |window, cx| {
            let background = cx.new(|cx| BackgroundImage::new(window, cx));
            GeneralPage::new(link, true, true, true, background, window, cx)
        });
        let settings = settings.clone();
        page.update_in(window, move |page, window, cx| {
            page.set_connected(connected, window, cx);
            page.load(&settings, window, cx);
        });
        window.run_until_parked();
        (page, window, queue)
    }

    fn requests(queue: &crossbeam_channel::Receiver<PortalRequest>) -> Vec<PortalRequest> {
        queue.try_iter().collect()
    }

    #[test]
    fn sound_the_group_sits_between_appearance_and_library() {
        assert_eq!(
            GROUP_TITLES,
            [
                "Portal.SettingsPage.GroupBehavior",
                "Portal.Area.Sound",
                "Portal.SettingsPage.GroupLibrary"
            ]
        );
    }

    #[test]
    fn sound_the_speaker_follows_the_level_bands() {
        let bands = [
            (0, IconName::VolumeX),
            (1, IconName::Volume),
            (33, IconName::Volume),
            (34, IconName::Volume1),
            (66, IconName::Volume1),
            (67, IconName::Volume2),
            (100, IconName::Volume2),
        ];
        for (percent, icon) in bands {
            assert_eq!(volume_icon(percent), icon, "level {percent}");
        }
    }

    #[gpui_kit::test]
    fn sound_dragging_the_slider_sends_nothing_and_releasing_it_sends_once(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &sound(20, false, false, 3), true);
        let slider = page.read_with(window, |page, _| page.volume.clone());

        // A drag: the slider changes, no request.
        slider.update_in(window, |slider, window, cx| slider.set_value(55.0, window, cx));
        slider.update(window, |_, cx| cx.emit(SliderEvent::Change(55.0.into())));
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "dragging sends nothing");

        slider.update(window, |_, cx| cx.emit(SliderEvent::Release(55.0.into())));
        window.run_until_parked();
        assert_eq!(
            requests(&queue),
            [PortalRequest::Change(SettingChange::WallpaperVolume(55))]
        );

        // The release on the reported value changes nothing.
        slider.update(window, |_, cx| cx.emit(SliderEvent::Release(20.0.into())));
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "the stored value needs no write");
    }

    #[gpui_kit::test]
    fn sound_a_refused_volume_shows_the_broadcast_value_again(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &sound(20, false, false, 3), true);
        let slider = page.read_with(window, |page, _| page.volume.clone());
        slider.update_in(window, |slider, window, cx| slider.set_value(90.0, window, cx));
        slider.update(window, |_, cx| cx.emit(SliderEvent::Release(90.0.into())));
        window.run_until_parked();
        assert_eq!(requests(&queue).len(), 1);

        // The service refused: the broadcast carries the old value, and the slider returns to it.
        let broadcast = sound(20, false, false, 3);
        page.update_in(window, |page, window, cx| {
            page.on_setting(&broadcast, &SettingChange::WallpaperVolume(90), window, cx);
        });
        let shown = slider.read_with(window, |slider, _| slider.value().start());
        assert!((shown - 20.0).abs() < f32::EPSILON, "shows {shown}");
    }

    #[gpui_kit::test]
    fn sound_the_sensitivity_commits_clamped_to_one_through_ten(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &sound(20, true, true, 3), true);
        let field = page.read_with(window, |page, _| page.sensitivity.state.clone());

        field.update_in(window, |state, window, cx| state.set_value("15", window, cx));
        page.update_in(window, |page, window, cx| page.commit_sensitivity(window, cx));
        assert_eq!(
            requests(&queue),
            [PortalRequest::Change(SettingChange::VolumeSilentSensitivity(10))]
        );
        assert_eq!(field.read_with(window, |state, _| state.value().to_string()), "10");

        field.update_in(window, |state, window, cx| state.set_value("0", window, cx));
        page.update_in(window, |page, window, cx| page.commit_sensitivity(window, cx));
        assert_eq!(
            requests(&queue),
            [PortalRequest::Change(SettingChange::VolumeSilentSensitivity(1))]
        );

        // The reported value again sends nothing.
        field.update_in(window, |state, window, cx| state.set_value("3", window, cx));
        page.update_in(window, |page, window, cx| page.commit_sensitivity(window, cx));
        assert!(requests(&queue).is_empty());
    }

    #[gpui_kit::test]
    fn sound_without_a_connection_nothing_is_sent(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &sound(20, false, false, 3), false);
        let slider = page.read_with(window, |page, _| page.volume.clone());
        slider.update(window, |_, cx| cx.emit(SliderEvent::Release(80.0.into())));
        let field = page.read_with(window, |page, _| page.sensitivity.state.clone());
        field.update_in(window, |state, window, cx| state.set_value("7", window, cx));
        page.update_in(window, |page, window, cx| page.commit_sensitivity(window, cx));
        window.run_until_parked();
        assert!(requests(&queue).is_empty());
        // The field returns to the reported value.
        assert_eq!(field.read_with(window, |state, _| state.value().to_string()), "3");
    }

    #[test]
    fn language_the_select_lists_the_25_languages_by_their_own_names() {
        let choices = GeneralPage::language_choices();

        assert_eq!(choices.len(), 25);
        for (choice, language) in choices.iter().zip(sucrose_core::language::ALL) {
            assert_eq!(choice.value, language);
            assert_eq!(&*choice.title, language.name(), "never translated");
        }
        let names: Vec<&str> = choices.iter().map(|choice| &*choice.title).collect();
        assert!(names.contains(&"Deutsch") && names.contains(&"English") && names.contains(&"Türkçe"));
    }

    #[test]
    fn language_the_machine_note_is_for_every_language_but_english_and_turkish() {
        for language in sucrose_core::language::ALL {
            assert_eq!(
                super::machine_note_shown(language),
                !matches!(language.code(), "EN" | "TR"),
                "{}",
                language.code()
            );
        }
    }

    #[gpui_kit::test]
    fn language_choosing_one_sends_the_culture_change_and_a_refusal_shows_the_applied_one(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &settings(), true);
        let select = page.read_with(window, |page, _| page.language.clone());
        let german = sucrose_core::language::Language::from_code("de").expect("German is one of the 25");
        assert_eq!(
            select.read_with(window, |select, _| select.selected_value().copied()),
            Some(sucrose_core::language::ENGLISH),
            "the applied language is selected"
        );

        select.update(window, |_, cx| cx.emit(SelectEvent::Confirm(Some(german))));
        window.run_until_parked();
        assert_eq!(
            requests(&queue),
            [PortalRequest::Change(SettingChange::Culture(Some("DE".to_owned())))]
        );
        // A pick in the list leaves the select on the picked language; the event alone, sent by hand above, does not.
        select.update_in(window, |state, window, cx| {
            state.set_selected_value(&german, window, cx)
        });
        window.run_until_parked();
        assert_eq!(
            select.read_with(window, |select, _| select.selected_value().copied()),
            Some(german),
            "the select shows the pick until the service answers"
        );
        assert!(requests(&queue).is_empty(), "showing a value sends nothing");

        // The service refused: the select returns to the language that is applied.
        page.update_in(window, |page, window, cx| {
            page.on_setting(&settings(), &SettingChange::Culture(Some("DE".to_owned())), window, cx);
        });
        assert_eq!(
            select.read_with(window, |select, _| select.selected_value().copied()),
            Some(sucrose_core::language::ENGLISH)
        );

        // Applied: the select shows the new language.
        page.update_in(window, |page, window, cx| page.show_language(german, window, cx));
        assert_eq!(
            select.read_with(window, |select, _| select.selected_value().copied()),
            Some(german)
        );
    }

    #[gpui_kit::test]
    fn language_without_a_connection_nothing_is_sent(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &settings(), false);
        let select = page.read_with(window, |page, _| page.language.clone());
        let german = sucrose_core::language::Language::from_code("de").expect("German is one of the 25");

        select.update(window, |_, cx| cx.emit(SelectEvent::Confirm(Some(german))));
        window.run_until_parked();

        assert!(requests(&queue).is_empty());
    }

    /// A connected page the service reported its settings to, inside a Root as in the real window: the toast layer
    /// lives there.
    fn rooted_page(
        cx: &mut TestAppContext,
    ) -> (
        gpui_kit::Entity<GeneralPage>,
        &mut gpui_kit::VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let slot: std::rc::Rc<std::cell::RefCell<Option<gpui_kit::Entity<GeneralPage>>>> = std::rc::Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let background = cx.new(|cx| BackgroundImage::new(window, cx));
            let page = cx.new(|cx| GeneralPage::new(link, true, true, true, background, window, cx));
            *handed.borrow_mut() = Some(page.clone());
            gpui_kit::base::Root::new(page, window, cx)
        });
        let page = slot.borrow().clone().expect("the page was built with the window");
        page.update_in(window, |page, window, cx| {
            page.set_connected(true, window, cx);
            page.load(&settings(), window, cx);
        });
        window.run_until_parked();
        (page, window, queue)
    }

    /// What the service reports for Normal startup whose login item macOS or Task Manager turned off, or left on.
    fn normal_startup(disabled_by_os: bool) -> StartupInfo {
        StartupInfo {
            mode: StartupMode::Normal,
            entry_present: true,
            disabled_by_os,
            legacy_entry: false,
            refusal: None,
        }
    }

    /// Whether the frame of `page` on the OS `os` has the permission note after the service reported `info`.
    fn note_drawn(
        page: &gpui_kit::Entity<GeneralPage>,
        os: &'static str,
        info: Option<StartupInfo>,
        window: &mut gpui_kit::VisualTestContext,
    ) -> bool {
        page.update_in(window, |page, window, cx| {
            page.as_on(os);
            match info {
                Some(info) => page.on_startup(&info, window, cx),
                None => cx.notify(),
            }
        });
        draw(window);
        window.debug_bounds("startup-background-note").is_some()
    }

    fn draw(window: &mut gpui_kit::VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    #[gpui_kit::test]
    fn the_background_note_shows_only_for_normal_startup_turned_off_on_macos(cx: &mut TestAppContext) {
        assert!(background_note_shown(StartupMode::Normal, true, true, "macos"));
        for (mode, entry_present, disabled, os) in [
            (StartupMode::Normal, true, false, "macos"),
            // A missing item has its own sentence.
            (StartupMode::Normal, false, true, "macos"),
            (StartupMode::None, true, true, "macos"),
            (StartupMode::Priority, true, true, "macos"),
            (StartupMode::Scheduler, true, true, "macos"),
            (StartupMode::Normal, true, true, "windows"),
            (StartupMode::Normal, true, true, "linux"),
        ] {
            assert!(
                !background_note_shown(mode, entry_present, disabled, os),
                "{mode:?} {entry_present} {disabled} {os}"
            );
        }
        // The note says it all: the row gets no sentence beside it.
        assert_eq!(
            startup_note(StartupMode::Normal, true, false, true, true, true, "macos"),
            ""
        );
        assert_eq!(
            &*tr("Portal.GeneralSettingPage.ApplicationStartup.BackgroundOff"),
            "macOS has Sucrose turned off under Allow in the Background, so Sucrose won't start at login. Turn it on in \
             System Settings, General, Login Items."
        );
        assert_eq!(&*tr("Portal.Permission.OpenSettings"), "Open System Settings");

        let (page, window, _queue) = page(cx, &settings(), true);
        assert!(
            !note_drawn(&page, "macos", None, window),
            "not before the state was read"
        );
        assert!(note_drawn(&page, "macos", Some(normal_startup(true)), window));
        // It stays when the service is gone: its button needs no service.
        page.update_in(window, |page, window, cx| page.set_connected(false, window, cx));
        assert!(note_drawn(&page, "macos", None, window));
        // And it goes with its cause.
        assert!(!note_drawn(&page, "macos", Some(normal_startup(false)), window));
    }

    #[gpui_kit::test]
    fn the_task_manager_sentence_stays_on_windows(cx: &mut TestAppContext) {
        let note = startup_note(StartupMode::Normal, true, false, true, true, true, "windows");
        assert_eq!(note, tr("Portal.GeneralSettingPage.ApplicationStartup.DisabledByOs"));
        assert!(note.contains("Task Manager"), "{note}");

        let (page, window, _queue) = page(cx, &settings(), true);
        assert!(!note_drawn(&page, "windows", Some(normal_startup(true)), window));
    }

    #[test]
    fn the_menu_bar_row_has_its_macos_texts_and_windows_keeps_the_legacy_ones() {
        let mac = notify_keys("macos");
        assert_eq!(&*tr(mac.title), "Menu Bar Icon");
        assert_eq!(
            &*tr(mac.description),
            "Visibility in the menu bar. Sucrose will continue to run discreetly."
        );
        assert_eq!(
            &*tr(mac.notify_exit),
            "Close all Sucrose applications when the menu bar icon is closed"
        );
        assert_eq!(
            mac.hidden.map(|key| tr(key).to_string()).as_deref(),
            Some("Open Sucrose from Applications or Launchpad to bring this window back.")
        );
        for os in ["windows", "linux"] {
            let keys = notify_keys(os);
            assert_eq!(&*tr(keys.title), "Notification Area Icon", "{os}");
            assert_eq!(
                &*tr(keys.description),
                "Visibility in the system tray. Sucrose will continue to run discreetly.",
                "{os}"
            );
            assert_eq!(
                &*tr(keys.notify_exit),
                "Close all Sucrose applications when the system tray is closed",
                "{os}"
            );
            assert_eq!(keys.hidden, None, "{os}");
        }
    }

    #[gpui_kit::test]
    fn the_invisible_line_shows_on_macos_only(cx: &mut TestAppContext) {
        let (page, window, _queue) = page(cx, &settings(), true);
        let mut drawn = |os: &'static str, visible: bool| {
            let settings = PortalSettings {
                app_visible: visible,
                ..settings()
            };
            page.update_in(window, |page, window, cx| {
                page.as_on(os);
                page.load(&settings, window, cx);
            });
            draw(window);
            window.debug_bounds("notify-hidden-line").is_some()
        };

        assert!(drawn("macos", false));
        assert!(!drawn("macos", true), "the icon is there");
        assert!(!drawn("windows", false));
        assert!(!drawn("linux", false));
    }

    /// The panes the note's button asked for, in the test below alone.
    static OPENED_PANES: std::sync::Mutex<Vec<SettingsPane>> = std::sync::Mutex::new(Vec::new());

    /// Whether the Sound group draws the note about the Mac's sound after the page is on `os` and was told `causes`.
    fn audio_note_drawn(
        page: &gpui_kit::Entity<GeneralPage>,
        os: &'static str,
        causes: &[PermissionCause],
        window: &mut gpui_kit::VisualTestContext,
    ) -> bool {
        page.update_in(window, |page, _, cx| {
            page.as_on(os);
            page.set_permissions(
                &PermissionsView {
                    causes: causes.to_vec(),
                },
                cx,
            );
        });
        draw(window);
        window.debug_bounds("sound-audio-note").is_some()
    }

    #[gpui_kit::test]
    fn the_sound_group_shows_the_audio_note_on_macos_while_refused(cx: &mut TestAppContext) {
        const REFUSED: &[PermissionCause] = &[PermissionCause::SystemAudioDenied];
        assert_eq!(
            &*permission_text(PermissionCause::SystemAudioDenied),
            "Sucrose can't hear your Mac's sound, so audio-reactive wallpapers stay silent. Turn on Sucrose under \
             System Audio Recording Only in System Settings. If it stays silent, quit and open Sucrose again."
        );

        let (page, window, queue) = page(cx, &settings(), true);
        assert!(!audio_note_drawn(&page, "macos", &[], window), "no cause, no note");
        assert!(audio_note_drawn(&page, "macos", REFUSED, window));
        for os in ["windows", "linux"] {
            assert!(!audio_note_drawn(&page, os, REFUSED, window), "{os}");
        }
        // It stays when the service is gone: its button needs no service.
        assert!(audio_note_drawn(&page, "macos", REFUSED, window));
        page.update_in(window, |page, window, cx| page.set_connected(false, window, cx));
        assert!(audio_note_drawn(&page, "macos", REFUSED, window));
        // It steps aside for the banner that says the same, and is back without it.
        for (banner, note) in [(true, false), (false, true)] {
            page.update(window, |page, cx| page.set_audio_banner(banner, cx));
            assert_eq!(
                audio_note_drawn(&page, "macos", REFUSED, window),
                note,
                "banner: {banner}"
            );
        }
        // And it goes with its cause.
        assert!(!audio_note_drawn(&page, "macos", &[], window));
        let _ = requests(&queue);
    }

    /// Tells the page, as on `os`, the causes that hold and draws it.
    fn told(
        page: &gpui_kit::Entity<GeneralPage>,
        os: &'static str,
        causes: &[PermissionCause],
        window: &mut gpui_kit::VisualTestContext,
    ) {
        page.update_in(window, |page, _, cx| {
            page.as_on(os);
            page.set_permissions(
                &PermissionsView {
                    causes: causes.to_vec(),
                },
                cx,
            );
        });
        draw(window);
    }

    #[gpui_kit::test]
    fn the_offer_and_the_granted_line_never_show_together_on_general(cx: &mut TestAppContext) {
        use PermissionCause::{AccessibilityGranted, AccessibilityMissing};
        const OFFER: &str = "general-accessibility-note";
        const GRANTED: &str = "permission-granted";

        let (page, window, queue) = page(cx, &settings(), true);
        window.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(2400.)));
        let pressed = pressed_buttons(&page, window);
        page.update(window, |page, _| page.as_on("macos"));
        draw(window);
        let shown = |window: &mut gpui_kit::VisualTestContext| {
            (
                window.debug_bounds(OFFER).is_some(),
                window.debug_bounds(GRANTED).is_some(),
            )
        };
        assert_eq!(shown(window), (false, false), "nothing before the service told");

        told(&page, "macos", &[AccessibilityMissing], window);
        assert_eq!(shown(window), (true, false));
        // Under the checkbox about the desktop, above the next one.
        let offer = window.debug_bounds(OFFER).expect("drawn");
        let desktop = window.debug_bounds("volume-desktop").expect("the checkbox");
        let silent = window.debug_bounds("volume-silent").expect("the next checkbox");
        assert!(
            desktop.bottom() <= offer.top() && offer.bottom() <= silent.top(),
            "{offer:?}"
        );
        let _ = requests(&queue);
        let button = window
            .debug_bounds("general-accessibility-note-button")
            .expect("the offer has its button");
        window.simulate_click(button.center(), gpui_kit::Modifiers::none());
        draw(window);
        assert_eq!(*pressed.borrow(), [NoteButton(SettingsPane::Accessibility)]);
        assert!(requests(&queue).is_empty(), "the page itself asks nothing");

        told(&page, "macos", &[AccessibilityGranted], window);
        assert_eq!(shown(window), (false, true));
        told(&page, "macos", &[AccessibilityMissing, AccessibilityGranted], window);
        assert_eq!(shown(window), (true, false), "never both");
        told(&page, "macos", &[PermissionCause::RevealDesktop], window);
        assert_eq!(shown(window), (false, false));
        for os in ["windows", "linux"] {
            for cause in [AccessibilityMissing, AccessibilityGranted] {
                told(&page, os, &[cause], window);
                assert_eq!(shown(window), (false, false), "{os} {cause:?}");
            }
        }
    }

    /// The buttons of the page's notes that are pressed from now on.
    fn pressed_buttons(
        page: &gpui_kit::Entity<GeneralPage>,
        window: &mut gpui_kit::VisualTestContext,
    ) -> std::rc::Rc<std::cell::RefCell<Vec<NoteButton>>> {
        let pressed: std::rc::Rc<std::cell::RefCell<Vec<NoteButton>>> = std::rc::Rc::default();
        let seen = pressed.clone();
        window.update(|_, cx| {
            cx.subscribe(page, move |_, button: &NoteButton, _| seen.borrow_mut().push(*button))
                .detach();
        });
        pressed
    }

    /// The panes the audio note's button asked for, in the test below alone.
    static AUDIO_PANES: std::sync::Mutex<Vec<SettingsPane>> = std::sync::Mutex::new(Vec::new());

    #[gpui_kit::test]
    fn the_audio_note_opens_its_pane(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &settings(), true);
        // Tall enough for the Sound group to be on screen, where a click can reach it.
        window.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(2400.)));
        page.update(window, |page, _| {
            page.set_pane_opener(|pane| {
                AUDIO_PANES.lock().expect("not poisoned").push(pane);
                Ok(())
            });
        });
        assert!(audio_note_drawn(
            &page,
            "macos",
            &[PermissionCause::SystemAudioDenied],
            window
        ));
        let _ = requests(&queue);
        let button = window
            .debug_bounds("sound-audio-note-button")
            .expect("the note has its button");
        window.simulate_click(button.center(), gpui_kit::Modifiers::none());
        draw(window);
        assert_eq!(*AUDIO_PANES.lock().expect("not poisoned"), [SettingsPane::SystemAudio]);
        assert!(requests(&queue).is_empty(), "nothing is changed or asked");
    }

    #[gpui_kit::test]
    fn the_note_button_opens_the_login_items_pane_and_sends_nothing(cx: &mut TestAppContext) {
        let (page, window, queue) = page(cx, &settings(), true);
        page.update(window, |page, _| {
            page.open_pane = |pane| {
                OPENED_PANES.lock().expect("not poisoned").push(pane);
                Ok(())
            };
        });
        assert!(note_drawn(&page, "macos", Some(normal_startup(true)), window));
        let _ = requests(&queue);
        let press = |window: &mut gpui_kit::VisualTestContext| {
            let button = window
                .debug_bounds("startup-background-note-button")
                .expect("the note has its button");
            window.simulate_click(button.center(), gpui_kit::Modifiers::none());
            draw(window);
        };

        press(window);
        assert_eq!(*OPENED_PANES.lock().expect("not poisoned"), [SettingsPane::LoginItems]);
        assert!(requests(&queue).is_empty(), "nothing is changed or asked");

        // Also with the service gone.
        page.update_in(window, |page, window, cx| page.set_connected(false, window, cx));
        draw(window);
        press(window);
        assert_eq!(OPENED_PANES.lock().expect("not poisoned").len(), 2);

        // A pane that does not open leaves the note where it is.
        page.update(window, |page, _| {
            page.open_pane = |_| Err(PlatformError::Unsupported("opening the system settings"));
        });
        press(window);
        assert!(window.debug_bounds("startup-background-note").is_some());
        assert!(requests(&queue).is_empty());
    }

    #[gpui_kit::test]
    fn settings_startup_a_refused_request_shows_one_toast_and_the_select_returns_to_the_stored_mode(
        cx: &mut TestAppContext,
    ) {
        let (page, window, queue) = rooted_page(cx);
        let select = page.read_with(window, |page, _| page.startup.clone());
        let answer = |mode, refusal| StartupInfo {
            mode,
            entry_present: true,
            disabled_by_os: false,
            legacy_entry: false,
            refusal,
        };
        let toasts =
            |window: &mut gpui_kit::VisualTestContext| window.update(|window, cx| window.notifications(cx).len());

        // The service reports Normal while no request is open: the select shows it and nothing is said.
        page.update_in(window, |page, window, cx| {
            page.on_startup(&answer(StartupMode::Normal, None), window, cx);
        });
        window.run_until_parked();
        assert_eq!(
            select.read_with(window, |select, _| select.selected_value().copied()),
            Some(StartupMode::Normal)
        );
        assert_eq!(toasts(window), 0);
        let _ = requests(&queue);

        // The user picks Scheduler: the request goes out, and the select shows the pick until the service answers.
        select.update(window, |_, cx| {
            cx.emit(SelectEvent::Confirm(Some(StartupMode::Scheduler)));
        });
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::SetStartup(StartupMode::Scheduler)]);
        select.update_in(window, |state, window, cx| {
            state.set_selected_value(&StartupMode::Scheduler, window, cx);
        });

        // The service could not write the task: one toast, and the select is back on the stored mode.
        page.update_in(window, |page, window, cx| {
            page.on_startup(
                &answer(StartupMode::Normal, Some(StartupRefusal::SchedulerFailed)),
                window,
                cx,
            );
        });
        window.run_until_parked();
        assert_eq!(
            select.read_with(window, |select, _| select.selected_value().copied()),
            Some(StartupMode::Normal),
            "the select returns to the stored mode"
        );
        assert_eq!(toasts(window), 1, "the refusal is said once");

        // The same answer again belongs to no request of this page: no second toast.
        page.update_in(window, |page, window, cx| {
            page.on_startup(
                &answer(StartupMode::Normal, Some(StartupRefusal::SchedulerFailed)),
                window,
                cx,
            );
        });
        window.run_until_parked();
        assert_eq!(toasts(window), 1);
    }

    fn startup_answer(mode: StartupMode, refusal: Option<StartupRefusal>) -> StartupInfo {
        StartupInfo {
            mode,
            entry_present: true,
            disabled_by_os: false,
            legacy_entry: false,
            refusal,
        }
    }

    /// A rooted page the service reported `stored` startup for, with the requests of the setup read.
    fn rooted_page_on(
        cx: &mut TestAppContext,
        stored: StartupMode,
    ) -> (
        gpui_kit::Entity<GeneralPage>,
        &mut gpui_kit::VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        let (page, window, queue) = rooted_page(cx);
        page.update_in(window, |page, window, cx| {
            page.on_startup(&startup_answer(stored, None), window, cx);
        });
        window.run_until_parked();
        let _ = requests(&queue);
        (page, window, queue)
    }

    fn choose_priority(page: &gpui_kit::Entity<GeneralPage>, window: &mut gpui_kit::VisualTestContext) {
        let select = page.read_with(window, |page, _| page.startup.clone());
        // The select shows the pick at once, as a click on the option does.
        select.update_in(window, |state, window, cx| {
            state.set_selected_value(&StartupMode::Priority, window, cx);
            cx.emit(SelectEvent::Confirm(Some(StartupMode::Priority)));
        });
        window.run_until_parked();
        // The dialog moves the focus to Keep Current Startup in an `on_next_frame` callback, which
        // `run_until_parked` alone does not run: a frame is drawn and the next one simulated (docs/GPUI.md).
        for _ in 0..2 {
            window.update(|window, cx| {
                window.draw(cx).clear(cx);
                window.simulate_next_frame(cx);
            });
            window.run_until_parked();
        }
    }

    fn shown(page: &gpui_kit::Entity<GeneralPage>, window: &mut gpui_kit::VisualTestContext) -> Option<StartupMode> {
        let select = page.read_with(window, |page, _| page.startup.clone());
        select.read_with(window, |select, _| select.selected_value().copied())
    }

    fn dialog_open(window: &mut gpui_kit::VisualTestContext) -> bool {
        // A dialog leaves with a short exit transition.
        window.run_until_parked();
        window.executor().advance_clock(std::time::Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    fn toasts(window: &mut gpui_kit::VisualTestContext) -> usize {
        window.update(|window, cx| window.notifications(cx).len())
    }

    #[gpui_kit::test]
    fn priority_needs_the_confirmation(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Normal);

        // Choosing Priority sends nothing: it asks.
        choose_priority(&page, window);
        assert!(requests(&queue).is_empty(), "no request before the confirmation");
        assert!(dialog_open(window), "the confirmation is open");
        let grants = |page: &gpui_kit::Entity<GeneralPage>, window: &mut gpui_kit::VisualTestContext| {
            page.read_with(window, |page, _| page.link.grant_count())
        };
        assert_eq!(
            grants(&page, window),
            0,
            "the service gets no foreground right before the confirmation"
        );

        // Keep Current Startup has the focus: Enter keeps the stored mode, sends nothing and closes the dialog.
        window.simulate_keystrokes("enter");
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "Keep sends nothing");
        assert!(!dialog_open(window));
        assert_eq!(
            shown(&page, window),
            Some(StartupMode::Normal),
            "the select is back on the stored mode"
        );
        assert!(
            !page.read_with(window, |page, _| page.startup_rests()),
            "no request is open"
        );

        // Turn On Priority Startup sends exactly one request, and the select waits for the answer.
        choose_priority(&page, window);
        assert!(requests(&queue).is_empty());
        window.simulate_keystrokes("tab enter");
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::SetStartup(StartupMode::Priority)]);
        assert_eq!(
            grants(&page, window),
            1,
            "the right to the foreground is handed over with the request"
        );
        assert!(!dialog_open(window));
        assert!(
            page.read_with(window, |page, _| page.startup_rests()),
            "the select waits for the answer"
        );
        assert_eq!(shown(&page, window), Some(StartupMode::Priority));
    }

    /// The open dialog has ended its entrance and is drawn where it stays, so its parts can be pressed.
    fn settle_dialog(window: &mut gpui_kit::VisualTestContext) {
        window.executor().advance_clock(std::time::Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
    }

    /// Presses the left mouse button at `at` and lets it go. A press in the GPUI test window never reaches the OS.
    fn click_at(window: &mut gpui_kit::VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>) {
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
    }

    /// Presses the element marked `selector` in its middle.
    fn click(window: &mut gpui_kit::VisualTestContext, selector: &'static str) {
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element marked {selector}"));
        click_at(window, bounds.center());
    }

    #[gpui_kit::test]
    fn priority_dialog_buttons_by_click(cx: &mut TestAppContext) {
        // The keyboard tests never reach a button: Enter is the dialog's own action. The pointer does, and it is the
        // way most users take, so each button's own handler is pressed here.
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Normal);
        let grants = |page: &gpui_kit::Entity<GeneralPage>, window: &mut gpui_kit::VisualTestContext| {
            page.read_with(window, |page, _| page.link.grant_count())
        };

        // A click on Keep Current Startup sends nothing, closes the dialog and puts the select back.
        choose_priority(&page, window);
        settle_dialog(window);
        click(window, "priority-keep");
        assert!(requests(&queue).is_empty(), "Keep Current Startup sends nothing");
        assert_eq!(grants(&page, window), 0, "and hands over no right to the foreground");
        assert!(!dialog_open(window), "Keep Current Startup closes the dialog");
        assert_eq!(shown(&page, window), Some(StartupMode::Normal));
        assert!(!page.read_with(window, |page, _| page.startup_rests()));

        // A click outside the dialog, beside its surface, does the same.
        choose_priority(&page, window);
        settle_dialog(window);
        let surface = window.debug_bounds("dialog-0").expect("the dialog is drawn");
        assert!(
            surface.left() > gpui_kit::px(16.),
            "the window is wider than the dialog: {surface:?}"
        );
        click_at(window, gpui_kit::point(surface.left() / 2., surface.center().y));
        assert!(requests(&queue).is_empty(), "a click outside sends nothing");
        assert_eq!(grants(&page, window), 0);
        assert!(!dialog_open(window), "a click outside closes the dialog");
        assert_eq!(shown(&page, window), Some(StartupMode::Normal));
        assert!(!page.read_with(window, |page, _| page.startup_rests()));

        // A click on Turn On Priority Startup sends the one request, and the select waits for its answer.
        choose_priority(&page, window);
        settle_dialog(window);
        click(window, "priority-confirm");
        assert_eq!(requests(&queue), [PortalRequest::SetStartup(StartupMode::Priority)]);
        assert_eq!(grants(&page, window), 1);
        assert!(!dialog_open(window), "Turn On Priority Startup closes the dialog");
        assert!(page.read_with(window, |page, _| page.startup_rests()));
        assert_eq!(shown(&page, window), Some(StartupMode::Priority));
    }

    #[gpui_kit::test]
    fn priority_dialog_keyboard(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Normal);

        // Escape closes the dialog without a change.
        choose_priority(&page, window);
        assert!(dialog_open(window));
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert!(!dialog_open(window), "Escape closes the dialog");
        assert!(requests(&queue).is_empty(), "Escape sends nothing");
        assert_eq!(shown(&page, window), Some(StartupMode::Normal));
        assert!(!page.read_with(window, |page, _| page.startup_rests()));

        // The focus starts on Keep Current Startup: Enter alone sends nothing. Tab moves on to Turn On Priority
        // Startup, and Enter on it sends one request.
        choose_priority(&page, window);
        window.simulate_keystrokes("enter");
        window.run_until_parked();
        assert!(
            requests(&queue).is_empty(),
            "the first Enter is on Keep Current Startup"
        );
        assert!(!dialog_open(window));
        choose_priority(&page, window);
        window.simulate_keystrokes("tab");
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "Tab sends nothing");
        assert!(dialog_open(window), "Tab leaves the dialog open");
        window.simulate_keystrokes("enter");
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::SetStartup(StartupMode::Priority)]);
    }

    #[gpui_kit::test]
    fn priority_refused_reverts_the_select(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Normal);
        choose_priority(&page, window);
        window.simulate_keystrokes("tab enter");
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::SetStartup(StartupMode::Priority)]);

        // The user refused the Windows prompt: the toast says so, and the select is back on the stored mode.
        page.update_in(window, |page, window, cx| {
            page.on_startup(
                &startup_answer(StartupMode::Normal, Some(StartupRefusal::UacRefused)),
                window,
                cx,
            );
        });
        window.run_until_parked();
        assert_eq!(shown(&page, window), Some(StartupMode::Normal));
        assert_eq!(toasts(window), 1, "the refusal is said once");
        assert!(
            !page.read_with(window, |page, _| page.startup_rests()),
            "the select can be used again"
        );
        assert_eq!(
            &*super::startup_refusal_text(StartupRefusal::UacRefused, StartupMode::Priority, StartupMode::Normal),
            "Priority startup needs administrator permission, so startup stays Normal. Choose Priority again and allow the Windows prompt to turn it on."
        );
    }

    #[gpui_kit::test]
    fn priority_left_refused_keeps_priority_with_the_toast_of_leaving(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Priority);

        // Leaving Priority asks nothing in the Portal: the request goes out at once, and the select waits.
        let select = page.read_with(window, |page, _| page.startup.clone());
        select.update_in(window, |state, window, cx| {
            state.set_selected_value(&StartupMode::None, window, cx);
            cx.emit(SelectEvent::Confirm(Some(StartupMode::None)));
        });
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::SetStartup(StartupMode::None)]);
        assert!(!dialog_open(window), "only choosing Priority asks");
        assert!(page.read_with(window, |page, _| page.startup_rests()));

        // The user refused the Windows prompt that removes Priority's entry: Priority stays, and it is said once.
        let answer = startup_answer(StartupMode::Priority, Some(StartupRefusal::UacRefused));
        // What the page says for this answer, read before the page takes the request it waits for.
        let said = page.read_with(window, |page, _| {
            super::startup_answer_toast(page.pending_startup, &answer)
        });
        page.update_in(window, |page, window, cx| page.on_startup(&answer, window, cx));
        window.run_until_parked();
        assert_eq!(shown(&page, window), Some(StartupMode::Priority));
        assert_eq!(toasts(window), 1, "the refusal is said once");
        assert!(
            !page.read_with(window, |page, _| page.startup_rests()),
            "the select can be used again"
        );
        assert_eq!(
            said.as_deref(),
            Some(
                "Turning off Priority startup needs administrator permission, so startup stays Priority. Choose the startup mode again and allow the Windows prompt."
            ),
            "the toast is the one of leaving Priority, which does not say to choose Priority again"
        );
    }

    #[gpui_kit::test]
    fn priority_entry_not_kept_reverts_with_its_toast(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Scheduler);
        choose_priority(&page, window);
        window.simulate_keystrokes("tab enter");
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::SetStartup(StartupMode::Priority)]);

        // Windows did not keep the value: the service restored the old one, and the toast names the stored mode.
        page.update_in(window, |page, window, cx| {
            page.on_startup(
                &startup_answer(StartupMode::Scheduler, Some(StartupRefusal::EntryNotKept)),
                window,
                cx,
            );
        });
        window.run_until_parked();
        assert_eq!(shown(&page, window), Some(StartupMode::Scheduler));
        assert_eq!(toasts(window), 1);
        assert_eq!(
            &*super::startup_refusal_text(
                StartupRefusal::EntryNotKept,
                StartupMode::Priority,
                StartupMode::Scheduler
            ),
            "Windows didn't keep the startup change, so Sucrose restored the previous setting. Startup stays Scheduler."
        );
    }

    #[gpui_kit::test]
    fn priority_select_rests_until_the_answer_of_the_open_request(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Normal);
        choose_priority(&page, window);
        window.simulate_keystrokes("tab enter");
        window.run_until_parked();
        assert_eq!(requests(&queue).len(), 1);

        // A UAC prompt can stay open for a long time: the select rests, a pick that still arrives is put back and
        // sends nothing, and opening the page again asks nothing (the service would answer with the stored mode).
        assert!(page.read_with(window, |page, _| page.startup_rests()));
        let select = page.read_with(window, |page, _| page.startup.clone());
        select.update(window, |_, cx| {
            cx.emit(SelectEvent::Confirm(Some(StartupMode::Scheduler)))
        });
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "no second request while one is open");
        assert!(!dialog_open(window));
        page.update(window, |page, cx| page.on_opened(cx));
        assert!(requests(&queue).is_empty(), "no read while a change is running");

        // The answer arrives: the select is usable again.
        page.update_in(window, |page, window, cx| {
            page.on_startup(&startup_answer(StartupMode::Priority, None), window, cx);
        });
        window.run_until_parked();
        assert!(!page.read_with(window, |page, _| page.startup_rests()));
        assert_eq!(shown(&page, window), Some(StartupMode::Priority));
        assert_eq!(toasts(window), 0);
    }

    #[gpui_kit::test]
    fn priority_select_recovers_when_the_service_goes_without_an_answer(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Normal);
        choose_priority(&page, window);
        window.simulate_keystrokes("tab enter");
        window.run_until_parked();
        assert_eq!(requests(&queue).len(), 1);
        assert!(page.read_with(window, |page, _| page.startup_rests()));

        // The service exited (it gives up its exit wait after 20 s) and no answer came: the connection is lost.
        page.update_in(window, |page, window, cx| page.set_connected(false, window, cx));
        window.run_until_parked();
        assert!(
            !page.read_with(window, |page, _| page.startup_rests()),
            "no answer is waited for"
        );
        assert_eq!(
            shown(&page, window),
            Some(StartupMode::Normal),
            "the select shows the stored mode"
        );

        // The service is back: the select is usable and a new pick asks again.
        page.update_in(window, |page, window, cx| page.set_connected(true, window, cx));
        window.run_until_parked();
        choose_priority(&page, window);
        assert!(dialog_open(window));
        assert!(
            requests(&queue)
                .iter()
                .all(|request| *request != PortalRequest::SetStartup(StartupMode::Priority))
        );
    }

    #[gpui_kit::test]
    fn priority_dialog_closed_by_the_lost_service_sends_nothing(cx: &mut TestAppContext) {
        let (page, window, queue) = rooted_page_on(cx, StartupMode::Normal);
        choose_priority(&page, window);
        page.update_in(window, |page, window, cx| page.set_connected(false, window, cx));
        window.run_until_parked();

        // Turn On Priority Startup after the connection went: nothing is sent, the select shows the stored mode.
        window.simulate_keystrokes("tab enter");
        window.run_until_parked();
        assert!(requests(&queue).is_empty());
        assert_eq!(shown(&page, window), Some(StartupMode::Normal));
    }

    /// A folder macOS keeps from Sucrose has its own line under the row, from the service's answer and from the
    /// Portal's own look at the picked folder (06-71, D-18).
    #[gpui_kit::test]
    fn the_refused_folder_has_its_line_under_the_row(cx: &mut TestAppContext) {
        const LINE: &str =
            "macOS didn't let Sucrose use that folder. Allow it in System Settings, or choose another folder.";
        assert_eq!(
            move_effect(&MoveOutcome::Refused(MoveRefusal::Denied)),
            MoveEffect::Note(LocationProblem::Denied)
        );
        assert_eq!(&*crate::i18n::tr(LocationProblem::Denied.text_key()), LINE);

        // The write test of a picked folder fails: a folder stands where its file would go.
        let scratch = Scratch::new("refused");
        let current = scratch.folder("Library");
        let picked = scratch.folder("Picked");
        std::fs::create_dir_all(picked.join(format!(".sucrose-write-test-{}", std::process::id())))
            .expect("the folder can be created");
        assert_eq!(
            precheck_with(&current, &picked, false, |_| true),
            Err(LocationProblem::Denied)
        );
        assert_eq!(
            precheck_with(&current, &picked, false, |_| false),
            Err(LocationProblem::NoAccess)
        );

        // Both ways end in the line under the row.
        let (page, window, _queue) = page(cx, &settings(), true);
        let shown = |window: &mut gpui_kit::VisualTestContext| {
            crate::i18n::test_log::start();
            window.run_until_parked();
            window.update(|window, cx| window.draw(cx).clear(cx));
            crate::i18n::test_log::take()
                .into_iter()
                .any(|(key, _)| key == "Portal.Permission.Folders.MoveDenied")
        };
        assert!(!shown(window));
        page.update_in(window, |page, window, cx| {
            let _ = page.on_move_result(&MoveOutcome::Refused(MoveRefusal::Denied), window, cx);
        });
        assert!(shown(window), "the service's answer");
        page.update_in(window, |page, _, cx| {
            page.location_note = None;
            cx.notify();
        });
        page.update_in(window, |page, window, cx| {
            page.on_picked(Err(LocationProblem::Denied), true, window, cx);
        });
        assert!(shown(window), "the Portal's own check");
    }
}

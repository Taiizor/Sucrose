//! The tray menu as a pure function of the service's state (TRAY-02, D-33): which items exist, what they say and which are
//! enabled, and what choosing one means. The platform draws the entries (`Tray::apply`); the service runs the commands. Nothing
//! here touches the OS, so every rule of the UI-SPEC "Tray menu" table is tested without a process.

use std::collections::BTreeSet;

pub use sucrose_ipc::portal::RuleState;
use sucrose_ipc::portal::{PortalPage, UpdateStage, UpdateView};
use sucrose_platform::{TrayAction, TrayEntry};

use crate::{
    cycling::{self, CycleInput},
    i18n::{tr, tr_with},
};

/// The address Report Issue opens: the legacy Report box's "Report an Issue" target, the same one the Portal's Help uses.
pub const REPORT_ISSUE_URL: &str = "https://github.com/Taiizor/Sucrose/issues/new/choose";

/// One wallpaper that runs now: the monitor whose renderer plays it. Two monitors with the same theme are two; a Span,
/// one renderer over every monitor, is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningWallpaper {
    /// The device name of the monitor, as the fleet knows it.
    pub monitor_id: String,
    /// The slot of the monitor's renderer: what `TrayAction::Customize` names.
    pub slot: u32,
    /// The number the monitor shows (the one the Portal's Display Preferences and the editor's live badge use).
    pub number: u8,
    /// The folder of the theme that plays there: two monitors with one folder run one theme.
    pub theme: String,
    /// The theme's title.
    pub title: String,
    /// Whether the theme has a property set on the engine that plays it (the Customize rule of the legacy tray).
    pub customizable: bool,
}

/// What the menu is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    /// The monitors that run a wallpaper now: no renderer the service closed, except one that only restarts.
    pub running: Vec<RunningWallpaper>,
    /// What a performance rule does to the wallpaper now.
    pub rule: RuleState,
    /// Whether a Portal is running (it is registered with the service).
    pub portal_running: bool,
    /// Whether the library holds a theme Open Wallpaper can start (it exists and its version is one the app can use): one
    /// the stored placement names after a tray Close, otherwise the selected theme.
    pub startable_selected: bool,
    /// General.AppExit: the exit item closes every Sucrose application instead of only the tray.
    pub app_exit: bool,
    /// Whether Change Wallpaper is offered: cycling is on and a cycling step would change something now (see [`can_change`]).
    pub can_change: bool,
    /// Where the update module is: the Check for Updates item follows it.
    pub update: TrayUpdate,
}

/// Where the update module is, for the Check for Updates item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrayUpdate {
    /// No update runs: the item can be chosen.
    #[default]
    Idle,
    /// The release list is being read.
    Checking,
    /// The package downloads: how far, in percent.
    Progress(u8),
    /// The package is being checked or the installer is being started.
    Preparing,
}

impl TrayUpdate {
    /// What the item says while the update module is at `view`.
    pub fn of(view: &UpdateView) -> Self {
        match view.stage {
            UpdateStage::Checking => Self::Checking,
            UpdateStage::Found => Self::Progress(0),
            UpdateStage::Downloading => {
                let percent = if view.total == 0 {
                    0
                } else {
                    (u128::from(view.done) * 100 / u128::from(view.total)).min(100)
                };
                Self::Progress(u8::try_from(percent).unwrap_or(100))
            }
            UpdateStage::Verifying | UpdateStage::Installing => Self::Preparing,
            UpdateStage::UpToDate | UpdateStage::Failed => Self::Idle,
        }
    }
}

/// What a state change does to the menu that is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuChange {
    /// The same entries: nothing to do.
    Same,
    /// Only texts or enabled flags differ: the items change in place.
    Relabel,
    /// The sequence of items or separators differs: the menu is filled again in the new order.
    Rebuild,
}

/// What choosing an item makes the service do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayCommand {
    /// Open Sucrose: the Portal opens, or comes to the front when it is open.
    Open,
    /// Open the Portal on `page`.
    OpenPortal(PortalPage),
    /// Close the wallpaper of every one of these monitors: a stop for this run, no setting changes.
    Close(Vec<String>),
    /// Reload the wallpaper of every one of these monitors.
    Reload(Vec<String>),
    /// Change the wallpaper at once by the cycling rules and the several-monitors choice (D-20), and start the interval again.
    ChangeWallpaper,
    /// Open the wallpaper again: the stored placement after a tray Close, otherwise the selected theme.
    OpenWallpaper,
    /// Open the properties editor for the theme of this monitor; `None` when the item is not in the menu any more (a click
    /// that was on its way) or its theme cannot be customized now.
    Customize(Option<String>),
    /// Open this address in the default browser (always an https address built into the binary).
    OpenUrl(&'static str),
    /// Create Log File: the native save dialog, then the log bundle where the person chose (SVC-07).
    CreateLogFile,
    /// Check for Updates: a manual check, and the Update window.
    CheckForUpdates,
    /// The exit item.
    Exit,
}

fn item(action: TrayAction, text: String, enabled: bool) -> TrayEntry {
    TrayEntry::Item { action, text, enabled }
}

/// `text` with the legacy state suffix: "Close Wallpaper (Paused)".
fn suffixed(text: &str, state_key: &str) -> String {
    format!("{text} ({})", tr(state_key))
}

/// The menu for `state`, in the order of the UI-SPEC table: Open Sucrose; Close and Reload while a wallpaper runs (every
/// monitor, D-33) and Customize Wallpaper while a running theme has properties, or Open Wallpaper while none runs and a
/// theme can start; Settings and Report Issue; Check for Updates; the exit item. Change Wallpaper follows Reload while cycling can change
/// something (D-20).
pub fn build(state: &TrayState) -> Vec<TrayEntry> {
    let running = !state.running.is_empty();
    let mut entries = vec![item(TrayAction::Open, tr("Launcher.OpenText"), !state.portal_running)];
    if running || state.startable_selected {
        entries.push(TrayEntry::Separator);
    }
    if running {
        // Paused: the items stay, disabled, with the legacy suffix. More than one monitor: the plural labels (D-33).
        let paused = state.rule == RuleState::Paused;
        let many = state.running.len() > 1;
        let close = tr(if many {
            "Launcher.WallCloseAll"
        } else {
            "Launcher.WallCloseText"
        });
        let reload = tr(if many {
            "Launcher.WallReloadAll"
        } else {
            "Launcher.WallReloadText"
        });
        let (close, reload) = if paused {
            (
                suffixed(&close, "Launcher.PausedText"),
                suffixed(&reload, "Launcher.PausedText"),
            )
        } else {
            (close, reload)
        };
        entries.push(item(TrayAction::CloseWallpapers, close, !paused));
        entries.push(item(TrayAction::ReloadWallpapers, reload, !paused));
        // Change Wallpaper never appears while cycling is off or has no other theme to change to (legacy `Cycyling.Check`).
        if state.can_change {
            let change = tr("Launcher.WallChangeText");
            let change = if paused {
                suffixed(&change, "Launcher.PausedText")
            } else {
                change
            };
            entries.push(item(TrayAction::ChangeWallpaper, change, !paused));
        }
        entries.extend(customize_entry(&state.running, paused));
    } else if state.startable_selected {
        // A rule closed the wallpaper: the item says so and cannot be chosen until the rule lets go.
        let closed = state.rule == RuleState::Closed;
        let open = tr("Launcher.WallOpenText");
        let text = if closed {
            suffixed(&open, "Launcher.ClosedText")
        } else {
            open
        };
        entries.push(item(TrayAction::OpenWallpaper, text, !closed));
    }
    entries.push(TrayEntry::Separator);
    entries.push(item(
        TrayAction::Settings,
        tr("Launcher.SettingText"),
        !state.portal_running,
    ));
    entries.push(report_issue_entry());
    entries.push(update_entry(state.update));
    entries.push(TrayEntry::Separator);
    entries.push(item(
        TrayAction::Exit,
        tr(crate::lifecycle::exit_key(state.app_exit)),
        true,
    ));
    entries
}

/// Report Issue: a submenu (UI-SPEC "Tray menu" item 10) with Create Log File (`Launcher.CreateLogText`, the native save dialog and the
/// log bundle) and Report an Issue (`Launcher.OpenReportText`, the issue page), enabled always.
fn report_issue_entry() -> TrayEntry {
    TrayEntry::Submenu {
        text: tr("Launcher.ReportText"),
        enabled: true,
        items: vec![
            item(TrayAction::CreateLogFile, tr("Launcher.CreateLogText"), true),
            item(TrayAction::ReportIssue, tr("Launcher.OpenReportText"), true),
        ],
    }
}

/// Check for Updates (UI-SPEC "Tray menu" item 11): chosen while no update runs; while one does it says where it is and cannot be
/// chosen. The item keeps its place in every state, so a change of label is never a rebuild.
fn update_entry(update: TrayUpdate) -> TrayEntry {
    let (text, enabled) = match update {
        TrayUpdate::Idle => (tr("Launcher.UpdateText"), true),
        TrayUpdate::Checking => (tr("Launcher.UpdateText.Check"), false),
        TrayUpdate::Progress(percent) => (
            tr("Launcher.UpdateText.Progress").replace("{0}", &format!("{percent}%")),
            false,
        ),
        TrayUpdate::Preparing => (tr("Launcher.UpdateText.Done"), false),
    };
    item(TrayAction::CheckForUpdates, text, enabled)
}

/// How many characters of a theme title the Customize submenu shows, the ellipsis included.
const TITLE_CHARS: usize = 32;

/// `title` as one line of the Customize submenu: control characters become spaces, a title longer than
/// [`TITLE_CHARS`] is cut by characters and ends with an ellipsis, and an `&` is doubled so the menu draws it instead of
/// taking it for a mnemonic.
fn shown_title(title: &str) -> String {
    let one_line: String = title.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let one_line = one_line.trim();
    let cut: String = if one_line.chars().count() > TITLE_CHARS {
        one_line.chars().take(TITLE_CHARS - 1).chain(['…']).collect()
    } else {
        one_line.to_owned()
    };
    cut.replace('&', "&&")
}

/// Customize Wallpaper: absent while no running theme has properties; a direct item while one theme runs (it opens the
/// editor for it); a submenu with one entry per monitor, "Monitor 1: Rain", while several themes run, the entry of a theme
/// without properties disabled (D-33). A pausing rule disables it and adds the suffix.
fn customize_entry(running: &[RunningWallpaper], paused: bool) -> Option<TrayEntry> {
    if !running.iter().any(|wallpaper| wallpaper.customizable) {
        return None;
    }
    let label = tr("Launcher.WallCustomizeText");
    let label = if paused {
        suffixed(&label, "Launcher.PausedText")
    } else {
        label
    };
    let themes: BTreeSet<&str> = running.iter().map(|wallpaper| wallpaper.theme.as_str()).collect();
    if themes.len() == 1 {
        let first = running.iter().find(|wallpaper| wallpaper.customizable)?;
        return Some(item(TrayAction::Customize(first.slot), label, !paused));
    }
    let mut monitors: Vec<&RunningWallpaper> = running.iter().collect();
    monitors.sort_by_key(|wallpaper| wallpaper.number);
    let items = monitors
        .into_iter()
        .map(|wallpaper| {
            let text = tr_with(
                "Launcher.CustomizeMonitor",
                &[
                    ("number", &wallpaper.number.to_string()),
                    ("title", &shown_title(&wallpaper.title)),
                ],
            );
            item(
                TrayAction::Customize(wallpaper.slot),
                text,
                wallpaper.customizable && !paused,
            )
        })
        .collect();
    Some(TrayEntry::Submenu {
        text: label,
        enabled: !paused,
        items,
    })
}

/// Whether Change Wallpaper is offered: cycling is on and `input` (the themes, the exclusion list and the monitors as the
/// several-monitors choice `Cycling.MonitorType` sees them, D-20) has a theme to change to now. Choosing the item runs the
/// same step the timer does, so the item and the step cannot disagree.
pub fn can_change(cycling_on: bool, input: &CycleInput) -> bool {
    cycling_on && cycling::can_cycle(input)
}

/// The monitor a Customize item of `slot` stands for in `state`: the one whose renderer has that slot, when its theme can
/// be customized and no rule pauses the wallpaper (the item is disabled then). `None` for a slot the menu does not have.
pub fn customize_target(state: &TrayState, slot: u32) -> Option<String> {
    state
        .running
        .iter()
        .find(|wallpaper| wallpaper.slot == slot && wallpaper.customizable)
        .filter(|_| state.rule != RuleState::Paused)
        .map(|wallpaper| wallpaper.monitor_id.clone())
}

/// The action of every item of `entries` in menu order, the items of a submenu at the submenu's place (separators left
/// out): what the log lines name.
pub fn actions(entries: &[TrayEntry]) -> Vec<TrayAction> {
    entries
        .iter()
        .flat_map(|entry| match entry {
            TrayEntry::Item { action, .. } => vec![*action],
            TrayEntry::Separator => Vec::new(),
            TrayEntry::Submenu { items, .. } => actions(items),
        })
        .collect()
}

/// What `new` needs compared with `old`, the entries shown now.
pub fn changes(old: &[TrayEntry], new: &[TrayEntry]) -> MenuChange {
    if old == new {
        MenuChange::Same
    } else if TrayEntry::same_structure(old, new) {
        MenuChange::Relabel
    } else {
        MenuChange::Rebuild
    }
}

/// Whether the change from `old` to `new` only moves the percent of the Check for Updates item: `changes` says Relabel, `was` and
/// `now` are both [`TrayUpdate::Progress`] with different values, and the two entry lists are equal once that item (a top-level
/// item, see `update_entry`) is left out of both. A download makes this relabel up to four times a second, so the service logs
/// it at DEBUG (G-05-14); every other relabel is a change the person makes or sees once and keeps its INFO line.
pub fn progress_only(old: &[TrayEntry], new: &[TrayEntry], was: TrayUpdate, now: TrayUpdate) -> bool {
    let (TrayUpdate::Progress(before), TrayUpdate::Progress(after)) = (was, now) else {
        return false;
    };
    if before == after || changes(old, new) != MenuChange::Relabel {
        return false;
    }
    let without_update = |entries: &[TrayEntry]| -> Vec<TrayEntry> {
        entries
            .iter()
            .filter(|entry| {
                !matches!(
                    entry,
                    TrayEntry::Item {
                        action: TrayAction::CheckForUpdates,
                        ..
                    }
                )
            })
            .cloned()
            .collect()
    };
    without_update(old) == without_update(new)
}

/// What `action` means in `state`. Close and Reload name every monitor that runs a wallpaper (D-33).
pub fn route(action: TrayAction, state: &TrayState) -> TrayCommand {
    let monitors = || {
        state
            .running
            .iter()
            .map(|wallpaper| wallpaper.monitor_id.clone())
            .collect()
    };
    match action {
        TrayAction::Open => TrayCommand::Open,
        TrayAction::Settings => TrayCommand::OpenPortal(PortalPage::General),
        TrayAction::CloseWallpapers => TrayCommand::Close(monitors()),
        TrayAction::ReloadWallpapers => TrayCommand::Reload(monitors()),
        TrayAction::ChangeWallpaper => TrayCommand::ChangeWallpaper,
        TrayAction::OpenWallpaper => TrayCommand::OpenWallpaper,
        TrayAction::Customize(slot) => TrayCommand::Customize(customize_target(state, slot)),
        TrayAction::ReportIssue => TrayCommand::OpenUrl(REPORT_ISSUE_URL),
        TrayAction::CreateLogFile => TrayCommand::CreateLogFile,
        TrayAction::CheckForUpdates => TrayCommand::CheckForUpdates,
        TrayAction::Exit => TrayCommand::Exit,
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::{
        language::{ENGLISH, Language, Source},
        settings::{CycleMonitorType, DisplayScreenType, TransitionCycleType},
    };

    use super::*;
    use crate::i18n;

    /// One wallpaper per monitor, each with a theme of its own that has no properties.
    fn on(monitors: &[&str]) -> Vec<RunningWallpaper> {
        monitors
            .iter()
            .enumerate()
            .map(|(index, monitor)| RunningWallpaper {
                monitor_id: (*monitor).to_owned(),
                slot: u32::try_from(index).expect("a few monitors"),
                number: u8::try_from(index + 1).expect("a few monitors"),
                theme: format!("theme-{monitor}"),
                title: format!("Title {monitor}"),
                customizable: false,
            })
            .collect()
    }

    /// `running`, each of its wallpapers given the theme folder, title and Customize flag of `themes`, in order.
    fn playing(running: Vec<RunningWallpaper>, themes: &[(&str, &str, bool)]) -> Vec<RunningWallpaper> {
        running
            .into_iter()
            .zip(themes)
            .map(|(wallpaper, (folder, title, customizable))| RunningWallpaper {
                theme: (*folder).to_owned(),
                title: (*title).to_owned(),
                customizable: *customizable,
                ..wallpaper
            })
            .collect()
    }

    /// The Customize entry of `menu`: an item or a submenu, whichever the menu has.
    fn customize_of(menu: &[TrayEntry]) -> Option<&TrayEntry> {
        menu.iter().find(|entry| {
            matches!(
                entry,
                TrayEntry::Item {
                    action: TrayAction::Customize(_),
                    ..
                }
            ) || matches!(entry, TrayEntry::Submenu { items, .. }
                if items.iter().any(|inner| matches!(inner, TrayEntry::Item { action: TrayAction::Customize(_), .. })))
        })
    }

    /// The action, text and enabled flag of each item of a Customize submenu.
    fn submenu_rows(entry: &TrayEntry) -> Vec<(TrayAction, String, bool)> {
        let TrayEntry::Submenu { items, .. } = entry else {
            panic!("not a submenu: {entry:?}");
        };
        shape(items).into_iter().flatten().collect()
    }

    fn state() -> TrayState {
        TrayState {
            running: Vec::new(),
            rule: RuleState::None,
            portal_running: false,
            startable_selected: false,
            app_exit: true,
            can_change: false,
            update: TrayUpdate::Idle,
        }
    }

    /// The action, text and enabled flag of each item, `None` for a separator.
    fn shape(entries: &[TrayEntry]) -> Vec<Option<(TrayAction, String, bool)>> {
        entries
            .iter()
            .map(|entry| match entry {
                TrayEntry::Item { action, text, enabled } => Some((*action, text.clone(), *enabled)),
                TrayEntry::Separator | TrayEntry::Submenu { .. } => None,
            })
            .collect()
    }

    fn texts(entries: &[TrayEntry]) -> Vec<String> {
        shape(entries).into_iter().flatten().map(|(_, text, _)| text).collect()
    }

    fn enabled(entries: &[TrayEntry], wanted: TrayAction) -> bool {
        entries
            .iter()
            .find_map(|entry| match entry {
                TrayEntry::Item { action, enabled, .. } if *action == wanted => Some(*enabled),
                TrayEntry::Submenu { items, .. } => items.iter().find_map(|inner| match inner {
                    TrayEntry::Item { action, enabled, .. } if *action == wanted => Some(*enabled),
                    _ => None,
                }),
                _ => None,
            })
            .expect("the item is in the menu")
    }

    /// Puts the language of the test thread back to English when the test ends, even by a panic.
    struct English;

    impl Drop for English {
        fn drop(&mut self) {
            i18n::apply(ENGLISH, Source::Default);
        }
    }

    fn update_item(update: TrayUpdate) -> (String, bool) {
        let menu = build(&TrayState { update, ..state() });
        let found = menu.iter().find_map(|entry| match entry {
            TrayEntry::Item {
                action: TrayAction::CheckForUpdates,
                text,
                enabled,
            } => Some((text.clone(), *enabled)),
            _ => None,
        });
        found.expect("the menu has a Check for Updates item")
    }

    #[test]
    fn check_for_updates_sits_after_report_issue() {
        for running in [Vec::new(), on(&["a", "b"])] {
            let menu = build(&TrayState { running, ..state() });
            let rows = menu.len();
            assert!(
                matches!(&menu[rows - 4], TrayEntry::Submenu { items, .. }
                    if actions(items) == [TrayAction::CreateLogFile, TrayAction::ReportIssue]),
                "the Report Issue submenu: {menu:?}"
            );
            assert!(
                matches!(
                    &menu[rows - 3],
                    TrayEntry::Item {
                        action: TrayAction::CheckForUpdates,
                        ..
                    }
                ),
                "item 11 follows Report Issue: {menu:?}"
            );
            assert_eq!(menu[rows - 2], TrayEntry::Separator);
            assert!(matches!(
                &menu[rows - 1],
                TrayEntry::Item {
                    action: TrayAction::Exit,
                    ..
                }
            ));
        }
    }

    #[test]
    fn the_update_item_says_checking_progress_and_preparing_disabled() {
        assert_eq!(update_item(TrayUpdate::Idle), ("Check for Updates".to_owned(), true));
        assert_eq!(
            update_item(TrayUpdate::Checking),
            ("Checking for Updates".to_owned(), false)
        );
        assert_eq!(
            update_item(TrayUpdate::Progress(45)),
            ("Update Progress 45%".to_owned(), false)
        );
        assert_eq!(update_item(TrayUpdate::Progress(0)).0, "Update Progress 0%");
        assert_eq!(
            update_item(TrayUpdate::Preparing),
            ("Preparing Update".to_owned(), false)
        );
    }

    #[test]
    fn the_update_item_follows_the_stage_of_the_check() {
        let view = |stage, done, total| UpdateView {
            stage,
            version: None,
            done,
            total,
            failure: None,
            manual: false,
        };
        assert_eq!(TrayUpdate::of(&view(UpdateStage::Checking, 0, 0)), TrayUpdate::Checking);
        assert_eq!(TrayUpdate::of(&view(UpdateStage::Found, 0, 0)), TrayUpdate::Progress(0));
        assert_eq!(
            TrayUpdate::of(&view(UpdateStage::Downloading, 450, 1000)),
            TrayUpdate::Progress(45)
        );
        assert_eq!(
            TrayUpdate::of(&view(UpdateStage::Downloading, 5, 0)),
            TrayUpdate::Progress(0),
            "an unknown size shows no percent"
        );
        assert_eq!(
            TrayUpdate::of(&view(UpdateStage::Downloading, 2000, 1000)),
            TrayUpdate::Progress(100),
            "never above 100"
        );
        assert_eq!(
            TrayUpdate::of(&view(UpdateStage::Verifying, 0, 0)),
            TrayUpdate::Preparing
        );
        assert_eq!(
            TrayUpdate::of(&view(UpdateStage::Installing, 0, 0)),
            TrayUpdate::Preparing
        );
        assert_eq!(TrayUpdate::of(&view(UpdateStage::UpToDate, 0, 0)), TrayUpdate::Idle);
        assert_eq!(TrayUpdate::of(&view(UpdateStage::Failed, 0, 0)), TrayUpdate::Idle);
    }

    /// The entries of `state()` with `change` applied, built while the update module is at `update`.
    fn built(update: TrayUpdate, change: impl FnOnce(TrayState) -> TrayState) -> Vec<TrayEntry> {
        build(&change(TrayState { update, ..state() }))
    }

    #[test]
    fn a_percent_step_of_the_update_item_is_a_progress_only_relabel() {
        for running in [Vec::new(), on(&["a"])] {
            let old = built(TrayUpdate::Progress(3), |s| TrayState {
                running: running.clone(),
                ..s
            });
            let new = built(TrayUpdate::Progress(4), |s| TrayState {
                running: running.clone(),
                ..s
            });

            assert_eq!(changes(&old, &new), MenuChange::Relabel);
            assert!(progress_only(
                &old,
                &new,
                TrayUpdate::Progress(3),
                TrayUpdate::Progress(4)
            ));
            assert!(progress_only(
                &new,
                &old,
                TrayUpdate::Progress(4),
                TrayUpdate::Progress(3)
            ));
        }
    }

    #[test]
    fn stage_changes_and_unchanged_percents_are_not_progress_only() {
        let stages = [
            (TrayUpdate::Idle, TrayUpdate::Checking),
            (TrayUpdate::Checking, TrayUpdate::Progress(0)),
            (TrayUpdate::Progress(100), TrayUpdate::Preparing),
            (TrayUpdate::Preparing, TrayUpdate::Idle),
            (TrayUpdate::Progress(5), TrayUpdate::Progress(5)),
        ];
        for (was, now) in stages {
            let old = built(was, |s| s);
            let new = built(now, |s| s);

            assert!(!progress_only(&old, &new, was, now), "{was:?} to {now:?}");
        }
    }

    #[test]
    fn a_percent_step_together_with_another_change_is_not_progress_only() {
        let _english = English;
        let (was, now) = (TrayUpdate::Progress(3), TrayUpdate::Progress(4));
        let old = built(was, |s| TrayState {
            running: on(&["a"]),
            ..s
        });

        let others: Vec<(&str, Vec<TrayEntry>)> = vec![
            (
                "portal",
                built(now, |s| TrayState {
                    running: on(&["a"]),
                    portal_running: true,
                    ..s
                }),
            ),
            (
                "paused",
                built(now, |s| TrayState {
                    running: on(&["a"]),
                    rule: RuleState::Paused,
                    ..s
                }),
            ),
            (
                "app exit",
                built(now, |s| TrayState {
                    running: on(&["a"]),
                    app_exit: false,
                    ..s
                }),
            ),
            (
                "wallpaper starts",
                built(now, |s| TrayState {
                    running: on(&["a", "b"]),
                    ..s
                }),
            ),
        ];
        for (name, new) in &others {
            assert!(!progress_only(&old, new, was, now), "{name}");
        }

        // A closing rule shows only while no wallpaper runs and a theme can start.
        let open = built(was, |s| TrayState {
            startable_selected: true,
            ..s
        });
        let closed = built(now, |s| TrayState {
            startable_selected: true,
            rule: RuleState::Closed,
            ..s
        });
        assert_eq!(changes(&open, &closed), MenuChange::Relabel);
        assert!(!progress_only(&open, &closed, was, now), "closed");

        i18n::apply(
            Language::from_code("TR").expect("Turkish is one of the 25"),
            Source::Settings,
        );
        let turkish = built(now, |s| TrayState {
            running: on(&["a"]),
            ..s
        });
        assert!(!progress_only(&old, &turkish, was, now), "language");
    }

    #[test]
    fn an_update_relabel_never_rebuilds_the_menu() {
        let states = [
            TrayUpdate::Idle,
            TrayUpdate::Checking,
            TrayUpdate::Progress(7),
            TrayUpdate::Progress(45),
            TrayUpdate::Preparing,
        ];
        for running in [Vec::new(), on(&["a"])] {
            for from in states {
                for to in states {
                    let old = build(&TrayState {
                        running: running.clone(),
                        update: from,
                        ..state()
                    });
                    let new = build(&TrayState {
                        running: running.clone(),
                        update: to,
                        ..state()
                    });
                    let expected = if from == to {
                        MenuChange::Same
                    } else {
                        MenuChange::Relabel
                    };
                    assert_eq!(changes(&old, &new), expected, "{from:?} to {to:?}");
                }
            }
        }
    }

    #[test]
    fn check_for_updates_routes_to_a_manual_check() {
        for update in [TrayUpdate::Idle, TrayUpdate::Checking, TrayUpdate::Preparing] {
            assert_eq!(
                route(TrayAction::CheckForUpdates, &TrayState { update, ..state() }),
                TrayCommand::CheckForUpdates
            );
        }
    }

    #[test]
    fn the_update_labels_exist_in_every_language() {
        let _english = English;
        let keys = [
            "Launcher.UpdateText",
            "Launcher.UpdateText.Check",
            "Launcher.UpdateText.Done",
            "Launcher.UpdateText.Progress",
        ];
        for language in sucrose_core::language::ALL {
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("locales")
                .join(format!("launcher.{}.yml", language.code().to_lowercase()));
            let text = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{}: {error}", file.display()));
            for key in keys {
                let line = text
                    .lines()
                    .find(|line| line.starts_with(&format!("\"{key}\":")))
                    .unwrap_or_else(|| panic!("{} has no {key}", language.code()));
                assert!(!line.trim_end().ends_with("\"\""), "{} {key} is empty", language.code());
            }
            let progress = text
                .lines()
                .find(|line| line.starts_with("\"Launcher.UpdateText.Progress\":"))
                .expect("checked above");
            assert!(
                progress.contains("{0}"),
                "{} keeps its {{0}}: {progress}",
                language.code()
            );

            i18n::apply(language, Source::Default);
            for key in keys {
                assert_ne!(tr(key), key, "{} resolves {key}", language.code());
            }
            let (label, _) = update_item(TrayUpdate::Progress(45));
            assert!(
                label.contains("45%") && !label.contains("{0}"),
                "{}: {label}",
                language.code()
            );
        }
    }

    #[test]
    fn a_running_wallpaper_gives_open_close_reload_settings_report_and_the_exit_item_in_order() {
        let menu = build(&TrayState {
            running: on(&["\\\\.\\DISPLAY1"]),
            ..state()
        });

        assert_eq!(
            shape(&menu),
            vec![
                Some((TrayAction::Open, "Open Sucrose".to_owned(), true)),
                None,
                Some((TrayAction::CloseWallpapers, "Close Wallpaper".to_owned(), true)),
                Some((TrayAction::ReloadWallpapers, "Reload Wallpaper".to_owned(), true)),
                None,
                Some((TrayAction::Settings, "Settings".to_owned(), true)),
                None, // the Report Issue submenu
                Some((TrayAction::CheckForUpdates, "Check for Updates".to_owned(), true)),
                None,
                Some((TrayAction::Exit, "Close Applications".to_owned(), true)),
            ]
        );
    }

    #[test]
    fn the_plural_labels_replace_the_singular_ones_only_while_more_than_one_monitor_runs_a_wallpaper() {
        let one = build(&TrayState {
            running: on(&["a"]),
            ..state()
        });
        let two = build(&TrayState {
            running: on(&["a", "b"]),
            ..state()
        });

        assert!(texts(&one).contains(&"Close Wallpaper".to_owned()));
        assert!(texts(&one).contains(&"Reload Wallpaper".to_owned()));
        assert!(texts(&two).contains(&"Close All Wallpapers".to_owned()));
        assert!(texts(&two).contains(&"Reload All Wallpapers".to_owned()));
        assert!(!texts(&two).contains(&"Close Wallpaper".to_owned()));
        // The actions are the same: only the words change.
        assert_eq!(actions(&one), actions(&two));
    }

    #[test]
    fn with_no_wallpaper_and_a_startable_theme_the_menu_offers_open_wallpaper_instead_of_close_and_reload() {
        let menu = build(&TrayState {
            startable_selected: true,
            ..state()
        });

        assert_eq!(
            actions(&menu),
            vec![
                TrayAction::Open,
                TrayAction::OpenWallpaper,
                TrayAction::Settings,
                TrayAction::CreateLogFile,
                TrayAction::ReportIssue,
                TrayAction::CheckForUpdates,
                TrayAction::Exit
            ]
        );
        assert_eq!(texts(&menu)[1], "Open Wallpaper");
        assert!(enabled(&menu, TrayAction::OpenWallpaper));
    }

    #[test]
    fn with_nothing_running_and_nothing_to_start_the_menu_holds_only_open_settings_report_and_exit() {
        let menu = build(&state());

        assert_eq!(
            shape(&menu),
            vec![
                Some((TrayAction::Open, "Open Sucrose".to_owned(), true)),
                None,
                Some((TrayAction::Settings, "Settings".to_owned(), true)),
                None, // the Report Issue submenu
                Some((TrayAction::CheckForUpdates, "Check for Updates".to_owned(), true)),
                None,
                Some((TrayAction::Exit, "Close Applications".to_owned(), true)),
            ]
        );
    }

    #[test]
    fn a_running_wallpaper_hides_open_wallpaper_even_when_a_theme_could_start() {
        let menu = build(&TrayState {
            running: on(&["a"]),
            startable_selected: true,
            ..state()
        });

        assert!(!actions(&menu).contains(&TrayAction::OpenWallpaper));
    }

    #[test]
    fn a_pausing_rule_keeps_close_and_reload_visible_disabled_with_the_paused_suffix() {
        let paused = build(&TrayState {
            running: on(&["a"]),
            rule: RuleState::Paused,
            ..state()
        });

        assert!(!enabled(&paused, TrayAction::CloseWallpapers));
        assert!(!enabled(&paused, TrayAction::ReloadWallpapers));
        assert!(texts(&paused).contains(&"Close Wallpaper (Paused)".to_owned()));
        assert!(texts(&paused).contains(&"Reload Wallpaper (Paused)".to_owned()));
        // Open Sucrose and Settings do not depend on the rule.
        assert!(enabled(&paused, TrayAction::Open));
        assert!(enabled(&paused, TrayAction::Settings));
    }

    #[test]
    fn when_the_rule_lets_go_close_and_reload_come_back_enabled_without_the_suffix() {
        let paused = build(&TrayState {
            running: on(&["a", "b"]),
            rule: RuleState::Paused,
            ..state()
        });
        let free = build(&TrayState {
            running: on(&["a", "b"]),
            ..state()
        });

        assert!(texts(&paused).contains(&"Close All Wallpapers (Paused)".to_owned()));
        assert!(enabled(&free, TrayAction::CloseWallpapers));
        assert!(enabled(&free, TrayAction::ReloadWallpapers));
        assert!(texts(&free).iter().all(|text| !text.contains("Paused")));
        // Only text and flags changed: the menu is relabelled in place.
        assert_eq!(changes(&paused, &free), MenuChange::Relabel);
    }

    #[test]
    fn a_closing_rule_turns_open_wallpaper_into_a_disabled_open_wallpaper_closed() {
        let menu = build(&TrayState {
            rule: RuleState::Closed,
            startable_selected: true,
            ..state()
        });

        assert!(texts(&menu).contains(&"Open Wallpaper (Closed)".to_owned()));
        assert!(!enabled(&menu, TrayAction::OpenWallpaper));
    }

    #[test]
    fn a_closing_rule_with_no_theme_to_start_adds_nothing() {
        let menu = build(&TrayState {
            rule: RuleState::Closed,
            ..state()
        });

        assert_eq!(build(&state()), menu);
    }

    #[test]
    fn open_sucrose_and_settings_are_disabled_while_the_portal_runs_and_enabled_when_it_is_gone() {
        let open = build(&TrayState {
            portal_running: true,
            ..state()
        });
        let gone = build(&state());

        assert!(!enabled(&open, TrayAction::Open));
        assert!(!enabled(&open, TrayAction::Settings));
        assert!(enabled(&open, TrayAction::ReportIssue));
        assert!(enabled(&open, TrayAction::Exit));
        assert!(enabled(&gone, TrayAction::Open));
        assert!(enabled(&gone, TrayAction::Settings));
        assert_eq!(changes(&open, &gone), MenuChange::Relabel);
    }

    #[test]
    fn the_exit_item_says_close_applications_or_exit_by_app_exit() {
        let closes = build(&state());
        let exits = build(&TrayState {
            app_exit: false,
            ..state()
        });

        assert_eq!(texts(&closes).last().map(String::as_str), Some("Close Applications"));
        assert_eq!(texts(&exits).last().map(String::as_str), Some("Exit"));
        assert_eq!(changes(&closes, &exits), MenuChange::Relabel);
    }

    #[test]
    fn a_wallpaper_that_starts_or_stops_changes_the_structure() {
        let none = build(&state());
        let one = build(&TrayState {
            running: on(&["a"]),
            ..state()
        });

        assert_eq!(changes(&none, &one), MenuChange::Rebuild);
        assert_eq!(changes(&one, &none), MenuChange::Rebuild);
        assert_eq!(changes(&one, &one), MenuChange::Same);
    }

    #[test]
    fn a_language_change_relabels_every_item_and_keeps_the_structure() {
        let _english = English;
        let wallpaper = TrayState {
            running: on(&["a"]),
            ..state()
        };
        let before = build(&wallpaper);

        i18n::apply(
            Language::from_code("TR").expect("Turkish is one of the 25"),
            Source::Settings,
        );
        let after = build(&wallpaper);

        assert_eq!(changes(&before, &after), MenuChange::Relabel);
        let (old, new) = (texts(&before), texts(&after));
        assert_eq!(old.len(), new.len());
        assert!(
            old.iter().zip(&new).all(|(english, turkish)| english != turkish),
            "{old:?} {new:?}"
        );
    }

    #[test]
    fn report_issue_is_a_submenu_with_create_log_file_and_report_an_issue() {
        for portal_running in [false, true] {
            let menu = build(&TrayState {
                portal_running,
                ..state()
            });

            let entry = menu
                .iter()
                .find(|entry| matches!(entry, TrayEntry::Submenu { text, .. } if text == "Report Issue"))
                .expect("Report Issue is a submenu of the menu");
            assert!(
                matches!(entry, TrayEntry::Submenu { enabled: true, .. }),
                "enabled always"
            );
            assert_eq!(
                submenu_rows(entry),
                vec![
                    (TrayAction::CreateLogFile, "Create Log File".to_owned(), true),
                    (TrayAction::ReportIssue, "Report an Issue".to_owned(), true),
                ],
                "two items in that order"
            );
        }
    }

    #[test]
    fn create_log_file_names_the_bundle_like_the_legacy_tray() {
        let command = route(TrayAction::CreateLogFile, &state());
        let stamp = sucrose_platform::LocalStamp {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        };

        assert_eq!(command, TrayCommand::CreateLogFile);
        assert_eq!(
            crate::logs::default_bundle_name(stamp),
            "sucrose_log_20260102_030405.zip",
            "sucrose_log_yyyyMMdd_HHmmss.zip"
        );
    }

    #[test]
    fn report_issue_opens_the_fixed_https_issue_address() {
        let command = route(TrayAction::ReportIssue, &state());

        assert_eq!(
            command,
            TrayCommand::OpenUrl("https://github.com/Taiizor/Sucrose/issues/new/choose")
        );
        assert!(sucrose_platform::is_https_url(REPORT_ISSUE_URL));
    }

    #[test]
    fn settings_opens_the_portal_at_general() {
        assert_eq!(
            route(TrayAction::Settings, &state()),
            TrayCommand::OpenPortal(PortalPage::General)
        );
    }

    #[test]
    fn close_and_reload_name_every_running_monitor() {
        let two = TrayState {
            running: on(&["\\\\.\\DISPLAY1", "\\\\.\\DISPLAY9"]),
            ..state()
        };
        let names = vec!["\\\\.\\DISPLAY1".to_owned(), "\\\\.\\DISPLAY9".to_owned()];

        assert_eq!(
            route(TrayAction::CloseWallpapers, &two),
            TrayCommand::Close(names.clone())
        );
        assert_eq!(route(TrayAction::ReloadWallpapers, &two), TrayCommand::Reload(names));
        assert_eq!(
            route(TrayAction::CloseWallpapers, &state()),
            TrayCommand::Close(Vec::new())
        );
    }

    #[test]
    fn customize_is_absent_while_no_running_theme_has_properties() {
        let none = build(&TrayState {
            running: on(&["a", "b"]),
            ..state()
        });

        assert!(customize_of(&none).is_none());
        assert!(
            actions(&none)
                .iter()
                .all(|action| !matches!(action, TrayAction::Customize(_)))
        );
    }

    #[test]
    fn one_running_theme_with_properties_gives_a_direct_customize_item_between_reload_and_the_separator() {
        let menu = build(&TrayState {
            running: playing(on(&["a"]), &[("rain", "Rain", true)]),
            ..state()
        });

        assert_eq!(
            shape(&menu),
            vec![
                Some((TrayAction::Open, "Open Sucrose".to_owned(), true)),
                None,
                Some((TrayAction::CloseWallpapers, "Close Wallpaper".to_owned(), true)),
                Some((TrayAction::ReloadWallpapers, "Reload Wallpaper".to_owned(), true)),
                Some((TrayAction::Customize(0), "Customize Wallpaper".to_owned(), true)),
                None,
                Some((TrayAction::Settings, "Settings".to_owned(), true)),
                None, // the Report Issue submenu
                Some((TrayAction::CheckForUpdates, "Check for Updates".to_owned(), true)),
                None,
                Some((TrayAction::Exit, "Close Applications".to_owned(), true)),
            ]
        );
    }

    #[test]
    fn two_monitors_that_play_one_theme_are_one_theme_and_give_the_direct_item() {
        let menu = build(&TrayState {
            running: playing(on(&["a", "b"]), &[("rain", "Rain", true), ("rain", "Rain", true)]),
            ..state()
        });

        assert!(matches!(
            customize_of(&menu),
            Some(TrayEntry::Item {
                action: TrayAction::Customize(0),
                ..
            })
        ));
    }

    #[test]
    fn several_running_themes_give_a_submenu_with_one_monitor_entry_each() {
        let menu = build(&TrayState {
            running: playing(on(&["a", "b"]), &[("rain", "Rain", true), ("snow", "Snow", true)]),
            ..state()
        });

        let entry = customize_of(&menu).expect("Customize is in the menu");
        assert!(matches!(
            entry,
            TrayEntry::Submenu { text, enabled: true, .. } if text == "Customize Wallpaper"
        ));
        assert_eq!(
            submenu_rows(entry),
            vec![
                (TrayAction::Customize(0), "Monitor 1: Rain".to_owned(), true),
                (TrayAction::Customize(1), "Monitor 2: Snow".to_owned(), true),
            ]
        );
        assert_eq!(
            actions(&menu),
            vec![
                TrayAction::Open,
                TrayAction::CloseWallpapers,
                TrayAction::ReloadWallpapers,
                TrayAction::Customize(0),
                TrayAction::Customize(1),
                TrayAction::Settings,
                TrayAction::CreateLogFile,
                TrayAction::ReportIssue,
                TrayAction::CheckForUpdates,
                TrayAction::Exit
            ],
            "the log names every entry of the submenu"
        );
    }

    #[test]
    fn the_submenu_entries_follow_the_monitor_numbers_and_name_the_number_the_monitor_shows() {
        let mut running = playing(on(&["a", "b"]), &[("rain", "Rain", true), ("snow", "Snow", true)]);
        // DISPLAY9 is listed first by the service but shows 9; DISPLAY1 shows 1.
        running[0].number = 9;
        running[1].number = 1;
        let menu = build(&TrayState { running, ..state() });

        let rows = submenu_rows(customize_of(&menu).expect("Customize is in the menu"));
        assert_eq!(rows[0].1, "Monitor 1: Snow");
        assert_eq!(rows[1].1, "Monitor 9: Rain");
    }

    #[test]
    fn the_entry_of_a_theme_without_properties_is_disabled_and_the_others_stay_enabled() {
        let menu = build(&TrayState {
            running: playing(
                on(&["a", "b", "c"]),
                &[("rain", "Rain", true), ("web", "Web", false), ("snow", "Snow", true)],
            ),
            ..state()
        });

        let rows = submenu_rows(customize_of(&menu).expect("Customize is in the menu"));
        assert_eq!(
            rows.iter().map(|(_, _, enabled)| *enabled).collect::<Vec<_>>(),
            [true, false, true]
        );
    }

    #[test]
    fn with_several_themes_none_of_them_customizable_there_is_no_customize_item() {
        let menu = build(&TrayState {
            running: playing(on(&["a", "b"]), &[("web", "Web", false), ("page", "Page", false)]),
            ..state()
        });

        assert!(customize_of(&menu).is_none());
    }

    #[test]
    fn a_title_is_cut_at_32_characters_by_characters_with_an_ellipsis_and_stays_one_line() {
        let long = "Ü".repeat(40);
        let exact = "x".repeat(32);

        let cut = shown_title(&long);
        assert_eq!(cut.chars().count(), 32);
        assert!(cut.ends_with('…') && cut.starts_with("ÜÜÜ"));
        assert_eq!(shown_title(&exact), exact, "32 characters fit");
        assert_eq!(shown_title(&format!("{exact}y")).chars().count(), 32, "33 do not");
        assert_eq!(shown_title("Line\none\ttab"), "Line one tab");
        assert_eq!(
            shown_title("Rock & Roll"),
            "Rock && Roll",
            "an ampersand is drawn, not a mnemonic"
        );
        // In the menu: the entry shows the cut title.
        let menu = build(&TrayState {
            running: playing(on(&["a", "b"]), &[("rain", &long, true), ("snow", "Snow", true)]),
            ..state()
        });
        let rows = submenu_rows(customize_of(&menu).expect("Customize is in the menu"));
        assert_eq!(rows[0].1, format!("Monitor 1: {cut}"));
    }

    #[test]
    fn a_pausing_rule_keeps_customize_visible_disabled_with_the_paused_suffix() {
        let direct = build(&TrayState {
            running: playing(on(&["a"]), &[("rain", "Rain", true)]),
            rule: RuleState::Paused,
            ..state()
        });
        let several = build(&TrayState {
            running: playing(on(&["a", "b"]), &[("rain", "Rain", true), ("snow", "Snow", true)]),
            rule: RuleState::Paused,
            ..state()
        });

        assert!(texts(&direct).contains(&"Customize Wallpaper (Paused)".to_owned()));
        assert!(!enabled(&direct, TrayAction::Customize(0)));
        assert!(matches!(
            customize_of(&several),
            Some(TrayEntry::Submenu { text, enabled: false, .. }) if text == "Customize Wallpaper (Paused)"
        ));
        let rows = submenu_rows(customize_of(&several).expect("Customize is in the menu"));
        assert!(rows.iter().all(|(_, _, enabled)| !enabled));
    }

    #[test]
    fn a_theme_that_starts_or_stops_changes_the_structure_and_a_pause_only_relabels() {
        let none = build(&TrayState {
            running: on(&["a"]),
            ..state()
        });
        let one = TrayState {
            running: playing(on(&["a"]), &[("rain", "Rain", true)]),
            ..state()
        };
        let paused = TrayState {
            rule: RuleState::Paused,
            ..one.clone()
        };
        let two = TrayState {
            running: playing(on(&["a", "b"]), &[("rain", "Rain", true), ("snow", "Snow", true)]),
            ..state()
        };

        assert_eq!(changes(&none, &build(&one)), MenuChange::Rebuild);
        assert_eq!(changes(&build(&one), &build(&paused)), MenuChange::Relabel);
        assert_eq!(
            changes(&build(&one), &build(&two)),
            MenuChange::Rebuild,
            "a direct item becomes a submenu"
        );
        assert_eq!(changes(&build(&two), &build(&two)), MenuChange::Same);
    }

    #[test]
    fn customize_routes_to_the_monitor_of_its_slot_and_to_nothing_for_a_slot_that_is_gone_or_cannot_be_customized() {
        let running = playing(
            on(&["\\\\.\\DISPLAY1", "\\\\.\\DISPLAY9"]),
            &[("rain", "Rain", true), ("web", "Web", false)],
        );
        let two = TrayState { running, ..state() };

        assert_eq!(
            route(TrayAction::Customize(0), &two),
            TrayCommand::Customize(Some("\\\\.\\DISPLAY1".to_owned()))
        );
        assert_eq!(customize_target(&two, 1), None, "a theme without properties");
        assert_eq!(customize_target(&two, 7), None, "no such slot");
        let paused = TrayState {
            rule: RuleState::Paused,
            ..two
        };
        assert_eq!(route(TrayAction::Customize(0), &paused), TrayCommand::Customize(None));
    }

    #[test]
    fn the_customize_texts_follow_the_language() {
        let _english = English;
        let running = TrayState {
            running: playing(on(&["a", "b"]), &[("rain", "Rain", true), ("snow", "Snow", true)]),
            ..state()
        };
        let before = build(&running);

        i18n::apply(
            Language::from_code("TR").expect("Turkish is one of the 25"),
            Source::Settings,
        );
        let after = build(&running);

        assert_eq!(changes(&before, &after), MenuChange::Relabel);
        let (TrayEntry::Submenu { text: old, .. }, TrayEntry::Submenu { text: new, .. }) = (
            customize_of(&before).expect("Customize"),
            customize_of(&after).expect("Customize"),
        ) else {
            panic!("both menus have the submenu");
        };
        assert_eq!(old, "Customize Wallpaper");
        assert_ne!(old, new);
    }

    #[test]
    fn change_wallpaper_appears_only_while_cycling_can_change_and_is_disabled_while_paused() {
        let running = TrayState {
            running: on(&["a"]),
            ..state()
        };
        // Cycling off, or nothing to change to: no item at all.
        assert!(!actions(&build(&running)).contains(&TrayAction::ChangeWallpaper));

        let on = TrayState {
            can_change: true,
            ..running.clone()
        };
        let menu = build(&on);
        // After Reload Wallpaper, before the rest.
        let order = actions(&menu);
        let reload = order.iter().position(|action| *action == TrayAction::ReloadWallpapers);
        let change = order.iter().position(|action| *action == TrayAction::ChangeWallpaper);
        assert_eq!(change, reload.map(|index| index + 1));
        assert!(enabled(&menu, TrayAction::ChangeWallpaper));
        assert!(texts(&menu).contains(&"Change Wallpaper".to_owned()));

        // A pausing or closing rule: the legacy suffix and the item cannot be chosen.
        let paused = build(&TrayState {
            rule: RuleState::Paused,
            ..on.clone()
        });
        assert!(!enabled(&paused, TrayAction::ChangeWallpaper));
        assert!(texts(&paused).contains(&"Change Wallpaper (Paused)".to_owned()));
        assert_eq!(changes(&menu, &paused), MenuChange::Relabel);

        // No wallpaper runs (nothing to change, or a rule closed it): the item is not offered.
        let idle = build(&TrayState {
            can_change: true,
            startable_selected: true,
            ..state()
        });
        assert!(!actions(&idle).contains(&TrayAction::ChangeWallpaper));

        assert_eq!(route(TrayAction::ChangeWallpaper, &on), TrayCommand::ChangeWallpaper);
    }

    #[test]
    fn change_wallpaper_follows_the_monitor_type() {
        let names = |items: &[&str]| items.iter().map(|item| (*item).to_owned()).collect::<Vec<_>>();
        // Per display, two monitors, the target (M2) shows c; M3 is not a monitor that plays.
        let mut input = CycleInput {
            themes: names(&["a", "b", "c"]),
            exclusion: Vec::new(),
            mode: TransitionCycleType::Sequential,
            scope: CycleMonitorType::Own,
            display_type: DisplayScreenType::PerDisplay,
            selected: "c".to_owned(),
            monitors: vec![("M1".to_owned(), "a".to_owned()), ("M2".to_owned(), "c".to_owned())],
            target: "M2".to_owned(),
        };
        for scope in [CycleMonitorType::Own, CycleMonitorType::Same, CycleMonitorType::Target] {
            input.scope = scope;
            assert!(can_change(true, &input), "{scope:?}");
            assert!(!can_change(false, &input), "cycling off, {scope:?}");
        }
        // The target monitor plays nothing: Target has nothing to change, Own and Same still do.
        input.target = "M3".to_owned();
        input.scope = CycleMonitorType::Target;
        assert!(!can_change(true, &input));
        input.scope = CycleMonitorType::Own;
        assert!(can_change(true, &input));
        input.scope = CycleMonitorType::Same;
        assert!(
            can_change(true, &input),
            "the first monitor leads when the target plays nothing"
        );
        // Every other theme is excluded: no scope has a theme to change to.
        input.exclusion = names(&["a", "b"]);
        input.target = "M2".to_owned();
        input.monitors = vec![("M2".to_owned(), "c".to_owned())];
        for scope in [CycleMonitorType::Own, CycleMonitorType::Same, CycleMonitorType::Target] {
            input.scope = scope;
            assert!(!can_change(true, &input), "{scope:?}");
        }
    }

    #[test]
    fn open_wallpaper_open_and_exit_route_as_they_did() {
        assert_eq!(route(TrayAction::OpenWallpaper, &state()), TrayCommand::OpenWallpaper);
        assert_eq!(route(TrayAction::Open, &state()), TrayCommand::Open);
        assert_eq!(route(TrayAction::Exit, &state()), TrayCommand::Exit);
    }
}

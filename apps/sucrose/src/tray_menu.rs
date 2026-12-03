//! The tray menu as a pure function of the service's state (TRAY-02, D-33): which items exist, what they say and which are
//! enabled, and what choosing one means. The platform draws the entries (`Tray::apply`); the service runs the commands. Nothing
//! here touches the OS, so every rule of the UI-SPEC "Tray menu" table is tested without a process.

use sucrose_ipc::portal::PortalPage;
pub use sucrose_ipc::portal::RuleState;
use sucrose_platform::{TrayAction, TrayEntry};

use crate::i18n::tr;

/// The address Report Issue opens: the legacy Report box's "Report an Issue" target, the same one the Portal's Help uses.
pub const REPORT_ISSUE_URL: &str = "https://github.com/Taiizor/Sucrose/issues/new/choose";

/// One wallpaper that runs now: the monitor whose renderer plays it. Two monitors with the same theme are two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningWallpaper {
    /// The device name of the monitor, as the fleet knows it.
    pub monitor_id: String,
}

/// What the menu is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    /// The monitors that run a wallpaper now (no renderer a rule closed).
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
}

/// What a state change does to the menu that is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuChange {
    /// The same entries: nothing to do.
    Same,
    /// Only texts or enabled flags differ: the items change in place.
    Relabel,
    /// The sequence of items or separators differs: the menu is built again.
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
    /// Open the wallpaper again: the stored placement after a tray Close, otherwise the selected theme.
    OpenWallpaper,
    /// Open this address in the default browser (always an https address built into the binary).
    OpenUrl(&'static str),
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
/// monitor, D-33) or Open Wallpaper while none runs and a theme can start; Settings and Report Issue; the exit item.
/// Customize, Change Wallpaper and Check for Updates come with their own rounds.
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
    entries.push(item(TrayAction::ReportIssue, tr("Launcher.ReportText"), true));
    entries.push(TrayEntry::Separator);
    entries.push(item(
        TrayAction::Exit,
        tr(crate::lifecycle::exit_key(state.app_exit)),
        true,
    ));
    entries
}

/// The action of every item of `entries` in menu order (separators left out): what the log lines name.
pub fn actions(entries: &[TrayEntry]) -> Vec<TrayAction> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            TrayEntry::Item { action, .. } => Some(*action),
            TrayEntry::Separator => None,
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
        TrayAction::OpenWallpaper => TrayCommand::OpenWallpaper,
        TrayAction::ReportIssue => TrayCommand::OpenUrl(REPORT_ISSUE_URL),
        TrayAction::Exit => TrayCommand::Exit,
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::language::{ENGLISH, Language, Source};

    use super::*;
    use crate::i18n;

    fn on(monitors: &[&str]) -> Vec<RunningWallpaper> {
        monitors
            .iter()
            .map(|monitor| RunningWallpaper {
                monitor_id: (*monitor).to_owned(),
            })
            .collect()
    }

    fn state() -> TrayState {
        TrayState {
            running: Vec::new(),
            rule: RuleState::None,
            portal_running: false,
            startable_selected: false,
            app_exit: true,
        }
    }

    /// The action, text and enabled flag of each item, `None` for a separator.
    fn shape(entries: &[TrayEntry]) -> Vec<Option<(TrayAction, String, bool)>> {
        entries
            .iter()
            .map(|entry| match entry {
                TrayEntry::Item { action, text, enabled } => Some((*action, text.clone(), *enabled)),
                TrayEntry::Separator => None,
            })
            .collect()
    }

    fn texts(entries: &[TrayEntry]) -> Vec<String> {
        shape(entries).into_iter().flatten().map(|(_, text, _)| text).collect()
    }

    fn enabled(entries: &[TrayEntry], wanted: TrayAction) -> bool {
        shape(entries)
            .into_iter()
            .flatten()
            .find(|(action, ..)| *action == wanted)
            .map(|(_, _, enabled)| enabled)
            .expect("the item is in the menu")
    }

    /// Puts the language of the test thread back to English when the test ends, even by a panic.
    struct English;

    impl Drop for English {
        fn drop(&mut self) {
            i18n::apply(ENGLISH, Source::Default);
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
                Some((TrayAction::ReportIssue, "Report Issue".to_owned(), true)),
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
    fn two_monitors_that_play_the_same_theme_count_as_two() {
        // The state names monitors, not themes: the plural follows the number of monitors that run a wallpaper.
        let menu = build(&TrayState {
            running: on(&["a", "b"]),
            ..state()
        });

        assert!(texts(&menu).contains(&"Close All Wallpapers".to_owned()));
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
                TrayAction::ReportIssue,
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
                Some((TrayAction::ReportIssue, "Report Issue".to_owned(), true)),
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
    fn open_wallpaper_open_and_exit_route_as_they_did() {
        assert_eq!(route(TrayAction::OpenWallpaper, &state()), TrayCommand::OpenWallpaper);
        assert_eq!(route(TrayAction::Open, &state()), TrayCommand::Open);
        assert_eq!(route(TrayAction::Exit, &state()), TrayCommand::Exit);
    }
}

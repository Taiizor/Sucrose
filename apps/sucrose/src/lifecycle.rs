//! When the service starts a Portal and when it ends by itself (D-12, D-13). Both rules are pure functions of facts the
//! service already holds, so they are tested without a process.

use std::path::Path;

/// What the service does at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartActions {
    /// The selected theme exists, so the wallpaper starts (when its gate accepts it).
    pub start_wallpaper: bool,
    /// The service opens the Portal.
    pub open_portal: bool,
}

/// The legacy Launcher rule (D-12): a selected theme that exists starts the wallpaper, and also opens the Portal when
/// the tray is hidden (the user would have no other way in); with nothing selected the Portal opens. A service started
/// with `--no-portal` (`open_portal_flag` false) never opens one.
pub fn start_actions(selected_exists: bool, tray_visible: bool, open_portal_flag: bool) -> StartActions {
    StartActions {
        start_wallpaper: selected_exists,
        open_portal: open_portal_flag && (!selected_exists || !tray_visible),
    }
}

/// The service exit rule (D-13): with the tray hidden, no wallpaper wanted and no Portal connected nothing needs the
/// service; with the tray visible it stays until Exit.
pub fn should_exit(tray_visible: bool, wallpaper_wanted: bool, portal_connected: bool) -> bool {
    !tray_visible && !wallpaper_wanted && !portal_connected
}

/// What Close Applications still waits for (TRAY-05): the renderers to end and the Portal to be gone. Pure, so the order
/// of the two is tested without a process.
///
/// The Portal is gone when its process has ended, not when its connection has: a Portal ends its connection the moment it reads
/// the Close, before its window has quit (debug session update-window-outlives-close). While the service watches the Portal's
/// process ([`Closing::watch_portal`]) only the end of that process, or the close grace, completes the Portal's part; where it
/// cannot watch it, the end of the connection does, as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closing {
    /// Every renderer has ended (or was killed after the grace).
    pub renderers_done: bool,
    /// The Portal is gone: its process ended, it was ended, or it was never there.
    pub portal_done: bool,
    /// The end of the Portal's process is watched, so the end of its connection does not count.
    portal_watched: bool,
    /// The Portal's connection has ended.
    portal_disconnected: bool,
}

impl Closing {
    /// Starts closing `renderers` running renderers and, when `portal` is true, one registered Portal.
    pub fn new(renderers: usize, portal: bool) -> Self {
        Self {
            renderers_done: renderers == 0,
            portal_done: !portal,
            portal_watched: false,
            portal_disconnected: false,
        }
    }

    /// The shutdown worker reported every renderer ended.
    pub fn renderers_ended(&mut self) {
        self.renderers_done = true;
    }

    /// The service watches the Portal's process from now on: the end of its connection no longer completes the Portal's part.
    pub fn watch_portal(&mut self) {
        self.portal_watched = true;
    }

    /// The Portal's connection ended. That is the Portal gone only while its process is not watched.
    pub fn portal_disconnected(&mut self) {
        self.portal_disconnected = true;
        if !self.portal_watched {
            self.portal_done = true;
        }
    }

    /// The Portal's process cannot be watched after all (the OS cannot wait for a process): its connection decides again, and one
    /// that has already ended completes the Portal's part now.
    pub fn portal_unwatched(&mut self) {
        self.portal_watched = false;
        if self.portal_disconnected {
            self.portal_done = true;
        }
    }

    /// The Portal is gone: its process ended, it was ended after the grace, or it is not ours to wait for.
    pub fn portal_gone(&mut self) {
        self.portal_done = true;
    }

    /// Whether the service may exit.
    pub fn done(&self) -> bool {
        self.renderers_done && self.portal_done
    }
}

/// Whether the process that holds the Portal's pid is the Portal executable next to this one (T-03-37). `running` is
/// the executable path the OS reports for it, `sibling` the path the service starts the Portal from. Anything else
/// is not ours to end.
pub fn is_sibling_portal(running: Option<&Path>, sibling: &Path) -> bool {
    running.is_some_and(|running| same_path(running, sibling))
}

/// Whether two paths name the same file by their text: component by component, and on Windows without regard to
/// ASCII case (its file names are case-insensitive). A difference in non-ASCII case reads as another file, which only
/// ever leaves a process alone.
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        let mut a = a.components();
        let mut b = b.components();
        loop {
            match (a.next(), b.next()) {
                (None, None) => return true,
                (Some(x), Some(y)) => {
                    if !x
                        .as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&y.as_os_str().to_string_lossy())
                    {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    } else {
        a == b
    }
}

/// The key of the text of the exit item of the tray menu for the current AppExit value (D-14): with AppExit on it closes every
/// Sucrose application, with it off it removes only the tray. The text itself comes from the service's locale set.
pub fn exit_key(app_exit: bool) -> &'static str {
    if app_exit {
        "Launcher.CloseText"
    } else {
        "Launcher.ExitText"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_item_is_named_by_app_exit() {
        assert_eq!(exit_key(true), "Launcher.CloseText");
        assert_eq!(exit_key(false), "Launcher.ExitText");
        assert_eq!(crate::i18n::english(exit_key(true)), "Close Applications");
        assert_eq!(crate::i18n::english(exit_key(false)), "Exit");
    }

    fn actions(selected: bool, tray: bool, flag: bool) -> (bool, bool) {
        let actions = start_actions(selected, tray, flag);
        (actions.start_wallpaper, actions.open_portal)
    }

    #[test]
    fn a_selected_theme_with_the_tray_visible_starts_the_wallpaper_only() {
        assert_eq!(actions(true, true, true), (true, false));
    }

    #[test]
    fn a_selected_theme_with_the_tray_hidden_starts_the_wallpaper_and_the_portal() {
        assert_eq!(actions(true, false, true), (true, true));
    }

    #[test]
    fn nothing_selected_opens_the_portal_whatever_the_tray_does() {
        assert_eq!(actions(false, true, true), (false, true));
        assert_eq!(actions(false, false, true), (false, true));
    }

    #[test]
    fn without_the_flag_no_portal_opens_in_any_case() {
        for selected in [false, true] {
            for tray in [false, true] {
                assert!(!start_actions(selected, tray, false).open_portal, "{selected} {tray}");
            }
        }
        assert!(start_actions(true, true, false).start_wallpaper);
    }

    #[test]
    fn the_service_exits_when_nothing_needs_it() {
        assert!(should_exit(false, false, false));
    }

    #[test]
    fn any_one_reason_keeps_the_service_running() {
        assert!(!should_exit(true, false, false), "the tray is visible");
        assert!(!should_exit(false, true, false), "a wallpaper is wanted");
        assert!(!should_exit(false, false, true), "a Portal is connected");
        assert!(!should_exit(true, true, true));
    }

    #[test]
    fn closing_with_nothing_to_wait_for_is_done_at_once() {
        assert!(Closing::new(0, false).done());
    }

    #[test]
    fn closing_with_a_portal_is_done_only_after_the_portal_is_gone() {
        let mut closing = Closing::new(0, true);
        assert!(!closing.done());
        closing.portal_gone();
        assert!(closing.done());
    }

    #[test]
    fn a_portal_gone_before_close_was_sent_counts() {
        // The Portal left on its own between the choice and the Close: its end is all that is awaited.
        let mut closing = Closing::new(2, true);
        closing.portal_gone();
        assert!(!closing.done(), "the renderers are still closing");
        closing.renderers_ended();
        assert!(closing.done());
    }

    #[test]
    fn closing_with_renderers_and_a_portal_needs_both_in_either_order() {
        let mut renderers_first = Closing::new(2, true);
        renderers_first.renderers_ended();
        assert!(!renderers_first.done());
        renderers_first.portal_gone();
        assert!(renderers_first.done());

        let mut portal_first = Closing::new(2, true);
        portal_first.portal_gone();
        assert!(!portal_first.done());
        portal_first.renderers_ended();
        assert!(portal_first.done());
    }

    #[test]
    fn a_watched_portal_is_gone_when_its_process_ends_not_when_its_connection_does() {
        // The Portal ends its connection as soon as it reads the Close; its process can run on (the compact Update window did
        // for 10 s, debug session update-window-outlives-close).
        let mut closing = Closing::new(0, true);
        closing.watch_portal();
        closing.portal_disconnected();
        assert!(!closing.done(), "the connection ended, the process still runs");
        closing.portal_gone();
        assert!(closing.done(), "the process ended");
    }

    #[test]
    fn an_unwatched_portal_is_gone_with_its_connection() {
        // No watch (the thread could not start): the connection decides, as before.
        let mut closing = Closing::new(0, true);
        closing.portal_disconnected();
        assert!(closing.done());

        // A watch that turns out impossible after the connection ended: the Portal's part is complete at once.
        let mut closing = Closing::new(0, true);
        closing.watch_portal();
        closing.portal_disconnected();
        assert!(!closing.done());
        closing.portal_unwatched();
        assert!(closing.done());

        // ... and one that turns out impossible before: the connection's end completes it later.
        let mut closing = Closing::new(0, true);
        closing.watch_portal();
        closing.portal_unwatched();
        assert!(!closing.done(), "the connection is still open");
        closing.portal_disconnected();
        assert!(closing.done());
    }

    #[test]
    fn a_watched_portal_whose_process_ends_first_is_gone_before_its_connection_ends() {
        let mut closing = Closing::new(1, true);
        closing.watch_portal();
        closing.portal_gone();
        closing.renderers_ended();
        assert!(closing.done());
        // The connection's end that follows changes nothing.
        closing.portal_disconnected();
        assert!(closing.done());
    }

    #[test]
    fn closing_with_renderers_and_no_portal_waits_for_the_renderers() {
        let mut closing = Closing::new(1, false);
        assert!(!closing.done());
        closing.renderers_ended();
        assert!(closing.done());
    }

    #[test]
    fn only_the_sibling_portal_executable_may_be_ended() {
        use std::path::Path;
        let sibling = Path::new("C:/Sucrose/sucrose-portal.exe");
        assert!(is_sibling_portal(
            Some(Path::new("C:/Sucrose/sucrose-portal.exe")),
            sibling
        ));
        assert!(!is_sibling_portal(
            Some(Path::new("C:/Other/sucrose-portal.exe")),
            sibling
        ));
        assert!(!is_sibling_portal(Some(Path::new("C:/Sucrose/sucrose.exe")), sibling));
        assert!(!is_sibling_portal(
            Some(Path::new("C:/Sucrose/Sucrose.Portal.exe")),
            sibling
        ));
        assert!(
            !is_sibling_portal(None, sibling),
            "an executable the OS did not report is not trusted"
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_sibling_check_ignores_case_on_windows() {
        use std::path::Path;
        assert!(is_sibling_portal(
            Some(Path::new("c:\\sucrose\\SUCROSE-PORTAL.EXE")),
            Path::new("C:\\Sucrose\\sucrose-portal.exe")
        ));
    }
}

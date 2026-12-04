//! Hiding and showing the desktop icons (DESK-08): the state is read from the shell and never stored, and the toggle is
//! the shell's own command `WM_COMMAND 0x7402` sent to the `SHELLDLL_DefView` window, found on every call.
//!
//! The decisions are pure functions over a [`ShellSnapshot`] (the recorded trees of the layout tests) and the toggle
//! itself runs against the small [`IconShell`] trait, so the tests prove it against a fake tree and a fake command
//! sink: nothing in this file's tests touches the desktop.

use std::{thread, time::Duration};

use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    UI::{
        Shell::{SHELLSTATEA, SHGetSetSettings, SSF_HIDEICONS},
        WindowsAndMessaging::{SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COMMAND},
    },
};

use super::surface::IconWindows;
use crate::{
    PlatformError,
    layout::{self, DEFVIEW_CLASS, DesktopLayout, ShellSnapshot, WORKERW_CLASS},
};

/// The `WM_COMMAND` identifier of the desktop's own "Show desktop icons" toggle. It flips the state, so it is sent only
/// when the state differs from the one asked for.
const TOGGLE_COMMAND: usize = 0x7402;

/// How long the shell may take to answer the command before the call gives up (it never waits on a hung explorer).
const SEND_TIMEOUT_MS: u32 = 2000;

/// How often the state is read again after the command, and how long to wait between the reads.
const READ_BACK_TRIES: u32 = 10;
const READ_BACK_PAUSE: Duration = Duration::from_millis(50);

/// The bit of `SHELLSTATE`'s first bit field that is `fHideIcons` (bit 12).
const HIDE_ICONS_BIT: i32 = 1 << 12;

/// Where the window that takes the toggle command sits in the shell's tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DefViewSite {
    /// The `SHELLDLL_DefView` child of Progman (the raised layout).
    Progman,
    /// The `SHELLDLL_DefView` child of the top-level window at this index of
    /// [`ShellSnapshot::top_level_with_defview`] (the classic layout).
    TopLevel(usize),
}

/// Why the toggle did not do its work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IconsError {
    /// The state of the icons could not be read.
    Unreadable,
    /// The shell's tree has no `SHELLDLL_DefView` to send the command to now.
    NoDefView,
    /// The command could not be delivered (the window went away or explorer did not answer).
    SendFailed,
    /// The command was delivered and the state did not become the asked one.
    NotTaken,
}

impl IconsError {
    fn text(self) -> &'static str {
        match self {
            Self::Unreadable => "the state of the desktop icons cannot be read",
            Self::NoDefView => "the shell has no desktop icon window now",
            Self::SendFailed => "the shell did not receive the command",
            Self::NotTaken => "the shell did not take the command",
        }
    }
}

/// Whether the toggle command has to be sent: only when the desktop is not in the asked state (the command flips it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IconsCommand {
    /// The state differs: send the command.
    Send,
    /// The desktop already is in the asked state: send nothing.
    Keep,
}

/// The decision of the toggle: `Send` only when `current_visible` and `wanted` differ.
pub(super) fn icons_command(current_visible: bool, wanted: bool) -> IconsCommand {
    if current_visible == wanted {
        IconsCommand::Keep
    } else {
        IconsCommand::Send
    }
}

/// Finds the window that holds the icons in `snapshot`: the `SHELLDLL_DefView` under Progman in the raised layout, the
/// one under the top-level `WorkerW` in the classic layout, nothing for a tree that is neither.
pub(super) fn find_defview(snapshot: &ShellSnapshot) -> Option<DefViewSite> {
    let holds_icons = |node: &layout::WindowNode| node.children.iter().any(|child| child.class == DEFVIEW_CLASS);
    match layout::classify(snapshot) {
        DesktopLayout::Raised => snapshot
            .progman
            .as_ref()
            .filter(|progman| holds_icons(progman))
            .map(|_| DefViewSite::Progman),
        DesktopLayout::Classic => snapshot
            .top_level_with_defview
            .iter()
            .position(|holder| holder.class == WORKERW_CLASS && holds_icons(holder))
            .map(DefViewSite::TopLevel),
        DesktopLayout::Unsupported => None,
    }
}

/// What a toggle does with the shell's tree as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TogglePlan {
    /// The desktop already is in the asked state: nothing is sent.
    Keep,
    /// Send the command to the window at this site.
    Send(DefViewSite),
}

/// The plan for asking `wanted` of a desktop that shows its icons (`current_visible`) in the tree `snapshot`. The
/// window is looked up in the snapshot it is given, never remembered, so an explorer that restarted between two toggles
/// is handled by handing in the new tree.
///
/// # Errors
/// [`IconsError::NoDefView`] when the state differs and the tree has no window to send to.
pub(super) fn toggle_plan(
    snapshot: &ShellSnapshot,
    current_visible: bool,
    wanted: bool,
) -> Result<TogglePlan, IconsError> {
    match icons_command(current_visible, wanted) {
        IconsCommand::Keep => Ok(TogglePlan::Keep),
        IconsCommand::Send => find_defview(snapshot)
            .map(TogglePlan::Send)
            .ok_or(IconsError::NoDefView),
    }
}

/// What the toggle needs of the shell; the real one is [`RealShell`], the tests use a fake.
pub(super) trait IconShell {
    /// Whether the icons are shown now.
    fn visible(&self) -> Option<bool>;
    /// The shell's window tree now.
    fn tree(&mut self) -> ShellSnapshot;
    /// Sends the toggle command to the window at `site` of the tree last returned; `false` when it was not delivered.
    fn send(&mut self, site: DefViewSite) -> bool;
    /// Waits a moment before the state is read again.
    fn pause(&mut self);
}

/// Brings the icons to `wanted` (`true` = shown) and returns the state read back. Reads the state and the tree
/// afresh on every call and sends the command at most once.
///
/// # Errors
/// An [`IconsError`] for a state that cannot be read, a tree without the icon window, an undelivered command or a state
/// that did not change.
pub(super) fn toggle(shell: &mut impl IconShell, wanted: bool) -> Result<bool, IconsError> {
    let current = shell.visible().ok_or(IconsError::Unreadable)?;
    let tree = shell.tree();
    let TogglePlan::Send(site) = toggle_plan(&tree, current, wanted)? else {
        return Ok(current);
    };
    if !shell.send(site) {
        return Err(IconsError::SendFailed);
    }
    for _ in 0..READ_BACK_TRIES {
        if shell.visible() == Some(wanted) {
            return Ok(wanted);
        }
        shell.pause();
    }
    Err(IconsError::NotTaken)
}

/// The real shell: the state from `SHGetSetSettings`, the tree and the command through the desktop's windows.
struct RealShell {
    windows: Option<IconWindows>,
}

impl IconShell for RealShell {
    fn visible(&self) -> Option<bool> {
        visible()
    }

    fn tree(&mut self) -> ShellSnapshot {
        let windows = IconWindows::capture();
        let snapshot = windows.snapshot.clone();
        self.windows = Some(windows);
        snapshot
    }

    fn send(&mut self, site: DefViewSite) -> bool {
        let Some(hwnd) = self.windows.as_ref().and_then(|windows| windows.defview(site)) else {
            return false;
        };
        // SAFETY: `hwnd` was just read from the shell's tree; a window that is gone makes the call fail, which is
        // reported. The command carries no pointer, and the timeout and ABORTIFHUNG keep a hung explorer from holding us.
        let answered = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_COMMAND,
                WPARAM(TOGGLE_COMMAND),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                SEND_TIMEOUT_MS,
                None,
            )
        };
        answered.0 != 0
    }

    fn pause(&mut self) {
        thread::sleep(READ_BACK_PAUSE);
    }
}

/// Whether the desktop icons are shown now, from the shell's own setting (`SSF_HIDEICONS`); read only.
pub(super) fn visible() -> Option<bool> {
    let mut state = SHELLSTATEA::default();
    // SAFETY: `state` is a SHELLSTATEA that lives for the whole call; with `bset` false the call only fills the field
    // the mask names.
    unsafe { SHGetSetSettings(Some(&raw mut state), SSF_HIDEICONS, false) };
    let bits = state._bitfield1;
    Some(bits & HIDE_ICONS_BIT == 0)
}

/// Shows (`true`) or hides (`false`) the desktop icons and returns the state read back.
pub(super) fn set_visible(wanted: bool) -> Result<bool, PlatformError> {
    toggle(&mut RealShell { windows: None }, wanted).map_err(|error| PlatformError::Failed {
        context: "desktop icons",
        message: error.text().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;
    use crate::layout::WindowNode;

    const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;

    fn node(class: &str, ex_style: u32, children: Vec<WindowNode>) -> WindowNode {
        WindowNode {
            class: class.to_owned(),
            ex_style,
            visible: true,
            children,
            ..WindowNode::default()
        }
    }

    /// The raised layout: the icons and a `WorkerW` are children of Progman.
    fn raised() -> ShellSnapshot {
        ShellSnapshot {
            progman: Some(node(
                "Progman",
                WS_EX_NOREDIRECTIONBITMAP,
                vec![node(DEFVIEW_CLASS, 0, vec![]), node("WorkerW", 0, vec![])],
            )),
            top_level_with_defview: vec![],
        }
    }

    /// The classic layout: the icons moved into a top-level `WorkerW`; a second top-level window holds nothing.
    fn classic() -> ShellSnapshot {
        ShellSnapshot {
            progman: Some(node("Progman", 0, vec![node("WorkerW", 0, vec![])])),
            top_level_with_defview: vec![node("WorkerW", 0, vec![node(DEFVIEW_CLASS, 0, vec![])])],
        }
    }

    /// A tree no layout matches: no Progman at all (explorer is restarting).
    fn unsupported() -> ShellSnapshot {
        ShellSnapshot::default()
    }

    /// A shell that records every command and plays back a tree per call; the state flips when a command arrives, unless
    /// `takes` is false.
    struct FakeShell {
        trees: VecDeque<ShellSnapshot>,
        visible: bool,
        takes: bool,
        delivers: bool,
        sent: Vec<DefViewSite>,
    }

    impl FakeShell {
        fn new(visible: bool, trees: Vec<ShellSnapshot>) -> Self {
            Self {
                trees: trees.into(),
                visible,
                takes: true,
                delivers: true,
                sent: Vec::new(),
            }
        }
    }

    impl IconShell for FakeShell {
        fn visible(&self) -> Option<bool> {
            Some(self.visible)
        }

        fn tree(&mut self) -> ShellSnapshot {
            self.trees.pop_front().unwrap_or_default()
        }

        fn send(&mut self, site: DefViewSite) -> bool {
            self.sent.push(site);
            if self.delivers && self.takes {
                self.visible = !self.visible;
            }
            self.delivers
        }

        fn pause(&mut self) {}
    }

    /// Reads the live state of this machine's desktop and nothing else: no command is sent.
    #[test]
    #[allow(clippy::print_stderr)]
    fn desktop_icons_the_live_state_can_be_read() {
        let state = visible();

        eprintln!("desktop icons visible: {state:?}");
        assert!(state.is_some());
    }

    #[test]
    fn desktop_icons_command_sends_only_when_the_state_differs() {
        assert_eq!(icons_command(true, false), IconsCommand::Send);
        assert_eq!(icons_command(false, true), IconsCommand::Send);
        assert_eq!(icons_command(true, true), IconsCommand::Keep);
        assert_eq!(icons_command(false, false), IconsCommand::Keep);
    }

    #[test]
    fn desktop_icons_finder_picks_the_defview_under_progman_in_the_raised_layout() {
        assert_eq!(find_defview(&raised()), Some(DefViewSite::Progman));
    }

    #[test]
    fn desktop_icons_finder_picks_the_defview_under_workerw_in_the_classic_layout() {
        assert_eq!(find_defview(&classic()), Some(DefViewSite::TopLevel(0)));
        // A holder that is not a WorkerW is not the icon window of the classic layout; the next holder is.
        let mut tree = classic();
        tree.top_level_with_defview
            .insert(0, node("Other", 0, vec![node(DEFVIEW_CLASS, 0, vec![])]));
        assert_eq!(find_defview(&tree), Some(DefViewSite::TopLevel(1)));
    }

    #[test]
    fn desktop_icons_finder_reports_none_for_an_unsupported_tree() {
        assert_eq!(find_defview(&unsupported()), None);
        // Progman without the icons and without a classic holder is no layout either.
        let bare = ShellSnapshot {
            progman: Some(node("Progman", 0, vec![])),
            top_level_with_defview: vec![],
        };
        assert_eq!(find_defview(&bare), None);
        // The raised style bit without the icons inside Progman: explorer is between two windows.
        let mut empty_raised = raised();
        if let Some(progman) = empty_raised.progman.as_mut() {
            progman.children.clear();
        }
        assert_eq!(find_defview(&empty_raised), None);
    }

    #[test]
    fn desktop_icons_each_toggle_uses_the_current_tree() {
        // explorer restarted between the two toggles and came back in the other layout: the second command goes where the
        // icons are now, not where they were.
        let mut shell = FakeShell::new(true, vec![raised(), classic()]);

        assert_eq!(toggle(&mut shell, false), Ok(false));
        assert_eq!(toggle(&mut shell, true), Ok(true));

        assert_eq!(shell.sent, vec![DefViewSite::Progman, DefViewSite::TopLevel(0)]);
    }

    #[test]
    fn desktop_icons_toggle_without_a_defview_fails() {
        let mut shell = FakeShell::new(true, vec![unsupported()]);

        assert_eq!(toggle(&mut shell, false), Err(IconsError::NoDefView));
        assert!(shell.sent.is_empty(), "nothing is sent without a window to send to");
        assert!(shell.visible, "the state is untouched");
    }

    #[test]
    fn desktop_icons_asking_twice_changes_nothing() {
        let mut shell = FakeShell::new(true, vec![raised(), raised(), raised()]);

        assert_eq!(toggle(&mut shell, false), Ok(false));
        assert_eq!(toggle(&mut shell, false), Ok(false));
        assert_eq!(toggle(&mut shell, false), Ok(false));

        assert_eq!(shell.sent.len(), 1, "only the first ask sends the command");
    }

    #[test]
    fn desktop_icons_the_state_already_asked_for_needs_no_window() {
        let mut shell = FakeShell::new(false, vec![unsupported()]);

        assert_eq!(toggle(&mut shell, false), Ok(false));
        assert!(shell.sent.is_empty());
    }

    #[test]
    fn desktop_icons_a_command_that_is_not_delivered_or_not_taken_is_a_failure() {
        let mut lost = FakeShell::new(true, vec![raised()]);
        lost.delivers = false;
        assert_eq!(toggle(&mut lost, false), Err(IconsError::SendFailed));

        let mut ignored = FakeShell::new(true, vec![raised()]);
        ignored.takes = false;
        assert_eq!(toggle(&mut ignored, false), Err(IconsError::NotTaken));
        assert!(ignored.visible, "the state is read back, not assumed");
    }
}

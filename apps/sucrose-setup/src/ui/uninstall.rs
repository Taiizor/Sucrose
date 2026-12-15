//! The uninstaller dialog (SVC-04, D-10): the legacy question, three stacked choices and the end pages. Not implemented yet.

use std::sync::Arc;

use gpui_kit::*;

use super::Actions;
use crate::{
    i18n::Texts,
    uninstall::{Choice, UninstallOutcome},
};

/// The width of the dialog (UI-SPEC "Installer window and uninstaller dialog").
pub const WINDOW_WIDTH: f32 = 480.0;

/// A page of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallPage {
    /// The question.
    Question,
}

/// The height of the dialog on `page`.
#[must_use]
pub const fn window_height(page: UninstallPage) -> f32 {
    match page {
        UninstallPage::Question => 460.0,
    }
}

/// What the dialog asks of the machine.
pub trait UninstallHost: Send + Sync + 'static {
    /// Whether a Rust install is there.
    fn installed(&self) -> bool;
    /// Whether the permission note shows.
    fn permission_note(&self) -> bool;
    /// Removes with `choice`.
    fn uninstall(&self, choice: Choice) -> UninstallOutcome;
}

/// The state of the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UninstallState {
    /// No Rust install.
    NotInstalled,
    /// The question.
    Question {
        /// Whether the permission note shows.
        permission_note: bool,
    },
    /// The removal runs.
    Removing(Choice),
    /// Everything was removed.
    Removed,
    /// A step failed.
    Failed {
        /// The text of the failure.
        details: String,
    },
    /// One entry is left.
    EntryLeft {
        /// The entries left.
        details: String,
    },
}

/// The height for a state.
#[must_use]
pub const fn height_of(state: &UninstallState) -> f32 {
    let _ = state;
    0.0
}

/// The short names of the entries in `details`.
#[must_use]
pub fn entry_names(details: &str) -> String {
    let _ = details;
    String::new()
}

/// The dialog.
pub struct UninstallDialog {
    state: UninstallState,
    focus: FocusHandle,
}

impl UninstallDialog {
    /// A dialog on its first page.
    pub fn new(host: Arc<dyn UninstallHost>, texts: Texts, actions: Actions, cx: &mut Context<Self>) -> Self {
        let _ = (host, texts, actions);
        Self {
            state: UninstallState::NotInstalled,
            focus: cx.focus_handle(),
        }
    }

    /// The state.
    #[must_use]
    pub const fn state(&self) -> &UninstallState {
        &self.state
    }

    /// The focus handle of Keep Sucrose.
    #[must_use]
    pub const fn keep_focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// Whether the window may close.
    #[must_use]
    pub const fn may_close(&self) -> bool {
        true
    }

    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        let _ = (choice, cx);
    }

    fn try_again(&mut self, cx: &mut Context<Self>) {
        let _ = cx;
    }

    fn copy_entry(&mut self, cx: &mut Context<Self>) {
        let _ = cx;
    }
}

impl Render for UninstallDialog {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        rc::Rc,
        sync::{Arc, Mutex},
    };

    use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
    use sucrose_core::language::Language;

    use super::{UninstallDialog, UninstallHost, UninstallPage, UninstallState, entry_names, height_of};
    use crate::{
        i18n::Texts,
        ui::Actions,
        uninstall::{Choice, UninstallOutcome},
    };

    /// A host that records every choice and answers what the test scripted; nothing reaches a real install.
    struct FakeHost {
        installed: bool,
        note: bool,
        /// The outcomes handed out in order; the last one repeats.
        outcomes: Mutex<Vec<UninstallOutcome>>,
        calls: Mutex<Vec<Choice>>,
    }

    impl FakeHost {
        fn new(installed: bool, outcomes: Vec<UninstallOutcome>) -> Arc<Self> {
            Arc::new(Self {
                installed,
                note: false,
                outcomes: Mutex::new(outcomes),
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<Choice> {
            self.calls.lock().expect("the calls").clone()
        }
    }

    impl UninstallHost for FakeHost {
        fn installed(&self) -> bool {
            self.installed
        }

        fn permission_note(&self) -> bool {
            self.note
        }

        fn uninstall(&self, choice: Choice) -> UninstallOutcome {
            self.calls.lock().expect("the calls").push(choice);
            let mut outcomes = self.outcomes.lock().expect("the outcomes");
            if outcomes.len() > 1 {
                outcomes.remove(0)
            } else {
                outcomes.first().cloned().unwrap_or(UninstallOutcome::Removed)
            }
        }
    }

    /// What the dialog asked its surroundings to do.
    #[derive(Default)]
    struct Calls {
        copied: Vec<String>,
    }

    /// Actions that record: the clipboard is a list, and the removal runs at once on the calling thread (`inline`) or never.
    fn recording(inline: bool) -> (Actions, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let copied = Rc::clone(&calls);
        let actions = Actions {
            copy: Rc::new(move |text, _| copied.borrow_mut().copied.push(text)),
            spawn: Rc::new(move |job| {
                if inline {
                    job();
                }
            }),
        };
        (actions, calls)
    }

    fn settle(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    /// The dialog on `host` in the language of `code`, drawn twice (the focus moves in the frame after the first).
    fn drawn<'a>(
        code: &str,
        host: &Arc<FakeHost>,
        inline: bool,
        cx: &'a mut TestAppContext,
    ) -> (Entity<UninstallDialog>, &'a mut VisualTestContext, Rc<RefCell<Calls>>) {
        cx.update(gpui_kit::init);
        let language = Language::from_code(code).expect("one of the 25 languages");
        cx.update(|cx| crate::i18n::apply_direction(language, cx));
        let (actions, calls) = recording(inline);
        let shared: Arc<dyn UninstallHost> = host.clone();
        let (entity, window) =
            cx.add_window_view(move |_, cx| UninstallDialog::new(shared, Texts::new(language), actions, cx));
        window.simulate_resize(size(
            px(super::WINDOW_WIDTH),
            px(super::window_height(UninstallPage::Question)),
        ));
        settle(window);
        settle(window);
        (entity, window, calls)
    }

    fn state_of(entity: &Entity<UninstallDialog>, window: &VisualTestContext) -> UninstallState {
        entity.read_with(window, |dialog, _| dialog.state().clone())
    }

    #[gpui_kit::test]
    fn the_question_has_three_buttons_and_focus_on_keep_sucrose(cx: &mut TestAppContext) {
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, false, cx);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Question { permission_note: false }
        );
        let keep_settings = window
            .debug_bounds("uninstall-keep-settings")
            .expect("Uninstall and Keep Settings");
        let delete_settings = window
            .debug_bounds("uninstall-delete-settings")
            .expect("Uninstall and Delete Settings");
        let keep = window.debug_bounds("uninstall-keep").expect("Keep Sucrose");
        assert!(
            keep_settings.bottom() <= delete_settings.top() && delete_settings.bottom() <= keep.top(),
            "three stacked buttons in the order of the spec: {keep_settings:?} {delete_settings:?} {keep:?}"
        );
        for bounds in [keep_settings, delete_settings, keep] {
            assert!(
                bounds.size.width >= px(super::WINDOW_WIDTH - 2. * 24. - 2.),
                "full width: {bounds:?}"
            );
        }
        for selector in ["uninstall-body", "uninstall-choice-keep", "uninstall-choice-delete"] {
            assert!(window.debug_bounds(selector).is_some(), "the question has {selector}");
        }
        assert!(
            window.debug_bounds("uninstall-permission").is_none(),
            "no note without a machine entry"
        );
        let focus = entity.read_with(window, |dialog, _| dialog.keep_focus().clone());
        assert!(
            window.update(|window, _| focus.is_focused(window)),
            "the focus lands on Keep Sucrose"
        );
        assert!(host.calls().is_empty(), "nothing is removed before a choice");
        assert_eq!(
            crate::i18n::tr_in("en", "Undo.QuestionMessage"),
            "Do you really want to uninstall Sucrose Wallpaper Engine?",
            "the question is the legacy one"
        );

        // The permission note appears only when a machine entry needs the prompt.
        let mut noted = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        Arc::get_mut(&mut noted).expect("one owner").note = true;
        let (entity, window, _calls) = drawn("EN", &noted, false, cx);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Question { permission_note: true }
        );
        assert!(window.debug_bounds("uninstall-permission").is_some());

        // A machine without a Rust install never gets the question: only the not-installed page with Close.
        let none = FakeHost::new(false, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &none, false, cx);
        assert_eq!(state_of(&entity, window), UninstallState::NotInstalled);
        assert!(window.debug_bounds("uninstall-close").is_some());
        for selector in ["uninstall-keep-settings", "uninstall-delete-settings", "uninstall-keep"] {
            assert!(window.debug_bounds(selector).is_none(), "{selector} is not offered");
        }
        assert!(none.calls().is_empty());
    }

    #[gpui_kit::test]
    fn each_choice_runs_the_uninstall_with_its_mode(cx: &mut TestAppContext) {
        for (choice, name) in [(Choice::KeepSettings, "keep"), (Choice::DeleteSettings, "delete")] {
            let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
            let (entity, window, _calls) = drawn("EN", &host, true, cx);
            entity.update(window, |dialog, cx| dialog.choose(choice, cx));
            settle(window);
            assert_eq!(host.calls(), [choice], "{name}: the removal runs once with its mode");
            assert_eq!(state_of(&entity, window), UninstallState::Removed, "{name}");
        }
        // While it runs the page shows the progress line, and the window cannot be closed.
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, false, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Removing(Choice::KeepSettings)
        );
        assert!(window.debug_bounds("uninstall-removing").is_some());
        assert!(
            !entity.read_with(window, |dialog, _| dialog.may_close()),
            "no close while removing"
        );
        assert!(window.debug_bounds("uninstall-keep-settings").is_none());
    }

    #[gpui_kit::test]
    fn the_end_page_has_removed_failed_and_entry_left_variants(cx: &mut TestAppContext) {
        // Removed: only Close.
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);
        assert!(window.debug_bounds("uninstall-close").is_some());
        assert!(window.debug_bounds("uninstall-try-again").is_none());
        assert!(window.debug_bounds("uninstall-copy-entry").is_none());

        // Failed: Try Again and Close; Try Again runs the removal again with the same mode.
        let host = FakeHost::new(
            true,
            vec![
                UninstallOutcome::Failed("startup task: denied".to_owned()),
                UninstallOutcome::Removed,
            ],
        );
        let (entity, window, _calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::DeleteSettings, cx));
        settle(window);
        assert!(matches!(state_of(&entity, window), UninstallState::Failed { .. }));
        for selector in ["uninstall-try-again", "uninstall-close"] {
            assert!(
                window.debug_bounds(selector).is_some(),
                "the failed page has {selector}"
            );
        }
        assert!(window.debug_bounds("uninstall-copy-entry").is_none());
        entity.update(window, |dialog, cx| dialog.try_again(cx));
        settle(window);
        assert_eq!(host.calls(), [Choice::DeleteSettings, Choice::DeleteSettings]);
        assert_eq!(state_of(&entity, window), UninstallState::Removed);

        // One entry left: Copy Entry Details and Close, naming the entry.
        let details =
            r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit = C:\WINDOWS\system32\userinit.exe,"
                .to_owned();
        let host = FakeHost::new(true, vec![UninstallOutcome::EntryLeft(details.clone())]);
        let (entity, window, _calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);
        assert_eq!(state_of(&entity, window), UninstallState::EntryLeft { details });
        for selector in ["uninstall-copy-entry", "uninstall-close", "uninstall-entry-body"] {
            assert!(
                window.debug_bounds(selector).is_some(),
                "the entry-left page has {selector}"
            );
        }
        assert!(window.debug_bounds("uninstall-try-again").is_none());
        assert_eq!(
            entry_names(r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit = x"),
            "Winlogon Userinit"
        );
        assert_eq!(
            entry_names("HKLM\\Software\\Sucrose\\PowerOverride\nHKLM\\Software\\Sucrose\\UserinitBackup"),
            "Sucrose PowerOverride, Sucrose UserinitBackup"
        );
        assert!(height_of(&UninstallState::NotInstalled) > 0.0);
    }

    #[gpui_kit::test]
    fn copy_entry_details_copies_the_setting_and_its_value(cx: &mut TestAppContext) {
        let details = r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit = C:\WINDOWS\system32\userinit.exe,C:\Somewhere\sucrose.exe,".to_owned();
        let host = FakeHost::new(true, vec![UninstallOutcome::EntryLeft(details.clone())]);
        let (entity, window, calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);

        entity.update(window, |dialog, cx| dialog.copy_entry(cx));

        let copied = calls.borrow().copied.clone();
        assert_eq!(
            copied,
            [details],
            "the setting and its value, in English, as the engine named them"
        );
    }

    #[gpui_kit::test]
    fn rtl_uninstall_dialog_mirrors(cx: &mut TestAppContext) {
        let middle = px(super::WINDOW_WIDTH / 2.);
        // The logo sits at the start edge: left in English, right in Arabic and Hebrew.
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (_entity, window, _calls) = drawn("EN", &host, false, cx);
        assert!(window.debug_bounds("uninstall-logo").expect("the logo").left() < middle);
        for code in ["AR", "HE"] {
            let (_entity, window, _calls) = drawn(code, &host, false, cx);
            assert!(
                window.debug_bounds("uninstall-logo").expect("the logo").right() > middle,
                "{code}"
            );
            // The stacked buttons are full width in both directions.
            let button = window.debug_bounds("uninstall-keep").expect("Keep Sucrose");
            assert!(button.left() < middle && button.right() > middle, "{code}: full width");
        }
        // The end page's footer: Copy Entry Details first, Close (primary) last in reading order.
        let details = "HKLM\\Software\\Sucrose\\UserinitBackup".to_owned();
        let end = |code: &str, cx: &mut TestAppContext| {
            let host = FakeHost::new(true, vec![UninstallOutcome::EntryLeft(details.clone())]);
            let (entity, window, _calls) = drawn(code, &host, true, cx);
            entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
            settle(window);
            (
                window.debug_bounds("uninstall-copy-entry").expect("Copy Entry Details"),
                window.debug_bounds("uninstall-close").expect("Close"),
            )
        };
        let (copy, close) = end("EN", cx);
        assert!(
            copy.right() <= close.left() && close.right() > middle,
            "English: Close is last at the right"
        );
        for code in ["AR", "HE"] {
            let (copy, close) = end(code, cx);
            assert!(
                close.right() <= copy.left() && close.left() < middle,
                "{code}: Close is first from the left"
            );
        }
    }
}

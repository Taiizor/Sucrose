//! Starting with the OS, the service's side (TRAY-03, TRAY-04, D-08, D-35): what a `SetStartup` request does to Sucrose's
//! own start entries and the settings, and what the Portal is told afterwards.
//!
//! Normal (the Run value) and Scheduler (the task `\Sucrose\Sucrose.Service`) work; Priority waits for its own plan: asking
//! for it changes nothing. Exactly one entry stays after a change, the chosen mode's: the new entry is written first,
//! the other modes' entries are removed after, so a failure never leaves the machine without the stored mode's entry.
//! The entries are always the service's own executable, never text from a client (T-03-54), and the C# entries (the
//! Run value `Sucrose` and the task `\Sucrose\Autorun for Sucrose`) are never touched (T-03-55, T-05-16).

use std::path::Path;

use sucrose_ipc::portal::{StartupInfo, StartupMode, StartupRefusal};
use sucrose_platform::{AutostartState, PlatformError, autostart::SCHEDULER_TASK};

use crate::settings_host::SettingsHost;

/// The modes that have an entry of Sucrose's own, in the order a change looks at them.
const OWNED_MODES: [StartupMode; 2] = [StartupMode::Normal, StartupMode::Scheduler];

/// What the OS side of startup does. The service uses [`SystemStartup`]; the tests use a fake, so the decisions are
/// checked without touching the registry or the Task Scheduler.
pub trait StartupOs {
    /// Writes Sucrose's own entry of `mode` for `exe` (create or update).
    fn enable(&self, mode: StartupMode, exe: &Path) -> Result<(), PlatformError>;
    /// Removes Sucrose's own entry of `mode`; a missing entry is success.
    fn disable(&self, mode: StartupMode) -> Result<(), PlatformError>;
    /// What the OS says about Sucrose's own entry of `mode` for `exe`. An entry that cannot be read counts as absent.
    fn state(&self, mode: StartupMode, exe: &Path) -> AutostartState;
    /// Whether an entry of `mode` of Sucrose's own exists at all, or an error when the OS cannot say. This is the read
    /// for "was it there" and "is it gone": [`StartupOs::state`] cannot tell an entry it cannot read, or one that starts
    /// another path, from a missing one.
    fn exists(&self, mode: StartupMode, exe: &Path) -> Result<bool, PlatformError>;
}

/// The start entries of this OS.
pub struct SystemStartup;

impl StartupOs for SystemStartup {
    fn enable(&self, mode: StartupMode, exe: &Path) -> Result<(), PlatformError> {
        match mode {
            StartupMode::Normal => sucrose_platform::enable_autostart(exe),
            StartupMode::Scheduler => sucrose_platform::enable_scheduler_task(SCHEDULER_TASK, exe),
            StartupMode::None | StartupMode::Priority => Err(PlatformError::Unsupported("this startup mode")),
        }
    }

    fn disable(&self, mode: StartupMode) -> Result<(), PlatformError> {
        match mode {
            StartupMode::Normal => sucrose_platform::disable_autostart(),
            StartupMode::Scheduler => {
                absent_where_unsupported(sucrose_platform::disable_scheduler_task(SCHEDULER_TASK))
            }
            StartupMode::None | StartupMode::Priority => Ok(()),
        }
    }

    fn state(&self, mode: StartupMode, exe: &Path) -> AutostartState {
        match mode {
            StartupMode::Normal => sucrose_platform::autostart_state(exe),
            StartupMode::Scheduler => sucrose_platform::scheduler_task_state(SCHEDULER_TASK, exe),
            StartupMode::None | StartupMode::Priority => AutostartState::default(),
        }
    }

    fn exists(&self, mode: StartupMode, exe: &Path) -> Result<bool, PlatformError> {
        match mode {
            // The Run value keeps its Phase 3 read: there when it starts `exe`, and an unreadable key counts as absent.
            StartupMode::Normal => Ok(sucrose_platform::autostart_state(exe).entry_present),
            // A task of that name, whatever it starts; `Ok(false)` where there is no Task Scheduler.
            StartupMode::Scheduler => sucrose_platform::scheduler_task_exists(SCHEDULER_TASK),
            StartupMode::None | StartupMode::Priority => Ok(false),
        }
    }
}

/// The outcome of removing an entry of a kind this OS may not have: where there is no Task Scheduler
/// (`Capabilities::scheduler_startup` is false) there is no task, so "unsupported" means there was nothing to remove,
/// not a failure, and Normal and None work there without a warning (D-002).
fn absent_where_unsupported(removal: Result<(), PlatformError>) -> Result<(), PlatformError> {
    match removal {
        Err(PlatformError::Unsupported(_)) => Ok(()),
        other => other,
    }
}

/// What a `SetStartup` request came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupChange {
    /// Normal: the entry was written and RunStartup is 1.
    Enabled,
    /// Scheduler: the task was written and RunStartup is 3.
    Scheduled,
    /// None: the entries were removed and RunStartup is 0.
    Disabled,
    /// Priority is not available yet: nothing changed (D-08).
    Refused,
    /// The entry or the settings could not be written; the previous state stays.
    Failed,
    /// The scheduled task could not be created or updated; the previous state stays.
    SchedulerFailed,
    /// The OS reported the new entry absent, turned off or pointing elsewhere right after it was written: it was
    /// taken back and the previous state stays.
    EntryNotKept,
}

/// What the Portal is told about a request that did not take effect, when it has a text of its own for it.
pub fn startup_refusal_of(change: StartupChange) -> Option<StartupRefusal> {
    match change {
        StartupChange::SchedulerFailed => Some(StartupRefusal::SchedulerFailed),
        StartupChange::EntryNotKept => Some(StartupRefusal::EntryNotKept),
        StartupChange::Enabled
        | StartupChange::Scheduled
        | StartupChange::Disabled
        | StartupChange::Refused
        | StartupChange::Failed => None,
    }
}

/// The `RunStartup` value of an entry mode.
fn run_startup_of(mode: StartupMode) -> u8 {
    match mode {
        StartupMode::Normal => 1,
        StartupMode::Priority => 2,
        StartupMode::Scheduler => 3,
        StartupMode::None => 0,
    }
}

/// Whether Sucrose's own entry of `mode` is there: what a request asks before it changes anything and after a removal
/// that reported an error (such a call can fail half-way, so what the OS says decides, not the error). When the OS
/// cannot say, `stored` decides: the stored mode's own entry is expected to be there, so "cannot tell" never counts as
/// "gone" for the entry the user relies on; an entry of another mode was never asked for, so the request goes on as it
/// did before that kind of entry existed.
fn present(os: &dyn StartupOs, mode: StartupMode, exe: &Path, stored: StartupMode) -> bool {
    match os.exists(mode, exe) {
        Ok(found) => found,
        Err(error) => {
            let assumed = mode == stored;
            tracing::warn!(%error, ?mode, assumed, "the startup entry cannot be read, the stored mode says whether it counts as there");
            assumed
        }
    }
}

/// Puts back the entries a request removed and that existed before it (best effort: the caller already failed).
fn restore(os: &dyn StartupOs, exe: &Path, removed: &[StartupMode]) {
    for mode in removed {
        if let Err(error) = os.enable(*mode, exe) {
            tracing::warn!(%error, ?mode, "a startup entry could not be put back");
        }
    }
}

/// Applies a request for `mode`. A mode with an entry writes it first, reads it back, removes the other modes' entries
/// and only then saves the setting; every failure on the way takes back what the request did, so the entries and the
/// setting never disagree.
pub fn set_startup(mode: StartupMode, exe: &Path, os: &dyn StartupOs, host: &mut SettingsHost) -> StartupChange {
    let stored = StartupMode::from_run_startup(host.settings().general.run_startup);
    match mode {
        StartupMode::Priority => {
            tracing::info!(?mode, "startup mode is not available yet, nothing changed");
            StartupChange::Refused
        }
        StartupMode::None => remove_all(stored, exe, os, host),
        StartupMode::Normal | StartupMode::Scheduler => choose(mode, stored, exe, os, host),
    }
}

/// None: every entry of Sucrose's own goes, then the setting is 0.
fn remove_all(stored: StartupMode, exe: &Path, os: &dyn StartupOs, host: &mut SettingsHost) -> StartupChange {
    let before: Vec<(StartupMode, bool)> = OWNED_MODES
        .iter()
        .map(|owned| (*owned, present(os, *owned, exe, stored)))
        .collect();
    let mut removed: Vec<StartupMode> = Vec::new();
    for (owned, was_present) in &before {
        if let Err(error) = os.disable(*owned) {
            if present(os, *owned, exe, stored) {
                tracing::warn!(%error, mode = ?owned, "the startup entry could not be removed");
                restore(os, exe, &removed);
                return StartupChange::Failed;
            }
            tracing::warn!(%error, mode = ?owned, "the OS reported an error but the startup entry is gone, so the setting follows it");
        }
        if *was_present {
            removed.push(*owned);
        }
    }
    if let Err(reason) = host.update(|settings| settings.general.run_startup = 0) {
        tracing::warn!(%reason, "the startup setting could not be saved");
        restore(os, exe, &removed);
        return StartupChange::Failed;
    }
    tracing::info!("startup entries removed");
    StartupChange::Disabled
}

/// Normal or Scheduler: the chosen mode's entry first.
fn choose(
    mode: StartupMode,
    stored: StartupMode,
    exe: &Path,
    os: &dyn StartupOs,
    host: &mut SettingsHost,
) -> StartupChange {
    let failed = if mode == StartupMode::Scheduler {
        StartupChange::SchedulerFailed
    } else {
        StartupChange::Failed
    };
    let was_present = present(os, mode, exe, stored);
    let others: Vec<(StartupMode, bool)> = OWNED_MODES
        .iter()
        .filter(|owned| **owned != mode)
        .map(|owned| (*owned, present(os, *owned, exe, stored)))
        .collect();

    // 1. The new entry, written again when it is already there (create or update, never a second one). A write can
    // fail half-way, so after an error the state the OS reports decides; an entry that cannot be read is not there.
    if let Err(error) = os.enable(mode, exe) {
        if !os.state(mode, exe).entry_present {
            tracing::warn!(%error, ?mode, "the startup entry could not be written");
            return failed;
        }
        tracing::warn!(%error, ?mode, "the OS reported an error but the startup entry is there, so the setting follows it");
    }

    // The entry this request created goes again when the request cannot end in it; one that was there stays.
    let take_back = |os: &dyn StartupOs| {
        if !was_present && let Err(error) = os.disable(mode) {
            tracing::warn!(%error, ?mode, "the new startup entry could not be taken back");
        }
    };

    // 2. The read-back: what the OS keeps is what counts.
    let after = os.state(mode, exe);
    if !after.entry_present || after.disabled_by_os {
        tracing::warn!(?mode, ?after, "the OS did not keep the new startup entry");
        take_back(os);
        return StartupChange::EntryNotKept;
    }

    // 3. The other modes' entries go.
    let mut removed: Vec<StartupMode> = Vec::new();
    for (other, other_was_present) in &others {
        if let Err(error) = os.disable(*other) {
            if present(os, *other, exe, stored) {
                tracing::warn!(%error, mode = ?other, "the previous startup entry could not be removed");
                restore(os, exe, &removed);
                take_back(os);
                return StartupChange::Failed;
            }
            tracing::warn!(%error, mode = ?other, "the OS reported an error but the startup entry is gone, so the setting follows it");
        }
        if *other_was_present {
            removed.push(*other);
        }
    }

    // 4. The setting.
    if let Err(reason) = host.update(|settings| settings.general.run_startup = run_startup_of(mode)) {
        tracing::warn!(%reason, "the startup setting could not be saved");
        restore(os, exe, &removed);
        take_back(os);
        return StartupChange::Failed;
    }
    tracing::info!(?mode, "startup entry written");
    if mode == StartupMode::Scheduler {
        StartupChange::Scheduled
    } else {
        StartupChange::Enabled
    }
}

/// What the Portal is told: the stored mode with what the OS says about Sucrose's own entry of that mode, `legacy_entry`,
/// the last answer about the C# entry (it is looked up only when the General page opens, never polled), and `refusal`,
/// why the request this answers did not take effect.
pub fn startup_info(
    host: &SettingsHost,
    exe: &Path,
    os: &dyn StartupOs,
    legacy_entry: bool,
    refusal: Option<StartupRefusal>,
) -> StartupInfo {
    let mode = StartupMode::from_run_startup(host.settings().general.run_startup);
    let state = os.state(mode, exe);
    StartupInfo {
        mode,
        entry_present: state.entry_present,
        disabled_by_os: state.disabled_by_os,
        legacy_entry,
        refusal,
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, fs, path::PathBuf};

    use super::*;

    /// A settings folder of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-startup-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const NORMAL: StartupMode = StartupMode::Normal;
    const SCHEDULER: StartupMode = StartupMode::Scheduler;

    /// An OS that remembers what it was asked and can be told to fail, per mode.
    #[derive(Default)]
    struct FakeOs {
        present: RefCell<Vec<StartupMode>>,
        /// The modes whose entry the OS reports as turned off.
        disabled: Vec<StartupMode>,
        fail_enable: Vec<StartupMode>,
        fail_disable: Vec<StartupMode>,
        /// What the entry looks like after a failed call: a call can fail half-way and still change the OS.
        present_after_failed_enable: Option<bool>,
        present_after_failed_disable: Option<bool>,
        /// The modes whose write succeeds and is then not there when the OS is asked.
        lose_on_enable: Vec<StartupMode>,
        /// The modes whose entry the OS cannot read: `exists` is an error and `state` says absent.
        unreadable: Vec<StartupMode>,
        /// The modes whose entry starts another path: it exists, and `state` says absent.
        elsewhere: Vec<StartupMode>,
        calls: RefCell<Vec<(&'static str, StartupMode)>>,
    }

    impl FakeOs {
        fn with(modes: &[StartupMode]) -> Self {
            Self {
                present: RefCell::new(modes.to_vec()),
                ..Self::default()
            }
        }

        fn has(&self, mode: StartupMode) -> bool {
            self.present.borrow().contains(&mode)
        }

        fn set(&self, mode: StartupMode, present: bool) {
            let mut list = self.present.borrow_mut();
            list.retain(|entry| *entry != mode);
            if present {
                list.push(mode);
            }
        }

        fn calls(&self) -> Vec<(&'static str, StartupMode)> {
            self.calls.borrow().clone()
        }
    }

    impl StartupOs for FakeOs {
        fn enable(&self, mode: StartupMode, _: &Path) -> Result<(), PlatformError> {
            self.calls.borrow_mut().push(("enable", mode));
            if self.fail_enable.contains(&mode) {
                if let Some(present) = self.present_after_failed_enable {
                    self.set(mode, present);
                }
                return Err(PlatformError::Unsupported("test"));
            }
            if !self.lose_on_enable.contains(&mode) {
                self.set(mode, true);
            }
            Ok(())
        }

        fn disable(&self, mode: StartupMode) -> Result<(), PlatformError> {
            self.calls.borrow_mut().push(("disable", mode));
            if self.fail_disable.contains(&mode) {
                if let Some(present) = self.present_after_failed_disable {
                    self.set(mode, present);
                }
                return Err(PlatformError::Unsupported("test"));
            }
            self.set(mode, false);
            Ok(())
        }

        fn state(&self, mode: StartupMode, _: &Path) -> AutostartState {
            if self.unreadable.contains(&mode) {
                return AutostartState::default();
            }
            AutostartState {
                entry_present: self.has(mode) && !self.elsewhere.contains(&mode),
                disabled_by_os: self.disabled.contains(&mode),
                legacy_entry: false,
            }
        }

        fn exists(&self, mode: StartupMode, _: &Path) -> Result<bool, PlatformError> {
            if self.unreadable.contains(&mode) {
                return Err(PlatformError::Unsupported("test: the entry cannot be read"));
            }
            Ok(self.has(mode))
        }
    }

    fn exe() -> &'static Path {
        Path::new("sucrose.exe")
    }

    fn saved_host(scratch: &Scratch, run_startup: u8) -> SettingsHost {
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        assert!(host.persists(), "the scratch folder can be used");
        host.update(|settings| settings.general.run_startup = run_startup)
            .expect("the value is saved");
        host
    }

    fn unsaved_host() -> SettingsHost {
        SettingsHost::unsaved(sucrose_config::model::Settings::default())
    }

    /// A host that stores `run_startup` and cannot save anything.
    fn unsaved_host_with(run_startup: u8) -> SettingsHost {
        let mut settings = sucrose_config::model::Settings::default();
        settings.general.run_startup = run_startup;
        SettingsHost::unsaved(settings)
    }

    fn stored(host: &SettingsHost) -> u8 {
        host.settings().general.run_startup
    }

    #[test]
    fn normal_writes_the_entry_and_stores_one() {
        let scratch = Scratch::new("normal");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs::default();

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Enabled);

        assert_eq!(stored(&host), 1);
        assert_eq!(os.calls(), [("enable", NORMAL), ("disable", SCHEDULER)]);
        assert!(startup_info(&host, exe(), &os, false, None).entry_present);
    }

    #[test]
    fn scheduler_writes_the_task_and_stores_three() {
        let scratch = Scratch::new("scheduler");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs::default();

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Scheduled);

        assert_eq!(stored(&host), 3);
        assert!(os.has(SCHEDULER) && !os.has(NORMAL));
        let info = startup_info(&host, exe(), &os, false, None);
        assert_eq!(info.mode, SCHEDULER);
        assert!(info.entry_present);
    }

    #[test]
    fn normal_to_scheduler_writes_the_task_before_it_removes_the_run_value() {
        let scratch = Scratch::new("normal-to-scheduler");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs::with(&[NORMAL]);

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Scheduled);

        assert_eq!(stored(&host), 3);
        assert_eq!(os.calls(), [("enable", SCHEDULER), ("disable", NORMAL)]);
        assert!(
            os.has(SCHEDULER) && !os.has(NORMAL),
            "exactly one entry, the chosen one"
        );
    }

    #[test]
    fn scheduler_to_normal_writes_the_run_value_before_it_removes_the_task() {
        let scratch = Scratch::new("scheduler-to-normal");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs::with(&[SCHEDULER]);

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Enabled);

        assert_eq!(stored(&host), 1);
        assert_eq!(os.calls(), [("enable", NORMAL), ("disable", SCHEDULER)]);
        assert!(os.has(NORMAL) && !os.has(SCHEDULER));
    }

    #[test]
    fn none_removes_every_entry_and_stores_zero() {
        let scratch = Scratch::new("none");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs::with(&[NORMAL]);

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );

        assert_eq!(stored(&host), 0);
        assert_eq!(os.calls(), [("disable", NORMAL), ("disable", SCHEDULER)]);
        assert!(!startup_info(&host, exe(), &os, false, None).entry_present);
    }

    #[test]
    fn scheduler_to_none_removes_the_task_and_stores_zero() {
        let scratch = Scratch::new("scheduler-to-none");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs::with(&[SCHEDULER]);

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );

        assert_eq!(stored(&host), 0);
        assert!(!os.has(SCHEDULER) && !os.has(NORMAL));
    }

    #[test]
    fn none_after_a_stored_scheduler_with_no_task_stores_zero() {
        let scratch = Scratch::new("none-after-scheduler");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs::default();

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );

        assert_eq!(stored(&host), 0);
    }

    #[test]
    fn priority_is_refused_and_changes_nothing() {
        let scratch = Scratch::new("refused");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs::with(&[SCHEDULER]);

        assert_eq!(
            set_startup(StartupMode::Priority, exe(), &os, &mut host),
            StartupChange::Refused
        );

        assert_eq!(stored(&host), 3);
        assert!(os.calls().is_empty(), "no entry is written or removed");
    }

    #[test]
    fn a_failed_task_registration_reports_scheduler_failed_and_changes_nothing() {
        let scratch = Scratch::new("scheduler-fails");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            fail_enable: vec![SCHEDULER],
            ..FakeOs::with(&[NORMAL])
        };

        let change = set_startup(SCHEDULER, exe(), &os, &mut host);

        assert_eq!(change, StartupChange::SchedulerFailed);
        assert_eq!(startup_refusal_of(change), Some(StartupRefusal::SchedulerFailed));
        assert_eq!(stored(&host), 1, "the select returns to the stored mode");
        assert!(os.has(NORMAL), "the entry of the stored mode stays");
        assert_eq!(
            os.calls(),
            [("enable", SCHEDULER)],
            "nothing else is written or removed"
        );
    }

    #[test]
    fn a_failed_entry_write_leaves_the_setting_alone() {
        let scratch = Scratch::new("enable-fails");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs {
            fail_enable: vec![NORMAL],
            ..FakeOs::default()
        };

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Failed);

        assert_eq!(stored(&host), 0);
    }

    #[test]
    fn an_entry_the_os_reports_missing_after_a_successful_write_is_not_kept() {
        let scratch = Scratch::new("not-kept");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            lose_on_enable: vec![SCHEDULER],
            ..FakeOs::with(&[NORMAL])
        };

        let change = set_startup(SCHEDULER, exe(), &os, &mut host);

        assert_eq!(change, StartupChange::EntryNotKept);
        assert_eq!(startup_refusal_of(change), Some(StartupRefusal::EntryNotKept));
        assert_eq!(stored(&host), 1);
        assert!(os.has(NORMAL), "the other mode's entry is kept");
        assert_eq!(
            os.calls(),
            [("enable", SCHEDULER), ("disable", SCHEDULER)],
            "what is left of the new entry goes"
        );
    }

    #[test]
    fn an_entry_the_os_reports_turned_off_after_a_successful_write_is_not_kept() {
        let scratch = Scratch::new("not-kept-disabled");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs {
            disabled: vec![SCHEDULER],
            ..FakeOs::default()
        };

        assert_eq!(
            set_startup(SCHEDULER, exe(), &os, &mut host),
            StartupChange::EntryNotKept
        );

        assert_eq!(stored(&host), 0);
        assert!(!os.has(SCHEDULER), "the new entry was taken back");
    }

    #[test]
    fn the_same_mode_twice_writes_its_entry_again_and_keeps_one() {
        let scratch = Scratch::new("same-mode");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs::with(&[SCHEDULER]);

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Scheduled);

        assert_eq!(stored(&host), 3);
        assert_eq!(os.present.borrow().iter().filter(|mode| **mode == SCHEDULER).count(), 1);
        assert_eq!(
            os.calls(),
            [("enable", SCHEDULER), ("disable", NORMAL)],
            "written again, and an entry that was there is not taken back"
        );
    }

    #[test]
    fn a_previous_entry_that_cannot_be_removed_takes_the_new_one_back() {
        let scratch = Scratch::new("remove-previous-fails");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            fail_disable: vec![NORMAL],
            present_after_failed_disable: Some(true),
            ..FakeOs::with(&[NORMAL])
        };

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Failed);

        assert_eq!(stored(&host), 1);
        assert!(
            os.has(NORMAL) && !os.has(SCHEDULER),
            "the stored mode's entry is the only one"
        );
    }

    #[test]
    fn a_failed_removal_leaves_the_setting_alone() {
        let scratch = Scratch::new("disable-fails");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            fail_disable: vec![NORMAL],
            ..FakeOs::with(&[NORMAL])
        };

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Failed
        );

        assert_eq!(stored(&host), 1);
    }

    #[test]
    fn a_removal_that_fails_after_the_entry_is_gone_stores_zero() {
        let scratch = Scratch::new("disable-fails-entry-gone");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            fail_disable: vec![NORMAL],
            present_after_failed_disable: Some(false),
            ..FakeOs::with(&[NORMAL])
        };

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );

        assert_eq!(stored(&host), 0, "the setting follows the entry that is gone");
        assert!(!startup_info(&host, exe(), &os, false, None).entry_present);
    }

    #[test]
    fn a_removal_that_fails_with_the_entry_still_there_leaves_the_setting_alone() {
        let scratch = Scratch::new("disable-fails-entry-there");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            fail_disable: vec![NORMAL],
            present_after_failed_disable: Some(true),
            ..FakeOs::with(&[NORMAL])
        };

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Failed
        );

        assert_eq!(stored(&host), 1);
    }

    #[test]
    fn a_task_that_can_be_neither_removed_nor_read_keeps_scheduler_stored() {
        let scratch = Scratch::new("task-unreadable-none");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs {
            fail_disable: vec![SCHEDULER],
            unreadable: vec![SCHEDULER],
            ..FakeOs::with(&[SCHEDULER])
        };

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Failed,
            "a task that cannot be read is not a task that is gone"
        );

        assert_eq!(stored(&host), 3);
        assert!(os.has(SCHEDULER));
    }

    #[test]
    fn normal_after_a_task_that_can_be_neither_removed_nor_read_takes_the_run_value_back() {
        let scratch = Scratch::new("task-unreadable-normal");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs {
            fail_disable: vec![SCHEDULER],
            unreadable: vec![SCHEDULER],
            ..FakeOs::with(&[SCHEDULER])
        };

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Failed);

        assert_eq!(stored(&host), 3);
        assert_eq!(
            os.calls(),
            [("enable", NORMAL), ("disable", SCHEDULER), ("disable", NORMAL)]
        );
        assert!(
            os.has(SCHEDULER) && !os.has(NORMAL),
            "the stored mode's entry is the only one"
        );
    }

    #[test]
    fn a_task_that_starts_another_path_and_cannot_be_removed_keeps_scheduler_stored() {
        let scratch = Scratch::new("task-elsewhere");
        let mut host = saved_host(&scratch, 3);
        let os = FakeOs {
            fail_disable: vec![SCHEDULER],
            elsewhere: vec![SCHEDULER],
            ..FakeOs::with(&[SCHEDULER])
        };

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Failed,
            "the task is still there, whatever it starts"
        );
        assert_eq!(stored(&host), 3);

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Failed);
        assert_eq!(stored(&host), 3);
        assert!(!os.has(NORMAL), "the new Run value is taken back");
    }

    #[test]
    fn a_removal_the_os_cannot_do_with_no_entry_there_is_no_failure() {
        // What an OS without a Task Scheduler would look like if its removal reported an error: nothing is there.
        let scratch = Scratch::new("removal-unsupported");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            fail_disable: vec![SCHEDULER],
            ..FakeOs::with(&[NORMAL])
        };

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Enabled);
        assert_eq!(stored(&host), 1);
        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );
        assert_eq!(stored(&host), 0);
        assert!(!os.has(NORMAL));
    }

    #[test]
    fn removing_a_task_where_the_os_has_no_task_scheduler_is_no_failure() {
        assert!(
            absent_where_unsupported(Err(PlatformError::Unsupported("scheduler startup"))).is_ok(),
            "no Task Scheduler, so nothing to remove"
        );
        assert!(absent_where_unsupported(Ok(())).is_ok());
        let failed = PlatformError::Failed {
            context: "startup task",
            message: "access denied".to_owned(),
        };
        assert!(
            absent_where_unsupported(Err(failed)).is_err(),
            "a removal the OS refused stays a failure"
        );
    }

    #[test]
    fn a_task_scheduler_that_cannot_be_asked_leaves_normal_and_none_working_while_scheduler_is_not_stored() {
        let scratch = Scratch::new("scheduler-unreachable");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs {
            fail_disable: vec![SCHEDULER],
            unreadable: vec![SCHEDULER],
            ..FakeOs::default()
        };

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Enabled);
        assert_eq!(stored(&host), 1);
        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );
        assert_eq!(stored(&host), 0);
    }

    #[test]
    fn a_stored_task_that_cannot_be_read_is_not_taken_back() {
        // The task was there before the request and cannot be read: the request fails at the read-back, and what it
        // takes back is only what it created.
        let mut host = unsaved_host_with(3);
        let os = FakeOs {
            unreadable: vec![SCHEDULER],
            ..FakeOs::with(&[SCHEDULER])
        };

        assert_eq!(
            set_startup(SCHEDULER, exe(), &os, &mut host),
            StartupChange::EntryNotKept
        );

        assert_eq!(os.calls(), [("enable", SCHEDULER)], "nothing is removed");
        assert!(os.has(SCHEDULER), "the entry that was there before the request stays");
    }

    #[test]
    fn a_write_that_fails_with_the_entry_present_afterwards_stores_one() {
        let scratch = Scratch::new("enable-fails-entry-there");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs {
            fail_enable: vec![NORMAL],
            present_after_failed_enable: Some(true),
            ..FakeOs::default()
        };

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Enabled);

        assert_eq!(stored(&host), 1, "the setting follows the entry that is there");
    }

    #[test]
    fn a_setting_that_cannot_be_saved_takes_the_new_entry_back() {
        let mut host = unsaved_host();
        let os = FakeOs::default();

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Failed);

        assert_eq!(
            os.calls(),
            [("enable", NORMAL), ("disable", SCHEDULER), ("disable", NORMAL)]
        );
        assert!(!os.has(NORMAL), "no entry without the setting");
    }

    #[test]
    fn a_setting_that_cannot_be_saved_keeps_an_entry_that_was_there() {
        let mut host = unsaved_host();
        let os = FakeOs::with(&[NORMAL]);

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Failed);

        assert!(os.has(NORMAL), "the entry of an earlier Normal stays");
    }

    #[test]
    fn a_setting_that_cannot_be_saved_puts_the_removed_entry_back() {
        let mut host = unsaved_host();
        let os = FakeOs::with(&[NORMAL]);

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Failed);

        assert!(os.has(NORMAL), "the stored mode's entry is back");
        assert!(!os.has(SCHEDULER), "the new task is taken back");
    }

    #[test]
    fn a_removal_whose_setting_cannot_be_saved_puts_the_entries_back() {
        let mut host = unsaved_host();
        let os = FakeOs::with(&[NORMAL]);

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Failed
        );

        assert_eq!(os.calls().last(), Some(&("enable", NORMAL)));
        assert!(os.has(NORMAL));
    }

    #[test]
    fn the_info_carries_the_stored_mode_the_os_flags_the_legacy_answer_and_the_refusal() {
        let scratch = Scratch::new("info");
        let host = saved_host(&scratch, 3);
        let os = FakeOs {
            disabled: vec![SCHEDULER],
            ..FakeOs::default()
        };

        let info = startup_info(&host, exe(), &os, true, Some(StartupRefusal::SchedulerFailed));

        assert_eq!(
            info,
            StartupInfo {
                mode: SCHEDULER,
                entry_present: false,
                disabled_by_os: true,
                legacy_entry: true,
                refusal: Some(StartupRefusal::SchedulerFailed),
            }
        );
    }

    #[test]
    fn scheduler_task_disabled_by_the_os_is_reported() {
        let scratch = Scratch::new("scheduler-disabled");
        let host = saved_host(&scratch, 3);
        let os = FakeOs {
            disabled: vec![SCHEDULER],
            ..FakeOs::with(&[SCHEDULER])
        };

        let info = startup_info(&host, exe(), &os, false, None);

        assert_eq!(
            info,
            StartupInfo {
                mode: SCHEDULER,
                entry_present: true,
                disabled_by_os: true,
                legacy_entry: false,
                refusal: None,
            }
        );
    }

    #[test]
    fn scheduler_without_its_task_reports_no_entry() {
        let scratch = Scratch::new("scheduler-missing");
        let host = saved_host(&scratch, 3);
        // The Run value of Normal is there, the task is not: only the stored mode's entry counts.
        let os = FakeOs::with(&[NORMAL]);

        let info = startup_info(&host, exe(), &os, false, None);

        assert_eq!(info.mode, SCHEDULER);
        assert!(!info.entry_present, "{info:?}");
        assert!(!info.disabled_by_os, "{info:?}");
    }

    #[test]
    fn only_the_failures_with_a_text_of_their_own_become_a_refusal() {
        assert_eq!(
            startup_refusal_of(StartupChange::SchedulerFailed),
            Some(StartupRefusal::SchedulerFailed)
        );
        assert_eq!(
            startup_refusal_of(StartupChange::EntryNotKept),
            Some(StartupRefusal::EntryNotKept)
        );
        for change in [
            StartupChange::Enabled,
            StartupChange::Scheduled,
            StartupChange::Disabled,
            StartupChange::Refused,
            StartupChange::Failed,
        ] {
            assert_eq!(startup_refusal_of(change), None, "{change:?}");
        }
    }
}

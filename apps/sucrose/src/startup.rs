//! Starting with the OS, the service's side (TRAY-03, TRAY-04, D-08, D-35): what a `SetStartup` request does to Sucrose's
//! own start entries and the settings, and what the Portal is told afterwards.
//!
//! Normal (the Run value; on macOS the login item inside the app or a LaunchAgent file, D-07, D-50), Scheduler (the task `\Sucrose\Sucrose.Service`) and Priority (Sucrose's path in the machine-wide
//! Winlogon `Userinit` value, D-36) work. Exactly one entry stays after a change, the chosen mode's: the new entry is
//! written first, the other modes' entries are removed after, so a failure never leaves the machine without the stored
//! mode's entry. Priority is the one entry behind a permission prompt: writing or removing its token runs the typed
//! elevated verb through the OS's own prompt, so it is only asked for when it matters (a token that is not there is
//! never removed), a refused prompt changes nothing and ends as [`StartupChange::UacRefused`], and the cheap entries
//! are changed before the one that asks.
//! The entries are always the service's own executable, never text from a client (T-03-54), and the C# entries (the
//! Run value `Sucrose` and the task `\Sucrose\Autorun for Sucrose`) are never touched (T-03-55, T-05-16).
//!
//! Nothing here asks the OS on the service's loop thread: a Task Scheduler call has no time limit, and a mode behind a
//! permission prompt waits for the user. A request is three steps on two threads. The loop ([`StartupRequests`]) hands
//! the OS steps to a short-lived worker ([`StartupWork`], carried out by [`run`]); the worker reports them done
//! ([`StartupDone`]); the loop saves the setting, and when the save fails the worker takes the OS steps back. One
//! request runs at a time, and the loop answers from what the workers read. A read that was ordered before a request
//! started or ended is older than what that request read back, so what it says about the entry is dropped
//! ([`ReadStamp`]).

use std::path::Path;

use sucrose_ipc::portal::{StartupInfo, StartupMode, StartupRefusal};
use sucrose_platform::{
    AutostartState, ElevateError, ElevatedVerb, PlatformError,
    autostart::{OFF_ENTRY_STAYS, SCHEDULER_TASK},
};

use crate::settings_host::SettingsHost;

/// The modes that have an entry of Sucrose's own, in the order a change looks at them. Priority is last: its removal
/// asks the user, so the entries that do not are changed before it.
const OWNED_MODES: [StartupMode; 3] = [StartupMode::Normal, StartupMode::Scheduler, StartupMode::Priority];

/// What the OS side of startup does. The service uses [`SystemStartup`]; the tests use a fake, so the decisions are
/// checked without touching the registry or the Task Scheduler. Every call can block, so the service makes them on a
/// worker thread only ([`run`]).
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
    /// Whether an entry that the OS reports as turned off right after it was written is kept: on macOS it waits for the
    /// person's approval and is shown with a note (D-19); elsewhere it is taken back.
    fn off_entry_stays(&self) -> bool {
        OFF_ENTRY_STAYS
    }
    /// At the service's start on macOS: a LaunchAgent file beside a registered login item goes and, while Normal is
    /// stored, a file gives way to the item when macOS takes it now, or is written again when the program it names is
    /// gone. Nothing elsewhere, and nothing while the data folder is overridden.
    fn repair(&self, _exe: &Path, _normal_stored: bool) {}
}

/// The start entries of this OS.
pub struct SystemStartup;

impl StartupOs for SystemStartup {
    fn repair(&self, exe: &Path, normal_stored: bool) {
        sucrose_platform::repair_autostart(exe, normal_stored);
    }

    fn enable(&self, mode: StartupMode, exe: &Path) -> Result<(), PlatformError> {
        match mode {
            StartupMode::Normal => sucrose_platform::enable_autostart(exe),
            StartupMode::Scheduler => sucrose_platform::enable_scheduler_task(SCHEDULER_TASK, exe),
            // The helper (sucrose-elevate.exe beside the service, D-054) adds `sucrose.exe` of its own folder, which is
            // `exe`; no path is passed to it.
            StartupMode::Priority => {
                sucrose_platform::run_elevated(ElevatedVerb::UserinitAdd).map_err(PlatformError::from)
            }
            StartupMode::None => Err(PlatformError::Unsupported("this startup mode")),
        }
    }

    fn disable(&self, mode: StartupMode) -> Result<(), PlatformError> {
        match mode {
            StartupMode::Normal => sucrose_platform::disable_autostart(),
            StartupMode::Scheduler => {
                absent_where_unsupported(sucrose_platform::disable_scheduler_task(SCHEDULER_TASK))
            }
            StartupMode::Priority => {
                sucrose_platform::run_elevated(ElevatedVerb::UserinitRemove).map_err(PlatformError::from)
            }
            StartupMode::None => Ok(()),
        }
    }

    fn state(&self, mode: StartupMode, exe: &Path) -> AutostartState {
        match mode {
            StartupMode::Normal => sucrose_platform::autostart_state(exe),
            StartupMode::Scheduler => sucrose_platform::scheduler_task_state(SCHEDULER_TASK, exe),
            StartupMode::Priority => sucrose_platform::userinit_state(exe),
            StartupMode::None => AutostartState::default(),
        }
    }

    fn exists(&self, mode: StartupMode, exe: &Path) -> Result<bool, PlatformError> {
        match mode {
            // The Run value keeps its Phase 3 read: there when it starts `exe`, and an unreadable key counts as absent.
            StartupMode::Normal => Ok(sucrose_platform::autostart_state(exe).entry_present),
            // A task of that name, whatever it starts; `Ok(false)` where there is no Task Scheduler.
            StartupMode::Scheduler => sucrose_platform::scheduler_task_exists(SCHEDULER_TASK),
            // The token in the Userinit value, read without elevation: `Ok(false)` where there is no such value, an
            // error when the read itself fails, so [`present`] lets the stored mode decide instead of reading "cannot
            // say" as "gone" for the one machine-wide entry.
            StartupMode::Priority => sucrose_platform::userinit_exists(exe),
            StartupMode::None => Ok(false),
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
    /// The user refused the OS's elevation prompt of Priority (adding or removing the token): nothing changed and the
    /// previous state stays.
    UacRefused,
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
        StartupChange::UacRefused => Some(StartupRefusal::UacRefused),
        StartupChange::SchedulerFailed => Some(StartupRefusal::SchedulerFailed),
        StartupChange::EntryNotKept => Some(StartupRefusal::EntryNotKept),
        StartupChange::Enabled | StartupChange::Scheduled | StartupChange::Disabled | StartupChange::Failed => None,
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

/// The stored startup mode.
fn stored_mode(host: &SettingsHost) -> StartupMode {
    StartupMode::from_run_startup(host.settings().general.run_startup)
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

/// Whether an entry of `mode` that was `was_present` before a request has to be removed by a call. Priority's entry costs
/// a permission prompt, so it is only removed when it is there; the others are removed whether or not they were seen
/// there, as a removal that finds nothing is free.
fn needs_removal(mode: StartupMode, was_present: bool) -> bool {
    mode != StartupMode::Priority || was_present
}

/// What a removal that failed (and left its entry in place) makes of the request: a refused permission prompt is not a
/// failure of the OS, the user chose.
fn removal_failure(error: &PlatformError) -> StartupChange {
    match error {
        PlatformError::Elevate(ElevateError::UacRefused) => StartupChange::UacRefused,
        _ => StartupChange::Failed,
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

/// Removes the entry a request created, when the request cannot end in it; an entry that was there before the request
/// is not `created` and stays (best effort: the caller already failed).
fn remove_created(os: &dyn StartupOs, created: Option<StartupMode>) {
    if let Some(mode) = created
        && let Err(error) = os.disable(mode)
    {
        tracing::warn!(%error, ?mode, "the new startup entry could not be taken back");
    }
}

/// A piece of work for the `startup-change` worker: the steps of a request that ask the OS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupWork {
    /// The OS steps of a request for `mode` while `stored` is the stored mode.
    Apply {
        /// The mode the request asks for.
        mode: StartupMode,
        /// The mode the settings hold.
        stored: StartupMode,
    },
    /// Takes the OS steps of a request back, because its setting could not be saved.
    TakeBack {
        /// What the request did.
        applied: Applied,
        /// The mode the settings still hold.
        stored: StartupMode,
    },
}

impl StartupWork {
    /// What the loop is told when the worker of this work died: the request ends as failed, with nothing known about
    /// the entries until the next read.
    pub fn lost(&self) -> StartupDone {
        let (Self::Apply { stored, .. } | Self::TakeBack { stored, .. }) = self;
        StartupDone::Unchanged {
            change: StartupChange::Failed,
            stored: *stored,
            state: AutostartState::default(),
        }
    }
}

/// The OS steps of a request, done: what they changed, so the loop can save the setting and, when that fails, the
/// worker can take them back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The mode the entries are in now.
    mode: StartupMode,
    /// The entry the request created: the chosen mode's, unless it was there before the request.
    created: Option<StartupMode>,
    /// The other modes' entries the request removed and that were there before it.
    removed: Vec<StartupMode>,
    /// What the OS says about the chosen mode's entry after the write (the read-back).
    state: AutostartState,
}

/// What the `startup-change` worker reports to the loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupDone {
    /// The entries are as the request wants them; the loop saves the setting next.
    Applied(Applied),
    /// The request changed nothing, or what it changed was taken back.
    Unchanged {
        /// Why.
        change: StartupChange,
        /// The mode the request found stored, which stays.
        stored: StartupMode,
        /// What the OS says about the entry of `stored` now.
        state: AutostartState,
    },
}

/// When a read of the entries was ordered, counted in startup requests: [`StartupRequests`] advances it when a request
/// starts and when it ends, and hands the current one to every read it orders. A read with an older stamp was ordered
/// before a request changed the entries, so what that request read back is newer than what the read saw.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadStamp(u64);

/// What the `startup-legacy` worker reads about Sucrose's own entry of `stored`. At the service's start (`repair`) the
/// entry is put right first, so what is read is what stays.
pub fn read_entry(os: &dyn StartupOs, stored: StartupMode, exe: &Path, repair: bool) -> AutostartState {
    if repair {
        os.repair(exe, stored == StartupMode::Normal);
    }
    os.state(stored, exe)
}

/// What the `startup-legacy` worker read for a `RefreshStartup` or at the service's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupRead {
    /// The stored mode the entry was read for.
    pub stored: StartupMode,
    /// When the read was ordered: the stamp [`StartupRequests::refresh`] handed to the worker with `stored`.
    pub stamp: ReadStamp,
    /// What the OS says about Sucrose's own entry of that mode.
    pub state: AutostartState,
    /// Whether the C# app has a start entry.
    pub legacy: bool,
}

/// Carries out one piece of work against the OS. The service calls it on the `startup-change` worker, never on its
/// loop thread: every call of `os` can block. A mode with an entry writes it first, reads it back and removes the other
/// modes' entries; every failure on the way takes back what the request did, so the entries and the setting never
/// disagree.
pub fn run(work: StartupWork, exe: &Path, os: &dyn StartupOs) -> StartupDone {
    let (outcome, stored) = match work {
        StartupWork::Apply { mode, stored } => {
            let outcome = match mode {
                StartupMode::None => remove_all(stored, exe, os),
                StartupMode::Normal | StartupMode::Scheduler | StartupMode::Priority => choose(mode, stored, exe, os),
            };
            (outcome, stored)
        }
        StartupWork::TakeBack { applied, stored } => {
            // The order of a failed request: what it removed comes back first, then what it created goes.
            restore(os, exe, &applied.removed);
            remove_created(os, applied.created);
            (Err(StartupChange::Failed), stored)
        }
    };
    match outcome {
        Ok(applied) => StartupDone::Applied(applied),
        Err(change) => StartupDone::Unchanged {
            change,
            stored,
            state: os.state(stored, exe),
        },
    }
}

/// None: every entry of Sucrose's own goes; the setting becomes 0 on the loop.
fn remove_all(stored: StartupMode, exe: &Path, os: &dyn StartupOs) -> Result<Applied, StartupChange> {
    let before: Vec<(StartupMode, bool)> = OWNED_MODES
        .iter()
        .map(|owned| (*owned, present(os, *owned, exe, stored)))
        .collect();
    let mut removed: Vec<StartupMode> = Vec::new();
    for (owned, was_present) in &before {
        if needs_removal(*owned, *was_present)
            && let Err(error) = os.disable(*owned)
        {
            if present(os, *owned, exe, stored) {
                tracing::warn!(%error, mode = ?owned, "the startup entry could not be removed");
                restore(os, exe, &removed);
                return Err(removal_failure(&error));
            }
            tracing::warn!(%error, mode = ?owned, "the OS reported an error but the startup entry is gone, so the setting follows it");
        }
        if *was_present {
            removed.push(*owned);
        }
    }
    Ok(Applied {
        mode: StartupMode::None,
        created: None,
        removed,
        state: AutostartState::default(),
    })
}

/// Removes every start entry of Sucrose's own that exists, one result per mode, for the Round E installer's migration
/// (D-05) and its uninstaller (D-10): the Run value and its Task Manager flag, the task `\Sucrose\Sucrose.Service`, and
/// Sucrose's token in the Userinit value. Only the last asks the user (a UAC prompt), so it is only removed when the
/// token is there; a token that cannot be read is tried, as the removal of an absent token writes nothing. The C# entries
/// are never touched. A call can wait for that prompt: it belongs on a worker, never on a loop.
#[allow(
    dead_code,
    reason = "called by the Round E installer migration (D-05) and uninstaller (D-10)"
)]
pub fn remove_all_startup_entries(os: &dyn StartupOs, exe: &Path) -> Vec<(StartupMode, Result<(), PlatformError>)> {
    OWNED_MODES
        .iter()
        .map(|mode| {
            let there = os.exists(*mode, exe).unwrap_or(true);
            let result = if needs_removal(*mode, there) {
                os.disable(*mode)
            } else {
                Ok(())
            };
            (*mode, result)
        })
        .collect()
}

/// Normal or Scheduler: the chosen mode's entry first; the setting follows on the loop.
fn choose(mode: StartupMode, stored: StartupMode, exe: &Path, os: &dyn StartupOs) -> Result<Applied, StartupChange> {
    let failed = if mode == StartupMode::Scheduler {
        StartupChange::SchedulerFailed
    } else {
        StartupChange::Failed
    };
    // The entry this request creates goes again when the request cannot end in it; one that was there stays.
    let created = (!present(os, mode, exe, stored)).then_some(mode);
    let others: Vec<(StartupMode, bool)> = OWNED_MODES
        .iter()
        .filter(|owned| **owned != mode)
        .map(|owned| (*owned, present(os, *owned, exe, stored)))
        .collect();

    // 1. The new entry, written again when it is already there (create or update, never a second one). A write can
    // fail half-way, so after an error the state the OS reports decides; an entry that cannot be read is not there.
    // Priority's entry is the token in the machine-wide value: when it is there already there is nothing to write, and the
    // write would only ask the user again for the same result.
    let write_needed = mode != StartupMode::Priority || created.is_some();
    if write_needed && let Err(error) = os.enable(mode, exe) {
        match &error {
            // The user chose: nothing was written, so there is nothing to take back.
            PlatformError::Elevate(ElevateError::UacRefused) => {
                tracing::info!(?mode, "the elevation prompt was refused, nothing changed");
                return Err(StartupChange::UacRefused);
            }
            // The elevated step wrote the entry, the OS did not keep it, and the original value was written again.
            PlatformError::Elevate(ElevateError::NotKept) => {
                tracing::warn!(
                    ?mode,
                    "the OS did not keep the new startup entry, the original was written again"
                );
                return Err(StartupChange::EntryNotKept);
            }
            _ => {}
        }
        if !os.state(mode, exe).entry_present {
            tracing::warn!(%error, ?mode, "the startup entry could not be written");
            return Err(failed);
        }
        tracing::warn!(%error, ?mode, "the OS reported an error but the startup entry is there, so the setting follows it");
    }

    // 2. The read-back: what the OS keeps is what counts.
    let after = os.state(mode, exe);
    if !after.entry_present || (after.disabled_by_os && !os.off_entry_stays()) {
        tracing::warn!(?mode, ?after, "the OS did not keep the new startup entry");
        remove_created(os, created);
        return Err(StartupChange::EntryNotKept);
    }

    // 3. The other modes' entries go.
    let mut removed: Vec<StartupMode> = Vec::new();
    for (other, other_was_present) in &others {
        if needs_removal(*other, *other_was_present)
            && let Err(error) = os.disable(*other)
        {
            if present(os, *other, exe, stored) {
                tracing::warn!(%error, mode = ?other, "the previous startup entry could not be removed");
                restore(os, exe, &removed);
                remove_created(os, created);
                return Err(removal_failure(&error));
            }
            tracing::warn!(%error, mode = ?other, "the OS reported an error but the startup entry is gone, so the setting follows it");
        }
        if *other_was_present {
            removed.push(*other);
        }
    }

    // 4. The setting: saved by the loop ([`StartupRequests::on_done`]), which sends the request back here as
    // [`StartupWork::TakeBack`] when the save fails.
    Ok(Applied {
        mode,
        created,
        removed,
        state: after,
    })
}

/// Whether the login item macOS newly took really starts Sucrose (macOS, D-079). Registering it runs `sucrose --login`
/// at once, which tells the running service. macOS can call an item enabled that launchd cannot start: then no such
/// word comes, and the LaunchAgent file takes the item's place. The service looks once for each registration.
#[derive(Debug, Default)]
pub struct LoginCheck {
    /// A login start made this service: the entry that did works, nothing is checked.
    started_by_login: bool,
    /// A login start reached the service since the last work that may register was ordered.
    reached: bool,
    state: LoginCheckState,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum LoginCheckState {
    #[default]
    Idle,
    /// The item was registered and its login start is waited for.
    Waiting,
    /// The file is being written in the item's place.
    Replacing,
}

impl LoginCheck {
    /// The check of a service; `started_by_login` when a login start made it.
    pub fn new(started_by_login: bool) -> Self {
        Self {
            started_by_login,
            ..Self::default()
        }
    }

    /// Work that may register the item goes to its worker: a login start from now on counts for it, also one that comes
    /// before the worker's answer. `true` when the wait for an earlier registration ends by this and its timer has to
    /// stop.
    pub fn ordered(&mut self) -> bool {
        self.reached = false;
        self.stop_waiting()
    }

    /// A `sucrose --login` reached the service. `true` when a wait ends by it and its timer has to stop.
    pub fn login_start(&mut self) -> bool {
        self.reached = true;
        self.stop_waiting()
    }

    /// Work ended; `registered`: macOS newly took the item and called it enabled. `true` when the wait starts.
    pub fn registered(&mut self, registered: bool) -> bool {
        if !registered || self.started_by_login || self.reached || self.state != LoginCheckState::Idle {
            return false;
        }
        self.state = LoginCheckState::Waiting;
        true
    }

    /// The wait is over. `true` when the file has to take the item's place: the wait still ran and Normal startup is
    /// still the stored mode (`normal_stored`).
    pub fn waited(&mut self, normal_stored: bool) -> bool {
        if self.state != LoginCheckState::Waiting {
            return false;
        }
        self.state = if normal_stored {
            LoginCheckState::Replacing
        } else {
            LoginCheckState::Idle
        };
        normal_stored
    }

    /// The file is written, or could not be.
    pub fn replaced(&mut self) {
        if self.state == LoginCheckState::Replacing {
            self.state = LoginCheckState::Idle;
        }
    }

    /// Whether the service must not leave yet: a start at login that may not work would stay as it is.
    pub fn holds_exit(&self) -> bool {
        self.state != LoginCheckState::Idle
    }

    fn stop_waiting(&mut self) -> bool {
        let waited = self.state == LoginCheckState::Waiting;
        if waited {
            self.state = LoginCheckState::Idle;
        }
        waited
    }
}

/// The loop's side of startup with the OS: which request is on a worker, and what the workers last read. The loop
/// thread itself never asks the OS, so nothing here blocks it.
#[derive(Debug, Default)]
pub struct StartupRequests {
    /// The last answer about the C# entry (it is looked up only when the General page opens, never polled).
    legacy: bool,
    /// What a worker last read about the stored mode's own entry, with the mode it read it for.
    entry: Option<(StartupMode, AutostartState)>,
    /// Whether the OS steps of a request are on a worker.
    running: bool,
    /// The stamp of the reads ordered now. It advances when a request starts and when it ends.
    stamp: ReadStamp,
}

impl StartupRequests {
    /// Whether the OS steps of a request are on a worker. The service does not exit meanwhile: the entries the worker
    /// writes would be left without their setting.
    pub fn running(&self) -> bool {
        self.running
    }

    /// A `SetStartup` request for `mode`. `start` hands its OS steps to a worker and says whether the worker started;
    /// the answer then follows from [`Self::on_done`]. While another request runs, and when no worker can start, the
    /// request changes nothing and the answer, the stored mode, is returned here.
    pub fn request(
        &mut self,
        mode: StartupMode,
        host: &SettingsHost,
        start: impl FnOnce(StartupWork) -> bool,
    ) -> Option<StartupInfo> {
        if self.running {
            tracing::info!(?mode, "a startup request is running, this one changes nothing");
            return Some(self.info(host, None));
        }
        let stored = stored_mode(host);
        if start(StartupWork::Apply { mode, stored }) {
            self.running = true;
            self.advance();
            None
        } else {
            tracing::warn!(?mode, "no worker for the startup request, nothing changed");
            Some(self.info(host, None))
        }
    }

    /// A `RefreshStartup` request. `start` hands the read of the stored mode's entry and of the C# entry to a worker,
    /// with the stamp the worker puts into its [`StartupRead`], and says whether it started; the answer then follows
    /// from [`Self::on_read`]. While a request runs its answer is the answer (one sent now would be taken for the
    /// request's). Without a worker the last read is returned here.
    pub fn refresh(
        &mut self,
        host: &SettingsHost,
        start: impl FnOnce(StartupMode, ReadStamp) -> bool,
    ) -> Option<StartupInfo> {
        if self.running || start(stored_mode(host), self.stamp) {
            None
        } else {
            Some(self.info(host, None))
        }
    }

    /// A worker read the entries for a refresh. The answer, unless a request runs: then its answer carries what was
    /// read here. What the read says about Sucrose's own entry counts only when no request started or ended since the
    /// read was ordered. Otherwise the request read the entry back after the read saw it (the user chose the stored
    /// mode again to repair an entry that was turned off or missing, and the read still says so): the older state is
    /// dropped and the answer carries what the request read back. No request changes the C# entry, so that part of the
    /// read is kept.
    pub fn on_read(&mut self, read: StartupRead, host: &SettingsHost) -> Option<StartupInfo> {
        self.legacy = read.legacy;
        if read.stamp == self.stamp {
            self.remember(read.stored, read.state, host);
        } else {
            tracing::debug!(
                mode = ?read.stored,
                "a read of the startup entry is older than the last startup request, what the request read back stands"
            );
        }
        (!self.running).then(|| self.info(host, None))
    }

    /// The worker reported the OS steps of the request done. When they changed the entries the setting is saved here,
    /// on the loop; when the save fails `start` hands the request back to a worker to be taken back, and the answer
    /// follows from the next call. Returns what the request came to and what the Portal is told, once it has ended.
    pub fn on_done(
        &mut self,
        done: StartupDone,
        host: &mut SettingsHost,
        start: impl FnOnce(StartupWork) -> bool,
    ) -> Option<(StartupChange, StartupInfo)> {
        let change = match done {
            StartupDone::Unchanged { change, stored, state } => {
                self.remember(stored, state, host);
                change
            }
            StartupDone::Applied(applied) => {
                let stored = stored_mode(host);
                let mode = applied.mode;
                if let Err(reason) = host.update(|settings| settings.general.run_startup = run_startup_of(mode)) {
                    tracing::warn!(%reason, "the startup setting could not be saved");
                    if start(StartupWork::TakeBack { applied, stored }) {
                        // Still running: the answer follows when the entries are back as they were.
                        return None;
                    }
                    tracing::error!(
                        ?mode,
                        "no worker to take the startup entries back: they stay as the request left them"
                    );
                    StartupChange::Failed
                } else {
                    self.entry = Some((mode, applied.state));
                    match mode {
                        StartupMode::None => {
                            tracing::info!("startup entries removed");
                            StartupChange::Disabled
                        }
                        StartupMode::Scheduler => {
                            tracing::info!(?mode, "startup entry written");
                            StartupChange::Scheduled
                        }
                        StartupMode::Normal | StartupMode::Priority => {
                            tracing::info!(?mode, "startup entry written");
                            StartupChange::Enabled
                        }
                    }
                }
            }
        };
        self.running = false;
        self.advance();
        Some((change, self.info(host, startup_refusal_of(change))))
    }

    /// A request started or ended: every read ordered before now is older than what the request reads back.
    fn advance(&mut self) {
        self.stamp.0 += 1;
    }

    /// Keeps what a worker read about the entry of `mode`. A read for a mode that is no longer the stored one (the mode
    /// changed while the worker read) says nothing about the stored mode's entry and is dropped.
    fn remember(&mut self, mode: StartupMode, state: AutostartState, host: &SettingsHost) {
        if mode == stored_mode(host) {
            self.entry = Some((mode, state));
        }
    }

    /// What the Portal is told: the stored mode with what a worker last read about Sucrose's own entry of that mode,
    /// the last answer about the C# entry, and `refusal`, why the request this answers did not take effect.
    fn info(&self, host: &SettingsHost, refusal: Option<StartupRefusal>) -> StartupInfo {
        let mode = stored_mode(host);
        let state = self
            .entry
            .filter(|(read_for, _)| *read_for == mode)
            .map(|(_, state)| state)
            .unwrap_or_default();
        StartupInfo {
            mode,
            entry_present: state.entry_present,
            disabled_by_os: state.disabled_by_os,
            legacy_entry: self.legacy,
            refusal,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, fs, path::PathBuf, sync::mpsc, thread, time::Duration};

    use super::*;

    /// How long a test waits for its worker thread.
    const WAIT: Duration = Duration::from_secs(10);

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
    const PRIORITY: StartupMode = StartupMode::Priority;

    /// An OS that remembers what it was asked and can be told to fail, per mode.
    #[derive(Default)]
    struct FakeOs {
        present: RefCell<Vec<StartupMode>>,
        /// The modes whose entry the OS reports as turned off.
        disabled: Vec<StartupMode>,
        /// What an OS does that keeps such an entry (macOS): the rule of this one, whatever the tests run on.
        keeps_off_entries: bool,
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
        /// The modes whose elevation prompt the user refuses: their `enable` and `disable` change nothing and fail.
        uac_refused: Vec<StartupMode>,
        /// The modes whose write the OS did not keep: `enable` fails and the original value is back.
        not_kept: Vec<StartupMode>,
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
            if self.uac_refused.contains(&mode) {
                return Err(ElevateError::UacRefused.into());
            }
            if self.not_kept.contains(&mode) {
                return Err(ElevateError::NotKept.into());
            }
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
            if self.uac_refused.contains(&mode) {
                return Err(ElevateError::UacRefused.into());
            }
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

        fn off_entry_stays(&self) -> bool {
            self.keeps_off_entries
        }

        /// Writes a missing Normal entry again while Normal is stored, as the repair does with a file that names an old
        /// place.
        fn repair(&self, _: &Path, normal_stored: bool) {
            let told = if normal_stored { NORMAL } else { StartupMode::None };
            self.calls.borrow_mut().push(("repair", told));
            if normal_stored {
                self.set(NORMAL, true);
            }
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

    /// A request carried out at once, in the steps the service takes: the OS steps of [`run`] (the worker's part), the
    /// save in [`StartupRequests::on_done`] (the loop's part) and, when the save fails, the take-back on the worker.
    fn answer(
        requests: &mut StartupRequests,
        mode: StartupMode,
        exe: &Path,
        os: &dyn StartupOs,
        host: &mut SettingsHost,
    ) -> (StartupChange, StartupInfo) {
        let mut queue: Vec<StartupWork> = Vec::new();
        let now = requests.request(mode, host, |work| {
            queue.push(work);
            true
        });
        assert_eq!(now, None, "the answer follows the worker");
        loop {
            let work = queue
                .pop()
                .expect("a request that is not answered has work for its worker");
            let done = run(work, exe, os);
            let ended = requests.on_done(done, host, |work| {
                queue.push(work);
                true
            });
            if let Some(ended) = ended {
                assert!(!requests.running(), "an answered request no longer runs");
                return ended;
            }
        }
    }

    /// What a request for `mode` comes to.
    fn set_startup(mode: StartupMode, exe: &Path, os: &dyn StartupOs, host: &mut SettingsHost) -> StartupChange {
        answer(&mut StartupRequests::default(), mode, exe, os, host).0
    }

    /// The read a refresh orders now: the stored mode and the stamp the worker is given.
    fn ordered(requests: &mut StartupRequests, host: &SettingsHost) -> (StartupMode, ReadStamp) {
        let mut asked = None;
        let now = requests.refresh(host, |stored, stamp| {
            asked = Some((stored, stamp));
            true
        });
        assert_eq!(now, None, "the answer follows the read");
        asked.expect("the read was started")
    }

    /// What a refresh tells the Portal: the worker's read, then the loop's answer.
    fn startup_info(host: &SettingsHost, exe: &Path, os: &dyn StartupOs, legacy: bool) -> StartupInfo {
        let mut requests = StartupRequests::default();
        let (stored, stamp) = ordered(&mut requests, host);
        let read = StartupRead {
            stored,
            stamp,
            state: os.state(stored, exe),
            legacy,
        };
        requests.on_read(read, host).expect("a refresh is answered by its read")
    }

    /// A fake whose write waits until the test lets it go on.
    struct BlockingOs {
        inner: FakeOs,
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
    }

    impl StartupOs for BlockingOs {
        fn enable(&self, mode: StartupMode, exe: &Path) -> Result<(), PlatformError> {
            let _ = self.entered.send(());
            let _ = self.release.recv();
            self.inner.enable(mode, exe)
        }

        fn disable(&self, mode: StartupMode) -> Result<(), PlatformError> {
            self.inner.disable(mode)
        }

        fn state(&self, mode: StartupMode, exe: &Path) -> AutostartState {
            self.inner.state(mode, exe)
        }

        fn exists(&self, mode: StartupMode, exe: &Path) -> Result<bool, PlatformError> {
            self.inner.exists(mode, exe)
        }
    }

    #[test]
    fn an_item_that_starts_nothing_gives_way_to_the_file_once() {
        let mut check = LoginCheck::new(false);
        // Nothing was newly registered: nothing is waited for.
        check.ordered();
        assert!(!check.registered(false) && !check.holds_exit());

        // Registered and no login start: the file takes its place, once for this registration.
        check.ordered();
        assert!(check.registered(true));
        assert!(check.holds_exit());
        assert!(check.waited(true));
        assert!(!check.waited(true));
        assert!(check.holds_exit(), "the file is still being written");
        check.replaced();
        assert!(!check.holds_exit());
        assert!(!check.waited(true));

        // A login start in time ends the wait, after the worker's answer or before it.
        check.ordered();
        assert!(check.registered(true));
        assert!(check.login_start());
        assert!(!check.waited(true) && !check.holds_exit());
        check.ordered();
        assert!(!check.login_start());
        assert!(!check.registered(true));

        // Startup turned off meanwhile: nothing is written.
        check.ordered();
        assert!(check.registered(true));
        assert!(!check.waited(false) && !check.holds_exit());

        // A new request ends the wait for the earlier one.
        check.ordered();
        assert!(check.registered(true));
        assert!(check.ordered());
        assert!(!check.waited(true));
    }

    #[test]
    fn a_service_a_login_start_made_checks_nothing() {
        let mut check = LoginCheck::new(true);
        check.ordered();
        assert!(!check.registered(true));
        assert!(!check.waited(true) && !check.holds_exit());
    }

    #[test]
    fn normal_writes_the_entry_and_stores_one() {
        let scratch = Scratch::new("normal");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs::default();

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::Enabled);

        assert_eq!(stored(&host), 1);
        assert_eq!(os.calls(), [("enable", NORMAL), ("disable", SCHEDULER)]);
        assert!(startup_info(&host, exe(), &os, false).entry_present);
    }

    #[test]
    fn scheduler_writes_the_task_and_stores_three() {
        let scratch = Scratch::new("scheduler");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs::default();

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Scheduled);

        assert_eq!(stored(&host), 3);
        assert!(os.has(SCHEDULER) && !os.has(NORMAL));
        let info = startup_info(&host, exe(), &os, false);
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
        assert!(!startup_info(&host, exe(), &os, false).entry_present);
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
    fn priority_from_normal_adds_the_token_then_removes_the_run_value() {
        let scratch = Scratch::new("priority-from-normal");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs::with(&[NORMAL]);

        assert_eq!(set_startup(PRIORITY, exe(), &os, &mut host), StartupChange::Enabled);

        assert_eq!(stored(&host), 2);
        assert_eq!(
            os.calls(),
            [("enable", PRIORITY), ("disable", NORMAL), ("disable", SCHEDULER)],
            "the token first, the others after, and no prompt for a token that is not there"
        );
        assert!(os.has(PRIORITY) && !os.has(NORMAL), "exactly one entry, the chosen one");
    }

    #[test]
    fn priority_refused_keeps_the_run_value_and_run_startup() {
        let scratch = Scratch::new("priority-refused");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[NORMAL])
        };

        let change = set_startup(PRIORITY, exe(), &os, &mut host);

        assert_eq!(change, StartupChange::UacRefused);
        assert_eq!(startup_refusal_of(change), Some(StartupRefusal::UacRefused));
        assert_eq!(stored(&host), 1, "RunStartup stays");
        assert!(os.has(NORMAL), "the Run value stays");
        assert_eq!(os.calls(), [("enable", PRIORITY)], "nothing else is written or removed");
    }

    #[test]
    fn leaving_priority_refused_takes_the_task_back() {
        let scratch = Scratch::new("leaving-priority-refused");
        let mut host = saved_host(&scratch, 2);
        let os = FakeOs {
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[PRIORITY])
        };

        let change = set_startup(SCHEDULER, exe(), &os, &mut host);

        assert_eq!(change, StartupChange::UacRefused);
        assert_eq!(stored(&host), 2, "RunStartup stays");
        assert!(os.has(PRIORITY), "the token stays");
        assert!(!os.has(SCHEDULER), "the task written first is taken back");
        assert_eq!(
            os.calls(),
            [
                ("enable", SCHEDULER),
                ("disable", NORMAL),
                ("disable", PRIORITY),
                ("disable", SCHEDULER)
            ],
            "the task, the cheap removal, the refused prompt, then the task goes again"
        );
    }

    #[test]
    fn priority_to_none_removes_the_token() {
        let scratch = Scratch::new("priority-to-none");
        let mut host = saved_host(&scratch, 2);
        let os = FakeOs::with(&[PRIORITY]);

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );

        assert_eq!(stored(&host), 0);
        assert!(!os.has(PRIORITY));
        assert_eq!(
            os.calls(),
            [("disable", NORMAL), ("disable", SCHEDULER), ("disable", PRIORITY)]
        );
    }

    #[test]
    fn priority_to_none_refused_changes_nothing() {
        let scratch = Scratch::new("priority-to-none-refused");
        let mut host = saved_host(&scratch, 2);
        let os = FakeOs {
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[PRIORITY])
        };

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::UacRefused
        );

        assert_eq!(stored(&host), 2);
        assert!(os.has(PRIORITY));
    }

    #[test]
    fn priority_without_a_token_never_asks_for_a_prompt_on_other_changes() {
        let scratch = Scratch::new("no-token-no-prompt");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[NORMAL])
        };

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Scheduled);
        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );

        assert!(
            os.calls().iter().all(|call| *call != ("disable", PRIORITY)),
            "{:?}",
            os.calls()
        );
    }

    #[test]
    fn priority_chosen_again_with_its_token_there_asks_nothing() {
        let scratch = Scratch::new("priority-again");
        let mut host = saved_host(&scratch, 2);
        let os = FakeOs {
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[PRIORITY])
        };

        assert_eq!(set_startup(PRIORITY, exe(), &os, &mut host), StartupChange::Enabled);

        assert_eq!(stored(&host), 2);
        assert!(os.calls().iter().all(|call| call.0 != "enable"), "{:?}", os.calls());
    }

    #[test]
    fn priority_read_back_mismatch_is_entry_not_kept() {
        let scratch = Scratch::new("priority-not-kept");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            not_kept: vec![PRIORITY],
            ..FakeOs::with(&[NORMAL])
        };

        let change = set_startup(PRIORITY, exe(), &os, &mut host);

        assert_eq!(change, StartupChange::EntryNotKept);
        assert_eq!(startup_refusal_of(change), Some(StartupRefusal::EntryNotKept));
        assert_eq!(stored(&host), 1, "RunStartup stays");
        assert!(os.has(NORMAL));
        assert_eq!(
            os.calls(),
            [("enable", PRIORITY)],
            "the value was written back by the elevated step"
        );
    }

    #[test]
    fn remove_all_startup_entries_asks_for_uac_only_when_the_token_is_present() {
        // No token: the Run value and the task go without a prompt.
        let os = FakeOs {
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[NORMAL, SCHEDULER])
        };

        let results = remove_all_startup_entries(&os, exe());

        assert!(results.iter().all(|(_, result)| result.is_ok()), "{results:?}");
        assert_eq!(results.len(), 3, "one result per mode of Sucrose's own");
        assert!(!os.has(NORMAL) && !os.has(SCHEDULER));
        assert_eq!(os.calls(), [("disable", NORMAL), ("disable", SCHEDULER)], "no prompt");

        // With the token: its removal is asked for, once.
        let os = FakeOs::with(&[NORMAL, PRIORITY]);
        let results = remove_all_startup_entries(&os, exe());
        assert!(results.iter().all(|(_, result)| result.is_ok()), "{results:?}");
        assert!(!os.has(PRIORITY) && !os.has(NORMAL));
        assert_eq!(
            os.calls().iter().filter(|call| **call == ("disable", PRIORITY)).count(),
            1
        );

        // A refused prompt is that mode's own error and does not stop the others.
        let os = FakeOs {
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[NORMAL, PRIORITY])
        };
        let results = remove_all_startup_entries(&os, exe());
        assert!(!os.has(NORMAL), "the Run value went");
        assert!(os.has(PRIORITY), "the token stays");
        assert!(
            results
                .iter()
                .any(|(mode, result)| *mode == PRIORITY
                    && *result == Err(PlatformError::Elevate(ElevateError::UacRefused))),
            "{results:?}"
        );
    }

    #[test]
    fn a_stored_priority_whose_token_cannot_be_read_is_removed_before_none_is_stored() {
        // The Userinit value cannot be read (`exists` is an error): with Priority stored the token counts as there, so
        // None asks for its removal instead of storing 0 with the token left.
        let scratch = Scratch::new("priority-unreadable-none");
        let mut host = saved_host(&scratch, 2);
        let os = FakeOs {
            unreadable: vec![PRIORITY],
            ..FakeOs::with(&[PRIORITY])
        };

        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );

        assert_eq!(stored(&host), 0);
        assert!(!os.has(PRIORITY), "the token went");
        assert_eq!(
            os.calls(),
            [("disable", NORMAL), ("disable", SCHEDULER), ("disable", PRIORITY)],
            "the removal is asked for once, after the cheap ones"
        );
    }

    #[test]
    fn a_stored_priority_whose_token_can_be_neither_read_nor_removed_stays_stored() {
        // A refused prompt and a removal that failed both leave a token that cannot be read: it is not known to be gone,
        // so Priority stays stored.
        for (name, refused, expected) in [
            ("priority-unreadable-refused", true, StartupChange::UacRefused),
            ("priority-unreadable-failed", false, StartupChange::Failed),
        ] {
            let scratch = Scratch::new(name);
            let mut host = saved_host(&scratch, 2);
            let os = FakeOs {
                unreadable: vec![PRIORITY],
                uac_refused: if refused { vec![PRIORITY] } else { Vec::new() },
                fail_disable: if refused { Vec::new() } else { vec![PRIORITY] },
                ..FakeOs::with(&[PRIORITY])
            };

            assert_eq!(
                set_startup(StartupMode::None, exe(), &os, &mut host),
                expected,
                "{name}"
            );

            assert_eq!(stored(&host), 2, "{name}: RunStartup stays");
            assert!(os.has(PRIORITY), "{name}: the token stays");
        }

        // Leaving for another mode: the new entry is taken back and Priority stays.
        let scratch = Scratch::new("priority-unreadable-to-normal");
        let mut host = saved_host(&scratch, 2);
        let os = FakeOs {
            unreadable: vec![PRIORITY],
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[PRIORITY])
        };

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::UacRefused);

        assert_eq!(stored(&host), 2);
        assert!(os.has(PRIORITY) && !os.has(NORMAL), "the token is the only entry");
    }

    #[test]
    fn a_token_that_cannot_be_read_is_never_asked_for_while_another_mode_is_stored() {
        // Priority was never asked for here, so "cannot say" does not cost a prompt: the request goes on as before.
        let scratch = Scratch::new("priority-unreadable-not-stored");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs {
            unreadable: vec![PRIORITY],
            uac_refused: vec![PRIORITY],
            ..FakeOs::with(&[NORMAL])
        };

        assert_eq!(set_startup(SCHEDULER, exe(), &os, &mut host), StartupChange::Scheduled);
        assert_eq!(stored(&host), 3);
        assert_eq!(
            set_startup(StartupMode::None, exe(), &os, &mut host),
            StartupChange::Disabled
        );
        assert_eq!(stored(&host), 0);

        assert!(
            os.calls().iter().all(|call| *call != ("disable", PRIORITY)),
            "{:?}",
            os.calls()
        );
    }

    #[test]
    fn remove_all_startup_entries_tries_a_token_it_cannot_read() {
        // The Round E cleanup: a token that cannot be read is tried once, as the removal of an absent token writes nothing.
        let os = FakeOs {
            unreadable: vec![PRIORITY],
            ..FakeOs::with(&[NORMAL, PRIORITY])
        };

        let results = remove_all_startup_entries(&os, exe());

        assert!(results.iter().all(|(_, result)| result.is_ok()), "{results:?}");
        assert_eq!(
            os.calls().iter().filter(|call| **call == ("disable", PRIORITY)).count(),
            1,
            "{:?}",
            os.calls()
        );
        assert!(!os.has(PRIORITY) && !os.has(NORMAL));

        // A refusal there is reported for Priority, never as success.
        let os = FakeOs {
            unreadable: vec![PRIORITY],
            uac_refused: vec![PRIORITY],
            ..FakeOs::default()
        };
        let results = remove_all_startup_entries(&os, exe());
        assert_eq!(
            results.last(),
            Some(&(PRIORITY, Err(PlatformError::Elevate(ElevateError::UacRefused)))),
            "{results:?}"
        );
        assert_eq!(
            os.calls().iter().filter(|call| **call == ("disable", PRIORITY)).count(),
            1
        );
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
    fn the_repair_runs_before_the_state_is_read() {
        let os = FakeOs::default();

        // A read for the Portal repairs nothing.
        assert!(!read_entry(&os, NORMAL, exe(), false).entry_present);
        assert_eq!(os.calls(), []);

        // The read at the start sees what the repair left.
        assert!(read_entry(&os, NORMAL, exe(), true).entry_present);
        assert_eq!(os.calls(), [("repair", NORMAL)]);

        // With another stored mode the repair is told so, and writes nothing again.
        let os = FakeOs::default();
        assert!(!read_entry(&os, StartupMode::None, exe(), true).entry_present);
        assert_eq!(os.calls(), [("repair", StartupMode::None)]);
        assert!(!os.has(NORMAL));
    }

    #[test]
    fn an_entry_that_waits_for_approval_is_kept_on_macos() {
        let scratch = Scratch::new("waits-for-approval");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs {
            disabled: vec![NORMAL],
            keeps_off_entries: true,
            ..FakeOs::default()
        };

        let (change, told) = answer(&mut StartupRequests::default(), NORMAL, exe(), &os, &mut host);

        assert_eq!(change, StartupChange::Enabled);
        assert_eq!(stored(&host), 1);
        assert!(os.has(NORMAL), "the entry stays for the person to allow");
        assert!(told.disabled_by_os, "{told:?}");
        assert!(
            !os.calls().contains(&("disable", NORMAL)),
            "nothing is taken back: {:?}",
            os.calls()
        );
        // The rule of the real entries is the one of the OS the service runs on.
        assert_eq!(SystemStartup.off_entry_stays(), cfg!(target_os = "macos"));
    }

    #[test]
    fn an_entry_turned_off_by_windows_is_still_taken_back() {
        let scratch = Scratch::new("turned-off-by-windows");
        let mut host = saved_host(&scratch, 0);
        let os = FakeOs {
            disabled: vec![NORMAL],
            ..FakeOs::default()
        };

        assert_eq!(set_startup(NORMAL, exe(), &os, &mut host), StartupChange::EntryNotKept);

        assert_eq!(stored(&host), 0);
        assert!(!os.has(NORMAL), "the new entry was taken back");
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
        assert!(!startup_info(&host, exe(), &os, false).entry_present);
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
        let mut host = saved_host(&scratch, 3);
        // The task is there and turned off, and stays turned off when it is written again.
        let os = FakeOs {
            disabled: vec![SCHEDULER],
            ..FakeOs::with(&[SCHEDULER])
        };
        let mut requests = StartupRequests::default();
        // The General page opened: the worker found the C# entry.
        let read = StartupRead {
            stored: SCHEDULER,
            stamp: ReadStamp::default(),
            state: os.state(SCHEDULER, exe()),
            legacy: true,
        };
        let opened = StartupInfo {
            mode: SCHEDULER,
            entry_present: true,
            disabled_by_os: true,
            legacy_entry: true,
            refusal: None,
        };
        assert_eq!(requests.on_read(read, &host), Some(opened));

        let (change, info) = answer(&mut requests, SCHEDULER, exe(), &os, &mut host);

        assert_eq!(change, StartupChange::EntryNotKept);
        assert_eq!(
            info,
            StartupInfo {
                refusal: Some(StartupRefusal::EntryNotKept),
                ..opened
            },
            "the answer to a request keeps the last answer about the C# entry"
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

        let info = startup_info(&host, exe(), &os, false);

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

        let info = startup_info(&host, exe(), &os, false);

        assert_eq!(info.mode, SCHEDULER);
        assert!(!info.entry_present, "{info:?}");
        assert!(!info.disabled_by_os, "{info:?}");
    }

    #[test]
    fn a_request_returns_at_once_and_is_answered_only_when_its_worker_is_done() {
        let scratch = Scratch::new("blocking-write");
        let mut host = saved_host(&scratch, 0);
        let (entered_sender, entered) = mpsc::channel();
        let (release, release_receiver) = mpsc::channel();
        let (done_sender, done) = mpsc::channel();
        let mut requests = StartupRequests::default();

        // The worker is a thread, like the service's, with an OS whose write blocks.
        let now = requests.request(SCHEDULER, &host, |work| {
            thread::spawn(move || {
                let os = BlockingOs {
                    inner: FakeOs::default(),
                    entered: entered_sender,
                    release: release_receiver,
                };
                let _ = done_sender.send(run(work, exe(), &os));
            });
            true
        });

        assert_eq!(now, None, "the loop's side returns without the answer");
        assert!(requests.running());
        entered.recv_timeout(WAIT).expect("the worker reached the write");
        assert!(done.try_recv().is_err(), "nothing is reported while the write blocks");
        assert_eq!(stored(&host), 0, "nothing is saved before the OS steps are done");

        // A second request while the first runs is answered with the stored mode, and starts no second worker.
        let second = requests.request(NORMAL, &host, |_| panic!("no second worker while a request runs"));
        assert_eq!(
            second.map(|info| (info.mode, info.refusal)),
            Some((StartupMode::None, None))
        );
        // A refresh starts no read either: the answer of the request is its answer.
        assert_eq!(
            requests.refresh(&host, |_, _| panic!("no read while a request runs")),
            None
        );
        assert!(requests.running());

        release.send(()).expect("the worker waits for the release");
        let reported = done.recv_timeout(WAIT).expect("the worker reports");
        let (change, info) = requests
            .on_done(reported, &mut host, |_| panic!("nothing to take back"))
            .expect("the request ended");

        assert_eq!(change, StartupChange::Scheduled);
        assert_eq!(
            info,
            StartupInfo {
                mode: SCHEDULER,
                entry_present: true,
                disabled_by_os: false,
                legacy_entry: false,
                refusal: None,
            }
        );
        assert_eq!(stored(&host), 3);
        assert!(!requests.running());
    }

    #[test]
    fn a_request_without_a_worker_changes_nothing_and_is_answered_at_once() {
        let scratch = Scratch::new("no-worker");
        let host = saved_host(&scratch, 1);
        let mut requests = StartupRequests::default();

        let now = requests.request(SCHEDULER, &host, |_| false);

        assert_eq!(now.map(|info| (info.mode, info.refusal)), Some((NORMAL, None)));
        assert!(!requests.running());
        assert_eq!(stored(&host), 1);
    }

    #[test]
    fn a_refresh_without_a_worker_is_answered_from_the_last_read() {
        let scratch = Scratch::new("no-read-worker");
        let host = saved_host(&scratch, 3);
        let mut requests = StartupRequests::default();
        let read = StartupRead {
            stored: SCHEDULER,
            stamp: ReadStamp::default(),
            state: AutostartState {
                entry_present: true,
                ..AutostartState::default()
            },
            legacy: true,
        };
        let first = requests.on_read(read, &host);

        let again = requests.refresh(&host, |_, _| false);

        assert_eq!(again, first, "the last read is the answer");
        assert_eq!(
            again.map(|info| (info.mode, info.entry_present, info.legacy_entry)),
            Some((SCHEDULER, true, true))
        );
    }

    #[test]
    fn a_read_that_arrives_while_a_request_runs_waits_for_the_answer_of_the_request() {
        let scratch = Scratch::new("read-while-running");
        let mut host = saved_host(&scratch, 1);
        let os = FakeOs::with(&[NORMAL]);
        let mut requests = StartupRequests::default();
        let (read_for, stamp) = ordered(&mut requests, &host);
        let mut work = None;
        let now = requests.request(SCHEDULER, &host, |asked| {
            work = Some(asked);
            true
        });
        assert_eq!(now, None);

        // The read of the earlier refresh comes back first. Sent now, the Portal would take it for the answer to its
        // request (the stored mode is still Normal) and report a failed save.
        let read = StartupRead {
            stored: read_for,
            stamp,
            state: os.state(NORMAL, exe()),
            legacy: true,
        };
        assert_eq!(read_for, NORMAL);
        assert_eq!(requests.on_read(read, &host), None);

        let done = run(work.expect("the work of the request"), exe(), &os);
        let (change, info) = requests
            .on_done(done, &mut host, |_| panic!("nothing to take back"))
            .expect("the request ended");

        assert_eq!(change, StartupChange::Scheduled);
        assert_eq!(
            info,
            StartupInfo {
                mode: SCHEDULER,
                entry_present: true,
                disabled_by_os: false,
                legacy_entry: true,
                refusal: None,
            },
            "the answer of the request carries what the read found about the C# entry"
        );
    }

    #[test]
    fn a_read_for_a_mode_that_is_no_longer_stored_says_nothing_about_the_stored_mode() {
        let scratch = Scratch::new("stale-read");
        let mut host = saved_host(&scratch, 1);
        // The Run value is there and turned off; the task the request writes is not turned off.
        let os = FakeOs {
            disabled: vec![NORMAL],
            ..FakeOs::with(&[NORMAL])
        };
        let mut requests = StartupRequests::default();
        // A refresh read the Run value while Normal was stored ...
        let (read_for, stamp) = ordered(&mut requests, &host);
        let stale = StartupRead {
            stored: read_for,
            stamp,
            state: os.state(NORMAL, exe()),
            legacy: false,
        };
        assert_eq!(read_for, NORMAL);
        assert!(stale.state.disabled_by_os);
        // ... and comes back after a request made Scheduler the stored mode.
        assert_eq!(
            answer(&mut requests, SCHEDULER, exe(), &os, &mut host).0,
            StartupChange::Scheduled
        );

        let info = requests
            .on_read(stale, &host)
            .expect("a read is answered when no request runs");

        assert_eq!(
            (info.mode, info.entry_present, info.disabled_by_os),
            (SCHEDULER, true, false),
            "what the request read back about the task stands"
        );
    }

    #[test]
    fn a_read_ordered_before_a_request_for_the_stored_mode_does_not_replace_what_the_request_read_back() {
        let scratch = Scratch::new("stale-read-same-mode");
        let mut host = saved_host(&scratch, 1);
        let mut requests = StartupRequests::default();
        // The General page opened while the Run value was turned off, and the worker read that ...
        let (read_for, stamp) = ordered(&mut requests, &host);
        let stale = StartupRead {
            stored: read_for,
            stamp,
            state: AutostartState {
                entry_present: true,
                disabled_by_os: true,
                ..AutostartState::default()
            },
            legacy: true,
        };
        assert_eq!(read_for, NORMAL);
        // ... but before it reports, the user chooses Normal again, as the note says: the write turns the entry on.
        let os = FakeOs::with(&[NORMAL]);
        let healthy = StartupInfo {
            mode: NORMAL,
            entry_present: true,
            disabled_by_os: false,
            legacy_entry: false,
            refusal: None,
        };
        assert_eq!(
            answer(&mut requests, NORMAL, exe(), &os, &mut host),
            (StartupChange::Enabled, healthy)
        );

        // The old read arrives after the request ended. The stored mode is the one it was read for.
        let info = requests
            .on_read(stale, &host)
            .expect("a read is answered when no request runs");

        assert_eq!(
            info,
            StartupInfo {
                legacy_entry: true,
                ..healthy
            },
            "what the request read back stands, with what the read found about the C# entry"
        );
        assert_eq!(
            requests.refresh(&host, |_, _| false),
            Some(info),
            "and it is what later answers are made from"
        );
    }

    #[test]
    fn a_read_ordered_after_a_request_ended_replaces_what_the_request_read_back() {
        let scratch = Scratch::new("fresh-read-after-request");
        let mut host = saved_host(&scratch, 1);
        let mut requests = StartupRequests::default();
        let os = FakeOs::with(&[NORMAL]);
        assert_eq!(
            answer(&mut requests, NORMAL, exe(), &os, &mut host).0,
            StartupChange::Enabled
        );

        // The entry is turned off in Task Manager after the request, and the General page is opened again.
        let (read_for, stamp) = ordered(&mut requests, &host);
        let fresh = StartupRead {
            stored: read_for,
            stamp,
            state: AutostartState {
                entry_present: true,
                disabled_by_os: true,
                ..AutostartState::default()
            },
            legacy: false,
        };
        let info = requests
            .on_read(fresh, &host)
            .expect("a read is answered when no request runs");

        assert_eq!(
            (info.mode, info.entry_present, info.disabled_by_os),
            (NORMAL, true, true),
            "a read that is newer than the request is the answer"
        );
    }

    #[test]
    fn a_save_that_fails_keeps_the_request_running_until_its_entries_are_taken_back() {
        let mut host = unsaved_host();
        let os = FakeOs::default();
        let mut requests = StartupRequests::default();
        let mut queue: Vec<StartupWork> = Vec::new();
        let now = requests.request(NORMAL, &host, |work| {
            queue.push(work);
            true
        });
        assert_eq!(now, None);
        let applied = run(queue.remove(0), exe(), &os);
        assert!(os.has(NORMAL), "the entry is written before the setting is saved");

        // The loop cannot save: the request goes back to the worker and is not answered yet.
        let ended = requests.on_done(applied, &mut host, |work| {
            queue.push(work);
            true
        });

        assert_eq!(ended, None);
        assert!(
            requests.running(),
            "no other request starts and the service does not exit meanwhile"
        );
        assert!(matches!(queue.as_slice(), [StartupWork::TakeBack { .. }]), "{queue:?}");
        let taken_back = run(queue.remove(0), exe(), &os);
        let (change, info) = requests
            .on_done(taken_back, &mut host, |_| panic!("nothing more to take back"))
            .expect("the request ended");
        assert_eq!(change, StartupChange::Failed);
        assert_eq!(
            (info.mode, info.entry_present, info.refusal),
            (StartupMode::None, false, None)
        );
        assert!(!os.has(NORMAL), "no entry without the setting");
        assert!(!requests.running());
    }

    #[test]
    fn a_save_that_fails_with_no_worker_to_take_it_back_ends_the_request_as_failed() {
        let mut host = unsaved_host();
        let os = FakeOs::default();
        let mut requests = StartupRequests::default();
        let mut work = None;
        let now = requests.request(NORMAL, &host, |asked| {
            work = Some(asked);
            true
        });
        assert_eq!(now, None);
        let applied = run(work.expect("the work of the request"), exe(), &os);

        let ended = requests.on_done(applied, &mut host, |_| false);

        assert_eq!(
            ended.map(|(change, info)| (change, info.mode)),
            Some((StartupChange::Failed, StartupMode::None))
        );
        assert!(!requests.running(), "the request is over, so the next one can start");
    }

    #[test]
    fn a_worker_that_died_ends_its_request_as_failed_and_frees_the_next_one() {
        let scratch = Scratch::new("worker-died");
        let mut host = saved_host(&scratch, 1);
        let mut requests = StartupRequests::default();
        let mut work = None;
        let now = requests.request(SCHEDULER, &host, |asked| {
            work = Some(asked);
            true
        });
        assert_eq!(now, None);
        let lost = work.expect("the work of the request").lost();
        assert_eq!(
            lost,
            StartupDone::Unchanged {
                change: StartupChange::Failed,
                stored: NORMAL,
                state: AutostartState::default(),
            }
        );

        let ended = requests.on_done(lost, &mut host, |_| panic!("nothing to take back"));

        assert_eq!(
            ended.map(|(change, info)| (change, info.mode)),
            Some((StartupChange::Failed, NORMAL))
        );
        assert_eq!(stored(&host), 1);
        assert!(!requests.running());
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
            StartupChange::Failed,
        ] {
            assert_eq!(startup_refusal_of(change), None, "{change:?}");
        }
        assert_eq!(
            startup_refusal_of(StartupChange::UacRefused),
            Some(StartupRefusal::UacRefused)
        );
    }
}

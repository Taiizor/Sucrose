//! Hide desktop icons where the OS keeps them in a preference of its file manager that has to be given back (macOS:
//! Finder's `CreateDesktop`; D-23, D-42). The value from before is written to `Desktop/State.json` before the preference
//! changes, so that it survives a crash or a kill of the service ([`crate::desktop_state`]). Changing Finder takes seconds,
//! so a change runs on a thread of its own, one at a time in the order asked, and the service loop never waits for it; the
//! thread exists only while a request runs (D-008). Windows and Linux have no such preference: no keeper is made there and
//! the service sends its command as before.
//!
//! The value from before goes back when the Portal turns the toggle off, when Sucrose quits ([`IconsKeeper::quit`], with a
//! restart) and when the session ends ([`IconsKeeper::end_session`], the preference only: the file manager reads it at the
//! next login). A service that was killed leaves the record, and the next one judges it ([`IconsKeeper::adopt`]).

use std::{
    collections::VecDeque,
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
};

use crossbeam_channel::Sender;
use sucrose_ipc::portal::PortalEvent;
use sucrose_platform::{IconsSetting, Platform, PlatformError};

use crate::desktop_state;

/// The two calls of the OS the keeper makes ([`Platform::desktop_icons_setting`] and
/// [`Platform::write_desktop_icons_setting`]), so that the tests can stand in for Finder.
pub trait IconsOs: Send + Sync {
    /// What the preference says now.
    fn setting(&self) -> Option<IconsSetting>;

    /// Writes the preference and, with `restart`, restarts the file manager.
    fn write(&self, setting: IconsSetting, restart: bool) -> Result<(), PlatformError>;
}

/// The OS this service runs on.
struct SystemIcons(Box<dyn Platform>);

impl IconsOs for SystemIcons {
    fn setting(&self) -> Option<IconsSetting> {
        self.0.desktop_icons_setting()
    }

    fn write(&self, setting: IconsSetting, restart: bool) -> Result<(), PlatformError> {
        self.0.write_desktop_icons_setting(setting, restart)
    }
}

/// Where the answer to a change goes.
type Reply = Box<dyn FnOnce(PortalEvent) + Send>;

/// What tells the service loop that the value from before is back.
type Done = Box<dyn FnOnce() + Send>;

/// What the thread has to do.
enum Job {
    /// The Portal asks to show or to hide the icons.
    Set { visible: bool, reply: Reply },
    /// Sucrose quits: the value from before goes back; when that is done `hold` is let go and `done` wakes whoever waits.
    Quit { hold: Sender<()>, done: Done },
}

#[derive(Default)]
struct Work {
    /// The jobs asked for, in the order they were asked.
    queue: VecDeque<Job>,
    /// Whether the thread exists: one thread carries out the queue, and none exists while there is nothing to do.
    running: bool,
    /// Sucrose quits: nothing more is changed for the Portal.
    closing: bool,
    /// The quit's job is queued or running.
    putting_back: bool,
}

/// What the thread and the service loop have to agree on around a write. Never held while the file manager restarts, which
/// waits for the loop.
#[derive(Default)]
struct Gate {
    /// The session is ending: nothing writes the preference after the value from before.
    ended: bool,
    /// The thread is changing the preference and the file manager.
    changing: bool,
}

struct Shared {
    os: Box<dyn IconsOs>,
    /// The folder of the state file; `None` when the service has no data folder, and then the icons are never hidden.
    folder: Option<PathBuf>,
    work: Mutex<Work>,
    idle: Condvar,
    gate: Mutex<Gate>,
}

/// Hides and shows the desktop icons and keeps the user's own value until it is given back.
pub struct IconsKeeper {
    shared: Arc<Shared>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the icons are shown with `setting`.
fn shows(setting: IconsSetting) -> bool {
    setting != IconsSetting::Hidden
}

fn failed(message: String) -> PlatformError {
    PlatformError::Failed {
        context: "desktop icons",
        message,
    }
}

/// Logs how giving the value from before back went, and on which way.
fn report_put_back(reason: &'static str, result: &Result<(), PlatformError>) {
    match result {
        Ok(()) => tracing::info!(reason, "desktop icons put back"),
        Err(error) => tracing::warn!(reason, %error, "desktop icons not put back whole"),
    }
}

impl IconsKeeper {
    /// The keeper of this OS with its state under `data_dir`, or `None` where the OS has no preference to give back.
    pub fn for_platform(platform: Box<dyn Platform>, data_dir: Option<&Path>) -> Option<Self> {
        platform.desktop_icons_setting()?;
        let folder = data_dir.map(|dir| dir.join(desktop_state::FOLDER));
        Some(Self::new(Box::new(SystemIcons(platform)), folder))
    }

    /// A keeper over `os` with its state in `folder`.
    pub fn new(os: Box<dyn IconsOs>, folder: Option<PathBuf>) -> Self {
        Self {
            shared: Arc::new(Shared {
                os,
                folder,
                work: Mutex::default(),
                idle: Condvar::new(),
                gate: Mutex::default(),
            }),
        }
    }

    /// At the start of the service: a value a killed service left behind is kept while the icons are still hidden, and
    /// forgotten when the user has shown them meanwhile. Changes nothing of the OS.
    pub fn adopt(&self) {
        if self.shared.stored().is_some() && !self.shared.forget_if_shown() {
            tracing::info!("the desktop icons are still hidden, the value from before is kept");
        }
    }

    /// Shows or hides the icons on the worker thread, after the changes asked before; `reply` gets the answer for the
    /// Portal with the state read back. Never waits for the file manager.
    pub fn set(&self, visible: bool, reply: impl FnOnce(PortalEvent) + Send + 'static) {
        let work = locked(&self.shared.work);
        if work.closing {
            drop(work);
            reply(
                self.shared
                    .answer(visible, Err(failed("Sucrose is closing".to_owned()))),
            );
            return;
        }
        self.push(
            work,
            Job::Set {
                visible,
                reply: Box::new(reply),
            },
        );
    }

    /// Sucrose quits: gives the value from before back on the worker thread, with a restart, after the changes asked before,
    /// and lets go of `hold` when that is done, so that the exit can wait for it. After that it calls `done`: the service
    /// loop holds the other end of the wait and lets go only when something wakes it. The preference is written before the
    /// file manager restarts, so an exit that stops waiting leaves the right value. Without a record and with no change
    /// running there is nothing to do: `hold` is let go at once and `done` is not called.
    pub fn quit(&self, hold: Sender<()>, done: impl FnOnce() + Send + 'static) {
        let mut work = locked(&self.shared.work);
        work.closing = true;
        if !work.running && self.shared.stored().is_none() {
            return;
        }
        work.putting_back = true;
        self.push(
            work,
            Job::Quit {
                hold,
                done: Box::new(done),
            },
        );
    }

    /// Whether the value from before is still being put back for [`IconsKeeper::quit`].
    pub fn putting_back(&self) -> bool {
        locked(&self.shared.work).putting_back
    }

    /// The OS ends the session (a log out, a restart, a shutdown): writes the value from before on the calling thread and
    /// leaves the file manager alone, which reads it at the next login. Nothing changes the preference after this.
    pub fn end_session(&self) {
        let mut gate = locked(&self.shared.gate);
        gate.ended = true;
        let Some(previous) = self.shared.stored() else {
            return;
        };
        // Icons that are shown already, with no change running that could hide them again, are owed nothing.
        if !gate.changing && self.shared.forget_if_shown() {
            return;
        }
        let result = self.shared.os.write(previous, false);
        // A change that still runs may write after this: its record stays, and the next start judges it.
        if !gate.changing {
            self.shared.forget_once_written(previous);
        }
        report_put_back("log out", &result);
    }

    fn push(&self, mut work: MutexGuard<'_, Work>, job: Job) {
        work.queue.push_back(job);
        if work.running {
            return;
        }
        work.running = true;
        let shared = Arc::clone(&self.shared);
        let started = thread::Builder::new()
            .name("desktop-icons".to_owned())
            .spawn(move || shared.run());
        if let Err(error) = started {
            tracing::warn!(%error, "the desktop icons thread cannot start");
            work.running = false;
            work.putting_back = false;
            let jobs = mem::take(&mut work.queue);
            drop(work);
            for job in jobs {
                match job {
                    Job::Set { visible, reply } => {
                        reply(self.shared.answer(visible, Err(failed("no thread".to_owned()))));
                    }
                    // A restart would hold the service loop, so only the preference goes back, as at a log out. This is
                    // the loop's own thread, which looks again when it is done with the quit: nothing has to wake it.
                    Job::Quit { hold, done: _ } => {
                        if let Some(previous) = self.shared.stored()
                            && !self.shared.forget_if_shown()
                        {
                            let result = self.shared.os.write(previous, false);
                            self.shared.forget_once_written(previous);
                            report_put_back("quit", &result);
                        }
                        drop(hold);
                    }
                }
            }
        }
    }

    /// Returns once every job asked so far has been carried out.
    #[cfg(test)]
    fn settle(&self) {
        let mut work = locked(&self.shared.work);
        while work.running || !work.queue.is_empty() {
            work = self.shared.idle.wait(work).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Shared {
    /// The worker thread: carries out the queue in order and ends when it is empty.
    fn run(&self) {
        loop {
            let job = {
                let mut work = locked(&self.work);
                let Some(job) = work.queue.pop_front() else {
                    work.running = false;
                    self.idle.notify_all();
                    return;
                };
                job
            };
            match job {
                Job::Set { visible, reply } => {
                    let result = if visible { self.show() } else { self.hide() };
                    reply(self.answer(visible, result));
                }
                Job::Quit { hold, done } => {
                    self.put_back_at_quit();
                    // Before the loop is woken: it must find nothing left to wait for.
                    locked(&self.work).putting_back = false;
                    drop(hold);
                    done();
                }
            }
        }
    }

    /// Stores what the preference says, then writes `Hidden`. Icons that are hidden already are left alone, with no restart
    /// of the file manager, and keep what is recorded (nothing, when the user hid them): Sucrose's own value is never
    /// stored.
    fn hide(&self) -> Result<(), PlatformError> {
        let current = self
            .os
            .setting()
            .ok_or(PlatformError::Unsupported("hiding the desktop icons"))?;
        if current == IconsSetting::Hidden {
            return Ok(());
        }
        self.change(IconsSetting::Hidden, || self.remember(current))
    }

    /// Writes the value from before, or `Shown` when there is none because the user had hidden the icons. Icons that are
    /// shown already are left alone, with no restart of the file manager.
    fn show(&self) -> Result<(), PlatformError> {
        if self.os.setting().is_some_and(shows) {
            self.forget_if_shown();
            return Ok(());
        }
        let previous = self.stored();
        let target = previous.unwrap_or(IconsSetting::Shown);
        let result = self.change(target, || Ok(()));
        if previous.is_some() {
            self.forget_once_written(target);
        }
        result
    }

    fn put_back_at_quit(&self) {
        let Some(previous) = self.stored() else {
            return;
        };
        if self.forget_if_shown() {
            return;
        }
        let result = self.change(previous, || Ok(()));
        self.forget_once_written(previous);
        report_put_back("quit", &result);
    }

    /// Runs `before`, then writes `target` with a restart of the file manager, unless the session is ending.
    fn change(
        &self,
        target: IconsSetting,
        before: impl FnOnce() -> Result<(), PlatformError>,
    ) -> Result<(), PlatformError> {
        {
            let mut gate = locked(&self.gate);
            if gate.ended {
                return Err(failed("the session is ending".to_owned()));
            }
            before()?;
            gate.changing = true;
        }
        let result = self.os.write(target, true);
        locked(&self.gate).changing = false;
        result
    }

    /// The value from before that is recorded.
    fn stored(&self) -> Option<IconsSetting> {
        let folder = self.folder.as_deref()?;
        desktop_state::load(folder)
            .icons_previous
            .filter(|&setting| shows(setting))
    }

    /// Records the value from before. Without the record the preference is not touched.
    fn remember(&self, setting: IconsSetting) -> Result<(), PlatformError> {
        let Some(folder) = self.folder.as_deref() else {
            return Err(failed(
                "there is no data folder to keep the previous value in".to_owned(),
            ));
        };
        desktop_state::update(folder, |state| state.icons_previous = Some(setting))
            .map_err(|error| failed(format!("the previous value cannot be stored: {error}")))
    }

    /// Whether the icons are shown now. A value from before that is still recorded then was overtaken (the user showed them
    /// themselves): it is forgotten and nothing has to be written.
    fn forget_if_shown(&self) -> bool {
        if !self.os.setting().is_some_and(shows) {
            return false;
        }
        if self.stored().is_some() {
            self.forget();
            tracing::info!("the desktop icons were shown meanwhile, the value from before is forgotten");
        }
        true
    }

    /// Removes the record once the preference holds `target` again, whether or not the file manager took it over.
    fn forget_once_written(&self, target: IconsSetting) {
        if self.os.setting() == Some(target) {
            self.forget();
        }
    }

    fn forget(&self) {
        if let Some(folder) = self.folder.as_deref()
            && let Err(error) = desktop_state::update(folder, |state| state.icons_previous = None)
        {
            tracing::warn!(%error, "the previous desktop icons value cannot be removed");
        }
    }

    /// The answer to the Portal: the state read back, and `failed` when it is not the one asked for or the change did not
    /// go through.
    fn answer(&self, wanted: bool, result: Result<(), PlatformError>) -> PortalEvent {
        let visible = self.os.setting().map(shows);
        match result {
            Ok(()) => {
                tracing::info!(visible = visible.unwrap_or(wanted), "desktop icons set");
                PortalEvent::DesktopIcons {
                    visible,
                    failed: visible != Some(wanted),
                }
            }
            Err(error) => {
                tracing::warn!(reason = %error, "desktop icons not changed");
                PortalEvent::DesktopIcons { visible, failed: true }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    use crossbeam_channel::{RecvTimeoutError, TryRecvError};
    use sucrose_platform::Capabilities;

    use super::*;
    use crate::desktop_state::test_support::Scratch;

    /// Finder as the keeper sees it: the preference, whether a restart works, and every write with the record that was on
    /// disk at that moment.
    #[derive(Clone)]
    struct FakeFinder(Arc<Mutex<Finder>>);

    struct Finder {
        folder: PathBuf,
        setting: IconsSetting,
        restart_fails: bool,
        writes: Vec<(IconsSetting, bool, Option<IconsSetting>)>,
        /// A restart does not end while this channel is open.
        restart_waits: Option<crossbeam_channel::Receiver<()>>,
    }

    impl FakeFinder {
        fn writes(&self) -> Vec<(IconsSetting, bool, Option<IconsSetting>)> {
            locked(&self.0).writes.clone()
        }

        fn setting_now(&self) -> IconsSetting {
            locked(&self.0).setting
        }

        /// From now on a restart lasts until what this returns is dropped.
        fn hold_restarts(&self) -> Sender<()> {
            let (release, waits) = crossbeam_channel::bounded(0);
            locked(&self.0).restart_waits = Some(waits);
            release
        }

        /// Returns once the preference was written `count` times.
        fn wait_for_writes(&self, count: usize) {
            let until = Instant::now() + Duration::from_secs(30);
            while self.writes().len() < count {
                assert!(Instant::now() < until, "no write number {count}");
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    impl IconsOs for FakeFinder {
        fn setting(&self) -> Option<IconsSetting> {
            Some(self.setting_now())
        }

        fn write(&self, setting: IconsSetting, restart: bool) -> Result<(), PlatformError> {
            let mut finder = locked(&self.0);
            let recorded = desktop_state::load(&finder.folder).icons_previous;
            finder.writes.push((setting, restart, recorded));
            finder.setting = setting;
            if !restart {
                return Ok(());
            }
            let fails = finder.restart_fails;
            let waits = finder.restart_waits.clone();
            drop(finder);
            if let Some(waits) = waits {
                assert_ne!(
                    waits.recv_timeout(Duration::from_secs(30)),
                    Err(RecvTimeoutError::Timeout),
                    "a restart that nobody released"
                );
            }
            if fails {
                return Err(failed("Finder did not come back".to_owned()));
            }
            Ok(())
        }
    }

    /// A keeper over a Finder whose preference says `setting`, with a data folder of its own.
    struct Mac {
        scratch: Scratch,
        finder: FakeFinder,
        keeper: IconsKeeper,
    }

    impl Mac {
        fn new(tag: &str, setting: IconsSetting) -> Self {
            let scratch = Scratch::new(tag);
            let finder = FakeFinder(Arc::new(Mutex::new(Finder {
                folder: scratch.0.join(desktop_state::FOLDER),
                setting,
                restart_fails: false,
                writes: Vec::new(),
                restart_waits: None,
            })));
            let keeper = Self::keeper(&scratch, &finder);
            Self {
                scratch,
                finder,
                keeper,
            }
        }

        fn keeper(scratch: &Scratch, finder: &FakeFinder) -> IconsKeeper {
            IconsKeeper::new(Box::new(finder.clone()), Some(scratch.0.join(desktop_state::FOLDER)))
        }

        fn recorded(&self) -> Option<IconsSetting> {
            desktop_state::load(&self.scratch.0.join(desktop_state::FOLDER)).icons_previous
        }

        /// Asks for a change and waits for its answer: the visible state read back and `failed`.
        fn set(&self, visible: bool) -> (Option<bool>, bool) {
            let (sender, receiver) = mpsc::channel();
            self.keeper.set(visible, move |answer| {
                let _ = sender.send(answer);
            });
            let answer = receiver.recv_timeout(Duration::from_secs(30)).expect("an answer");
            self.keeper.settle();
            let PortalEvent::DesktopIcons { visible, failed } = answer else {
                panic!("not a desktop icons answer: {answer:?}");
            };
            (visible, failed)
        }
    }

    #[test]
    fn hiding_stores_the_previous_value_before_finder_changes() {
        let mac = Mac::new("hide", IconsSetting::Shown);

        assert_eq!(mac.set(false), (Some(false), false));

        assert_eq!(
            mac.finder.writes(),
            [(IconsSetting::Hidden, true, Some(IconsSetting::Shown))],
            "the record was on disk when Finder's preference changed"
        );
        assert_eq!(mac.recorded(), Some(IconsSetting::Shown));

        // Without a place for the value nothing is changed.
        let finder = mac.finder.clone();
        let keeper = IconsKeeper::new(Box::new(finder.clone()), None);
        locked(&finder.0).setting = IconsSetting::Default;
        let (sender, receiver) = mpsc::channel();
        keeper.set(false, move |answer| {
            let _ = sender.send(answer);
        });
        assert_eq!(
            receiver.recv_timeout(Duration::from_secs(30)),
            Ok(PortalEvent::DesktopIcons {
                visible: Some(true),
                failed: true
            })
        );
        assert_eq!(finder.writes().len(), 1, "no second write");
    }

    #[test]
    fn showing_gives_the_absent_value_back() {
        let mac = Mac::new("absent", IconsSetting::Default);
        mac.set(false);

        assert_eq!(mac.set(true), (Some(true), false));

        assert_eq!(
            mac.finder.setting_now(),
            IconsSetting::Default,
            "absent again, not true"
        );
        assert_eq!(
            mac.finder.writes().last(),
            Some(&(IconsSetting::Default, true, Some(IconsSetting::Default))),
            "the record stays until the value is back"
        );
        assert_eq!(mac.recorded(), None);
        assert!(!mac.scratch.0.join(desktop_state::FOLDER).join("State.json").exists());
    }

    #[test]
    fn showing_after_the_user_had_hidden_them_shows_them() {
        let mac = Mac::new("user-hid", IconsSetting::Hidden);

        assert_eq!(mac.set(true), (Some(true), false));

        assert_eq!(mac.finder.writes(), [(IconsSetting::Shown, true, None)]);
        assert_eq!(mac.recorded(), None);
    }

    #[test]
    fn hiding_twice_keeps_the_first_previous_value() {
        let mac = Mac::new("twice", IconsSetting::Default);

        mac.set(false);
        mac.set(false);

        assert_eq!(mac.recorded(), Some(IconsSetting::Default), "never Sucrose's own value");
        mac.set(true);
        assert_eq!(mac.finder.setting_now(), IconsSetting::Default);

        // Icons the user hid are not recorded at all.
        let mac = Mac::new("twice-user", IconsSetting::Hidden);
        mac.set(false);
        assert_eq!(mac.recorded(), None);

        // A record the user overtook (they showed the icons themselves) gives way to what they chose.
        let mac = Mac::new("twice-overtaken", IconsSetting::Default);
        mac.set(false);
        locked(&mac.finder.0).setting = IconsSetting::Shown;
        mac.set(false);
        assert_eq!(mac.recorded(), Some(IconsSetting::Shown));
    }

    #[test]
    fn nothing_is_restarted_when_the_desktop_icons_already_are_as_asked() {
        let mac = Mac::new("hidden-already", IconsSetting::Hidden);
        assert_eq!(mac.set(false), (Some(false), false));
        assert_eq!(mac.finder.writes(), []);
        assert_eq!(mac.recorded(), None);

        let mac = Mac::new("shown-already", IconsSetting::Default);
        assert_eq!(mac.set(true), (Some(true), false));
        assert_eq!(mac.finder.writes(), []);
        assert_eq!(mac.finder.setting_now(), IconsSetting::Default, "absent stays absent");
    }

    #[test]
    fn icons_the_user_showed_meanwhile_are_only_forgotten() {
        // The desktop as the user leaves it: hidden by Sucrose, then shown by their own hand.
        let overtaken = |tag: &str| {
            let mac = Mac::new(tag, IconsSetting::Default);
            mac.set(false);
            locked(&mac.finder.0).setting = IconsSetting::Shown;
            mac
        };
        let untouched = |mac: &Mac, way: &str| {
            assert_eq!(mac.recorded(), None, "{way}");
            assert_eq!(mac.finder.writes().len(), 1, "{way} writes and restarts nothing");
            assert_eq!(mac.finder.setting_now(), IconsSetting::Shown, "{way}");
        };

        let mac = overtaken("shown-quit");
        let (hold, exit) = crossbeam_channel::bounded(0);
        mac.keeper.quit(hold, || {});
        assert!(let_go(&exit));
        mac.keeper.settle();
        untouched(&mac, "a quit");

        let mac = overtaken("shown-log-out");
        mac.keeper.end_session();
        untouched(&mac, "a log out");

        let mac = overtaken("shown-show");
        assert_eq!(mac.set(true), (Some(true), false));
        untouched(&mac, "a show");
    }

    #[test]
    fn a_failed_restart_is_reported_with_the_state_read_again() {
        let mac = Mac::new("restart-fails", IconsSetting::Default);
        locked(&mac.finder.0).restart_fails = true;

        // The preference was written, so that is what is read, and the answer says the change did not go through.
        assert_eq!(mac.set(false), (Some(false), true));
        assert_eq!(
            mac.recorded(),
            Some(IconsSetting::Default),
            "the value from before is still owed"
        );

        assert_eq!(mac.set(true), (Some(true), true));
        assert_eq!(mac.finder.setting_now(), IconsSetting::Default);
        assert_eq!(mac.recorded(), None, "the preference holds the user's value again");
    }

    /// Whether the exit's hold is gone within 30 s.
    fn let_go(exit: &crossbeam_channel::Receiver<()>) -> bool {
        exit.recv_timeout(Duration::from_secs(30)) == Err(RecvTimeoutError::Disconnected)
    }

    #[test]
    fn a_quit_restores_and_holds_the_exit_until_finder_is_back() {
        let mac = Mac::new("quit", IconsSetting::Default);
        mac.set(false);
        let release = mac.finder.hold_restarts();
        let (hold, exit) = crossbeam_channel::bounded(0);

        mac.keeper.quit(hold, || {});
        mac.finder.wait_for_writes(2);

        // The preference is back while Finder still restarts, and the exit still waits.
        assert_eq!(mac.finder.setting_now(), IconsSetting::Default);
        assert!(mac.keeper.putting_back());
        assert_eq!(
            exit.recv_timeout(Duration::from_millis(50)),
            Err(RecvTimeoutError::Timeout)
        );
        drop(release);
        assert!(let_go(&exit), "the exit is let go once Finder is back");
        assert!(!mac.keeper.putting_back());
        mac.keeper.settle();
        assert_eq!(
            mac.finder.writes().last(),
            Some(&(IconsSetting::Default, true, Some(IconsSetting::Default)))
        );
        assert_eq!(mac.recorded(), None);
        // Nothing is changed for a request that comes after the quit.
        assert_eq!(mac.set(false), (Some(true), true));
        assert_eq!(mac.finder.writes().len(), 2);
    }

    #[test]
    fn a_quit_wakes_the_loop_once_nothing_is_left_to_wait_for() {
        let mac = Mac::new("quit-wakes", IconsSetting::Shown);
        mac.set(false);
        let release = mac.finder.hold_restarts();
        // The loop's end of the wait and the keeper's own.
        let (hold, exit) = crossbeam_channel::bounded::<()>(0);
        let (wake, woken) = mpsc::channel();

        mac.keeper.quit(hold.clone(), move || {
            let _ = wake.send(());
        });
        mac.finder.wait_for_writes(2);
        assert_eq!(
            woken.try_recv(),
            Err(mpsc::TryRecvError::Empty),
            "Finder still restarts"
        );

        drop(release);
        assert_eq!(woken.recv_timeout(Duration::from_secs(30)), Ok(()), "the loop is woken");
        // What the loop finds when it wakes: nothing to wait for, and its own hold is the last one.
        assert!(!mac.keeper.putting_back());
        assert_eq!(
            exit.try_recv(),
            Err(TryRecvError::Empty),
            "the loop still holds the exit"
        );
        drop(hold);
        assert_eq!(
            exit.try_recv(),
            Err(TryRecvError::Disconnected),
            "the keeper let go before it woke"
        );
    }

    #[test]
    fn a_quit_during_a_hide_of_the_desktop_icons_undoes_it() {
        let mac = Mac::new("quit-during", IconsSetting::Shown);
        let release = mac.finder.hold_restarts();
        mac.keeper.set(false, |_| {});
        mac.finder.wait_for_writes(1);
        let (hold, exit) = crossbeam_channel::bounded(0);

        mac.keeper.quit(hold, || {});
        drop(release);

        assert!(let_go(&exit));
        mac.keeper.settle();
        assert_eq!(mac.finder.setting_now(), IconsSetting::Shown);
        assert_eq!(mac.recorded(), None);
    }

    #[test]
    fn a_log_out_writes_the_value_without_restarting_finder() {
        let mac = Mac::new("log-out", IconsSetting::Shown);
        mac.set(false);

        mac.keeper.end_session();

        assert_eq!(
            mac.finder.writes().last(),
            Some(&(IconsSetting::Shown, false, Some(IconsSetting::Shown))),
            "the preference only"
        );
        assert_eq!(mac.recorded(), None);
        assert_eq!(
            mac.set(false),
            (Some(true), true),
            "nothing is changed after the session's end"
        );
        assert_eq!(mac.finder.writes().len(), 2);

        // While a change still runs the record stays, whatever that change writes afterwards.
        let mac = Mac::new("log-out-during", IconsSetting::Default);
        let release = mac.finder.hold_restarts();
        mac.keeper.set(false, |_| {});
        mac.finder.wait_for_writes(1);
        mac.keeper.end_session();
        assert_eq!(mac.finder.setting_now(), IconsSetting::Default);
        assert_eq!(mac.recorded(), Some(IconsSetting::Default));
        drop(release);
        mac.keeper.settle();
    }

    #[test]
    fn a_start_after_a_kill_keeps_the_previous_value() {
        let mac = Mac::new("kill", IconsSetting::Default);
        mac.set(false);

        // The service is killed: the next one has the same folder and the same Finder.
        let keeper = Mac::keeper(&mac.scratch, &mac.finder);
        keeper.adopt();

        assert_eq!(mac.recorded(), Some(IconsSetting::Default));
        assert_eq!(mac.finder.writes().len(), 1, "a start changes nothing");
        let (hold, exit) = crossbeam_channel::bounded(0);
        keeper.quit(hold, || {});
        assert!(let_go(&exit));
        assert_eq!(mac.finder.setting_now(), IconsSetting::Default);
        assert_eq!(mac.recorded(), None);
    }

    #[test]
    fn a_start_after_the_user_showed_the_icons_forgets_it() {
        let mac = Mac::new("shown-meanwhile", IconsSetting::Default);
        mac.set(false);
        locked(&mac.finder.0).setting = IconsSetting::Shown;

        let keeper = Mac::keeper(&mac.scratch, &mac.finder);
        keeper.adopt();

        assert_eq!(mac.recorded(), None);
        assert_eq!(mac.finder.writes().len(), 1);
    }

    #[test]
    fn a_quit_without_a_record_touches_nothing() {
        let mac = Mac::new("no-record", IconsSetting::Hidden);
        let (hold, exit) = crossbeam_channel::bounded(0);

        mac.keeper.adopt();
        mac.keeper.quit(hold, || {});

        assert_eq!(exit.try_recv(), Err(TryRecvError::Disconnected), "nothing to wait for");
        assert!(!mac.keeper.putting_back());
        mac.keeper.end_session();
        assert_eq!(mac.finder.writes(), []);
        assert!(!mac.scratch.0.join(desktop_state::FOLDER).exists());
    }

    /// An OS with no preference to give back, as Windows and Linux are.
    struct NoPreference;

    impl Platform for NoPreference {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> Capabilities {
            Capabilities {
                desktop_icons: true,
                ..Capabilities::default()
            }
        }
    }

    #[test]
    fn windows_answers_as_before_without_the_keeper() {
        let scratch = Scratch::new("no-keeper");

        assert!(IconsKeeper::for_platform(Box::new(NoPreference), Some(&scratch.0)).is_none());
        #[cfg(windows)]
        assert!(IconsKeeper::for_platform(sucrose_platform::current(), Some(&scratch.0)).is_none());

        assert!(!scratch.0.join(desktop_state::FOLDER).exists(), "no Desktop folder");
    }
}

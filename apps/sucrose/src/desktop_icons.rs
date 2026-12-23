//! Hide desktop icons where the OS keeps them in a preference of its file manager that has to be given back (macOS:
//! Finder's `CreateDesktop`; D-23, D-42). The value from before is written to `Desktop/State.json` before the preference
//! changes, so that it survives a crash or a kill of the service ([`crate::desktop_state`]). Changing Finder takes seconds,
//! so a change runs on a thread of its own, one at a time in the order asked, and the service loop never waits for it; the
//! thread exists only while a request runs (D-008). Windows and Linux have no such preference: no keeper is made there and
//! the service sends its command as before.

use std::{
    collections::VecDeque,
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
};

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

/// What the thread has to do.
enum Job {
    /// The Portal asks to show or to hide the icons.
    Set { visible: bool, reply: Reply },
}

#[derive(Default)]
struct Work {
    /// The jobs asked for, in the order they were asked.
    queue: VecDeque<Job>,
    /// Whether the thread exists: one thread carries out the queue, and none exists while there is nothing to do.
    running: bool,
}

struct Shared {
    os: Box<dyn IconsOs>,
    /// The folder of the state file; `None` when the service has no data folder, and then the icons are never hidden.
    folder: Option<PathBuf>,
    work: Mutex<Work>,
    idle: Condvar,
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
            }),
        }
    }

    /// Shows or hides the icons on the worker thread, after the changes asked before; `reply` gets the answer for the
    /// Portal with the state read back. Never waits for the file manager.
    pub fn set(&self, visible: bool, reply: impl FnOnce(PortalEvent) + Send + 'static) {
        self.push(Job::Set {
            visible,
            reply: Box::new(reply),
        });
    }

    fn push(&self, job: Job) {
        let mut work = locked(&self.shared.work);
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
            let jobs = mem::take(&mut work.queue);
            drop(work);
            for Job::Set { visible, reply } in jobs {
                reply(self.shared.answer(visible, Err(failed("no thread".to_owned()))));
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
            }
        }
    }

    /// Stores what the preference says, then writes `Hidden`. Icons that are hidden already keep what is recorded (nothing,
    /// when the user hid them): Sucrose's own value is never stored.
    fn hide(&self) -> Result<(), PlatformError> {
        let current = self
            .os
            .setting()
            .ok_or(PlatformError::Unsupported("hiding the desktop icons"))?;
        if current != IconsSetting::Hidden {
            self.remember(current)?;
        }
        self.os.write(IconsSetting::Hidden, true)
    }

    /// Writes the value from before, or `Shown` when there is none because the user had hidden the icons.
    fn show(&self) -> Result<(), PlatformError> {
        let previous = self.stored();
        let target = previous.unwrap_or(IconsSetting::Shown);
        let result = self.os.write(target, true);
        if previous.is_some() {
            self.forget_once_written(target);
        }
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
    use std::{sync::mpsc, time::Duration};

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
    }

    impl FakeFinder {
        fn writes(&self) -> Vec<(IconsSetting, bool, Option<IconsSetting>)> {
            locked(&self.0).writes.clone()
        }

        fn setting_now(&self) -> IconsSetting {
            locked(&self.0).setting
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
            if restart && finder.restart_fails {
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

//! The Stay Awake module (DESK-11): one thread that owns the OS request to keep the system and the display awake.
//!
//! The request belongs to the thread that made it (`SetThreadExecutionState` on Windows), so the module keeps a thread
//! of its own for it and talks to it through a channel. The module exists only while `Engine.StayAwake` is on (D-008)
//! and the OS can keep the system awake (`Capabilities::keep_awake`, D-002): with the setting off, or on an OS without
//! such a request, no thread and no request exist. While it exists it holds the request only while a wallpaper plays
//! and no rule pauses or closes it ([`wanted`]), and it clears the request when it is dropped. The module itself needs no
//! elevation; the machine-wide power override of the web engines is a separate, user-triggered step of the Wallpaper page's
//! Stay Awake switch ([`crate::power_override`], D-065).

use std::thread::{self, JoinHandle};

use crossbeam_channel::{Receiver, Sender, unbounded};
use sucrose_ipc::portal::RuleState;
use sucrose_platform::PlatformError;

use crate::modules::{module_off, start_module};

/// The name of the module in the log (`module started` and `module off`).
pub const MODULE: &str = "keep awake";

/// The call that asks the OS to hold (`true`) or release (`false`) the request on the calling thread.
pub type SetAwake = Box<dyn Fn(bool) -> Result<(), PlatformError> + Send>;

/// What the module's thread is told.
enum Command {
    /// Hold or release the request.
    Hold(bool),
    /// Release and end the thread.
    Stop,
    /// Answer when every earlier command has been carried out (tests only).
    #[cfg(test)]
    Sync(Sender<()>),
}

/// The keep-awake thread. Dropping it releases the request and ends the thread.
pub struct KeepAwake {
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
    /// What the thread was last asked, so an unchanged wish sends nothing.
    asked: bool,
}

impl KeepAwake {
    /// Starts the module on the current platform's request call.
    pub fn start() -> Self {
        let platform = sucrose_platform::current();
        Self::start_with(Box::new(move |on| platform.set_thread_awake(on)))
    }

    /// Starts the module on `set_awake`, which the thread calls to hold or release: the tests pass a recording fake.
    pub fn start_with(set_awake: SetAwake) -> Self {
        let (commands, receiver) = unbounded();
        let thread = thread::Builder::new()
            .name("keep-awake".to_owned())
            .spawn(move || run(&receiver, &set_awake))
            .inspect_err(|error| tracing::error!(%error, "the keep awake thread cannot start, nothing is held"))
            .ok();
        Self {
            commands,
            thread,
            asked: false,
        }
    }

    /// Asks the thread to hold (`true`) or release (`false`) the request; asking for what was asked last does nothing.
    pub fn hold(&mut self, hold: bool) {
        if hold == self.asked {
            return;
        }
        self.asked = hold;
        // A thread that could not start has no receiver: there is nothing to tell.
        let _ = self.commands.send(Command::Hold(hold));
    }

    /// Returns once the thread has carried out everything it was told so far.
    #[cfg(test)]
    fn settle(&self) {
        let (done, answered) = unbounded();
        if self.commands.send(Command::Sync(done)).is_ok() {
            let _ = answered.recv();
        }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The thread: carries out the commands in order, holds only while asked, and releases whatever it holds before it ends.
fn run(commands: &Receiver<Command>, set_awake: &SetAwake) {
    let mut held = false;
    while let Ok(command) = commands.recv() {
        match command {
            Command::Hold(hold) => change(set_awake, &mut held, hold),
            Command::Stop => break,
            #[cfg(test)]
            Command::Sync(done) => {
                let _ = done.send(());
            }
        }
    }
    change(set_awake, &mut held, false);
}

/// Moves the request to `hold` when it is not there yet; a request the OS refuses is logged and left as it was, so the
/// next command tries again.
fn change(set_awake: &SetAwake, held: &mut bool, hold: bool) {
    if *held == hold {
        return;
    }
    match set_awake(hold) {
        Ok(()) => {
            *held = hold;
            if hold {
                tracing::info!("keep awake held");
            } else {
                tracing::info!("keep awake released");
            }
        }
        Err(error) => tracing::warn!(%error, hold, "keep awake request failed"),
    }
}

/// Whether the request is wanted now: only while the setting is on, at least one wallpaper plays and no rule pauses or
/// closes it. With nothing on screen a running service never keeps the computer awake.
#[must_use]
pub fn wanted(stay_awake: bool, playing: usize, rule: RuleState) -> bool {
    stay_awake && playing > 0 && rule == RuleState::None
}

/// Brings the module in step with the setting and the state of the wallpapers: starts it when the setting is on and it
/// does not exist, drops it (releasing the request) when the setting is off, and tells it whether to hold.
pub fn follow(slot: &mut Option<KeepAwake>, stay_awake: bool, playing: usize, rule: RuleState) {
    follow_with(slot, stay_awake, playing, rule, KeepAwake::start);
}

fn follow_with(
    slot: &mut Option<KeepAwake>,
    stay_awake: bool,
    playing: usize,
    rule: RuleState,
    start: impl FnOnce() -> KeepAwake,
) {
    if !stay_awake {
        // Dropping releases the request and joins the thread.
        if slot.take().is_some() {
            module_off(MODULE);
        }
        return;
    }
    if slot.is_none() {
        *slot = start_module(MODULE, true, || Ok(start()));
    }
    if let Some(module) = slot.as_mut() {
        module.hold(wanted(stay_awake, playing, rule));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    type Calls = Arc<Mutex<Vec<bool>>>;

    /// A request call that records what it was asked and fails the first `failures` times.
    fn recording(failures: usize) -> (SetAwake, Calls) {
        let calls: Calls = Arc::default();
        let seen = Arc::clone(&calls);
        let left = AtomicUsize::new(failures);
        let set_awake: SetAwake = Box::new(move |on| {
            seen.lock().expect("the recording lock").push(on);
            let refused = left
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1))
                .is_ok();
            if refused {
                return Err(PlatformError::Unsupported("the fake request"));
            }
            Ok(())
        });
        (set_awake, calls)
    }

    fn calls(calls: &Calls) -> Vec<bool> {
        calls.lock().expect("the recording lock").clone()
    }

    #[test]
    fn keep_awake_wanted_only_while_a_wallpaper_plays_unpaused() {
        // The setting off holds nothing, whatever plays.
        assert!(!wanted(false, 2, RuleState::None));
        // On with nothing playing holds nothing (the flagged assumption: a running service with nothing on screen).
        assert!(!wanted(true, 0, RuleState::None));
        // On with a wallpaper that a rule pauses or closes holds nothing.
        assert!(!wanted(true, 1, RuleState::Paused));
        assert!(!wanted(true, 1, RuleState::Closed));
        // On, a wallpaper playing and no rule: the only case that holds.
        assert!(wanted(true, 1, RuleState::None));
        assert!(wanted(true, 3, RuleState::None));
    }

    #[test]
    fn keep_awake_holds_and_releases_on_request() {
        let (set_awake, recorded) = recording(0);
        let mut module = KeepAwake::start_with(set_awake);

        module.hold(true);
        module.hold(true);
        module.settle();
        assert_eq!(calls(&recorded), vec![true], "a second hold records nothing");

        module.hold(false);
        module.settle();
        assert_eq!(calls(&recorded), vec![true, false]);
    }

    #[test]
    fn keep_awake_releases_on_drop() {
        let (set_awake, recorded) = recording(0);
        let mut module = KeepAwake::start_with(set_awake);
        module.hold(true);
        module.settle();

        drop(module);

        assert_eq!(
            calls(&recorded),
            vec![true, false],
            "the drop released the request and joined the thread"
        );
    }

    #[test]
    fn keep_awake_drop_without_a_hold_asks_the_os_for_nothing() {
        let (set_awake, recorded) = recording(0);

        drop(KeepAwake::start_with(set_awake));

        assert!(calls(&recorded).is_empty());
    }

    #[test]
    fn keep_awake_survives_a_failed_request() {
        let (set_awake, recorded) = recording(1);
        let mut module = KeepAwake::start_with(set_awake);

        // The OS refuses the first request: it is logged and the module still answers the next ones.
        module.hold(true);
        module.settle();
        module.hold(false);
        module.hold(true);
        module.settle();

        assert_eq!(
            calls(&recorded),
            vec![true, true],
            "the second hold is carried out after the first failed"
        );
        drop(module);
        assert_eq!(calls(&recorded), vec![true, true, false]);
    }

    #[test]
    fn keep_awake_does_not_exist_while_the_setting_is_off() {
        let mut slot: Option<KeepAwake> = None;
        let mut started = 0;

        follow_with(&mut slot, false, 1, RuleState::None, || {
            started += 1;
            KeepAwake::start_with(recording(0).0)
        });

        assert!(slot.is_none());
        assert_eq!(started, 0, "no thread is created with the setting off (D-008)");
    }

    #[test]
    fn keep_awake_follows_the_setting_and_the_wallpapers() {
        let (set_awake, recorded) = recording(0);
        let mut set_awake = Some(set_awake);
        let mut slot: Option<KeepAwake> = None;
        let mut start = |slot: &mut Option<KeepAwake>, on: bool, playing: usize, rule: RuleState| {
            follow_with(slot, on, playing, rule, || {
                KeepAwake::start_with(set_awake.take().expect("started once"))
            });
            if let Some(module) = slot.as_ref() {
                module.settle();
            }
        };

        // On with nothing playing: the module exists and holds nothing.
        start(&mut slot, true, 0, RuleState::None);
        assert!(slot.is_some());
        assert!(calls(&recorded).is_empty());
        // A wallpaper starts, a rule pauses it, the rule lets go, the wallpaper stops.
        start(&mut slot, true, 1, RuleState::None);
        start(&mut slot, true, 1, RuleState::Paused);
        start(&mut slot, true, 1, RuleState::None);
        start(&mut slot, true, 0, RuleState::None);
        assert_eq!(calls(&recorded), vec![true, false, true, false]);
        // Held again, then the setting goes off: the request is released with the module.
        start(&mut slot, true, 1, RuleState::None);
        start(&mut slot, false, 1, RuleState::None);
        assert!(slot.is_none());
        assert_eq!(calls(&recorded), vec![true, false, true, false, true, false]);
    }
}

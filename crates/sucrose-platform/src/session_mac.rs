//! What macOS tells the loop about the session, without any OS call, so the tests run on every build host: the
//! notification names Sucrose listens to and the events they stand for, the session snapshot, what a quit request
//! becomes and whether the screen saver runs.

use std::time::Duration;

use crate::{LoopEvent, PowerEvent, SessionEvent, SessionSnapshot};

// Apple does not document the four distributed notifications below (06-CONTEXT D-52 item 6). A macOS that stops posting
// them leaves the lock or screen saver rule without its signal and breaks nothing else.

/// The screen was locked.
pub(crate) const SCREEN_LOCKED: &str = "com.apple.screenIsLocked";
/// The screen was unlocked.
pub(crate) const SCREEN_UNLOCKED: &str = "com.apple.screenIsUnlocked";
/// The screen saver started.
pub(crate) const SCREEN_SAVER_STARTED: &str = "com.apple.screensaver.didstart";
/// The screen saver ended. It did not arrive on a runner when the screen saver's process was ended (06-PROBE
/// `b_screen_saver`), so it is not the only end of one.
pub(crate) const SCREEN_SAVER_STOPPED: &str = "com.apple.screensaver.didstop";

/// NSWorkspace: another user's session took the console.
pub(crate) const SESSION_RESIGNED: &str = "NSWorkspaceSessionDidResignActiveNotification";
/// NSWorkspace: this session has the console again.
pub(crate) const SESSION_BECAME_ACTIVE: &str = "NSWorkspaceSessionDidBecomeActiveNotification";
/// NSWorkspace: the Mac is about to sleep.
pub(crate) const WILL_SLEEP: &str = "NSWorkspaceWillSleepNotification";
/// NSWorkspace: the Mac woke.
pub(crate) const DID_WAKE: &str = "NSWorkspaceDidWakeNotification";

/// The bundle identifier of the process that draws the screen saver.
pub(crate) const SCREEN_SAVER_ENGINE: &str = "com.apple.ScreenSaver.Engine";

/// The session event a notification name stands for.
pub(crate) fn session_event_of(name: &str) -> Option<SessionEvent> {
    match name {
        SCREEN_LOCKED => Some(SessionEvent::Locked),
        SCREEN_UNLOCKED => Some(SessionEvent::Unlocked),
        SESSION_RESIGNED => Some(SessionEvent::ConsoleDisconnected),
        SESSION_BECAME_ACTIVE => Some(SessionEvent::ConsoleConnected),
        _ => None,
    }
}

/// The power event a notification name stands for.
pub(crate) fn power_event_of(name: &str) -> Option<PowerEvent> {
    match name {
        WILL_SLEEP => Some(PowerEvent::Suspend),
        DID_WAKE => Some(PowerEvent::Resume),
        _ => None,
    }
}

/// The session as the window server's dictionary describes it. It has the lock key only while the screen is locked; a
/// missing console value counts as connected, so nothing is switched away on a guess. A remote session is not read
/// here: an incoming Screen Sharing session is the Remote rule's own signal (D-14).
pub(crate) fn snapshot_of(on_console: Option<bool>, locked: Option<bool>) -> SessionSnapshot {
    SessionSnapshot {
        locked: locked.unwrap_or(false),
        console_connected: on_console.unwrap_or(true),
        remote: false,
    }
}

/// How long the workspace's notice of a log out, restart or shutdown is believed; the quit request it belongs to comes
/// with it. Another application can cancel the log out and nothing announces that, so a quit asked for later has to
/// close what the handler owns first, as any other.
pub(crate) const POWER_OFF_BELIEVED: Duration = Duration::from_secs(60);

/// What a request to quit becomes, and whether AppKit may end the process at once. `since_notice`: how long ago the
/// workspace announced a log out, restart or shutdown, `None` when it did not. Within [`POWER_OFF_BELIEVED`] the OS is
/// waiting, so the answer is yes and the handler has only this call; else the request is refused and the handler closes
/// what it owns first.
pub(crate) fn on_terminate(since_notice: Option<Duration>) -> (LoopEvent, bool) {
    if since_notice.is_some_and(|since| since <= POWER_OFF_BELIEVED) {
        (LoopEvent::EndSession, true)
    } else {
        (LoopEvent::Quit, false)
    }
}

/// What the looks after a delivered lock have seen. macOS may drop a distributed notification, and a lock whose unlock
/// is lost would keep the wallpaper closed until the next one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct LockLook {
    /// The session dictionary has said locked since the lock was delivered.
    said_locked: bool,
}

/// What one look at the session dictionary leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LockStep {
    /// Look again later.
    Wait(LockLook),
    /// The unlock was not announced: deliver it and stop looking.
    Unlocked,
}

/// The step after a look that read `locked`, `None` when there is no session dictionary. An unlock is concluded only
/// from a dictionary that has said locked before: one that never says it (a lock another program posted, as the tests
/// do) proves nothing, so that lock stays until its unlock is announced.
pub(crate) fn lock_look_after(look: LockLook, locked: Option<bool>) -> LockStep {
    match locked {
        Some(true) => LockStep::Wait(LockLook { said_locked: true }),
        Some(false) if look.said_locked => LockStep::Unlocked,
        Some(false) | None => LockStep::Wait(look),
    }
}

/// Whether the screen saver runs, kept from what was seen of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ScreenSaver {
    /// The answer to "does the screen saver run".
    pub(crate) running: bool,
    /// Its process was seen since it started, so that its absence later means it ended.
    engine_seen: bool,
}

/// What can change [`ScreenSaver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaverSignal {
    /// `com.apple.screensaver.didstart`.
    Started,
    /// `com.apple.screensaver.didstop`.
    Stopped,
    /// The screen was unlocked: whatever was on it is gone.
    Unlocked,
    /// A look whether the screen saver's process runs.
    Look { engine_runs: bool },
}

impl ScreenSaver {
    /// The state when nothing has been observed yet: what the process says.
    pub(crate) fn at_start(engine_runs: bool) -> Self {
        Self {
            running: engine_runs,
            engine_seen: engine_runs,
        }
    }
}

/// The state after `signal`. The end of a screen saver may never be announced (its process dies, a notification is
/// missed), and a state that only `didstop` cleared would keep the wallpaper paused from then on: an unlock ends it
/// too, and so does its process being gone after it was seen. A process that was never seen ends nothing, because macOS
/// may draw the screen saver in another one; a look never starts a screen saver either, because the process may stay a
/// moment after its end.
pub(crate) fn screen_saver_after(state: ScreenSaver, signal: SaverSignal) -> ScreenSaver {
    match signal {
        SaverSignal::Started => ScreenSaver {
            running: true,
            engine_seen: state.engine_seen,
        },
        SaverSignal::Stopped | SaverSignal::Unlocked => ScreenSaver::default(),
        SaverSignal::Look { engine_runs } => match (state.running, engine_runs) {
            (true, true) => ScreenSaver {
                running: true,
                engine_seen: true,
            },
            (true, false) if state.engine_seen => ScreenSaver::default(),
            _ => state,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state after all of `signals`, one after another.
    fn after(state: ScreenSaver, signals: &[SaverSignal]) -> ScreenSaver {
        signals
            .iter()
            .fold(state, |state, signal| screen_saver_after(state, *signal))
    }

    const RUNS: SaverSignal = SaverSignal::Look { engine_runs: true };
    const GONE: SaverSignal = SaverSignal::Look { engine_runs: false };

    #[test]
    fn the_lock_names_map_to_the_session_events() {
        assert_eq!(session_event_of("com.apple.screenIsLocked"), Some(SessionEvent::Locked));
        assert_eq!(
            session_event_of("com.apple.screenIsUnlocked"),
            Some(SessionEvent::Unlocked)
        );
        assert_eq!(
            session_event_of("NSWorkspaceSessionDidResignActiveNotification"),
            Some(SessionEvent::ConsoleDisconnected)
        );
        assert_eq!(
            session_event_of("NSWorkspaceSessionDidBecomeActiveNotification"),
            Some(SessionEvent::ConsoleConnected)
        );
    }

    #[test]
    fn sleep_and_wake_map_to_the_power_events() {
        assert_eq!(
            power_event_of("NSWorkspaceWillSleepNotification"),
            Some(PowerEvent::Suspend)
        );
        assert_eq!(
            power_event_of("NSWorkspaceDidWakeNotification"),
            Some(PowerEvent::Resume)
        );
    }

    #[test]
    fn an_unknown_name_is_no_event() {
        for name in [
            "",
            "com.apple.screensaver.didstart",
            "NSWorkspaceWillPowerOffNotification",
        ] {
            assert_eq!(session_event_of(name), None, "{name}");
            assert_eq!(power_event_of(name), None, "{name}");
        }
        assert_eq!(session_event_of(WILL_SLEEP), None);
        assert_eq!(power_event_of(SCREEN_LOCKED), None);
    }

    #[test]
    fn a_session_without_a_lock_key_is_not_locked() {
        let unlocked = SessionSnapshot {
            locked: false,
            console_connected: true,
            remote: false,
        };
        assert_eq!(snapshot_of(Some(true), None), unlocked);
        assert_eq!(snapshot_of(None, None), unlocked);
        assert!(snapshot_of(Some(true), Some(true)).locked);
        assert!(!snapshot_of(Some(false), None).console_connected);
    }

    /// The step after all of `reads`, one look after another; it stops at the first unlock.
    fn looks(reads: &[Option<bool>]) -> LockStep {
        reads
            .iter()
            .fold(LockStep::Wait(LockLook::default()), |step, locked| match step {
                LockStep::Wait(look) => lock_look_after(look, *locked),
                LockStep::Unlocked => LockStep::Unlocked,
            })
    }

    #[test]
    fn a_lost_unlock_is_seen_once_the_session_has_said_locked() {
        assert_eq!(looks(&[Some(true), Some(false)]), LockStep::Unlocked);
        assert_eq!(looks(&[Some(true), Some(true), None, Some(false)]), LockStep::Unlocked);
        // The dictionary may say locked only after the notification.
        assert_eq!(looks(&[Some(false), Some(true), Some(false)]), LockStep::Unlocked);
        assert!(matches!(looks(&[Some(true), Some(true)]), LockStep::Wait(_)));
    }

    #[test]
    fn a_lock_the_session_never_confirms_stays() {
        assert!(matches!(
            looks(&[Some(false), Some(false), Some(false)]),
            LockStep::Wait(_)
        ));
        assert!(matches!(looks(&[None, Some(false), None]), LockStep::Wait(_)));
        // No dictionary is no answer, not an unlock.
        assert!(matches!(looks(&[Some(true), None]), LockStep::Wait(_)));
    }

    #[test]
    fn a_log_out_ends_now_and_any_other_quit_closes_first() {
        for since in [Duration::ZERO, POWER_OFF_BELIEVED] {
            assert_eq!(on_terminate(Some(since)), (LoopEvent::EndSession, true), "{since:?}");
        }
        assert_eq!(on_terminate(None), (LoopEvent::Quit, false));
    }

    #[test]
    fn a_quit_long_after_the_notice_of_a_cancelled_log_out_closes_first() {
        let later = POWER_OFF_BELIEVED + Duration::from_millis(1);
        assert_eq!(on_terminate(Some(later)), (LoopEvent::Quit, false));
        assert_eq!(on_terminate(Some(Duration::from_secs(3600))), (LoopEvent::Quit, false));
    }

    #[test]
    fn the_screen_saver_ends_at_didstop_or_at_the_unlock() {
        let started = after(ScreenSaver::at_start(false), &[SaverSignal::Started]);
        assert!(started.running);
        for end in [SaverSignal::Stopped, SaverSignal::Unlocked] {
            assert_eq!(after(started, &[end]), ScreenSaver::default(), "{end:?}");
        }
    }

    #[test]
    fn a_screen_saver_whose_seen_process_is_gone_has_ended() {
        let off = ScreenSaver::at_start(false);
        assert!(!after(off, &[SaverSignal::Started, RUNS, GONE]).running);
        // It ran already when the observers were made.
        assert!(!after(ScreenSaver::at_start(true), &[GONE]).running);
        // A second start keeps what was seen.
        assert!(!after(off, &[SaverSignal::Started, RUNS, SaverSignal::Started, GONE]).running);
    }

    #[test]
    fn a_screen_saver_whose_process_was_never_seen_is_not_ended_by_a_look() {
        let started = after(ScreenSaver::at_start(false), &[SaverSignal::Started]);
        assert!(after(started, &[GONE, GONE, GONE]).running);
        // What was seen of an earlier one does not count for the next.
        let next = after(started, &[RUNS, SaverSignal::Stopped, SaverSignal::Started, GONE]);
        assert!(next.running);
    }

    #[test]
    fn the_screen_saver_names_are_the_ones_macos_uses() {
        assert_eq!(SCREEN_SAVER_STARTED, "com.apple.screensaver.didstart");
        assert_eq!(SCREEN_SAVER_STOPPED, "com.apple.screensaver.didstop");
        assert_eq!(SCREEN_SAVER_ENGINE, "com.apple.ScreenSaver.Engine");
    }

    #[test]
    fn a_look_never_starts_a_screen_saver() {
        assert!(!after(ScreenSaver::at_start(false), &[RUNS]).running);
        let ended = after(ScreenSaver::at_start(true), &[SaverSignal::Unlocked, RUNS]);
        assert_eq!(ended, ScreenSaver::default());
    }
}

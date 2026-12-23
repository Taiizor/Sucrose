//! Lock, user switch, sleep and wake, the session as it is now, the screen saver, and the change of the open Space.
//! Nothing is observed until a rule or a picture that is still owed asks, and the observers go again when that ends
//! (D-008). The observers and what is kept of them belong to the
//! main thread, where the loop and its handler run.
//!
//! The one look on a timer: from a lock until its unlock, the session dictionary is read every [`LOOK_EVERY`], so that
//! a lost unlock notification does not keep the wallpaper closed. A lock is a delivered one, or the one the session
//! already says when the watch is switched on.

use std::{
    cell::{Cell, RefCell},
    mem,
    thread::LocalKey,
    time::{Duration, Instant},
};

use dispatch2::{DispatchQueue, DispatchTime};
use objc2::{MainThreadMarker, rc::autoreleasepool};
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{CFBoolean, CFNumber, CFString, CFType};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::NSString;

use super::{
    event_loop::deliver,
    observers::{Center, Observer},
};
use crate::{
    LoopEvent, SessionEvent, SessionSnapshot,
    session_mac::{
        DID_WAKE, LockLook, LockStep, SCREEN_LOCKED, SCREEN_SAVER_ENGINE, SCREEN_SAVER_STARTED, SCREEN_SAVER_STOPPED,
        SCREEN_UNLOCKED, SESSION_BECAME_ACTIVE, SESSION_RESIGNED, SaverSignal, ScreenSaver, WILL_SLEEP,
        lock_look_after, power_event_of, screen_saver_after, session_event_of, snapshot_of,
    },
};

/// How often the screen saver's observers are looked after while they exist, and the session after a lock.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// The screen saver's observers go when nobody has asked for longer than this.
const UNASKED: Duration = Duration::from_secs(5);
/// What the workspace posts after another Space was opened on a display.
const SPACE_CHANGED: &str = "NSWorkspaceActiveSpaceDidChangeNotification";

thread_local! {
    /// The observers of lock, unlock and user switch; empty while no rule needs them.
    static SESSION: RefCell<Vec<Observer>> = const { RefCell::new(Vec::new()) };
    /// The observers of sleep and wake.
    static POWER: RefCell<Vec<Observer>> = const { RefCell::new(Vec::new()) };
    /// The observer of the open Space; empty while no picture is owed to one.
    static SPACES: RefCell<Vec<Observer>> = const { RefCell::new(Vec::new()) };
    /// The screen saver, while somebody asks.
    static SAVER: RefCell<Option<Saver>> = const { RefCell::new(None) };
    /// Counts the [`Saver`]s made, so that the look of a dropped one ends.
    static SAVERS: Cell<u64> = const { Cell::new(0) };
    /// The look after a delivered lock: its number and what it has seen. `None` while not locked or not watching.
    static LOCK: Cell<Option<(u64, LockLook)>> = const { Cell::new(None) };
    /// Counts the looks started, so that a scheduled one that was ended does nothing.
    static LOCKS: Cell<u64> = const { Cell::new(0) };
}

/// What is kept of the screen saver between two questions.
struct Saver {
    number: u64,
    _observers: [Observer; 3],
    state: ScreenSaver,
    asked: Instant,
}

/// Starts and stops the session, power and Space notifications of an [`crate::EventLoop`]. A change is made at once, on
/// the main thread; on any other thread nothing changes.
#[derive(Debug, Clone, Copy)]
pub struct LoopSignals;

impl LoopSignals {
    /// [`LoopEvent::Session`] for lock, unlock and the console going to another user and back. `true` when the state
    /// asked for holds.
    pub fn watch_session(&self, on: bool) -> bool {
        if !on && MainThreadMarker::new().is_some() {
            LOCK.set(None);
        }
        let starting = on && SESSION.with_borrow(Vec::is_empty);
        let holds = watch(&SESSION, on, || {
            [
                (Center::Distributed, SCREEN_LOCKED),
                (Center::Distributed, SCREEN_UNLOCKED),
                (Center::Workspace, SESSION_RESIGNED),
                (Center::Workspace, SESSION_BECAME_ACTIVE),
            ]
            .into_iter()
            .filter_map(|(center, name)| {
                let event = session_event_of(name)?;
                Some(Observer::new(center, &NSString::from_str(name), move || {
                    // Before the event is delivered: the handler may switch the watch off from inside that call.
                    match event {
                        SessionEvent::Locked => start_lock_look(),
                        SessionEvent::Unlocked => LOCK.set(None),
                        _ => {}
                    }
                    deliver(LoopEvent::Session(event));
                }))
            })
            .collect()
        });
        // A watch that begins while the screen is locked hears of no lock, and its unlock can be lost as any other.
        if holds && starting && screen_is_locked() == Some(true) {
            start_lock_look();
        }
        holds
    }

    /// [`LoopEvent::Power`] for sleep and wake. `true` when the state asked for holds.
    pub fn watch_power(&self, on: bool) -> bool {
        watch(&POWER, on, || {
            [WILL_SLEEP, DID_WAKE]
                .into_iter()
                .filter_map(|name| {
                    let event = power_event_of(name)?;
                    Some(Observer::new(Center::Workspace, &NSString::from_str(name), move || {
                        deliver(LoopEvent::Power(event));
                    }))
                })
                .collect()
        })
    }

    /// [`LoopEvent::SpaceChanged`] for another Space opened on a display. `true` when the state asked for holds.
    pub fn watch_spaces(&self, on: bool) -> bool {
        watch(&SPACES, on, || {
            vec![Observer::new(
                Center::Workspace,
                &NSString::from_str(SPACE_CHANGED),
                || deliver(LoopEvent::SpaceChanged),
            )]
        })
    }
}

/// Makes or drops the observers of one slot. No borrow of the slot is held while observers are made or dropped, and
/// none of theirs while an event is delivered: the handler may switch them off from inside their own call.
fn watch(slot: &'static LocalKey<RefCell<Vec<Observer>>>, on: bool, observers: impl FnOnce() -> Vec<Observer>) -> bool {
    if MainThreadMarker::new().is_none() {
        tracing::warn!("session, power and Space notifications are only switched on the main thread");
        return false;
    }
    if !on {
        drop(slot.with_borrow_mut(mem::take));
    } else if slot.with_borrow(Vec::is_empty) {
        let made = observers();
        slot.with_borrow_mut(|slot| *slot = made);
    }
    true
}

/// Whether the session dictionary says the screen is locked, `None` without one.
fn screen_is_locked() -> Option<bool> {
    session_snapshot().map(|session| session.locked)
}

/// Looks after a lock, one about to be delivered or one the watch began in, from what the session says now.
fn start_lock_look() {
    let number = LOCKS.get() + 1;
    LOCKS.set(number);
    // The first read cannot conclude an unlock: it only notes whether the session says locked already.
    if let LockStep::Wait(look) = lock_look_after(LockLook::default(), screen_is_locked()) {
        LOCK.set(Some((number, look)));
        lock_look_later(number);
    }
}

fn lock_look_later(number: u64) {
    let scheduled = DispatchTime::try_from(LOOK_EVERY)
        .is_ok_and(|when| DispatchQueue::main().after(when, move || lock_look(number)).is_ok());
    if !scheduled {
        tracing::warn!("cannot look after the lock, only its notification can end it");
    }
}

/// The look the main queue makes every [`LOOK_EVERY`] while lock `number` waits for its unlock.
fn lock_look(number: u64) {
    let Some((current, look)) = LOCK.get() else {
        return;
    };
    if current != number {
        return;
    }
    match autoreleasepool(|_| lock_look_after(look, screen_is_locked())) {
        LockStep::Wait(look) => {
            LOCK.set(Some((number, look)));
            lock_look_later(number);
        }
        LockStep::Unlocked => {
            LOCK.set(None);
            tracing::info!("the screen is unlocked and no notification said so");
            // The screen saver ends at an unlock too, and its observers missed the same notification.
            saver_signal(SaverSignal::Unlocked);
            deliver(LoopEvent::Session(SessionEvent::Unlocked));
        }
    }
}

/// Drops every observer of this thread: called when the loop goes.
pub(super) fn release() {
    LOCK.set(None);
    drop(SESSION.with_borrow_mut(mem::take));
    drop(POWER.with_borrow_mut(mem::take));
    drop(SPACES.with_borrow_mut(mem::take));
    drop(SAVER.with_borrow_mut(Option::take));
}

/// The state of this user's session now, `None` outside a window server session.
pub(super) fn session_snapshot() -> Option<SessionSnapshot> {
    let session = CGSessionCopyCurrentDictionary()?;
    // SAFETY: the session dictionary has CFString keys and Core Foundation objects as values, and is only read.
    let session = unsafe { session.cast_unchecked::<CFString, CFType>() };
    let flag = |key: &'static str| {
        let value = session.get(&CFString::from_static_str(key))?;
        match value.downcast_ref::<CFBoolean>() {
            Some(flag) => Some(flag.as_bool()),
            None => Some(value.downcast_ref::<CFNumber>()?.as_i64()? != 0),
        }
    };
    Some(snapshot_of(
        flag("kCGSSessionOnConsoleKey"),
        flag("CGSSessionScreenIsLocked"),
    ))
}

/// Whether the screen saver runs, `None` off the main thread. The first question makes the observers; they keep the
/// answer until nobody has asked for [`UNASKED`].
pub(super) fn screen_saver_running() -> Option<bool> {
    MainThreadMarker::new()?;
    let known = SAVER.with_borrow_mut(|saver| {
        saver.as_mut().map(|saver| {
            saver.asked = Instant::now();
            saver.state.running
        })
    });
    if known.is_some() {
        return known;
    }
    let number = SAVERS.get() + 1;
    SAVERS.set(number);
    let observers = [
        (SCREEN_SAVER_STARTED, SaverSignal::Started),
        (SCREEN_SAVER_STOPPED, SaverSignal::Stopped),
        (SCREEN_UNLOCKED, SaverSignal::Unlocked),
    ]
    .map(|(name, signal)| {
        Observer::new(Center::Distributed, &NSString::from_str(name), move || {
            saver_signal(signal);
            if signal == SaverSignal::Started {
                look_at_the_engine();
            }
        })
    });
    let state = ScreenSaver::at_start(engine_runs());
    SAVER.with_borrow_mut(|saver| {
        *saver = Some(Saver {
            number,
            _observers: observers,
            state,
            asked: Instant::now(),
        });
    });
    look_later(number);
    Some(state.running)
}

fn saver_signal(signal: SaverSignal) {
    SAVER.with_borrow_mut(|saver| {
        if let Some(saver) = saver {
            let state = screen_saver_after(saver.state, signal);
            if state.running != saver.state.running {
                tracing::debug!(?signal, running = state.running, "screen saver");
            }
            saver.state = state;
        }
    });
}

fn look_at_the_engine() {
    let engine_runs = engine_runs();
    saver_signal(SaverSignal::Look { engine_runs });
}

/// Whether a process of the screen saver runs, as far as the workspace lists it.
fn engine_runs() -> bool {
    autoreleasepool(|_| {
        !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(SCREEN_SAVER_ENGINE))
            .is_empty()
    })
}

fn look_later(number: u64) {
    let scheduled = DispatchTime::try_from(LOOK_EVERY)
        .is_ok_and(|when| DispatchQueue::main().after(when, move || look(number)).is_ok());
    if !scheduled {
        tracing::warn!("cannot look after the screen saver's observers, they stay until the loop ends");
    }
}

/// The look the main queue makes every [`LOOK_EVERY`] while the observers of [`Saver`] `number` exist.
fn look(number: u64) {
    let Some((unasked, running)) = SAVER.with_borrow(|saver| {
        saver
            .as_ref()
            .filter(|saver| saver.number == number)
            .map(|saver| (saver.asked.elapsed() > UNASKED, saver.state.running))
    }) else {
        return;
    };
    if unasked {
        drop(SAVER.with_borrow_mut(Option::take));
        return;
    }
    if running {
        look_at_the_engine();
    }
    look_later(number);
}

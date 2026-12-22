//! The order in which a loop that the OS calls back (the macOS loop) hands events to its handler: one call at a time,
//! in the order the events came, and none after the handler asked to exit. It makes no OS call, so its tests run on
//! every build host, while the macOS loop itself runs only on a Mac.

use std::{cell::RefCell, collections::VecDeque};

use crate::{Flow, LoopEvent};

/// The shortest time between two firings of a loop timer, the floor Windows puts under `SetTimer`. A
/// `CFRunLoopTimer` with an interval of zero would fire once instead of repeating.
const MINIMUM_TIMER_MS: u32 = 10;

/// The interval of a loop timer of `ms` milliseconds, in the seconds CoreFoundation counts in.
pub(crate) fn timer_seconds(ms: u32) -> f64 {
    f64::from(ms.max(MINIMUM_TIMER_MS)) / 1000.0
}

/// The handler of a running loop and the events that wait for it. One per loop thread.
pub(crate) struct Delivery<H> {
    state: RefCell<State<H>>,
}

struct State<H> {
    /// `None` before the loop runs, after it ended, and while the handler is being called.
    handler: Option<H>,
    waiting: VecDeque<LoopEvent>,
    exited: bool,
}

impl<H: FnMut(LoopEvent) -> Flow> Delivery<H> {
    pub(crate) const fn new() -> Self {
        Self {
            state: RefCell::new(State {
                handler: None,
                waiting: VecDeque::new(),
                exited: false,
            }),
        }
    }

    /// Takes the handler of a loop that starts and hands it what arrived before; [`Flow::Exit`] when it asked to exit
    /// for one of those, so the loop must not be started.
    pub(crate) fn install(&self, handler: H) -> Flow {
        {
            let mut state = self.state.borrow_mut();
            state.handler = Some(handler);
            state.exited = false;
        }
        self.hand_over()
    }

    /// One event from the OS. [`Flow::Exit`] from the one call in which the handler asked to exit, so the loop is
    /// stopped once.
    pub(crate) fn deliver(&self, event: LoopEvent) -> Flow {
        {
            let mut state = self.state.borrow_mut();
            if state.exited {
                return Flow::Continue;
            }
            // A timer that already waits is not queued again (Windows keeps one WM_TIMER per timer), so a handler that
            // takes long is not followed by a burst.
            if !(matches!(event, LoopEvent::Timer(_)) && state.waiting.contains(&event)) {
                state.waiting.push_back(event);
            }
        }
        self.hand_over()
    }

    /// Drops the waiting events of a timer that was stopped.
    pub(crate) fn forget_timer(&self, id: u32) {
        self.state
            .borrow_mut()
            .waiting
            .retain(|event| *event != LoopEvent::Timer(id));
    }

    /// Whether the handler asked to exit.
    pub(crate) fn exited(&self) -> bool {
        self.state.borrow().exited
    }

    /// Ends the loop: gives the handler back and forgets what still waited.
    pub(crate) fn remove(&self) -> Option<H> {
        let mut state = self.state.borrow_mut();
        state.waiting.clear();
        state.exited = false;
        state.handler.take()
    }

    fn hand_over(&self) -> Flow {
        // The handler is taken out while it runs: an event that arrives meanwhile (from a run loop nested inside the
        // handler) finds none and waits for this call to return. No borrow is held during a call.
        let Some(mut handler) = self.state.borrow_mut().handler.take() else {
            return Flow::Continue;
        };
        let flow = loop {
            let Some(event) = self.state.borrow_mut().waiting.pop_front() else {
                break Flow::Continue;
            };
            if handler(event) == Flow::Exit {
                break Flow::Exit;
            }
        };
        let mut state = self.state.borrow_mut();
        if flow == Flow::Exit {
            state.exited = true;
            state.waiting.clear();
        }
        state.handler = Some(handler);
        flow
    }
}

#[cfg(test)]
mod tests {
    use std::rc::{Rc, Weak};

    use super::*;

    type Handler = Box<dyn FnMut(LoopEvent) -> Flow>;

    /// A handler that records what it is called with and asks to exit on [`LoopEvent::Quit`].
    fn recording(seen: &Rc<RefCell<Vec<LoopEvent>>>) -> Handler {
        let seen = Rc::clone(seen);
        Box::new(move |event| {
            seen.borrow_mut().push(event);
            if event == LoopEvent::Quit {
                Flow::Exit
            } else {
                Flow::Continue
            }
        })
    }

    #[test]
    fn events_from_before_the_loop_wait_for_the_handler_and_keep_their_order() {
        let delivery = Delivery::<Handler>::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        assert_eq!(delivery.deliver(LoopEvent::Wake), Flow::Continue);
        assert_eq!(delivery.deliver(LoopEvent::Timer(1)), Flow::Continue);
        assert_eq!(delivery.install(recording(&seen)), Flow::Continue);
        assert_eq!(*seen.borrow(), [LoopEvent::Wake, LoopEvent::Timer(1)]);
    }

    #[test]
    fn an_exit_for_an_event_from_before_the_loop_is_reported_at_once() {
        let delivery = Delivery::<Handler>::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        delivery.deliver(LoopEvent::Quit);
        assert_eq!(delivery.install(recording(&seen)), Flow::Exit);
        assert!(delivery.exited());
    }

    #[test]
    fn an_event_from_inside_the_handler_waits_until_the_call_returns() {
        let delivery = Rc::new(Delivery::<Handler>::new());
        let steps = Rc::new(RefCell::new(Vec::new()));
        let inner: Weak<Delivery<Handler>> = Rc::downgrade(&delivery);
        let log = Rc::clone(&steps);
        delivery.install(Box::new(move |event| {
            log.borrow_mut().push(("enter", event));
            if event == LoopEvent::Wake {
                let delivery = inner.upgrade().expect("the loop is alive");
                assert_eq!(delivery.deliver(LoopEvent::Timer(2)), Flow::Continue);
            }
            log.borrow_mut().push(("leave", event));
            Flow::Continue
        }));
        delivery.deliver(LoopEvent::Wake);
        assert_eq!(
            *steps.borrow(),
            [
                ("enter", LoopEvent::Wake),
                ("leave", LoopEvent::Wake),
                ("enter", LoopEvent::Timer(2)),
                ("leave", LoopEvent::Timer(2)),
            ]
        );
    }

    #[test]
    fn nothing_is_delivered_after_the_handler_asked_to_exit() {
        let delivery = Delivery::<Handler>::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        delivery.deliver(LoopEvent::Quit);
        delivery.deliver(LoopEvent::Wake);
        assert_eq!(delivery.install(recording(&seen)), Flow::Exit);
        assert_eq!(delivery.deliver(LoopEvent::Wake), Flow::Continue);
        assert_eq!(*seen.borrow(), [LoopEvent::Quit]);
    }

    #[test]
    fn the_next_loop_starts_clean_after_the_handler_was_removed() {
        let delivery = Delivery::<Handler>::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        delivery.install(recording(&seen));
        assert_eq!(delivery.deliver(LoopEvent::Quit), Flow::Exit);
        assert!(delivery.remove().is_some());
        assert!(!delivery.exited());
        delivery.deliver(LoopEvent::Wake);
        assert_eq!(delivery.install(recording(&seen)), Flow::Continue);
        assert_eq!(*seen.borrow(), [LoopEvent::Quit, LoopEvent::Wake]);
    }

    #[test]
    fn a_waiting_timer_is_queued_once_and_a_stopped_one_is_forgotten() {
        let delivery = Delivery::<Handler>::new();
        let seen = Rc::new(RefCell::new(Vec::new()));
        for event in [
            LoopEvent::Timer(1),
            LoopEvent::Timer(2),
            LoopEvent::Timer(1),
            LoopEvent::Wake,
            LoopEvent::Wake,
        ] {
            delivery.deliver(event);
        }
        delivery.forget_timer(2);
        delivery.install(recording(&seen));
        assert_eq!(*seen.borrow(), [LoopEvent::Timer(1), LoopEvent::Wake, LoopEvent::Wake]);
    }

    #[test]
    fn a_timer_never_fires_closer_than_ten_milliseconds() {
        assert!((timer_seconds(0) - 0.01).abs() < f64::EPSILON);
        assert!((timer_seconds(1_500) - 1.5).abs() < f64::EPSILON);
    }
}

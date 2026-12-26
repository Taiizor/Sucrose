//! When a tap of the Mac's sound is torn down and built again, and the supervisor that never waits. Nothing here calls
//! Core Audio, so all of it is tested on every OS; on macOS `tap` is the worker behind it.
//!
//! Two threads. The supervising thread settles the bands and applies the rules; it never calls Core Audio and never joins
//! the thread that does, so ending a capture takes one turn of its loop, also while a call hangs. The Core Audio thread
//! does every call. A process has one of them at most ([`Seat`]).

use std::{
    collections::BTreeSet,
    io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use crate::{
    SysInfoError,
    visualizer::{Bands, Visualizer},
};

/// How long after the last of several signals the tap is built again.
const DEBOUNCE: Duration = Duration::from_secs(1);
/// The waits after a build that failed: after the first, after the second, after every later one.
const BACKOFF: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(30)];
/// How long after a call that hung has returned the next build comes.
const AFTER_STUCK: Duration = Duration::from_secs(30);
/// The least time between two builds that exact zeros ask for.
const ZERO_BUILD_EVERY: Duration = Duration::from_secs(60);
/// The wall clock ran this much further than the monotonic one (which stands while a Mac sleeps): the Mac slept.
const WAKE_GAP: Duration = Duration::from_secs(5);
/// Exact zeros or no buffer for this long, and the programs that play are asked for. A tap that was killed with its
/// process leaves a working successor (06-PROBE.md d_tap_kill is `hears`), so the first time waits as long.
const QUIET_BEFORE_ASKING: Duration = Duration::from_secs(5);
/// The turn of the supervisor while the bands move, and at rest.
const BUSY_TURN: Duration = Duration::from_millis(20);
const REST_TURN: Duration = Duration::from_millis(250);
/// No buffer for this long and silence is fed for the time that passed, as the Windows capture does.
const SILENCE_AFTER: Duration = Duration::from_millis(40);
/// The most silence one feed adds, in frames: the length of the FFT window.
const MAX_SILENCE_FRAMES: f64 = 4096.0;
/// How many frames the ring between the IO block and the supervisor holds (0.68 s at 48 kHz), a power of two.
const RING: usize = 1 << 15;

/// How long a call of Core Audio may take before it counts as hanging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) short: Duration,
    pub(crate) long: Duration,
}

/// Short: ten times the slowest call measured (06-PROBE.md d_tap_slowest, 308 ms) is 3.1 s, and never under 5 s.
/// Long: macOS may ask its question inside the calls that start the capture and gives up after 60 s; an app nobody was
/// asked for waited 30 s there (d_tap_unasked).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) const LIMITS: Limits = Limits {
    short: Duration::from_secs(5),
    long: Duration::from_secs(70),
};

/// Which of the two [`Limits`] a call has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Short,
    Long,
}

/// What the rules are told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TapEvent {
    /// Another device is the default output.
    DefaultOutput,
    /// The device of the tap is gone.
    DeviceDied,
    /// The device of the tap runs at another rate.
    RateChanged,
    /// Core Audio restarted: every object and listener is gone.
    ServiceRestarted,
    /// The two clocks, once a turn: a wall clock that ran ahead means the Mac slept.
    Clocks { wall: SystemTime, steady: Instant },
    /// The tap gave nothing but zeros for a while; these processes have running output meanwhile.
    Zeros { playing: Vec<u32> },
    /// A buffer that is not all zeros came.
    Heard,
    /// A tap stands.
    Built,
    /// A tap could not be built.
    Failed,
    /// A call of Core Audio does not return.
    Stuck,
    /// That call returned after all.
    Returned,
}

/// What the Core Audio thread does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    TearDown,
    Build,
}

/// What the supervisor asks of the Core Audio thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    /// Build a tap, the one that stands torn down first.
    Build,
    TearDown,
    /// Say which processes have running output ([`TapEvent::Zeros`]).
    Playing,
    /// Say [`TapEvent::RateChanged`] when a device of the tap runs at another rate than at the build.
    CheckRate,
}

/// What the Core Audio thread and the listeners say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Report {
    Event(TapEvent),
    /// A listener saw a rate being set; only the Core Audio thread reads whether it is another one.
    RateMayHaveChanged,
}

/// The ends the Core Audio thread works with.
pub(crate) struct Link {
    /// Closed when the capture ends: the thread tears its tap down and returns.
    pub(crate) orders: mpsc::Receiver<Order>,
    pub(crate) reports: mpsc::Sender<Report>,
    /// Where the samples go.
    pub(crate) sink: Arc<Sink>,
    /// Where every call of Core Audio is named while it runs.
    pub(crate) watch: Arc<Watch>,
}

/// A thread that panicked while it held one of these locks leaves the value whole: each change is one assignment.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The call of Core Audio that runs now.
#[derive(Debug, Clone, Copy)]
struct Call {
    number: u64,
    name: &'static str,
    kind: Kind,
    since: Instant,
}

/// Which call the Core Audio thread is in, and whether its capture has ended.
#[derive(Debug, Default)]
pub(crate) struct Watch {
    /// How many calls began, and the one that runs.
    call: Mutex<(u64, Option<Call>)>,
    closed: AtomicBool,
}

/// The one Core Audio thread of a process: taken before the thread starts, given back when it ends, also by a panic.
pub(crate) struct Seat(&'static AtomicBool);

/// The state of the rules.
#[derive(Debug)]
pub(crate) struct Rebuild {
    /// Whether a tap stands, as far as the worker has said.
    up: bool,
    /// When the signals that came ask for a build.
    signalled: Option<Instant>,
    /// When a build is due without a signal: the first one, one after a failure, one after a call that hung.
    retry: Option<Instant>,
    /// No build before this, after a call that hung.
    hold: Option<Instant>,
    stuck: bool,
    failures: usize,
    clocks: Option<(SystemTime, Instant)>,
    /// The playing processes the last build for exact zeros was asked with, and when.
    asked: Option<BTreeSet<u32>>,
    asked_at: Option<Instant>,
}

/// What the supervisor keeps of the samples: the visualizer and where it has read the ring.
struct Analyser {
    visualizer: Visualizer,
    read: u64,
    buffers: u64,
    last_buffer: Option<Instant>,
    block: Vec<f32>,
}

/// Where the IO block puts the samples of the tap and where the supervisor makes bands of them. The IO block runs on a
/// real-time thread: [`Sink::push`] stores atomics and nothing else (no allocation, no lock).
pub(crate) struct Sink {
    /// One frame a slot, the left sample in the low half, so a frame is never torn.
    ring: Vec<AtomicU64>,
    /// How many frames were written so far.
    written: AtomicU64,
    buffers: AtomicU64,
    /// The buffers that held a sample other than 0.
    heard: AtomicU64,
    /// The highest magnitude so far, as the bits of an `f32` (they order as the numbers do).
    peak: AtomicU32,
    rate: AtomicU32,
    /// The supervisor's alone; the IO block never takes it.
    analyser: Mutex<Analyser>,
}

impl Watch {
    pub(crate) fn during<T>(&self, _name: &'static str, _kind: Kind, call: impl FnOnce() -> T) -> T {
        call()
    }

    pub(crate) fn closed(&self) -> bool {
        false
    }
}

impl Seat {
    pub(crate) fn take(flag: &'static AtomicBool) -> Option<Self> {
        Some(Self(flag))
    }
}

impl Rebuild {
    pub(crate) fn new(_now: Instant) -> Self {
        Self {
            up: false,
            signalled: None,
            retry: None,
            hold: None,
            stuck: false,
            failures: 0,
            clocks: None,
            asked: None,
            asked_at: None,
        }
    }

    pub(crate) fn on(&mut self, _event: TapEvent, _now: Instant) {}

    pub(crate) fn due(&mut self, _now: Instant) -> Option<Step> {
        None
    }
}

impl Sink {
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            ring: Vec::new(),
            written: AtomicU64::new(0),
            buffers: AtomicU64::new(0),
            heard: AtomicU64::new(0),
            peak: AtomicU32::new(0),
            rate: AtomicU32::new(rate),
            analyser: Mutex::new(Analyser {
                visualizer: Visualizer::new(rate),
                read: 0,
                buffers: 0,
                last_buffer: None,
                block: Vec::new(),
            }),
        }
    }

    pub(crate) fn set_rate(&self, _rate: u32) {}

    pub(crate) fn push(&self, _samples: &[f32], _channels: usize) {}

    pub(crate) fn push_silence(&self, _frames: usize) {}

    pub(crate) fn settle(&self, _now: Instant, _latest: &Mutex<Bands>) -> bool {
        false
    }

    pub(crate) fn heard(&self) -> u64 {
        0
    }

    pub(crate) fn peak(&self) -> f32 {
        0.0
    }
}

pub(crate) fn spawn(
    latest: Arc<Mutex<Bands>>,
    stopped: mpsc::Receiver<()>,
    ready: mpsc::SyncSender<Result<String, SysInfoError>>,
    seat: &'static AtomicBool,
    limits: Limits,
    worker: impl FnOnce(Link) + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    // Not yet: the worker runs on the thread of the capture itself, which a drop joins.
    thread::Builder::new().name("audio-capture".to_owned()).spawn(move || {
        let _ = ready.send(Ok("Core Audio tap".to_owned()));
        let _ = (latest, seat, limits);
        let (orders, taken) = mpsc::channel();
        let (reports, _kept) = mpsc::channel();
        let _ = orders.send(Order::Build);
        worker(Link {
            orders: taken,
            reports,
            sink: Arc::new(Sink::new(48_000)),
            watch: Arc::default(),
        });
        let _ = stopped.recv();
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::visualizer::BAND_COUNT;

    const fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    const fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// Rules whose first tap stands.
    fn built(start: Instant) -> Rebuild {
        let mut rebuild = Rebuild::new(start);
        assert_eq!(rebuild.due(start), Some(Step::Build), "the first build comes at once");
        rebuild.on(TapEvent::Built, start);
        assert_eq!(rebuild.due(start), None);
        rebuild
    }

    /// The steps that are due at `now`.
    fn steps(rebuild: &mut Rebuild, now: Instant) -> Vec<Step> {
        std::iter::from_fn(|| rebuild.due(now)).take(4).collect()
    }

    #[test]
    fn several_signals_give_one_rebuild_after_a_second() {
        let start = Instant::now();
        let mut rebuild = built(start);
        let at = start + secs(10);

        rebuild.on(TapEvent::DefaultOutput, at);
        rebuild.on(TapEvent::DeviceDied, at + ms(100));
        rebuild.on(TapEvent::RateChanged, at + ms(200));
        rebuild.on(TapEvent::ServiceRestarted, at + ms(400));

        assert_eq!(steps(&mut rebuild, at + ms(1300)), [], "a second after the last signal, not after the first");
        assert_eq!(steps(&mut rebuild, at + ms(1400)), [Step::TearDown, Step::Build]);
        rebuild.on(TapEvent::Built, at + secs(2));
        assert_eq!(steps(&mut rebuild, at + secs(100)), [], "one rebuild for all of them");
    }

    #[test]
    fn a_wake_is_seen_from_the_clocks() {
        let start = Instant::now();
        let wall = SystemTime::UNIX_EPOCH + secs(1_000_000);
        let clocks = |ahead: Duration, steady: Duration| TapEvent::Clocks {
            wall: wall + steady + ahead,
            steady: start + steady,
        };
        let mut rebuild = built(start);

        rebuild.on(clocks(Duration::ZERO, secs(1)), start + secs(1));
        rebuild.on(clocks(secs(1), secs(2)), start + secs(2));
        assert_eq!(steps(&mut rebuild, start + secs(10)), [], "a second ahead is no sleep");

        rebuild.on(
            TapEvent::Clocks {
                wall: SystemTime::UNIX_EPOCH,
                steady: start + secs(11),
            },
            start + secs(11),
        );
        assert_eq!(steps(&mut rebuild, start + secs(20)), [], "a clock set back is no sleep");

        let mut rebuild = built(start);
        rebuild.on(clocks(Duration::ZERO, secs(1)), start + secs(1));
        rebuild.on(clocks(secs(60), secs(2)), start + secs(2));
        assert_eq!(steps(&mut rebuild, start + secs(3)), [Step::TearDown, Step::Build]);
    }

    #[test]
    fn zeros_ask_for_one_rebuild_while_the_same_programs_play() {
        let start = Instant::now();
        let mut rebuild = built(start);
        let zeros = |playing: &[u32]| TapEvent::Zeros {
            playing: playing.to_vec(),
        };
        // Whether a rebuild follows the event told at `at`; it is built at once when it does.
        let mut asks = |event: TapEvent, at: u64| {
            rebuild.on(event, start + secs(at));
            let steps = steps(&mut rebuild, start + secs(at + 1));
            if steps.is_empty() {
                return false;
            }
            assert_eq!(steps, [Step::TearDown, Step::Build]);
            rebuild.on(TapEvent::Built, start + secs(at + 1));
            true
        };

        assert!(!asks(zeros(&[]), 10), "nothing plays, so zeros are right");
        assert!(asks(zeros(&[7]), 20));
        assert!(!asks(zeros(&[7]), 90), "the same program plays on");
        assert!(!asks(zeros(&[]), 100), "it stopped");
        assert!(!asks(zeros(&[7]), 110), "and it is the same one");
        assert!(asks(zeros(&[7, 8]), 120), "a new program plays");
        assert!(!asks(zeros(&[7, 8, 9]), 150), "not twice within a minute");
        assert!(asks(zeros(&[7, 8, 9]), 190));
        assert!(!asks(TapEvent::Heard, 200));
        assert!(!asks(zeros(&[7]), 210), "still within a minute");
        assert!(asks(zeros(&[7]), 260), "sound was heard in between");
    }

    #[test]
    fn no_device_is_tried_again_later() {
        let start = Instant::now();
        let mut rebuild = Rebuild::new(start);
        assert_eq!(rebuild.due(start), Some(Step::Build));

        let mut at = start;
        for wait in [secs(2), secs(5), secs(30), secs(30)] {
            rebuild.on(TapEvent::Failed, at);
            assert_eq!(rebuild.due(at + wait - ms(1)), None, "not before {wait:?}");
            at += wait;
            assert_eq!(rebuild.due(at), Some(Step::Build), "after {wait:?}");
        }

        rebuild.on(TapEvent::Built, at);
        rebuild.on(TapEvent::DefaultOutput, at);
        assert_eq!(steps(&mut rebuild, at + secs(1)), [Step::TearDown, Step::Build]);
        rebuild.on(TapEvent::Failed, at + secs(1));
        assert_eq!(rebuild.due(at + secs(3)), Some(Step::Build), "a tap that stood starts the waits anew");
    }

    #[test]
    fn a_stuck_call_ends_the_attempts() {
        let start = Instant::now();
        let mut rebuild = Rebuild::new(start);
        assert_eq!(rebuild.due(start), Some(Step::Build));

        rebuild.on(TapEvent::Stuck, start + secs(70));
        rebuild.on(TapEvent::DefaultOutput, start + secs(71));
        rebuild.on(TapEvent::ServiceRestarted, start + secs(200));
        assert_eq!(steps(&mut rebuild, start + secs(3600)), [], "nothing while the call hangs");

        rebuild.on(TapEvent::Returned, start + secs(3600));
        rebuild.on(TapEvent::Failed, start + secs(3600));
        assert_eq!(steps(&mut rebuild, start + secs(3629)), []);
        assert_eq!(steps(&mut rebuild, start + secs(3630)), [Step::Build], "30 s after it has returned");

        // A build that hung and succeeded after all is not built again.
        rebuild.on(TapEvent::Stuck, start + secs(3700));
        rebuild.on(TapEvent::Returned, start + secs(3701));
        rebuild.on(TapEvent::Built, start + secs(3702));
        assert_eq!(steps(&mut rebuild, start + secs(7200)), []);
    }

    /// A tone of 440 Hz, both channels, `frames` long from the frame `from` on.
    fn tone(from: usize, frames: usize) -> Vec<f32> {
        (from..from + frames)
            .flat_map(|frame| {
                let value = (frame as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.2;
                [value, value]
            })
            .collect()
    }

    fn highest(latest: &Mutex<Bands>) -> f64 {
        let bands = lock(latest);
        bands.mono.iter().chain(&bands.left).chain(&bands.right).fold(0.0, |high, value| high.max(*value))
    }

    #[test]
    fn the_bands_fall_to_zero_when_no_buffer_comes() {
        let start = Instant::now();
        let sink = Sink::new(48_000);
        let latest = Mutex::new(Bands::silent());

        let mut moving = false;
        for turn in 0..50 {
            sink.push(&tone(turn * 960, 960), 2);
            moving = sink.settle(start + ms(20) * turn as u32, &latest);
        }
        assert!(moving);
        assert!(highest(&latest) > 0.1, "the tone moves the bands: {}", highest(&latest));
        assert_eq!(lock(&latest).mono.len(), BAND_COUNT);
        assert!((sink.peak() - 0.2).abs() < 0.001, "{}", sink.peak());
        assert_eq!(sink.heard(), 50);

        for turn in 50..450 {
            moving = sink.settle(start + ms(20) * turn, &latest);
        }
        assert!(!moving);
        assert_eq!(highest(&latest), 0.0);

        // Buffers of exact zeros, as a silent Mac delivers them, are not heard and move nothing.
        for turn in 450..460 {
            sink.push_silence(960);
            moving = sink.settle(start + ms(20) * turn, &latest);
        }
        assert!(!moving);
        assert_eq!(highest(&latest), 0.0);
        assert_eq!(sink.heard(), 50);
    }

    #[test]
    fn another_rate_starts_the_bands_anew() {
        let start = Instant::now();
        let sink = Sink::new(48_000);
        let latest = Mutex::new(Bands::silent());
        for turn in 0..20 {
            sink.push(&tone(turn * 960, 960), 2);
            sink.settle(start + ms(20) * turn as u32, &latest);
        }
        assert!(highest(&latest) > 0.0);

        sink.set_rate(44_100);
        sink.settle(start + secs(1), &latest);

        assert_eq!(highest(&latest), 0.0);
    }

    /// A capture over `worker`, started as the capture starts it, and how long it took to report ready.
    struct Started {
        stop: mpsc::Sender<()>,
        thread: JoinHandle<()>,
        took: Duration,
    }

    impl Started {
        fn new(seat: &'static AtomicBool, worker: impl FnOnce(Link) + Send + 'static) -> Self {
            let (stop, stopped) = mpsc::channel();
            let (ready, started) = mpsc::sync_channel(1);
            let limits = Limits {
                short: ms(50),
                long: ms(100),
            };
            let before = Instant::now();
            let latest = Arc::new(Mutex::new(Bands::silent()));
            let thread = spawn(latest, stopped, ready, seat, limits, worker).expect("a thread");
            let format = started.recv_timeout(secs(10)).expect("ready").expect("no error");
            assert_eq!(format, "Core Audio tap");
            Self {
                stop,
                thread,
                took: before.elapsed(),
            }
        }

        /// Ends the capture; how long that took.
        fn end(self) -> Duration {
            let before = Instant::now();
            drop(self.stop);
            self.thread.join().expect("the supervisor ends");
            before.elapsed()
        }
    }

    #[test]
    fn a_start_and_a_drop_return_while_a_call_hangs() {
        static SEAT: AtomicBool = AtomicBool::new(false);
        let (release, gate) = mpsc::channel::<()>();
        let (entered, in_call) = mpsc::channel();
        let first = Started::new(&SEAT, move |link: Link| {
            while let Ok(order) = link.orders.recv() {
                if order == Order::Build && !link.watch.closed() {
                    link.watch.during("a call that hangs", Kind::Long, || {
                        entered.send(()).expect("the test listens");
                        let _ = gate.recv_timeout(secs(30));
                    });
                }
            }
        });
        assert!(first.took < ms(300), "start took {:?}", first.took);
        in_call.recv_timeout(secs(10)).expect("the worker is in its call");
        // Long enough for the call to count as hanging.
        thread::sleep(ms(600));
        let took = first.end();
        assert!(took < ms(300), "the drop took {took:?}");

        static WORKERS: AtomicUsize = AtomicUsize::new(0);
        let second = Started::new(&SEAT, |link: Link| {
            WORKERS.fetch_add(1, Ordering::SeqCst);
            while link.orders.recv().is_ok() {}
        });
        thread::sleep(ms(600));
        assert!(second.took < ms(300), "start took {:?}", second.took);
        assert_eq!(WORKERS.load(Ordering::SeqCst), 0, "the first thread holds the seat");
        let took = second.end();
        assert!(took < ms(300), "the drop took {took:?}");

        release.send(()).expect("the first worker waits");
        let until = Instant::now() + secs(10);
        while SEAT.load(Ordering::SeqCst) && Instant::now() < until {
            thread::sleep(ms(10));
        }
        assert!(!SEAT.load(Ordering::SeqCst), "the seat is free when the first thread ended");
        assert!(Seat::take(&SEAT).is_some());
    }

    #[test]
    fn the_supervisor_gives_the_worker_its_orders() {
        static SEAT: AtomicBool = AtomicBool::new(false);
        let (seen, orders) = mpsc::channel();
        let capture = Started::new(&SEAT, move |link: Link| {
            while let Ok(order) = link.orders.recv() {
                let _ = seen.send(order);
                let report = match order {
                    Order::Build => Report::Event(TapEvent::Built),
                    Order::TearDown => continue,
                    Order::Playing => continue,
                    Order::CheckRate => Report::Event(TapEvent::RateChanged),
                };
                let _ = link.reports.send(report);
                if order == Order::Build {
                    let _ = link.reports.send(Report::RateMayHaveChanged);
                }
                if order == Order::CheckRate {
                    break;
                }
            }
            while link.orders.recv().is_ok() {}
        });
        let next = || orders.recv_timeout(secs(10)).expect("an order");

        assert_eq!(next(), Order::Build);
        assert_eq!(next(), Order::CheckRate);
        assert_eq!(next(), Order::TearDown, "the rate changed, so the tap is built again");
        capture.end();
        assert_eq!(LIMITS.short, secs(5));
        assert_eq!(LIMITS.long, secs(70));
    }
}

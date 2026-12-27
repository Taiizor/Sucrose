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
/// A tap that stood this long before the next change ends a series of rebuilds.
const STOOD: Duration = Duration::from_secs(10);
/// How many rebuilds of a series come after [`DEBOUNCE`] alone; every further one waits as after a build that failed.
const RAPID_REBUILDS: usize = 2;
/// How long after a call that hung has returned the next build comes.
const AFTER_STUCK: Duration = Duration::from_secs(30);
/// The least time between two builds that exact zeros ask for, by how many in a row brought no sound back.
const ZERO_WAITS: [Duration; 7] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(300),
];
/// Where in [`ZERO_WAITS`] the wait stands at most once sound was heard or a program began to play: 20 s.
const ZERO_WAIT_AFTER_SOUND: usize = 2;
/// Sound this soon after a build for zeros shows that the tap before was deaf and the Mac was not silent: a new tap hears
/// a program that plays from its first buffer (06-PROBE.md d_tap_hears).
const HEARD_AT_ONCE: Duration = Duration::from_secs(1);
/// The wall clock ran this much further than the monotonic one (which stands while a Mac sleeps): the Mac slept.
const WAKE_GAP: Duration = Duration::from_secs(5);
/// Exact zeros or no buffer for this long, and the programs that play are asked for. A tap that was killed with its
/// process leaves a working successor (06-PROBE.md d_tap_kill is `hears`), so the first time waits as long.
const QUIET_BEFORE_ASKING: Duration = Duration::from_secs(2);
/// How long until they are asked for again while it stays quiet.
const ASK_AGAIN: Duration = Duration::from_secs(5);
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
/// Long, for building a tap and taking it down: macOS may ask its question inside the calls that start the capture and
/// gives up after 60 s, and while the question stands every other call waits too, the ones that take a half-built tap down
/// among them (30 s each, d_tap_unasked). That is no hang, and the next build is not to be held back for it.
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
    /// Say what is another than at the build, when something is: the default output, the life or the rate of a device.
    Check,
}

/// What the Core Audio thread and the listeners say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Report {
    Event(TapEvent),
    /// A listener was called. Core Audio also calls it when the value is the one from before (a rate that is set again,
    /// the default output while an aggregate device comes or goes), so the Core Audio thread reads what is true.
    MayHaveChanged,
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
    /// When the last tap was built that a change asked for.
    built_at: Option<Instant>,
    /// How many changes in a row met a tap that had not stood for [`STOOD`].
    rapid: usize,
    clocks: Option<(SystemTime, Instant)>,
    /// The processes that played at the last look.
    playing: BTreeSet<u32>,
    /// When the build is due that exact zeros ask for.
    zeros: Option<Instant>,
    /// When the last build for zeros was ordered, and how many in a row brought no sound back.
    zeros_built: Option<Instant>,
    fruitless: usize,
    /// Whether the build that runs was for zeros alone, and until when sound proves it right once it stands.
    for_zeros: bool,
    proof: Option<Instant>,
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
    /// Runs `call` under its name, so that the supervisor sees when it does not return.
    pub(crate) fn during<T>(&self, name: &'static str, kind: Kind, call: impl FnOnce() -> T) -> T {
        {
            let mut running = lock(&self.call);
            running.0 += 1;
            running.1 = Some(Call {
                number: running.0,
                name,
                kind,
                since: Instant::now(),
            });
        }
        let result = call();
        lock(&self.call).1 = None;
        result
    }

    /// Whether the capture of this thread has ended, so that nothing more is built for it.
    pub(crate) fn closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }

    fn current(&self) -> Option<Call> {
        lock(&self.call).1
    }
}

impl Seat {
    /// The seat of `flag`; `None` while another thread holds it.
    pub(crate) fn take(flag: &'static AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(flag))
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Waits until no thread holds the seat of `flag`, for `limit` at most; whether it is free.
pub(crate) fn left_within(flag: &AtomicBool, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    while flag.load(Ordering::Acquire) {
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
    true
}

impl Rebuild {
    /// Rules that want the first build at once.
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            up: false,
            signalled: None,
            retry: Some(now),
            hold: None,
            stuck: false,
            failures: 0,
            built_at: None,
            rapid: 0,
            clocks: None,
            playing: BTreeSet::new(),
            zeros: None,
            zeros_built: None,
            fruitless: 0,
            for_zeros: false,
            proof: None,
        }
    }

    /// Whether a tap stands.
    pub(crate) fn is_up(&self) -> bool {
        self.up
    }

    pub(crate) fn on(&mut self, event: TapEvent, now: Instant) {
        match event {
            TapEvent::DefaultOutput | TapEvent::DeviceDied | TapEvent::RateChanged | TapEvent::ServiceRestarted => {
                self.signal(now);
            }
            TapEvent::Clocks { wall, steady } => {
                if let Some((wall_before, steady_before)) = self.clocks.replace((wall, steady))
                    && let Ok(passed) = wall.duration_since(wall_before)
                    && passed > steady.saturating_duration_since(steady_before) + WAKE_GAP
                {
                    self.signal(now);
                }
            }
            TapEvent::Zeros { playing } => self.zeros(&playing, now),
            TapEvent::Heard => {
                self.zeros = None;
                if self.proof.take().is_some_and(|until| now <= until) {
                    self.fruitless = 0;
                }
                self.fruitless = self.fruitless.min(ZERO_WAIT_AFTER_SOUND);
            }
            TapEvent::Built => {
                self.up = true;
                self.failures = 0;
                self.retry = None;
                if std::mem::take(&mut self.for_zeros) {
                    self.proof = Some(now + HEARD_AT_ONCE);
                } else {
                    self.built_at = Some(now);
                }
            }
            TapEvent::Failed => {
                self.up = false;
                self.retry = Some(now + BACKOFF[self.failures.min(BACKOFF.len() - 1)]);
                self.failures = self.failures.saturating_add(1);
            }
            TapEvent::Stuck => self.stuck = true,
            TapEvent::Returned => {
                self.stuck = false;
                self.hold = Some(now + AFTER_STUCK);
                if !self.up {
                    self.retry = Some(now + AFTER_STUCK);
                }
            }
        }
    }

    /// A change asks for a build, a second after the last signal of a burst. Building a tap makes and removes an audio
    /// device, for which Core Audio looks at its devices again, so a build could bring the next signal about, and every one
    /// makes the volume keys of the Mac wait. So a series of changes that each meet a new tap waits longer and longer.
    fn signal(&mut self, now: Instant) {
        let settled = now + DEBOUNCE;
        if let Some(at) = self.signalled {
            self.signalled = Some(at.max(settled));
            return;
        }
        let stood = self
            .built_at
            .is_none_or(|at| now.saturating_duration_since(at) >= STOOD);
        self.rapid = if stood { 0 } else { self.rapid.saturating_add(1) };
        self.signalled = Some(match self.rapid.checked_sub(RAPID_REBUILDS + 1) {
            None => settled,
            Some(further) => now + BACKOFF[further.min(BACKOFF.len() - 1)],
        });
    }

    /// Exact zeros while `playing` have running output. Two things look like this: programs that are silent with an open
    /// output, and a tap that went deaf, which macOS 26 brings about when a program hands over its sound late once
    /// (06-PROBE.md d_tap_hears). Only a new tap tells them apart. So one is built at once, and while the builds bring no
    /// sound the next one waits longer each time ([`ZERO_WAITS`]). A Mac on which nothing plays asks for none.
    fn zeros(&mut self, playing: &[u32], now: Instant) {
        // The answer to a question about a tap that was torn down meanwhile.
        if !self.up {
            return;
        }
        let playing: BTreeSet<u32> = playing.iter().copied().collect();
        if playing.iter().any(|process| !self.playing.contains(process)) {
            self.fruitless = self.fruitless.min(ZERO_WAIT_AFTER_SOUND);
        }
        self.playing = playing;
        self.zeros = (!self.playing.is_empty()).then(|| {
            self.zeros_built.map_or(now, |at| {
                now.max(at + ZERO_WAITS[self.fruitless.min(ZERO_WAITS.len() - 1)])
            })
        });
    }

    /// The next step that is due; asked again after a [`Step::TearDown`], it gives the [`Step::Build`] that follows.
    pub(crate) fn due(&mut self, now: Instant) -> Option<Step> {
        if self.stuck || self.hold.is_some_and(|until| now < until) {
            return None;
        }
        let due = |at: Option<Instant>| at.is_some_and(|at| now >= at);
        let changed = due(self.signalled) || due(self.retry);
        if !changed && !due(self.zeros) {
            return None;
        }
        if self.up {
            self.up = false;
            return Some(Step::TearDown);
        }
        self.for_zeros = !changed;
        if self.for_zeros {
            self.zeros_built = Some(now);
            self.fruitless = self.fruitless.saturating_add(1);
        }
        self.signalled = None;
        self.retry = None;
        self.zeros = None;
        self.hold = None;
        Some(Step::Build)
    }
}

/// The bits of the magnitude of a sample; 0 for one that is not a number.
fn magnitude(sample: f32) -> u32 {
    if sample.is_finite() { sample.abs().to_bits() } else { 0 }
}

impl Analyser {
    /// Pushes the block into the visualizer, a result every 16 ms of it at most, and publishes the latest one. Zeros that
    /// meet bands at rest change nothing and cost nothing.
    fn feed(&mut self, latest: &Mutex<Bands>) -> bool {
        let sound = self.block.iter().any(|sample| *sample != 0.0);
        if !sound && self.visualizer.is_idle() {
            return false;
        }
        let step = (self.visualizer.sample_rate() as usize * 16 / 1000).max(1) * 2;
        for part in self.block.chunks(step) {
            self.visualizer.push(part, 2);
            if let Some(bands) = self.visualizer.take() {
                *lock(latest) = bands;
            }
        }
        sound
    }
}

impl Sink {
    /// A sink for samples at `rate` Hz.
    pub(crate) fn new(rate: u32) -> Self {
        Self {
            ring: std::iter::repeat_with(AtomicU64::default).take(RING).collect(),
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

    /// The rate of the buffers from now on, from the Core Audio thread.
    pub(crate) fn set_rate(&self, rate: u32) {
        self.rate.store(rate, Ordering::Release);
    }

    /// One buffer of interleaved samples of `channels` channels: the first is the left one, the second the right one, a
    /// mono buffer feeds both. For the IO block, which is its only caller.
    pub(crate) fn push(&self, samples: &[f32], channels: usize) {
        let frames = samples.chunks_exact(channels.max(1)).map(|frame| {
            let left = frame.first().copied().unwrap_or(0.0);
            (left, frame.get(1).copied().unwrap_or(left))
        });
        self.store(frames);
    }

    /// A buffer of `frames` frames that holds no data: silence that took its time.
    pub(crate) fn push_silence(&self, frames: usize) {
        self.store(std::iter::repeat_n((0.0, 0.0), frames.min(RING)));
    }

    /// Atomics only: this runs on the real-time thread.
    fn store(&self, frames: impl Iterator<Item = (f32, f32)>) {
        let mut at = self.written.load(Ordering::Relaxed);
        let mut peak = 0;
        for (left, right) in frames {
            if let Some(slot) = self.ring.get(at as usize & (RING - 1)) {
                let frame = u64::from(left.to_bits()) | (u64::from(right.to_bits()) << 32);
                slot.store(frame, Ordering::Relaxed);
            }
            at = at.wrapping_add(1);
            peak = peak.max(magnitude(left)).max(magnitude(right));
        }
        self.written.store(at, Ordering::Release);
        if peak > 0 {
            self.peak.fetch_max(peak, Ordering::Relaxed);
            self.heard.fetch_add(1, Ordering::Relaxed);
        }
        self.buffers.fetch_add(1, Ordering::Release);
    }

    /// Makes bands of what has come, into `latest`. Once no buffer has come for 40 ms the time that passed is fed as
    /// silence until the bands are at rest, so they fall between two taps, on a Mac that calls nobody while nothing plays
    /// and while a call hangs. Whether the bands move.
    pub(crate) fn settle(&self, now: Instant, latest: &Mutex<Bands>) -> bool {
        let mut analyser = lock(&self.analyser);
        let analyser = &mut *analyser;
        let rate = self.rate.load(Ordering::Acquire).max(1);
        if analyser.visualizer.sample_rate() != rate {
            analyser.visualizer = Visualizer::new(rate);
            *lock(latest) = Bands::silent();
        }
        let mut sound = false;
        let buffers = self.buffers.load(Ordering::Acquire);
        if buffers != analyser.buffers {
            analyser.buffers = buffers;
            analyser.last_buffer = Some(now);
            let written = self.written.load(Ordering::Acquire);
            let from = analyser.read.max(written.saturating_sub(RING as u64));
            analyser.read = written;
            analyser.block.clear();
            for at in from..written {
                let frame = self
                    .ring
                    .get(at as usize & (RING - 1))
                    .map_or(0, |slot| slot.load(Ordering::Relaxed));
                analyser.block.push(f32::from_bits(frame as u32));
                analyser.block.push(f32::from_bits((frame >> 32) as u32));
            }
            sound = analyser.feed(latest);
        } else if let Some(last) = analyser.last_buffer
            && !analyser.visualizer.is_idle()
            && now.saturating_duration_since(last) >= SILENCE_AFTER
        {
            let frames = (now.saturating_duration_since(last).as_secs_f64() * f64::from(rate)).min(MAX_SILENCE_FRAMES);
            analyser.block.clear();
            analyser.block.resize(frames as usize * 2, 0.0);
            analyser.last_buffer = Some(now);
            analyser.feed(latest);
        }
        sound || !analyser.visualizer.is_idle()
    }

    /// How many buffers held sound so far.
    pub(crate) fn heard(&self) -> u64 {
        self.heard.load(Ordering::Relaxed)
    }

    /// The highest magnitude of a sample so far.
    pub(crate) fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }
}

/// The Core Audio thread of one capture, as its supervisor sees it.
struct Running {
    orders: mpsc::Sender<Order>,
    reports: mpsc::Receiver<Report>,
    watch: Arc<Watch>,
    rebuild: Rebuild,
    /// The number of the call that was named as hanging.
    stuck: Option<u64>,
    /// How many buffers with sound had come at the last turn.
    heard: u64,
    /// When the programs that play are asked for, if nothing is heard until then.
    ask_at: Instant,
}

impl Running {
    /// Starts the Core Audio thread, which holds `seat` for as long as it lives.
    fn start(seat: Seat, worker: impl FnOnce(Link) + Send + 'static, sink: &Arc<Sink>) -> Option<Self> {
        let (orders, taken) = mpsc::channel();
        let (reports, received) = mpsc::channel();
        let watch = Arc::<Watch>::default();
        let link = Link {
            orders: taken,
            reports,
            sink: Arc::clone(sink),
            watch: Arc::clone(&watch),
        };
        let spawned = thread::Builder::new().name("audio-tap".to_owned()).spawn(move || {
            let _seat = seat;
            worker(link);
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "the thread for the sound of the Mac cannot be started");
            return None;
        }
        let now = Instant::now();
        Some(Self {
            orders,
            reports: received,
            watch,
            rebuild: Rebuild::new(now),
            stuck: None,
            heard: sink.heard(),
            ask_at: now + QUIET_BEFORE_ASKING,
        })
    }

    /// One turn of the rules.
    fn turn(&mut self, now: Instant, sink: &Sink, limits: Limits) {
        // A send that fails means that the thread has ended, which only a panic does; the bands stay at rest then.
        while let Ok(report) = self.reports.try_recv() {
            match report {
                Report::Event(event) => {
                    if event == TapEvent::Built {
                        self.ask_at = now + QUIET_BEFORE_ASKING;
                        // What changed after the build had read it and before its listeners stood told nobody.
                        let _ = self.orders.send(Order::Check);
                    }
                    self.rebuild.on(event, now);
                }
                Report::MayHaveChanged => {
                    let _ = self.orders.send(Order::Check);
                }
            }
        }
        self.look_for_a_hanging_call(now, limits);
        self.rebuild.on(
            TapEvent::Clocks {
                wall: SystemTime::now(),
                steady: now,
            },
            now,
        );
        let heard = sink.heard();
        if heard != self.heard {
            self.heard = heard;
            self.ask_at = now + QUIET_BEFORE_ASKING;
            self.rebuild.on(TapEvent::Heard, now);
        }
        if self.rebuild.is_up() && self.stuck.is_none() && now >= self.ask_at {
            self.ask_at = now + ASK_AGAIN;
            let _ = self.orders.send(Order::Playing);
        }
        while let Some(step) = self.rebuild.due(now) {
            let _ = self.orders.send(match step {
                Step::TearDown => Order::TearDown,
                Step::Build => Order::Build,
            });
        }
    }

    fn look_for_a_hanging_call(&mut self, now: Instant, limits: Limits) {
        let call = self.watch.current();
        if let Some(number) = self.stuck
            && call.is_none_or(|call| call.number != number)
        {
            self.stuck = None;
            tracing::info!("Core Audio has answered again");
            self.rebuild.on(TapEvent::Returned, now);
        }
        if let Some(call) = call
            && self.stuck.is_none()
            && now.saturating_duration_since(call.since)
                >= match call.kind {
                    Kind::Short => limits.short,
                    Kind::Long => limits.long,
                }
        {
            self.stuck = Some(call.number);
            tracing::warn!(
                call = call.name,
                "a Core Audio call does not return; pages get silence until it does"
            );
            self.rebuild.on(TapEvent::Stuck, now);
        }
    }
}

/// The supervisor of one capture: it settles the bands and applies the rules until `stopped` closes, and then closes the
/// order channel of the Core Audio thread without waiting for it. While the thread of an earlier capture holds `seat`,
/// nothing is started and the bands stay at rest.
pub(crate) fn supervise(
    latest: &Mutex<Bands>,
    stopped: &mpsc::Receiver<()>,
    seat: &'static AtomicBool,
    limits: Limits,
    worker: impl FnOnce(Link) + Send + 'static,
) {
    let sink = Arc::new(Sink::new(48_000));
    let mut worker = Some(worker);
    let mut running = None;
    let mut wait = Duration::ZERO;
    while let Err(mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(wait) {
        if worker.is_some()
            && let Some(taken) = Seat::take(seat)
            && let Some(body) = worker.take()
        {
            running = Running::start(taken, body, &sink);
        }
        let now = Instant::now();
        let moving = sink.settle(now, latest);
        if let Some(running) = &mut running {
            running.turn(now, &sink, limits);
        }
        wait = if moving { BUSY_TURN } else { REST_TURN };
    }
    if let Some(running) = running {
        // Before the channel closes, so that an order that still waits is not carried out.
        running.watch.close();
    }
}

/// Starts the supervising thread of a capture. `ready` is told before anything of Core Audio is called.
pub(crate) fn spawn(
    latest: Arc<Mutex<Bands>>,
    stopped: mpsc::Receiver<()>,
    ready: mpsc::SyncSender<Result<String, SysInfoError>>,
    seat: &'static AtomicBool,
    limits: Limits,
    worker: impl FnOnce(Link) + Send + 'static,
) -> io::Result<JoinHandle<()>> {
    thread::Builder::new().name("audio-capture".to_owned()).spawn(move || {
        let _ = ready.send(Ok("Core Audio tap".to_owned()));
        supervise(&latest, &stopped, seat, limits, worker);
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

        assert_eq!(
            steps(&mut rebuild, at + ms(1300)),
            [],
            "a second after the last signal, not after the first"
        );
        assert_eq!(steps(&mut rebuild, at + ms(1400)), [Step::TearDown, Step::Build]);
        rebuild.on(TapEvent::Built, at + secs(2));
        assert_eq!(steps(&mut rebuild, at + secs(100)), [], "one rebuild for all of them");
    }

    #[test]
    fn a_change_that_follows_every_build_is_built_for_less_and_less() {
        let start = Instant::now();
        let mut rebuild = built(start);
        let mut at = start;
        for wait in [secs(1), secs(1), secs(2), secs(5), secs(30), secs(30)] {
            // The build itself brings the signal about, twice.
            at += ms(200);
            rebuild.on(TapEvent::DefaultOutput, at);
            rebuild.on(TapEvent::DefaultOutput, at + ms(1));
            let due = at + wait.max(ms(1001));
            assert_eq!(steps(&mut rebuild, due - ms(1)), [], "not before {wait:?}");
            assert_eq!(
                steps(&mut rebuild, due),
                [Step::TearDown, Step::Build],
                "after {wait:?}"
            );
            at = due;
            rebuild.on(TapEvent::Built, at);
        }

        // A tap that stood ten seconds ends the series: a person who plugs in a headset waits a second again.
        at += secs(10);
        rebuild.on(TapEvent::DefaultOutput, at);
        assert_eq!(steps(&mut rebuild, at + secs(1)), [Step::TearDown, Step::Build]);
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
        assert_eq!(
            steps(&mut rebuild, start + secs(20)),
            [],
            "a clock set back is no sleep"
        );

        let mut rebuild = built(start);
        rebuild.on(clocks(Duration::ZERO, secs(1)), start + secs(1));
        rebuild.on(clocks(secs(60), secs(2)), start + secs(2));
        assert_eq!(steps(&mut rebuild, start + secs(3)), [Step::TearDown, Step::Build]);
    }

    /// What a Mac does in one second, asked once more in the moment in which a tap was built (`true`): whether the tap
    /// hears sound, and which programs have running output.
    type Second<'a> = &'a dyn Fn(u64, bool) -> (bool, Vec<u32>);

    /// The seconds at which a tap is built for zeros while `length` seconds pass, asked as the supervisor asks.
    fn zero_builds(length: u64, mac: Second<'_>) -> Vec<u64> {
        let start = Instant::now();
        let mut rebuild = built(start);
        let mut ask_at = 2;
        let mut builds = Vec::new();
        for second in 0..length {
            let now = start + secs(second);
            let (sound, playing) = mac(second, false);
            if sound {
                rebuild.on(TapEvent::Heard, now);
                ask_at = second + 2;
            } else if second >= ask_at {
                rebuild.on(TapEvent::Zeros { playing }, now);
                ask_at = second + 5;
            }
            match steps(&mut rebuild, now).as_slice() {
                [] => {}
                [Step::TearDown, Step::Build] => {
                    rebuild.on(TapEvent::Built, now);
                    // The new tap hears what plays from its first buffer.
                    if mac(second, true).0 {
                        rebuild.on(TapEvent::Heard, now + ms(250));
                    }
                    ask_at = second + 2;
                    builds.push(second);
                }
                other => panic!("{other:?}"),
            }
        }
        builds
    }

    #[test]
    fn a_deaf_tap_is_replaced_within_seconds_every_time() {
        // Music without a pause; every tap goes deaf after it has heard two seconds of it.
        let heard = std::cell::Cell::new(0);
        let builds = zero_builds(60, &|_, fresh| {
            heard.set(if fresh { 1 } else { heard.get() + 1 });
            (heard.get() <= 2, vec![7])
        });

        assert!(builds.first().is_some_and(|first| *first <= 4), "{builds:?}");
        let gaps: Vec<u64> = builds.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(gaps.iter().all(|gap| (5..=6).contains(gap)), "{gaps:?}");
        assert!(builds.len() >= 9, "{builds:?}");
    }

    #[test]
    fn zeros_that_no_build_ends_are_built_for_less_and_less() {
        // A program with an open output that is silent for two hours.
        let builds = zero_builds(7200, &|_, _| (false, vec![7]));
        assert_eq!(builds.first(), Some(&2));
        let waits: Vec<u64> = builds.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(waits.is_sorted(), "{waits:?}");
        assert!(waits.first().is_some_and(|wait| *wait <= 12), "{waits:?}");
        assert!(waits.iter().skip(6).all(|wait| *wait >= 300), "{waits:?}");
        assert!(builds.len() <= 32, "{} builds in two hours", builds.len());

        // A Mac on which nothing plays.
        assert!(zero_builds(7200, &|_, _| (false, Vec::new())).is_empty());
    }

    #[test]
    fn sound_that_comes_and_goes_by_itself_costs_a_build_every_20_s_at_most() {
        // A call in which somebody speaks for five seconds and is silent for five.
        let builds = zero_builds(3600, &|second, _| (second % 10 < 5, vec![7]));
        let waits: Vec<u64> = builds.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(waits.iter().skip(2).all(|wait| *wait >= 20), "{waits:?}");
    }

    #[test]
    fn a_tap_that_went_deaf_in_a_long_silence_is_replaced_soon_after_the_next_program() {
        // An hour of a silent program, which leaves the longest wait; then another one plays and the tap hears nothing.
        let deaf = std::cell::Cell::new(true);
        let builds = zero_builds(3700, &|second, fresh| {
            if second < 3600 {
                return (false, vec![7]);
            }
            if fresh {
                deaf.set(false);
            }
            (!deaf.get(), vec![7, 8])
        });

        let after = builds.iter().find(|second| **second >= 3600).expect("a build");
        assert!(*after <= 3625, "built at {after}");
        assert_eq!(
            builds.iter().filter(|second| **second >= 3600).count(),
            1,
            "one was enough"
        );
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
        assert_eq!(
            rebuild.due(at + secs(3)),
            Some(Step::Build),
            "a tap that stood starts the waits anew"
        );
    }

    #[test]
    fn a_stuck_call_ends_the_attempts() {
        let start = Instant::now();
        let mut rebuild = Rebuild::new(start);
        assert_eq!(rebuild.due(start), Some(Step::Build));

        rebuild.on(TapEvent::Stuck, start + secs(70));
        rebuild.on(TapEvent::DefaultOutput, start + secs(71));
        rebuild.on(TapEvent::ServiceRestarted, start + secs(200));
        assert_eq!(
            steps(&mut rebuild, start + secs(3600)),
            [],
            "nothing while the call hangs"
        );

        rebuild.on(TapEvent::Returned, start + secs(3600));
        rebuild.on(TapEvent::Failed, start + secs(3600));
        assert_eq!(steps(&mut rebuild, start + secs(3629)), []);
        assert_eq!(
            steps(&mut rebuild, start + secs(3630)),
            [Step::Build],
            "30 s after it has returned"
        );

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
        bands
            .mono
            .iter()
            .chain(&bands.left)
            .chain(&bands.right)
            .fold(0.0, |high, value| high.max(*value))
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
        // What the end of the service does: it waits for the thread, but not for a call that hangs.
        let before = Instant::now();
        assert!(!left_within(&SEAT, ms(100)));
        assert!(before.elapsed() < ms(500), "waited {:?}", before.elapsed());
        let took = second.end();
        assert!(took < ms(300), "the drop took {took:?}");

        release.send(()).expect("the first worker waits");
        assert!(
            left_within(&SEAT, secs(10)),
            "the seat is free when the first thread ended"
        );
        assert!(Seat::take(&SEAT).is_some());
    }

    #[test]
    fn the_supervisor_replaces_a_tap_that_went_deaf() {
        static SEAT: AtomicBool = AtomicBool::new(false);
        let (built, builds) = mpsc::channel();
        let capture = Started::new(&SEAT, move |link: Link| {
            while let Ok(order) = link.orders.recv() {
                match order {
                    Order::Build => {
                        let _ = built.send(Instant::now());
                        let _ = link.reports.send(Report::Event(TapEvent::Built));
                        // A moment of the tone, and nothing but zeros from then on.
                        link.sink.push(&tone(0, 4800), 2);
                        link.sink.push_silence(4800);
                    }
                    Order::Playing => {
                        let _ = link.reports.send(Report::Event(TapEvent::Zeros { playing: vec![7] }));
                    }
                    Order::TearDown | Order::Check => {}
                }
            }
        });
        let next = || builds.recv_timeout(secs(20)).expect("a build");

        let first = next();
        let took = next() - first;
        assert!(took < secs(5), "a tap that hears nothing any more stood for {took:?}");
        capture.end();
    }

    #[test]
    fn the_supervisor_gives_the_worker_its_orders() {
        static SEAT: AtomicBool = AtomicBool::new(false);
        let (seen, orders) = mpsc::channel();
        let capture = Started::new(&SEAT, move |link: Link| {
            let (mut builds, mut checks) = (0, 0);
            while let Ok(order) = link.orders.recv() {
                let _ = seen.send(order);
                match order {
                    Order::Build => {
                        builds += 1;
                        link.watch
                            .during("a call that returns", Kind::Short, || link.sink.set_rate(48_000));
                        let _ = link.reports.send(Report::Event(TapEvent::Built));
                    }
                    Order::Check => {
                        checks += 1;
                        // The default output changed while the first tap was built; a listener of the second one is called
                        // for nothing.
                        if builds == 1 {
                            let _ = link.reports.send(Report::Event(TapEvent::DefaultOutput));
                        } else if checks == 2 {
                            let _ = link.reports.send(Report::MayHaveChanged);
                        }
                    }
                    Order::TearDown | Order::Playing => {}
                }
            }
        });
        let next = || orders.recv_timeout(secs(10)).expect("an order");

        assert_eq!(next(), Order::Build);
        assert_eq!(next(), Order::Check, "what changed during the build is looked for");
        assert_eq!(next(), Order::TearDown, "the output changed, so the tap is built again");
        assert_eq!(next(), Order::Build);
        assert_eq!(next(), Order::Check);
        assert_eq!(next(), Order::Check, "a listener's call is looked into");
        assert_eq!(
            orders.recv_timeout(ms(1500)),
            Err(mpsc::RecvTimeoutError::Timeout),
            "and is no change by itself"
        );
        capture.end();
        assert_eq!(LIMITS.short, secs(5));
        assert_eq!(LIMITS.long, secs(70));
    }
}

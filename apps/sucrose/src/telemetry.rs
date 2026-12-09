//! The telemetry module (SVC-06, D-008, D-42): the one home of what the service sends to Soferity on its own.
//!
//! The module exists only while the person has answered the data question and allowed statistics
//! ([`privacy::may_send_statistics`]): with the answer missing or the switch off nothing here is created, no thread runs and
//! nothing is sent. It owns one thread of its own that posts one request at a time. Today it sends the Online heartbeat of the
//! legacy Reportdog: `Time` 1 at its start, then one post every interval, an interval of 120 to 149 seconds that is drawn once
//! per run (the legacy `OnlineTime` is a static random value used as the period of its timer), with `Time` equal to that interval.
//! A post that fails is not repeated; the next tick still comes.
//!
//! The Analytic post (05-58, legacy `SendAnalytic`) goes out right after the first Online post and then every 10 minutes until the
//! first success; after that the Analytic timer of this run is over (a restart of the module, the switch off and on, sends it again).
//! A network error or a 5xx keeps the 10-minute cadence; a 4xx is a rejection and the third one in a run stops the Analytic post
//! for good (the legacy code repeated every 10 minutes for ever, which a 422 never cures). The device (WMI) is read once per run
//! on the module's own thread, at the first Analytic try. The crash-report upload (05-59) joins the same module.
//!
//! The thread is stopped by a message on a channel: a stop during a post ends the module after that post and nothing after it.
//! The installation ID is never logged.

use std::{
    hash::{BuildHasher, Hasher, RandomState},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError, bounded};
use sucrose_config::model::Settings;
use sucrose_core::version::app_version;
use sucrose_http::{
    Client, HttpError,
    analytic::{self, AnalyticTelemetry},
    soferity::{self, DownloadPostError, OnlineTelemetry},
};
use sucrose_platform::PlatformError;

use crate::{
    analytic::{Device, analytic_payload, read_device},
    modules::{ModuleAction, module_off, start_module, wanted_action},
    privacy,
};

/// The module's name in the log.
pub const MODULE: &str = "telemetry";

/// The wait between two tries of the Analytic post (legacy `AnalyticTime`: 10 minutes).
const ANALYTIC_PERIOD: Duration = Duration::from_secs(10 * 60);

/// How many rejections (4xx answers) in one run stop the Analytic post.
const ANALYTIC_REJECTIONS: u32 = 3;

/// The shortest and the longest Online interval, in seconds (legacy `Randomise.Next(120, 150)`: the upper bound is exclusive).
const MIN_INTERVAL_SECONDS: u32 = 120;
const MAX_INTERVAL_SECONDS: u32 = 149;

/// The address every write of the module goes to. One place, so a later plan can point a crash-test build somewhere else (05-62).
pub const fn writes_base() -> &'static str {
    sucrose_store::SOFERITY
}

/// The writes the module makes; the seam the tests fake.
pub trait TelemetrySink: Send {
    /// One Online post for the installation `identity`; the status the server answered.
    fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError>;

    /// One Analytic post for the installation `identity`; the status the server answered.
    fn post_analytic(&mut self, identity: &str, payload: &AnalyticTelemetry) -> Result<u16, DownloadPostError>;
}

/// The real sink: one HTTP client of `sucrose-http` (https only, the legacy User-Agent) and [`writes_base`].
pub struct HttpSink {
    client: Client,
}

impl HttpSink {
    /// The real sink; `user_agent` is `General.UserAgent` (the client sends it only when it matches the server pattern).
    pub fn new(user_agent: &str) -> Self {
        Self {
            client: Client::new(Some(user_agent)),
        }
    }
}

impl TelemetrySink for HttpSink {
    fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError> {
        soferity::post_online(&self.client, writes_base(), identity, payload)
    }

    fn post_analytic(&mut self, identity: &str, payload: &AnalyticTelemetry) -> Result<u16, DownloadPostError> {
        analytic::post_analytic(&self.client, writes_base(), identity, payload)
    }
}

/// The interval of one run of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    seconds: u32,
}

impl Schedule {
    /// Draws the interval of a new run: one value from 120 to 149 seconds, from a randomly keyed `RandomState` (no crate, nothing of
    /// the computer is read).
    pub fn draw() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.write_u128(nanos);
        let span = u64::from(MAX_INTERVAL_SECONDS - MIN_INTERVAL_SECONDS + 1);
        let offset = u32::try_from(hasher.finish() % span).unwrap_or(0);
        Self {
            seconds: MIN_INTERVAL_SECONDS + offset,
        }
    }

    /// The interval in seconds, which is also the `Time` of every post after the first.
    pub const fn seconds(self) -> u32 {
        self.seconds
    }

    /// The interval.
    pub const fn interval(self) -> Duration {
        Duration::from_secs(self.seconds as u64)
    }
}

/// What ended a wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    /// The interval passed.
    Elapsed,
    /// The module was told to stop (or its owner is gone).
    Stop,
}

/// How the module waits for its next tick; the seam the tests fake (a fake clock).
pub trait Pause: Send {
    /// Waits `span` or until `stop` carries a message or its sender is gone.
    fn wait(&mut self, stop: &Receiver<()>, span: Duration) -> Wake;
}

/// The real wait: the stop channel with a timeout of the interval, so the module needs no timer.
pub struct RealPause;

impl Pause for RealPause {
    fn wait(&mut self, stop: &Receiver<()>, span: Duration) -> Wake {
        match stop.recv_timeout(span) {
            Err(RecvTimeoutError::Timeout) => Wake::Elapsed,
            Ok(()) | Err(RecvTimeoutError::Disconnected) => Wake::Stop,
        }
    }
}

/// What the thread reads at every post: the installation ID its next post carries and the settings its next Analytic payload
/// is built from. Both follow the service's settings (see [`TelemetryHost::follow`]).
struct Shared {
    identity: Mutex<String>,
    settings: Mutex<Settings>,
}

/// Reads the computer for the Analytic payload; the real one asks the platform and WMI ([`real_device`]). It runs once per run, on
/// the module's thread, at the first Analytic try.
pub type DeviceReader = fn() -> Device;

/// The running module: its thread, its stop channel and what its next post is built from.
pub struct TelemetryModule {
    stop: Sender<()>,
    shared: Arc<Shared>,
    /// Kept for the tests, which wait for the end of the thread; the service lets it go.
    #[cfg(test)]
    thread: Option<thread::JoinHandle<()>>,
}

impl TelemetryModule {
    /// Starts the thread; its first Online post (`Time` 1) goes out at once and the Analytic post right after it.
    ///
    /// # Errors
    ///
    /// The thread could not be started.
    pub fn start(
        settings: &Settings,
        sink: Box<dyn TelemetrySink>,
        pause: Box<dyn Pause>,
        device: DeviceReader,
        schedule: Schedule,
    ) -> Result<Self, PlatformError> {
        let (stop, stopped) = bounded(1);
        let shared = Arc::new(Shared {
            identity: Mutex::new(settings.general.installation_id.clone()),
            settings: Mutex::new(settings.clone()),
        });
        let thread = thread::Builder::new()
            .name("telemetry".to_owned())
            .spawn({
                let shared = Arc::clone(&shared);
                move || run(sink, pause, device, schedule, &shared, &stopped)
            })
            .map_err(|error| PlatformError::Failed {
                context: "telemetry thread",
                message: error.to_string(),
            })?;
        // The service lets the thread go; it ends by the stop message.
        #[cfg(not(test))]
        let _ = thread;
        Ok(Self {
            stop,
            shared,
            #[cfg(test)]
            thread: Some(thread),
        })
    }

    /// Makes the next post carry `identity` (the person made a new installation ID).
    pub fn set_identity(&self, identity: &str) {
        let mut stored = self.shared.identity.lock().unwrap_or_else(PoisonError::into_inner);
        if *stored != identity {
            identity.clone_into(&mut stored);
        }
    }

    /// Makes the next Analytic payload follow `settings`.
    pub fn set_settings(&self, settings: &Settings) {
        let mut stored = self.shared.settings.lock().unwrap_or_else(PoisonError::into_inner);
        if *stored != *settings {
            stored.clone_from(settings);
        }
    }

    /// Tells the thread to end: a post that is under way finishes, nothing is sent after it. Does not wait.
    pub fn stop(self) {
        // Full means a stop is already waiting; disconnected means the thread is gone.
        let _ = self.stop.try_send(());
    }

    /// The thread, so a test can wait for its end.
    #[cfg(test)]
    fn take_thread(&mut self) -> thread::JoinHandle<()> {
        self.thread.take().expect("the thread is taken once")
    }
}

/// Whether the module was told to stop (or its owner is gone).
fn stopped(stop: &Receiver<()>) -> bool {
    !matches!(stop.try_recv(), Err(TryRecvError::Empty))
}

/// What the Analytic post does next.
enum AnalyticStep {
    /// Over for this run: sent, or stopped after three rejections.
    Done,
    /// Try again after [`ANALYTIC_PERIOD`].
    Retry,
}

/// The Analytic post's state inside one run: the rejections so far and the device, which is read at the first try.
#[derive(Default)]
struct AnalyticPost {
    rejections: u32,
    device: Option<Device>,
}

impl AnalyticPost {
    /// One try. A success ends the post for this run; a 4xx is a rejection and the third stops it; a network error, a 5xx and a
    /// payload the server would refuse (nothing was sent) wait for the next period. Nothing logged holds the payload or the ID.
    fn attempt(
        &mut self,
        sink: &mut dyn TelemetrySink,
        identity: &str,
        settings: &Settings,
        read: DeviceReader,
    ) -> AnalyticStep {
        let device = self.device.get_or_insert_with(read);
        let payload = analytic_payload(settings, device);
        match sink.post_analytic(identity, &payload) {
            Ok(status) => {
                tracing::info!(status, "analytic post");
                tracing::info!("analytic sent");
                AnalyticStep::Done
            }
            Err(DownloadPostError::NotSent(what)) => {
                tracing::warn!(what, "analytic post not sent, the next try comes in 10 minutes");
                AnalyticStep::Retry
            }
            Err(DownloadPostError::Http(HttpError::Status(status))) if (400..500).contains(&status) => {
                self.rejections += 1;
                tracing::warn!(status, rejections = self.rejections, "analytic post refused");
                if self.rejections >= ANALYTIC_REJECTIONS {
                    tracing::warn!(status, "analytic stopped after 3 rejections");
                    AnalyticStep::Done
                } else {
                    AnalyticStep::Retry
                }
            }
            Err(DownloadPostError::Http(error)) => {
                tracing::warn!(kind = ?error.kind(), "analytic post failed, the next try comes in 10 minutes");
                AnalyticStep::Retry
            }
        }
    }
}

/// The thread: the Online post, then the Analytic post, then a wait for whichever is due next, until told to stop. The stop is looked
/// at before every post. The Online post is due every interval of the run; the Analytic post at the start and every 10 minutes until
/// its first success (or its third rejection), after which only the Online wait is left.
fn run(
    mut sink: Box<dyn TelemetrySink>,
    mut pause: Box<dyn Pause>,
    device: DeviceReader,
    schedule: Schedule,
    shared: &Shared,
    stop: &Receiver<()>,
) {
    let version = app_version().to_string();
    let mut time = 1;
    let mut online_left = Duration::ZERO;
    let mut analytic_left = Some(Duration::ZERO);
    let mut analytic = AnalyticPost::default();
    loop {
        if stopped(stop) {
            return;
        }
        if online_left.is_zero() {
            let id = shared.identity.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let payload = OnlineTelemetry {
                app_version: version.clone(),
                time,
            };
            match sink.post_online(&id, &payload) {
                Ok(status) => tracing::info!(status, "online post"),
                Err(DownloadPostError::NotSent(what)) => tracing::warn!(what, "online post not sent"),
                Err(DownloadPostError::Http(error)) => {
                    tracing::warn!(kind = ?error.kind(), "online post failed, the next tick comes");
                }
            }
            time = schedule.seconds();
            online_left = schedule.interval();
        }
        if analytic_left == Some(Duration::ZERO) {
            if stopped(stop) {
                return;
            }
            let id = shared.identity.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let settings = shared.settings.lock().unwrap_or_else(PoisonError::into_inner).clone();
            analytic_left = match analytic.attempt(sink.as_mut(), &id, &settings, device) {
                AnalyticStep::Done => None,
                AnalyticStep::Retry => Some(ANALYTIC_PERIOD),
            };
        }
        let span = analytic_left.map_or(online_left, |left| left.min(online_left));
        if pause.wait(stop, span) == Wake::Stop {
            return;
        }
        online_left = online_left.saturating_sub(span);
        analytic_left = analytic_left.map(|left| left.saturating_sub(span));
    }
}

/// The real device read: the platform's SMBIOS names and the WMI lists.
pub fn real_device() -> Device {
    read_device(&sucrose_platform::device_names(), sucrose_sysinfo::device_lists())
}

/// What the module is built from; the real one is [`real_parts`].
pub struct Parts {
    /// Where the posts go.
    pub sink: Box<dyn TelemetrySink>,
    /// How it waits.
    pub pause: Box<dyn Pause>,
    /// How the computer is read for the Analytic post.
    pub device: DeviceReader,
}

/// The real sink, the real wait and the real device read for these settings.
pub fn real_parts(settings: &Settings) -> Parts {
    Parts {
        sink: Box::new(HttpSink::new(&settings.general.user_agent)),
        pause: Box::new(RealPause),
        device: real_device,
    }
}

/// The module's owner in the service: it follows the settings, so the module exists exactly while statistics are allowed.
pub struct TelemetryHost {
    module: Option<TelemetryModule>,
    /// What the settings said when the owner last looked, so a start that failed is not retried (and logged) on every event.
    wanted: bool,
    parts: fn(&Settings) -> Parts,
}

impl TelemetryHost {
    /// At the start of the service: the module is built when statistics are allowed, else `module off` is logged once.
    pub fn start(settings: &Settings) -> Self {
        Self::start_with(settings, real_parts)
    }

    fn start_with(settings: &Settings, parts: fn(&Settings) -> Parts) -> Self {
        let wanted = privacy::may_send_statistics(settings);
        let module = start_module(MODULE, wanted, || create(settings, parts));
        Self { module, wanted, parts }
    }

    /// Brings the module in step with the settings; called after every event of the loop. Only a change of the answer creates or
    /// drops the module, so a second identical change starts nothing.
    pub fn follow(&mut self, settings: &Settings) {
        let wanted = privacy::may_send_statistics(settings);
        if wanted == self.wanted {
            if let Some(module) = &self.module {
                module.set_identity(&settings.general.installation_id);
                module.set_settings(settings);
            }
            return;
        }
        self.wanted = wanted;
        match wanted_action(self.module.is_some(), wanted) {
            ModuleAction::Create => {
                self.module = start_module(MODULE, true, || create(settings, self.parts));
            }
            ModuleAction::Drop => {
                if let Some(module) = self.module.take() {
                    module.stop();
                }
                module_off(MODULE);
            }
            ModuleAction::Keep => {}
        }
    }

    /// Whether the module exists.
    #[cfg(test)]
    fn is_running(&self) -> bool {
        self.module.is_some()
    }
}

fn create(settings: &Settings, parts: fn(&Settings) -> Parts) -> Result<TelemetryModule, PlatformError> {
    let Parts { sink, pause, device } = parts(settings);
    TelemetryModule::start(settings, sink, pause, device, Schedule::draw())
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{HashSet, VecDeque},
        fmt::Write as _,
        time::Instant,
    };

    use super::*;
    use crossbeam_channel::{select, unbounded};

    /// The tests of this module log through scoped collectors and start threads that log; run side by side they would race over
    /// which callsite a collector sees (the process-wide interest cache), so they take turns.
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    const ID: &str = "3d3b197b-1833-4444-906f-41ddf733783b";

    /// A device that needs no WMI: the module reads it at its first Analytic try.
    fn fake_device() -> Device {
        Device {
            model: "Model A".to_owned(),
            manufacturer: "Maker A".to_owned(),
            graphic_adapters: "Graphics A".to_owned(),
            network_adapters: "Network A".to_owned(),
            processors: "Processor A".to_owned(),
            cores: 4,
            processor_count: 8,
            total_memory: 8 * 1024 * 1024 * 1024,
            ui_language: Some("en-US".to_owned()),
        }
    }

    type Posts = Arc<Mutex<Vec<(String, OnlineTelemetry)>>>;

    /// The Analytic posts a fake sink saw: when (the sum of the waits so far), for which installation and what.
    type AnalyticLog = Arc<Mutex<Vec<(Duration, String, AnalyticTelemetry)>>>;

    /// Where a fake sink records its Analytic posts, and the waits of the fake clock it takes the time from.
    struct AnalyticWatch {
        log: AnalyticLog,
        spans: Arc<Mutex<Vec<Duration>>>,
    }

    /// Records every post and answers from a queue (200 when it is empty).
    struct FakeSink {
        posts: Posts,
        answers: VecDeque<Result<u16, DownloadPostError>>,
        analytic_answers: VecDeque<Result<u16, DownloadPostError>>,
        watch: Option<AnalyticWatch>,
    }

    impl FakeSink {
        fn new(posts: &Posts) -> Self {
            Self {
                posts: Arc::clone(posts),
                answers: VecDeque::new(),
                analytic_answers: VecDeque::new(),
                watch: None,
            }
        }

        /// Answers the Analytic posts from `answers` (200 when it is empty) and records them in `log`, timed by `spans`.
        fn with_analytic(
            mut self,
            answers: Vec<Result<u16, DownloadPostError>>,
            log: &AnalyticLog,
            spans: &Arc<Mutex<Vec<Duration>>>,
        ) -> Self {
            self.analytic_answers = answers.into();
            self.watch = Some(AnalyticWatch {
                log: Arc::clone(log),
                spans: Arc::clone(spans),
            });
            self
        }
    }

    impl TelemetrySink for FakeSink {
        fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError> {
            self.posts
                .lock()
                .expect("posts")
                .push((identity.to_owned(), payload.clone()));
            self.answers.pop_front().unwrap_or(Ok(200))
        }

        fn post_analytic(&mut self, identity: &str, payload: &AnalyticTelemetry) -> Result<u16, DownloadPostError> {
            if let Some(watch) = &self.watch {
                let elapsed = watch.spans.lock().expect("spans").iter().sum();
                watch
                    .log
                    .lock()
                    .expect("analytic log")
                    .push((elapsed, identity.to_owned(), payload.clone()));
            }
            self.analytic_answers.pop_front().unwrap_or(Ok(200))
        }
    }

    /// A fake clock: every wait returns at once, `left` times, and then says stop; it records the spans asked for.
    struct FakeClock {
        left: u32,
        spans: Arc<Mutex<Vec<Duration>>>,
    }

    impl Pause for FakeClock {
        fn wait(&mut self, _stop: &Receiver<()>, span: Duration) -> Wake {
            self.spans.lock().expect("spans").push(span);
            if self.left == 0 {
                return Wake::Stop;
            }
            self.left -= 1;
            Wake::Elapsed
        }
    }

    /// A clock the test drives: a tick elapses the wait, the stop message (or no more ticks) ends it, and `seen_stop` says so.
    struct Ticked {
        ticks: Receiver<()>,
        seen_stop: Sender<()>,
    }

    impl Pause for Ticked {
        fn wait(&mut self, stop: &Receiver<()>, _span: Duration) -> Wake {
            select! {
                recv(self.ticks) -> tick => {
                    if tick.is_ok() {
                        return Wake::Elapsed;
                    }
                }
                recv(stop) -> _ => {}
            }
            let _ = self.seen_stop.send(());
            Wake::Stop
        }
    }

    fn wait_for(what: &str, condition: impl Fn() -> bool) {
        let start = Instant::now();
        while !condition() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "timed out waiting for {what}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn posted(posts: &Posts) -> usize {
        posts.lock().expect("posts").len()
    }

    fn settings(answered: bool, statistics: bool) -> Settings {
        let mut settings = Settings::default();
        settings.general.consent_answered = answered;
        settings.general.telemetry_data = statistics;
        settings.general.installation_id = ID.to_owned();
        settings
    }

    #[test]
    fn the_first_online_post_says_1_and_the_next_come_at_one_interval_drawn_once_in_120_to_149_seconds() {
        let _serial = serial();
        let posts = Posts::default();
        let spans = Arc::default();
        let schedule = Schedule::draw();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(FakeSink::new(&posts)),
            Box::new(FakeClock {
                left: 20,
                spans: Arc::clone(&spans),
            }),
            fake_device,
            schedule,
        )
        .expect("the thread starts");

        module.take_thread().join().expect("the thread ends");

        let posts = posts.lock().expect("posts");
        assert_eq!(posts.len(), 21, "the post at the start and one per tick");
        assert!(posts.iter().all(|(identity, _)| identity == ID));
        assert_eq!(posts[0].1.time, 1, "the first post says 1");
        let seconds = schedule.seconds();
        assert!((120..=149).contains(&seconds), "{seconds}");
        assert!(posts[1..].iter().all(|(_, payload)| payload.time == seconds));
        let spans = spans.lock().expect("spans");
        assert!(
            spans
                .iter()
                .all(|span| *span == Duration::from_secs(u64::from(seconds))),
            "one interval for the whole run: {spans:?}"
        );
        assert!(
            posts.iter().all(|(_, payload)| payload.validate().is_ok()),
            "what the server accepts"
        );

        let drawn: HashSet<u32> = (0..200).map(|_| Schedule::draw().seconds()).collect();
        assert!(drawn.len() > 1, "the interval is random per run: {drawn:?}");
        assert!(drawn.iter().all(|value| (120..=149).contains(value)));
    }

    /// Collects the info and warning events logged on the thread that runs [`lines_during`].
    #[derive(Default)]
    struct Collector(Arc<Mutex<Vec<String>>>);

    impl tracing::Subscriber for Collector {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            *metadata.level() <= tracing::Level::INFO
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut line = String::new();
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                let _ = write!(line, "{}={value:?} ", field.name());
            });
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.trim_end().to_owned());
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    fn lines_during<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
        let collector = Collector::default();
        let lines = Arc::clone(&collector.0);
        // Tests run in parallel on other threads, and a callsite first reached there (with no collector) caches "never"; making every
        // callsite ask again, now that this collector is the current one, keeps its lines from going missing.
        let value = tracing::subscriber::with_default(collector, || {
            tracing::callsite::rebuild_interest_cache();
            run()
        });
        let lines = lines.lock().unwrap_or_else(PoisonError::into_inner).clone();
        (value, lines)
    }

    /// Parts whose clock waits for the stop message, so the module stays quiet after its first post.
    fn quiet_parts(_: &Settings) -> Parts {
        let (_, ticks) = unbounded::<()>();
        let (seen_stop, _) = unbounded();
        Parts {
            sink: Box::new(FakeSink::new(&Posts::default())),
            pause: Box::new(Ticked { ticks, seen_stop }),
            device: fake_device,
        }
    }

    #[test]
    fn the_telemetry_module_exists_only_while_answered_and_on() {
        let _serial = serial();
        for (answered, statistics) in [(false, true), (false, false), (true, false)] {
            let (host, lines) =
                lines_during(|| TelemetryHost::start_with(&settings(answered, statistics), quiet_parts));
            assert!(!host.is_running(), "answered={answered} statistics={statistics}");
            let off: Vec<_> = lines.iter().filter(|line| line.contains("module off")).collect();
            assert_eq!(off.len(), 1, "module off is logged once: {lines:?}");
            assert!(off[0].contains("telemetry"));
        }

        let (mut host, lines) = lines_during(|| TelemetryHost::start_with(&settings(true, true), quiet_parts));

        assert!(host.is_running());
        assert!(
            lines
                .iter()
                .any(|line| line.contains("module started") && line.contains("telemetry")),
            "{lines:?}"
        );
        // A second identical change starts no second module.
        let (_, lines) = lines_during(|| host.follow(&settings(true, true)));
        assert!(lines.is_empty(), "{lines:?}");

        // The answer going away drops it and logs module off; coming back creates it again.
        let (_, lines) = lines_during(|| host.follow(&settings(true, false)));
        assert!(!host.is_running());
        assert_eq!(
            lines.iter().filter(|line| line.contains("module off")).count(),
            1,
            "{lines:?}"
        );
        host.follow(&settings(true, false));
        assert!(!host.is_running());
        let (_, lines) = lines_during(|| host.follow(&settings(true, true)));
        assert!(host.is_running());
        assert!(lines.iter().any(|line| line.contains("module started")), "{lines:?}");
    }

    #[test]
    fn switching_statistics_off_stops_the_module_before_the_next_post() {
        let _serial = serial();
        let posts = Posts::default();
        let (tick, ticks) = unbounded();
        let (seen_stop, stopped) = unbounded();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(FakeSink::new(&posts)),
            Box::new(Ticked { ticks, seen_stop }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");
        let thread = module.take_thread();
        wait_for("the first post", || posted(&posts) == 1);
        tick.send(()).expect("a tick");
        wait_for("the second post", || posted(&posts) == 2);

        // What the owner does when the answer turns statistics off.
        module.stop();
        stopped
            .recv_timeout(Duration::from_secs(10))
            .expect("the module saw the stop");
        thread.join().expect("the thread ends");

        assert_eq!(posted(&posts), 2, "no post after the change");
        let _ = tick.send(());
        thread::sleep(Duration::from_millis(50));
        assert_eq!(posted(&posts), 2, "a late tick posts nothing");
    }

    /// A sink that holds its post until the test lets it go.
    struct GatedSink {
        entered: Sender<()>,
        release: Receiver<()>,
        posts: Posts,
    }

    impl TelemetrySink for GatedSink {
        fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError> {
            self.posts
                .lock()
                .expect("posts")
                .push((identity.to_owned(), payload.clone()));
            let _ = self.entered.send(());
            let _ = self.release.recv_timeout(Duration::from_secs(10));
            Ok(200)
        }

        fn post_analytic(&mut self, _: &str, _: &AnalyticTelemetry) -> Result<u16, DownloadPostError> {
            Ok(200)
        }
    }

    #[test]
    fn a_stop_during_a_post_ends_the_module_after_that_post_and_nothing_after_it() {
        let _serial = serial();
        let posts = Posts::default();
        let (entered, inside) = unbounded();
        let (release, held) = unbounded();
        let spans = Arc::default();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(GatedSink {
                entered,
                release: held,
                posts: Arc::clone(&posts),
            }),
            // Would tick at once, so only the stop keeps a second post away.
            Box::new(FakeClock { left: 5, spans }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");
        let thread = module.take_thread();
        inside
            .recv_timeout(Duration::from_secs(10))
            .expect("the first post is under way");

        module.stop();
        release.send(()).expect("let the post go");
        thread.join().expect("the thread ends");

        assert_eq!(posted(&posts), 1, "the post under way finished and nothing followed");
    }

    #[test]
    fn a_failed_online_post_is_not_repeated_and_the_next_tick_still_comes() {
        let _serial = serial();
        let posts = Posts::default();
        let mut sink = FakeSink::new(&posts);
        sink.answers
            .push_back(Err(DownloadPostError::Http(HttpError::Status(500))));
        sink.answers
            .push_back(Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned()))));
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(sink),
            Box::new(FakeClock {
                left: 3,
                spans: Arc::default(),
            }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");

        module.take_thread().join().expect("the thread ends");

        let posts = posts.lock().expect("posts");
        assert_eq!(posts.len(), 4, "one post per tick, no repeat of the failed ones");
        assert_eq!(posts[0].1.time, 1);
        assert!(posts[1..].iter().all(|(_, payload)| payload.time >= 120));
    }

    #[test]
    fn a_new_installation_id_reaches_the_next_post() {
        let _serial = serial();
        let posts = Posts::default();
        let (tick, ticks) = unbounded();
        let (seen_stop, _stopped) = unbounded();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(FakeSink::new(&posts)),
            Box::new(Ticked { ticks, seen_stop }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");
        let thread = module.take_thread();
        wait_for("the first post", || posted(&posts) == 1);
        let other = "11111111-2222-4333-8444-555555555555";

        module.set_identity(other);
        tick.send(()).expect("a tick");
        wait_for("the second post", || posted(&posts) == 2);
        module.stop();
        thread.join().expect("the thread ends");

        let posts = posts.lock().expect("posts");
        assert_eq!(posts[0].0, ID);
        assert_eq!(posts[1].0, other);
    }

    fn rejected(status: u16) -> Result<u16, DownloadPostError> {
        Err(DownloadPostError::Http(HttpError::Status(status)))
    }

    fn unreachable_now() -> Result<u16, DownloadPostError> {
        Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned())))
    }

    fn analytic_times(log: &AnalyticLog) -> Vec<u64> {
        log.lock()
            .expect("analytic log")
            .iter()
            .map(|(elapsed, ..)| elapsed.as_secs())
            .collect()
    }

    #[test]
    fn analytic_is_sent_at_start_and_every_10_minutes_until_the_first_success() {
        let _serial = serial();
        let posts = Posts::default();
        let log = AnalyticLog::default();
        let spans = Arc::default();
        let sink = FakeSink::new(&posts).with_analytic(vec![unreachable_now(), rejected(503), Ok(200)], &log, &spans);
        let schedule = Schedule::draw();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(sink),
            Box::new(FakeClock {
                left: 60,
                spans: Arc::clone(&spans),
            }),
            fake_device,
            schedule,
        )
        .expect("the thread starts");

        module.take_thread().join().expect("the thread ends");

        // At the start (after the first Online post) and every 10 minutes, and nothing after the first success.
        assert_eq!(analytic_times(&log), [0, 600, 1200]);
        let log = log.lock().expect("analytic log");
        assert!(log.iter().all(|(_, identity, _)| identity == ID));
        for (_, _, payload) in log.iter() {
            assert_eq!(payload.validate(), Ok(()), "what the server accepts");
            assert!(payload.is_telemetry, "the post exists only with statistics on");
            assert_eq!(payload.user_name, "-");
            assert_eq!(payload.device_model, "Model A", "the device the module read");
        }
        let posts = posts.lock().expect("posts");
        assert!(
            posts.len() > 20,
            "the Online ticks go on after the first Analytic success"
        );
        assert_eq!(posts[0].1.time, 1);
        let spans = spans.lock().expect("spans");
        let interval = Duration::from_secs(u64::from(schedule.seconds()));
        assert!(spans.iter().all(|span| *span <= interval), "{spans:?}");
        assert!(
            spans.iter().rev().take(40).all(|span| *span == interval),
            "after the success only the Online wait is left"
        );
    }

    #[test]
    fn analytic_stops_after_three_rejections_and_logs_once() {
        let _serial = serial();
        let posts = Posts::default();
        let log = AnalyticLog::default();
        let spans = Arc::default();
        let sink = FakeSink::new(&posts).with_analytic((0..10).map(|_| rejected(422)).collect(), &log, &spans);
        // The sink's clock is the run's clock: the spans are shared.
        let shared_spans: Arc<Mutex<Vec<Duration>>> = Arc::clone(&spans);
        let shared = Shared {
            identity: Mutex::new(ID.to_owned()),
            settings: Mutex::new(settings(true, true)),
        };
        let (_keep, stopped) = bounded::<()>(1);

        let ((), lines) = lines_during(|| {
            run(
                Box::new(sink),
                Box::new(FakeClock {
                    left: 40,
                    spans: shared_spans,
                }),
                fake_device,
                Schedule::draw(),
                &shared,
                &stopped,
            );
        });

        assert_eq!(analytic_times(&log), [0, 600, 1200], "three tries, then no more");
        let stops: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("analytic stopped after 3 rejections"))
            .collect();
        assert_eq!(stops.len(), 1, "one line: {lines:?}");
        assert!(stops[0].contains("status=422"), "{}", stops[0]);
        assert!(!lines.iter().any(|line| line.contains("analytic sent")), "{lines:?}");
        assert!(
            !lines.iter().any(|line| line.contains(ID) || line.contains("Model A")),
            "no ID and no payload in the log: {lines:?}"
        );
        assert!(posted(&posts) > 30, "the Online ticks go on");
    }

    #[test]
    fn analytic_retries_network_errors_and_5xx_with_the_legacy_cadence() {
        let _serial = serial();
        let posts = Posts::default();
        let log = AnalyticLog::default();
        let spans = Arc::default();
        // Only the two 4xx answers count as rejections (two is below the limit), so the run goes on to the success.
        let sink = FakeSink::new(&posts).with_analytic(
            vec![
                unreachable_now(),
                rejected(500),
                rejected(429),
                rejected(503),
                rejected(404),
                Err(DownloadPostError::Http(HttpError::Io("reset".to_owned()))),
                Ok(200),
            ],
            &log,
            &spans,
        );
        let shared = Shared {
            identity: Mutex::new(ID.to_owned()),
            settings: Mutex::new(settings(true, true)),
        };
        let (_keep, stopped) = bounded::<()>(1);

        let ((), lines) = lines_during(|| {
            run(
                Box::new(sink),
                Box::new(FakeClock {
                    left: 80,
                    spans: Arc::clone(&spans),
                }),
                fake_device,
                Schedule::draw(),
                &shared,
                &stopped,
            );
        });

        assert_eq!(analytic_times(&log), [0, 600, 1200, 1800, 2400, 3000, 3600]);
        assert!(!lines.iter().any(|line| line.contains("analytic stopped")), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("analytic sent")), "{lines:?}");
    }

    #[test]
    fn a_restarted_module_sends_the_analytic_post_again() {
        let _serial = serial();
        for _ in 0..2 {
            let posts = Posts::default();
            let log = AnalyticLog::default();
            let spans = Arc::default();
            let sink = FakeSink::new(&posts).with_analytic(Vec::new(), &log, &spans);
            let shared = Shared {
                identity: Mutex::new(ID.to_owned()),
                settings: Mutex::new(settings(true, true)),
            };
            let (_keep, stopped) = bounded::<()>(1);

            run(
                Box::new(sink),
                Box::new(FakeClock {
                    left: 12,
                    spans: Arc::clone(&spans),
                }),
                fake_device,
                Schedule::draw(),
                &shared,
                &stopped,
            );

            assert_eq!(analytic_times(&log), [0], "one post per run, none after the success");
        }
    }
}

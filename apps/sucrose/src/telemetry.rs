//! The telemetry module (SVC-06, D-008, D-42): the one home of what the service sends to Soferity on its own.
//!
//! The module exists only while the person has answered the data question and allowed statistics
//! ([`privacy::may_send_statistics`]): with the answer missing or the switch off nothing here is created, no thread runs and
//! nothing is sent. It owns one thread of its own that posts one request at a time. Today it sends the Online heartbeat of the
//! legacy Reportdog: `Time` 1 at its start, then one post every interval, an interval of 120 to 149 seconds that is drawn once
//! per run (the legacy `OnlineTime` is a static random value used as the period of its timer), with `Time` equal to that interval.
//! A post that fails is not repeated; the next tick still comes. The Analytic post (05-58) and the crash-report upload
//! (05-59) join the same module.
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
    Client,
    soferity::{self, DownloadPostError, OnlineTelemetry},
};
use sucrose_platform::PlatformError;

use crate::{
    modules::{ModuleAction, module_off, start_module, wanted_action},
    privacy,
};

/// The module's name in the log.
pub const MODULE: &str = "telemetry";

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

/// The running module: its thread, its stop channel and the installation ID its next post carries.
pub struct TelemetryModule {
    stop: Sender<()>,
    identity: Arc<Mutex<String>>,
    /// Kept for the tests, which wait for the end of the thread; the service lets it go.
    #[cfg(test)]
    thread: Option<thread::JoinHandle<()>>,
}

impl TelemetryModule {
    /// Starts the thread; its first post (`Time` 1) goes out at once.
    ///
    /// # Errors
    ///
    /// The thread could not be started.
    pub fn start(
        identity: &str,
        sink: Box<dyn TelemetrySink>,
        pause: Box<dyn Pause>,
        schedule: Schedule,
    ) -> Result<Self, PlatformError> {
        let (stop, stopped) = bounded(1);
        let shared = Arc::new(Mutex::new(identity.to_owned()));
        let thread = thread::Builder::new()
            .name("telemetry".to_owned())
            .spawn({
                let shared = Arc::clone(&shared);
                move || run(sink, pause, schedule, &shared, &stopped)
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
            identity: shared,
            #[cfg(test)]
            thread: Some(thread),
        })
    }

    /// Makes the next post carry `identity` (the person made a new installation ID).
    pub fn set_identity(&self, identity: &str) {
        let mut stored = self.identity.lock().unwrap_or_else(PoisonError::into_inner);
        if *stored != identity {
            identity.clone_into(&mut stored);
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

/// The thread: a post, then a wait for the next tick, until told to stop. The stop is looked at before every post.
fn run(
    mut sink: Box<dyn TelemetrySink>,
    mut pause: Box<dyn Pause>,
    schedule: Schedule,
    identity: &Mutex<String>,
    stop: &Receiver<()>,
) {
    let version = app_version().to_string();
    let mut time = 1;
    loop {
        if !matches!(stop.try_recv(), Err(TryRecvError::Empty)) {
            return;
        }
        let id = identity.lock().unwrap_or_else(PoisonError::into_inner).clone();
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
        if pause.wait(stop, schedule.interval()) == Wake::Stop {
            return;
        }
    }
}

/// What the module is built from; the real one is [`real_parts`].
pub struct Parts {
    /// Where the posts go.
    pub sink: Box<dyn TelemetrySink>,
    /// How it waits.
    pub pause: Box<dyn Pause>,
}

/// The real sink and the real wait for these settings.
pub fn real_parts(settings: &Settings) -> Parts {
    Parts {
        sink: Box::new(HttpSink::new(&settings.general.user_agent)),
        pause: Box::new(RealPause),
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
    let Parts { sink, pause } = parts(settings);
    TelemetryModule::start(&settings.general.installation_id, sink, pause, Schedule::draw())
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{HashSet, VecDeque},
        fmt::Write as _,
        time::Instant,
    };

    use crossbeam_channel::{select, unbounded};
    use sucrose_http::HttpError;

    use super::*;

    const ID: &str = "3d3b197b-1833-4444-906f-41ddf733783b";

    type Posts = Arc<Mutex<Vec<(String, OnlineTelemetry)>>>;

    /// Records every post and answers from a queue (200 when it is empty).
    struct FakeSink {
        posts: Posts,
        answers: VecDeque<Result<u16, DownloadPostError>>,
    }

    impl FakeSink {
        fn new(posts: &Posts) -> Self {
            Self {
                posts: Arc::clone(posts),
                answers: VecDeque::new(),
            }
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
        let posts = Posts::default();
        let spans = Arc::default();
        let schedule = Schedule::draw();
        let mut module = TelemetryModule::start(
            ID,
            Box::new(FakeSink::new(&posts)),
            Box::new(FakeClock {
                left: 20,
                spans: Arc::clone(&spans),
            }),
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
        let value = tracing::subscriber::with_default(collector, run);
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
        }
    }

    #[test]
    fn the_telemetry_module_exists_only_while_answered_and_on() {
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
        let posts = Posts::default();
        let (tick, ticks) = unbounded();
        let (seen_stop, stopped) = unbounded();
        let mut module = TelemetryModule::start(
            ID,
            Box::new(FakeSink::new(&posts)),
            Box::new(Ticked { ticks, seen_stop }),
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
    }

    #[test]
    fn a_stop_during_a_post_ends_the_module_after_that_post_and_nothing_after_it() {
        let posts = Posts::default();
        let (entered, inside) = unbounded();
        let (release, held) = unbounded();
        let spans = Arc::default();
        let mut module = TelemetryModule::start(
            ID,
            Box::new(GatedSink {
                entered,
                release: held,
                posts: Arc::clone(&posts),
            }),
            // Would tick at once, so only the stop keeps a second post away.
            Box::new(FakeClock { left: 5, spans }),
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
        let posts = Posts::default();
        let mut sink = FakeSink::new(&posts);
        sink.answers
            .push_back(Err(DownloadPostError::Http(HttpError::Status(500))));
        sink.answers
            .push_back(Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned()))));
        let mut module = TelemetryModule::start(
            ID,
            Box::new(sink),
            Box::new(FakeClock {
                left: 3,
                spans: Arc::default(),
            }),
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
        let posts = Posts::default();
        let (tick, ticks) = unbounded();
        let (seen_stop, _stopped) = unbounded();
        let mut module = TelemetryModule::start(
            ID,
            Box::new(FakeSink::new(&posts)),
            Box::new(Ticked { ticks, seen_stop }),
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
}

//! Discord Rich Presence (SVC-02, D-34): the legacy "Wallpaper Engine" presence on whichever Discord build runs.
//!
//! Discord is found through its IPC pipes instead of the process names of the legacy hook: every build (stable, PTB,
//! Canary) listens on one of \\.\pipe\discord-ipc-0 .. 9 (Windows) or the same names as sockets in the runtime folder
//! (elsewhere), so Canary needs no list of names. The client is a small own implementation of Discord's documented IPC
//! frames (a little-endian u32 opcode, a little-endian u32 length, a JSON body) over std; its pipe base comes from the code
//! that builds it, never from a setting, a flag or the environment, so a test talks to a pipe server of its own and never
//! to the real Discord.
//!
//! A pipe read has no timeout, and on Windows a blocked read on a synchronous handle also blocks a write on the same file,
//! so every pipe is owned by a helper thread that does one request and one reply at a time, and the module thread waits
//! for the helper with a bounded wait. A silent pipe therefore never blocks the module's stop or its cadence; a helper that
//! is stuck on a silent pipe keeps its pipe slot marked busy (so the next try skips it) until its read returns.

use std::{
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crossbeam_channel::{Receiver, Sender, after, bounded, select, unbounded};
use serde_json::{Value, json};
use sucrose_config::model::Hook;
use sucrose_platform::PlatformError;

use crate::{
    cycling::random_below,
    i18n::tr,
    modules::{ModuleAction, module_off, start_module, wanted_action},
};

/// The module's name in the log.
pub const MODULE: &str = "discord";

/// The Discord application of Sucrose (legacy `DiscordApplicationIdentity`).
const APPLICATION_ID: &str = "1126294965950103612";

/// The name every Discord build gives its pipes, followed by the index 0..9.
pub const DISCORD_PIPE_BASE: &str = "discord-ipc-";

/// How many pipes a Discord build may listen on (the first free index; several builds take several).
const PIPE_COUNT: usize = 10;

/// The largest frame body read: a reply is data, and a pipe that claims more is not Discord.
const MAX_FRAME: usize = 64 * 1024;

/// The opcode of the first frame, which names the application.
pub const OP_HANDSHAKE: u32 = 0;
/// The opcode of a command or an event (JSON).
pub const OP_FRAME: u32 = 1;
/// The opcode of the frame that ends the connection.
pub const OP_CLOSE: u32 = 2;
/// The opcode of a liveness question.
const OP_PING: u32 = 3;
/// The opcode of its answer.
const OP_PONG: u32 = 4;

/// The legacy Browse button.
const BROWSE_URL: &str = "https://github.com/Taiizor/Sucrose";
/// The legacy Download button (the Microsoft Store page).
const DOWNLOAD_URL: &str = "https://apps.microsoft.com/detail/XP8JGPBHTJGLCQ?launch=true&mode=full";

/// How many statements, large texts, small texts and small images the Discord resources hold (legacy `Randomise.Next`).
const STATEMENTS: usize = 49;
const LARGE_TEXTS: usize = 24;
const SMALL_TEXTS: usize = 24;
const SMALL_IMAGES: usize = 37;

/// The seconds since the Unix epoch now: the start of the app shown as the presence's elapsed time.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// One Discord IPC frame: an opcode and its JSON body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// What the frame is (`OP_*`).
    pub opcode: u32,
    /// The JSON text, as bytes.
    pub body: Vec<u8>,
}

impl Frame {
    /// A frame whose body is `value`.
    pub fn json(opcode: u32, value: &Value) -> Self {
        Self {
            opcode,
            body: serde_json::to_vec(value).unwrap_or_default(),
        }
    }

    /// The bytes on the wire: opcode and length as little-endian u32, then the body.
    pub fn encode(&self) -> Vec<u8> {
        let length = u32::try_from(self.body.len()).unwrap_or(u32::MAX);
        let mut bytes = Vec::with_capacity(8 + self.body.len());
        bytes.extend_from_slice(&self.opcode.to_le_bytes());
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(&self.body);
        bytes
    }

    /// Reads one frame; a body over 64 KiB is refused before it is read.
    pub fn read_from(reader: &mut impl Read) -> io::Result<Self> {
        let mut header = [0_u8; 8];
        reader.read_exact(&mut header)?;
        let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        if length > MAX_FRAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a Discord frame is longer than 64 KiB",
            ));
        }
        let mut body = vec![0_u8; length];
        reader.read_exact(&mut body)?;
        Ok(Self { opcode, body })
    }

    /// The body as JSON, when it is.
    pub fn value(&self) -> Option<Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

/// What the presence shows: the legacy fields and nothing else (D-34), so never a theme name or anything of the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presence {
    /// The first line ("Wallpaper Engine").
    pub details: String,
    /// The second line, one of the random statements.
    pub state: String,
    /// The large picture's key.
    pub large_image: String,
    /// The large picture's text.
    pub large_text: String,
    /// The small picture's key.
    pub small_image: String,
    /// The small picture's text.
    pub small_text: String,
    /// The Browse button's label.
    pub browse_label: String,
    /// The Download button's label.
    pub download_label: String,
    /// When the app started, seconds since the Unix epoch.
    pub start: u64,
}

/// The legacy presence for an app that started at `start`; `rng(bound)` gives an index below `bound`. The draws come
/// in the legacy order: statement, large text, small text, small image.
pub fn presence(rng: &mut dyn FnMut(usize) -> usize, start: u64) -> Presence {
    let state = tr(&format!("Discord.StatementText{}", rng(STATEMENTS)));
    let large_text = tr(&format!("Discord.LargestText{}", rng(LARGE_TEXTS)));
    let small_text = tr(&format!("Discord.SmallestText{}", rng(SMALL_TEXTS)));
    let small_image = tr(&format!("Discord.SmallestImage{}", rng(SMALL_IMAGES)));
    Presence {
        details: tr("Discord.Details"),
        state,
        large_image: tr("Discord.LargestImage"),
        large_text,
        small_image,
        small_text,
        browse_label: tr("Discord.BrowseButton"),
        download_label: tr("Discord.DownloadButton"),
        start,
    }
}

impl Presence {
    /// The activity object of `SET_ACTIVITY`. The status shows the details line (legacy `StatusDisplayType.Details`).
    pub fn activity(&self) -> Value {
        json!({
            "details": self.details,
            "state": self.state,
            "status_display_type": 2,
            "timestamps": { "start": self.start },
            "assets": {
                "large_image": self.large_image,
                "large_text": self.large_text,
                "small_image": self.small_image,
                "small_text": self.small_text,
            },
            "buttons": [
                { "label": self.browse_label, "url": BROWSE_URL },
                { "label": self.download_label, "url": DOWNLOAD_URL },
            ],
        })
    }
}

/// The pipe bases of the real Discord: the name followed by an index gives a pipe. Windows has one namespace; elsewhere
/// the sockets sit in the runtime folder (and, for the sandboxed builds, in the folders they map there).
fn pipe_bases() -> Vec<String> {
    #[cfg(windows)]
    {
        vec![format!(r"\\.\pipe\{DISCORD_PIPE_BASE}")]
    }
    #[cfg(not(windows))]
    {
        let mut folders: Vec<String> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
            .iter()
            .filter_map(|name| std::env::var(name).ok())
            .filter(|folder| !folder.is_empty())
            .collect();
        if folders.is_empty() {
            folders.push("/tmp".to_owned());
        }
        folders.dedup();
        folders
            .iter()
            .flat_map(|folder| {
                let folder = folder.trim_end_matches('/');
                [
                    format!("{folder}/{DISCORD_PIPE_BASE}"),
                    format!("{folder}/app/com.discordapp.Discord/{DISCORD_PIPE_BASE}"),
                    format!("{folder}/snap.discord/{DISCORD_PIPE_BASE}"),
                ]
            })
            .collect()
    }
}

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(not(windows))]
type Pipe = std::os::unix::net::UnixStream;

/// Opens the pipe at `path`; a pipe that does not exist (or has no free instance) is an error at once, not a wait.
#[cfg(windows)]
fn open(path: &str) -> io::Result<Pipe> {
    std::fs::OpenOptions::new().read(true).write(true).open(path)
}

/// Opens the socket at `path`.
#[cfg(not(windows))]
fn open(path: &str) -> io::Result<Pipe> {
    std::os::unix::net::UnixStream::connect(path)
}

/// Why a try to connect ended without a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    /// No pipe answered the handshake with READY: Discord is not running (or is not ready yet).
    NoPipe,
    /// The module was told to stop while the try waited.
    Stopped,
}

/// Marks a pipe slot as owned by a helper thread until the helper ends.
struct BusyGuard {
    slots: Arc<Vec<AtomicBool>>,
    slot: usize,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.slots[self.slot].store(false, Ordering::Release);
    }
}

/// What the module thread asks of the helper that owns a pipe.
enum Command {
    /// Write the frame and read the one reply.
    Send(Frame),
    /// Write the frame, answer, and end (dropping the pipe).
    Close(Frame),
}

/// The helper thread of one connection, seen from the module thread.
struct Io {
    commands: Sender<Command>,
    replies: Receiver<io::Result<Frame>>,
}

/// The first reply is READY; every later one answers a command.
fn is_ready(frame: &Frame) -> bool {
    frame.opcode == OP_FRAME
        && frame
            .value()
            .is_some_and(|value| value.get("evt").and_then(Value::as_str) == Some("READY"))
}

/// One request and one reply: a PING from Discord is answered, a CLOSE ends the exchange with an error, a frame or a PONG is
/// the reply. Replies are only read as data and never change what is sent.
fn exchange_frame<P: Read + Write>(pipe: &mut P, frame: &Frame) -> io::Result<Frame> {
    pipe.write_all(&frame.encode())?;
    pipe.flush()?;
    loop {
        let reply = Frame::read_from(pipe)?;
        match reply.opcode {
            OP_PING => {
                let pong = Frame {
                    opcode: OP_PONG,
                    body: reply.body,
                };
                pipe.write_all(&pong.encode())?;
                pipe.flush()?;
            }
            OP_CLOSE => {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "Discord closed the connection",
                ));
            }
            _ => return Ok(reply),
        }
    }
}

/// The helper's life: the handshake, then one command at a time until the module thread lets go or the pipe fails.
fn serve<P: Read + Write>(mut pipe: P, commands: &Receiver<Command>, replies: &Sender<io::Result<Frame>>) {
    let hello = Frame::json(OP_HANDSHAKE, &json!({ "v": 1, "client_id": APPLICATION_ID }));
    let ready = exchange_frame(&mut pipe, &hello).and_then(|frame| {
        if is_ready(&frame) {
            Ok(frame)
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the pipe did not answer READY",
            ))
        }
    });
    let failed = ready.is_err();
    // The receiver is gone when the module thread stopped waiting: the pipe is then of no use.
    if replies.send(ready).is_err() || failed {
        return;
    }
    while let Ok(command) = commands.recv() {
        match command {
            Command::Send(frame) => {
                let answer = exchange_frame(&mut pipe, &frame);
                let failed = answer.is_err();
                if replies.send(answer).is_err() || failed {
                    return;
                }
            }
            Command::Close(frame) => {
                let written = pipe
                    .write_all(&frame.encode())
                    .and_then(|()| pipe.flush())
                    .map(|()| Frame {
                        opcode: OP_CLOSE,
                        body: Vec::new(),
                    });
                let _ = replies.send(written);
                return;
            }
        }
    }
}

/// The client of Discord's IPC: finds a pipe that answers, sets and clears the activity, closes.
pub struct DiscordClient {
    bases: Vec<String>,
    busy: Arc<Vec<AtomicBool>>,
    wait: Duration,
    io: Option<Io>,
    nonce: u64,
}

impl DiscordClient {
    /// A client that looks for pipes at `bases` (each followed by an index) and waits `wait` for every answer. Only the
    /// module's own code (the real bases) and tests (a base of their own) build one.
    fn new(bases: Vec<String>, wait: Duration) -> Self {
        let busy = Arc::new((0..bases.len() * PIPE_COUNT).map(|_| AtomicBool::new(false)).collect());
        Self {
            bases,
            busy,
            wait,
            io: None,
            nonce: 0,
        }
    }

    /// A client for a test: it looks only at the pipes of `base`, never at the real Discord.
    #[cfg(test)]
    fn for_test(base: &str, wait: Duration) -> Self {
        Self::new(vec![base.to_owned()], wait)
    }

    /// Whether a pipe answered and has not failed since.
    pub fn is_connected(&self) -> bool {
        self.io.is_some()
    }

    /// Changes how long an answer is waited for.
    fn set_wait(&mut self, wait: Duration) {
        self.wait = wait;
    }

    /// Tries the pipes 0..9 of every base in order and keeps the first that answers the handshake with READY. A pipe that
    /// answers anything else is closed; a pipe that does not answer in time is left to its helper (marked busy, so the next try
    /// skips it) and the next index is tried. `stop` ends the wait at once. Returns the index of the pipe.
    pub fn connect(&mut self, stop: &Receiver<()>) -> Result<usize, ConnectError> {
        self.io = None;
        for index in 0..PIPE_COUNT {
            for (which, base) in self.bases.iter().enumerate() {
                let slot = which * PIPE_COUNT + index;
                if self.busy[slot].swap(true, Ordering::AcqRel) {
                    continue;
                }
                let guard = BusyGuard {
                    slots: Arc::clone(&self.busy),
                    slot,
                };
                let Ok(pipe) = open(&format!("{base}{index}")) else {
                    continue;
                };
                match self.handshake(pipe, guard, stop) {
                    Ok(io) => {
                        self.io = Some(io);
                        return Ok(index);
                    }
                    Err(ConnectError::Stopped) => return Err(ConnectError::Stopped),
                    Err(ConnectError::NoPipe) => {}
                }
            }
        }
        Err(ConnectError::NoPipe)
    }

    /// Hands `pipe` to a helper thread and waits for its READY.
    fn handshake(&self, pipe: Pipe, guard: BusyGuard, stop: &Receiver<()>) -> Result<Io, ConnectError> {
        let (commands, command_rx) = unbounded::<Command>();
        let (reply_tx, replies) = unbounded::<io::Result<Frame>>();
        thread::Builder::new()
            .name("discord-pipe".to_owned())
            .spawn(move || {
                let _guard = guard;
                serve(pipe, &command_rx, &reply_tx);
            })
            .map_err(|_| ConnectError::NoPipe)?;
        select! {
            recv(replies) -> first => match first {
                Ok(Ok(_)) => Ok(Io { commands, replies }),
                _ => Err(ConnectError::NoPipe),
            },
            recv(stop) -> _ => Err(ConnectError::Stopped),
            recv(after(self.wait)) -> _ => Err(ConnectError::NoPipe),
        }
    }

    /// One command and its reply; any failure drops the connection.
    fn ask(&mut self, frame: Frame) -> io::Result<Frame> {
        let Some(io) = &self.io else {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "Discord is not connected"));
        };
        let answer = if io.commands.send(Command::Send(frame)).is_err() {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "the Discord pipe ended"))
        } else {
            match io.replies.recv_timeout(self.wait) {
                Ok(answer) => answer,
                Err(_) => Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Discord did not answer in time",
                )),
            }
        };
        if answer.is_err() {
            self.io = None;
        }
        answer
    }

    /// Sends `SET_ACTIVITY` with `activity` (an object, or null to clear).
    fn command(&mut self, activity: Value) -> io::Result<()> {
        self.nonce += 1;
        let frame = Frame::json(
            OP_FRAME,
            &json!({
                "cmd": "SET_ACTIVITY",
                "args": { "pid": std::process::id(), "activity": activity },
                "nonce": self.nonce.to_string(),
            }),
        );
        self.ask(frame).map(|_| ())
    }

    /// Shows `presence`.
    pub fn set_activity(&mut self, presence: &Presence) -> io::Result<()> {
        self.command(presence.activity())
    }

    /// Clears the presence (a null activity).
    pub fn clear(&mut self) -> io::Result<()> {
        self.command(Value::Null)
    }

    /// Asks whether Discord is still there.
    fn ping(&mut self) -> io::Result<()> {
        self.nonce += 1;
        let frame = Frame::json(OP_PING, &json!({ "nonce": self.nonce.to_string() }));
        self.ask(frame).map(|_| ())
    }

    /// Tells Discord the connection ends and drops the pipe.
    pub fn close(&mut self) {
        let Some(io) = self.io.take() else {
            return;
        };
        let frame = Frame::json(
            OP_CLOSE,
            &json!({ "code": 1000, "message": "Sucrose closed the presence" }),
        );
        if io.commands.send(Command::Close(frame)).is_ok() {
            // The helper writes the frame and ends; its answer only says whether the write worked.
            let _ = io.replies.recv_timeout(self.wait);
        }
    }
}

/// When the module tries, in the legacy cadence: the first try after the first 5 s period of the legacy initialize timer,
/// then every 5 s, and every 30 s once a minute of tries has failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// The wait before the first try.
    pub first: Duration,
    /// The wait between two tries while Discord is not found.
    pub retry: Duration,
    /// How long tries must have failed before the slow cadence starts.
    pub slow_after: Duration,
    /// The wait between two tries in the slow cadence, and between two liveness questions while connected.
    pub slow: Duration,
    /// How long an answer of Discord is waited for.
    pub wait: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(5),
            retry: Duration::from_secs(5),
            slow_after: Duration::from_secs(60),
            slow: Duration::from_secs(30),
            wait: Duration::from_secs(5),
        }
    }
}

impl Timing {
    /// The wait before the next try when tries have been failing for `failing_for`.
    pub fn next_delay(&self, failing_for: Duration) -> Duration {
        if failing_for >= self.slow_after {
            self.slow
        } else {
            self.retry
        }
    }
}

/// What the presence follows: the refresh switch and its interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Config {
    refresh: bool,
    delay: Duration,
}

/// The worker thread of the module, seen from the main thread.
struct Worker {
    stop: Sender<()>,
    config: Sender<Config>,
    done: Receiver<()>,
    last: Config,
}

/// How long turning Discord off waits for the presence to be cleared and the pipe closed before it lets the thread go.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// How long the clear and the close wait for Discord's answer when the module stops.
const SHUTDOWN_ANSWER_WAIT: Duration = Duration::from_secs(1);

/// The Discord module (D-008): its thread exists only while `Hook.DiscordConnect` is on.
pub struct DiscordModule {
    bases: Vec<String>,
    timing: Timing,
    start: u64,
    worker: Option<Worker>,
    off_logged: bool,
}

impl DiscordModule {
    /// The module for an app that started at `start` (seconds since the Unix epoch); nothing runs until it is wanted.
    pub fn new(start: u64) -> Self {
        Self {
            bases: pipe_bases(),
            timing: Timing::default(),
            start,
            worker: None,
            off_logged: false,
        }
    }

    /// A module for a test: it looks only at the pipes of `base` and keeps the time `timing` says.
    #[cfg(test)]
    fn for_test(base: &str, timing: Timing) -> Self {
        Self {
            bases: vec![base.to_owned()],
            timing,
            start: 1_700_000_000,
            worker: None,
            off_logged: false,
        }
    }

    /// Follows the Hook section: starts the module when Discord is on, retunes it when the refresh keys change, stops it
    /// (the presence is cleared first) when Discord is off or the service is closing.
    pub fn follow(&mut self, hook: &Hook, quitting: bool) {
        let delay = u64::from(hook.discord_refresh_delay.clamp(60, 3600));
        self.follow_config(
            hook.discord_connect && !quitting,
            Config {
                refresh: hook.discord_refresh_connect,
                delay: Duration::from_secs(delay),
            },
        );
    }

    /// Whether the thread exists.
    #[cfg(test)]
    fn running(&self) -> bool {
        self.worker.is_some()
    }

    fn follow_config(&mut self, wanted: bool, config: Config) {
        match wanted_action(self.worker.is_some(), wanted) {
            ModuleAction::Create => {
                self.worker = start_module(MODULE, true, || self.spawn(config));
                self.off_logged = false;
            }
            ModuleAction::Drop => {
                if let Some(worker) = self.worker.take() {
                    worker.stop();
                }
                module_off(MODULE);
                self.off_logged = true;
            }
            ModuleAction::Keep => {
                if let Some(worker) = &mut self.worker {
                    if worker.last != config {
                        worker.last = config;
                        // The thread is gone only while it stops, and a refresh change is then of no use.
                        let _ = worker.config.send(config);
                    }
                } else if !self.off_logged {
                    module_off(MODULE);
                    self.off_logged = true;
                }
            }
        }
    }

    fn spawn(&self, config: Config) -> Result<Worker, PlatformError> {
        let (stop, stop_rx) = bounded::<()>(1);
        let (config_tx, config_rx) = unbounded::<Config>();
        let (done_tx, done) = bounded::<()>(1);
        let client = DiscordClient::new(self.bases.clone(), self.timing.wait);
        let timing = self.timing;
        let start = self.start;
        thread::Builder::new()
            .name("discord".to_owned())
            .spawn(move || {
                run(client, timing, start, config, &config_rx, &stop_rx);
                let _ = done_tx.send(());
            })
            .map_err(|error| PlatformError::Failed {
                context: "Discord module",
                message: error.to_string(),
            })?;
        Ok(Worker {
            stop,
            config: config_tx,
            done,
            last: config,
        })
    }
}

impl Drop for DiscordModule {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.stop();
        }
    }
}

impl Worker {
    /// Tells the thread to clear the presence and close the pipe, and waits for it, for at most [`STOP_WAIT`].
    fn stop(self) {
        let _ = self.stop.send(());
        if self.done.recv_timeout(STOP_WAIT).is_err() {
            tracing::warn!("the Discord thread did not end in time, it is left to finish");
        }
    }
}

/// Sends a new presence and logs it (the first after a connection at info level, a refresh at debug level).
fn send_presence(client: &mut DiscordClient, start: u64, first: bool) -> io::Result<()> {
    let mut rng = random_below;
    client.set_activity(&presence(&mut rng, start))?;
    if first {
        tracing::info!("discord presence sent");
    } else {
        tracing::debug!("discord presence sent");
    }
    Ok(())
}

/// The module thread: the connect cadence, the refresh, the liveness question and the stop.
fn run(
    mut client: DiscordClient,
    timing: Timing,
    start: u64,
    mut config: Config,
    config_rx: &Receiver<Config>,
    stop: &Receiver<()>,
) {
    let begun = Instant::now();
    let mut failing_since = begun;
    let mut next_try = begun + timing.first;
    let mut next_refresh = begun;
    let mut next_ping = begun;
    loop {
        let now = Instant::now();
        let deadline = if !client.is_connected() {
            next_try
        } else if config.refresh {
            next_refresh
        } else {
            next_ping
        };
        select! {
            recv(stop) -> _ => break,
            recv(config_rx) -> message => {
                let Ok(new) = message else { break };
                if client.is_connected() && new.refresh && (!config.refresh || new.delay != config.delay) {
                    next_refresh = Instant::now() + new.delay;
                }
                config = new;
            },
            recv(after(deadline.saturating_duration_since(now))) -> _ => {
                if client.is_connected() {
                    let sent = if config.refresh {
                        send_presence(&mut client, start, false)
                    } else {
                        client.ping()
                    };
                    let now = Instant::now();
                    match sent {
                        Ok(()) => {
                            next_refresh = now + config.delay;
                            next_ping = now + timing.slow;
                        }
                        Err(error) => {
                            tracing::info!(%error, "discord disconnected");
                            failing_since = now;
                            next_try = now + timing.retry;
                        }
                    }
                } else {
                    match client.connect(stop) {
                        Ok(pipe) => {
                            tracing::info!(pipe, "discord connected");
                            let now = Instant::now();
                            if let Err(error) = send_presence(&mut client, start, true) {
                                tracing::info!(%error, "discord disconnected");
                                failing_since = now;
                                next_try = now + timing.retry;
                            } else {
                                next_refresh = now + config.delay;
                                next_ping = now + timing.slow;
                            }
                        }
                        Err(ConnectError::Stopped) => break,
                        Err(ConnectError::NoPipe) => {
                            next_try = Instant::now() + timing.next_delay(failing_since.elapsed());
                        }
                    }
                }
            },
        }
    }
    // The presence goes before the pipe closes.
    if client.is_connected() {
        client.set_wait(SHUTDOWN_ANSWER_WAIT);
        if client.clear().is_ok() {
            tracing::info!("discord presence cleared");
        }
        client.close();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Cursor,
        sync::atomic::AtomicUsize,
        time::{Duration, Instant},
    };

    use crossbeam_channel::{Receiver, Sender, unbounded};
    use serde_json::Value;

    use super::*;
    use crate::i18n::english;

    /// A frame the fake Discord received: on which pipe index, on which connection (0 for the first), what.
    #[derive(Debug, Clone)]
    struct Recorded {
        index: usize,
        conn: usize,
        frame: Frame,
    }

    /// How a fake pipe behaves.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Mode {
        /// Answers READY and every command.
        Ready,
        /// Accepts and never answers.
        Silent,
        /// Answers the handshake with something that is not READY.
        NotReady,
        /// Behaves as `Ready`, but the first connection is closed after its first activity was answered.
        ReadyThenClose,
    }

    static FAKES: AtomicUsize = AtomicUsize::new(0);

    /// A pipe server of the test's own: nothing here touches a real `discord-ipc-N` pipe.
    struct Fake {
        base: String,
        frames: Receiver<Recorded>,
        #[cfg(not(windows))]
        folder: std::path::PathBuf,
    }

    #[cfg(not(windows))]
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    fn reply(opcode: u32, value: &Value) -> Vec<u8> {
        Frame::json(opcode, value).encode()
    }

    fn handle<S: Read + Write>(mut stream: S, index: usize, conn: usize, mode: Mode, frames: &Sender<Recorded>) {
        let Ok(hello) = Frame::read_from(&mut stream) else {
            return;
        };
        let _ = frames.send(Recorded {
            index,
            conn,
            frame: hello,
        });
        match mode {
            Mode::Silent => {
                let mut sink = [0_u8; 64];
                while matches!(stream.read(&mut sink), Ok(read) if read > 0) {}
            }
            Mode::NotReady => {
                let _ = stream.write_all(&reply(
                    OP_FRAME,
                    &json!({ "cmd": "DISPATCH", "evt": "ERROR", "data": { "code": 4000 } }),
                ));
            }
            Mode::Ready | Mode::ReadyThenClose => {
                if stream
                    .write_all(&reply(
                        OP_FRAME,
                        &json!({ "cmd": "DISPATCH", "evt": "READY", "data": {}, "nonce": null }),
                    ))
                    .is_err()
                {
                    return;
                }
                while let Ok(frame) = Frame::read_from(&mut stream) {
                    let opcode = frame.opcode;
                    let _ = frames.send(Recorded {
                        index,
                        conn,
                        frame: frame.clone(),
                    });
                    let written = match opcode {
                        OP_CLOSE => return,
                        OP_PING => stream.write_all(
                            &Frame {
                                opcode: OP_PONG,
                                body: frame.body,
                            }
                            .encode(),
                        ),
                        _ => stream.write_all(&reply(
                            OP_FRAME,
                            &json!({ "cmd": "SET_ACTIVITY", "data": {}, "evt": null }),
                        )),
                    };
                    if written.is_err() || (mode == Mode::ReadyThenClose && conn == 0 && opcode == OP_FRAME) {
                        return;
                    }
                }
            }
        }
    }

    impl Fake {
        /// Serves each of `servers` (a pipe index and how it behaves) under a base that only this fake owns.
        fn start(servers: &[(usize, Mode)]) -> Self {
            let id = FAKES.fetch_add(1, Ordering::Relaxed);
            let (sender, frames) = unbounded();
            #[cfg(windows)]
            let (stem, base) = {
                let stem = format!("sucrose-discord-test-{}-{id}-", std::process::id());
                (stem.clone(), format!(r"\\.\pipe\{stem}"))
            };
            #[cfg(not(windows))]
            let (folder, base) = {
                let folder = std::env::temp_dir().join(format!("sucrose-discord-test-{}-{id}", std::process::id()));
                std::fs::create_dir_all(&folder).expect("the scratch folder is created");
                let base = format!("{}/discord-ipc-", folder.display());
                (folder, base)
            };
            for &(index, mode) in servers {
                let sender = sender.clone();
                #[cfg(windows)]
                {
                    use interprocess::local_socket::{
                        GenericNamespaced, ListenerOptions, ToNsName, traits::Listener as _,
                    };

                    let name = format!("{stem}{index}")
                        .to_ns_name::<GenericNamespaced>()
                        .expect("the pipe name is valid");
                    let listener = ListenerOptions::new()
                        .name(name)
                        .create_sync()
                        .expect("the fake pipe is created");
                    thread::spawn(move || {
                        let conns = Arc::new(AtomicUsize::new(0));
                        while let Ok(stream) = listener.accept() {
                            let conn = conns.fetch_add(1, Ordering::Relaxed);
                            let sender = sender.clone();
                            thread::spawn(move || handle(stream, index, conn, mode, &sender));
                        }
                    });
                }
                #[cfg(not(windows))]
                {
                    let listener = std::os::unix::net::UnixListener::bind(format!("{base}{index}"))
                        .expect("the fake socket is bound");
                    thread::spawn(move || {
                        let conns = Arc::new(AtomicUsize::new(0));
                        while let Ok((stream, _)) = listener.accept() {
                            let conn = conns.fetch_add(1, Ordering::Relaxed);
                            let sender = sender.clone();
                            thread::spawn(move || handle(stream, index, conn, mode, &sender));
                        }
                    });
                }
            }
            Self {
                base,
                frames,
                #[cfg(not(windows))]
                folder,
            }
        }

        /// The next recorded frame, or `None` after `wait`.
        fn next(&self, wait: Duration) -> Option<Recorded> {
            self.frames.recv_timeout(wait).ok()
        }

        /// The next recorded frame that `wanted` accepts, skipping the others, or `None` after `wait`.
        fn next_where(&self, wait: Duration, wanted: impl Fn(&Recorded) -> bool) -> Option<Recorded> {
            let end = Instant::now() + wait;
            loop {
                let recorded = self.next(end.saturating_duration_since(Instant::now()))?;
                if wanted(&recorded) {
                    return Some(recorded);
                }
            }
        }
    }

    const LONG: Duration = Duration::from_secs(10);

    fn is_activity(recorded: &Recorded) -> bool {
        recorded.frame.opcode == OP_FRAME
            && recorded
                .frame
                .value()
                .is_some_and(|value| value["args"]["activity"].is_object())
    }

    fn is_clear(recorded: &Recorded) -> bool {
        recorded.frame.opcode == OP_FRAME
            && recorded
                .frame
                .value()
                .is_some_and(|value| value["cmd"] == "SET_ACTIVITY" && value["args"]["activity"].is_null())
    }

    /// A cadence that lets a test finish in a moment.
    fn quick() -> Timing {
        Timing {
            first: Duration::from_millis(10),
            retry: Duration::from_millis(20),
            slow_after: Duration::from_secs(3600),
            slow: Duration::from_secs(3600),
            wait: Duration::from_secs(5),
        }
    }

    fn on(refresh: bool, delay_ms: u64) -> Config {
        Config {
            refresh,
            delay: Duration::from_millis(delay_ms),
        }
    }

    #[test]
    fn the_presence_says_wallpaper_engine_with_a_random_statement_and_never_a_theme_name() {
        let mut bounds = Vec::new();
        let mut rng = |bound: usize| {
            bounds.push(bound);
            bound - 1
        };
        let shown = presence(&mut rng, 1_700_000_000);

        assert_eq!(bounds, vec![49, 24, 24, 37], "the legacy draws, in the legacy order");
        assert_eq!(shown.details, "Wallpaper Engine");
        assert_eq!(shown.state, english("Discord.StatementText48"));
        assert_eq!(shown.large_text, english("Discord.LargestText23"));
        assert_eq!(shown.small_text, english("Discord.SmallestText23"));
        assert_eq!(shown.small_image, "kitty-15");
        assert_eq!(shown.large_image, "logo-3840x3840");
        for (prefix, count) in [
            ("StatementText", 49),
            ("LargestText", 24),
            ("SmallestText", 24),
            ("SmallestImage", 37),
        ] {
            for index in 0..count {
                let key = format!("Discord.{prefix}{index}");
                assert_ne!(english(&key), key, "{key} has a text");
            }
        }
        let activity = shown.activity();
        let mut keys: Vec<&str> = activity
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "assets",
                "buttons",
                "details",
                "state",
                "status_display_type",
                "timestamps"
            ],
            "only the legacy fields: no theme, no path, no id"
        );
        let mut assets: Vec<&str> = activity["assets"]
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assets.sort_unstable();
        assert_eq!(assets, ["large_image", "large_text", "small_image", "small_text"]);
        assert_eq!(activity["timestamps"], json!({ "start": 1_700_000_000_u64 }));
        assert_eq!(
            activity["buttons"],
            json!([
                { "label": "Browse", "url": "https://github.com/Taiizor/Sucrose" },
                { "label": "Download", "url": "https://apps.microsoft.com/detail/XP8JGPBHTJGLCQ?launch=true&mode=full" },
            ])
        );
    }

    #[test]
    fn the_frames_are_the_discord_ipc_frames() {
        let frame = Frame {
            opcode: OP_FRAME,
            body: br#"{"a":1}"#.to_vec(),
        };
        let bytes = frame.encode();
        assert_eq!(
            &bytes[..8],
            &[1, 0, 0, 0, 7, 0, 0, 0],
            "little-endian opcode, then length"
        );
        assert_eq!(&bytes[8..], br#"{"a":1}"#);
        assert_eq!(Frame::read_from(&mut Cursor::new(bytes)).expect("a frame"), frame);

        let mut too_long = Vec::new();
        too_long.extend_from_slice(&OP_FRAME.to_le_bytes());
        too_long.extend_from_slice(&65_537_u32.to_le_bytes());
        let error = Frame::read_from(&mut Cursor::new(too_long)).expect_err("a frame over 64 KiB is refused");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        let mut cut = Frame::json(OP_FRAME, &json!({ "a": 1 })).encode();
        cut.truncate(10);
        assert!(
            Frame::read_from(&mut Cursor::new(cut)).is_err(),
            "a cut frame is an error"
        );
    }

    #[test]
    fn a_fake_canary_pipe_is_found_and_gets_the_handshake_and_the_activity() {
        // Canary serves on index 3, the indexes 0..2 are empty.
        let fake = Fake::start(&[(3, Mode::Ready)]);
        let mut client = DiscordClient::for_test(&fake.base, Duration::from_secs(5));
        let (_stop, stopped) = unbounded::<()>();

        assert_eq!(client.connect(&stopped), Ok(3));
        assert!(client.is_connected());
        let hello = fake.next(LONG).expect("the handshake arrived");
        assert_eq!((hello.index, hello.frame.opcode), (3, OP_HANDSHAKE));
        assert_eq!(
            hello.frame.value(),
            Some(json!({ "v": 1, "client_id": "1126294965950103612" }))
        );

        let mut rng = |_: usize| 0;
        client
            .set_activity(&presence(&mut rng, 1_700_000_000))
            .expect("the activity is sent");
        let sent = fake.next(LONG).expect("the activity arrived");
        let value = sent.frame.value().expect("JSON");
        assert_eq!(value["cmd"], "SET_ACTIVITY");
        assert_eq!(value["args"]["pid"], std::process::id());
        assert_eq!(value["args"]["activity"]["details"], "Wallpaper Engine");
    }

    #[test]
    fn no_pipe_means_not_running_and_the_next_try_comes_after_5_seconds_then_30() {
        let fake = Fake::start(&[]);
        let mut client = DiscordClient::for_test(&fake.base, Duration::from_secs(5));
        let (_stop, stopped) = unbounded::<()>();
        assert_eq!(client.connect(&stopped), Err(ConnectError::NoPipe));
        assert!(!client.is_connected());

        // A pipe that answers with something that is not READY is closed and counts as not running.
        let not_ready = Fake::start(&[(0, Mode::NotReady)]);
        let mut client = DiscordClient::for_test(&not_ready.base, Duration::from_secs(5));
        assert_eq!(client.connect(&stopped), Err(ConnectError::NoPipe));
        assert!(!client.is_connected());

        let timing = Timing::default();
        assert_eq!(timing.next_delay(Duration::ZERO), Duration::from_secs(5));
        assert_eq!(timing.next_delay(Duration::from_secs(59)), Duration::from_secs(5));
        assert_eq!(timing.next_delay(Duration::from_secs(60)), Duration::from_secs(30));
        assert_eq!(timing.next_delay(Duration::from_secs(600)), Duration::from_secs(30));
    }

    #[test]
    fn a_discord_that_closes_while_connected_is_tried_again() {
        let fake = Fake::start(&[(0, Mode::ReadyThenClose)]);
        let mut module = DiscordModule::for_test(&fake.base, quick());
        module.follow_config(true, on(true, 60));

        let first = fake.next_where(LONG, is_activity).expect("the first activity");
        assert_eq!(first.conn, 0);
        let again = fake
            .next_where(LONG, |recorded| recorded.conn == 1 && is_activity(recorded))
            .expect("the second connection gets the presence again");
        assert_eq!(again.index, 0);
        module.follow_config(false, on(true, 60));
    }

    #[test]
    fn the_refresh_resends_the_presence_every_delay_seconds() {
        let fake = Fake::start(&[(0, Mode::Ready)]);
        let mut module = DiscordModule::for_test(&fake.base, quick());
        module.follow_config(true, on(true, 60));
        for _ in 0..3 {
            fake.next_where(LONG, is_activity).expect("the presence is sent again");
        }

        // With the refresh off nothing more is sent but the liveness question.
        module.follow_config(true, on(false, 60));
        std::thread::sleep(Duration::from_millis(300));
        while fake.next(Duration::from_millis(10)).is_some() {}
        assert!(
            fake.next_where(Duration::from_millis(500), is_activity).is_none(),
            "no presence after the refresh was turned off"
        );
        module.follow_config(false, on(false, 60));

        // The service's setting is in seconds, held to 60..3600.
        let mut hook = Hook {
            discord_refresh_delay: 5,
            ..Hook::default()
        };
        let mut idle = DiscordModule::for_test(&fake.base, quick());
        idle.follow(&hook, false);
        assert_eq!(
            idle.worker.as_ref().map(|worker| worker.last.delay),
            Some(Duration::from_secs(60))
        );
        idle.follow(&hook, true);
        hook.discord_refresh_delay = 9999;
        idle.follow(&hook, false);
        assert_eq!(
            idle.worker.as_ref().map(|worker| worker.last.delay),
            Some(Duration::from_secs(3600))
        );
    }

    #[test]
    fn the_discord_module_exists_only_while_discord_connect_is_on() {
        let fake = Fake::start(&[]);
        let mut module = DiscordModule::for_test(&fake.base, quick());
        let mut hook = Hook {
            discord_connect: false,
            ..Hook::default()
        };

        module.follow(&hook, false);
        assert!(!module.running(), "off: no thread exists");

        hook.discord_connect = true;
        module.follow(&hook, false);
        assert!(module.running(), "on: the thread exists");
        module.follow(&hook, false);
        assert!(module.running(), "still on");

        hook.discord_connect = false;
        module.follow(&hook, false);
        assert!(!module.running(), "off again: the thread ended");

        hook.discord_connect = true;
        module.follow(&hook, false);
        assert!(module.running());
        module.follow(&hook, true);
        assert!(!module.running(), "a service that closes ends it");
    }

    #[test]
    fn turning_discord_off_clears_the_presence_before_the_pipe_closes() {
        let fake = Fake::start(&[(0, Mode::Ready)]);
        let mut module = DiscordModule::for_test(&fake.base, quick());
        module.follow_config(true, on(true, 3_600_000));
        fake.next_where(LONG, is_activity).expect("the presence is shown");

        module.follow_config(false, on(true, 3_600_000));

        // The stop waited for the clear, so it is already recorded when the call returns.
        let cleared = fake.next_where(Duration::from_millis(100), is_clear);
        assert!(cleared.is_some(), "a null activity was sent before the stop returned");
    }

    #[test]
    fn a_silent_pipe_never_blocks_the_stop_or_the_cadence() {
        // The cadence goes on past a silent pipe: the Canary on index 3 is found although index 0 never answers.
        let fake = Fake::start(&[(0, Mode::Silent), (3, Mode::Ready)]);
        let timing = Timing {
            wait: Duration::from_millis(150),
            ..quick()
        };
        let mut module = DiscordModule::for_test(&fake.base, timing);
        module.follow_config(true, on(true, 3_600_000));
        let shown = fake
            .next_where(LONG, is_activity)
            .expect("the presence reaches the Canary pipe");
        assert_eq!(shown.index, 3);
        module.follow_config(false, on(true, 3_600_000));

        // The stop does not wait for the answer of a silent pipe either, however long that wait is.
        let silent = Fake::start(&[(0, Mode::Silent)]);
        let mut module = DiscordModule::for_test(&silent.base, quick());
        module.follow_config(true, on(true, 60));
        silent.next(LONG).expect("the handshake reached the silent pipe");
        let begun = Instant::now();
        module.follow_config(false, on(true, 60));
        assert!(
            begun.elapsed() < Duration::from_secs(1),
            "the stop took {:?}",
            begun.elapsed()
        );
    }

    #[test]
    fn the_first_try_comes_after_the_first_5_second_period() {
        assert_eq!(Timing::default().first, Duration::from_secs(5));

        // With the real cadence nothing reaches the pipe in the first moments.
        let fake = Fake::start(&[(0, Mode::Ready)]);
        let mut module = DiscordModule::for_test(&fake.base, Timing::default());
        module.follow_config(true, on(true, 60_000));
        assert!(
            fake.next(Duration::from_millis(400)).is_none(),
            "no try before the first period ends"
        );
        module.follow_config(false, on(true, 60_000));

        // With a shorter first period the try comes after it, not before.
        let fake = Fake::start(&[(0, Mode::Ready)]);
        let mut module = DiscordModule::for_test(
            &fake.base,
            Timing {
                first: Duration::from_millis(600),
                ..quick()
            },
        );
        let begun = Instant::now();
        module.follow_config(true, on(true, 60_000));
        fake.next(LONG).expect("the handshake");
        assert!(
            begun.elapsed() >= Duration::from_millis(550),
            "the try came after {:?}",
            begun.elapsed()
        );
        module.follow_config(false, on(true, 60_000));
    }

    #[test]
    fn turning_off_sends_the_close_frame_after_the_null_activity() {
        let fake = Fake::start(&[(0, Mode::Ready)]);
        let mut module = DiscordModule::for_test(&fake.base, quick());
        module.follow_config(true, on(true, 3_600_000));
        fake.next_where(LONG, is_activity).expect("the presence is shown");

        module.follow_config(false, on(true, 3_600_000));

        let mut after: Vec<u32> = Vec::new();
        while let Some(recorded) = fake.next(Duration::from_millis(200)) {
            after.push(if is_clear(&recorded) {
                100
            } else {
                recorded.frame.opcode
            });
        }
        assert_eq!(
            after,
            vec![100, OP_CLOSE],
            "the null activity, then the close frame, nothing else"
        );
    }
}

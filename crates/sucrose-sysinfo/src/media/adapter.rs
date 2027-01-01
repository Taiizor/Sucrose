//! The media session of macOS (06-CONTEXT D-12, D-43): what plays on the Mac, read through mediaremote-adapter, which
//! macOS's own perl runs. The adapter's `test` command says whether macOS still lets it ask, and its `stream` command
//! prints one line of JSON for each change. No player is controlled: the commands that do that are never called. What
//! plays is neither logged nor stored, and the adapter's standard error, which can name a title, goes nowhere.
//!
//! The lines, their mapping and the worker that follows them are tested on every OS; only `PerlWay` needs a Mac.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    },
    time::{Duration, Instant},
};

use serde_json::{Map, Value};

#[cfg(target_os = "macos")]
pub(super) use perl::PerlWay;

use super::{MAX_ART, Msg, RECHECK, SessionRecord, Shared, decode_art, encode_jpeg, encode_png, thumbnail_text};

/// The script perl runs, the framework it loads and the client of its `test` command.
const SCRIPT: &str = "mediaremote-adapter.pl";
const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const TEST_CLIENT: &str = "MediaRemoteAdapterTestClient";
/// The longest line that is read; a longer one is dropped.
const MAX_LINE: usize = 16 * 1024 * 1024;
/// The longest base64 text of a cover: that of a picture of `MAX_ART` bytes. A longer one is left out of its line.
const MAX_ART_TEXT: usize = (MAX_ART as usize).div_ceil(3) * 4;
/// The key of the cover.
const ART_KEY: &str = "artworkData";
/// The longest time in microseconds that is taken for one, more than 3000 years: ticks of it still fit an `i64`.
const MAX_MICROS: f64 = 1e17;
/// The microseconds between 1601-01-01 and 1970-01-01.
const MICROS_1601_TO_1970: i64 = 11_644_473_600_000_000;
/// How long the worker waits for a line before it looks whether its session ended.
const TURN: Duration = Duration::from_millis(250);

/// The three parts of the reader.
pub(super) struct AdapterFiles {
    pub script: PathBuf,
    pub framework: PathBuf,
    pub test_client: PathBuf,
}

impl AdapterFiles {
    /// perl's arguments for the `test` command.
    pub(super) fn test_args(&self) -> Vec<OsString> {
        vec![
            self.script.clone().into(),
            self.framework.clone().into(),
            self.test_client.clone().into(),
            "test".into(),
        ]
    }

    /// perl's arguments for the `stream` command.
    pub(super) fn stream_args(&self) -> Vec<OsString> {
        vec![
            self.script.clone().into(),
            self.framework.clone().into(),
            "stream".into(),
            "--micros".into(),
            "--debounce=200".into(),
        ]
    }
}

/// The reader's files for a program in `program_folder`: where `Sucrose.app` carries them, else in `media-remote`
/// beside the program, where `cargo xtask fetch-engines` places them. `None` when one of them is missing.
pub(super) fn locate(program_folder: &Path, exists: impl Fn(&Path) -> bool) -> Option<AdapterFiles> {
    let of_app = program_folder.parent().map(|contents| AdapterFiles {
        script: contents.join("Resources").join(SCRIPT),
        framework: contents.join("Frameworks").join(FRAMEWORK),
        test_client: contents.join("Helpers").join(TEST_CLIENT),
    });
    let build = program_folder.join("media-remote");
    let of_build = AdapterFiles {
        script: build.join(SCRIPT),
        framework: build.join(FRAMEWORK),
        test_client: build.join(TEST_CLIENT),
    };
    of_app.into_iter().chain([of_build]).find(|files| {
        [&files.script, &files.framework, &files.test_client]
            .into_iter()
            .all(|part| exists(part))
    })
}

/// What one line of the reader changes.
pub(super) struct Change {
    /// What plays now; `None` for nothing.
    pub record: Option<SessionRecord>,
    /// The cover, when the line changes it.
    pub art: Option<Option<Vec<u8>>>,
    /// The process of the player of `record`.
    pub player: Option<u32>,
}

/// Where the reader of a line is, as far as it takes to find the text of the cover while the line arrives.
#[derive(Clone, Copy, Default)]
enum Lex {
    #[default]
    Between,
    /// In a string; `matched` counts the bytes of `ART_KEY` it starts with, and is `None` once it is another string.
    Text { matched: Option<usize>, escaped: bool },
    /// The string that just ended reads as the key of the cover.
    Named,
    /// Its colon was read.
    Colon,
    /// In the text of the cover, which began at `from` of the held line and has `length` characters so far.
    Art { from: usize, length: usize, escaped: bool },
}

/// The bytes of the reader, made into lines, and the payload their differences add up to.
#[derive(Default)]
pub(super) struct AdapterStream {
    line: Vec<u8>,
    lex: Lex,
    /// The line is longer than `MAX_LINE`: nothing of it is held until it ends.
    overlong: bool,
    /// The last full payload with every change since, without its cover; none before the first one and after a line
    /// that was dropped.
    payload: Option<Map<String, Value>>,
}

impl AdapterStream {
    /// Takes the bytes as they came and gives one change for each line that says something. `is_own` is asked for each
    /// player with its process and its app, and can take as long as Core Audio does.
    pub(super) fn push(&mut self, bytes: &[u8], is_own: &dyn Fn(u32, &str) -> bool) -> Vec<Change> {
        let mut changes = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                if !self.overlong {
                    changes.extend(self.line_ended(is_own));
                }
                // A line with a cover is large; its room is not kept for the short ones that follow.
                if self.line.capacity() > 64 * 1024 {
                    self.line = Vec::new();
                } else {
                    self.line.clear();
                }
                self.lex = Lex::Between;
                self.overlong = false;
            } else if !self.overlong {
                self.take(byte);
                if self.line.len() > MAX_LINE {
                    self.overlong = true;
                    self.line = Vec::new();
                    // The changes that follow are to a payload that is lost: nothing plays until the next full one.
                    self.payload = None;
                    changes.push(Change {
                        record: None,
                        art: Some(None),
                        player: None,
                    });
                }
            }
        }
        changes
    }

    /// How much room the line holds.
    #[cfg(test)]
    fn held(&self) -> usize {
        self.line.capacity()
    }

    /// Holds one byte of a line, but none of a cover's text that is longer than `MAX_ART_TEXT`.
    fn take(&mut self, byte: u8) {
        self.lex = match self.lex {
            Lex::Art { from, length, escaped } if escaped || byte != b'"' => {
                // `NSJSONSerialization` writes each slash as `\/`. The text is held without that backslash, so the room
                // of a line is that of the cover's characters.
                if !escaped && byte == b'\\' {
                    self.lex = Lex::Art {
                        from,
                        length,
                        escaped: true,
                    };
                    return;
                }
                let length = length + 1;
                self.lex = Lex::Art {
                    from,
                    length,
                    escaped: false,
                };
                if length <= MAX_ART_TEXT {
                    if escaped && byte != b'/' {
                        self.line.push(b'\\');
                    }
                    self.line.push(byte);
                } else {
                    self.line.truncate(from);
                }
                return;
            }
            Lex::Art { .. } => Lex::Between,
            Lex::Text { matched, escaped: true } => Lex::Text {
                matched,
                escaped: false,
            },
            Lex::Text { matched, .. } => match byte {
                b'\\' => Lex::Text {
                    matched: None,
                    escaped: true,
                },
                b'"' if matched == Some(ART_KEY.len()) => Lex::Named,
                b'"' => Lex::Between,
                _ => Lex::Text {
                    matched: matched
                        .filter(|&at| ART_KEY.as_bytes().get(at) == Some(&byte))
                        .map(|at| at + 1),
                    escaped: false,
                },
            },
            Lex::Named if byte == b':' => Lex::Colon,
            Lex::Colon if byte == b'"' => Lex::Art {
                from: self.line.len() + 1,
                length: 0,
                escaped: false,
            },
            held @ (Lex::Named | Lex::Colon) if byte.is_ascii_whitespace() => held,
            Lex::Between | Lex::Named | Lex::Colon => match byte {
                b'"' => Lex::Text {
                    matched: Some(0),
                    escaped: false,
                },
                _ => Lex::Between,
            },
        };
        self.line.push(byte);
    }

    /// What the held line says; `None` for a line of another form and for a difference without a payload it belongs to.
    fn line_ended(&mut self, is_own: &dyn Fn(u32, &str) -> bool) -> Option<Change> {
        let Ok(Value::Object(mut line)) = serde_json::from_slice::<Value>(&self.line) else {
            tracing::debug!(bytes = self.line.len(), "a line of the media reader is not read");
            return None;
        };
        if line.get("type").and_then(Value::as_str) != Some("data") {
            return None;
        }
        let diff = line.get("diff").and_then(Value::as_bool)?;
        let Some(Value::Object(mut payload)) = line.remove("payload") else {
            return None;
        };
        let cover = payload.remove(ART_KEY);
        let (held, art) = if diff {
            let held = self.payload.as_mut()?;
            for (key, value) in payload {
                if value.is_null() {
                    held.remove(&key);
                } else {
                    held.insert(key, value);
                }
            }
            (&*held, cover.as_ref().map(picture))
        } else {
            payload.retain(|_, value| !value.is_null());
            // A full payload without a cover is a track without one.
            (&*self.payload.insert(payload), Some(cover.as_ref().and_then(picture)))
        };
        let record = record_of(held, is_own);
        let player = record.as_ref().and(process_of(held));
        Some(Change { record, art, player })
    }
}

/// The picture of a cover's text; `None` for no text, one that is no base64 and a picture above `MAX_ART`.
fn picture(cover: &Value) -> Option<Vec<u8>> {
    cover
        .as_str()
        .filter(|text| !text.is_empty())
        .and_then(base64_bytes)
        .filter(|bytes| bytes.len() as u64 <= MAX_ART)
}

/// The process the payload names.
fn process_of(payload: &Map<String, Value>) -> Option<u32> {
    let process = payload.get("processIdentifier")?.as_u64()?;
    u32::try_from(process).ok().filter(|process| *process > 0)
}

/// What plays according to `payload`, in the units and names of the Windows session; `None` without a title and for a
/// player that `is_own` says is Sucrose (06-CONTEXT D-64 (8)). macOS gives no album artist and no subtitle.
pub(super) fn record_of(payload: &Map<String, Value>, is_own: &dyn Fn(u32, &str) -> bool) -> Option<SessionRecord> {
    let text = |key: &str| payload.get(key).and_then(Value::as_str).unwrap_or_default();
    let name = text("title");
    if name.is_empty() {
        return None;
    }
    // A browser's helper plays for the browser, which is the app a person knows.
    let source = Some(text("parentApplicationBundleIdentifier"))
        .filter(|parent| !parent.is_empty())
        .unwrap_or_else(|| text("bundleIdentifier"));
    if is_own(process_of(payload).unwrap_or(0), source) {
        return None;
    }
    let number = |key: &str| {
        payload
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|number| u32::try_from(number).ok())
    };
    let mode = |key: &str| payload.get(key).and_then(Value::as_i64);
    let micros = |key: &str| {
        let micros = payload.get(key).and_then(Value::as_f64)?;
        (0.0..=MAX_MICROS).contains(&micros).then_some(micros as i64)
    };
    let duration = micros("durationMicros").unwrap_or(0) * 10;
    Some(SessionRecord {
        title: name.to_owned(),
        artist: text("artist").to_owned(),
        album: text("album").to_owned(),
        album_artist: String::new(),
        subtitle: String::new(),
        track_number: number("trackNumber"),
        track_count: number("totalTrackCount"),
        media_type: match text("mediaType") {
            "MRMediaRemoteMediaTypeMusic" | "kMRMediaRemoteNowPlayingInfoTypeAudio" => "Music",
            "MRMediaRemoteMediaTypeVideo" | "kMRMediaRemoteNowPlayingInfoTypeVideo" => "Video",
            _ => "Unknown",
        },
        playback_state: if payload.get("playing").and_then(Value::as_bool) == Some(true) {
            "Playing"
        } else {
            "Paused"
        },
        rate: payload.get("playbackRate").and_then(Value::as_f64),
        shuffle: matches!(mode("shuffleMode"), Some(2 | 3)),
        repeat: match mode("repeatMode") {
            Some(1) => "None",
            Some(2) => "Track",
            Some(3) => "List",
            _ => "Unknown",
        },
        start_ticks: 0,
        end_ticks: duration,
        position_ticks: micros("elapsedTimeMicros").unwrap_or(0) * 10,
        min_seek_ticks: 0,
        max_seek_ticks: duration,
        position_set_filetime: micros("timestampEpochMicros").map(|at| (at + MICROS_1601_TO_1970) * 10),
        source_app_id: source.to_owned(),
    })
}

/// The bytes of standard base64 with padding; `None` for anything else.
pub(super) fn base64_bytes(text: &str) -> Option<Vec<u8>> {
    let body = text.trim_end_matches('=');
    if !text.len().is_multiple_of(4) || text.len() - body.len() > 2 {
        return None;
    }
    let mut bytes = Vec::with_capacity(body.len() / 4 * 3 + 2);
    let mut bits = 0_u32;
    let mut count = 0;
    for character in body.bytes() {
        let value = match character {
            b'A'..=b'Z' => character - b'A',
            b'a'..=b'z' => character - b'a' + 26,
            b'0'..=b'9' => character - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(bytes)
}

/// The `ThumbnailString` of a cover, with the limit of Windows and never cropped. Some players of a Mac give a TIFF
/// picture, which a web page cannot draw: that one is encoded anew first.
pub(super) fn cover_text(bytes: &[u8]) -> String {
    let redrawn = matches!(image::guess_format(bytes), Ok(image::ImageFormat::Tiff))
        .then(|| decode_art(bytes))
        .flatten()
        .and_then(|picture| {
            if picture.color().has_alpha() {
                encode_png(&picture)
            } else {
                encode_jpeg(&picture)
            }
        });
    thumbnail_text(redrawn.as_deref().unwrap_or(bytes), true)
}

/// A process as far as it takes to tell whose reader it is.
pub(super) struct Process {
    pub pid: u32,
    pub parent: u32,
    pub user: u32,
    pub args: Vec<OsString>,
}

/// Whether `process` is the client of this reader's `test` command.
fn is_test_client(process: &Process, files: &AdapterFiles) -> bool {
    process
        .args
        .first()
        .is_some_and(|program| program == files.test_client.as_os_str())
}

/// The processes a service that was killed left behind: those of `user` that launchd took over and that run this
/// reader's script with its framework, or its test client. Another copy of the reader is not touched.
pub(super) fn orphans(processes: &[Process], files: &AdapterFiles, user: u32) -> Vec<u32> {
    let runs = |process: &Process, part: &Path| process.args.iter().any(|arg| arg == part.as_os_str());
    processes
        .iter()
        .filter(|process| process.user == user && process.parent == 1)
        .filter(|process| {
            is_test_client(process, files) || (runs(process, &files.script) && runs(process, &files.framework))
        })
        .map(|process| process.pid)
        .collect()
}

/// The arguments in what `KERN_PROCARGS2` gives: their number, the program's path, zeros, then each argument and its
/// zero. `None` when it is cut short.
pub(super) fn arguments(buffer: &[u8]) -> Option<Vec<OsString>> {
    let (count, rest) = buffer.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let rest = &rest[rest.iter().position(|&byte| byte == 0)?..];
    let mut parts = rest[rest.iter().position(|&byte| byte != 0)?..].split_inclusive(|&byte| byte == 0);
    (0..count)
        .map(|_| {
            let part = parts.next()?.strip_suffix(&[0])?;
            Some(OsString::from(String::from_utf8_lossy(part).into_owned()))
        })
        .collect()
}

/// The waits before a reader that ended by itself is started again; after the last one the way counts as closed.
pub(super) struct Restart(pub [Duration; 5]);

impl Default for Restart {
    fn default() -> Self {
        Self([2, 5, 30, 30, 30].map(Duration::from_secs))
    }
}

/// How long the worker waits for what.
pub(super) struct Waits {
    pub restart: Restart,
    /// How often it looks whether the player's process still exists: the adapter itself notices only the end of an app
    /// with a bundle id.
    pub recheck: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        Self {
            restart: Restart::default(),
            recheck: RECHECK,
        }
    }
}

/// The programs of the reader, as the worker drives them.
pub(super) trait Way: Send + 'static {
    /// Whether the way is open, which may take seconds to answer; the error says why it is not.
    fn test(&mut self) -> Result<(), String>;
    /// Starts a reader and gives what it prints; the channel closes when it ended.
    fn open(&mut self) -> Result<Receiver<Vec<u8>>, String>;
    /// Ends the reader that was opened last and waits until it is gone.
    fn close(&mut self);
    /// Whether the process `pid` exists.
    fn player_lives(&self, pid: u32) -> bool;
    /// What asks the running program to end, from another thread, and returns at once. Nothing is started after it.
    fn stopper(&self) -> Box<dyn Fn() + Send>;
}

/// Whether the session ended: it said so, or it is gone.
fn over(stop: &Receiver<Msg>) -> bool {
    !matches!(stop.try_recv(), Err(TryRecvError::Empty))
}

/// What the page was told, so that it hears of each change of the cover once.
#[derive(Default)]
struct Page {
    /// The `ThumbnailString` of the current track.
    cover: String,
    /// The one given to the page last.
    told: String,
    /// The process of the player that is shown.
    player: Option<u32>,
}

impl Page {
    /// Stores what plays now. Everything that can take long happened before: the lock is held to store it alone,
    /// because the hub's thread reads under it.
    fn store(&mut self, shared: &Mutex<Shared>, record: Option<SessionRecord>, player: Option<u32>) {
        self.player = record.as_ref().and(player);
        let cover = if record.is_some() { self.cover.as_str() } else { "" };
        let news = (cover != self.told).then(|| cover.to_owned());
        if let Some(news) = &news {
            self.told.clone_from(news);
        }
        let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
        shared.record = record;
        if news.is_some() {
            shared.thumbnail = news;
        }
    }

    /// Nothing plays, and the way is closed for `reason`.
    fn close(&mut self, shared: &Mutex<Shared>, reason: String) {
        self.store(shared, None, None);
        shared.lock().unwrap_or_else(PoisonError::into_inner).closed = Some(reason);
    }
}

/// Why a reading of lines ended.
enum Ended {
    Session,
    Reader,
}

/// Stores what the reader prints, until it ends or the session does.
fn read(
    way: &impl Way,
    lines: &Receiver<Vec<u8>>,
    shared: &Mutex<Shared>,
    stop: &Receiver<Msg>,
    is_own: &dyn Fn(u32, &str) -> bool,
    recheck: Duration,
    page: &mut Page,
) -> Ended {
    let mut stream = AdapterStream::default();
    let mut looked = Instant::now();
    loop {
        match lines.recv_timeout(recheck.saturating_sub(looked.elapsed()).min(TURN)) {
            Ok(bytes) => {
                for change in stream.push(&bytes, is_own) {
                    if let Some(art) = change.art {
                        page.cover = art.map_or_else(String::new, |bytes| cover_text(&bytes));
                    }
                    // A line can still tell of a player that is gone.
                    let record = change
                        .record
                        .filter(|_| change.player.is_none_or(|pid| way.player_lives(pid)));
                    page.store(shared, record, change.player);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ended::Reader,
        }
        if over(stop) {
            return Ended::Session;
        }
        if looked.elapsed() >= recheck {
            looked = Instant::now();
            if page.player.is_some_and(|pid| !way.player_lives(pid)) {
                page.store(shared, None, None);
            }
        }
    }
}

/// The worker of a session: asks whether the way is open, a second time when it says no (`test` has answered so once
/// while the reader worked, docs/DECISIONS D-091), then reads until the session ends. A reader that ends by itself is
/// started again after the waits of `waits`; after the last one the way is closed.
pub(super) fn follow(
    mut way: impl Way,
    shared: &Mutex<Shared>,
    stop: &Receiver<Msg>,
    is_own: &dyn Fn(u32, &str) -> bool,
    waits: Waits,
) {
    let mut page = Page::default();
    if over(stop) {
        return;
    }
    let mut tested = way.test();
    if let Err(reason) = &tested {
        if over(stop) {
            return;
        }
        tracing::debug!(reason, "the media reader's test is asked a second time");
        tested = way.test();
    }
    if over(stop) {
        return;
    }
    if let Err(reason) = tested {
        page.close(shared, reason);
        return;
    }
    tracing::info!("media session followed");
    let mut restarts = waits.restart.0.into_iter();
    loop {
        let reason = match way.open() {
            Ok(lines) => {
                let ended = read(&way, &lines, shared, stop, is_own, waits.recheck, &mut page);
                // The channel goes first: a reader that waits to print would not hear that it should end.
                drop(lines);
                way.close();
                if matches!(ended, Ended::Session) {
                    return;
                }
                "the reader ended".to_owned()
            }
            Err(reason) => reason,
        };
        if over(stop) {
            return;
        }
        let Some(wait) = restarts.next() else {
            page.close(shared, reason);
            return;
        };
        // Without a reader nothing is known to play.
        page.store(shared, None, None);
        tracing::debug!(
            reason,
            wait_ms = wait.as_millis() as u64,
            "the media reader is started again"
        );
        if !matches!(stop.recv_timeout(wait), Err(RecvTimeoutError::Timeout)) {
            return;
        }
    }
}

/// The reader's programs on a Mac.
#[cfg(target_os = "macos")]
mod perl {
    use std::{
        ffi::OsString,
        io::{self, Read as _},
        path::Path,
        process::{Child, ChildStdout, Command, ExitStatus, Stdio},
        ptr,
        sync::{
            Arc, Mutex, MutexGuard, PoisonError,
            mpsc::{self, Receiver},
        },
        thread,
        time::{Duration, Instant},
    };

    use super::{AdapterFiles, Process, Way, arguments, is_test_client, locate, orphans};

    /// macOS's own perl, which may ask MediaRemote what plays.
    const PERL: &str = "/usr/bin/perl";
    /// How long the `test` command may take.
    const TEST_LIMIT: Duration = Duration::from_secs(10);
    /// How long a program that was asked to end may still run before it is killed.
    const END_LIMIT: Duration = Duration::from_secs(5);
    /// How long a reader whose output ended has to exit by itself before it is asked to.
    const EXIT_LIMIT: Duration = Duration::from_secs(1);

    /// The one program of a way that runs, and whether the session ended.
    #[derive(Default)]
    struct Slot {
        /// Taken out only under the lock that reaps it, so a signal never goes to a number that is free again.
        child: Option<Child>,
        ended: bool,
    }

    fn lock(slot: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
        slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The reader's programs, run by macOS's perl.
    pub(in crate::media) struct PerlWay {
        files: AdapterFiles,
        slot: Arc<Mutex<Slot>>,
    }

    impl PerlWay {
        /// `None` on a Mac without perl or without one of the reader's files.
        pub(in crate::media) fn new(program_folder: &Path) -> Option<Self> {
            if !Path::new(PERL).is_file() {
                return None;
            }
            Some(Self {
                files: locate(program_folder, Path::exists)?,
                slot: Arc::default(),
            })
        }

        /// perl with the reader's own arguments, `PATH` as its whole environment, no input and its errors nowhere.
        fn command(args: Vec<OsString>) -> Command {
            let mut command = Command::new(PERL);
            command
                .args(args)
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .stdin(Stdio::null())
                .stderr(Stdio::null());
            command
        }

        /// Starts `command` as the program of this way; refused once the session ended, looked at under the stopper's
        /// lock, so that no program starts after the end.
        fn start(&self, command: &mut Command) -> Result<Option<ChildStdout>, String> {
            let mut slot = lock(&self.slot);
            if slot.ended {
                return Err("the session ended".to_owned());
            }
            let mut child = command
                .spawn()
                .map_err(|error| format!("{PERL} cannot be started: {error}"))?;
            let out = child.stdout.take();
            slot.child = Some(child);
            Ok(out)
        }

        /// Waits until the program exited and reaps it. After `limit` it is asked to end; what still runs `END_LIMIT`
        /// after it was asked, here or by the stopper, is killed, its test client with it. `None` when it did not exit
        /// within `limit` by itself or cannot be waited for.
        fn finish(&self, limit: Duration) -> Option<ExitStatus> {
            let until = Instant::now() + limit;
            let mut asked: Option<Instant> = None;
            let mut late = false;
            loop {
                let pid = {
                    let mut slot = lock(&self.slot);
                    let ended = slot.ended;
                    let child = slot.child.as_mut()?;
                    match child.try_wait() {
                        Ok(None) => {}
                        done => {
                            slot.child = None;
                            return done.ok().flatten().filter(|_| !late);
                        }
                    }
                    if asked.is_none() && ended {
                        // The stopper asked it.
                        asked = Some(Instant::now());
                    } else if asked.is_none() && Instant::now() >= until {
                        signal(child.id(), libc::SIGTERM);
                        asked = Some(Instant::now());
                        late = true;
                    }
                    child.id()
                };
                if asked.is_some_and(|at| at.elapsed() >= END_LIMIT) {
                    // A test client outlives a perl that is killed, and stays in Now Playing.
                    self.kill_test_clients(pid);
                    if let Some(child) = lock(&self.slot).child.as_mut() {
                        // The next turn reaps it; a refusal means it has exited.
                        let _ = child.kill();
                    }
                    asked = Some(Instant::now());
                }
                thread::sleep(Duration::from_millis(20));
            }
        }

        fn kill_test_clients(&self, parent: u32) {
            for client in children_of(parent) {
                if is_test_client(&client, &self.files) {
                    signal(client.pid, libc::SIGKILL);
                }
            }
        }

        /// Ends what a service that was killed left behind: its reader runs on until the next song, and a test client
        /// for ever.
        fn end_orphans(&self) {
            // SAFETY: no preconditions.
            let user = unsafe { libc::getuid() };
            let left = || orphans(&children_of(1), &self.files, user);
            let mut running = left();
            if running.is_empty() {
                return;
            }
            tracing::info!(count = running.len(), "ending the media reader a service left behind");
            for &pid in &running {
                signal(pid, libc::SIGTERM);
            }
            let asked = Instant::now();
            while !running.is_empty() && asked.elapsed() < END_LIMIT {
                thread::sleep(Duration::from_millis(100));
                running = left();
            }
            for pid in running {
                self.kill_test_clients(pid);
                signal(pid, libc::SIGKILL);
            }
        }
    }

    impl Way for PerlWay {
        fn test(&mut self) -> Result<(), String> {
            self.end_orphans();
            let mut command = Self::command(self.files.test_args());
            command.stdout(Stdio::null());
            self.start(&mut command)?;
            match self.finish(TEST_LIMIT) {
                Some(status) if status.success() => Ok(()),
                Some(status) => Err(format!("the test command ended with {status}")),
                None => Err("the test command did not answer in time".to_owned()),
            }
        }

        fn open(&mut self) -> Result<Receiver<Vec<u8>>, String> {
            let mut command = Self::command(self.files.stream_args());
            command.stdout(Stdio::piped());
            let mut out = self.start(&mut command)?.ok_or("the reader has no output")?;
            // A worker that is busy with a cover holds the reader back instead of piling its lines up.
            let (bytes, lines) = mpsc::sync_channel::<Vec<u8>>(4);
            let reading = thread::Builder::new().name("media-reader".to_owned()).spawn(move || {
                let mut buffer = vec![0_u8; 64 * 1024];
                loop {
                    match out.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(read) => {
                            if bytes.send(buffer[..read].to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                        Err(_) => break,
                    }
                }
            });
            if let Err(error) = reading {
                self.finish(Duration::ZERO);
                return Err(format!("no thread reads the reader: {error}"));
            }
            Ok(lines)
        }

        fn close(&mut self) {
            self.finish(EXIT_LIMIT);
        }

        fn player_lives(&self, pid: u32) -> bool {
            let Ok(pid) = libc::pid_t::try_from(pid) else {
                return false;
            };
            // A number of 0 or less would name a group of processes.
            if pid <= 0 {
                return false;
            }
            // SAFETY: signal 0 sends nothing, the call only looks whether the process is there.
            let there = unsafe { libc::kill(pid, 0) } == 0;
            there || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
        }

        fn stopper(&self) -> Box<dyn Fn() + Send> {
            let slot = Arc::clone(&self.slot);
            Box::new(move || {
                let mut slot = lock(&slot);
                slot.ended = true;
                // SIGTERM first: `test` then ends its own client, and `stream` leaves its run loop.
                if let Some(child) = &slot.child {
                    signal(child.id(), libc::SIGTERM);
                }
            })
        }
    }

    /// Sends `signal` to the one process `pid`; one that is gone is left alone.
    fn signal(pid: u32, signal: libc::c_int) {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return;
        };
        // 0 and what is below it would name a group, and 1 is launchd.
        if pid > 1 {
            // SAFETY: plain values; `kill` takes no pointer.
            unsafe { libc::kill(pid, signal) };
        }
    }

    /// Every process number of this Mac.
    fn pids() -> Vec<libc::pid_t> {
        // SAFETY: a null buffer of size 0 asks for the number of processes.
        let count = unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
        let Ok(count) = usize::try_from(count) else {
            return Vec::new();
        };
        // Room for the processes that start between the two calls.
        let mut pids: Vec<libc::pid_t> = vec![0; count + 64];
        let bytes = libc::c_int::try_from(size_of_val(pids.as_slice())).unwrap_or(libc::c_int::MAX);
        // SAFETY: `pids` has room for the `bytes` bytes the call is told of and lives for the call, which answers with
        // the number of processes it wrote.
        let listed = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
        pids.truncate(usize::try_from(listed).unwrap_or(0));
        pids
    }

    /// The parent and the user of a process; `None` for one that is gone or is not to be asked about.
    fn bsd_info(pid: libc::pid_t) -> Option<libc::proc_bsdinfo> {
        // SAFETY: proc_bsdinfo holds integers and character arrays only, for which all zero bytes are a valid value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()).ok()?;
        // SAFETY: the buffer is `info`, exactly `size` bytes that the call may write and that live for the whole call.
        let written = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
        (written == size).then_some(info)
    }

    /// The room the arguments of any process fit in.
    fn argument_room() -> usize {
        let mut name = [libc::CTL_KERN, libc::KERN_ARGMAX];
        let mut room: libc::c_int = 0;
        let mut size = size_of::<libc::c_int>();
        // SAFETY: `name` is the two integers the call is told of, `room` has the `size` bytes it may write, and no new
        // value is given.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                2,
                (&raw mut room).cast(),
                &mut size,
                ptr::null_mut(),
                0,
            )
        };
        usize::try_from(room)
            .ok()
            .filter(|room| status == 0 && *room > 0)
            .unwrap_or(1024 * 1024)
    }

    /// The arguments of the process `pid`, read into `buffer`.
    fn arguments_of(pid: libc::pid_t, buffer: &mut [u8]) -> Option<Vec<OsString>> {
        let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut length = buffer.len();
        // SAFETY: `name` is the three integers the call is told of, `buffer` has room for `length` bytes, which the
        // call may write and whose written number it puts in `length`, and no new value is given.
        let status = unsafe {
            libc::sysctl(
                name.as_mut_ptr(),
                3,
                buffer.as_mut_ptr().cast(),
                &mut length,
                ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            return None;
        }
        arguments(buffer.get(..length)?)
    }

    /// The processes of any user whose parent is `parent` and whose arguments can be read, which macOS allows for those
    /// of the own user.
    fn children_of(parent: u32) -> Vec<Process> {
        let mut buffer = vec![0_u8; argument_room()];
        pids()
            .into_iter()
            .filter(|pid| *pid > 0)
            .filter_map(|pid| {
                let info = bsd_info(pid).filter(|info| info.pbi_ppid == parent)?;
                Some(Process {
                    pid: u32::try_from(pid).ok()?,
                    parent: info.pbi_ppid,
                    user: info.pbi_uid,
                    args: arguments_of(pid, &mut buffer)?,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{HashSet, VecDeque},
        path::{Path, PathBuf},
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicUsize, Ordering},
            mpsc::{self, Receiver, Sender},
        },
        thread,
        time::{Duration, Instant},
    };

    use serde_json::json;

    use super::*;
    use crate::media::{MediaSession, THUMBNAIL_TEXT_MAX, base64, map, media_unavailable, thumbnail_text};

    fn nobody(_: u32, _: &str) -> bool {
        false
    }

    /// One line as the reader prints it.
    fn line(diff: bool, payload: Value) -> Vec<u8> {
        let mut line = serde_json::to_vec(&json!({"type": "data", "diff": diff, "payload": payload})).expect("JSON");
        line.push(b'\n');
        line
    }

    fn song(pid: u32, title: &str) -> Value {
        json!({
            "processIdentifier": pid,
            "bundleIdentifier": "com.spotify.client",
            "playing": true,
            "title": title,
            "artist": "Band",
            "album": "Record",
        })
    }

    /// The only change of one line.
    fn one(stream: &mut AdapterStream, bytes: &[u8]) -> Change {
        let mut changes = stream.push(bytes, &nobody);
        assert_eq!(changes.len(), 1, "one line, one change");
        changes.remove(0)
    }

    /// A line with `art` as the text of the cover, the slashes escaped as `NSJSONSerialization` writes them.
    fn with_art(title: &str, art: &str) -> Vec<u8> {
        let art = art.replace('/', "\\/");
        format!(
            "{{\"type\":\"data\",\"diff\":false,\"payload\":{{\"processIdentifier\":7,\"playing\":true,\
             \"artworkData\":\"{art}\",\"title\":\"{title}\"}}}}\n"
        )
        .into_bytes()
    }

    /// An opaque picture of noise, which compresses badly: the stand-in for large cover art.
    fn noisy(side: u32, format: image::ImageFormat) -> Vec<u8> {
        let mut seed = 7_u64;
        let picture = image::RgbImage::from_fn(side, side, |_, _| {
            let mut next = || {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (seed >> 56) as u8
            };
            image::Rgb([next(), next(), next()])
        });
        let mut bytes = Vec::new();
        picture
            .write_to(&mut std::io::Cursor::new(&mut bytes), format)
            .expect("encode");
        bytes
    }

    #[test]
    fn a_stream_of_diffs_gives_the_record_of_the_last_state() {
        let mut stream = AdapterStream::default();
        let full = line(
            false,
            json!({
                "processIdentifier": 41, "bundleIdentifier": "com.apple.WebKit.GPU",
                "parentApplicationBundleIdentifier": "com.apple.Safari", "playing": true, "title": "First",
                "artist": "Band", "album": "Record", "trackNumber": 3, "totalTrackCount": 12,
                "mediaType": "MRMediaRemoteMediaTypeMusic", "playbackRate": 1, "repeatMode": 3, "shuffleMode": 3,
            }),
        );
        let mut changes = Vec::new();
        for byte in &full {
            changes.extend(stream.push(std::slice::from_ref(byte), &nobody));
        }
        assert_eq!(changes.len(), 1, "a line that comes byte by byte is one line");
        let first = changes.remove(0);
        assert_eq!(first.player, Some(41));
        assert_eq!(
            first.record,
            Some(SessionRecord {
                title: "First".to_owned(),
                artist: "Band".to_owned(),
                album: "Record".to_owned(),
                album_artist: String::new(),
                subtitle: String::new(),
                track_number: Some(3),
                track_count: Some(12),
                media_type: "Music",
                playback_state: "Playing",
                rate: Some(1.0),
                shuffle: true,
                repeat: "List",
                start_ticks: 0,
                end_ticks: 0,
                position_ticks: 0,
                min_seek_ticks: 0,
                max_seek_ticks: 0,
                position_set_filetime: None,
                source_app_id: "com.apple.Safari".to_owned(),
            })
        );

        let renamed = one(
            &mut stream,
            &line(true, json!({"title": "Second", "playing": false, "repeatMode": 2})),
        )
        .record
        .expect("a record");
        assert_eq!(
            (
                renamed.title.as_str(),
                renamed.artist.as_str(),
                renamed.playback_state,
                renamed.repeat
            ),
            ("Second", "Band", "Paused", "Track")
        );

        let without = one(
            &mut stream,
            &line(
                true,
                json!({"artist": null, "repeatMode": null, "shuffleMode": 1, "mediaType": null}),
            ),
        )
        .record
        .expect("a record");
        assert_eq!(without.artist, "", "null takes the key away");
        assert_eq!(
            (without.repeat, without.shuffle, without.media_type),
            ("Unknown", false, "Unknown")
        );
        assert_eq!(without.title, "Second");

        let nothing = one(&mut stream, &line(false, json!({})));
        assert_eq!((nothing.record, nothing.art, nothing.player), (None, Some(None), None));
    }

    #[test]
    fn the_times_of_a_mac_become_the_ticks_of_windows() {
        let mut stream = AdapterStream::default();
        let mut payload = song(7, "Timed");
        payload["elapsedTimeMicros"] = json!(12_500_000);
        payload["durationMicros"] = json!(240_500_000);
        payload["timestampEpochMicros"] = json!(1_577_934_245_500_000_u64);

        let record = one(&mut stream, &line(false, payload)).record.expect("a record");

        assert_eq!(record.position_ticks, 125_000_000);
        assert_eq!(
            (record.end_ticks, record.max_seek_ticks),
            (2_405_000_000, 2_405_000_000)
        );
        assert_eq!((record.start_ticks, record.min_seek_ticks), (0, 0));
        let fields = map(Some(&record));
        assert_eq!(fields["PositionSetFileTime"], "2020-01-02T03:04:05.5Z");
        assert_eq!(fields["EndTime"].as_f64(), Some(240_500.0));

        for duration in [Value::Null, json!(-5), json!(1e300), json!("soon")] {
            let mut payload = song(7, "Endless");
            payload["durationMicros"] = duration.clone();
            payload["elapsedTimeMicros"] = duration.clone();
            payload["timestampEpochMicros"] = duration.clone();
            let record = one(&mut stream, &line(false, payload)).record.expect("a record");
            assert_eq!(
                (
                    record.end_ticks,
                    record.max_seek_ticks,
                    record.position_ticks,
                    record.position_set_filetime
                ),
                (0, 0, 0, None),
                "{duration}"
            );
        }
    }

    #[test]
    fn a_cover_comes_in_a_later_line_and_fits_the_limit() {
        let mut stream = AdapterStream::default();
        assert_eq!(one(&mut stream, &line(false, song(7, "Song"))).art, Some(None));

        let picture = noisy(1024, image::ImageFormat::Png);
        assert!(picture.len() > 3 << 20);
        let whole = base64(&picture);
        assert!(whole.contains('/'));
        let diff = format!(
            "{{\"type\":\"data\",\"diff\":true,\"payload\":{{\"artworkData\":\"{}\"}}}}\n",
            whole.replace('/', "\\/")
        );
        let change = one(&mut stream, diff.as_bytes());
        let art = change.art.expect("the art changed").expect("a cover");
        assert!(art == picture, "the cover is the picture that was sent");
        let text = thumbnail_text(&art, true);
        assert!(!text.is_empty() && text.len() <= THUMBNAIL_TEXT_MAX && text.len() < whole.len());

        let paused = one(&mut stream, &line(true, json!({"playing": false})));
        assert_eq!(paused.art, None, "a change without art leaves the cover");

        // Above MAX_ART the picture is left out and the rest of its line counts, also when the text alone is longer
        // than a line may be.
        for (size, title) in [(9_usize << 20, "Nine"), (14 << 20, "Fourteen")] {
            let change = one(&mut stream, &with_art(title, &base64(&vec![0xFF_u8; size])));
            assert_eq!(change.art, Some(None), "{title}");
            assert_eq!(change.record.expect("a record").title, title);
        }

        // A picture of MAX_ART counts, also when every character of its text is an escaped slash; one byte more does not,
        // although its text is no longer.
        let whole = |size: usize| base64(&vec![0xFF_u8; size]);
        let limit = one(&mut stream, &with_art("Limit", &whole(8 << 20)));
        assert_eq!(limit.art.flatten().map(|art| art.len()), Some(8 << 20));
        let above = one(&mut stream, &with_art("Above", &whole((8 << 20) + 1)));
        assert_eq!(above.art, Some(None));

        assert_eq!(one(&mut stream, &with_art("Broken", "not base64 @@")).art, Some(None));
        assert_eq!(
            one(&mut stream, &with_art("Small", "Zm9v")).art,
            Some(Some(b"foo".to_vec()))
        );
        let next = one(&mut stream, &line(false, song(7, "Next")));
        assert_eq!(next.art, Some(None), "a new track without a cover clears the old one");
        let taken_away = one(&mut stream, &line(true, json!({"artworkData": null})));
        assert_eq!(taken_away.art, Some(None));

        // A title that reads like the key of the cover is a title.
        let odd = r#"","artworkData":"Zm9v"#;
        let change = one(&mut stream, &line(false, song(7, odd)));
        assert_eq!(change.art, Some(None));
        assert_eq!(change.record.expect("a record").title, odd);
    }

    #[test]
    fn a_cover_no_page_can_draw_is_made_a_png_or_a_jpeg() {
        let tiff = noisy(64, image::ImageFormat::Tiff);
        let png = noisy(64, image::ImageFormat::Png);

        let drawn = crate::media::unbase64_for_tests(&cover_text(&tiff));
        let format = image::guess_format(&drawn).expect("a picture");

        assert!(
            matches!(format, image::ImageFormat::Png | image::ImageFormat::Jpeg),
            "{format:?}"
        );
        assert_eq!(cover_text(&png), base64(&png), "what a page draws goes out as it is");
    }

    #[test]
    fn a_foreign_line_is_skipped_and_an_endless_one_dropped() {
        let mut stream = AdapterStream::default();
        assert!(stream.push(b"no JSON at all\n", &nobody).is_empty());
        assert!(
            stream
                .push(b"{\"type\":\"error\",\"payload\":{}}\n", &nobody)
                .is_empty()
        );
        assert!(
            stream.push(&line(true, json!({"title": "early"})), &nobody).is_empty(),
            "a change before the first full payload says nothing"
        );
        assert!(one(&mut stream, &line(false, song(7, "Good"))).record.is_some());

        let mut endless = br#"{"type":"data","diff":true,"payload":{"title":""#.to_vec();
        endless.resize(17 << 20, b'a');
        let dropped = one(&mut stream, &endless);
        assert_eq!((dropped.record, dropped.art), (None, Some(None)));
        assert!(stream.push(&endless, &nobody).is_empty(), "once");
        assert!(stream.held() < 1 << 20, "nothing of it is held");
        assert!(stream.push(b"\"}}\n", &nobody).is_empty());
        assert!(
            stream
                .push(&line(true, json!({"title": "skipped"})), &nobody)
                .is_empty(),
            "a change of a payload that was lost"
        );

        let again = one(&mut stream, &line(false, song(7, "Back")));
        assert_eq!(again.record.expect("a record").title, "Back");
    }

    #[test]
    fn our_own_player_is_nothing_playing() {
        let asked = Mutex::new(Vec::new());
        let own = |pid: u32, source: &str| {
            asked.lock().expect("asked").push((pid, source.to_owned()));
            pid == 7
        };
        let mut stream = AdapterStream::default();

        let ours = stream.push(&line(false, song(7, "Mine")), &own);
        let theirs = stream.push(&line(false, song(8, "Theirs")), &own);

        assert_eq!(ours.first().map(|change| change.record.clone()), Some(None));
        assert_eq!(
            theirs
                .first()
                .and_then(|change| change.record.clone())
                .map(|record| record.title),
            Some("Theirs".to_owned())
        );
        assert_eq!(
            *asked.lock().expect("asked"),
            [
                (7, "com.spotify.client".to_owned()),
                (8, "com.spotify.client".to_owned())
            ]
        );
    }

    #[test]
    fn the_arguments_keep_the_spaces_and_letters_of_a_path() {
        let app = Path::new("/Users/x/Müzik Kutusu/Sucrose.app/Contents");
        let build = Path::new("/Users/x/Müzik Kutusu");
        let in_app = [
            app.join("Resources").join("mediaremote-adapter.pl"),
            app.join("Frameworks").join("MediaRemoteAdapter.framework"),
            app.join("Helpers").join("MediaRemoteAdapterTestClient"),
        ];
        let reader = build.join("media-remote");
        let in_build = [
            reader.join("mediaremote-adapter.pl"),
            reader.join("MediaRemoteAdapter.framework"),
            reader.join("MediaRemoteAdapterTestClient"),
        ];
        for (program, parts) in [(app.join("MacOS"), in_app), (build.to_path_buf(), in_build)] {
            let there: HashSet<PathBuf> = parts.iter().cloned().collect();

            let files = locate(&program, |path| there.contains(path)).expect("the three files");

            let [script, framework, client] = parts.clone().map(PathBuf::into_os_string);
            assert_eq!(
                files.test_args(),
                [script.clone(), framework.clone(), client.clone(), "test".into()]
            );
            assert_eq!(
                files.stream_args(),
                [
                    script,
                    framework,
                    "stream".into(),
                    "--micros".into(),
                    "--debounce=200".into()
                ]
            );
            for missing in &parts {
                assert!(
                    locate(&program, |path| there.contains(path) && path != missing).is_none(),
                    "without {}",
                    missing.display()
                );
            }
        }
    }

    #[test]
    fn only_the_orphans_of_this_adapter_are_ended() {
        let files = locate(Path::new("/A/B"), |_| true).expect("the files");
        let process = |pid, parent, user, args: &[&std::ffi::OsStr]| Process {
            pid,
            parent,
            user,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        };
        let stream: Vec<_> = std::iter::once("/usr/bin/perl".into())
            .chain(files.stream_args())
            .collect();
        let stream: Vec<&std::ffi::OsStr> = stream.iter().map(std::ffi::OsString::as_os_str).collect();
        let test: Vec<_> = std::iter::once("/usr/bin/perl".into())
            .chain(files.test_args())
            .collect();
        let test: Vec<&std::ffi::OsStr> = test.iter().map(std::ffi::OsString::as_os_str).collect();
        let client = [files.test_client.as_os_str()];
        let other = [
            "/usr/bin/perl",
            "/Other.app/Resources/mediaremote-adapter.pl",
            "/Other.app/x",
            "stream",
        ]
        .map(std::ffi::OsStr::new);
        let reading_the_script = [std::ffi::OsStr::new("/usr/bin/tail"), files.script.as_os_str()];
        let processes = [
            process(10, 1, 501, &stream),
            process(11, 1, 501, &test),
            process(12, 1, 501, &client),
            process(13, 900, 501, &stream),
            process(14, 1, 502, &stream),
            process(15, 1, 501, &other),
            process(16, 1, 501, &reading_the_script),
            process(17, 1, 501, &[]),
            process(18, 11, 501, &client),
        ];

        assert_eq!(orphans(&processes, &files, 501), [10, 11, 12]);
    }

    #[test]
    fn the_arguments_of_a_process_are_read_from_what_the_kernel_hands_out() {
        let mut buffer = 3_i32.to_ne_bytes().to_vec();
        buffer.extend_from_slice(b"/usr/bin/perl5.34\0\0\0\0/usr/bin/perl\0/A Path/x.pl\0stream\0HOME=/x\0");

        assert_eq!(
            arguments(&buffer),
            Some(vec!["/usr/bin/perl".into(), "/A Path/x.pl".into(), "stream".into()])
        );
        assert_eq!(arguments(&buffer[..2]), None);
        assert_eq!(
            arguments(&[&9_i32.to_ne_bytes()[..], b"/x\0/x\0"].concat()),
            None,
            "cut short"
        );
    }

    /// A way that does what a test says.
    #[derive(Default)]
    struct Fake {
        test_takes: Duration,
        /// What the next `test` commands answer; with none left, they end well.
        refusals: VecDeque<&'static str>,
        tests: Arc<AtomicUsize>,
        /// The readers `open` hands out, one each; without one left, a reader that has ended.
        readers: VecDeque<Receiver<Vec<u8>>>,
        opens: Arc<AtomicUsize>,
        testing: Arc<AtomicBool>,
        asked_to_end: Arc<AtomicBool>,
        gone: Arc<Mutex<HashSet<u32>>>,
    }

    impl Way for Fake {
        fn test(&mut self) -> Result<(), String> {
            self.tests.fetch_add(1, Ordering::SeqCst);
            self.testing.store(true, Ordering::SeqCst);
            let started = Instant::now();
            while started.elapsed() < self.test_takes && !self.asked_to_end.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            // Also a test that was asked to end can end well: the session must see that it is over.
            self.refusals
                .pop_front()
                .map_or(Ok(()), |reason| Err(reason.to_owned()))
        }

        fn open(&mut self) -> Result<Receiver<Vec<u8>>, String> {
            self.opens.fetch_add(1, Ordering::SeqCst);
            Ok(self.readers.pop_front().unwrap_or_else(|| mpsc::channel().1))
        }

        fn close(&mut self) {}

        fn player_lives(&self, pid: u32) -> bool {
            !self.gone.lock().expect("gone").contains(&pid)
        }

        fn stopper(&self) -> Box<dyn Fn() + Send> {
            let asked = Arc::clone(&self.asked_to_end);
            Box::new(move || asked.store(true, Ordering::SeqCst))
        }
    }

    fn short() -> Waits {
        Waits {
            restart: Restart([Duration::from_millis(20); 5]),
            recheck: Duration::from_millis(20),
        }
    }

    fn session(fake: Fake) -> MediaSession {
        MediaSession::over(fake, Arc::new(nobody), short()).expect("a session")
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "not within 10 s: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn a_reader(fake: &mut Fake) -> Sender<Vec<u8>> {
        let (lines, reader) = mpsc::channel();
        fake.readers.push_back(reader);
        lines
    }

    #[test]
    fn a_slow_test_holds_up_neither_a_reading_nor_the_end() {
        let fake = Fake {
            test_takes: Duration::from_secs(30),
            ..Fake::default()
        };
        let (opens, asked) = (Arc::clone(&fake.opens), Arc::clone(&fake.asked_to_end));
        let testing = Arc::clone(&fake.testing);
        let soon = |what: &str, since: Instant| {
            assert!(
                since.elapsed() < Duration::from_secs(1),
                "{what} took {:?}",
                since.elapsed()
            );
        };

        let started = Instant::now();
        let session = session(fake);
        soon("the start", started);
        until("the test command runs", || testing.load(Ordering::SeqCst));
        let reading = Instant::now();
        assert_eq!(session.fields(), media_unavailable());
        assert_eq!(session.thumbnail_if_changed(), None);
        assert_eq!(session.closed(), None);
        soon("a reading", reading);
        let end = Instant::now();
        drop(session);
        soon("the end", end);

        assert!(asked.load(Ordering::SeqCst), "the way is asked to end");
        thread::sleep(Duration::from_millis(200));
        assert_eq!(
            opens.load(Ordering::SeqCst),
            0,
            "a session that is over opens no reader"
        );
    }

    #[test]
    fn a_closed_way_gives_its_reason_and_starts_nothing() {
        let fake = Fake {
            refusals: ["exit status: 1", "exit status: 4"].into(),
            ..Fake::default()
        };
        let (opens, tests) = (Arc::clone(&fake.opens), Arc::clone(&fake.tests));

        let session = session(fake);
        until("closed", || session.closed().is_some());

        assert_eq!(session.closed().as_deref(), Some("exit status: 4"), "the last answer");
        assert_eq!(session.fields(), media_unavailable());
        thread::sleep(Duration::from_millis(100));
        assert_eq!(tests.load(Ordering::SeqCst), 2, "asked twice, and no more (D-091)");
        assert_eq!(opens.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_test_that_fails_once_is_asked_a_second_time() {
        let mut fake = Fake {
            refusals: ["exit status: 4"].into(),
            ..Fake::default()
        };
        let lines = a_reader(&mut fake);
        let session = session(fake);

        lines.send(line(false, song(7, "Song"))).expect("a reader");
        until("the song", || session.fields()["Title"] == "Song");

        assert_eq!(session.closed(), None);
    }

    #[test]
    fn a_reader_that_ends_is_started_again_five_times() {
        assert_eq!(Restart::default().0.map(|wait| wait.as_secs()), [2, 5, 30, 30, 30]);
        assert_eq!(Waits::default().recheck, Duration::from_secs(2));
        let mut fake = Fake::default();
        // The first reader says what plays and then ends.
        let lines = a_reader(&mut fake);
        lines.send(line(false, song(7, "Song"))).expect("a reader");
        drop(lines);
        let opens = Arc::clone(&fake.opens);

        let started = Instant::now();
        let session = session(fake);
        until("given up", || session.closed().is_some());

        assert_eq!(opens.load(Ordering::SeqCst), 6, "the start and five more");
        assert!(started.elapsed() >= Duration::from_millis(100), "each after its wait");
        assert_eq!(session.fields(), media_unavailable(), "without a reader nothing plays");
    }

    #[test]
    fn a_player_that_is_gone_is_nothing_playing() {
        let mut fake = Fake::default();
        let lines = a_reader(&mut fake);
        let gone = Arc::clone(&fake.gone);
        let session = session(fake);

        lines.send(with_art("Song", "Zm9v")).expect("a reader");
        until("the song", || session.fields()["State"] == true);
        assert_eq!(session.thumbnail_if_changed(), Some(base64(b"foo")));

        gone.lock().expect("gone").insert(7);
        until("nothing playing", || session.fields() == media_unavailable());
        assert_eq!(session.thumbnail_if_changed(), Some(String::new()));
        lines.send(line(true, json!({"playing": false}))).expect("a reader");
        thread::sleep(Duration::from_millis(100));
        assert_eq!(
            session.fields(),
            media_unavailable(),
            "a late line of the player that is gone"
        );

        lines.send(line(false, song(8, "Next"))).expect("a reader");
        until("the next player", || session.fields()["Title"] == "Next");
        assert_eq!(session.closed(), None);
    }
}

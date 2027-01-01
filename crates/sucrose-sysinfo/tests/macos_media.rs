//! The now playing reader of macOS against a player of the tests' own (plan 06-64):
//! `crates/sucrose-platform/examples/macos_fixture.rs` publishes a track the way a player does. Both tests need the
//! reader that `cargo xtask fetch-engines --engine mediaremote-adapter` places beside the programs, and the fixture that
//! `cargo test --workspace --no-run` builds. `SUCROSE_TEST_MEDIA=closed` says that macOS keeps the way closed on this
//! machine.
//!
//! On a person's Mac something may be playing, so no value of a media key is ever printed, only the names of the keys.

#![cfg(target_os = "macos")]
#![allow(clippy::print_stdout)]

use std::{
    env, fs,
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Map, Value};
use sucrose_sysinfo::{MediaSession, SysInfoError, media_unavailable};

const SCRIPT: &str = "mediaremote-adapter.pl";
const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const TEST_CLIENT: &str = "MediaRemoteAdapterTestClient";

/// Answers whether the player with this process and app is Sucrose itself.
type IsOwn = Arc<dyn Fn(u32, &str) -> bool + Send + Sync>;

fn closed_here() -> bool {
    env::var("SUCROSE_TEST_MEDIA").as_deref() == Ok("closed")
}

/// The folder above the test program that holds the reader.
fn program_folder() -> PathBuf {
    let own = env::current_exe().expect("the own path");
    let found = own
        .ancestors()
        .skip(1)
        .find(|folder| folder.join("media-remote").join(SCRIPT).is_file());
    found.map(Path::to_path_buf).unwrap_or_else(|| {
        panic!(
            "no media-remote above {}: run cargo xtask fetch-engines --engine mediaremote-adapter",
            own.display()
        )
    })
}

/// The processes whose command line names `script`.
fn running(script: &Path) -> Vec<u32> {
    let output = Command::new("/usr/bin/pgrep")
        .arg("-f")
        .arg(script)
        .output()
        .expect("pgrep runs");
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .filter_map(|pid| pid.parse().ok())
        .collect()
}

/// Waits until `done` holds; the time it took.
fn until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) -> Duration {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < limit, "not within {limit:?}: {what}");
        thread::sleep(Duration::from_millis(50));
    }
    started.elapsed()
}

/// The names of the media keys that are not those of "nothing playing".
fn filled(fields: &Map<String, Value>) -> Vec<String> {
    let nothing = media_unavailable();
    fields
        .iter()
        .filter(|(key, value)| nothing.get(*key) != Some(*value))
        .map(|(key, _)| key.clone())
        .collect()
}

fn report(stage: &str, fields: &Map<String, Value>, cover: usize, took: Duration) {
    println!(
        "macos media: {stage} filled={} MediaType={} RepeatMode={} cover={cover} ms={}",
        filled(fields).join(","),
        fields["MediaType"],
        fields["RepeatMode"],
        took.as_millis()
    );
}

/// The bytes of a `ThumbnailString`.
fn unbase64(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let (mut bits, mut count) = (0_u32, 0);
    for character in text.bytes().filter(|byte| *byte != b'=') {
        let value = match character {
            b'A'..=b'Z' => character - b'A',
            b'a'..=b'z' => character - b'a' + 26,
            b'0'..=b'9' => character - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    bytes
}

/// The `macos_fixture` example, driven over its stdin. It ends with the test.
struct Fixture {
    child: Child,
    commands: Option<ChildStdin>,
    answers: mpsc::Receiver<String>,
}

impl Fixture {
    fn start() -> Self {
        let own = env::current_exe().expect("the own path");
        let program = own
            .ancestors()
            .skip(1)
            .map(|folder| folder.join("examples/macos_fixture"))
            .find(|path| path.is_file())
            .unwrap_or_else(|| {
                panic!(
                    "no macos_fixture above {}: cargo test --workspace --no-run builds it",
                    own.display()
                )
            });
        let mut child = Command::new(&program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("cannot start {}: {error}", program.display()));
        let commands = child.stdin.take();
        let out = child.stdout.take().expect("stdout is piped");
        let (sender, answers) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            commands,
            answers,
        }
    }

    fn send(&mut self, command: &str, answer: &str) {
        let commands = self.commands.as_mut().expect("the fixture runs");
        writeln!(commands, "{command}")
            .and_then(|()| commands.flush())
            .expect("the fixture takes a command");
        let got = self.answers.recv_timeout(Duration::from_secs(30));
        assert_eq!(got.as_deref(), Ok(answer), "to {command}");
    }

    /// Ends the fixture as a Force Quit would, and reaps it.
    fn kill(&mut self) {
        self.child.kill().expect("the fixture is killed");
        self.child.wait().expect("the fixture is reaped");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        drop(self.commands.take());
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(25) {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts the session and holds it to the promise that nothing of the start is waited for.
fn follow(program: &Path, is_own: IsOwn) -> MediaSession {
    let started = Instant::now();
    let session = MediaSession::start_following(program, is_own).expect("perl and the reader are there");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the start took {:?}",
        started.elapsed()
    );
    assert!(filled(&session.fields()).is_empty(), "nothing is known at the start");
    session
}

#[test]
#[ignore = "needs a Mac with the reader and a desktop session"]
fn the_reader_follows_a_player_and_ends_with_the_session() {
    const SECONDS: u32 = 240;
    let program = program_folder();
    let reader = program.join("media-remote");
    let script = reader.join(SCRIPT);

    // A reader whose service was killed: the same command, its parent gone at once.
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"/usr/bin/perl "$0" "$1" stream --micros --debounce=200 > /dev/null 2>&1 &"#)
        .arg(&script)
        .arg(reader.join(FRAMEWORK))
        .status()
        .expect("sh runs");
    assert!(status.success(), "{status}");
    thread::sleep(Duration::from_secs(2));
    let orphan = running(&script);
    assert!(!orphan.is_empty(), "the reader that was left behind stands there");

    let mut fixture = Fixture::start();
    let fixture_pid = fixture.child.id();
    let own = Arc::new(AtomicBool::new(true));
    let asked = Arc::new(AtomicUsize::new(0));
    let session = {
        let (own, asked) = (Arc::clone(&own), Arc::clone(&asked));
        follow(
            &program,
            Arc::new(move |pid, _| {
                if pid != fixture_pid {
                    return false;
                }
                asked.fetch_add(1, Ordering::SeqCst);
                own.load(Ordering::SeqCst)
            }),
        )
    };
    let took = until("the reader left behind is ended", Duration::from_secs(20), || {
        running(&script).iter().all(|pid| !orphan.contains(pid))
    });
    println!("macos media: orphan ended ms={}", took.as_millis());

    if closed_here() {
        let took = until("the way says it is closed", Duration::from_secs(20), || {
            session.closed().is_some()
        });
        assert!(filled(&session.fields()).is_empty());
        until("no perl is left", Duration::from_secs(6), || {
            running(&script).is_empty()
        });
        println!(
            "macos media: closed reason={:?} ms={}",
            session.closed(),
            took.as_millis()
        );
        return;
    }

    fixture.send(&format!("player play {SECONDS} First fixture track"), "player playing");
    let watched = Instant::now();
    while watched.elapsed() < Duration::from_secs(5) {
        let shown = filled(&session.fields());
        assert!(shown.is_empty(), "Sucrose's own player filled {shown:?}");
        thread::sleep(Duration::from_millis(100));
    }
    assert!(
        asked.load(Ordering::SeqCst) > 0,
        "the session never asked about the fixture; closed: {:?}",
        session.closed()
    );
    report("own player", &session.fields(), 0, watched.elapsed());

    own.store(false, Ordering::SeqCst);
    let second = "Second fixture track";
    fixture.send(&format!("player play {SECONDS} {second}"), "player playing");
    let mut cover = String::new();
    let mut take = |session: &MediaSession| {
        if let Some(text) = session.thumbnail_if_changed() {
            cover = text;
        }
        cover.clone()
    };
    let end = f64::from(SECONDS) * 1000.0;
    let took = until("the track and its cover", Duration::from_secs(10), || {
        let fields = session.fields();
        !take(&session).is_empty()
            && fields["State"] == true
            && fields["Title"] == second
            && fields["PlaybackState"] == "Playing"
            && fields["EndTime"].as_f64() == Some(end)
    });
    let text = take(&session);
    let bytes = unbase64(&text);
    let format = image::guess_format(&bytes).expect("the cover is a picture");
    image::load_from_memory(&bytes).expect("the cover decodes");
    report("playing", &session.fields(), text.len(), took);
    println!("macos media: cover format={format:?}");

    fixture.send("player pause", "player paused");
    let took = until("paused", Duration::from_secs(10), || {
        session.fields()["PlaybackState"] == "Paused"
    });
    report("paused", &session.fields(), take(&session).len(), took);

    fixture.send("player clear", "player cleared");
    let took = until("cleared", Duration::from_secs(10), || {
        filled(&session.fields()).is_empty()
    });
    report("cleared", &session.fields(), take(&session).len(), took);

    let third = "Third fixture track";
    fixture.send(&format!("player play {SECONDS} {third}"), "player playing");
    until("the third track", Duration::from_secs(10), || {
        session.fields()["Title"] == third
    });
    fixture.kill();
    let took = until("the player is gone", Duration::from_secs(10), || {
        filled(&session.fields()).is_empty()
    });
    report("killed", &session.fields(), take(&session).len(), took);

    let ending = Instant::now();
    drop(session);
    let dropped = ending.elapsed();
    assert!(dropped < Duration::from_secs(1), "the end took {dropped:?}");
    thread::sleep(Duration::from_secs(6));
    let left = running(&script);
    assert!(left.is_empty(), "still running: {left:?}");
    println!("macos media: ended ms={}", dropped.as_millis());
}

#[test]
#[ignore = "needs a Mac with the reader"]
fn an_unusable_reader_is_reported_once_and_the_page_keeps_its_defaults() {
    let built = program_folder().join("media-remote").join(SCRIPT);
    let folder = env::temp_dir().join(format!("sucrose-media-{}", std::process::id()));
    let reader = folder.join("media-remote");
    let script = reader.join(SCRIPT);
    fs::create_dir_all(&reader).expect("a folder");

    let started = Instant::now();
    let without = MediaSession::start_following(&folder, Arc::new(|_, _| false));
    assert!(matches!(without, Err(SysInfoError::Unsupported(_))));
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(running(&script).is_empty(), "nothing is started");

    // The script, and a framework without its library: perl runs and refuses it.
    fs::copy(&built, &script).expect("the script");
    fs::create_dir_all(reader.join(FRAMEWORK)).expect("the framework's folder");
    fs::write(reader.join(TEST_CLIENT), b"").expect("the client's file");
    let session = follow(&folder, Arc::new(|_, _| false));
    let took = until("a reason", Duration::from_secs(20), || session.closed().is_some());
    assert!(filled(&session.fields()).is_empty());
    assert_eq!(session.thumbnail_if_changed(), None);
    until("no perl is left", Duration::from_secs(6), || {
        running(&script).is_empty()
    });
    println!(
        "macos media: unusable reason={:?} ms={}",
        session.closed(),
        took.as_millis()
    );
    drop(session);
    fs::remove_dir_all(&folder).expect("the folder goes");
}

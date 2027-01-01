//! Skeleton for the tests.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc::Receiver},
    time::Duration,
};

use serde_json::{Map, Value};

use super::{Msg, SessionRecord, Shared};

pub(super) struct AdapterFiles {
    pub script: PathBuf,
    pub framework: PathBuf,
    pub test_client: PathBuf,
}

impl AdapterFiles {
    pub(super) fn test_args(&self) -> Vec<OsString> {
        Vec::new()
    }

    pub(super) fn stream_args(&self) -> Vec<OsString> {
        Vec::new()
    }
}

pub(super) fn locate(_program_folder: &Path, _exists: impl Fn(&Path) -> bool) -> Option<AdapterFiles> {
    None
}

pub(super) struct Change {
    pub record: Option<SessionRecord>,
    pub art: Option<Option<Vec<u8>>>,
    pub player: Option<u32>,
}

#[derive(Default)]
pub(super) struct AdapterStream;

impl AdapterStream {
    pub(super) fn push(&mut self, _bytes: &[u8], _is_own: &dyn Fn(u32, &str) -> bool) -> Vec<Change> {
        Vec::new()
    }

    pub(super) fn held(&self) -> usize {
        0
    }
}

pub(super) fn cover_text(_bytes: &[u8]) -> String {
    String::new()
}

pub(super) struct Process {
    pub pid: u32,
    pub parent: u32,
    pub user: u32,
    pub args: Vec<OsString>,
}

pub(super) fn orphans(_processes: &[Process], _files: &AdapterFiles, _user: u32) -> Vec<u32> {
    Vec::new()
}

pub(super) fn arguments(_buffer: &[u8]) -> Option<Vec<OsString>> {
    None
}

#[derive(Default)]
pub(super) struct Restart(pub [Duration; 5]);

#[derive(Default)]
pub(super) struct Waits {
    pub restart: Restart,
    pub recheck: Duration,
}

pub(super) trait Way: Send + 'static {
    fn test(&mut self) -> Result<(), String>;
    fn open(&mut self) -> Result<Receiver<Vec<u8>>, String>;
    fn close(&mut self);
    fn player_lives(&self, pid: u32) -> bool;
    fn stopper(&self) -> Box<dyn Fn() + Send>;
}

pub(super) fn follow(
    _way: impl Way,
    _shared: &Mutex<Shared>,
    _stop: &Receiver<Msg>,
    _is_own: &dyn Fn(u32, &str) -> bool,
    _waits: Waits,
) {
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
        refuses: Option<&'static str>,
        /// The readers `open` hands out, one each; without one left, a reader that has ended.
        readers: VecDeque<Receiver<Vec<u8>>>,
        opens: Arc<AtomicUsize>,
        asked_to_end: Arc<AtomicBool>,
        gone: Arc<Mutex<HashSet<u32>>>,
    }

    impl Way for Fake {
        fn test(&mut self) -> Result<(), String> {
            let started = Instant::now();
            while started.elapsed() < self.test_takes && !self.asked_to_end.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            // Also a test that was asked to end can end well: the session must see that it is over.
            self.refuses.map_or(Ok(()), |reason| Err(reason.to_owned()))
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
            refuses: Some("the test command ended with exit status: 4"),
            ..Fake::default()
        };
        let opens = Arc::clone(&fake.opens);

        let session = session(fake);
        until("closed", || session.closed().is_some());

        assert_eq!(
            session.closed().as_deref(),
            Some("the test command ended with exit status: 4")
        );
        assert_eq!(session.fields(), media_unavailable());
        thread::sleep(Duration::from_millis(100));
        assert_eq!(opens.load(Ordering::SeqCst), 0);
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

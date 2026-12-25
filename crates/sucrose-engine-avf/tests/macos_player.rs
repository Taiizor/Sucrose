//! The built-in video player of macOS in a desktop surface. AVFoundation's player lives on the process main thread,
//! which the default harness never gives a test, so this binary has its own `main` (`harness = false`). It runs only on
//! a Mac and only with `--ignored`: it puts windows on the desktop and needs the videos of
//! `xtask/data/macos-fixtures/MakeVideo.swift` in `target/macos-video`.

#[cfg(not(target_os = "macos"))]
#[allow(clippy::print_stderr, reason = "the run has to show that it skipped")]
fn main() {
    eprintln!("macos_player: skipped, macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    macos::run();
}

#[cfg(target_os = "macos")]
#[allow(clippy::print_stderr, reason = "the run has to show what it checked")]
#[allow(unsafe_code)]
mod macos {
    use std::{
        env,
        fs::File,
        panic::{self, AssertUnwindSafe},
        path::{self, PathBuf},
        process, ptr,
        sync::{Arc, Mutex, PoisonError},
        thread,
        time::{Duration, Instant},
    };

    use objc2::{
        MainThreadMarker,
        rc::{Retained, autoreleasepool},
    };
    use objc2_app_kit::NSView;
    use objc2_av_foundation::{AVPlayerLayer, AVQueuePlayer};
    use sucrose_core::{
        settings::{EngineType, Stretch},
        theme::WallpaperType,
    };
    use sucrose_engine::{
        Engine, PauseLevel,
        engine::{EngineClock, SurfaceHooks, SurfacePump},
        fit::layer_rect,
    };
    use sucrose_engine_avf::{
        engine,
        refusal::{self, Refusal},
    };
    use sucrose_engine_web::profile::ProfileKind;
    use sucrose_ipc::protocol::{Assignment, InputSettings, PlaybackSettings, WebOptions};
    use sucrose_platform::{DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, MonitorInfo, RectPx};

    /// A run that never ends fails instead of hanging. Three such programs share the time of one CI step.
    const WATCHDOG: Duration = Duration::from_secs(300);
    /// How long one wait may take: the player gives a file 8 s to its first picture, and the hosted images are slow.
    const LIMIT: Duration = Duration::from_secs(20);
    /// How long the desktop may be black where a frame should stay.
    const BLACK_LIMIT: Duration = Duration::from_millis(1500);
    /// The timer that looks at the player.
    const TICK: u32 = 1;
    /// What the last wait saw, for the watchdog: a main thread that hangs cannot say it.
    static SEEN: Mutex<String> = Mutex::new(String::new());

    pub(super) fn run() {
        if !env::args().any(|argument| argument == "--ignored") {
            eprintln!("macos_player: skipped, needs the videos of MakeVideo.swift in target/macos-video and --ignored");
            return;
        }
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!(
                "macos_player: last seen: {}",
                SEEN.lock().unwrap_or_else(PoisonError::into_inner)
            );
            eprintln!("macos_player: timed out");
            process::exit(1);
        });
        // The lines of the player are what a failure on a runner is read from.
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .init();

        // The application has to be set up before a window can be made.
        drop(event_loop());
        let monitors = sucrose_platform::current().monitors();
        eprintln!("macos_player: monitors {monitors:?}");
        let primary = monitors
            .iter()
            .find(|monitor| monitor.primary)
            .unwrap_or_else(|| panic!("no primary monitor in {monitors:?}"));
        // The primary display, and the fixture's virtual 2x display when the run made one.
        let mut displays = vec![primary];
        match monitors.iter().find(|monitor| !monitor.primary && monitor.dpi >= 192) {
            Some(retina) => displays.push(retina),
            None => eprintln!("macos_player: no second display at 2x, the checks run on the primary display only"),
        }

        let mut checks = Checks::default();
        checks.run("play", || play_checks(&displays));
        checks.run("fit", || fit_checks(&displays));
        checks.run("loop", || loop_checks(primary));
        checks.run("moved", || moved_checks(primary));
        checks.run("missing", || missing_checks(primary));
        checks.run("pause", || pause_checks(primary));
        checks.run("file", || file_checks(primary));
        // Last: an exception AVFoundation raises for a file it cannot play would end the program here.
        checks.run("refusal", || refusal_checks(primary));
        checks.end();
    }

    /// Groups of checks that all run: a failed one says so and is held against the run at its end, so that one run shows
    /// everything that is wrong.
    #[derive(Default)]
    struct Checks {
        failed: Vec<&'static str>,
    }

    impl Checks {
        fn run(&mut self, name: &'static str, check: impl FnOnce()) {
            if panic::catch_unwind(AssertUnwindSafe(check)).is_err() {
                eprintln!("macos_player: {name} checks FAILED");
                self.failed.push(name);
            }
        }

        fn end(self) {
            assert!(self.failed.is_empty(), "failed: {}", self.failed.join(", "));
        }
    }

    /// The tone video plays, and its clock runs as time does.
    fn play_checks(displays: &[&MonitorInfo]) {
        for monitor in displays {
            let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
            playing.wait_first_frame();
            assert_eq!(playing.engine.name(), "AVFoundation");
            playing.shows_picture("the first frame of tone.mp4");
            // The rate is measured once the player has settled into it.
            playing.run_for(Duration::from_millis(700));
            let clock = playing.engine.clock().expect("a video has a clock");
            let duration = clock.duration_s().expect("a ready file has a length");
            let (frame, known) = clock.frame_period();
            let (from, since) = (clock.position_s().expect("a position"), Instant::now());
            playing.run_for(Duration::from_secs(2));
            let clock = playing.engine.clock().expect("a video has a clock");
            let (to, elapsed) = (clock.position_s().expect("a position"), since.elapsed().as_secs_f64());
            let advanced = (to - from).rem_euclid(duration);
            eprintln!(
                "macos_player: {} dpi: duration {duration:.3} s, frame {frame:.5} s known {known}, position {from:.3} to \
                 {to:.3}: {advanced:.3} s in {elapsed:.3} s, loop_gen {}",
                monitor.dpi,
                clock.loop_gen()
            );
            assert!((duration - 6.0).abs() < 0.2, "a 6 s file: {duration}");
            assert!(
                known && (frame - 1.0 / 30.0).abs() < 0.001,
                "30 frames a second: {frame} {known}"
            );
            assert!(
                (advanced - elapsed).abs() <= 0.1,
                "the clock runs as time does: {advanced} in {elapsed}"
            );
        }
        eprintln!("macos_player: play checks passed");
    }

    /// The four stretch modes give the video layer the rectangles of `sucrose_engine::fit`.
    fn fit_checks(displays: &[&MonitorInfo]) {
        // The sides each picture is shown with. The encoder of an image may refuse the odd size; MakeVideo.swift then
        // writes the next one.
        let files: [(&str, &[(u32, u32)]); 3] = [
            ("tone.mp4", &[(1280, 720)]),
            ("odd.mp4", &[(853, 479), (852, 478)]),
            ("rotated.mp4", &[(720, 1280)]),
        ];
        for monitor in displays {
            for (file, pictures) in files {
                let mut playing = Playing::start(monitor, file, PlaybackSettings::default());
                playing.wait_first_frame();
                for stretch in [Stretch::None, Stretch::Uniform, Stretch::UniformToFill, Stretch::Fill] {
                    playing.engine.set_stretch(stretch).expect("a stretch mode");
                    playing.wait_for_fit(file, stretch, pictures);
                }
            }
        }
        eprintln!("macos_player: fit checks passed");
    }

    /// Loop Mode: a file wraps and each wrap is counted, turned off the last frame stays, turned on after the end the
    /// file plays from its start again, and a change during a pass counts from its end. The gap at a wrap is measured,
    /// not judged: no loop is claimed gapless (06-PROBE.md, c_avf_loop).
    fn loop_checks(monitor: &MonitorInfo) {
        for (file, wraps, exact) in [("tone.mp4", 1, true), ("short.mp4", 4, false), ("silent.mp4", 1, true)] {
            let mut playing = Playing::start(monitor, file, PlaybackSettings::default());
            playing.wait_first_frame();
            let mut last = None;
            let mut moved = Instant::now();
            let mut longest = Duration::ZERO;
            let mut after_wraps = None;
            playing.wait(&format!("{wraps} wraps of {file}"), |playing| {
                let (position, loops) = (playing.clock().position_s(), playing.clock().loop_gen());
                if position.is_some() && position != last {
                    longest = longest.max(moved.elapsed());
                    moved = Instant::now();
                    last = position;
                }
                if loops >= wraps {
                    after_wraps.get_or_insert_with(Instant::now);
                }
                // Half a second past the last wrap, so that its gap is seen whole.
                let done = after_wraps.is_some_and(|since| since.elapsed() > Duration::from_millis(500));
                (done, format!("loop_gen {loops}, position {position:?}"))
            });
            eprintln!(
                "macos_player: loop {file}: {} wraps, the position stood still for at most {} ms",
                playing.clock().loop_gen(),
                longest.as_millis()
            );
            // Half a second into the next 6 s a wrap was counted once.
            let loops = playing.clock().loop_gen();
            assert!(loops == wraps || (!exact && loops > wraps), "{file}: {loops} wraps");
        }

        // Off from the start: the pass ends and stays; on again: from the start; off: it stays again.
        let settings = PlaybackSettings {
            looping: false,
            ..PlaybackSettings::default()
        };
        let mut playing = Playing::start(monitor, "short.mp4", settings);
        playing.wait_first_frame();
        playing.wait_at_end("the end of the only pass");
        playing.shows_picture("the last frame of the only pass");
        assert_eq!(playing.clock().loop_gen(), 0, "no wrap without Loop Mode");
        playing.engine.set_loop(true).expect("Loop Mode on");
        playing.wait("wraps after Loop Mode was turned on", |playing| {
            let loops = playing.clock().loop_gen();
            (loops >= 3, format!("loop_gen {loops}"))
        });
        playing.engine.set_loop(false).expect("Loop Mode off");
        playing.run_for(Duration::from_millis(800));
        playing.wait_at_end("the end after Loop Mode was turned off");
        let loops = playing.clock().loop_gen();
        playing.run_for(Duration::from_secs(1));
        assert_eq!(playing.clock().loop_gen(), loops, "the ended file stays");
        playing.shows_picture("the last frame after Loop Mode was on");
        eprintln!(
            "macos_player: loop off and on: loop_gen {loops}, position {:?}",
            playing.clock().position_s()
        );

        // Off and on during one pass: the pass goes on to its end, then the file starts over.
        let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
        playing.wait_first_frame();
        playing.run_for(Duration::from_secs(1));
        playing.engine.set_loop(false).expect("Loop Mode off");
        playing.run_for(Duration::from_millis(500));
        let before = playing.position();
        playing.engine.set_loop(true).expect("Loop Mode on");
        playing.run_for(Duration::from_millis(500));
        let after = playing.position();
        assert!(after > before, "the pass goes on: {before} then {after}");
        assert_eq!(playing.clock().loop_gen(), 0);
        playing.wait("the wrap at the end of the pass", |playing| {
            let (position, loops) = (playing.clock().position_s(), playing.clock().loop_gen());
            (
                loops == 1 && position.is_some_and(|position| position < 3.0),
                format!("loop_gen {loops}, position {position:?}"),
            )
        });
        let from = playing.position();
        playing.run_for(Duration::from_secs(1));
        let to = playing.position();
        assert!(to > from, "it plays on: {from} then {to}");
        eprintln!("macos_player: loop off and on within a pass: {before:.3}, {after:.3}, then {from:.3} to {to:.3}");
        eprintln!("macos_player: loop checks passed");
    }

    /// A pass that did not play from its start to its end still wraps once or ends once: after a jump, after a Heavy
    /// pause in the middle and at the end, and with Loop Mode turned off right after a wrap and right before one.
    fn moved_checks(monitor: &MonitorInfo) {
        let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
        playing.wait_first_frame();
        playing.jump(5.0);
        playing.wraps_once("a jump");
        playing.pause(true, PauseLevel::Light);
        playing.jump(5.0);
        playing.run_for(Duration::from_millis(500));
        playing.pause(true, PauseLevel::Heavy);
        playing.run_for(Duration::from_millis(500));
        playing.pause(false, PauseLevel::Heavy);
        playing.wait_first_frame();
        playing.wraps_once("a heavy pause");

        // The copy that was sought comes round again.
        let mut playing = Playing::start(monitor, "short.mp4", PlaybackSettings::default());
        playing.wait_first_frame();
        playing.jump(0.25);
        playing.wait("wraps after a jump in a short file", |playing| {
            let loops = playing.clock().loop_gen();
            (loops >= 6, format!("loop_gen {loops}"))
        });

        // The end is no place to go to: the last frame is.
        let settings = PlaybackSettings {
            looping: false,
            ..PlaybackSettings::default()
        };
        let mut playing = Playing::start(monitor, "short.mp4", settings);
        playing.wait_first_frame();
        playing.wait_at_end("the end before a heavy pause");
        playing.pause(true, PauseLevel::Light);
        playing.pause(true, PauseLevel::Heavy);
        playing.run_for(Duration::from_millis(500));
        playing.pause(false, PauseLevel::Heavy);
        playing.wait_first_frame();
        playing.wait_at_end("the end after a heavy pause");
        playing.shows_picture("the last frame after a heavy pause");
        assert_eq!(playing.clock().loop_gen(), 0, "an ended file stays ended");

        for after in [Duration::ZERO, Duration::from_millis(400)] {
            let mut playing = Playing::start(monitor, "short.mp4", PlaybackSettings::default());
            playing.wait_first_frame();
            playing.wait("a wrap", |playing| {
                let loops = playing.clock().loop_gen();
                (loops >= 1, format!("loop_gen {loops}"))
            });
            playing.run_for(after);
            playing.engine.set_loop(false).expect("Loop Mode off");
            playing.wait_at_end("the end after Loop Mode was turned off at a wrap");
            // Past the time in which the looper puts the queue back as it found it.
            playing.run_for(Duration::from_millis(2500));
            playing.wait_at_end("the end once the looper is done");
            eprintln!(
                "macos_player: loop off {} ms after a wrap: loop_gen {}, position {:?}",
                after.as_millis(),
                playing.clock().loop_gen(),
                playing.clock().position_s()
            );
            playing.shows_picture("the last frame after a loop turned off at a wrap");
        }
        eprintln!("macos_player: moved checks passed");
    }

    /// A file that ended gets its last frame back when the layer has none: the layer's player is taken away here, and the
    /// layer then says that it is not ready for display, as it did by itself on an Intel image (run 51807564604).
    fn missing_checks(monitor: &MonitorInfo) {
        let settings = PlaybackSettings {
            looping: false,
            ..PlaybackSettings::default()
        };
        let mut playing = Playing::start(monitor, "short.mp4", settings);
        playing.wait_first_frame();
        playing.wait_at_end("the end before the layer loses its frame");
        let layer = playing.video_layer();
        // SAFETY: on the main thread; a layer can be without a player.
        unsafe { layer.setPlayer(None) };
        playing.run_for(Duration::from_millis(100));
        eprintln!(
            "macos_player: the layer without its player: {}",
            playing.held_by_the_player()
        );
        // SAFETY: on the main thread.
        if unsafe { layer.isReadyForDisplay() } {
            eprintln!("macos_player: missing checks not possible, the layer says it is ready without a player");
            return;
        }
        playing.run_for(Duration::from_millis(1500));
        playing.shows_picture("the last frame after the layer lost it");
        playing.wait_at_end("the end after the layer lost its frame");
        eprintln!("macos_player: missing checks passed");
    }

    /// Light stops and goes on from the same frame; Heavy lets the file go and keeps the position; both also before the
    /// first frame; a set speed survives a pause.
    fn pause_checks(monitor: &MonitorInfo) {
        let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
        playing.wait_first_frame();
        playing.run_for(Duration::from_secs(1));
        playing.pause(true, PauseLevel::Light);
        let held = playing.stands_still("light");
        playing.pause(false, PauseLevel::Light);
        playing.run_for(Duration::from_secs(1));
        let on = playing.position();
        assert!(on > held + 0.5 && on < held + 1.5, "a resume goes on from {held}: {on}");

        // Each measurement plays about 4 s of the file, so each begins near its start: the 6 s must not end in one.
        playing.jump(0.5);
        playing.run_for(Duration::from_millis(500));
        playing.clock().set_speed(1.5).expect("a speed");
        playing.run_for(Duration::from_millis(500));
        let fast = playing.rate();
        playing.pause(true, PauseLevel::Light);
        playing.jump(0.5);
        playing.run_for(Duration::from_millis(500));
        playing.pause(false, PauseLevel::Light);
        playing.run_for(Duration::from_millis(500));
        let still_fast = playing.rate();
        eprintln!("macos_player: speed 1.5: {fast:.3}, after a pause {still_fast:.3}");
        assert!(
            (fast - 1.5).abs() < 0.15 && (still_fast - 1.5).abs() < 0.15,
            "{fast} {still_fast}"
        );
        assert_eq!(playing.clock().loop_gen(), 0, "no wrap was measured");
        playing.clock().set_speed(1.0).expect("a speed");

        playing.pause(true, PauseLevel::Light);
        let held = playing.stands_still("before heavy");
        playing.pause(true, PauseLevel::Heavy);
        assert!(playing.engine.held_frame_above() && !playing.engine.shows_resumed_picture());
        playing.run_for(Duration::from_millis(500));
        playing.pause(true, PauseLevel::Heavy);
        playing.run_for(Duration::from_millis(500));
        assert!(!playing.clock().has_started() && playing.clock().position_s().is_none());
        playing.pause(false, PauseLevel::Heavy);
        playing.wait_first_frame();
        assert!(playing.engine.shows_resumed_picture());
        let resumed = playing.position();
        eprintln!("macos_player: heavy pause at {held:.3}, resumed at {resumed:.3}");
        assert!(
            resumed > held - 0.1 && resumed < held + 1.0,
            "the resume keeps the position: {held} {resumed}"
        );

        // A rectangle that changes with the resume: the new picture is placed in the new view.
        playing.pause(true, PauseLevel::Light);
        playing.pause(true, PauseLevel::Heavy);
        playing.run_for(Duration::from_millis(500));
        let smaller = RectPx {
            left: monitor.rect.left + 100,
            top: monitor.rect.top + 100,
            right: monitor.rect.right - 100,
            bottom: monitor.rect.bottom - 100,
        };
        playing.pause(false, PauseLevel::Heavy);
        playing.move_to(smaller);
        playing.wait_first_frame();
        playing.wait_for_fit("tone.mp4", Stretch::default(), &[(1280, 720)]);

        // Before the first frame.
        for heavy in [false, true] {
            let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
            playing.pause(true, PauseLevel::Light);
            if heavy {
                playing.pause(true, PauseLevel::Heavy);
                playing.run_for(Duration::from_secs(1));
                assert!(!playing.clock().has_started(), "a released file has no picture");
                playing.pause(false, PauseLevel::Heavy);
                playing.wait_first_frame();
            } else {
                playing.wait_first_frame();
                let held = playing.stands_still("light before the first frame");
                assert!(held < 0.2, "paused at the start: {held}");
                playing.pause(false, PauseLevel::Light);
            }
            let from = playing.position();
            playing.run_for(Duration::from_secs(1));
            let to = playing.position();
            eprintln!("macos_player: paused before the first frame, heavy {heavy}: {from:.3} to {to:.3}");
            assert!(from < 1.0 && to > from + 0.5, "it plays from the start: {from} {to}");
        }
        // A jump asked for before the player is ready is dropped and ends nothing; one asked for later is exact.
        let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
        playing.clock().seek_exact(2.0).expect("a seek");
        playing.pump.on_wake();
        playing.wait_first_frame();
        playing.pause(true, PauseLevel::Light);
        playing.jump(4.0);
        playing.run_for(Duration::from_secs(1));
        let sought = playing.position();
        eprintln!("macos_player: a seek to 4 s while paused stands at {sought:.3}");
        assert!((sought - 4.0).abs() < 0.1, "an exact seek: {sought}");
        eprintln!("macos_player: pause checks passed");
    }

    /// The byte rule on the real files, and what the player itself does with a file the rule lets through and with
    /// one it does not: a picture, and the sentence that names mpv, never a hang.
    fn refusal_checks(monitor: &MonitorInfo) {
        let tone_video = workspace_target().join("tone-video/Library/tone-video/tone.avi");
        assert!(
            tone_video.is_file(),
            "no tone video at {}: cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures \
             --select tone-video --force writes it",
            tone_video.display()
        );
        let av1 = refusal::av1_decoder();
        let read = |path: &path::Path| {
            let mut file = File::open(path).unwrap_or_else(|error| panic!("cannot open {}: {error}", path.display()));
            refusal::refusal(&mut file, av1).expect("the file is read")
        };
        assert_eq!(read(&video("tone.mp4")), None);
        assert_eq!(read(&tone_video), None);
        assert_eq!(read(&video("header.webm")), Some(Refusal::Matroska));
        assert_eq!(read(&video("webm-named.mp4")), Some(Refusal::Matroska));
        eprintln!("macos_player: refusal by the bytes checked, AV1 decoder {av1}");

        // As c_avf_plays of 06-PROBE.md measured on all four hosted images: the tone AVI plays, the WebM header does not.
        for (file, plays) in [(tone_video, true), (video("header.webm"), false)] {
            let name = file.file_name().expect("a file").to_string_lossy().into_owned();
            let mut playing = Playing::start_file(monitor, &file, PlaybackSettings::default());
            let since = Instant::now();
            let mut failure = None;
            playing.wait(&format!("a picture or a failure of {name}"), |playing| {
                failure = playing.clock().start_failure();
                let done = failure.is_some() || playing.clock().has_started();
                (done, format!("started {}", playing.clock().has_started()))
            });
            let took = since.elapsed();
            eprintln!(
                "macos_player: {name} after {} ms: {}",
                took.as_millis(),
                failure.as_deref().unwrap_or("a picture")
            );
            match &failure {
                Some(failure) => assert!(!plays && failure.contains("Choose mpv"), "{name}: {failure}"),
                None => assert!(plays, "{name} has no picture to show"),
            }
            assert!(
                took < Duration::from_secs(10),
                "8 s and the start of the player: {took:?}"
            );
        }
        eprintln!("macos_player: refusal checks passed");
    }

    /// The other fixtures play, and another file takes the place of the one playing (D-26).
    fn file_checks(monitor: &MonitorInfo) {
        for (file, seconds) in [
            ("odd.mp4", 6.0),
            ("rotated.mp4", 6.0),
            ("vfr.mp4", 6.0),
            ("silent.mp4", 6.0),
            ("short.mp4", 0.5),
        ] {
            let mut playing = Playing::start(monitor, file, PlaybackSettings::default());
            playing.wait_first_frame();
            let duration = playing.clock().duration_s().expect("a ready file has a length");
            let (frame, known) = playing.clock().frame_period();
            let (from, loops) = (playing.position(), playing.clock().loop_gen());
            playing.run_for(Duration::from_millis(1200));
            let (to, wraps) = (playing.position(), playing.clock().loop_gen() - loops);
            eprintln!(
                "macos_player: {file}: duration {duration:.3} s, frame {frame:.5} s known {known}, {from:.3} to {to:.3}, \
                 {wraps} wraps"
            );
            assert!((duration - seconds).abs() < 0.2, "{file}: {duration}");
            assert!(known && frame > 0.0, "{file}: {frame} {known}");
            if seconds < 1.0 {
                assert!(wraps >= 1, "{file} loops: {wraps}");
            } else {
                assert!(to > from + 0.5, "{file} plays: {from} {to}");
            }
        }

        let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
        playing.wait_first_frame();
        playing
            .engine
            .load_source(&video("rotated.mp4"), &PlaybackSettings::default())
            .expect("another file");
        playing.wait_for_fit("rotated.mp4", Stretch::default(), &[(720, 1280)]);
        playing.wait_first_frame();
        let from = playing.position();
        playing.run_for(Duration::from_secs(1));
        let to = playing.position();
        eprintln!("macos_player: another file in the same player: {from:.3} to {to:.3}");
        assert!(to > from + 0.5, "the new file plays: {from} {to}");
        eprintln!("macos_player: file checks passed");
    }

    /// A wallpaper that plays in a desktop surface of its own.
    struct Playing {
        engine: Arc<dyn Engine>,
        // Before the surface: the player ends before the view it draws into.
        pump: Box<dyn SurfacePump>,
        surface: DesktopSurface,
    }

    impl Playing {
        fn start(monitor: &MonitorInfo, file: &str, settings: PlaybackSettings) -> Self {
            Self::start_file(monitor, &video(file), settings)
        }

        fn start_file(monitor: &MonitorInfo, video: &path::Path, settings: PlaybackSettings) -> Self {
            let surface = DesktopSurface::attach(monitor.rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));
            let event_loop = event_loop();
            let hooks = SurfaceHooks {
                proxy: event_loop.proxy(),
                timers: event_loop.timers(),
                on_playing: Arc::new(|| {}),
                on_data_wanted: Arc::new(|_| {}),
            };
            drop(event_loop);
            let started = engine::start(surface.native_handle(), &assignment(video, settings), hooks)
                .unwrap_or_else(|error| panic!("cannot start the engine for {}: {error}", video.display()));
            Self {
                engine: started.engine,
                pump: started.pump.expect("the engine has a pump"),
                surface,
            }
        }

        /// Runs the loop until `look` answers `true`; its answer and what it saw last, after at most [`LIMIT`].
        fn until(&mut self, what: &str, mut look: impl FnMut(&Self) -> (bool, String)) -> (bool, String) {
            let running = event_loop();
            let timers = running.timers();
            timers.set(TICK, 20);
            // Starts the player's timer again: a loop that ran before ended it.
            self.pump.on_wake();
            let since = Instant::now();
            let mut answer = (false, String::new());
            let end = running.run(|event| match event {
                LoopEvent::Wake => {
                    self.pump.on_wake();
                    Flow::Continue
                }
                LoopEvent::Timer(TICK) => {
                    answer = autoreleasepool(|_| look(self));
                    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = format!("{what}: {}", answer.1);
                    if answer.0 || since.elapsed() > LIMIT {
                        timers.kill(TICK);
                        Flow::Exit
                    } else {
                        Flow::Continue
                    }
                }
                LoopEvent::Timer(id) => {
                    self.pump.on_timer(id);
                    Flow::Continue
                }
                _ => Flow::Continue,
            });
            assert_eq!(end, LoopEnd::Quit);
            answer
        }

        /// Runs the loop until `look` answers `true`, and fails when it does not within [`LIMIT`].
        fn wait(&mut self, what: &str, look: impl FnMut(&Self) -> (bool, String)) {
            let (done, seen) = self.until(what, look);
            assert!(done, "after {LIMIT:?} still no {what}: {seen}");
        }

        /// Lets the loop run for `time`.
        fn run_for(&mut self, time: Duration) {
            let since = Instant::now();
            self.wait("end of a pause of the test", |_| {
                (since.elapsed() >= time, String::new())
            });
        }

        fn wait_first_frame(&mut self) {
            let since = Instant::now();
            // Told after the wait: a panic inside the loop's callback ends the process, and the checks after this one with it.
            let mut failure = None;
            self.wait("first frame", |playing| {
                let clock = playing.engine.clock().expect("a video has a clock");
                failure = clock.start_failure();
                let started = clock.has_started();
                (started || failure.is_some(), format!("started {started}"))
            });
            assert!(failure.is_none(), "the video did not start: {failure:?}");
            eprintln!("macos_player: first frame after {} ms", since.elapsed().as_millis());
        }

        fn clock(&self) -> &dyn EngineClock {
            self.engine.clock().expect("a video has a clock")
        }

        /// The position, waited for: between two copies of a looping file there is none for a moment.
        fn position(&mut self) -> f64 {
            let mut position = None;
            self.wait("position", |playing| {
                position = playing.clock().position_s();
                (position.is_some(), format!("{position:?}"))
            });
            position.expect("the wait ended with a position")
        }

        /// Sends a pause or a resume and lets the player carry it out.
        fn pause(&mut self, paused: bool, level: PauseLevel) {
            self.engine.set_paused(paused, level).expect("a pause or a resume");
            self.pump.on_wake();
        }

        /// Waits until the 6 s file is over, and checks that its next pass was counted once and plays on.
        fn wraps_once(&mut self, after: &str) {
            let before = self.clock().loop_gen();
            self.wait(&format!("the wrap after {after}"), |playing| {
                let (position, loops) = (playing.clock().position_s(), playing.clock().loop_gen());
                (
                    loops > before && position.is_some_and(|position| position < 3.0),
                    format!("loop_gen {loops}, position {position:?}"),
                )
            });
            let from = self.position();
            self.run_for(Duration::from_millis(500));
            let (to, loops) = (self.position(), self.clock().loop_gen());
            eprintln!("macos_player: the wrap after {after}: {from:.3} to {to:.3}, loop_gen {before} to {loops}");
            assert!(to > from && loops == before + 1, "one wrap after {after}");
        }

        /// Jumps to `position` and lets the player carry it out.
        fn jump(&mut self, position: f64) {
            self.clock().seek_exact(position).expect("a seek");
            self.pump.on_wake();
        }

        /// Checks that the window server shows a picture for the surface: a black desktop is what no clock tells. One that
        /// is black gets [`BLACK_LIMIT`], the time a file needs that is loaded again, and each look at it says what the
        /// player holds meanwhile.
        fn shows_picture(&mut self, what: &str) {
            // A first frame that is ready is not yet on the screen.
            self.run_for(Duration::from_millis(300));
            let since = Instant::now();
            let share = loop {
                let looked = since.elapsed();
                let share = self
                    .surface
                    .hold_frame()
                    .unwrap_or_else(|error| panic!("no picture of the surface for {what}: {error}"));
                self.surface.release_frame();
                eprintln!(
                    "macos_player: {what}: {share:.3} of the surface is not black (after {} ms, {})",
                    looked.as_millis(),
                    self.held_by_the_player()
                );
                if share > 0.5 || looked > BLACK_LIMIT {
                    break share;
                }
                self.run_for(Duration::from_millis(100));
            };
            assert!(share > 0.5, "the desktop is black at {what}: {share}");
        }

        /// What the video layer and its queue say now.
        fn held_by_the_player(&self) -> String {
            let layer = self.video_layer();
            let mtm = MainThreadMarker::new().expect("the test runs on the main thread");
            // SAFETY: on the main thread, where the layer and its player live.
            unsafe {
                let ready = layer.isReadyForDisplay();
                let Some(queue) = layer
                    .player(mtm)
                    .and_then(|player| player.downcast::<AVQueuePlayer>().ok())
                else {
                    return format!("ready for display {ready}, no player");
                };
                format!(
                    "ready for display {ready}, {} items, a current one {}, action {}, rate {}, position {:?}",
                    queue.items().count(),
                    queue.currentItem().is_some(),
                    queue.actionAtItemEnd().0,
                    queue.rate(),
                    self.clock().position_s()
                )
            }
        }

        /// Lets the loop run and checks that the position does not move; where it stands.
        fn stands_still(&mut self, what: &str) -> f64 {
            self.run_for(Duration::from_millis(400));
            let from = self.position();
            self.run_for(Duration::from_secs(1));
            let to = self.position();
            eprintln!("macos_player: {what}: paused at {from:.3}, a second later {to:.3}");
            assert!((to - from).abs() < 0.02, "a pause holds the frame: {from} {to}");
            to
        }

        /// How many seconds of the file play in a second, over two of them.
        fn rate(&mut self) -> f64 {
            let duration = self.clock().duration_s().expect("a length");
            let (from, since) = (self.position(), Instant::now());
            self.run_for(Duration::from_secs(2));
            let (to, elapsed) = (self.position(), since.elapsed().as_secs_f64());
            (to - from).rem_euclid(duration) / elapsed
        }

        /// Waits until the position stands at the end of the file, half a second long.
        fn wait_at_end(&mut self, what: &str) {
            let mut since = None;
            self.wait(what, |playing| {
                let (position, duration) = (playing.clock().position_s(), playing.clock().duration_s());
                let at_end = position
                    .zip(duration)
                    .is_some_and(|(position, duration)| position > duration - 0.1);
                if at_end {
                    since.get_or_insert_with(Instant::now);
                } else {
                    since = None;
                }
                let held = since.is_some_and(|since: Instant| since.elapsed() > Duration::from_millis(500));
                (held, format!("position {position:?} of {duration:?}"))
            });
        }

        /// Moves the surface, as the renderer does, and tells the player.
        fn move_to(&mut self, rect: RectPx) {
            self.surface
                .set_rect(rect)
                .unwrap_or_else(|error| panic!("cannot move the surface to {rect:?}: {error}"));
            self.pump.set_rect([rect.left, rect.top, rect.right, rect.bottom]);
        }

        fn view(&self) -> Retained<NSView> {
            let address = usize::try_from(self.surface.native_handle()).expect("a pointer fits");
            let view = ptr::with_exposed_provenance_mut::<NSView>(address);
            // SAFETY: the handle is the exposed address of the view the live surface owns, and this is the main thread.
            unsafe { Retained::retain(view) }.expect("the surface has a view")
        }

        /// The video layer the player put into the view.
        fn video_layer(&self) -> Retained<AVPlayerLayer> {
            let host = self.view().layer().expect("the view has a layer");
            // SAFETY: on the main thread, where nothing else changes the layers meanwhile.
            let layers = unsafe { host.sublayers() }.expect("the host layer has a layer");
            let layer = layers.firstObject().expect("the host layer has a layer");
            layer.downcast::<AVPlayerLayer>().expect("an AVPlayerLayer")
        }

        /// Waits until the video layer has the rectangle `stretch` gives one of `pictures` in this view.
        /// The layer that clips it has the size of the view.
        fn wait_for_fit(&mut self, file: &str, stretch: Stretch, pictures: &[(u32, u32)]) {
            let what = format!("{file} {stretch:?} rectangle");
            let mut measured = String::new();
            self.wait(&what, |playing| {
                let view = playing.view();
                let size = view.bounds().size;
                let scale = view.convertRectToBacking(view.bounds()).size.width / size.width;
                let host = view.layer().expect("the view has a layer").bounds().size;
                let layer = playing.video_layer();
                let frame = layer.frame();
                // SAFETY: on the main thread.
                let drawn = unsafe { layer.videoRect() };
                let got = [
                    frame.origin.x,
                    frame.origin.y,
                    frame.origin.x + frame.size.width,
                    frame.origin.y + frame.size.height,
                ];
                let wanted: Vec<[f64; 4]> = pictures
                    .iter()
                    .map(|picture| {
                        let [left, top, right, bottom] =
                            layer_rect(stretch, *picture, (size.width, size.height), scale).map(f64::from);
                        [left, size.height - bottom, right, size.height - top]
                    })
                    .collect();
                let fits = wanted
                    .iter()
                    .any(|want| got.iter().zip(want).all(|(got, want)| (got - want).abs() < 0.5));
                // The picture fills its layer: the layer's own rule adds no bars.
                let filled = (drawn.size.width - frame.size.width).abs() < 1.5
                    && (drawn.size.height - frame.size.height).abs() < 1.5;
                let clips = (host.width - size.width).abs() < 0.5 && (host.height - size.height).abs() < 0.5;
                measured = format!(
                    "view {}x{} at {scale}, host layer {}x{}, layer {got:?}, video {}x{}, wanted {wanted:?}",
                    size.width, size.height, host.width, host.height, drawn.size.width, drawn.size.height
                );
                (fits && filled && clips, measured.clone())
            });
            eprintln!("macos_player: {what}: {measured}");
        }
    }

    /// The loop of the main thread, for one wait (a loop runs once).
    fn event_loop() -> EventLoop {
        EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"))
    }

    fn workspace_target() -> PathBuf {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dir = root
            .ancestors()
            .nth(2)
            .expect("the crate sits two folders below the workspace root")
            .join("target");
        path::absolute(dir).expect("the target folder has a path")
    }

    /// A video of `MakeVideo.swift` in `target/macos-video`.
    fn video(name: &str) -> PathBuf {
        let file = workspace_target().join("macos-video").join(name);
        assert!(
            file.is_file(),
            "no video at {}: swift xtask/data/macos-fixtures/MakeVideo.swift target/macos-video writes it",
            file.display()
        );
        file
    }

    /// The job of a Video theme whose file is `video`.
    fn assignment(video: &path::Path, settings: PlaybackSettings) -> Assignment {
        Assignment {
            slot: 0,
            monitor: "test".to_owned(),
            rect: [0, 0, 1, 1],
            source: video.to_string_lossy().into_owned(),
            settings,
            kind: WallpaperType::Video,
            engine: EngineType::NebulaLive,
            theme_dir: video.parent().expect("a folder").to_string_lossy().into_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Ephemeral,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: None,
        }
    }
}

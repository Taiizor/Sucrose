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
        path::{self, PathBuf},
        process, ptr,
        sync::{Arc, Mutex, PoisonError},
        thread,
        time::{Duration, Instant},
    };

    use objc2::rc::{Retained, autoreleasepool};
    use objc2_app_kit::NSView;
    use objc2_av_foundation::AVPlayerLayer;
    use sucrose_core::{
        settings::{EngineType, Stretch},
        theme::WallpaperType,
    };
    use sucrose_engine::{
        Engine,
        engine::{SurfaceHooks, SurfacePump},
        fit::layer_rect,
    };
    use sucrose_engine_avf::engine;
    use sucrose_engine_web::profile::ProfileKind;
    use sucrose_ipc::protocol::{Assignment, InputSettings, PlaybackSettings, WebOptions};
    use sucrose_platform::{DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, MonitorInfo};

    /// A run that never ends fails instead of hanging. Three such programs share the time of one CI step.
    const WATCHDOG: Duration = Duration::from_secs(300);
    /// How long one wait may take: the player gives a file 8 s to its first picture, and the hosted images are slow.
    const LIMIT: Duration = Duration::from_secs(20);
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

        play_checks(&displays);
        fit_checks(&displays);
    }

    /// The tone video plays, and its clock runs as time does.
    fn play_checks(displays: &[&MonitorInfo]) {
        for monitor in displays {
            let mut playing = Playing::start(monitor, "tone.mp4", PlaybackSettings::default());
            playing.wait_first_frame();
            assert_eq!(playing.engine.name(), "AVFoundation");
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
            ("odd.mp4", &[(853, 479), (852, 478), (854, 480)]),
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

    /// A wallpaper that plays in a desktop surface of its own.
    struct Playing {
        engine: Arc<dyn Engine>,
        // Before the surface: the player ends before the view it draws into.
        pump: Box<dyn SurfacePump>,
        surface: DesktopSurface,
    }

    impl Playing {
        fn start(monitor: &MonitorInfo, file: &str, settings: PlaybackSettings) -> Self {
            let surface = DesktopSurface::attach(monitor.rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));
            let event_loop = event_loop();
            let hooks = SurfaceHooks {
                proxy: event_loop.proxy(),
                timers: event_loop.timers(),
                on_playing: Arc::new(|| {}),
                on_data_wanted: Arc::new(|_| {}),
            };
            drop(event_loop);
            let video = video(file);
            let started = engine::start(surface.native_handle(), &assignment(&video, settings), hooks)
                .unwrap_or_else(|error| panic!("cannot start the engine for {file}: {error}"));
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
            self.wait("first frame", |playing| {
                let clock = playing.engine.clock().expect("a video has a clock");
                if let Some(failure) = clock.start_failure() {
                    panic!("the video did not start: {failure}");
                }
                (clock.has_started(), format!("started {}", clock.has_started()))
            });
            eprintln!("macos_player: first frame after {} ms", since.elapsed().as_millis());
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
        fn wait_for_fit(&mut self, file: &str, stretch: Stretch, pictures: &[(u32, u32)]) {
            let what = format!("{file} {stretch:?} rectangle");
            let mut measured = String::new();
            self.wait(&what, |playing| {
                let view = playing.view();
                let size = view.bounds().size;
                let scale = view.convertRectToBacking(view.bounds()).size.width / size.width;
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
                measured = format!(
                    "view {}x{} at {scale}, layer {got:?}, video {}x{}, wanted {wanted:?}",
                    size.width, size.height, drawn.size.width, drawn.size.height
                );
                (fits && filled, measured.clone())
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

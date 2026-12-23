//! The mpv player drawing into a desktop surface through libmpv's render API. The player must be opened on the process
//! main thread, which the default harness never gives a test, so this binary has its own `main` (`harness = false`). It
//! runs only on a Mac and only with `--ignored`: it needs `cargo xtask fetch-engines --engine libmpv` and the tone
//! video, and it puts a window on the desktop.

#[cfg(not(target_os = "macos"))]
#[allow(clippy::print_stderr, reason = "the run has to show that it skipped")]
fn main() {
    eprintln!("macos_render: skipped, macOS only");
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
        env, fs,
        path::{self, PathBuf},
        process, ptr,
        sync::Arc,
        thread,
        time::{Duration, Instant},
    };

    use objc2_app_kit::NSView;
    use sucrose_engine_mpv::{
        config::{embedding_options, generated_options, shader_cache_options},
        loader,
        player::{OpenOptions, Player},
    };
    use sucrose_ipc::protocol::PlaybackSettings;
    use sucrose_platform::{DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, RectPx};

    /// A run that never ends fails instead of hanging. Longer than both waits of [`LIMIT`].
    const WATCHDOG: Duration = Duration::from_secs(180);
    /// How long the first frames may take, and then the first frame at the new size. Wide: the software renderer of a
    /// loaded runner drew 9 frames in 15 s (CI run 51370611473, macOS 26 on Intel). A run that works goes on as soon as
    /// the frames are there.
    const LIMIT: Duration = Duration::from_secs(60);
    /// The frames that show that playback runs.
    const FRAMES: u64 = 10;
    /// The timer that looks at the player.
    const TICK: u32 = 1;

    pub(super) fn run() {
        if !env::args().any(|argument| argument == "--ignored") {
            eprintln!(
                "macos_render: skipped, needs cargo xtask fetch-engines --engine libmpv, the tone fixture and --ignored"
            );
            return;
        }
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("macos_render: timed out");
            process::exit(1);
        });
        // The lines of the player and of libmpv are what a failure on a runner is read from.
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .init();

        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let monitors = sucrose_platform::current().monitors();
        let primary = monitors
            .iter()
            .find(|monitor| monitor.primary)
            .unwrap_or_else(|| panic!("no primary monitor in {monitors:?}"));
        let surface = DesktopSurface::attach(primary.rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));

        // By absolute path: a test binary has no `mpv` folder next to it, where the app looks.
        let library = target_dir().join("debug").join("mpv").join(loader::LIBRARY_NAMES[0]);
        let mpv = Arc::new(loader::load(&library).unwrap_or_else(|error| {
            panic!(
                "cannot load {}: {error} (cargo xtask fetch-engines --engine libmpv places it)",
                library.display()
            )
        }));
        let video = tone_video();
        let scratch = Scratch::new();
        // The options the engine gives a follower: the generated ones loop the short file and ask for hardware
        // decoding, which has to fall back by itself where there is none.
        let generated = generated_options(&PlaybackSettings::default(), &scratch.0);
        let mut embedding = embedding_options();
        embedding.extend(shader_cache_options(&scratch.0));
        embedding.push(("aid", "no".to_owned()));
        let options = OpenOptions {
            embedding: &embedding,
            generated: &generated,
            user_config: None,
        };
        let source = video.to_str().expect("the fixture path is UTF-8");
        let player = Player::open_source_for_tests(mpv, Some(surface.native_handle()), source, &options)
            .unwrap_or_else(|error| panic!("cannot open the player: {error}"));

        let start = backing_size(&surface);
        let target = if primary.work == primary.rect {
            smaller(primary.rect)
        } else {
            primary.work
        };
        let timers = event_loop.timers();
        timers.set(TICK, 100);
        // Once the surface has moved: the size it then has, and the frames drawn until then.
        let mut moved = None;
        let mut since = Instant::now();
        let mut failure = None;
        let end = event_loop.run(|event| {
            if !matches!(event, LoopEvent::Timer(TICK)) {
                return Flow::Continue;
            }
            let frames = player.rendered_frames();
            let size = player.rendered_size();
            match moved {
                None if frames >= FRAMES => {
                    if size != start {
                        failure = Some(format!("frames of {size:?} for a view of {start:?}"));
                    } else if let Err(error) = surface.set_rect(target) {
                        failure = Some(format!("cannot move the surface to {target:?}: {error}"));
                    } else {
                        let resized = backing_size(&surface);
                        if resized == start {
                            failure = Some(format!("the view still has {start:?} at {target:?}"));
                        }
                        moved = Some((resized, frames));
                        since = Instant::now();
                    }
                }
                Some((resized, before)) if size == resized && frames > before => {
                    timers.kill(TICK);
                    return Flow::Exit;
                }
                _ => {}
            }
            if failure.is_none() && since.elapsed() > LIMIT {
                failure = Some(format!(
                    "after {LIMIT:?}: {frames} frames, the last of {size:?}; start {start:?}, moved {moved:?}"
                ));
            }
            if failure.is_some() {
                timers.kill(TICK);
                Flow::Exit
            } else {
                Flow::Continue
            }
        });
        if let Some(failure) = failure {
            panic!(
                "{failure}; start failure {:?}, time-pos {:?}, current-vo {:?}, hwdec-current {:?}",
                player.start_failure(),
                player.time_pos(),
                player.get_property_string("current-vo"),
                player.get_property_string("hwdec-current"),
            );
        }
        assert_eq!(end, LoopEnd::Quit);

        let frames = player.rendered_frames();
        let (width, height) = player.rendered_size();
        // The player first, it draws into the surface's view; that both end is part of the check.
        drop(player);
        drop(surface);
        eprintln!("macos_render: render checks passed frames={frames} size={width}x{height}");
    }

    /// The size of the surface's view in backing pixels.
    fn backing_size(surface: &DesktopSurface) -> (u32, u32) {
        let address = usize::try_from(surface.native_handle()).expect("a pointer fits");
        // SAFETY: the handle is the exposed address of the view the live surface owns, and this is the main
        // thread.
        let view = unsafe { &*ptr::with_exposed_provenance::<NSView>(address) };
        let size = view.convertRectToBacking(view.bounds()).size;
        // A float cast saturates, and view sizes are far inside the range of u32.
        (size.width.round() as u32, size.height.round() as u32)
    }

    /// `rect` with 100 pixels taken off every side.
    fn smaller(rect: RectPx) -> RectPx {
        RectPx {
            left: rect.left + 100,
            top: rect.top + 100,
            right: rect.right - 100,
            bottom: rect.bottom - 100,
        }
    }

    fn target_dir() -> PathBuf {
        let dir = env::var_os("CARGO_TARGET_DIR").map_or_else(
            || {
                let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
                root.ancestors()
                    .nth(2)
                    .expect("the crate sits two folders below the workspace root")
                    .join("target")
            },
            PathBuf::from,
        );
        path::absolute(dir).expect("the target folder has a path")
    }

    /// The tone video fixture (5 s): `SUCROSE_TEST_TONE_VIDEO` when set, else the one synth-library writes.
    fn tone_video() -> PathBuf {
        let file = env::var_os("SUCROSE_TEST_TONE_VIDEO").map_or_else(
            || target_dir().join("tone-video/Library/tone-video/tone.avi"),
            PathBuf::from,
        );
        assert!(
            file.is_file(),
            "no tone video at {}: cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures \
             --select tone-video --force writes it",
            file.display()
        );
        path::absolute(file).expect("the fixture has a path")
    }

    /// A folder of this process for the shader cache, removed when the run ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = env::temp_dir().join(format!("sucrose-macos-render-{}", process::id()));
            fs::create_dir_all(&dir).expect("the temporary folder can be written");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

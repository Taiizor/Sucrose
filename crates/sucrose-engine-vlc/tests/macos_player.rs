//! The libVLC player drawing into a desktop surface on macOS. The player must be opened on the process main thread, which
//! the default harness never gives a test, so this binary has its own `main` (`harness = false`). It runs only on a Mac
//! and only with `--ignored`: it needs `cargo xtask fetch-engines --engine libvlc` and the two tone videos, and it puts a
//! window on the desktop.
//!
//! libVLC 3.0.24 draws only with accelerated OpenGL, which GitHub's hosted Macs do not have (06-PROBE.md,
//! `c_vlc_draws`). The program therefore starts itself twice: as the Mac is, where the player has to say that it cannot
//! draw (or draws, on a Mac that can), and with a library of test code inserted that asks for Apple's software renderer
//! when the accelerated format is refused (`xtask/data/macos-probe/RoundCSoftGl.c`), where the pictures are checked. No
//! product code knows of that library.

#[cfg(not(target_os = "macos"))]
#[allow(clippy::print_stderr, reason = "the run has to show that it skipped")]
fn main() {
    eprintln!("vlc_player: skipped, macOS only");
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
        io::{BufRead, BufReader},
        path::{self, Path, PathBuf},
        process::{self, Command, Stdio},
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    use objc2_core_foundation::{CFRunLoop, CFRunLoopRunResult, kCFRunLoopDefaultMode};
    use sucrose_engine_vlc::{loader, player::Player};
    use sucrose_ipc::protocol::PlaybackSettings;
    use sucrose_platform::{DesktopSurface, EventLoop};

    /// A run that never ends fails instead of hanging; the two runs it starts end earlier by themselves.
    const WATCHDOG: Duration = Duration::from_secs(300);
    const BARE_WATCHDOG: Duration = Duration::from_secs(90);
    const DRAWN_WATCHDOG: Duration = Duration::from_secs(180);
    /// How long a first picture may take. Wide: the software renderer of a loaded runner is slow.
    const PICTURE_LIMIT: Duration = Duration::from_secs(30);
    /// How long ending a player may take.
    const END_LIMIT: Duration = Duration::from_secs(5);
    /// Which of the two runs a started program is.
    const PHASE: &str = "SUCROSE_VLC_PLAYER_PHASE";

    pub(super) fn run() {
        if !env::args().any(|argument| argument == "--ignored") {
            eprintln!(
                "vlc_player: skipped, needs cargo xtask fetch-engines --engine libvlc, the tone videos and --ignored"
            );
            return;
        }
        match env::var(PHASE).as_deref() {
            Ok("bare") => bare(),
            Ok("drawn") => drawn(),
            _ => start_both(),
        }
    }

    /// Ends the process with exit code 1 when it still runs after `limit`.
    fn watchdog(limit: Duration) {
        thread::spawn(move || {
            thread::sleep(limit);
            eprintln!("vlc_player: timed out");
            process::exit(1);
        });
    }

    /// Starts this program again for each of the two runs and fails when one of them fails.
    fn start_both() {
        watchdog(WATCHDOG);
        // Missing files are named once, before anything starts.
        let _ = (library(), tone_mp4(), tone_avi());
        let program = env::current_exe().unwrap_or_else(|error| panic!("where this program is: {error}"));

        let bare = Command::new(&program)
            .arg("--ignored")
            .env(PHASE, "bare")
            .status()
            .unwrap_or_else(|error| panic!("cannot start the run without the software renderer: {error}"));
        assert!(bare.success(), "vlc_player: the run as this Mac is failed: {bare}");

        let scratch = Scratch::new();
        let software = scratch.0.join("soft-gl.dylib");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/data/macos-probe/RoundCSoftGl.c");
        let compiled = Command::new("clang")
            .args(["-dynamiclib", "-framework", "OpenGL", "-o"])
            .arg(&software)
            .arg(&source)
            .status()
            .unwrap_or_else(|error| panic!("cannot run clang: {error}"));
        assert!(
            compiled.success(),
            "vlc_player: clang cannot build {}",
            source.display()
        );

        let mut drawn = Command::new(&program)
            .arg("--ignored")
            .env(PHASE, "drawn")
            .env("DYLD_INSERT_LIBRARIES", &software)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("cannot start the run with the software renderer: {error}"));
        let mut asked = false;
        if let Some(stderr) = drawn.stderr.take() {
            for line in BufReader::new(stderr).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line);
                asked |= line.starts_with("soft-gl:");
                eprintln!("{line}");
            }
        }
        let status = drawn
            .wait()
            .unwrap_or_else(|error| panic!("the run cannot be waited for: {error}"));
        let renderer = if asked {
            "Apple's software renderer, asked for by the library this test inserts"
        } else {
            "this Mac's accelerated renderer"
        };
        eprintln!("vlc_player: the pictures were drawn by {renderer}");
        assert!(status.success(), "vlc_player: the run that draws failed: {status}");
    }

    /// What one run needs: the loop of the main thread and a surface on the primary monitor.
    struct Stage {
        surface: DesktopSurface,
        size: (u32, u32),
        library: PathBuf,
        _event_loop: EventLoop,
    }

    impl Stage {
        fn new(limit: Duration) -> Self {
            let library = library();
            // First, while this program has one thread.
            loader::set_plugin_folder(&library);
            watchdog(limit);
            // The lines of the player are what a failure on a runner is read from.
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
            let side = |length: i32| u32::try_from(length).unwrap_or(0);
            Self {
                surface,
                size: (
                    side(primary.rect.right - primary.rect.left),
                    side(primary.rect.bottom - primary.rect.top),
                ),
                library,
                _event_loop: event_loop,
            }
        }

        /// A player of `source` in the surface, opened on this thread as the renderer does, with a clock thread.
        fn open(&self, source: &Path) -> Playing {
            let vlc = loader::load(&self.library).unwrap_or_else(|error| {
                panic!(
                    "cannot load {}: {error} (cargo xtask fetch-engines --engine libvlc places it)",
                    self.library.display()
                )
            });
            let settings = PlaybackSettings {
                looping: true,
                volume: 100,
                ..PlaybackSettings::default()
            };
            let source = source.to_str().expect("the fixture path is UTF-8");
            let opened = Instant::now();
            let player = Player::open(
                vlc,
                Some(self.surface.native_handle()),
                source,
                &settings,
                self.size,
                &[],
            )
            .unwrap_or_else(|error| panic!("cannot open the player: {error}"));
            let player = Arc::new(player);
            let stop = Arc::new(AtomicBool::new(false));
            let clock = {
                let player = Arc::clone(&player);
                let stop = Arc::clone(&stop);
                thread::spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        player.wait_event(Duration::from_millis(50));
                    }
                })
            };
            Playing {
                player,
                stop,
                clock,
                opened,
            }
        }
    }

    /// A player and the thread that waits for its events.
    struct Playing {
        player: Arc<Player>,
        stop: Arc<AtomicBool>,
        clock: thread::JoinHandle<()>,
        opened: Instant,
    }

    impl Playing {
        /// Waits for the first picture and returns how long it took.
        fn first_picture(&self) -> Duration {
            assert!(
                wait_until(PICTURE_LIMIT, || self.player.has_started()),
                "no picture within {PICTURE_LIMIT:?}; start failure {:?}",
                self.player.start_failure()
            );
            self.opened.elapsed()
        }

        /// Drops the player on this, the main thread, as the renderer does, and returns how long that took.
        fn end(self) -> Duration {
            self.stop.store(true, Ordering::SeqCst);
            while !self.clock.is_finished() {
                turn(Duration::from_millis(10));
            }
            self.clock.join().expect("the clock thread");
            let player = Arc::into_inner(self.player).expect("the last handle of the player");
            let started = Instant::now();
            drop(player);
            started.elapsed()
        }
    }

    /// Runs the main run loop, which libVLC's video output needs, for `time`.
    fn turn(time: Duration) {
        let started = Instant::now();
        while started.elapsed() < time {
            // SAFETY: a constant of CoreFoundation, set before any code of the process runs and never written again.
            let mode = unsafe { kCFRunLoopDefaultMode };
            if CFRunLoop::run_in_mode(mode, 0.01, false) == CFRunLoopRunResult::Finished {
                thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// Turns the run loop until `done` is true, at most for `limit`.
    fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
        let started = Instant::now();
        loop {
            if done() {
                return true;
            }
            if started.elapsed() > limit {
                return false;
            }
            turn(Duration::from_millis(50));
        }
    }

    /// Carries out `call` on another thread while the main run loop turns: a command of the player can wait for its video
    /// output, which waits for the main thread. The renderer's commands come from other threads too.
    fn off_main<T: Send>(call: impl FnOnce() -> T + Send) -> T {
        thread::scope(|scope| {
            let running = scope.spawn(call);
            while !running.is_finished() {
                turn(Duration::from_millis(10));
            }
            running.join().expect("the command thread")
        })
    }

    fn ends_in_time(playing: Playing, when: &str) {
        let took = playing.end();
        eprintln!("vlc_player: ended {when} in {} ms", took.as_millis());
        assert!(took < END_LIMIT, "ending {when} took {took:?}");
    }

    /// The Mac as it is: the player draws, or says that it cannot, and ends either way.
    fn bare() {
        let stage = Stage::new(BARE_WATCHDOG);
        let video = tone_mp4();

        let playing = stage.open(&video);
        let player = &playing.player;
        assert!(
            wait_until(PICTURE_LIMIT, || player.has_started()
                || player.start_failure().is_some()),
            "neither a picture nor a start failure within {PICTURE_LIMIT:?}"
        );
        let after = playing.opened.elapsed().as_millis();
        match player.start_failure() {
            Some(failure) => {
                eprintln!("vlc_player: as this Mac is, a start failure after {after} ms: {failure}");
                assert!(failure.contains("video output"), "{failure}");
            }
            None => eprintln!("vlc_player: this Mac draws by itself, first picture after {after} ms"),
        }
        ends_in_time(playing, "a player as this Mac is");
        ends_in_time(stage.open(&video), "right after the start, as this Mac is");
        eprintln!("vlc_player: no video output checks passed");
    }

    /// With a renderer that draws: both videos play and end.
    fn drawn() {
        let stage = Stage::new(DRAWN_WATCHDOG);

        for (video, two_colours) in [(tone_mp4(), true), (tone_avi(), false)] {
            let name = video.file_name().expect("a file").to_string_lossy().into_owned();
            let playing = stage.open(&video);
            let first = playing.first_picture();
            eprintln!("vlc_player: {name} first picture after {} ms", first.as_millis());
            let player = Arc::clone(&playing.player);

            // The picture is in the surface's own window: the copy the Heavy pause takes of it holds it.
            let mut fraction = 0.0;
            let held = wait_until(Duration::from_secs(10), || {
                fraction = stage
                    .surface
                    .hold_frame()
                    .unwrap_or_else(|error| panic!("the surface cannot be copied: {error}"));
                stage.surface.holds_frame()
            });
            stage.surface.release_frame();
            eprintln!("vlc_player: {name} surface copy held={held} fraction={fraction}");
            assert!(
                held || !two_colours,
                "{name}: nothing is seen in the surface ({fraction})"
            );

            // The clock runs.
            let before = player.position_s().expect("a position after the first picture");
            turn(Duration::from_secs(1));
            let after = player.position_s().expect("a position");
            let length = player.duration_s().expect("a length");
            eprintln!("vlc_player: {name} clock {before:.3} s then {after:.3} s of {length:.3} s");
            assert!(
                after != before && length > 4.0,
                "the clock stands: {before} {after} {length}"
            );

            // The volume reads back.
            off_main(|| {
                player.set_audio(true).expect("the sound goes on");
                player.set_volume(50).expect("a volume");
            });
            assert!(
                wait_until(Duration::from_secs(5), || player.volume() == 50),
                "{name}: volume {} after 50",
                player.volume()
            );
            eprintln!("vlc_player: {name} volume read back {}", player.volume());
            drop(player);
            ends_in_time(playing, &format!("while {name} plays"));
        }

        ends_in_time(stage.open(&tone_mp4()), "right after the start");
        eprintln!("vlc_player: play checks passed");
        eprintln!("vlc_player: end checks passed");
    }

    fn target_dir() -> PathBuf {
        let dir = env::var_os("CARGO_TARGET_DIR").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        path::absolute(dir).expect("the target folder has a path")
    }

    /// The library by absolute path: a test binary has no `vlc` folder next to it, where the app looks.
    fn library() -> PathBuf {
        let file = target_dir().join("debug").join("vlc").join(loader::LIBRARY_NAMES[0]);
        assert!(
            file.is_file(),
            "no libVLC at {}: cargo xtask fetch-engines --engine libvlc places it",
            file.display()
        );
        file
    }

    fn video(relative: &str, command: &str) -> PathBuf {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        assert!(file.is_file(), "no video at {}: {command} writes it", file.display());
        fs::canonicalize(&file).expect("the video has a path")
    }

    fn tone_mp4() -> PathBuf {
        video(
            "../../target/macos-video/tone.mp4",
            "swift xtask/data/macos-fixtures/MakeVideo.swift target/macos-video",
        )
    }

    fn tone_avi() -> PathBuf {
        video(
            "../../target/tone-video/Library/tone-video/tone.avi",
            "cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force",
        )
    }

    /// A folder of this process for the built library, removed when the run ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = env::temp_dir().join(format!("sucrose-vlc-player-{}", process::id()));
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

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
        panic::{self, AssertUnwindSafe},
        path::{self, Path, PathBuf},
        process::{self, Command, Stdio},
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    use objc2_core_foundation::{CFRunLoop, CFRunLoopRunResult, kCFRunLoopDefaultMode};
    use sucrose_core::settings::Stretch;
    use sucrose_engine_vlc::{
        loader,
        player::{Player, STOP_LIMIT, stops_at_work},
        properties::Adjust,
    };
    use sucrose_ipc::protocol::PlaybackSettings;
    use sucrose_platform::{DesktopSurface, EventLoop};

    /// A run that never ends fails instead of hanging; the two runs it starts end earlier by themselves.
    const WATCHDOG: Duration = Duration::from_secs(720);
    const BARE_WATCHDOG: Duration = Duration::from_secs(180);
    const DRAWN_WATCHDOG: Duration = Duration::from_secs(480);
    /// How long a first picture may take. Wide: the software renderer of a loaded runner is slow.
    const PICTURE_LIMIT: Duration = Duration::from_secs(30);
    /// How long ending a player may take: it goes on without libVLC after [`STOP_LIMIT`].
    const END_LIMIT: Duration = STOP_LIMIT.saturating_add(Duration::from_secs(2));
    /// How long libVLC itself may take to stop. Wide: a stop right after a start waits until the start is through, which
    /// took more than [`STOP_LIMIT`] on an Intel image (run 51793481297).
    const LIBVLC_STOP_LIMIT: Duration = Duration::from_secs(40);
    /// How long the rest of a pass may take. Wide: libVLC ends a pass once every picture of it was drawn, and it is told not
    /// to leave late ones out, so with the software renderer a pass lasts as long as drawing its pictures. The 6 s of the
    /// video took more than 12 s on the arm64 image (run 51807564604).
    const PASS_LIMIT: Duration = Duration::from_secs(60);
    /// How long a change of the sound or the picture may take to be seen.
    const CHANGE_LIMIT: Duration = Duration::from_secs(10);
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
                asked |= line.contains("soft-gl:");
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
        // Both, so that a failure of the first run hides nothing of the second.
        assert!(
            bare.success() && status.success(),
            "vlc_player: the run as this Mac is: {bare}, the run that draws: {status}"
        );
    }

    /// Groups of checks that all run: a failed one says so and is held against the run at its end, so that one run shows
    /// everything that is wrong. Each group has a player of its own.
    #[derive(Default)]
    struct Checks {
        failed: Vec<&'static str>,
    }

    impl Checks {
        /// Runs `check`; whether it passed.
        fn run(&mut self, name: &'static str, check: impl FnOnce()) -> bool {
            let started = Instant::now();
            let passed = panic::catch_unwind(AssertUnwindSafe(check)).is_ok();
            let outcome = if passed { "passed" } else { "FAILED" };
            eprintln!(
                "vlc_player: group {name} {outcome} after {} ms",
                started.elapsed().as_millis()
            );
            if !passed {
                self.failed.push(name);
                // What the group left behind stops on another thread, which needs this one's run loop.
                turn(Duration::from_secs(5));
            }
            passed
        }

        fn end(self) {
            assert!(self.failed.is_empty(), "failed: {}", self.failed.join(", "));
        }
    }

    /// What one run needs: the loop of the main thread and a surface on the primary monitor.
    struct Stage {
        surface: DesktopSurface,
        /// The size of the monitor's rectangle, which the renderer gives the player.
        size: (u32, u32),
        /// The size of the surface in the pixels of its own display. The rectangles count in those of the display with the
        /// largest scale, so beside a 2x display one at 1x is half as large as its rectangle says.
        pixels: (f64, f64),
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
            let largest = monitors.iter().map(|monitor| monitor.dpi).max().unwrap_or(primary.dpi);
            let own = |length: i32| f64::from(length) * f64::from(primary.dpi) / f64::from(largest);
            let stage = Self {
                surface,
                size: (side(primary.rect.width()), side(primary.rect.height())),
                pixels: (own(primary.rect.width()), own(primary.rect.height())),
                library,
                _event_loop: event_loop,
            };
            eprintln!(
                "vlc_player: the surface is {:?} on a display of {} dpi, {} display(s), largest {largest} dpi: {:?} pixels",
                stage.size,
                primary.dpi,
                monitors.len(),
                stage.pixels
            );
            stage
        }

        /// A player of `source` in the surface, opened on this thread as the renderer does, with a clock thread.
        fn open(&self, source: &Path) -> Playing {
            let vlc = loader::load(&self.library).unwrap_or_else(|error| {
                panic!(
                    "cannot load {}: {error} (cargo xtask fetch-engines --engine libvlc places it)",
                    self.library.display()
                )
            });
            let settings = settings();
            let source = source.to_str().expect("the fixture path is UTF-8");
            let opened = Instant::now();
            // The library was loaded above; this makes the instance, which looks through all the plugins.
            let player = Player::open(
                vlc,
                Some(self.surface.native_handle()),
                source,
                &settings,
                self.size,
                &[],
            )
            .unwrap_or_else(|error| panic!("cannot open the player: {error}"));
            let opening = opened.elapsed();
            let player = Arc::new(player);
            Playing {
                clock: Clock::start(&player),
                player,
                opened,
                opening,
            }
        }
    }

    /// What the clock thread of the renderer asks a player for, in its order.
    const CLOCK_CALLS: [&str; 3] = ["wait_event", "position_s", "speed"];

    /// Which of [`CLOCK_CALLS`] runs now, and how long the longest of each took so far.
    #[derive(Default)]
    struct ClockCalls {
        now: AtomicUsize,
        longest_us: [AtomicU64; 3],
    }

    impl ClockCalls {
        fn time<T>(&self, which: usize, call: impl FnOnce() -> T) -> T {
            self.now.store(which, Ordering::SeqCst);
            let started = Instant::now();
            let answer = call();
            let us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
            self.longest_us[which].fetch_max(us, Ordering::SeqCst);
            answer
        }

        fn text(&self) -> String {
            let longest = CLOCK_CALLS.iter().zip(&self.longest_us);
            let longest: Vec<String> = longest
                .map(|(name, us)| format!("{name} {} us", us.load(Ordering::SeqCst)))
                .collect();
            format!("longest {}", longest.join(", "))
        }
    }

    /// Tells the clock thread to end, also when a failed check drops it: the thread has the player too.
    struct Stop(Arc<AtomicBool>);

    impl Stop {
        fn tell(&self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    impl Drop for Stop {
        fn drop(&mut self) {
            self.tell();
        }
    }

    /// The one thread that waits for a player's events, as the renderer has it.
    struct Clock {
        stop: Stop,
        calls: Arc<ClockCalls>,
        thread: thread::JoinHandle<()>,
    }

    impl Clock {
        fn start(player: &Arc<Player>) -> Self {
            let stop = Arc::new(AtomicBool::new(false));
            let calls = Arc::new(ClockCalls::default());
            let thread = {
                let (player, stop, calls) = (Arc::clone(player), Arc::clone(&stop), Arc::clone(&calls));
                thread::spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        calls.time(0, || player.wait_event(Duration::from_millis(50)));
                        calls.time(1, || player.position_s());
                        calls.time(2, || player.speed());
                    }
                })
            };
            Self {
                stop: Stop(stop),
                calls,
                thread,
            }
        }
    }

    /// A player and the thread that waits for its events.
    struct Playing {
        player: Arc<Player>,
        clock: Clock,
        opened: Instant,
        /// How long `Player::open` took.
        opening: Duration,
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
            self.clock.stop.tell();
            while !self.clock.thread.is_finished() {
                turn(Duration::from_millis(10));
            }
            self.clock.thread.join().expect("the clock thread");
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

    /// The player comes back in time, and libVLC itself ends too: one that is only slow ends while the run loop goes on
    /// turning, one that waits for something that never comes does not.
    fn ends_in_time(playing: Playing, when: &str) {
        let started = Instant::now();
        let took = playing.end();
        let stopped = wait_until(LIBVLC_STOP_LIMIT, || stops_at_work() == 0);
        eprintln!(
            "vlc_player: ended {when} in {} ms, libVLC stopped: {stopped}, {} ms after the call",
            took.as_millis(),
            started.elapsed().as_millis()
        );
        assert!(took < END_LIMIT, "ending {when} took {took:?}");
        assert!(stopped, "libVLC never stopped {when}");
    }

    /// The Mac as it is: the player draws, or says that it cannot, and ends either way.
    fn bare() {
        let stage = Stage::new(BARE_WATCHDOG);
        let mut checks = Checks::default();
        checks.run("as this Mac is", || draws_or_says_why_not(&stage));
        checks.run("an end right after the start, as this Mac is", || {
            ends_in_time(stage.open(&tone_mp4()), "right after the start, as this Mac is");
        });
        // Last: it takes the surface.
        checks.run("a player without its surface", || outlives_its_surface(stage));
        if checks.failed.is_empty() {
            eprintln!("vlc_player: no video output checks passed");
        }
        checks.end();
    }

    fn draws_or_says_why_not(stage: &Stage) {
        let playing = stage.open(&tone_mp4());
        // No libVLC has started on this leg before: every later start of it, one in a service too, is a warm one.
        eprintln!(
            "vlc_player: the first open of libVLC took {} ms",
            playing.opening.as_millis()
        );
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
                // The one failure this run may see: not a file that cannot be opened or decoded.
                assert!(failure.contains("video output"), "another start failure: {failure}");
            }
            None => eprintln!("vlc_player: this Mac draws by itself, first picture after {after} ms"),
        }
        ends_in_time(playing, "a player as this Mac is");
    }

    /// A failed start ends the renderer while another thread still has the player, so the surface goes first. libVLC goes on
    /// opening its video output with the address of the view it was given.
    fn outlives_its_surface(stage: Stage) {
        let playing = stage.open(&tone_mp4());
        turn(Duration::from_secs(1));
        drop(stage.surface);
        turn(Duration::from_secs(3));
        eprintln!("vlc_player: the player outlived its surface by 3 s");
        ends_in_time(playing, "after its surface went");
    }

    /// With a renderer that draws: both videos play and end, and the player does what it is told.
    fn drawn() {
        let stage = Stage::new(DRAWN_WATCHDOG);
        let mut checks = Checks::default();

        let plays = [
            checks.run("tone.mp4 plays", || plays(&stage, &tone_mp4(), true)),
            checks.run("tone.avi plays", || plays(&stage, &tone_avi(), false)),
        ];
        if plays == [true; 2] {
            eprintln!("vlc_player: play checks passed");
        }
        if checks.run("an end right after the start", || {
            ends_in_time(stage.open(&tone_mp4()), "right after the start");
        }) {
            eprintln!("vlc_player: end checks passed");
        }
        if checks.run("a new source that waits", || nobody_waits_for_a_command(&stage)) {
            eprintln!("vlc_player: waiting checks passed");
        }
        // The controls the Windows player has.
        let controls = [
            checks.run("Loop Mode", || loop_mode(&stage)),
            checks.run("stretch modes", || stretch_modes(&stage)),
            checks.run("brightness and speed", || brightness_and_speed(&stage)),
            checks.run("a Light pause", || light_pause(&stage)),
            checks.run("a Heavy pause", || heavy_pause(&stage)),
            checks.run("the volume", || volume_and_next_input(&stage)),
            checks.run("the mute", || mute(&stage)),
        ];
        if controls == [true; 7] {
            eprintln!("vlc_player: control checks passed");
        }
        checks.end();
    }

    /// The video plays, is seen in the surface, tells its position and takes a volume; `two_colours`: it has to be seen.
    fn plays(stage: &Stage, video: &Path, two_colours: bool) {
        let name = video.file_name().expect("a file").to_string_lossy().into_owned();
        let playing = stage.open(video);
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
        let before = position(&player);
        turn(Duration::from_secs(1));
        let after = position(&player);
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
        // libVLC cubes its own volume, so it holds the cube root of the level (D-047).
        assert!(
            wait_until(CHANGE_LIMIT, || player.volume() == 79),
            "{name}: volume {} after 50",
            player.volume()
        );
        eprintln!("vlc_player: {name} volume read back {}", player.volume());
        drop(player);
        ends_in_time(playing, &format!("while {name} plays"));
    }

    /// A new source that comes while the output of the old input opens: the command holds the player's lock until this, the
    /// main thread, has made libVLC's view. The new size of the surface comes on this thread, and the renderer joins its
    /// clock thread here at its end, so neither may wait for the command, else all of them stand still for ever.
    ///
    /// The player's own clock thread is the one that is joined: a second thread in `Player::wait_event` waits for the first
    /// one's turn at the event channel, for seconds and with nothing of libVLC in it (run 51793481297).
    fn nobody_waits_for_a_command(stage: &Stage) {
        const COME_BACK: Duration = Duration::from_secs(5);
        let video = tone_mp4();
        let mut playing = stage.open(&video);
        // The run loop stands still, so libVLC gets as far as the view it wants from this thread.
        thread::sleep(Duration::from_secs(3));
        let loading = {
            let player = Arc::clone(&playing.player);
            let video = video.clone();
            thread::spawn(move || player.load_source(&video, &settings()).expect("the next input"))
        };
        thread::sleep(Duration::from_secs(1));
        assert!(
            !loading.is_finished(),
            "the new source did not wait for the main thread, so this run proves nothing"
        );

        let asked = Instant::now();
        let (width, height) = stage.size;
        playing.player.set_size((width, height / 2));
        playing.player.set_size(stage.size);
        let resized = asked.elapsed();
        // The end of the clock thread without a turn of the run loop.
        playing.clock.stop.tell();
        while !playing.clock.thread.is_finished() && asked.elapsed() < COME_BACK {
            thread::sleep(Duration::from_millis(10));
        }
        eprintln!(
            "vlc_player: under a new source that waits, a size took {} us and the clock thread ended after {} ms ({}), \
             still waiting: {}",
            resized.as_micros(),
            asked.elapsed().as_millis(),
            playing.clock.calls.text(),
            !loading.is_finished()
        );
        assert!(
            playing.clock.thread.is_finished(),
            "the clock thread waits for the command in {}",
            CLOCK_CALLS[playing.clock.calls.now.load(Ordering::SeqCst)]
        );
        let next = Clock::start(&playing.player);
        let ended = std::mem::replace(&mut playing.clock, next);
        ended.thread.join().expect("the clock thread");

        assert!(
            wait_until(PICTURE_LIMIT, || loading.is_finished()),
            "the new source does not end while the run loop turns"
        );
        loading.join().expect("the new source");
        let first = playing.first_picture();
        eprintln!(
            "vlc_player: the new source shows its picture {} ms after the start",
            first.as_millis()
        );
        ends_in_time(playing, "after a size came during a new source");
    }

    fn settings() -> PlaybackSettings {
        PlaybackSettings {
            looping: true,
            volume: 100,
            ..PlaybackSettings::default()
        }
    }

    /// Asked again for a moment, because there is no position while the clock thread works on the player.
    fn position(player: &Player) -> f64 {
        let mut position = None;
        wait_until(Duration::from_secs(1), || {
            position = player.position_s();
            position.is_some()
        });
        position.expect("a position")
    }

    /// A player of the 6 s video that shows its first picture, and a second handle of it.
    fn shown(stage: &Stage) -> (Playing, Arc<Player>) {
        let playing = stage.open(&tone_mp4());
        playing.first_picture();
        let player = Arc::clone(&playing.player);
        (playing, player)
    }

    /// Goes to the last second of the 6 s video and waits until `done` says that the pass is over. What the player told
    /// meanwhile is printed, once a second.
    fn plays_out(player: &Player, what: &str, mut done: impl FnMut() -> bool) {
        off_main(|| player.seek_exact(5.0).expect("a seek"));
        let started = Instant::now();
        let mut told = Vec::new();
        let over = wait_until(PASS_LIMIT, || {
            if started.elapsed().as_secs() >= told.len() as u64 {
                told.push(format!(
                    "{:?} wraps {} ended {}",
                    player.position_s(),
                    player.loop_gen(),
                    player.has_ended()
                ));
            }
            done()
        });
        eprintln!(
            "vlc_player: {what}: {over} after {} ms, each second: {}",
            started.elapsed().as_millis(),
            told.join("; ")
        );
        assert!(over, "no {what} within {PASS_LIMIT:?}");
    }

    /// Loop off and on during a pass, through the variable of the input that plays, then off, and on after the end.
    fn loop_mode(stage: &Stage) {
        let (playing, player) = shown(stage);
        let wraps = player.loop_gen();
        off_main(|| {
            player.set_loop(false).expect("loop off");
            player.set_loop(true).expect("loop on");
        });
        // False from the first count on that does not read back from the input.
        assert!(
            player.loop_control_available(),
            "libvlccore did not take the repeat count"
        );
        plays_out(&player, "wrap with Loop Mode on", || player.loop_gen() > wraps);
        off_main(|| player.set_loop(false).expect("loop off"));
        plays_out(&player, "end with Loop Mode off", || player.has_ended());
        assert!(
            player.loop_control_available(),
            "libvlccore did not take the repeat count"
        );
        eprintln!(
            "vlc_player: loop off and on during a pass, wraps {}",
            player.loop_gen() - wraps
        );
        off_main(|| player.set_loop(true).expect("loop on after the end"));
        playing.first_picture();
        drop(player);
        ends_in_time(playing, "after the loop changes");
    }

    /// How much of the surface the picture of the 6 s video covers in each stretch mode. The picture has 1280x720 pixels and
    /// no black one, and what it leaves free is black, so the share that is not black says how it is fitted: Fill and
    /// UniformToFill cover the surface, Uniform keeps the picture's shape, None puts a pixel on a pixel.
    fn stretch_modes(stage: &Stage) {
        const NEAR: f64 = 0.02;
        let (width, height) = stage.pixels;
        let covers = |scale: f64| (1280.0 * scale).min(width) * (720.0 * scale).min(height) / (width * height);
        let expected = [
            (Stretch::Fill, 1.0),
            (Stretch::Uniform, covers((width / 1280.0).min(height / 720.0))),
            (Stretch::UniformToFill, 1.0),
            (Stretch::None, covers(1.0)),
        ];
        assert!(
            covers(1.0) < 1.0 - 2.0 * NEAR,
            "a display of {width}x{height} cannot show the difference between None and Fill"
        );

        let (playing, player) = shown(stage);
        let mut wrong = Vec::new();
        for (stretch, expected) in expected {
            off_main(|| player.set_stretch(stretch).expect("a stretch mode"));
            let mut share = 0.0;
            let fits = wait_until(CHANGE_LIMIT, || {
                share = f64::from(
                    stage
                        .surface
                        .hold_frame()
                        .unwrap_or_else(|error| panic!("the surface cannot be copied: {error}")),
                );
                stage.surface.release_frame();
                (share - expected).abs() < NEAR
            });
            eprintln!("vlc_player: {stretch:?} covers {share:.3} of the surface, {expected:.3} expected");
            if !fits {
                wrong.push(format!(
                    "{stretch:?} covers {share}, not {expected}, of {width}x{height}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(player.start_failure().is_none() && player.has_started());
        drop(player);
        ends_in_time(playing, "after the stretch modes");
    }

    fn brightness_and_speed(stage: &Stage) {
        let (playing, player) = shown(stage);
        off_main(|| player.set_adjust(Adjust::Brightness, 1.2).expect("a brightness"));
        let brightness = player.adjust(Adjust::Brightness);
        off_main(|| player.set_speed(1.02).expect("a speed"));
        let faster = wait_until(CHANGE_LIMIT, || (player.speed() - 1.02).abs() < 0.001);
        // Both are what the player holds, not what is seen: the surface's copy tells black from not black only.
        eprintln!(
            "vlc_player: the player's variables read back brightness {brightness}, speed {:.3}",
            player.speed()
        );
        assert!((brightness - 1.2).abs() < 0.01, "brightness {brightness}");
        assert!(faster, "speed {}", player.speed());
        drop(player);
        ends_in_time(playing, "after the brightness and the speed");
    }

    /// A Light pause holds the clock.
    fn light_pause(stage: &Stage) {
        let (playing, player) = shown(stage);
        off_main(|| player.set_paused(true, false).expect("a Light pause"));
        turn(Duration::from_millis(300));
        let before = position(&player);
        turn(Duration::from_secs(1));
        let after = position(&player);
        off_main(|| player.set_paused(false, false).expect("a resume"));
        turn(Duration::from_secs(1));
        let resumed = position(&player);
        eprintln!(
            "vlc_player: Light pause at {before:.3} s, {after:.3} s after a second, {resumed:.3} s a second after the resume"
        );
        assert!(
            (after - before).abs() < 0.2,
            "the clock ran while paused: {before} {after}"
        );
        assert!((resumed - after).abs() > 0.3, "the clock stands after the resume");
        drop(player);
        ends_in_time(playing, "after a Light pause");
    }

    /// A Heavy pause lets the input go and comes back where it stopped.
    fn heavy_pause(stage: &Stage) {
        let (playing, player) = shown(stage);
        off_main(|| player.seek_exact(1.0).expect("a seek"));
        turn(Duration::from_secs(1));
        let before = position(&player);
        off_main(|| player.set_paused(true, true).expect("a Heavy pause"));
        assert!(player.position_s().is_none(), "the input is still there");
        turn(Duration::from_millis(500));
        off_main(|| player.set_paused(false, true).expect("a resume"));
        playing.first_picture();
        let after = position(&player);
        eprintln!("vlc_player: Heavy pause at {before:.3} s, first picture again at {after:.3} s");
        assert!(after > before - 0.5 && after < before + 2.5, "{before} then {after}");
        drop(player);
        ends_in_time(playing, "after a Heavy pause");
    }

    /// Waits until the player reports `volume` with an audio track.
    fn sounds(player: &Player, volume: i32) {
        assert!(
            wait_until(CHANGE_LIMIT, || player.volume() == volume && player.audio_track() >= 0),
            "volume {} and track {}, not {volume} with a track",
            player.volume(),
            player.audio_track()
        );
    }

    /// A level of 30 is the cube root on libVLC's own scale, and it holds over the next input.
    fn volume_and_next_input(stage: &Stage) {
        let (playing, player) = shown(stage);
        off_main(|| {
            player.set_audio(true).expect("the sound goes on");
            player.set_volume(30).expect("a volume");
        });
        sounds(&player, 67);
        eprintln!("vlc_player: level 30 reads back {}", player.volume());
        off_main(|| player.load_source(&tone_mp4(), &settings()).expect("the next input"));
        playing.first_picture();
        sounds(&player, 67);
        eprintln!(
            "vlc_player: level 30 reads back {}, after the next input too",
            player.volume()
        );
        drop(player);
        ends_in_time(playing, "after the volume");
    }

    /// A mute takes the audio track away and gives it back at its level.
    fn mute(stage: &Stage) {
        let (playing, player) = shown(stage);
        off_main(|| {
            player.set_audio(true).expect("the sound goes on");
            player.set_volume(30).expect("a volume");
        });
        sounds(&player, 67);
        off_main(|| player.set_page_mute(true).expect("a mute"));
        assert!(
            wait_until(CHANGE_LIMIT, || player.audio_track() == -1),
            "the muted player keeps track {}",
            player.audio_track()
        );
        eprintln!("vlc_player: mute read back as no audio track");
        off_main(|| player.set_page_mute(false).expect("no mute"));
        sounds(&player, 67);
        drop(player);
        ends_in_time(playing, "after the mute");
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

//! The built-in GIF renderer on macOS: its Core Animation presenter and its pump in a desktop surface. AppKit lives on the
//! process main thread, which the default harness never gives a test, so this binary has its own `main`
//! (`harness = false`). It runs only on a Mac and only with `--ignored`: it puts windows on the desktop.
//!
//! The 2x part of the fit checks needs a second display at 2x, which has to be there before this program starts. The
//! `macos_fixture` example of sucrose-platform makes one and keeps it for as long as its input stays open:
//! `(echo 'display add 1280 800 2'; sleep 600) | target/debug/examples/macos_fixture &`, which answers
//! `display added <id>`. The line `fit checks passed` says whether that part ran.

#[cfg(not(target_os = "macos"))]
#[allow(clippy::print_stderr, reason = "the run has to show that it skipped")]
fn main() {
    eprintln!("macos_present: skipped, macOS only");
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
        cell::RefCell,
        env, fs,
        panic::{self, AssertUnwindSafe},
        path::{self, PathBuf},
        process, ptr,
        rc::Rc,
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicU32, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    use image::{
        Delay, Frame, Rgba, RgbaImage,
        codecs::gif::{GifEncoder, Repeat},
    };
    use objc2::rc::{Retained, autoreleasepool};
    use objc2_app_kit::NSView;
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGColorSpace, CGContext, CGDataProvider, CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB,
    };
    use objc2_quartz_core::CALayer;
    use sucrose_core::{
        settings::{EngineType, Stretch},
        theme::WallpaperType,
    };
    use sucrose_engine::{
        Engine, PauseLevel,
        engine::{SurfaceHooks, SurfacePump},
        fit::layer_rect,
    };
    use sucrose_engine_gif::{
        decode::{DEFAULT_DELAY_MS, DecodedFrame, Source, scaled_size},
        engine::{self, GifEngine, GifPump},
        fit::scaling,
        present::{LayerPresenter, PresentError, Presenter},
    };
    use sucrose_engine_web::profile::ProfileKind;
    use sucrose_ipc::protocol::{Assignment, InputSettings, PlaybackSettings, WebOptions};
    use sucrose_platform::{DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, MonitorInfo, RectPx};

    /// A run that never ends fails instead of hanging. Three such programs share the time of one CI step.
    const WATCHDOG: Duration = Duration::from_secs(240);
    /// How long one wait may take; wide, because the hosted images are slow and a large frame is scaled in a debug build.
    const LIMIT: Duration = Duration::from_secs(60);
    /// The timer that looks at what is on screen. The renderer's frame timer is another one (`engine::GIF_TIMER`).
    const TICK: u32 = 1;
    /// What the last wait saw, for the watchdog: a main thread that hangs cannot say it.
    static SEEN: Mutex<String> = Mutex::new(String::new());
    /// The longest time between two of the last wait's own timers, which are 10 ms apart.
    static TICK_GAP: Mutex<Duration> = Mutex::new(Duration::ZERO);

    pub(super) fn run() {
        if !env::args().any(|argument| argument == "--ignored") {
            eprintln!("macos_present: skipped, puts windows on the desktop and needs --ignored");
            return;
        }
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!(
                "macos_present: last seen: {}",
                SEEN.lock().unwrap_or_else(PoisonError::into_inner)
            );
            eprintln!("macos_present: timed out");
            process::exit(1);
        });
        // The lines of the renderer are what a failure on a runner is read from.
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_ansi(false)
            .init();

        // The application has to be set up before a window can be made.
        drop(event_loop());
        let monitors = sucrose_platform::current().monitors();
        eprintln!("macos_present: monitors {monitors:?}");
        let primary = monitors
            .iter()
            .find(|monitor| monitor.primary)
            .unwrap_or_else(|| panic!("no primary monitor in {monitors:?}"));
        // The fixture's virtual 2x display, when the run made one.
        let retina = monitors.iter().find(|monitor| !monitor.primary && monitor.dpi >= 192);
        if retina.is_none() {
            eprintln!("macos_present: no second display at 2x, the fit checks run on the primary display only");
        }
        let scratch = Scratch::new();

        let mut checks = Checks::default();
        checks.run("layer", || layer_checks(primary, &scratch));
        checks.run("fit", || fit_checks(primary, retina, &scratch));
        checks.run("pace", || pace_checks(primary, &scratch));
        checks.run("pause", || pause_checks(primary, &scratch));
        checks.run("memory", || memory_checks(primary));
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
                eprintln!("macos_present: {name} checks FAILED");
                self.failed.push(name);
            }
        }

        fn end(self) {
            assert!(self.failed.is_empty(), "failed: {}", self.failed.join(", "));
        }
    }

    /// The engine the renderer starts plays a GIF on a layer: two passes in order, one first frame reported, and the
    /// window server shows it.
    fn layer_checks(monitor: &MonitorInfo, scratch: &Scratch) {
        let file = scratch.gif("four", (64, 36), &[200; 4]);
        let surface = attach(monitor.rect);
        let playing = Arc::new(AtomicU32::new(0));
        let (_engine, mut pump) = start(&surface, &file, monitor.rect, Arc::clone(&playing));

        let mut numbers: Vec<u32> = Vec::new();
        run_until(&mut *pump, "two passes and the first frame of a third", |_| {
            if let Some(number) = picture_number(&surface)
                && numbers.last() != Some(&number)
            {
                numbers.push(number);
            }
            (numbers.len() >= 9, format!("frames on the layer {numbers:?}"))
        });
        eprintln!("macos_present: frames on the layer {numbers:?}");
        assert_eq!(numbers[..9], [0, 1, 2, 3, 0, 1, 2, 3, 0], "the file's order, twice");
        assert_eq!(playing.load(Ordering::SeqCst), 1, "the first frame is reported once");

        // Frame 1 has another value in each channel, so channels that changed places show.
        let mut colour = None;
        run_until(&mut *pump, "frame 1 for its colour", |_| {
            let number = picture_number(&surface);
            if number == Some(1) {
                colour = image_colour(&surface);
            }
            (colour.is_some(), format!("frame {number:?}"))
        });
        let (got, wanted) = (colour.expect("a colour"), frame_colour(1));
        eprintln!("macos_present: frame 1 is drawn in {got:?}, the file has {wanted:?}");
        assert!(
            got.iter().zip(wanted).all(|(got, wanted)| got.abs_diff(wanted) <= 2),
            "the wrong colour: {got:?}, not {wanted:?}"
        );
        shows_picture(&mut *pump, &surface, "the GIF playing");

        let view = view_of(&surface);
        pump.close();
        let left = sublayers(&view_layer(&view)).len();
        assert_eq!(left, 0, "closing takes the layers out of the view");
        eprintln!("macos_present: layer checks passed");
    }

    /// The four stretch modes give the picture layer the rectangle of `layer_rect`, no frame is prepared larger than the
    /// file, a 2x display gets twice the pixels, and a one-frame GIF follows its view.
    fn fit_checks(primary: &MonitorInfo, retina: Option<&MonitorInfo>, scratch: &Scratch) {
        let (width, height) = pixels_of(primary);
        let small = ("small", (64, 36));
        let odd = ("odd", (333, 201));
        let large = ("large", (width + width / 4 + 1, height + height / 4 + 1));
        fit_on(primary, scratch, &[small, odd, large]);
        if let Some(retina) = retina {
            // More pixels than the view has points and fewer than it has backing pixels: kept as it is at 2x.
            let (width, height) = pixels_of(retina);
            let between = ("between", (width / 2 + 101, height / 2 + 57));
            fit_on(retina, scratch, &[small, between]);
        }
        if let Some(retina) = retina {
            follows_to_a_sharper_display(primary, retina, scratch);
        }
        still_follows_its_view(primary, scratch);
        eprintln!(
            "macos_present: fit checks passed, {}",
            if retina.is_some() {
                "the 2x part ran"
            } else {
                "the 2x part did NOT run: no second display at 2x"
            }
        );
    }

    /// A GIF larger than both views starts on the primary display, and its surface moves to the 2x one: the frames are
    /// prepared for the backing pixels of the view there. Nothing here tells the pump.
    fn follows_to_a_sharper_display(primary: &MonitorInfo, retina: &MonitorInfo, scratch: &Scratch) {
        let (from, to) = (pixels_of(primary), pixels_of(retina));
        let source = (from.0.max(to.0) + 64, from.1.max(to.1) + 36);
        let file = scratch.gif("sharper", source, &[100, 100]);
        let surface = attach(primary.rect);
        let (_engine, mut pump) = start(&surface, &file, primary.rect, Arc::default());
        let stretch = PlaybackSettings::default().stretch;
        let before = scaled_size(source.0, source.1, from, scaling(stretch));
        pump.on_wake();
        wait_for_fit(
            &mut *pump,
            &surface,
            stretch,
            before,
            "a large GIF on the primary display",
        );

        surface
            .set_rect(retina.rect)
            .unwrap_or_else(|error| panic!("cannot move the surface to the 2x display: {error}"));
        let after = scaled_size(source.0, source.1, to, scaling(stretch));
        assert_ne!(
            before, after,
            "both displays want the same frames, so this run proves nothing"
        );
        wait_for_fit(
            &mut *pump,
            &surface,
            stretch,
            after,
            "the same GIF after its surface moved to the 2x display",
        );
        pump.close();
    }

    fn fit_on(monitor: &MonitorInfo, scratch: &Scratch, sources: &[(&str, (u32, u32))]) {
        for &(name, source) in sources {
            let file = scratch.gif(name, source, &[100, 100]);
            let surface = attach(monitor.rect);
            let (engine, mut pump) = start(&surface, &file, monitor.rect, Arc::default());
            let bound = backing_pixels(&view_of(&surface));
            for &stretch in Stretch::ALL {
                engine.set_stretch(stretch).expect("a stretch mode");
                let prepared = scaled_size(source.0, source.1, bound, scaling(stretch));
                assert!(
                    prepared.0 <= source.0 && prepared.1 <= source.1,
                    "a frame is never larger than the file: {prepared:?} of {source:?}"
                );
                let what = format!("{name} {source:?} {stretch:?} on {} dpi", monitor.dpi);
                pump.on_wake();
                wait_for_fit(&mut *pump, &surface, stretch, prepared, &what);
            }
            pump.close();
        }
    }

    /// Runs the loop until the layer holds a frame of `prepared` pixels in the rectangle `stretch` gives it, inside a
    /// host layer of the view's size. The pump gets only the wakes that arrive by themselves.
    fn wait_for_fit<P: SurfacePump + ?Sized>(
        pump: &mut P,
        surface: &DesktopSurface,
        stretch: Stretch,
        prepared: (u32, u32),
        what: &str,
    ) {
        let mut measured = String::new();
        run_woken(pump, what, |_| {
            let view = view_of(surface);
            let size = view.bounds().size;
            let scale = view.convertRectToBacking(view.bounds()).size.width / size.width;
            let host = sublayers(&view_layer(&view))[0].bounds().size;
            let frame = picture_layer(surface).frame();
            let image = image_size(surface);
            let got = [
                frame.origin.x,
                frame.origin.y,
                frame.origin.x + frame.size.width,
                frame.origin.y + frame.size.height,
            ];
            let [left, top, right, bottom] =
                layer_rect(stretch, prepared, (size.width, size.height), scale).map(f64::from);
            // A layer counts from its bottom.
            let wanted = [left, size.height - bottom, right, size.height - top];
            let fits = got.iter().zip(wanted).all(|(got, want)| (got - want).abs() < 0.5);
            let clips = (host.width - size.width).abs() < 0.5 && (host.height - size.height).abs() < 0.5;
            measured = format!(
                "view {}x{} at {scale}, host layer {}x{}, frame {image:?} wanted {prepared:?}, layer {got:?} wanted \
                 {wanted:?}",
                size.width, size.height, host.width, host.height
            );
            (image == Some(prepared) && fits && clips, measured.clone())
        });
        eprintln!("macos_present: {what}: {measured}");
    }

    /// A one-frame GIF has no timer, and nothing here tells the pump of the new size: the view's own notification wakes
    /// it, and the frame comes again, prepared for the smaller view.
    fn still_follows_its_view(monitor: &MonitorInfo, scratch: &Scratch) {
        let (width, height) = pixels_of(monitor);
        let source = (width + 64, height + 36);
        let file = scratch.gif("still", source, &[100]);
        let surface = attach(monitor.rect);
        let (_engine, mut pump) = start(&surface, &file, monitor.rect, Arc::default());
        let stretch = PlaybackSettings::default().stretch;
        let before = backing_pixels(&view_of(&surface));
        let prepared = scaled_size(source.0, source.1, before, scaling(stretch));
        pump.on_wake();
        wait_for_fit(&mut *pump, &surface, stretch, prepared, "a still picture");

        surface
            .set_rect(smaller(monitor.rect))
            .unwrap_or_else(|error| panic!("cannot move the surface: {error}"));
        let after = backing_pixels(&view_of(&surface));
        assert!(after.0 < before.0, "the view got smaller: {before:?} {after:?}");
        let prepared = scaled_size(source.0, source.1, after, scaling(stretch));
        wait_for_fit(
            &mut *pump,
            &surface,
            stretch,
            prepared,
            "a still picture in a smaller view",
        );
        pump.close();
    }

    /// Twenty frames take their delays, and frames without a delay play at the 100 ms Windows uses. The gaps between
    /// neighbouring frames are only printed: a loaded runner makes a gap of its own.
    fn pace_checks(monitor: &MonitorInfo, scratch: &Scratch) {
        for (name, delay, each) in [("pace", 50, 50), ("fast", 20, 20), ("zero", 0, DEFAULT_DELAY_MS)] {
            let file = scratch.gif(name, (64, 36), &[delay; 20]);
            let mut rig = Rig::new(monitor, file);
            rig.wait_for_frames(21);
            let shown = rig.shown.borrow();
            let numbers: Vec<u32> = shown[..21].iter().map(|frame| frame.number).collect();
            assert_eq!(
                numbers,
                (0..20).chain([0]).collect::<Vec<_>>(),
                "{name}: every frame in order"
            );
            let took = shown[20].at.duration_since(shown[0].at);
            let delays = Duration::from_millis(u64::from(each) * 20);
            eprintln!(
                "macos_present: pace {name}: one pass of 20 frames with a delay of {delay} ms took {} ms, its delays are \
                 {} ms",
                took.as_millis(),
                delays.as_millis()
            );
            let gaps: Vec<f64> = shown[..21]
                .windows(2)
                .map(|pair| pair[1].at.duration_since(pair[0].at).as_secs_f64() * 1000.0)
                .collect();
            let uneven = gaps.iter().filter(|gap| (*gap - f64::from(each)).abs() > 5.0).count();
            eprintln!(
                "macos_present: pace {name}: the largest gap between two frames is {:.1} ms and the smallest {:.1} ms, \
                 {uneven} of {} are more than 5 ms off {each} ms",
                gaps.iter().copied().fold(f64::MIN, f64::max),
                gaps.iter().copied().fold(f64::MAX, f64::min),
                gaps.len()
            );
            // Where late frames come from: the renderer's own work on the main thread, or a loop whose timers come late.
            let gap = *TICK_GAP.lock().unwrap_or_else(PoisonError::into_inner);
            let shows = shown[..21].iter().map(|frame| frame.took.as_secs_f64() * 1000.0);
            eprintln!(
                "macos_present: pace {name}: showing a frame took {:.1} ms at most and {:.1} ms on average, and the \
                 loop's own timer of 10 ms came {:.1} ms after the one before at most",
                shows.clone().fold(0.0, f64::max),
                shows.sum::<f64>() / 21.0,
                gap.as_secs_f64() * 1000.0
            );
            // The first frame is noted a moment after the time its delay counts from. A frame that comes late moves the
            // ones after it, and no frame can come sooner than the loop's timers do: on the hosted images these are up to
            // 0.1 s late, whatever the process asks for (06-48). So each frame may be as late as the loop's own timer was
            // at its worst in the same pass; a machine with timers on time leaves the renderer 0.1 s in all.
            let late = gap.saturating_sub(Duration::from_millis(10));
            let limit = delays + late * 20 + Duration::from_millis(100);
            assert!(
                took + Duration::from_millis(5) >= delays && took <= limit,
                "{name}: {took:?} for delays of {delays:?}, at most {limit:?} with timers up to {late:?} late"
            );
        }
        eprintln!("macos_present: pace checks passed");
    }

    /// A Light pause keeps the frame and the decoder, Heavy ends the decode thread and the layer keeps the picture, and
    /// a resume goes on with the next frame.
    fn pause_checks(monitor: &MonitorInfo, scratch: &Scratch) {
        let file = scratch.gif("pause", (64, 36), &[200; 6]);
        let mut rig = Rig::new(monitor, file.clone());
        rig.wait_for_frames(2);

        rig.pause(true, PauseLevel::Light);
        let held = rig.count();
        run_for(&mut rig.pump, Duration::from_millis(700));
        assert_eq!(rig.count(), held, "no frame during a light pause");
        assert!(rig.pump.decoding(), "a light pause keeps the decoder");
        shows_picture(&mut rig.pump, &rig.surface, "a light pause");
        rig.pause(false, PauseLevel::Light);
        rig.wait_for_frames(held + 1);
        rig.goes_on(held, 6, "after a light pause");

        rig.pause(true, PauseLevel::Light);
        rig.pause(true, PauseLevel::Heavy);
        let held = rig.count();
        let generation = rig.pump.generation();
        run_for(&mut rig.pump, Duration::from_millis(700));
        assert_eq!(rig.count(), held, "no frame during a heavy pause");
        assert!(!rig.pump.decoding(), "a heavy pause ends the decode thread");
        shows_picture(&mut rig.pump, &rig.surface, "a heavy pause");
        rig.pause(true, PauseLevel::Heavy);
        run_for(&mut rig.pump, Duration::from_millis(300));
        assert!(
            !rig.pump.decoding() && rig.pump.generation() == generation && rig.count() == held,
            "a second heavy pause changes nothing"
        );
        rig.pause(false, PauseLevel::Heavy);
        rig.wait_for_frames(held + 2);
        rig.goes_on(held, 6, "after a heavy pause");
        rig.goes_on(held + 1, 6, "the frame after it");
        assert!(rig.pump.decoding(), "the decoder runs again");
        drop(rig);

        // Heavy before the first frame: nothing is shown, and the resume plays from the start.
        let mut rig = Rig::new(monitor, file);
        rig.pause(true, PauseLevel::Light);
        rig.pause(true, PauseLevel::Heavy);
        run_for(&mut rig.pump, Duration::from_millis(700));
        assert_eq!(rig.count(), 0, "no frame before the resume");
        assert!(!rig.pump.decoding(), "no decoder during the pause");
        rig.pause(false, PauseLevel::Heavy);
        rig.wait_for_frames(2);
        let numbers: Vec<u32> = rig.shown.borrow().iter().map(|frame| frame.number).collect();
        eprintln!("macos_present: a heavy pause before the first frame, then frames {numbers:?}");
        assert_eq!(numbers[..2], [0, 1], "it plays from the start");
        drop(rig);

        resume_with_a_new_rectangle(monitor, scratch);
        eprintln!("macos_present: pause checks passed");
    }

    /// A resume together with a smaller rectangle: the frame on screen comes again, smaller, and the next one follows.
    fn resume_with_a_new_rectangle(monitor: &MonitorInfo, scratch: &Scratch) {
        let (width, height) = pixels_of(monitor);
        // Larger than the view, so that its frames are prepared for the view's size.
        let file = scratch.gif("rectangle", (width + 64, height + 36), &[200; 4]);
        let mut rig = Rig::new(monitor, file);
        rig.wait_for_frames(2);
        rig.pause(true, PauseLevel::Light);
        rig.pause(true, PauseLevel::Heavy);
        run_for(&mut rig.pump, Duration::from_millis(500));
        let held = rig.count();

        let rect = smaller(monitor.rect);
        rig.engine.set_paused(false, PauseLevel::Heavy).expect("a resume");
        rig.surface
            .set_rect(rect)
            .unwrap_or_else(|error| panic!("cannot move the surface: {error}"));
        rig.pump.set_rect([rect.left, rect.top, rect.right, rect.bottom]);
        rig.wait_for_frames(held + 2);

        let shown = rig.shown.borrow();
        let (old, again, next) = (&shown[held - 1], &shown[held], &shown[held + 1]);
        eprintln!(
            "macos_present: resume with a new rectangle: frame {} of {:?}, then frame {} of {:?} and frame {} of {:?}",
            old.number, old.size, again.number, again.size, next.number, next.size
        );
        assert_eq!(again.number, old.number, "the frame on screen is drawn again");
        assert_eq!(next.number, (old.number + 1) % 4, "and the next one follows");
        assert!(
            again.size.0 < old.size.0 && next.size == again.size,
            "prepared for the smaller view"
        );
    }

    /// Three hundred large frames, one for each turn of the loop: the layer lets go of the frame before.
    fn memory_checks(monitor: &MonitorInfo) {
        const FRAMES: u32 = 300;
        const SIDES: (u32, u32) = (1920, 1080);
        const ALLOWED: u64 = 64 * 1024 * 1024;

        let surface = attach(monitor.rect);
        let mut layer = LayerPresenter::open(surface.native_handle(), Stretch::Uniform, Arc::new(|| {}))
            .unwrap_or_else(|reason| panic!("cannot open the presenter: {reason}"));
        let pid = sysinfo::get_current_pid().expect("this process has an id");
        let mut system = sysinfo::System::new().expect("the system can be asked");
        let mut resident = move || {
            system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), false);
            system.process(pid).expect("this process").memory()
        };

        let running = event_loop();
        let timers = running.timers();
        timers.set(TICK, 20);
        let (mut presented, mut tenth, mut last) = (0, 0, 0);
        let end = running.run(|event| {
            if !matches!(event, LoopEvent::Timer(TICK)) {
                return Flow::Continue;
            }
            // Read a turn after the frame was presented, the same for both readings.
            if presented == 10 {
                tenth = resident();
            }
            if presented == FRAMES {
                last = resident();
                timers.kill(TICK);
                return Flow::Exit;
            }
            presented += 1;
            // A grey with that value as its alpha, which is valid premultiplied BGRA, another one for every frame.
            let grey = 128 + u8::try_from(presented % 100).expect("below 100");
            let pixels = vec![grey; (SIDES.0 * SIDES.1 * 4) as usize];
            autoreleasepool(|_| {
                layer
                    .present(DecodedFrame {
                        pixels,
                        width: SIDES.0,
                        height: SIDES.1,
                        delay_ms: DEFAULT_DELAY_MS,
                    })
                    .expect("a frame is presented");
            });
            *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = format!("memory: {presented} frames presented");
            Flow::Continue
        });
        assert_eq!(end, LoopEnd::Quit);
        assert_eq!(image_size(&surface), Some(SIDES), "the layer holds the last frame");
        let megabytes = |bytes: u64| bytes / (1024 * 1024);
        eprintln!(
            "macos_present: memory: resident {} MB after frame 10, {} MB after frame {FRAMES}",
            megabytes(tenth),
            megabytes(last)
        );
        assert!(
            tenth > 0 && last < tenth + ALLOWED,
            "the renderer grew from {tenth} to {last} bytes"
        );
        eprintln!("macos_present: memory checks passed");
    }

    /// A frame the presenter was given.
    struct Shown {
        number: u32,
        size: (u32, u32),
        at: Instant,
        /// How long the presenter took for it, the transaction of Core Animation included.
        took: Duration,
    }

    /// The layer presenter, noting what it is given.
    struct Recording {
        layer: LayerPresenter,
        shown: Rc<RefCell<Vec<Shown>>>,
    }

    impl Presenter for Recording {
        fn present(&mut self, frame: DecodedFrame) -> Result<(), PresentError> {
            let (number, size) = (frame_number(&frame.pixels), (frame.width, frame.height));
            let at = Instant::now();
            let presented = self.layer.present(frame);
            self.shown.borrow_mut().push(Shown {
                number,
                size,
                at,
                took: at.elapsed(),
            });
            presented
        }

        fn resize(&mut self, width: u32, height: u32) {
            self.layer.resize(width, height);
        }

        fn set_stretch(&mut self, stretch: Stretch) {
            self.layer.set_stretch(stretch);
        }

        fn draw_size(&self) -> Option<(u32, u32)> {
            self.layer.draw_size()
        }

        fn name(&self) -> &'static str {
            self.layer.name()
        }
    }

    /// The pump over the layer presenter in a surface, with what it showed. The pump goes before the surface.
    struct Rig {
        engine: Arc<GifEngine>,
        pump: GifPump,
        shown: Rc<RefCell<Vec<Shown>>>,
        surface: DesktopSurface,
    }

    impl Rig {
        /// A pump playing `file` in a loop, its first frame decoded and not yet shown.
        fn new(monitor: &MonitorInfo, file: PathBuf) -> Self {
            let surface = attach(monitor.rect);
            let event_loop = event_loop();
            let (proxy, timers) = (event_loop.proxy(), event_loop.timers());
            drop(event_loop);
            let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || proxy.wake());
            let stretch = PlaybackSettings::default().stretch;
            let layer = LayerPresenter::open(surface.native_handle(), stretch, Arc::clone(&wake))
                .unwrap_or_else(|reason| panic!("cannot open the presenter: {reason}"));
            let bound = layer.draw_size().expect("the view has a size");
            let shown = Rc::default();
            let recording = Recording {
                layer,
                shown: Rc::clone(&shown),
            };
            let (engine, mut pump) = GifPump::new(
                Box::new(recording),
                Box::new(timers),
                Source::Path(file),
                bound,
                stretch,
                true,
                wake,
                Arc::new(|| {}),
            );
            pump.wait_first_frame(LIMIT)
                .unwrap_or_else(|reason| panic!("no first frame: {reason}"));
            Self {
                engine,
                pump,
                shown,
                surface,
            }
        }

        fn count(&self) -> usize {
            self.shown.borrow().len()
        }

        fn wait_for_frames(&mut self, wanted: usize) {
            let shown = Rc::clone(&self.shown);
            run_until(&mut self.pump, &format!("{wanted} frames"), |_| {
                let count = shown.borrow().len();
                (count >= wanted, format!("{count} frames shown"))
            });
        }

        /// Sends a pause or a resume and lets the pump carry it out.
        fn pause(&mut self, paused: bool, level: PauseLevel) {
            self.engine.set_paused(paused, level).expect("a pause or a resume");
            self.pump.on_wake();
        }

        /// Checks that the frame noted at `index` is the one after the frame before it, in a file of `frames`.
        fn goes_on(&self, index: usize, frames: u32, what: &str) {
            let shown = self.shown.borrow();
            let (before, now) = (shown[index - 1].number, shown[index].number);
            eprintln!("macos_present: {what}: frame {before}, then frame {now}");
            assert_eq!(now, (before + 1) % frames, "{what}");
        }
    }

    /// Starts the built-in renderer through the start the renderer process uses.
    fn start(
        surface: &DesktopSurface,
        file: &path::Path,
        rect: RectPx,
        playing: Arc<AtomicU32>,
    ) -> (Arc<dyn Engine>, Box<dyn SurfacePump>) {
        let event_loop = event_loop();
        let hooks = SurfaceHooks {
            proxy: event_loop.proxy(),
            timers: event_loop.timers(),
            on_playing: Arc::new(move || {
                playing.fetch_add(1, Ordering::SeqCst);
            }),
            on_data_wanted: Arc::new(|_| {}),
        };
        // Before the start: a loop that ends takes its timers with it, the engine's first one too.
        drop(event_loop);
        let started = engine::start(surface.native_handle(), &assignment(file, rect), hooks)
            .unwrap_or_else(|error| panic!("cannot start the engine for {}: {error}", file.display()));
        assert_eq!(started.engine.name(), "BuiltInGif");
        (started.engine, started.pump.expect("the engine has a pump"))
    }

    /// [`run_woken`] after a wake of the test's own: a loop that ran before took the frame timer with it when it ended,
    /// and a wake arms it again.
    fn run_until<P: SurfacePump + ?Sized>(pump: &mut P, what: &str, look: impl FnMut(&P) -> (bool, String)) {
        pump.on_wake();
        run_woken(pump, what, look);
    }

    /// Runs the loop until `look` answers `true`, handing the pump the wakes and timers that arrive, and fails when it
    /// does not within [`LIMIT`].
    fn run_woken<P: SurfacePump + ?Sized>(pump: &mut P, what: &str, mut look: impl FnMut(&P) -> (bool, String)) {
        let running = event_loop();
        let timers = running.timers();
        timers.set(TICK, 10);
        let since = Instant::now();
        let mut last_tick = since;
        let mut longest_gap = Duration::ZERO;
        let mut done = false;
        let mut seen = String::new();
        let end = running.run(|event| match event {
            LoopEvent::Wake => {
                pump.on_wake();
                Flow::Continue
            }
            LoopEvent::Timer(TICK) => {
                longest_gap = longest_gap.max(last_tick.elapsed());
                last_tick = Instant::now();
                let (ready, now) = autoreleasepool(|_| look(pump));
                *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = format!("{what}: {now}");
                done = ready;
                seen = now;
                if done || since.elapsed() > LIMIT {
                    timers.kill(TICK);
                    Flow::Exit
                } else {
                    Flow::Continue
                }
            }
            LoopEvent::Timer(id) => {
                pump.on_timer(id);
                Flow::Continue
            }
            _ => Flow::Continue,
        });
        *TICK_GAP.lock().unwrap_or_else(PoisonError::into_inner) = longest_gap;
        assert_eq!(end, LoopEnd::Quit);
        assert!(done, "after {LIMIT:?} still no {what}: {seen}");
    }

    /// Lets the loop run for `time`.
    fn run_for<P: SurfacePump + ?Sized>(pump: &mut P, time: Duration) {
        let since = Instant::now();
        run_until(pump, "end of a pause of the test", |_| {
            (since.elapsed() >= time, String::new())
        });
    }

    /// Checks that the window server shows a picture for the surface: a black desktop is what no layer tells.
    fn shows_picture<P: SurfacePump + ?Sized>(pump: &mut P, surface: &DesktopSurface, what: &str) {
        // A frame that was just committed is not yet on the screen.
        run_for(pump, Duration::from_millis(300));
        let share = surface
            .hold_frame()
            .unwrap_or_else(|error| panic!("no picture of the surface for {what}: {error}"));
        surface.release_frame();
        eprintln!("macos_present: {what}: {share:.3} of the surface is not black");
        assert!(share > 0.5, "the desktop is black at {what}: {share}");
    }

    fn attach(rect: RectPx) -> DesktopSurface {
        DesktopSurface::attach(rect).unwrap_or_else(|error| panic!("cannot attach: {error}"))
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

    fn view_of(surface: &DesktopSurface) -> Retained<NSView> {
        let address = usize::try_from(surface.native_handle()).expect("a pointer fits");
        let view = ptr::with_exposed_provenance_mut::<NSView>(address);
        // SAFETY: the handle is the exposed address of the view the live surface owns, and this is the main thread.
        unsafe { Retained::retain(view) }.expect("the surface has a view")
    }

    /// The size of the view in backing pixels, as the presenter counts it.
    fn backing_pixels(view: &NSView) -> (u32, u32) {
        let size = view.convertRectToBacking(view.bounds()).size;
        // A float cast saturates, and view sizes are far inside the range of u32.
        (size.width.round() as u32, size.height.round() as u32)
    }

    /// The backing pixels of a surface that covers `monitor`.
    fn pixels_of(monitor: &MonitorInfo) -> (u32, u32) {
        let surface = attach(monitor.rect);
        backing_pixels(&view_of(&surface))
    }

    fn view_layer(view: &NSView) -> Retained<CALayer> {
        view.layer().expect("the view has a layer")
    }

    fn sublayers(layer: &CALayer) -> Vec<Retained<CALayer>> {
        // SAFETY: on the main thread, where nothing else changes the layers meanwhile.
        unsafe { layer.sublayers() }.map_or_else(Vec::new, |layers| layers.to_vec())
    }

    /// The layer the renderer draws into: the one in its host layer.
    fn picture_layer(surface: &DesktopSurface) -> Retained<CALayer> {
        let hosts = sublayers(&view_layer(&view_of(surface)));
        assert_eq!(hosts.len(), 1, "one host layer in the view");
        let pictures = sublayers(&hosts[0]);
        assert_eq!(pictures.len(), 1, "one picture layer in the host layer");
        pictures.into_iter().next().expect("the picture layer")
    }

    /// What `read` says of the image on the layer; `None` without one.
    fn with_image<T>(surface: &DesktopSurface, read: impl FnOnce(&CGImage) -> T) -> Option<T> {
        // SAFETY: on the main thread.
        let contents = unsafe { picture_layer(surface).contents() }?;
        // SAFETY: the renderer puts nothing but a CGImage into that layer, and `contents` keeps it alive here.
        let image = unsafe { &*Retained::as_ptr(&contents).cast::<CGImage>() };
        Some(read(image))
    }

    fn image_size(surface: &DesktopSurface) -> Option<(u32, u32)> {
        let side = |pixels: usize| u32::try_from(pixels).expect("a side fits");
        with_image(surface, |image| {
            (side(CGImage::width(Some(image))), side(CGImage::height(Some(image))))
        })
    }

    /// The colour of the image on the layer as red, green, blue and alpha in sRGB. Core Graphics draws it into one pixel, so
    /// it reads the bytes by what the image says about them, their order and their colour space, as it does for the screen.
    fn image_colour(surface: &DesktopSurface) -> Option<[u8; 4]> {
        with_image(surface, |image| {
            // SAFETY: a constant of Core Graphics that is never written.
            let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).expect("the sRGB colour space");
            let mut pixel = [0_u8; 4];
            // SAFETY: `pixel` is one row of one pixel of four bytes, as the context is told, and outlives the context,
            // which is dropped before the bytes are read.
            let context = unsafe {
                CGBitmapContextCreate(
                    pixel.as_mut_ptr().cast(),
                    1,
                    1,
                    8,
                    4,
                    Some(&srgb),
                    CGImageAlphaInfo::PremultipliedLast.0,
                )
            }
            .expect("a bitmap of one pixel");
            let all = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(1.0, 1.0));
            CGContext::draw_image(Some(&context), all, Some(image));
            drop(context);
            pixel
        })
    }

    /// The number of the frame on the layer, read from the bytes of the image it holds.
    fn picture_number(surface: &DesktopSurface) -> Option<u32> {
        with_image(surface, |image| {
            let provider = CGImage::data_provider(Some(image)).expect("the image has a provider");
            let bytes = CGDataProvider::data(Some(&provider))
                .expect("the image's bytes")
                .to_vec();
            frame_number(&bytes)
        })
    }

    /// The number a frame of [`Scratch::gif`] shows, read from its red and green channels (BGRA: bytes 2 and 1).
    fn frame_number(pixels: &[u8]) -> u32 {
        (u32::from(pixels[2]) + 35) / 70 + 4 * ((u32::from(pixels[1]) + 15).saturating_sub(20) / 30)
    }

    /// The colour of frame `index` of [`Scratch::gif`]: red `(index % 4) * 70`, green `20 + (index / 4) * 30` and blue 160,
    /// so up to 32 frames have a number of their own.
    fn frame_colour(index: usize) -> [u8; 4] {
        [
            u8::try_from(index % 4 * 70).expect("below 256"),
            u8::try_from(20 + index / 4 * 30).expect("below 256"),
            160,
            255,
        ]
    }

    /// A folder of this process for the animations, removed when the run ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = env::temp_dir().join(format!("sucrose-macos-present-{}", process::id()));
            fs::create_dir_all(&dir).expect("the temporary folder can be written");
            Self(dir)
        }

        /// A GIF of flat colours of `size` ([`frame_colour`]), one delay per frame.
        fn gif(&self, name: &str, size: (u32, u32), delays_ms: &[u32]) -> PathBuf {
            let file = self.0.join(format!("{name}.gif"));
            let mut bytes = Vec::new();
            {
                let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
                encoder.set_repeat(Repeat::Infinite).expect("repeat");
                for (index, delay) in delays_ms.iter().enumerate() {
                    let image = RgbaImage::from_pixel(size.0, size.1, Rgba(frame_colour(index)));
                    encoder
                        .encode_frame(Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(*delay, 1)))
                        .expect("frame");
                }
            }
            fs::write(&file, bytes).expect("the animation can be written");
            file
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The loop of the main thread, for one wait (a loop runs once).
    fn event_loop() -> EventLoop {
        EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"))
    }

    /// The job of a Gif theme whose file is `file`.
    fn assignment(file: &path::Path, rect: RectPx) -> Assignment {
        Assignment {
            slot: 0,
            monitor: "test".to_owned(),
            rect: [rect.left, rect.top, rect.right, rect.bottom],
            source: file.to_string_lossy().into_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Gif,
            engine: EngineType::XavierLive,
            theme_dir: file.parent().expect("a folder").to_string_lossy().into_owned(),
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

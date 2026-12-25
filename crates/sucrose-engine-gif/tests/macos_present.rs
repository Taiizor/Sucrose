//! The built-in GIF renderer on macOS: its Core Animation presenter and its pump in a desktop surface. AppKit lives on the
//! process main thread, which the default harness never gives a test, so this binary has its own `main`
//! (`harness = false`). It runs only on a Mac and only with `--ignored`: it puts windows on the desktop.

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
        env, fs,
        path::{self, PathBuf},
        process, ptr,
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
    use objc2_core_graphics::{CGDataProvider, CGImage};
    use objc2_quartz_core::CALayer;
    use sucrose_core::{settings::EngineType, theme::WallpaperType};
    use sucrose_engine::engine::{SurfaceHooks, SurfacePump};
    use sucrose_engine_gif::engine;
    use sucrose_engine_web::profile::ProfileKind;
    use sucrose_ipc::protocol::{Assignment, InputSettings, PlaybackSettings, WebOptions};
    use sucrose_platform::{DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, MonitorInfo, RectPx};

    /// A run that never ends fails instead of hanging. Three such programs share the time of one CI step.
    const WATCHDOG: Duration = Duration::from_secs(240);
    /// How long one wait may take; wide, because the hosted images are slow.
    const LIMIT: Duration = Duration::from_secs(60);
    /// The timer that looks at what is on screen. The renderer's frame timer is another one (`engine::GIF_TIMER`).
    const TICK: u32 = 1;
    /// What the last wait saw, for the watchdog: a main thread that hangs cannot say it.
    static SEEN: Mutex<String> = Mutex::new(String::new());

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
        let scratch = Scratch::new();

        layer_checks(primary, &scratch);
    }

    /// The engine the renderer starts plays a GIF on a layer: two passes in order, one first frame reported, and the
    /// window server shows it.
    fn layer_checks(monitor: &MonitorInfo, scratch: &Scratch) {
        let file = scratch.gif("four", (64, 36), &[200; 4]);
        let surface = attach(monitor.rect);
        let playing = Arc::new(AtomicU32::new(0));
        let mut pump = start(&surface, &file, monitor.rect, Arc::clone(&playing));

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
        shows_picture(&mut *pump, &surface, "the GIF playing");

        let view = view_of(&surface);
        pump.close();
        assert_eq!(
            sublayers(&view_layer(&view)).len(),
            0,
            "closing takes the layers out of the view"
        );
        eprintln!("macos_present: layer checks passed");
    }

    /// Starts the built-in renderer through the start the renderer process uses.
    fn start(
        surface: &DesktopSurface,
        file: &path::Path,
        rect: RectPx,
        playing: Arc<AtomicU32>,
    ) -> Box<dyn SurfacePump> {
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
        started.pump.expect("the engine has a pump")
    }

    /// Runs the loop until `look` answers `true`, handing the pump its wakes and timers, and fails when it does not
    /// within [`LIMIT`].
    fn run_until<P: SurfacePump + ?Sized>(pump: &mut P, what: &str, mut look: impl FnMut(&P) -> (bool, String)) {
        let running = event_loop();
        let timers = running.timers();
        timers.set(TICK, 10);
        // A loop that ran before took the frame timer with it when it ended: a wake arms it again.
        pump.on_wake();
        let since = Instant::now();
        let mut done = false;
        let mut seen = String::new();
        let end = running.run(|event| match event {
            LoopEvent::Wake => {
                pump.on_wake();
                Flow::Continue
            }
            LoopEvent::Timer(TICK) => {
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

    fn view_of(surface: &DesktopSurface) -> Retained<NSView> {
        let address = usize::try_from(surface.native_handle()).expect("a pointer fits");
        let view = ptr::with_exposed_provenance_mut::<NSView>(address);
        // SAFETY: the handle is the exposed address of the view the live surface owns, and this is the main thread.
        unsafe { Retained::retain(view) }.expect("the surface has a view")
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

    /// The number of the frame on the layer, read from the bytes of the image it holds; `None` without one.
    fn picture_number(surface: &DesktopSurface) -> Option<u32> {
        // SAFETY: on the main thread.
        let contents = unsafe { picture_layer(surface).contents() }?;
        // SAFETY: the renderer puts nothing but a CGImage into that layer, and `contents` keeps it alive here.
        let image = unsafe { &*Retained::as_ptr(&contents).cast::<CGImage>() };
        let provider = CGImage::data_provider(Some(image)).expect("the image has a provider");
        let bytes = CGDataProvider::data(Some(&provider))
            .expect("the image's bytes")
            .to_vec();
        Some(frame_number(&bytes))
    }

    /// The number a frame of [`Scratch::gif`] shows, read from its red and green channels (BGRA: bytes 2 and 1).
    fn frame_number(pixels: &[u8]) -> u32 {
        (u32::from(pixels[2]) + 35) / 70 + 4 * ((u32::from(pixels[1]) + 15).saturating_sub(20) / 30)
    }

    /// A folder of this process for the animations, removed when the run ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = env::temp_dir().join(format!("sucrose-macos-present-{}", process::id()));
            fs::create_dir_all(&dir).expect("the temporary folder can be written");
            Self(dir)
        }

        /// A GIF of flat colours of `size`, one delay per frame: frame `i` has red `(i % 4) * 70` and green
        /// `20 + (i / 4) * 30`, so up to 32 frames have a number of their own.
        fn gif(&self, name: &str, size: (u32, u32), delays_ms: &[u32]) -> PathBuf {
            let file = self.0.join(format!("{name}.gif"));
            let mut bytes = Vec::new();
            {
                let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
                encoder.set_repeat(Repeat::Infinite).expect("repeat");
                for (index, delay) in delays_ms.iter().enumerate() {
                    let red = u8::try_from(index % 4 * 70).expect("below 256");
                    let green = u8::try_from(20 + index / 4 * 30).expect("below 256");
                    let image = RgbaImage::from_pixel(size.0, size.1, Rgba([red, green, 160, 255]));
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

//! Theme pages in WKWebView over a desktop surface: what a page can do through the scheme, and the calls an engine
//! makes into it. A web view must be made on the process main thread, which the default harness never gives a test, so
//! this binary has its own `main` (`harness = false`). It runs only on a Mac and only with `--ignored`: it puts a window
//! on the desktop and needs the tone video of `xtask/data/macos-fixtures/MakeVideo.swift` in `target/macos-video`.

#[cfg(not(target_os = "macos"))]
#[allow(clippy::print_stderr, reason = "the run has to show that it skipped")]
fn main() {
    eprintln!("macos_page: skipped, macOS only");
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
        env, fs, io,
        path::{self, Path, PathBuf},
        process, ptr,
        rc::Rc,
        sync::{Arc, Mutex, PoisonError},
        thread,
        time::{Duration, Instant},
    };

    use block2::RcBlock;
    use objc2::{
        rc::{Retained, autoreleasepool},
        runtime::AnyObject,
    };
    use objc2_app_kit::NSView;
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::WKWebView;
    use sucrose_core::{compatible::DataGroup, settings::EngineType, theme::WallpaperType};
    use sucrose_engine::engine::{SurfaceHooks, SurfacePump};
    use sucrose_engine_web::{
        origin::{self, Origin},
        profile::ProfileKind,
    };
    use sucrose_engine_webkit::{
        engine,
        host::{Host, HostStart, Page},
    };
    use sucrose_ipc::protocol::{Assignment, InputSettings, PlaybackSettings, WebOptions};
    use sucrose_platform::{DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, RectPx};

    /// A run that never ends fails instead of hanging. Longer than every wait of the checks together.
    const WATCHDOG: Duration = Duration::from_secs(180);
    /// How long one wait for a page may take.
    const LIMIT: Duration = Duration::from_secs(40);
    /// The timer that looks at the page.
    const TICK: u32 = 1;
    /// A WebAssembly module with nothing in it: the magic number and version 1.
    const EMPTY_WASM: [u8; 8] = [0, b'a', b's', b'm', 1, 0, 0, 0];

    /// The page of the origin check. It reports through its title, one word per thing it tried.
    const ORIGIN_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>sucrose: starting</title>
<video id="video" muted playsinline></video>
<script type="module">
import { value } from './module.mjs';
window.imported = value;
</script>
<script>
const words = [];
function report(head) { document.title = head + ': ' + words.join(' '); }
async function check(name, run) {
  try { words.push(name + '=' + await run()); }
  catch (error) { words.push(name + '=error:' + error.name + ':' + String(error.message).replace(/ /g, '_')); }
  report('sucrose');
}
function play(video) {
  return new Promise(function (resolve, reject) {
    const started = Date.now();
    video.src = 'tone.mp4';
    video.play().catch(reject);
    const timer = setInterval(function () {
      if (video.currentTime > 0.5) { clearInterval(timer); resolve('playing'); }
      else if (video.error || Date.now() - started > 30000) {
        clearInterval(timer);
        resolve(video.error ? 'code' + video.error.code : 'stalled');
      }
    }, 100);
  });
}
window.addEventListener('load', async function () {
  await check('origin', async () => location.origin);
  await check('self', async () => (await fetch(location.href)).status);
  await check('static', async () => window.imported);
  await check('dynamic', async () => (await import('./module.mjs')).value);
  await check('fetch', async () => (await (await fetch('data.json')).json()).value);
  await check('wasm', async () => {
    const made = await WebAssembly.instantiateStreaming(fetch('empty.wasm'));
    return made.instance ? 'ok' : 'none';
  });
  await check('video', () => play(document.getElementById('video')));
  await check('range', async () => {
    const response = await fetch('range.bin', { headers: { Range: 'bytes=0-3' } });
    return response.status + ':' + (await response.text()).length;
  });
  await check('traversal', async () => {
    const base = 'sucrose-wallpaper://sucrose.wallpaper.engine/';
    const tried = ['..%2fsecret.txt', '%252e%252e/secret.txt', '..%5csecret.txt', 'secret%00.txt'];
    const answers = [];
    for (const path of tried) { answers.push((await fetch(base + path)).status); }
    return answers.join(',');
  });
  report('sucrose done');
});
</script>
"#;

    pub(super) fn run() {
        if !env::args().any(|argument| argument == "--ignored") {
            eprintln!("macos_page: skipped, it opens a wallpaper window and needs the tone video: run with --ignored");
            return;
        }
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("macos_page: timed out");
            process::exit(1);
        });
        // What the engine and the planner say is what a failure on a runner is read from, and one check reads it too.
        let log = Log::default();
        let writer = log.clone();
        tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .init();

        origin_checks(&log);
        call_checks();
    }

    /// A page of a theme folder loads through the scheme and can do what a theme page does: read its own files, run
    /// modules and WebAssembly, play a video by ranges, and reach nothing outside its folder.
    fn origin_checks(log: &Log) {
        let video = tone_video();
        let scratch = Scratch::new("origin");
        let theme = scratch.0.join("theme ü");
        // A path the address has to escape: spaces, a percent sign, a number sign and letters beyond ASCII.
        let pages = theme.join("pages ü");
        fs::create_dir_all(&pages).expect("create the theme folder");
        let page = pages.join("index 100%#.html");
        fs::write(&page, ORIGIN_PAGE).expect("write the page");
        fs::write(pages.join("module.mjs"), "export const value = 'module';\n").expect("write the module");
        fs::write(pages.join("data.json"), r#"{"value":"data"}"#).expect("write the data");
        fs::write(pages.join("range.bin"), "0123456789").expect("write the data of the range request");
        fs::write(pages.join("empty.wasm"), EMPTY_WASM).expect("write the module");
        fs::copy(&video, pages.join("tone.mp4")).expect("copy the tone video");
        // Beside the theme folder: nothing of the page may reach it.
        fs::write(scratch.0.join("secret.txt"), "secret").expect("write the outside file");
        let address = origin::page_url_on(Origin::WebKit, &theme, &page.to_string_lossy());

        let surface = desktop();
        let loads = Arc::new(Mutex::new(Vec::new()));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let (loaded, asked) = (Arc::clone(&loads), Arc::clone(&calls));
        let host = Host::start(
            surface.native_handle(),
            &HostStart {
                roots: vec![theme.clone()],
                page: Page::Address(address.clone()),
                page_calls: Arc::new(move |url, status| {
                    lock(&asked).push((url.to_owned(), status));
                    Vec::new()
                }),
                on_loaded: Arc::new(move |url, status| lock(&loaded).push((url.to_owned(), status))),
                document_start_script: None,
                page_volume_shim: None,
            },
        )
        .unwrap_or_else(|error| panic!("cannot start the web view: {error}"));
        let web_view = web_view_of(&surface);

        let title = wait_for("the report of the page", || {
            let title = title_of(&web_view);
            (title.starts_with("sucrose done:"), title)
        });
        drop(web_view);
        host.close();

        eprintln!("macos_page: address={address}");
        eprintln!("macos_page: {title}");
        eprintln!("macos_page: loads={:?} page_calls={:?}", lock(&loads), lock(&calls));
        let text = log.text();
        let video_requests: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("path=/") && line.contains("tone.mp4"))
            .collect();
        for line in &video_requests {
            eprintln!("macos_page: video request {line}");
        }
        for word in [
            "origin=sucrose-wallpaper://sucrose.wallpaper.engine",
            "self=200",
            "static=module",
            "dynamic=module",
            "fetch=data",
            "wasm=ok",
            "video=playing",
            "range=206:4",
            "traversal=404,404,404,404",
        ] {
            assert!(
                title.split(' ').any(|part| part == word),
                "the page did not report {word}: {title}"
            );
        }
        assert_eq!(*lock(&loads), [(address.clone(), 200)], "one load, with status 200");
        assert_eq!(*lock(&calls), [(address, 200)], "the calls were asked for once");
        // The media element asked for parts of the video, not only for the whole file.
        assert!(
            video_requests.iter().any(|line| line.contains("status=206")),
            "no range request of the video was answered with 206: {video_requests:?}"
        );
        eprintln!("macos_page: origin checks passed");
    }

    /// The engine tells the page of the calls fixture what the other engines tell it, in the same order (WAPI-01,
    /// WAPI-02): the property calls in file order, the compatible calls in the legacy run order, a data push for the
    /// group that has a snapshot, and one property change.
    fn call_checks() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/sucrose/tests/fixtures/web-themes/calls");
        let theme = fs::canonicalize(&fixture)
            .unwrap_or_else(|error| panic!("no calls fixture at {}: {error}", fixture.display()));
        let surface = desktop();
        let shown = Arc::new(Mutex::new(0));
        let wanted = Arc::new(Mutex::new(Vec::new()));
        let (playing, asked) = (Arc::clone(&shown), Arc::clone(&wanted));
        let event_loop = event_loop();
        let hooks = SurfaceHooks {
            proxy: event_loop.proxy(),
            timers: event_loop.timers(),
            on_playing: Arc::new(move || *lock(&playing) += 1),
            on_data_wanted: Arc::new(move |groups| lock(&asked).extend(groups)),
        };
        drop(event_loop);
        let assignment = Assignment {
            slot: 0,
            monitor: "test".to_owned(),
            rect: [0, 0, 1, 1],
            source: theme.join("index.html").to_string_lossy().into_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Web,
            engine: EngineType::WebViewLive,
            theme_dir: theme.to_string_lossy().into_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Ephemeral,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: None,
        };
        let started = engine::start(surface.native_handle(), &assignment, hooks)
            .unwrap_or_else(|error| panic!("cannot start the engine: {error}"));
        let engine = started.engine;
        let mut pump = started.pump.expect("the engine has a pump");
        let web_view = web_view_of(&surface);

        let mut expected: Vec<String> = [
            "title", "press", "amount", "name", "enabled", "mode", "count", "secret", "picture", "tint",
        ]
        .iter()
        .map(|key| format!("property:{key}"))
        .collect();
        expected.extend(
            [
                "LoopMode",
                "ThemeType",
                "SystemTheme",
                "ShuffleMode",
                "StretchMode",
                "VolumeLevel",
            ]
            .iter()
            .map(|key| format!("compatible:{key}")),
        );
        let mut calls = Calls::default();
        let mut wait_for_calls = |count: usize, what: &str, pump: &mut Box<dyn SurfacePump>| {
            wait_for(what, || {
                // No loop delivered the wakes of the handle between two waits.
                pump.on_wake();
                let seen = calls.ask(&web_view);
                (seen.len() >= count, seen.join(","))
            })
        };
        let loaded = wait_for_calls(expected.len(), "calls after the load", &mut pump);
        eprintln!("macos_page: after the load {loaded}");
        assert_eq!(loaded, expected.join(","), "the calls after the load");

        engine.push_data(vec![(DataGroup::Date, r#"{"Day":1}"#.to_owned())]);
        expected.extend(
            [
                "LoopMode",
                "ThemeType",
                "SystemDate",
                "SystemTheme",
                "ShuffleMode",
                "StretchMode",
                "VolumeLevel",
            ]
            .iter()
            .map(|key| format!("compatible:{key}")),
        );
        let pushed = wait_for_calls(expected.len(), "calls after a data push", &mut pump);
        eprintln!("macos_page: after the push {pushed}");
        assert_eq!(pushed, expected.join(","), "the calls of a data push");

        engine
            .apply_property("amount", r#"{"type":"slider","value":2.5}"#)
            .expect("a theme page has a property listener");
        expected.push("property:amount".to_owned());
        let changed = wait_for_calls(expected.len(), "call after a property change", &mut pump);
        assert_eq!(changed, expected.join(","), "the call of a property change");

        drop(web_view);
        pump.close();
        eprintln!("macos_page: playing={} data_wanted={:?}", lock(&shown), lock(&wanted));
        assert_eq!(*lock(&shown), 1, "playing is told once");
        assert_eq!(
            *lock(&wanted),
            [
                DataGroup::Bios,
                DataGroup::Date,
                DataGroup::Memory,
                DataGroup::Processor,
                DataGroup::Motherboard
            ],
            "the groups the fixture asks for"
        );
        eprintln!("macos_page: call checks passed");
    }

    /// Reads the calls the fixture page recorded. The answer of a script comes later, so each look takes the last
    /// answer and asks again.
    #[derive(Default)]
    struct Calls {
        last: Rc<RefCell<Vec<String>>>,
    }

    impl Calls {
        /// The calls as `kind:key`, without what the page records of pauses.
        fn ask(&mut self, web_view: &WKWebView) -> Vec<String> {
            let last = Rc::clone(&self.last);
            let done = RcBlock::new(move |value: *mut AnyObject, _error: *mut NSError| {
                // SAFETY: WebKit passes null or the value of the script, which lives for the length of the call.
                let text = unsafe { value.as_ref() }.and_then(|value| value.downcast_ref::<NSString>());
                if let Some(text) = text {
                    *last.borrow_mut() = text
                        .to_string()
                        .split(',')
                        .filter(|call| !call.is_empty() && !call.starts_with("lifecycle:"))
                        .map(str::to_owned)
                        .collect();
                }
            });
            let script = NSString::from_str("(window.__calls || []).map(c => c.kind + ':' + c.key).join(',')");
            // SAFETY: main thread; the string is copied and the block is copied until it was called.
            unsafe { web_view.evaluateJavaScript_completionHandler(&script, Some(&done)) };
            self.last.borrow().clone()
        }
    }

    /// The loop of the main thread, for one wait (a loop runs once).
    fn event_loop() -> EventLoop {
        EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"))
    }

    /// A desktop surface on the primary monitor.
    fn desktop() -> DesktopSurface {
        // The application has to be set up before a window can be made.
        drop(event_loop());
        let monitors = sucrose_platform::current().monitors();
        let primary: RectPx = monitors
            .iter()
            .find(|monitor| monitor.primary)
            .unwrap_or_else(|| panic!("no primary monitor in {monitors:?}"))
            .rect;
        DesktopSurface::attach(primary).unwrap_or_else(|error| panic!("cannot attach: {error}"))
    }

    /// Runs the loop until `look` answers `true`, and returns what it saw then.
    fn wait_for(what: &str, mut look: impl FnMut() -> (bool, String)) -> String {
        let running = event_loop();
        let timers = running.timers();
        timers.set(TICK, 100);
        let since = Instant::now();
        let mut seen = String::new();
        let mut late = false;
        let end = running.run(|event| {
            if !matches!(event, LoopEvent::Timer(TICK)) {
                return Flow::Continue;
            }
            let (done, now) = autoreleasepool(|_| look());
            seen = now;
            late = !done && since.elapsed() > LIMIT;
            if done || late {
                timers.kill(TICK);
                Flow::Exit
            } else {
                Flow::Continue
            }
        });
        assert!(!late, "after {LIMIT:?} still no {what}: {seen}");
        assert_eq!(end, LoopEnd::Quit);
        seen
    }

    /// The web view the host put into the surface's view.
    fn web_view_of(surface: &DesktopSurface) -> Retained<WKWebView> {
        let address = usize::try_from(surface.native_handle()).expect("a pointer fits");
        // SAFETY: the handle is the exposed address of the view the live surface owns, and this is the main thread.
        let view = unsafe { &*ptr::with_exposed_provenance::<NSView>(address) };
        view.subviews()
            .iter()
            .find_map(|child| child.downcast::<WKWebView>().ok())
            .expect("the host put a web view into the surface")
    }

    fn title_of(web_view: &WKWebView) -> String {
        // SAFETY: main thread; a plain getter of the live web view.
        unsafe { web_view.title() }
            .map(|title| title.to_string())
            .unwrap_or_default()
    }

    fn lock<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        value.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What was logged, kept to be read by a check and written to stderr as it comes.
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);

    impl Log {
        fn text(&self) -> String {
            String::from_utf8_lossy(&lock(&self.0)).into_owned()
        }
    }

    impl io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            lock(&self.0).extend_from_slice(bytes);
            io::stderr().write_all(bytes)?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            io::stderr().flush()
        }
    }

    /// The tone video of `MakeVideo.swift` (6 s, H.264 and AAC).
    fn tone_video() -> PathBuf {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/macos-video/tone.mp4");
        assert!(
            file.is_file(),
            "no tone video at {}: swiftc -swift-version 5 -O xtask/data/macos-fixtures/MakeVideo.swift -o <program>, \
             then <program> target/macos-video, writes it",
            file.display()
        );
        path::absolute(file).expect("the fixture has a path")
    }

    /// A folder of this process, removed when the check ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = env::temp_dir().join(format!("sucrose-macos-page-{name}-{}", process::id()));
            let _ = fs::remove_dir_all(&dir);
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

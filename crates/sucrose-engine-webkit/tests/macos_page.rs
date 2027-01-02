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
#[allow(
    clippy::print_stdout,
    reason = "a child of the teardown check tells the run that its page is there"
)]
#[allow(unsafe_code)]
mod macos {
    use std::{
        cell::RefCell,
        collections::BTreeMap,
        env, fs,
        io::{self, BufRead, BufReader, Write},
        net::{TcpListener, TcpStream},
        path::{self, Path, PathBuf},
        process::{self, Child, Command, Stdio},
        ptr,
        rc::Rc,
        sync::{Arc, Mutex, PoisonError},
        thread,
        time::{Duration, Instant},
    };

    use block2::RcBlock;
    use objc2::{
        MainThreadOnly, msg_send,
        rc::{Retained, autoreleasepool},
        runtime::{AnyObject, Bool, NSObjectProtocol},
        sel,
    };
    use objc2_app_kit::{NSApplication, NSView};
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::WKWebView;
    use sucrose_core::{compatible::DataGroup, paths::DATA_DIR_ENV, settings::EngineType, theme::WallpaperType};
    use sucrose_engine::{
        Engine, PauseLevel,
        engine::{SurfaceHooks, SurfacePump},
    };
    use sucrose_engine_web::{
        origin::{self, Origin},
        pages,
        profile::{self, ProfileKind, ProfileLease},
        youtube,
    };
    use sucrose_engine_webkit::{
        engine,
        host::{CaptureSwitch, Host, HostStart, Page, capture_switch, new_identifier},
        store::{self, DataStore},
    };
    use sucrose_ipc::protocol::{Assignment, InputSettings, PlaybackSettings, WebOptions};
    use sucrose_platform::{
        DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, RectPx,
        input::{InputEvent, MouseButton},
        macos::window_server_windows,
    };

    /// A run that never ends fails instead of hanging: below the 12 minutes its CI step has.
    const WATCHDOG: Duration = Duration::from_secs(480);
    /// How long one check may take, so that a hang names its check. Wide: the hosted Intel images are slow, and a check
    /// loads up to eight pages.
    const CHECK_LIMIT: Duration = Duration::from_secs(120);
    /// How long the WebKit processes of an ended renderer may stay.
    const GONE_WITHIN: Duration = Duration::from_secs(10);
    /// How long what a command does may take to show in the page.
    const COMES_WITHIN: Duration = Duration::from_secs(15);
    /// The check that runs, for the watchdog.
    static CHECK: Mutex<Option<(&str, Instant)>> = Mutex::new(None);
    /// What the last wait saw, for the watchdog: a main thread that hangs cannot say it.
    static SEEN: Mutex<String> = Mutex::new(String::new());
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
        let arguments: Vec<String> = env::args().collect();
        if !arguments.iter().any(|argument| argument == "--ignored") {
            eprintln!("macos_page: skipped, it opens a wallpaper window and needs the tone video: run with --ignored");
            return;
        }
        if let Some(at) = arguments.iter().position(|argument| argument == "--child") {
            child(&arguments[at + 1], Path::new(&arguments[at + 2]));
            return;
        }
        // No page of this run reads or writes a real data folder.
        let data = Scratch::new("data");
        // SAFETY: the first thing this process does: no other thread of it reads or writes the environment yet.
        unsafe { env::set_var(DATA_DIR_ENV, &data.0) };
        watch(WATCHDOG);
        // What the engine and the planner say is what a failure on a runner is read from, and checks read it too.
        let log = start_log();
        // The WebKit processes that are not of this run.
        let before = webkit_processes();

        teardown_checks();
        begin("origin");
        origin_checks(&log);
        begin("call");
        call_checks();
        settings_checks();
        store_checks();
        refusal_checks(&log);
        capture_checks(&log);
        type_checks(&log);
        youtube_checks();
        certificate_checks(&log);
        player_frame_checks();
        player_property_checks();
        pause_checks();
        volume_checks();
        loop_checks();
        input_checks();
        crash_checks(&before);
    }

    /// Ends the process when the run or the check that runs takes too long.
    fn watch(longest: Duration) {
        let since = Instant::now();
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_millis(500));
                if since.elapsed() > longest {
                    eprintln!("macos_page: timed out, the last wait saw {}", lock(&SEEN));
                    process::exit(1);
                }
                if let Some((name, begun)) = *lock(&CHECK)
                    && begun.elapsed() > CHECK_LIMIT
                {
                    eprintln!(
                        "macos_page: the {name} check timed out after {CHECK_LIMIT:?}, the last wait saw {}",
                        lock(&SEEN)
                    );
                    process::exit(1);
                }
            }
        });
    }

    /// The check `name` begins now.
    fn begin(name: &'static str) {
        *lock(&CHECK) = Some((name, Instant::now()));
    }

    fn start_log() -> Log {
        let log = Log::default();
        let writer = log.clone();
        tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .init();
        log
    }

    /// The page of the teardown check: it says what it found of an earlier run and leaves a value behind.
    const KEEPING_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>starting</title>
<script>
const found = localStorage.getItem('sucrose-test');
localStorage.setItem('sucrose-test', 'stored');
document.title = 'kept seen=' + found;
</script>
"#;

    /// A renderer of its own: the engine with the persistent profile. It says when its page is there, waits for the word
    /// of the run, closes its page and ends; the run kills the second one instead.
    fn child(mode: &str, theme: &Path) {
        watch(CHECK_LIMIT);
        let log = start_log();
        let surface = desktop();
        let (engine, mut pump) = start_engine(&surface, theme, ProfileKind::Persistent);
        let web_view = web_view_of(&surface);
        let title = wait_for("the page of the child", || {
            pump.on_wake();
            let title = title_of(&web_view);
            (title.starts_with("kept "), title)
        });
        assert!(
            log.text().contains("kind=Persistent"),
            "the child did not get the persistent store"
        );
        println!("child ready {title}");
        io::stdout().flush().expect("tell the run");
        let mut word = String::new();
        io::stdin().read_line(&mut word).expect("wait for the run");
        assert_eq!(mode, "close", "the run kills this child");
        drop(web_view);
        pump.close();
        drop(engine);
        // What the page stored is on its way to WebKit's network process.
        settle(Duration::from_secs(2));
    }

    /// The WebKit processes that run, by their process id. macOS starts them through launchd, so they are children of
    /// nobody that could be asked.
    fn webkit_processes() -> BTreeMap<u32, String> {
        let output = Command::new("/bin/ps")
            .args(["-axo", "pid=,comm="])
            .output()
            .expect("ps runs");
        assert!(output.status.success(), "ps: {}", output.status);
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let (pid, program) = line.trim_start().split_once(' ')?;
                let name = program.trim().rsplit('/').next()?;
                let webkit = [
                    "com.apple.WebKit.WebContent",
                    "com.apple.WebKit.GPU",
                    "com.apple.WebKit.Networking",
                ];
                webkit
                    .contains(&name)
                    .then(|| Some((pid.parse().ok()?, name.to_owned())))?
            })
            .collect()
    }

    /// The processes of `now` that are not in `then`.
    fn new_since(then: &BTreeMap<u32, String>, now: BTreeMap<u32, String>) -> BTreeMap<u32, String> {
        now.into_iter().filter(|(pid, _)| !then.contains_key(pid)).collect()
    }

    /// A renderer that closed its page and ended, and one that was killed, leave no WebKit process behind and do not keep
    /// the persistent profile; what the first one stored is there for the second.
    fn teardown_checks() {
        let scratch = Scratch::new("teardown");
        let (data, theme) = (scratch.0.join("data"), scratch.0.join("theme"));
        fs::create_dir_all(&theme).expect("create the theme folder");
        fs::write(theme.join("index.html"), KEEPING_PAGE).expect("write the page");

        for (mode, seen) in [("close", "kept seen=null"), ("kill", "kept seen=stored")] {
            begin("teardown");
            let before = webkit_processes();
            let mut child = Command::new(env::current_exe().expect("this binary"))
                .args(["--ignored", "--child", mode])
                .arg(&theme)
                .env(DATA_DIR_ENV, &data)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("start the child");
            let ready = ready_line(&mut child);
            let its_own = new_since(&before, webkit_processes());
            eprintln!("macos_page: teardown {mode}: {ready}, its WebKit processes {its_own:?}");
            assert!(
                its_own.values().any(|name| name.ends_with(".WebContent")),
                "the child has no web content process"
            );
            if mode == "close" {
                let mut input = child.stdin.take().expect("its input");
                input.write_all(b"close\n").expect("tell the child to close");
                drop(input);
                let status = child.wait().expect("the child ends");
                assert!(status.success(), "the child ended with {status}");
            } else {
                child.kill().expect("kill the child");
                child.wait().expect("the child is gone");
            }
            let since = Instant::now();
            // Every one that was not there before the renderer, also one WebKit started after the page was there.
            let left = loop {
                let left = new_since(&before, webkit_processes());
                if left.is_empty() || since.elapsed() > GONE_WITHIN {
                    break left;
                }
                thread::sleep(Duration::from_millis(200));
            };
            eprintln!(
                "macos_page: teardown {mode}: left after {} ms: {left:?}",
                since.elapsed().as_millis()
            );
            assert!(
                left.is_empty(),
                "WebKit processes outlived the renderer ({mode}): {left:?}"
            );
            let (lease, _) = stored(&data, 0, ProfileKind::Persistent);
            assert_eq!(
                lease.kind,
                ProfileKind::Persistent,
                "the profile is still locked ({mode})"
            );
            assert!(ready.ends_with(seen), "{mode}: {ready}, expected {seen}");
        }
        eprintln!("macos_page: teardown checks passed");
    }

    /// The line the child prints once its page is there.
    fn ready_line(child: &mut Child) -> String {
        let output = BufReader::new(child.stdout.take().expect("its output"));
        output
            .lines()
            .map_while(Result::ok)
            .find(|line| line.starts_with("child ready "))
            .unwrap_or_else(|| panic!("the child said nothing, it ended with {:?}", child.wait()))
    }

    /// The profile folder and the data store the engine would take for the data folder `data`.
    fn stored(data: &Path, slot: u8, wanted: ProfileKind) -> (ProfileLease, DataStore) {
        let lease = profile::acquire(
            &data.join("Web"),
            "WebKit",
            &data.join("Cache").join("WebEphemeral"),
            slot,
            wanted,
            Duration::ZERO,
        )
        .expect("a profile folder");
        let data_store = DataStore::for_lease(Some(&lease), new_identifier);
        (lease, data_store)
    }

    /// The web view gets the user agent and the developer setting.
    fn settings_checks() {
        begin("settings");
        let scratch = Scratch::new("settings");
        let surface = desktop();
        let (_, address) = theme_in(&scratch.0, &[("index.html", "<!doctype html><title>settings</title>")]);
        for (user_agent, developer_mode) in [("Sucrose/0.0 (macos_page) SucroseWebKit", true), ("", false)] {
            let mut start = plain(&scratch.0, &address);
            user_agent.clone_into(&mut start.user_agent);
            start.developer_mode = developer_mode;
            let shown = show(&surface, start);
            let seen = evaluate(&shown.web_view, "navigator.userAgent");
            // SAFETY: main thread; a plain getter of the live web view.
            let inspectable = unsafe { shown.web_view.isInspectable() };
            eprintln!("macos_page: settings user_agent={seen:?} inspectable={inspectable}");
            if user_agent.is_empty() {
                assert!(seen.contains("AppleWebKit"), "not WebKit's own user agent: {seen}");
            } else {
                assert_eq!(seen, user_agent);
            }
            assert_eq!(inspectable, developer_mode);
            shown.close();
        }
        eprintln!("macos_page: settings checks passed");
    }

    /// What a page stores stays with the persistent store of its data folder, and nowhere else.
    fn store_checks() {
        begin("store");
        let scratch = Scratch::new("store");
        let surface = desktop();
        let (first, second) = (scratch.0.join("first"), scratch.0.join("second"));
        let (_, address) = theme_in(&scratch.0, &[("index.html", KEEPING_PAGE)]);
        let open = |data_store: DataStore| {
            let mut start = plain(&scratch.0, &address);
            start.data_store = data_store;
            let shown = show(&surface, start);
            let title = wait_for("the report of the page", || {
                let title = title_of(&shown.web_view);
                (title.starts_with("kept "), title)
            });
            (shown, title)
        };
        let visit = |name: &str, data: &Path, wanted: ProfileKind, expected: &str| {
            let (lease, data_store) = stored(data, 0, wanted);
            let (shown, title) = open(data_store);
            eprintln!("macos_page: store {name}: {:?} {title}", data_store.kind());
            assert_eq!(data_store.kind(), wanted, "{name}");
            assert_eq!(title, expected, "{name}");
            shown.close();
            drop(lease);
        };

        visit("new folder", &first, ProfileKind::Persistent, "kept seen=null");
        visit("the same folder", &first, ProfileKind::Persistent, "kept seen=stored");
        visit("another folder", &second, ProfileKind::Persistent, "kept seen=null");
        visit("not persistent", &first, ProfileKind::Ephemeral, "kept seen=null");

        let identifier = fs::read_to_string(first.join("Web").join("WebKit").join(store::FILE)).expect("Store.id");
        assert!(store::parse(&identifier).is_some(), "Store.id holds no identifier");

        // Two at once: the second renderer finds the lock held and keeps nothing.
        let (holder, held) = stored(&first, 0, ProfileKind::Persistent);
        let (one, title) = open(held);
        assert_eq!(title, "kept seen=stored");
        let (other, kept_nothing) = stored(&first, 1, ProfileKind::Persistent);
        assert_eq!(kept_nothing, DataStore::Ephemeral, "the second holds no store");
        let (two, title) = open(kept_nothing);
        eprintln!("macos_page: store second renderer: {title}");
        assert_eq!(title, "kept seen=null");
        two.close();
        one.close();
        drop((holder, other));
        eprintln!("macos_page: store checks passed");
    }

    /// The page of the refusal check: what a page does not get, and what it could open beside itself. A refusal says who
    /// answered: Sucrose's script by its own words, or WebKit. It asks for no microphone and no camera, which a page may
    /// have and which macOS would ask a person about.
    const REFUSED_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>asking</title>
<body></body>
<script>
const words = [];
// The title says how far the page is, so a request that hangs is named.
function say(word) { words.push(word); document.title = 'asking ' + words.join(' '); }
function refusal(error) {
  const ours = String(error.message).startsWith('A wallpaper gets no ');
  return 'refused:' + error.name + ':' + (ours ? 'script' : 'webkit');
}
function answer(run) {
  return new Promise(function (resolve) {
    const late = setTimeout(function () { resolve('pending'); }, 10000);
    function done(word) { clearTimeout(late); resolve(word); }
    try {
      run().then(function () { done('granted'); }, function (error) { done(refusal(error)); });
    } catch (error) {
      done(refusal(error));
    }
  });
}
function fromFrame() {
  return new Promise(function (resolve) {
    const late = setTimeout(function () { resolve('pending'); }, 10000);
    window.addEventListener('message', function (event) {
      clearTimeout(late);
      resolve(event.data.name ? refusal(event.data) : event.data);
    });
    const frame = document.createElement('iframe');
    frame.src = 'frame.html';
    document.body.appendChild(frame);
  });
}
window.addEventListener('load', async function () {
  say('alert=' + (alert('sucrose') === undefined ? 'returned' : 'other'));
  say('confirm=' + confirm('sucrose'));
  say('prompt=' + prompt('sucrose'));
  say('open=' + (window.open('frame.html') === null ? 'null' : 'window'));
  say('devices=' + (navigator.mediaDevices ? 'there' : 'missing'));
  say('screen=' + await answer(() => navigator.mediaDevices.getDisplayMedia()));
  say('frame=' + await fromFrame());
  say('fullscreen=' + await answer(() => document.documentElement.requestFullscreen()));
  const link = document.createElement('a');
  link.href = 'data.bin';
  link.download = 'data.bin';
  document.body.appendChild(link);
  link.click();
  await new Promise(resolve => setTimeout(resolve, 500));
  location.href = 'mailto:nobody@example.invalid';
  await new Promise(resolve => setTimeout(resolve, 500));
  document.title = 'refused done: ' + words.join(' ');
});
</script>
"#;

    /// The frame of the refusal check: it asks for the screen too.
    const REFUSED_FRAME: &str = r#"<!doctype html>
<script>
const refused = error => parent.postMessage({ name: error.name, message: error.message }, '*');
try {
  navigator.mediaDevices.getDisplayMedia().then(() => parent.postMessage('granted', '*'), refused);
} catch (error) {
  refused(error);
}
</script>
"#;

    /// A page asks for the screen, in itself and in a frame, and for the rest a wallpaper does not get, and every answer
    /// comes at once without a person.
    fn refusal_checks(log: &Log) {
        begin("refusal");
        let scratch = Scratch::new("refusal");
        let surface = desktop();
        let (_, address) = theme_in(
            &scratch.0,
            &[
                ("index.html", REFUSED_PAGE),
                ("frame.html", REFUSED_FRAME),
                ("data.bin", "data"),
            ],
        );
        let mark = log.text().len();
        let shown = show(&surface, plain(&scratch.0, &address));
        let title = wait_for("the answers to the page", || {
            let title = title_of(&shown.web_view);
            (title.starts_with("refused done:"), title)
        });
        eprintln!("macos_page: refusal {title}");
        let words: Vec<&str> = title.split(' ').collect();
        for word in ["alert=returned", "confirm=false", "prompt=null", "open=null"] {
            assert!(words.contains(&word), "the page did not get {word}: {title}");
        }
        let answer_to = |asked: &str| {
            let prefix = format!("{asked}=");
            words
                .iter()
                .find_map(|word| word.strip_prefix(prefix.as_str()))
                .unwrap_or("nothing")
        };
        for asked in ["screen", "frame", "fullscreen"] {
            let answer = answer_to(asked);
            assert!(
                answer.starts_with("refused:"),
                "{asked} was not refused, {answer}: {title}"
            );
        }
        // Told by the delegate, whose word can come after the title.
        let said = wait_for("both refusals in the log", || {
            let said = log.text().split_off(mark);
            let both = said.contains("a download of the page is refused")
                && said.contains("a navigation to another program is refused");
            (both, said)
        });
        // The page's line of defence is the script; the delegate only hears of a request that got past it, so this check
        // never exercises it (the switch of the view is the business of the capture check). WebKit gives a program without
        // a usage text and without a grant of macOS no navigator.mediaDevices at all (a person's Terminal; a runner's has
        // the grant), and then neither answers.
        let reached = said.contains("a page asked for the picture of the screen, refused");
        if answer_to("devices") == "there" {
            eprintln!("macos_page: refusal answered by the script, the request reached the delegate={reached}");
            for asked in ["screen", "frame"] {
                assert_eq!(answer_to(asked), "refused:NotAllowedError:script", "{asked}: {title}");
            }
            assert!(!reached, "a request got past the script to the delegate");
        } else {
            eprintln!("macos_page: refusal without navigator.mediaDevices, this run proves neither line of defence");
        }
        assert_eq!(*lock(&shown.loads), [(address, 200)], "the page stayed");
        // Last, because WebKit then counts the window as closing: the wallpaper stays all the same.
        let mark = log.text().len();
        evaluate(&shown.web_view, "window.close()");
        settle(Duration::from_millis(500));
        let asked = log.text().split_off(mark).contains("the page asked to be closed");
        let answer = evaluate(&shown.web_view, "1 + 1");
        eprintln!("macos_page: refusal window.close reached the delegate={asked}, the page answers {answer}");
        assert_eq!(answer, "2", "the page is gone");
        shown.close();
        eprintln!("macos_page: refusal checks passed");
    }

    /// The page of the capture check. Its title says what the screen function is in the page and in the empty document of
    /// a new frame, whether both have media devices, and what a request for each device gave.
    const CAPTURE_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>capture starting</title>
<body></body>
<script>
function screenOf(view) {
  const devices = view.navigator.mediaDevices;
  if (!devices || devices.getDisplayMedia === undefined) { return 'gone'; }
  return String(devices.getDisplayMedia).indexOf('A wallpaper gets no ') > 0 ? 'refusing' : 'open';
}
async function track(kind) {
  if (!navigator.mediaDevices) { return 'nodevices'; }
  try {
    const late = new Promise((_, failed) => setTimeout(() => failed(new Error('pending')), 15000));
    const stream = await Promise.race([navigator.mediaDevices.getUserMedia({ [kind]: true }), late]);
    const states = stream.getTracks().map(each => each.readyState).join('+');
    stream.getTracks().forEach(each => each.stop());
    return states;
  } catch (error) {
    return error.name === 'Error' ? error.message : error.name;
  }
}
window.addEventListener('load', async function () {
  // The empty document of a new frame, in which nothing is loaded.
  const frame = document.createElement('iframe');
  document.body.appendChild(frame);
  const inner = frame.contentWindow;
  const words = [
    'screen=' + screenOf(window),
    'frame=' + screenOf(inner),
    'devices=' + (navigator.mediaDevices ? 'there' : 'missing'),
    'framedevices=' + (inner.navigator.mediaDevices ? 'there' : 'missing'),
  ];
  words.push('audio=' + await track('audio'));
  words.push('video=' + await track('video'));
  document.title = (location.search ? 'without scripts ' : 'capture done ') + words.join(' ');
});
</script>
"#;

    /// A view whose pages have media devices: the screen function is Sucrose's refusing one in the page and never WebKit's
    /// own in the empty document of a new frame, and the microphone and the camera reach the page. The page is then loaded
    /// once more without Sucrose's scripts, which would hide what the switch of the view does by itself: with it alone
    /// neither document has the function. WebKit's own made-up devices stand in, for which it asks macOS nothing and then
    /// asks the delegate, so the check needs no permission row, no device and no person and is the same on every image.
    /// Where WebKit lacks the screen capture switch the host takes the devices from the view, and the check asks for that
    /// instead.
    fn capture_checks(log: &Log) {
        begin("capture");
        let scratch = Scratch::new("capture");
        let surface = desktop();
        let (_, address) = theme_in(
            &scratch.0,
            &[
                ("index.html", "<!doctype html><title>before</title>"),
                ("capture.html", CAPTURE_PAGE),
            ],
        );
        let shown = show(&surface, plain(&scratch.0, &address));
        // SAFETY: main thread; plain getters of the live view, whose preferences are the ones it reads.
        let preferences = unsafe { shown.web_view.configuration().preferences() };
        let devices_stay = capture_switch(
            preferences.respondsToSelector(sel!(_setScreenCaptureEnabled:)),
            preferences.respondsToSelector(sel!(_setMediaDevicesEnabled:)),
        ) == CaptureSwitch::Screen;
        if devices_stay {
            // Safari's own switches for its tests; they hold for the documents that are loaded after them.
            // SAFETY: main thread; each message takes one BOOL and returns nothing. A WebKit without one of them ends the
            // check here.
            unsafe {
                let () = msg_send![&*preferences, _setMediaDevicesEnabled: Bool::YES];
                let () = msg_send![&*preferences, _setMockCaptureDevicesEnabled: Bool::YES];
                // A page that another window covers would wait for ever.
                let () = msg_send![&*preferences, _setGetUserMediaRequiresFocus: Bool::NO];
            }
        }
        let mark = log.text().len();
        evaluate(&shown.web_view, "location.href = 'capture.html'");
        let title = wait_for("the answers of the capture page", || {
            let title = title_of(&shown.web_view);
            (title.starts_with("capture done "), title)
        });
        eprintln!("macos_page: {title}");
        let words: Vec<&str> = title.split(' ').collect();
        if devices_stay {
            for word in ["screen=refusing", "devices=there", "framedevices=there"] {
                assert!(words.contains(&word), "not {word}: {title}");
            }
            // Whether a script of an application runs in that document too is WebKit's choice.
            let frame = ["refusing", "gone"]
                .into_iter()
                .find(|word| words.contains(&format!("frame={word}").as_str()))
                .unwrap_or_else(|| panic!("an empty frame has the screen: {title}"));
            eprintln!("macos_page: capture screen page=refusing frame={frame} mediaDevices=there");
            for word in ["audio=live", "video=live"] {
                assert!(words.contains(&word), "not {word}: {title}");
            }
            wait_for("the delegate's word in the log", || {
                let said = log.text().split_off(mark);
                (said.contains("a page gets the camera or the microphone"), said)
            });
            eprintln!("macos_page: capture made-up devices audio=live video=live delegate=asked");
            // SAFETY: main thread; the configuration is a copy that shares the controller of the live view, and the
            // documents loaded after this get none of its scripts.
            unsafe {
                shown
                    .web_view
                    .configuration()
                    .userContentController()
                    .removeAllUserScripts();
            }
            evaluate(&shown.web_view, "location.href = 'capture.html?bare'");
            let bare = wait_for("the answers of the capture page without Sucrose's scripts", || {
                let title = title_of(&shown.web_view);
                (title.starts_with("without scripts "), title)
            });
            eprintln!("macos_page: {bare}");
            for word in ["screen=gone", "frame=gone", "devices=there", "framedevices=there"] {
                assert!(
                    bare.split(' ').any(|said| said == word),
                    "the switch alone, not {word}: {bare}"
                );
            }
            eprintln!("macos_page: capture screen by the switch alone page=gone frame=gone mediaDevices=there");
        } else {
            for word in ["devices=missing", "framedevices=missing"] {
                assert!(words.contains(&word), "not {word}: {title}");
            }
            eprintln!("macos_page: capture no page of this view has devices");
        }
        shown.close();
        eprintln!("macos_page: capture checks passed");
    }

    /// A first page of a type WebKit cannot show is a failed page: the engine hears of it and the view is shown. Once a
    /// page is there, a way to such a file changes nothing.
    fn type_checks(log: &Log) {
        begin("type");
        let scratch = Scratch::new("type");
        let surface = desktop();
        let (_, address) = theme_in(
            &scratch.0,
            &[
                ("index.html", "<!doctype html><title>type</title>"),
                ("page.bin", "data"),
            ],
        );
        let unshown = address.replace("index.html", "page.bin");
        let line_of = |mark: usize, words: &str| {
            let said = log.text().split_off(mark);
            said.lines()
                .find(|line| line.contains(words))
                .unwrap_or_default()
                .to_owned()
        };

        let mark = log.text().len();
        let first = show_any(&surface, plain(&scratch.0, &unshown));
        let failure = line_of(mark, "page load failed");
        let alpha = first.web_view.alphaValue();
        eprintln!(
            "macos_page: type first: loads={:?} alpha={alpha} {failure}",
            lock(&first.loads)
        );
        assert_eq!(*lock(&first.loads), [(String::new(), 0)], "one failed load");
        assert!(
            failure.contains("domain=WebKitErrorDomain") && failure.contains("code=102"),
            "not stopped by the policy: {failure}"
        );
        assert!(alpha > 0.99, "the view stays transparent");
        first.close();

        let page = show(&surface, plain(&scratch.0, &address));
        let mark = log.text().len();
        evaluate(&page.web_view, "location.href = 'page.bin'");
        let given_up = wait_for("the load that is given up", || {
            let line = line_of(mark, "a load was given up");
            (!line.is_empty(), line)
        });
        eprintln!("macos_page: type later: loads={:?} {given_up}", lock(&page.loads));
        assert!(given_up.contains("code=102"), "given up for another reason: {given_up}");
        assert_eq!(*lock(&page.loads), [(address, 200)], "the page stayed");
        assert_eq!(evaluate(&page.web_view, "document.title"), "type");
        page.close();
        eprintln!("macos_page: type checks passed");
    }

    /// Runs before the YouTube page's own script and takes the address of every script element the page makes, so the
    /// player of YouTube is never asked for: the page is there and nothing comes from the network.
    const NO_PLAYER: &str = r"(function () {
  window.held_back = [];
  Object.defineProperty(HTMLScriptElement.prototype, 'src', {
    configurable: false,
    enumerable: true,
    get: function () { return ''; },
    set: function (address) { window.held_back.push(String(address)); }
  });
})();";

    /// Sucrose's YouTube page is loaded as the answer to its https address, and a reload of it, which the page does itself
    /// after a player error, loads the document again instead of asking the network. YouTube is not contacted.
    fn youtube_checks() {
        begin("youtube");
        let scratch = Scratch::new("youtube");
        let surface = desktop();
        let document = pages::youtube_document("https://www.youtube.com/watch?v=abc").expect("the document");
        let address = document.url().to_owned();
        assert!(address.starts_with("https://sucrose.wallpaper.engine/"), "{address}");
        let mut start = plain(&scratch.0, &address);
        start.page = Page::YouTube(document);
        start.document_start_script = Some(NO_PLAYER.to_owned());
        let shown = show(&surface, start);
        let asked = "[window.held_back.join(','), performance.getEntriesByType('resource').length, \
                     typeof window.forceReload, typeof window.before_reload].join(' ')";
        let first = evaluate(&shown.web_view, asked);
        eprintln!("macos_page: youtube loads={:?} {first}", lock(&shown.loads));
        assert_eq!(*lock(&shown.loads), [(address.clone(), 200)], "one load");
        let player = "https://www.youtube.com/iframe_api 0 function undefined";
        assert_eq!(first, player, "the page asked for its player and nothing was fetched");

        evaluate(&shown.web_view, "window.before_reload = 1");
        evaluate(&shown.web_view, "location.reload()");
        wait_for("the second load", || {
            let loads = lock(&shown.loads);
            (loads.len() > 1, format!("{loads:?}"))
        });
        // A third load would follow the second.
        settle(Duration::from_secs(3));
        let second = evaluate(&shown.web_view, asked);
        eprintln!("macos_page: youtube reload: loads={:?} {second}", lock(&shown.loads));
        assert_eq!(
            *lock(&shown.loads),
            [(address.clone(), 200), (address, 200)],
            "the reload is the document again"
        );
        assert_eq!(second, player, "not a new document of the YouTube page");
        shown.close();
        eprintln!("macos_page: youtube checks passed");
    }

    /// The settings of openssl for a certificate of 127.0.0.1, self-signed, also one whose time is over.
    const CERTIFICATE_SETTINGS: &str = "[req]
distinguished_name = name
x509_extensions = extensions
prompt = no
[name]
CN = 127.0.0.1
[extensions]
subjectAltName = IP:127.0.0.1
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature,keyEncipherment
extendedKeyUsage = serverAuth
[ca]
default_ca = own
[own]
database = index.txt
serial = serial
new_certs_dir = .
default_md = sha256
policy = anything
x509_extensions = extensions
[anything]
commonName = supplied
";

    /// An https server with a certificate of this test, killed when the check ends.
    struct Server {
        child: Child,
        address: String,
    }

    impl Server {
        /// `openssl s_server` in `folder`, which serves the files of that folder.
        fn start(folder: &Path, certificate: &str) -> Self {
            let port = TcpListener::bind("127.0.0.1:0")
                .and_then(|listener| listener.local_addr())
                .expect("a free port")
                .port();
            let child = Command::new("/usr/bin/openssl")
                .args([
                    "s_server",
                    "-accept",
                    &port.to_string(),
                    "-cert",
                    certificate,
                    "-key",
                    "key.pem",
                    "-WWW",
                ])
                .current_dir(folder)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .expect("openssl starts");
            let server = Self {
                child,
                address: format!("https://127.0.0.1:{port}/page.html"),
            };
            let since = Instant::now();
            while TcpStream::connect(("127.0.0.1", port)).is_err() {
                assert!(since.elapsed() < Duration::from_secs(10), "the server does not listen");
                thread::sleep(Duration::from_millis(100));
            }
            server
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    fn openssl(folder: &Path, arguments: &[&str]) {
        let output = Command::new("/usr/bin/openssl")
            .args(arguments)
            .current_dir(folder)
            .stdin(Stdio::null())
            .output()
            .expect("openssl runs");
        assert!(
            output.status.success(),
            "openssl {arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Writes the settings of openssl, a key and a self-signed certificate of 127.0.0.1 into `folder`.
    fn self_signed(folder: &Path) {
        fs::write(folder.join("settings.cnf"), CERTIFICATE_SETTINGS).expect("write the settings");
        openssl(
            folder,
            &[
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-keyout",
                "key.pem",
                "-out",
                "certificate.pem",
                "-days",
                "2",
                "-config",
                "settings.cnf",
            ],
        );
    }

    /// A document with the parts of YouTube's embed the rules know: the player with its video, a title and a caption in it,
    /// and controls and a panel next to it. More comes later, as in the real one. It tells the page that holds it what
    /// each part's display is.
    const PLAYER_FRAME: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>player</title>
<div id="player"><div id="holder">
  <div id="movie_player" class="html5-video-player">
    <div id="container" class="html5-video-container"><video id="video" class="video-stream html5-main-video"></video></div>
    <div id="title" class="ytp-chrome-top">title</div>
    <div id="caption" class="ytp-caption-window-container">caption</div>
  </div>
  <div id="player-controls">controls</div>
</div></div>
<div id="bottom-sheet-wrapper">panel</div>
<script>
setTimeout(function () {
  const inside = document.createElement('div');
  inside.id = 'late-inside';
  document.getElementById('movie_player').append(inside);
  const beside = document.createElement('div');
  beside.id = 'late-beside';
  document.getElementById('holder').append(beside);
}, 300);
setInterval(function () {
  const parts = ['movie_player', 'container', 'video', 'caption', 'title', 'player-controls', 'bottom-sheet-wrapper',
    'late-inside', 'late-beside'];
  parent.postMessage(parts.map(function (id) {
    const part = document.getElementById(id);
    return id + '=' + (part ? getComputedStyle(part).display : 'missing');
  }).join(' '), '*');
}, 100);
</script>
"#;

    /// Puts the frame at `address` into the page, beside a `movie_player` of the page's own, waits until the frame has all
    /// its parts and returns what it said a moment later, whether the page can reach into it, and the display of what the
    /// page's own `movie_player` holds.
    fn frame_in(shown: &Shown, address: &str) -> String {
        evaluate(
            &shown.web_view,
            &format!(
                "(function () {{
                   window.said = 'nothing';
                   window.addEventListener('message', function (event) {{ window.said = event.data; }});
                   document.body.insertAdjacentHTML('beforeend',
                     '<div id=\"movie_player\"><p id=\"own\">own</p></div><iframe id=\"frame\" src=\"{address}\"></iframe>');
                 }})()"
            ),
        );
        let since = Instant::now();
        loop {
            settle(Duration::from_millis(500));
            let said = evaluate(
                &shown.web_view,
                "[window.said, 'reachable=' + (document.getElementById('frame').contentDocument !== null), \
                 'own=' + getComputedStyle(document.getElementById('own')).display].join(' ')",
            );
            if !said.starts_with("nothing") && !said.contains("missing") {
                return said;
            }
            assert!(
                since.elapsed() < LIMIT,
                "the frame of {address} has not all its parts: {said}"
            );
        }
    }

    /// What hides YouTube's controls runs in a frame of another origin, which the page cannot reach into: the simulated
    /// YouTube page holds a frame of a server on this Mac, so nothing is asked of the network and YouTube is not contacted.
    /// The script is the product's, with that server's host in place of YouTube's; the product's own does nothing there.
    fn player_frame_checks() {
        begin("player frame");
        let scratch = Scratch::new("player-frame");
        let folder = &scratch.0;
        self_signed(folder);
        fs::write(folder.join("page.html"), PLAYER_FRAME).expect("write the player");
        let server = Server::start(folder, "certificate.pem");
        let surface = desktop();
        let start = |script: String| {
            let document = pages::youtube_document("https://www.youtube.com/watch?v=abc").expect("the document");
            let mut start = plain(folder, document.url());
            start.page = Page::YouTube(document);
            start.document_start_script = Some(NO_PLAYER.to_owned());
            start.player_frame_script = Some(script);
            start.allow_invalid_certificates = true;
            start
        };

        let shown = show(&surface, start(youtube::player_frame_script()));
        let untouched = frame_in(&shown, &server.address);
        eprintln!("macos_page: a frame of another host than YouTube's: {untouched}");
        assert_eq!(
            untouched,
            "movie_player=block container=block video=inline caption=block title=block player-controls=block \
             bottom-sheet-wrapper=block late-inside=block late-beside=block reachable=false own=block",
            "the script acted in a frame that is not YouTube's"
        );
        shown.close();

        // The page's own host is on the list too: the script leaves the page itself alone all the same.
        let script = youtube::player_frame_script_for(&["127.0.0.1", "sucrose.wallpaper.engine"]);
        let hidden = "movie_player=block container=block video=inline caption=block title=none player-controls=none \
                      bottom-sheet-wrapper=none late-inside=none late-beside=none reachable=false own=block";
        let shown = show(&surface, start(script));
        let first = frame_in(&shown, &server.address);
        eprintln!("macos_page: the player's frame: {first}");
        assert_eq!(first, hidden, "the rules do not hold in the player's frame");

        evaluate(&shown.web_view, "location.reload()");
        wait_for("the page again", || {
            let loads = lock(&shown.loads);
            (loads.len() > 1, format!("{loads:?}"))
        });
        let again = frame_in(&shown, &server.address);
        eprintln!("macos_page: the player's frame after a reload of the page: {again}");
        assert_eq!(again, hidden, "the rules are gone after a reload");
        shown.close();
        eprintln!("macos_page: player frame checks passed");
    }

    /// Runs before the YouTube page's own script: counts the animation frames the page asks for.
    const COUNT_FRAMES: &str = r"(function () {
  const ask = window.requestAnimationFrame;
  window.frames_asked = 0;
  window.requestAnimationFrame = function (callback) {
    window.frames_asked += 1;
    return ask.call(window, callback);
  };
})();";

    /// The rules YouTube's embed has for its body and its player, which fill its frame.
    const PLAYER_LAYOUT: &str = "<style>
html { overflow: hidden; }
body { position: absolute; margin: 0; width: 100%; height: 100%; overflow: hidden; background: #000; }
#player { width: 100%; height: 100%; }
</style>";

    /// The properties of a YouTube theme, as the engine sends them after a load, each with a value that is not its default.
    const PROPERTIES: &str = r"(function () {
  const values = {
    'scale': -5, 'saturate': 50, 'hue-rotate': 20, 'brightness': 25, 'contrast': -50, 'blur': 4, 'grayscale': 25,
    'sepia': 50, 'invert': 75, 'mirror': 2, 'animation': 0, 'playbackRate': 1.5, 'caption': true
  };
  for (const key in values) { SucrosePropertyListener(key, { value: values[key] }); }
})()";

    /// Stands in for YouTube's IFrame API: a frame takes the place of the page's `player` element, the player is ready
    /// when the frame is loaded, and what the page asks of the player is kept. `SOURCE` gives the frame its document.
    const FAKE_PLAYER: &str = r"(function () {
  window.told = [];
  window.YT = {
    PlayerState: { ENDED: 0, PLAYING: 1, PAUSED: 2, BUFFERING: 3, CUED: 5 },
    Player: function (id, options) {
      for (const name of ['setLoop', 'setPlaybackQuality', 'setVolume', 'mute', 'unMute', 'playVideo', 'pauseVideo',
        'setPlaybackRate', 'loadModule', 'setOption']) {
        this[name] = function () { window.told.push(name + ':' + JSON.stringify(Array.from(arguments))); };
      }
      this.getOption = function () { return [{ languageCode: 'xx', is_default: true }]; };
      const frame = document.createElement('iframe');
      frame.id = id;
      frame.setAttribute('frameborder', '0');
      frame.addEventListener('load', () => options.events.onReady({ target: this }));
      SOURCE
      document.getElementById(id).replaceWith(frame);
    }
  };
  onYouTubeIframeAPIReady();
})()";

    /// Where the properties of the picture went and what they do there: the page's own body and its frame, or the body and
    /// the player inside the frame where the page can reach into it. The place is in parts of the page's size.
    const PICTURE: &str = r"(function () {
  const frame = document.querySelector('iframe'), inside = frame.contentDocument;
  const [body, player] = inside ? [inside.body, inside.getElementById('player')] : [document.body, frame];
  const look = player.ownerDocument.defaultView, style = look.getComputedStyle(player);
  const at = player.getBoundingClientRect();
  return ['open=' + (inside !== null),
    'zoom=' + look.getComputedStyle(body).transform,
    'at=' + [at.left / innerWidth, at.top / innerHeight, at.width / innerWidth, at.height / innerHeight]
      .map(part => part.toFixed(2)).join(),
    'mirror=' + style.transform,
    'filter=' + style.filter].join(' | ');
})()";

    /// Gives the animation property each of its values and answers the name the player then has, with how many animations
    /// run there: none without the rules of that name in the player's own document.
    const ANIMATIONS: &str = r"(function () {
  const frame = document.querySelector('iframe'), inside = frame.contentDocument;
  const player = inside ? inside.getElementById('player') : frame;
  const seen = [];
  for (const value of [1, 2, 3, 4, 5, 0]) {
    SucrosePropertyListener('animation', { value: value });
    seen.push(player.ownerDocument.defaultView.getComputedStyle(player).animationName + ':' + player.getAnimations().length);
  }
  return seen.join(' ');
})()";

    /// The properties of a YouTube theme give the same picture whether the page can reach into the player's frame, as in
    /// CEF and WebView2, or not, as with YouTube in WKWebView, and no wait for the player asks for animation frames. The
    /// closed frame is one of a server on this Mac, the open one a document of the page itself; YouTube is not contacted.
    fn player_property_checks() {
        begin("player property");
        let scratch = Scratch::new("player-property");
        let folder = &scratch.0;
        self_signed(folder);
        fs::write(folder.join("page.html"), PLAYER_FRAME).expect("write the player");
        let server = Server::start(folder, "certificate.pem");
        let surface = desktop();

        let closed = format!("frame.src = '{}';", server.address);
        // The text is ASCII with line breaks and quotes, whose escapes are the same in JavaScript.
        let open = format!("frame.srcdoc = {:?};", format!("{PLAYER_LAYOUT}{PLAYER_FRAME}"));
        for (reached, source) in [(false, closed), (true, open)] {
            let document = pages::youtube_document("https://www.youtube.com/watch?v=abc").expect("the document");
            let mut start = plain(folder, document.url());
            start.page = Page::YouTube(document);
            start.document_start_script = Some(format!("{NO_PLAYER}\n{COUNT_FRAMES}"));
            start.allow_invalid_certificates = true;
            let shown = show(&surface, start);
            let frames = || evaluate(&shown.web_view, "window.frames_asked");

            // The engine's calls come after the load, before the player is there, and without a network it never comes.
            evaluate(&shown.web_view, PROPERTIES);
            settle(Duration::from_millis(500));
            let waiting = frames();
            eprintln!("macos_page: properties open={reached}: animation frames while no player is there: {waiting}");
            assert_eq!(waiting, "0", "the wait for the player asks for animation frames");

            evaluate(&shown.web_view, &FAKE_PLAYER.replace("SOURCE", &source));
            let since = Instant::now();
            let told = loop {
                settle(Duration::from_millis(500));
                let told = evaluate(&shown.web_view, "window.told.join(' ')");
                // The captions come last, half a second after their module is asked for.
                if told.contains("setOption") {
                    break told;
                }
                assert!(
                    since.elapsed() < LIMIT,
                    "the properties did not reach the player (open={reached}), it was told {told:?}"
                );
            };
            eprintln!("macos_page: properties open={reached}: the player was told {told}");
            for call in [
                "setPlaybackRate:[1.5]",
                r#"loadModule:["captions"]"#,
                r#"setOption:["captions","track",{"languageCode":"xx"}]"#,
            ] {
                assert!(told.contains(call), "the player was not told {call}: {told}");
            }

            let picture = evaluate(&shown.web_view, PICTURE);
            eprintln!("macos_page: properties {picture}");
            assert_eq!(
                picture,
                format!(
                    "open={reached} | zoom=matrix(0.5, 0, 0, 0.5, 0, 0) | at=0.25,0.25,0.50,0.50 | \
                     mirror=matrix(-1, 0, 0, 1, 0, 0) | filter=saturate(1.5) hue-rotate(20deg) brightness(1.25) \
                     contrast(0.5) blur(4px) grayscale(0.25) sepia(0.5) invert(0.75)"
                )
            );
            let own = evaluate(
                &shown.web_view,
                "[document.documentElement, document.body, document.querySelector('iframe')]\
                 .filter(part => part.className || part.style.length).length",
            );
            assert_eq!(
                own,
                if reached { "0" } else { "3" },
                "the page's own elements take the properties only for a closed frame"
            );

            let animations = evaluate(&shown.web_view, ANIMATIONS);
            eprintln!("macos_page: properties open={reached}: animations {animations}");
            assert_eq!(animations, "flip:1 pulse:1 shake:1 bounce:1 wiggle:1 Flat:0");

            settle(Duration::from_secs(1));
            let left = frames();
            eprintln!("macos_page: properties open={reached}: animation frames at the end: {left}");
            assert_eq!(left, "0", "an animation-frame loop is left");
            shown.close();
        }
        eprintln!("macos_page: player property checks passed");
    }

    /// Loads `address` with or without Allow invalid certificates and returns the status of the load and the title.
    fn visit_server(surface: &DesktopSurface, roots: &Path, address: &str, allow: bool) -> (i32, String) {
        let mut start = plain(roots, address);
        start.allow_invalid_certificates = allow;
        let shown = show_any(surface, start);
        let status = lock(&shown.loads).first().map_or(-1, |(_, status)| *status);
        // The title follows a load that went well; one that failed has none.
        let title = if status == 200 {
            wait_for("the title of the served page", || {
                let title = title_of(&shown.web_view);
                (!title.is_empty(), title)
            })
        } else {
            settle(Duration::from_millis(500));
            title_of(&shown.web_view)
        };
        shown.close();
        (status, title)
    }

    /// An invalid certificate is rejected by default and accepted with the setting (D-037).
    fn certificate_checks(log: &Log) {
        begin("certificate");
        let scratch = Scratch::new("certificate");
        let folder = &scratch.0;
        fs::write(folder.join("page.html"), "<!doctype html><title>served</title>").expect("write the page");
        fs::write(folder.join("index.txt"), "").expect("write the empty index");
        fs::write(folder.join("serial"), "01\n").expect("write the serial number");
        self_signed(folder);
        openssl(
            folder,
            &[
                "req",
                "-new",
                "-key",
                "key.pem",
                "-out",
                "request.csr",
                "-config",
                "settings.cnf",
            ],
        );
        openssl(
            folder,
            &[
                "ca",
                "-batch",
                "-selfsign",
                "-config",
                "settings.cnf",
                "-keyfile",
                "key.pem",
                "-in",
                "request.csr",
                "-out",
                "expired.pem",
                "-notext",
                "-startdate",
                "240101000000Z",
                "-enddate",
                "240201000000Z",
            ],
        );
        let surface = desktop();

        let server = Server::start(folder, "certificate.pem");
        let mark = log.text().len();
        let (status, title) = visit_server(&surface, folder, &server.address, false);
        let said = log.text().split_off(mark);
        let failure = said
            .lines()
            .find(|line| line.contains("page load failed"))
            .unwrap_or_default()
            .to_owned();
        eprintln!("macos_page: certificate by default: status={status} title={title:?} {failure}");
        assert_eq!(status, 0, "a self-signed certificate was accepted without the setting");
        assert!(
            failure.contains("domain=NSURLErrorDomain")
                && (1200..=1204).any(|code| failure.contains(&format!("code=-{code}"))),
            "not a certificate error: {failure}"
        );
        let (status, title) = visit_server(&surface, folder, &server.address, true);
        eprintln!("macos_page: certificate with the setting: status={status} title={title:?}");
        assert_eq!((status, title.as_str()), (200, "served"));
        drop(server);

        let server = Server::start(folder, "expired.pem");
        let mark = log.text().len();
        let (status, title) = visit_server(&surface, folder, &server.address, true);
        let said = log.text().split_off(mark);
        let failure = said
            .lines()
            .find(|line| line.contains("page load failed"))
            .unwrap_or_default();
        // Recorded, not required (06-CONTEXT D-57 (8)).
        eprintln!("macos_page: expired certificate with the setting: status={status} title={title:?} {failure}");
        eprintln!("macos_page: certificate checks passed");
    }

    /// The page of the pause check: it counts its frames, plays a video and says whether Sucrose paused it.
    const PAUSED_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>starting</title>
<video id="video" loop playsinline src="tone.mp4"></video>
<script>
window.frames_drawn = 0;
window.paused_by_sucrose = false;
window.SucrosePause = function () { window.paused_by_sucrose = true; };
window.SucrosePlay = function () { window.paused_by_sucrose = false; };
(function frame() {
  window.frames_drawn += 1;
  requestAnimationFrame(frame);
})();
document.getElementById('video').play().catch(function () { });
document.title = 'ready';
</script>
"#;

    /// What the pause page did so far.
    #[derive(Debug)]
    struct Drawn {
        frames: u64,
        video_time: f64,
        video_paused: bool,
        paused_by_sucrose: bool,
    }

    fn drawn(web_view: &WKWebView) -> Drawn {
        let answer = evaluate(
            web_view,
            "[window.frames_drawn, document.getElementById('video').currentTime, \
             document.getElementById('video').paused, window.paused_by_sucrose].join(' ')",
        );
        let words: Vec<&str> = answer.split(' ').collect();
        let read = || {
            Some(Drawn {
                frames: words.first()?.parse().ok()?,
                video_time: words.get(1)?.parse().ok()?,
                video_paused: words.get(2)?.parse().ok()?,
                paused_by_sucrose: words.get(3)?.parse().ok()?,
            })
        };
        read().unwrap_or_else(|| panic!("the page did not say what it drew: {answer}"))
    }

    /// What is wrong with a page that should play, after one second: its frames and its video have to go on.
    fn plays((first, second): &(Drawn, Drawn)) -> Result<(), &'static str> {
        if second.frames <= first.frames {
            Err("no frames are drawn")
        } else if (second.video_time - first.video_time).abs() <= 0.1 {
            // The video is a loop, so its time may start again.
            Err("the video stands still")
        } else if second.video_paused || second.paused_by_sucrose {
            Err("still paused")
        } else {
            Ok(())
        }
    }

    /// What is wrong with a page that should rest: its media stand still and it knows that Sucrose paused it.
    fn rests((first, second): &(Drawn, Drawn)) -> Result<(), &'static str> {
        if !second.video_paused || !second.paused_by_sucrose {
            Err("not paused")
        } else if (second.video_time - first.video_time).abs() >= 0.05 {
            Err("the video goes on")
        } else {
            Ok(())
        }
    }

    /// What is wrong with a page whose view should be held: it rests and draws no frame.
    fn is_held(seen: &(Drawn, Drawn)) -> Result<(), &'static str> {
        rests(seen)?;
        if seen.1.frames == seen.0.frames {
            Ok(())
        } else {
            Err("a held view draws frames")
        }
    }

    /// Looks at the pause page for a second at a time until `right` finds nothing wrong: on a slow image a command, the end
    /// of the load or the first picture of the video can come after the first look.
    fn wait_until_it(
        right: fn(&(Drawn, Drawn)) -> Result<(), &'static str>,
        name: &str,
        web_view: &WKWebView,
        pump: &mut Box<dyn SurfacePump>,
    ) {
        let since = Instant::now();
        loop {
            pump.on_wake();
            settle(Duration::from_millis(500));
            let first = drawn(web_view);
            settle(Duration::from_secs(1));
            let seen = (first, drawn(web_view));
            let answer = right(&seen);
            eprintln!(
                "macos_page: pause {name} after {} ms: {:?} then {:?}: {answer:?}",
                since.elapsed().as_millis(),
                seen.0,
                seen.1
            );
            match answer {
                Ok(()) => return,
                Err(problem) if since.elapsed() > COMES_WITHIN => panic!("{name}: {problem}"),
                Err(_) => {}
            }
        }
    }

    /// A folder with the pause page and the tone video.
    fn paused_theme(scratch: &Scratch) {
        fs::write(scratch.0.join("index.html"), PAUSED_PAGE).expect("write the page");
        fs::copy(tone_video(), scratch.0.join("tone.mp4")).expect("copy the tone video");
    }

    fn wait_until_ready(web_view: &WKWebView, pump: &mut Box<dyn SurfacePump>) {
        wait_for("the pause page", || {
            pump.on_wake();
            let title = title_of(web_view);
            (title == "ready", title)
        });
    }

    /// Light pauses inside the page; Heavy also hides the view and suspends its media; the resume brings both back and
    /// says when the page has painted again (D-044).
    fn pause_checks() {
        begin("pause");
        let scratch = Scratch::new("pause");
        paused_theme(&scratch);
        let surface = desktop();
        let (engine, mut pump) = start_engine(&surface, &scratch.0, ProfileKind::Ephemeral);
        let web_view = web_view_of(&surface);
        wait_until_ready(&web_view, &mut pump);
        wait_until_it(plays, "at the start", &web_view, &mut pump);
        let pause = |paused: bool, level: PauseLevel| {
            engine.set_paused(paused, level).expect("a pause or a resume");
        };

        pause(true, PauseLevel::Light);
        wait_until_it(rests, "light", &web_view, &mut pump);
        pause(false, PauseLevel::Light);
        wait_until_it(plays, "after light", &web_view, &mut pump);

        // As the renderer does it (apps/sucrose/src/render/heavy.rs): the surface holds the picture before the view lets go
        // of its own, and until the page has painted again.
        pause(true, PauseLevel::Light);
        wait_until_it(rests, "before heavy", &web_view, &mut pump);
        let share = surface
            .hold_frame()
            .unwrap_or_else(|error| panic!("the surface's picture cannot be held: {error}"));
        eprintln!("macos_page: pause holds a picture of which {share:.3} is not black");
        assert!(surface.holds_frame(), "no picture to hold: {share}");
        pause(true, PauseLevel::Heavy);
        wait_until_it(is_held, "heavy", &web_view, &mut pump);
        assert!(engine.held_frame_above() && !engine.shows_resumed_picture());
        // A second Heavy pause changes nothing.
        pause(true, PauseLevel::Heavy);
        wait_until_it(is_held, "heavy again", &web_view, &mut pump);
        assert!(!engine.shows_resumed_picture(), "a second Heavy pause let the view go");

        let before = drawn(&web_view).frames;
        pause(false, PauseLevel::Heavy);
        let since = Instant::now();
        wait_for("the picture after the resume", || {
            pump.on_wake();
            (engine.shows_resumed_picture(), String::new())
        });
        // It came although the held frame still lay over the page.
        assert!(surface.holds_frame());
        surface.release_frame();
        let painted = drawn(&web_view).frames;
        eprintln!(
            "macos_page: pause painted again after {} ms, {} frames",
            since.elapsed().as_millis(),
            painted - before
        );
        assert!(painted >= before + 2, "two frames were not drawn after the resume");
        wait_until_it(plays, "after heavy", &web_view, &mut pump);
        drop(web_view);
        pump.close();

        // A pause sent before the first frame holds: the page gets it with its load. The renderer sends the Light step
        // then; it asks for the Heavy one only once there is a picture to keep.
        let (engine, mut pump) = start_engine(&surface, &scratch.0, ProfileKind::Ephemeral);
        engine.set_paused(true, PauseLevel::Light).expect("pause");
        pump.on_wake();
        let web_view = web_view_of(&surface);
        wait_until_ready(&web_view, &mut pump);
        wait_until_it(rests, "before the first frame", &web_view, &mut pump);
        engine.set_paused(false, PauseLevel::Light).expect("resume");
        wait_until_it(plays, "after the early pause", &web_view, &mut pump);
        drop(web_view);
        pump.close();
        eprintln!("macos_page: pause checks passed");
    }

    /// The page of the volume check: a frame of its own, a sound of Web Audio and an unmuted video, both without a click.
    const LOUD_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>first</title>
<video id="video" loop playsinline src="tone.mp4"></video>
<iframe id="frame" src="frame.html"></iframe>
<script>
window.context = new AudioContext();
const tone = window.context.createOscillator();
tone.connect(window.context.destination);
tone.start();
document.getElementById('video').play().then(
  function () { window.video_play = 'playing'; },
  function (error) { window.video_play = 'refused:' + error.name; });
</script>
"#;

    /// The page volume factor of the page and of its frame.
    const FACTORS: &str = "[window.__SucrosePageVolume.get(), \
        document.getElementById('frame').contentWindow.__SucrosePageVolume.get()].join(' ')";

    /// Waits until the page and its frame have the factor `level`.
    fn wait_for_factors(web_view: &WKWebView, pump: &mut Box<dyn SurfacePump>, step: &str, level: &str) {
        pump.on_wake();
        let expected = format!("{level} {level}");
        let since = Instant::now();
        let seen = loop {
            let seen = evaluate(web_view, FACTORS);
            if seen == expected || since.elapsed() > COMES_WITHIN {
                break seen;
            }
            settle(Duration::from_millis(100));
        };
        eprintln!("macos_page: volume {step}: {seen}");
        assert_eq!(seen, expected, "{step}");
    }

    /// The volume and the mute are a factor inside the page and its frames, for the documents that exist and for those
    /// that follow; sound needs no click.
    fn volume_checks() {
        begin("volume");
        let scratch = Scratch::new("volume");
        for (name, content) in [
            ("index.html", LOUD_PAGE),
            ("frame.html", "<!doctype html><title>frame</title>"),
            ("second.html", "<!doctype html><title>second</title>"),
        ] {
            fs::write(scratch.0.join(name), content).expect("write a file of the theme");
        }
        fs::copy(tone_video(), scratch.0.join("tone.mp4")).expect("copy the tone video");
        let surface = desktop();
        let (engine, mut pump) = start_engine(&surface, &scratch.0, ProfileKind::Ephemeral);
        let web_view = web_view_of(&surface);
        wait_for("the volume page", || {
            pump.on_wake();
            let title = title_of(&web_view);
            (title == "first", title)
        });
        let start = f64::from(PlaybackSettings::default().volume) / 100.0;
        wait_for_factors(&web_view, &mut pump, "at the start", &format!("{start}"));

        // Without a click: the context of Web Audio runs and the video plays with its sound.
        let since = Instant::now();
        let sound = loop {
            let sound = evaluate(
                &web_view,
                "[window.context.state, window.context.currentTime > 0.5, window.video_play, \
                 document.getElementById('video').currentTime > 0.5, document.getElementById('video').muted].join(' ')",
            );
            if sound == "running true playing true false" || since.elapsed() > COMES_WITHIN {
                break sound;
            }
            settle(Duration::from_millis(200));
        };
        eprintln!(
            "macos_page: volume sound without a click after {} ms: {sound}",
            since.elapsed().as_millis()
        );
        assert_eq!(sound, "running true playing true false", "sound needs a click");

        engine.set_volume(30).expect("volume");
        wait_for_factors(&web_view, &mut pump, "at 30", "0.3");
        engine.set_page_mute(true).expect("mute");
        wait_for_factors(&web_view, &mut pump, "muted", "0");
        engine.set_page_mute(false).expect("unmute");
        wait_for_factors(&web_view, &mut pump, "unmuted", "0.3");

        // A second document starts at the newest level and still has the other scripts.
        engine.set_volume(60).expect("volume");
        wait_for_factors(&web_view, &mut pump, "at 60", "0.6");
        evaluate(&web_view, "location.href = 'second.html'");
        wait_for("the second document", || {
            pump.on_wake();
            let title = title_of(&web_view);
            (title == "second", title)
        });
        // Without a grant of macOS for this program WebKit gives a page no navigator.mediaDevices.
        let second = evaluate(
            &web_view,
            "[window.__SucrosePageVolume.get(), navigator.mediaDevices \
             ? navigator.mediaDevices.getDisplayMedia.toString().indexOf('NotAllowedError') > 0 \
             : 'missing'].join(' ')",
        );
        eprintln!("macos_page: volume second document: {second}");
        assert!(
            ["0.6 true", "0.6 missing"].contains(&second.as_str()),
            "the registered scripts of the second document: {second}"
        );
        drop(web_view);
        pump.close();
        eprintln!("macos_page: volume checks passed");
    }

    /// The page of the loop check: `TONES` quiet tones of `CLIP` seconds, each of which starts over at its end, every second
    /// one outside the document. With `ALONE` true none of them is ever in the document and each starts by its `autoplay`,
    /// which Sucrose's script does not hear: that is WebKit by itself. Twenty times a second it looks whether each of them
    /// moves, and keeps every time one stood still for 0.4 s or more: how long, where, how often it was sought meanwhile, and
    /// what its element said then. The wait for a tone's first move is not counted. A pause is needless where the tone has
    /// lost its length, is not sought again and again and its round cannot be over: it plays then, although its place stands.
    const LOOP_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>starting</title>
<body>
<script>
const rate = 22050;
const size = rate * CLIP;
const view = new DataView(new ArrayBuffer(44 + size * 2));
const text = (at, value) => [...value].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
text(0, 'RIFF'); view.setUint32(4, 36 + size * 2, true); text(8, 'WAVEfmt '); view.setUint32(16, 16, true);
view.setUint16(20, 1, true); view.setUint16(22, 1, true); view.setUint32(24, rate, true);
view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true);
text(36, 'data'); view.setUint32(40, size * 2, true);
for (let n = 0; n < size; n += 1) {
  view.setInt16(44 + n * 2, Math.round(Math.sin(2 * Math.PI * 440 * n / rate) * 0.002 * 32767), true);
}
const source = URL.createObjectURL(new Blob([view.buffer], { type: 'audio/wav' }));
window.rounds = 0;
window.lost = 0;
window.needless = 0;
// The times a tone stood still: how long, where, and what its element said then.
window.stands = [];
window.tones = [];
const now = () => performance.now();
for (let n = 0; n < TONES; n += 1) {
  const audio = new Audio();
  audio.loop = true;
  audio.autoplay = ALONE;
  audio.src = source;
  if (!ALONE && n % 2 === 0) { document.body.appendChild(audio); }
  const tone = { audio, place: -1, since: now(), seeks: [] };
  audio.addEventListener('seeked', () => { window.rounds += 1; tone.seeks.push(now()); });
  audio.addEventListener('pause', () => {
    const quiet = tone.seeks.filter(at => now() - at < 4000).length < 4;
    const over = now() - Math.max(tone.since, ...tone.seeks) > (CLIP + 1) * 1000;
    if (audio.duration < CLIP / 2 && quiet && !over) { window.needless += 1; }
  });
  window.tones.push(tone);
}
const look = () => window.tones.forEach((tone, n) => {
  const place = tone.audio.currentTime;
  const lost = tone.audio.duration < CLIP / 2;
  if (lost && !tone.lost) { window.lost += 1; }
  tone.lost = lost;
  if (place !== tone.place) {
    tone.moved = tone.place >= 0;
    tone.place = place; tone.since = now(); tone.stand = null;
    return;
  }
  const long = Math.round(now() - tone.since);
  if (long < 400 || !tone.moved) { return; }
  if (!tone.stand) {
    const { paused, seeking, ended, readyState } = tone.audio;
    tone.stand = { tone: n, place: Number(place.toFixed(3)), paused, seeking, ended, readyState, lost };
    window.stands.push(tone.stand);
  }
  tone.stand.ms = long;
  tone.stand.seeks = tone.seeks.filter(at => at > tone.since).length;
});
const begins = audio => ALONE ? new Promise(done => audio.addEventListener('playing', done, { once: true })) : audio.play();
Promise.all(window.tones.map(tone => begins(tone.audio))).then(
  () => { document.title = 'ready'; setInterval(look, 50); },
  error => { document.title = 'refused: ' + error.name; });
</script>
"#;

    /// A looping sound goes on after its end, also where WebKit leaves the player standing or seeks without an end (the page
    /// script `LOOP_GOES_ON`), for one tone, for a longer one and for twelve at a time, and a tone that plays is not paused.
    /// How often a tone stands still is WebKit's and the machine's: the lines say it, and nothing of it is asked for but the
    /// longest standstill. What one tone does without the script is only printed: on the day it goes on by itself on every
    /// Mac, the script can go.
    fn loop_checks() {
        /// How long a tone may stand still besides its own length, in milliseconds: the script starts it again after two
        /// seconds at the latest, and once more after another two. Where WebKit has lost its length it plays while its place
        /// stands, so a whole round comes to it.
        const LONGEST: u32 = 5000;
        /// How often a tone that stands still may have been sought. WebKit seeks five times a second where it does not end,
        /// and the script ends it after two seconds.
        const SEEKS: u32 = 25;
        for (tones, clip, seconds, alone) in [
            (1_u32, 1_u32, 10_u32, true),
            (1, 1, 12, false),
            (1, 5, 24, false),
            (12, 1, 24, false),
        ] {
            begin("loop");
            let scratch = Scratch::new("loop");
            fs::write(
                scratch.0.join("index.html"),
                LOOP_PAGE
                    .replace("TONES", &tones.to_string())
                    .replace("CLIP", &clip.to_string())
                    .replace("ALONE", &alone.to_string()),
            )
            .expect("write the page");
            let surface = desktop();
            let (_engine, mut pump) = start_engine(&surface, &scratch.0, ProfileKind::Ephemeral);
            let web_view = web_view_of(&surface);
            wait_for("the loop page", || {
                pump.on_wake();
                let title = title_of(&web_view);
                (title != "starting" && !title.is_empty(), title)
            });
            assert_eq!(title_of(&web_view), "ready", "the tones play");
            settle(Duration::from_secs(seconds.into()));
            let number = |script: &str| -> u32 { evaluate(&web_view, script).parse().expect("a number of the page") };
            let rounds = number("String(window.rounds)");
            let lost = number("String(window.lost)");
            let needless = number("String(window.needless)");
            let stands = number("String(window.stands.length)");
            let longest = number("String(Math.max(0, ...window.stands.map(stand => stand.ms)))");
            let seeks = number("String(Math.max(0, ...window.stands.map(stand => stand.seeks)))");
            eprintln!(
                "macos_page: loop: {}, {tones} tone(s) of {clip} s, {rounds} starts over in {seconds} s, {stands} times still \
                 for 0.4 s or more, {longest} ms at the longest, {seeks} seeks in one of them at the most, {lost} times without \
                 a length, {needless} needless pauses",
                if alone { "WebKit alone" } else { "with the script" }
            );
            let longer = evaluate(
                &web_view,
                "JSON.stringify(window.stands.sort((one, other) => other.ms - one.ms).slice(0, 12))",
            );
            eprintln!("macos_page: loop: the longest: {longer}");
            drop(web_view);
            pump.close();
            if alone {
                continue;
            }
            assert!(
                rounds >= tones * seconds / (5 + clip),
                "the tones play their rounds: {rounds}"
            );
            assert!(
                longest <= LONGEST + clip * 1000,
                "a tone stood still for {longest} ms: {longer}"
            );
            assert!(seeks <= SEEKS, "WebKit sought a tone {seeks} times: {longer}");
            assert_eq!(needless, 0, "a tone that played was paused");
        }
        eprintln!("macos_page: loop checks passed");
    }

    /// The page of the input check: a box that changes under `:hover`, and every mouse event the page received, each as
    /// its words in a fixed order (see [`Heard`]).
    const INPUT_PAGE: &str = r#"<!doctype html>
<meta charset="utf-8">
<title>starting</title>
<style>
html, body { margin: 0; width: 100%; height: 100%; overflow: hidden; background: #333;
  -webkit-user-select: none; user-select: none; }
#box { position: absolute; left: 200px; top: 150px; width: 200px; height: 150px; background: #c33; }
#box:hover { background: #3c3; }
</style>
<body><div id="box"></div>
<script>
const box = document.getElementById('box');
window.heard = [];
for (const kind of ['mousemove', 'mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu', 'wheel']) {
  addEventListener(kind, function (event) {
    window.heard.push([kind, event.isTrusted, event.button, event.which, event.buttons, event.detail,
      event.clientX, event.clientY, event.deltaY || 0, box.matches(':hover')].join(' '));
  }, { passive: true });
}
document.title = 'ready';
</script>
"#;

    /// One mouse event as the input page kept it.
    #[derive(Debug, Clone)]
    struct Heard {
        kind: String,
        trusted: bool,
        button: i32,
        /// The button of the event itself, 0 for none (`which`, which WebKit takes from the event).
        which: i32,
        /// `buttons`, which WebKit takes from the buttons the Mac's mouse holds at that moment, not from the event.
        buttons: i32,
        detail: i32,
        place: (f64, f64),
        delta: f64,
        hover: bool,
    }

    impl Heard {
        fn read(words: &str) -> Self {
            let word: Vec<&str> = words.split(' ').collect();
            let number = |at: usize| {
                word.get(at)
                    .and_then(|word| word.parse::<f64>().ok())
                    .unwrap_or_else(|| panic!("the page kept no event: {words}"))
            };
            Self {
                kind: word[0].to_owned(),
                trusted: word.get(1) == Some(&"true"),
                button: number(2) as i32,
                which: number(3) as i32,
                buttons: number(4) as i32,
                detail: number(5) as i32,
                place: (number(6), number(7)),
                delta: number(8),
                hover: word.get(9) == Some(&"true"),
            }
        }

        /// Whether this is a `kind` within 1 point of `place`.
        fn is_at(&self, kind: &str, place: (f64, f64)) -> bool {
            self.kind == kind && (self.place.0 - place.0).abs() <= 1.0 && (self.place.1 - place.1).abs() <= 1.0
        }
    }

    fn heard(web_view: &WKWebView) -> Vec<Heard> {
        evaluate(web_view, "window.heard.join(';')")
            .split(';')
            .filter(|words| !words.is_empty())
            .map(Heard::read)
            .collect()
    }

    /// The events from number `from` on, once one of them is a `kind` at `place`.
    fn hears(web_view: &WKWebView, from: usize, kind: &str, place: (f64, f64)) -> (Vec<Heard>, Heard) {
        let since = Instant::now();
        loop {
            settle(Duration::from_millis(100));
            let mut all = heard(web_view);
            let after = all.split_off(from.min(all.len()));
            if let Some(event) = after.iter().find(|event| event.is_at(kind, place)).cloned() {
                return (after, event);
            }
            assert!(
                since.elapsed() < LIMIT,
                "after {LIMIT:?} no {kind} at {place:?} in the page, it heard {after:?}"
            );
        }
    }

    /// The host gives a page the mouse as real events of WebKit (06-CONTEXT D-11): the events are made here and nothing is
    /// posted, so no button of the Mac is ever down. The window counts as key for WebKit and is none for AppKit.
    fn input_checks() {
        /// A place in the box, one beside it, and places for the presses that must not count together as one double click.
        const IN_BOX: (f64, f64) = (250.0, 200.0);
        const BESIDE: (f64, f64) = (100.0, 200.0);
        const TWICE: (f64, f64) = (330.0, 200.0);
        const DRAG: (f64, f64) = (220.0, 270.0);
        const MIDDLE: (f64, f64) = (500.0, 200.0);
        /// How long an event that must not arrive is waited for, and a menu that must not open.
        const QUIET: Duration = Duration::from_secs(2);

        begin("input");
        let scratch = Scratch::new("input");
        let surface = desktop();
        let monitors = sucrose_platform::current().monitors();
        let primary = monitors
            .iter()
            .find(|monitor| monitor.primary)
            .expect("a primary monitor")
            .rect;
        let (_, address) = theme_in(&scratch.0, &[("index.html", INPUT_PAGE)]);
        let shown = show(&surface, plain(&scratch.0, &address));
        let web_view = shown.web_view.clone();
        wait_for("the input page", || {
            let title = title_of(&web_view);
            (title == "ready", title)
        });
        // The page has to be laid out before a pointer can be over anything of it.
        settle(Duration::from_secs(1));

        // The pixel of the virtual screen at a point of the page, which lies over the whole primary monitor.
        let scale = f64::from(primary.width()) / web_view.frame().size.width;
        let pixel = |(x, y): (f64, f64)| {
            (
                primary.left + (x * scale).floor() as i32,
                primary.top + (y * scale).floor() as i32,
            )
        };
        let move_to = |place: (f64, f64)| {
            let (x, y) = pixel(place);
            shown.host.send_input(&InputEvent::MouseMove { x, y });
        };
        let button = |button: MouseButton, down: bool, place: (f64, f64)| {
            let (x, y) = pixel(place);
            shown.host.send_input(&InputEvent::Button { button, down, x, y });
        };
        let wheel = |delta: i32, place: (f64, f64)| {
            let (x, y) = pixel(place);
            shown.host.send_input(&InputEvent::Wheel { delta, x, y });
        };
        let so_far = || heard(&web_view).len();

        // A move into the box and out of it, without a button.
        for (place, inside) in [(BESIDE, false), (IN_BOX, true), (BESIDE, false)] {
            let from = so_far();
            move_to(place);
            let (_, moved) = hears(&web_view, from, "mousemove", place);
            eprintln!("macos_page: input move to {place:?}: {moved:?}");
            assert_eq!(moved.hover, inside, "{moved:?}");
            assert_eq!((moved.which, moved.buttons), (0, 0), "{moved:?}");
        }

        // A click.
        move_to(IN_BOX);
        let from = so_far();
        button(MouseButton::Left, true, IN_BOX);
        button(MouseButton::Left, false, IN_BOX);
        let (clicked, _) = hears(&web_view, from, "click", IN_BOX);
        eprintln!("macos_page: input click: {clicked:?}");
        for kind in ["mousedown", "mouseup", "click"] {
            let event = clicked
                .iter()
                .find(|event| event.is_at(kind, IN_BOX))
                .unwrap_or_else(|| panic!("no {kind}: {clicked:?}"));
            assert_eq!((event.button, event.detail), (0, 1), "{event:?}");
        }

        // A double click.
        move_to(TWICE);
        let from = so_far();
        for down in [true, false, true, false] {
            button(MouseButton::Left, down, TWICE);
        }
        let (_, twice) = hears(&web_view, from, "dblclick", TWICE);
        eprintln!("macos_page: input double click: {twice:?}");
        assert_eq!(twice.detail, 2, "{twice:?}");

        // A drag: a press, three moves with the button, one release, and then no button.
        move_to(DRAG);
        let from = so_far();
        button(MouseButton::Left, true, DRAG);
        hears(&web_view, from, "mousedown", DRAG);
        let step = |number: u32| (DRAG.0 + 40.0 * f64::from(number), DRAG.1);
        for number in 1..=3 {
            move_to(step(number));
            hears(&web_view, from, "mousemove", step(number));
        }
        button(MouseButton::Left, false, step(3));
        hears(&web_view, from, "mouseup", step(3));
        let after_drag = (step(3).0, DRAG.1 - 40.0);
        move_to(after_drag);
        let (dragged, moved) = hears(&web_view, from, "mousemove", after_drag);
        eprintln!("macos_page: input drag: {dragged:?}");
        assert_eq!((moved.which, moved.buttons), (0, 0), "a button is left: {moved:?}");
        let at = |kind: &str| dragged.iter().position(|event| event.kind == kind);
        let (Some(down), Some(up)) = (at("mousedown"), at("mouseup")) else {
            panic!("a drag without its press or release: {dragged:?}");
        };
        assert_eq!(
            dragged.iter().filter(|event| event.kind == "mouseup").count(),
            1,
            "{dragged:?}"
        );
        let moves: Vec<&Heard> = dragged[down..up]
            .iter()
            .filter(|event| event.kind == "mousemove")
            .collect();
        for number in 1..=3 {
            assert!(
                moves.iter().any(|event| event.is_at("mousemove", step(number))),
                "no move at step {number}: {moves:?}"
            );
        }
        assert!(
            moves.iter().all(|event| event.which == 1),
            "a move of the drag without its button: {moves:?}"
        );

        // A release of a button the page does not hold reaches nobody.
        let from = so_far();
        button(MouseButton::Left, false, after_drag);
        settle(QUIET);
        let mut late = heard(&web_view).split_off(from);
        // WebKit may move an active page's pointer itself after a layout, which says nothing about the release.
        late.retain(|event| event.kind != "mousemove");
        assert!(late.is_empty(), "a second release arrived: {late:?}");

        // The middle button, whose events macOS makes another way.
        move_to(MIDDLE);
        let from = so_far();
        button(MouseButton::Middle, true, MIDDLE);
        button(MouseButton::Middle, false, MIDDLE);
        let (middle, _) = hears(&web_view, from, "mouseup", MIDDLE);
        eprintln!("macos_page: input middle: {middle:?}");
        for kind in ["mousedown", "mouseup"] {
            assert!(
                middle
                    .iter()
                    .any(|event| event.is_at(kind, MIDDLE) && event.button == 1),
                "no {kind} of the middle button: {middle:?}"
            );
        }

        // A right press: the page's contextmenu event, and no menu of WebKit.
        move_to(BESIDE);
        let from = so_far();
        button(MouseButton::Right, true, BESIDE);
        let (_, menu) = hears(&web_view, from, "contextmenu", BESIDE);
        eprintln!("macos_page: input right press: {menu:?}");
        assert_eq!(menu.button, 2, "{menu:?}");
        settle(QUIET);
        let above: Vec<_> = window_server_windows(process::id())
            .into_iter()
            .filter(|window| window.onscreen && window.layer > 0)
            .collect();
        assert!(above.is_empty(), "a window of the process lies above: {above:?}");
        button(MouseButton::Right, false, BESIDE);
        settle(Duration::from_millis(500));
        // WebKit drops the mouse while it waits for a menu: after the menu that did not open, the mouse is back.
        let after_menu = (BESIDE.0, BESIDE.1 + 60.0);
        let from = so_far();
        move_to(after_menu);
        let (back, moved) = hears(&web_view, from, "mousemove", after_menu);
        eprintln!("macos_page: input after the right press: {back:?}");
        assert_eq!(moved.which, 0, "{moved:?}");

        // The wheel, away from the user: whole pixels, and deltaY of a page is negative that way.
        for amount in [40, 3] {
            move_to(IN_BOX);
            let from = so_far();
            wheel(amount, IN_BOX);
            hears(&web_view, from, "wheel", IN_BOX);
            settle(Duration::from_millis(500));
            let turned: Vec<Heard> = heard(&web_view)
                .split_off(from)
                .into_iter()
                .filter(|event| event.kind == "wheel")
                .collect();
            let sum: f64 = turned.iter().map(|event| event.delta).sum();
            eprintln!("macos_page: input wheel {amount}: deltaY {sum}: {turned:?}");
            assert!((sum + f64::from(amount)).abs() <= 1.0, "wheel {amount} gave {sum}");
        }

        let all = heard(&web_view);
        assert!(
            all.iter().all(|event| event.trusted),
            "an event that is not trusted: {all:?}"
        );

        // For WebKit the window is key, which gives the page its moves; for AppKit it is not and cannot become it.
        let mtm = web_view.mtm();
        let window = web_view.window().expect("the web view lies in a window");
        assert!(window.isKeyWindow(), "the window does not count as key");
        assert!(!window.canBecomeKeyWindow(), "the window can become key");
        assert!(
            NSApplication::sharedApplication(mtm).keyWindow().is_none(),
            "a window of the process is the key window"
        );
        drop((web_view, window));
        shown.close();
        eprintln!("macos_page: input checks passed");
    }

    /// The web content processes of this run, ended with SIGKILL: those that were not there when it began, so on a runner
    /// only its own.
    fn kill_web_content(before: &BTreeMap<u32, String>) {
        let pids: Vec<String> = new_since(before, webkit_processes())
            .into_iter()
            .filter(|(_, name)| name.ends_with(".WebContent"))
            .map(|(pid, _)| pid.to_string())
            .collect();
        assert!(!pids.is_empty(), "there is no web content process to kill");
        eprintln!("macos_page: crash kills {pids:?}");
        // One that ended meanwhile makes kill fail; the check reads what the page does.
        Command::new("/bin/kill")
            .arg("-9")
            .args(&pids)
            .status()
            .expect("kill runs");
    }

    /// A web content process that ends is started again three times in a minute, then the engine gives up.
    fn crash_checks(before: &BTreeMap<u32, String>) {
        begin("crash");
        let scratch = Scratch::new("crash");
        let page = "<!doctype html><title>starting</title><script>document.title = 'loaded ' + Math.random();</script>";
        fs::write(scratch.0.join("index.html"), page).expect("write the page");
        let surface = desktop();
        let (engine, mut pump) = start_engine(&surface, &scratch.0, ProfileKind::Ephemeral);
        let web_view = web_view_of(&surface);
        let mut last = String::new();
        let mut first_crash = Instant::now();
        for round in 0..=3 {
            if round == 1 {
                first_crash = Instant::now();
            }
            if round > 0 {
                kill_web_content(before);
            }
            let title = wait_for("the page", || {
                pump.on_wake();
                let title = title_of(&web_view);
                (title.starts_with("loaded ") && title != last, title)
            });
            eprintln!("macos_page: crash round {round}: {title}");
            assert_eq!(engine.runtime_failure(), None, "round {round}");
            last = title;
        }
        // The rule counts one minute: on an image that needs longer the engine would rightly load the page a fourth time.
        let took = first_crash.elapsed();
        eprintln!("macos_page: crash rounds took {} ms", took.as_millis());
        assert!(
            took < Duration::from_secs(50),
            "this image is too slow for the check: {took:?}"
        );
        kill_web_content(before);
        let reason = wait_for("the failure of the engine", || {
            pump.on_wake();
            let failure = engine.runtime_failure();
            (failure.is_some(), failure.unwrap_or_default())
        });
        eprintln!("macos_page: crash gives up: {reason}");
        drop(web_view);
        pump.close();
        eprintln!("macos_page: crash checks passed");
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
                ..plain(&theme, &address)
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
        let started = engine::start(
            surface.native_handle(),
            &assignment(&theme, ProfileKind::Ephemeral),
            hooks,
        )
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

    /// What a host gets when a check has nothing of its own to say: a store that keeps nothing and every setting off.
    fn plain(theme: &Path, address: &str) -> HostStart {
        HostStart {
            roots: vec![theme.to_path_buf()],
            page: Page::Address(address.to_owned()),
            page_calls: Arc::new(|_, _| Vec::new()),
            on_loaded: Arc::new(|_, _| {}),
            document_start_script: None,
            page_volume_shim: None,
            player_frame_script: None,
            data_store: DataStore::Ephemeral,
            user_agent: String::new(),
            developer_mode: false,
            allow_invalid_certificates: false,
            on_failed: Arc::new(|reason| eprintln!("macos_page: the host gave up: {reason}")),
        }
    }

    /// Writes the files of a theme into `folder` and returns it with the address of its `index.html`.
    fn theme_in(folder: &Path, files: &[(&str, &str)]) -> (PathBuf, String) {
        for (name, content) in files {
            fs::write(folder.join(name), content).expect("write a file of the theme");
        }
        let page = folder.join("index.html");
        let address = origin::page_url_on(Origin::WebKit, folder, &page.to_string_lossy());
        (folder.to_path_buf(), address)
    }

    /// A host whose page was loaded, or failed to.
    struct Shown {
        host: Host,
        web_view: Retained<WKWebView>,
        loads: Arc<Mutex<Vec<(String, i32)>>>,
    }

    impl Shown {
        fn close(self) {
            drop(self.web_view);
            self.host.close();
        }
    }

    /// Starts a host and waits for its load to end, with whatever status.
    fn show_any(surface: &DesktopSurface, mut start: HostStart) -> Shown {
        let loads = Arc::new(Mutex::new(Vec::new()));
        let loaded = Arc::clone(&loads);
        start.on_loaded = Arc::new(move |url, status| lock(&loaded).push((url.to_owned(), status)));
        let host = Host::start(surface.native_handle(), &start)
            .unwrap_or_else(|error| panic!("cannot start the web view: {error}"));
        let web_view = web_view_of(surface);
        wait_for("the end of the load", || {
            let loads = lock(&loads);
            (!loads.is_empty(), format!("{loads:?}"))
        });
        Shown { host, web_view, loads }
    }

    /// [`show_any`] of a page that must be there.
    fn show(surface: &DesktopSurface, start: HostStart) -> Shown {
        let shown = show_any(surface, start);
        let status = lock(&shown.loads).first().map(|(_, status)| *status);
        assert_eq!(status, Some(200), "the page did not load");
        shown
    }

    /// The engine of a Web theme in `theme` over `surface`.
    fn start_engine(
        surface: &DesktopSurface,
        theme: &Path,
        web_profile: ProfileKind,
    ) -> (Arc<dyn Engine>, Box<dyn SurfacePump>) {
        let event_loop = event_loop();
        let hooks = SurfaceHooks {
            proxy: event_loop.proxy(),
            timers: event_loop.timers(),
            on_playing: Arc::new(|| {}),
            on_data_wanted: Arc::new(|_| {}),
        };
        drop(event_loop);
        let started = engine::start(surface.native_handle(), &assignment(theme, web_profile), hooks)
            .unwrap_or_else(|error| panic!("cannot start the engine: {error}"));
        (started.engine, started.pump.expect("the engine has a pump"))
    }

    /// The job of a Web theme whose page is `index.html` in `theme`.
    fn assignment(theme: &Path, web_profile: ProfileKind) -> Assignment {
        Assignment {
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
            web_profile,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: None,
        }
    }

    /// What `script` answers in the main frame, as text.
    fn evaluate(web_view: &WKWebView, script: &str) -> String {
        let answer = Rc::new(RefCell::new(None));
        let given = Rc::clone(&answer);
        let done = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
            // SAFETY: WebKit passes null or the value of the script, which lives for the length of the call.
            let value = unsafe { value.as_ref() }.and_then(|value| value.downcast_ref::<NSString>());
            // SAFETY: WebKit passes null or an error that lives for the length of the call.
            let error = unsafe { error.as_ref() }.map(|error| format!("error:{}", error.localizedDescription()));
            *given.borrow_mut() = Some(value.map(ToString::to_string).or(error).unwrap_or_default());
        });
        let script = NSString::from_str(&format!("String({script})"));
        // SAFETY: main thread; the string is copied and the block is copied until it was called.
        unsafe { web_view.evaluateJavaScript_completionHandler(&script, Some(&done)) };
        wait_for("the answer of a script", || {
            let answer = answer.borrow().clone();
            (answer.is_some(), answer.unwrap_or_default())
        })
    }

    /// Runs the loop for `time`.
    fn settle(time: Duration) {
        let since = Instant::now();
        wait_for("the wait", || (since.elapsed() >= time, String::new()));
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
            *lock(&SEEN) = format!("{what}: {now}");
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

    /// The web view the last host put into the surface's view.
    fn web_view_of(surface: &DesktopSurface) -> Retained<WKWebView> {
        let address = usize::try_from(surface.native_handle()).expect("a pointer fits");
        // SAFETY: the handle is the exposed address of the view the live surface owns, and this is the main thread.
        let view = unsafe { &*ptr::with_exposed_provenance::<NSView>(address) };
        view.subviews()
            .iter()
            .filter_map(|child| child.downcast::<WKWebView>().ok())
            .last()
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

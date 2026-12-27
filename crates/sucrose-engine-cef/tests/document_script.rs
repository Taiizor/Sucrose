//! The document-start script in a real CEF browser (D-043, D-045): the page volume and the time base are there before the
//! page's own first script. CEF starts its processes from the program that hosts it, so this binary has its own `main`
//! (`harness = false`). It runs only on Windows and only with `--ignored`: it starts CEF's processes and needs the pinned
//! dist (`cargo xtask fetch-engines --engine cef`). The browser is the child of a window that is never shown, plays
//! nothing and loads one page of a scratch folder. On macOS the volume tests of Sucrose hear the same script.

#[cfg(not(windows))]
#[allow(clippy::print_stderr, reason = "the run has to show that it skipped")]
fn main() {
    eprintln!("document_script: skipped, Windows only");
}

#[cfg(windows)]
fn main() {
    // A process CEF started from this program: before anything else, as in `sucrose`.
    if let Some(code) = sucrose_engine_cef::run_if_subprocess() {
        std::process::exit(code);
    }
    on_windows::run();
}

#[cfg(windows)]
#[allow(clippy::print_stderr, reason = "the run has to show what it measured")]
#[allow(unsafe_code)]
mod on_windows {
    use std::{
        env, fs,
        path::{Path, PathBuf},
        process::{self, Command},
        sync::{Arc, Mutex, PoisonError},
        thread,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    use sucrose_engine_cef::browser::{CefHost, CefStart};
    use sucrose_engine_web::{
        args::{SucroseInputs, WebEngine},
        origin,
        page::{PageKind, document_start_script},
        profile::{self, ProfileKind},
    };
    use windows::{
        Win32::{
            Foundation::HWND,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
        core::w,
    };

    /// Set for the copy of this program that hosts the browser: the scratch folder it works in.
    const HOST: &str = "SUCROSE_DOCUMENT_SCRIPT_HOST";
    /// A run that never ends fails instead of hanging. The first start of CEF after a build can take many seconds.
    const WATCHDOG: Duration = Duration::from_secs(120);
    /// How long the page may take to say what it saw.
    const PAGE_LIMIT: Duration = Duration::from_secs(60);
    /// How long the theme group of the page has played, in milliseconds: no page is that old by itself.
    const GROUP_AGE_MS: u64 = 1_000_000;

    /// Its first script tells what stood before it, in the address of a second page: that address is all a page load
    /// reports, and the page has no other way to say anything.
    const PAGE: &str = r"<!doctype html>
<meta charset='utf-8'>
<title>document script</title>
<script>
  if (!location.search) {
    var volume = window.__SucrosePageVolume;
    location.replace('page.html?first&clock=' + Math.round(performance.now()) + '&volume=' + (volume ? volume.get() : 'none'));
  }
</script>
";

    /// Tells the level of the page after it was changed, the same way.
    const TELL_AGAIN: &str = "location.replace('page.html?second&volume=' + \
        (window.__SucrosePageVolume ? window.__SucrosePageVolume.get() : 'none'));";

    pub(super) fn run() {
        if let Some(scratch) = env::var_os(HOST) {
            host(Path::new(&scratch));
        } else if env::args().any(|argument| argument == "--ignored") {
            start_beside_cef();
        } else {
            eprintln!("document_script: skipped, needs cargo xtask fetch-engines --engine cef and --ignored");
        }
    }

    /// Runs a copy of this program in the folder that holds CEF: CEF is loaded from beside its program only, and cargo
    /// puts test programs one folder below.
    fn start_beside_cef() {
        let program = env::current_exe().unwrap_or_else(|error| panic!("where this program is: {error}"));
        let folder = program
            .ancestors()
            .skip(1)
            .find(|folder| folder.join("libcef.dll").is_file())
            .unwrap_or_else(|| {
                panic!(
                    "no libcef.dll above {}: cargo xtask fetch-engines --engine cef",
                    program.display()
                )
            });
        let copy = Copy::new(&program, folder);
        // This process removes it: CEF keeps files in it open until the process that hosts it has ended.
        let scratch = Scratch::new();
        let status = Command::new(&copy.0)
            .env(HOST, &scratch.0)
            .status()
            .unwrap_or_else(|error| panic!("cannot start the copy beside CEF: {error}"));
        assert!(
            status.success(),
            "document_script: the browser's run ended with {status}"
        );
        eprintln!("document_script: passed");
    }

    fn host(scratch: &Path) {
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("document_script: timed out");
            process::exit(1);
        });
        let theme = scratch.join("theme");
        fs::create_dir_all(&theme).expect("the theme folder");
        fs::write(theme.join("page.html"), PAGE).expect("the page");
        let profile = profile::acquire(
            &scratch.join("web"),
            "Cef",
            &scratch.join("profiles"),
            0,
            ProfileKind::Ephemeral,
            Duration::ZERO,
        )
        .expect("a browser profile");
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("a clock after 1970");
        let epoch = u64::try_from(now.as_millis()).expect("a time that fits") - GROUP_AGE_MS;

        let loaded = Arc::new(Mutex::new(Vec::<String>::new()));
        let pages = Arc::clone(&loaded);
        let start = CefStart {
            log_file: scratch.join("cef.log"),
            subprocess_path: env::current_exe().expect("this program"),
            wake: Arc::new(|| {}),
            on_loaded: Arc::new(move |url, _| {
                pages
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(url.to_owned());
            }),
            page_calls: Arc::new(|_, _| Vec::new()),
            roots: vec![theme.clone()],
            profile: Some(Arc::new(profile)),
            allow_invalid_certificates: false,
            arguments: Vec::new(),
            sucrose: SucroseInputs {
                hardware_acceleration: false,
                debugging_port: None,
                windows_build: 0,
                engine: WebEngine::Cef,
                webview_smartscreen: false,
                mac: false,
            },
            developer_mode: false,
            user_agent: String::new(),
            document_start_script: document_start_script(PageKind::Theme, Some(epoch)),
            // Windows leaves the level to the audio sessions; the script is the one macOS plays with.
            page_volume: Some(30),
        };
        let window = Hidden::new();
        let started = Instant::now();
        let host = CefHost::start(
            window.0.0 as usize as u64,
            [0, 0, 320, 200],
            &origin::page_url(&theme, "page.html"),
            &start,
        )
        .unwrap_or_else(|error| panic!("CEF did not start: {error}"));
        eprintln!("document_script: CEF started in {} ms", started.elapsed().as_millis());

        let first = wait_for_page(&host, &loaded, "first");
        host.set_page_volume(60);
        host.execute_script(TELL_AGAIN);
        let second = wait_for_page(&host, &loaded, "second");
        host.close();
        drop(window);

        let clock: Option<u64> = value(&first, "clock").and_then(|clock| clock.parse().ok());
        assert!(
            clock.is_some_and(|clock| clock >= GROUP_AGE_MS),
            "the page's first script did not find the clock of its group: {first}"
        );
        assert_eq!(
            value(&first, "volume"),
            Some("0.3"),
            "the page's first script did not find the volume it starts at"
        );
        assert_eq!(
            value(&second, "volume"),
            Some("0.6"),
            "a new volume did not reach the page"
        );
    }

    /// Runs CEF until the page `name` was loaded and returns its address.
    fn wait_for_page(host: &CefHost, loaded: &Mutex<Vec<String>>, name: &str) -> String {
        let deadline = Instant::now() + PAGE_LIMIT;
        loop {
            dispatch_messages();
            let _ = host.do_work();
            let pages = loaded.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(url) = pages.iter().find(|url| url.contains(&format!("?{name}&"))) {
                eprintln!("document_script: {url}");
                return url.clone();
            }
            assert!(Instant::now() < deadline, "the {name} answer never came: {pages:?}");
            drop(pages);
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The value of `key` in the query of `url`.
    fn value<'a>(url: &'a str, key: &str) -> Option<&'a str> {
        let (_, query) = url.split_once('?')?;
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
    }

    /// Hands the messages of this thread's windows out, as the renderer's loop does.
    fn dispatch_messages() {
        let mut message = MSG::default();
        // SAFETY: `message` is a valid out pointer; the messages are this thread's own.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: filled by PeekMessageW just above.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    /// The parent of the browser: a window that is never shown and never activated.
    struct Hidden(HWND);

    impl Hidden {
        fn new() -> Self {
            // SAFETY: a system class and valid strings; no parent, menu or creation data is passed.
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("STATIC"),
                    w!("Sucrose document script test"),
                    WS_POPUP,
                    0,
                    0,
                    320,
                    200,
                    None,
                    None,
                    None,
                    None,
                )
            };
            Self(window.expect("a window for the browser"))
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            // SAFETY: made by this thread and destroyed once.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    /// A scratch folder of this process, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = env::temp_dir().join(format!("sucrose-document-script-{}", process::id()));
            fs::create_dir_all(&dir).expect("the temporary folder can be written");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            remove(|| fs::remove_dir_all(&self.0));
        }
    }

    /// The copy of this program beside CEF, removed when dropped.
    struct Copy(PathBuf);

    impl Copy {
        fn new(program: &Path, folder: &Path) -> Self {
            let copy = folder.join(format!("sucrose-document-script-{}.exe", process::id()));
            fs::copy(program, &copy).unwrap_or_else(|error| panic!("cannot copy to {}: {error}", copy.display()));
            Self(copy)
        }
    }

    impl Drop for Copy {
        fn drop(&mut self) {
            remove(|| fs::remove_file(&self.0));
        }
    }

    /// Removes something the processes of CEF may still hold for a moment.
    fn remove(attempt: impl Fn() -> std::io::Result<()>) {
        for _ in 0..50 {
            if attempt().is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

//! The macOS parts that need the process main thread: the loop and the desktop surface. The default test harness runs
//! every test on a thread of its own, which AppKit refuses, so this binary has its own `main` (`harness = false`). The
//! checks run only on a Mac.

#[cfg(not(target_os = "macos"))]
#[allow(clippy::print_stderr, reason = "the run has to show that it skipped")]
fn main() {
    eprintln!("macos_main_thread: skipped, macOS only");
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
        cell::Cell,
        collections::HashSet,
        fs,
        os::unix::fs::MetadataExt,
        path::Path,
        process::{self, Command},
        thread,
        time::Duration,
    };

    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use sucrose_platform::{
        DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, MonitorInfo, PlacementVerdict, PlatformError, RectPx,
        macos::{WindowEntry, surface_level, window_server_windows},
    };

    /// A loop that never ends fails the run instead of hanging it.
    const WATCHDOG: Duration = Duration::from_secs(60);
    /// The repeating timer the loop is checked with.
    const TICK: u32 = 7;
    /// Set twice: the second, far longer interval replaces the first, so it never fires.
    const REPLACED: u32 = 8;
    /// Stopped right after it was started, so it never fires.
    const KILLED: u32 = 9;
    /// Started from another thread.
    const REMOTE: u32 = 10;
    /// Fires inside the nested run loop. A `CFRunLoopTimer` does not fire again while its own callout runs, so the
    /// tick cannot be the event that arrives there.
    const NESTED: u32 = 11;
    /// Ends a run of the loop that only lets AppKit and the window server catch up.
    const SETTLED: u32 = 12;

    pub(super) fn run() {
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("macos_main_thread: timed out");
            process::exit(1);
        });
        refused_off_the_main_thread();
        event_loop_checks();
        identity_checks();
        surface_checks();
    }

    /// The displays, one desktop surface on the main one and what the window server says about its window.
    fn surface_checks() {
        let platform = sucrose_platform::current();
        assert!(platform.capabilities().desktop_wallpaper);
        let monitors = platform.monitors();
        let primary = monitor_checks(&monitors);
        // RectPx is points times the largest backing scale, which the dpi carries.
        let factor = f64::from(monitors.iter().map(|monitor| monitor.dpi).max().unwrap_or(96)) / 96.0;

        let surface = DesktopSurface::attach(primary.rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));
        assert_ne!(surface.native_handle(), 0);
        assert!(!surface.has_keyboard_focus());
        run_loop_for(Duration::from_secs(1));

        let number = surface.window_number();
        let windows = window_server_windows(process::id());
        let entry = find_window(&windows, number).unwrap_or_else(|| panic!("no window {number} in {windows:?}"));
        eprintln!("macos_main_thread: {primary:?}, window server {entry:?}");
        assert_eq!(entry.owner_pid, process::id());
        assert_eq!(entry.layer, surface_level(), "{entry:?}");
        assert!(entry.onscreen, "{entry:?}");
        let expected = [
            primary.rect.left,
            primary.rect.top,
            primary.rect.width(),
            primary.rect.height(),
        ]
        .map(|edge| f64::from(edge) / factor);
        assert!(
            entry
                .bounds
                .iter()
                .zip(expected)
                .all(|(got, want)| (got - want).abs() <= 1.0),
            "bounds {:?}, expected {expected:?}",
            entry.bounds
        );

        let placement = surface
            .set_rect(primary.work)
            .unwrap_or_else(|error| panic!("cannot move to the work area: {error}"));
        assert_eq!(placement.verdict, PlacementVerdict::Shown, "{placement:?}");
        assert!(near(placement.actual, primary.work), "{placement:?}");
        assert!(
            surface
                .set_rect(RectPx {
                    left: 1_000_000,
                    top: 1_000_000,
                    right: 1_000_100,
                    bottom: 1_000_100,
                })
                .is_err(),
            "a rectangle on no display is refused"
        );

        drop(surface);
        // The window has to leave the screen. The window server may go on listing it, off screen (run 51117374998, all
        // three macOS images, after 5 s), so that is printed and not required; a slow runner gets up to 5 s.
        let mut left = window_server_windows(process::id());
        for _ in 0..10 {
            run_loop_for(Duration::from_millis(500));
            left = window_server_windows(process::id());
            if find_window(&left, number).is_none() {
                break;
            }
        }
        match find_window(&left, number) {
            Some(entry) => eprintln!("macos_main_thread: the window server still lists the dropped window: {entry:?}"),
            None => eprintln!("macos_main_thread: the window server no longer lists the dropped window"),
        }
        assert!(
            left.iter().all(|window| !window.onscreen),
            "a window stays on screen: {left:?}"
        );
        eprintln!("macos_main_thread: surface checks passed");
    }

    /// Checks what the platform reports about the displays and returns the primary one.
    fn monitor_checks(monitors: &[MonitorInfo]) -> &MonitorInfo {
        let primary = monitors.first().expect("the OS reports a monitor");
        assert!(primary.primary, "{monitors:?}");
        for monitor in monitors {
            let uuid = monitor.device_path.as_deref().unwrap_or_default();
            assert!(uuid.len() == 36 && uuid.matches('-').count() == 4, "{monitor:?}");
            assert!(monitor.dpi >= 96, "{monitor:?}");
            assert!(monitor.rect.width() > 0 && monitor.rect.height() > 0, "{monitor:?}");
            assert!(monitor.rect.covers(&monitor.work), "{monitor:?}");
        }
        let stable: HashSet<&str> = monitors.iter().map(MonitorInfo::stable_id).collect();
        assert_eq!(stable.len(), monitors.len(), "{monitors:?}");

        // Off the main thread the same displays, without what only AppKit knows.
        let elsewhere = thread::spawn(|| sucrose_platform::current().monitors())
            .join()
            .expect("the thread ends");
        let seen = |list: &[MonitorInfo]| -> Vec<(String, RectPx)> {
            list.iter().map(|monitor| (monitor.id.clone(), monitor.rect)).collect()
        };
        assert_eq!(seen(&elsewhere), seen(monitors));
        assert!(
            elsewhere.iter().all(|monitor| monitor.work == monitor.rect),
            "{elsewhere:?}"
        );
        primary
    }

    fn find_window(windows: &[WindowEntry], number: u32) -> Option<&WindowEntry> {
        windows.iter().find(|window| window.number == number)
    }

    /// Whether every edge of `got` is within a pixel of `want`.
    fn near(got: RectPx, want: RectPx) -> bool {
        [
            got.left - want.left,
            got.top - want.top,
            got.right - want.right,
            got.bottom - want.bottom,
        ]
        .iter()
        .all(|difference| difference.abs() <= 1)
    }

    /// Runs the message loop for `time`.
    fn run_loop_for(time: Duration) {
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let timers = event_loop.timers();
        timers.set(SETTLED, u32::try_from(time.as_millis()).expect("a short time"));
        let end = event_loop.run(|event| {
            if matches!(event, LoopEvent::Timer(SETTLED)) {
                timers.kill(SETTLED);
                Flow::Exit
            } else {
                Flow::Continue
            }
        });
        assert_eq!(end, LoopEnd::Quit);
    }

    /// The user key is the uid, and the temporary folder is the one the OS keeps for this user, not the shared one.
    fn identity_checks() {
        let id = Command::new("id").arg("-u").output().expect("id runs");
        assert!(id.status.success(), "{id:?}");
        let key = sucrose_platform::current().user_key().expect("macOS names the user");
        assert_eq!(key, String::from_utf8_lossy(&id.stdout).trim());

        let folder = sucrose_platform::user_temp_dir();
        assert!(folder.is_absolute(), "{}", folder.display());
        let metadata = fs::metadata(&folder).expect("the folder exists");
        assert!(metadata.is_dir(), "{}", folder.display());
        assert_eq!(metadata.uid(), sucrose_platform::current_uid());
        assert_ne!(folder, Path::new("/tmp"), "confstr names the folder of the user");
        eprintln!("macos_main_thread: identity checks passed");
    }

    fn refused_off_the_main_thread() {
        let refusal = thread::spawn(|| EventLoop::new().map(drop))
            .join()
            .expect("the thread ends");
        match refusal {
            Err(PlatformError::Failed { context, message }) => {
                assert_eq!(context, "event loop");
                assert!(message.contains("main thread"), "{message}");
            }
            other => panic!("a loop off the main thread is refused, got {other:?}"),
        }
    }

    fn event_loop_checks() {
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let signals = event_loop.signals();
        assert!(!signals.watch_session(true), "no session notifications yet");
        assert!(!signals.watch_power(true), "no power notifications yet");
        assert!(matches!(
            event_loop.register_raw_input(true, true),
            Err(PlatformError::Unsupported("raw input"))
        ));

        let proxy = event_loop.proxy();
        // Sent before the loop runs.
        let early = proxy.clone();
        thread::spawn(move || early.wake()).join().expect("the thread ends");

        let timers = event_loop.timers();
        timers.set(TICK, 50);
        timers.set(REPLACED, 10);
        timers.set(REPLACED, 3_600_000);
        timers.set(KILLED, 10);
        timers.kill(KILLED);
        thread::spawn(move || timers.set(REMOTE, 20))
            .join()
            .expect("the thread ends");

        let quitter = thread::spawn(move || {
            thread::sleep(Duration::from_millis(400));
            proxy.quit();
        });

        let inside = Cell::new(false);
        let (mut ticks, mut wakes, mut quits, mut remote, mut nested, mut unwanted) = (0, 0, 0, 0, 0, 0);
        let end = event_loop.run(|event| {
            assert!(!inside.replace(true), "the handler runs twice at once");
            match event {
                LoopEvent::Timer(TICK) => {
                    ticks += 1;
                    if ticks == 1 {
                        // A run loop nested in the handler: a timer fires in it and its event has to wait.
                        timers.set(NESTED, 20);
                        // SAFETY: a constant of CoreFoundation that is never written.
                        let mode = unsafe { kCFRunLoopDefaultMode };
                        CFRunLoop::run_in_mode(mode, 0.2, false);
                    }
                }
                LoopEvent::Timer(REMOTE) => {
                    remote += 1;
                    timers.kill(REMOTE);
                }
                LoopEvent::Timer(NESTED) => {
                    nested += 1;
                    timers.kill(NESTED);
                }
                LoopEvent::Timer(_) => unwanted += 1,
                LoopEvent::Wake => wakes += 1,
                LoopEvent::Quit => quits += 1,
                _ => {}
            }
            inside.set(false);
            // A slow runner may deliver the quit before the third tick: wait for both.
            if quits > 0 && ticks >= 3 && remote > 0 {
                timers.kill(TICK);
                Flow::Exit
            } else {
                Flow::Continue
            }
        });
        quitter.join().expect("the thread ends");

        assert_eq!(end, LoopEnd::Quit);
        assert!(ticks >= 3, "timer {TICK} fired {ticks} times");
        assert_eq!((wakes, quits), (1, 1));
        assert_eq!(remote, 1, "a timer stopped in the handler fires no more");
        assert_eq!(
            nested, 1,
            "the timer of the nested run loop waited for the handler to return"
        );
        assert_eq!(unwanted, 0, "a replaced or stopped timer fired");
        eprintln!("macos_main_thread: event loop checks passed");
    }
}

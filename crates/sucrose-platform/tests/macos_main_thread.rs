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
    // The one check that ends its process runs in a child of this binary.
    if std::env::args().any(|argument| argument == macos::POWER_OFF_CHILD) {
        macos::power_off_child();
    } else {
        macos::run();
    }
}

#[cfg(target_os = "macos")]
#[allow(clippy::print_stderr, reason = "the run has to show what it checked")]
#[allow(unsafe_code)]
mod macos {
    use std::{
        cell::Cell,
        collections::{HashSet, VecDeque},
        env, fs,
        os::unix::{fs::MetadataExt, process::ExitStatusExt},
        path::Path,
        process::{self, Command},
        rc::Rc,
        thread,
        time::{Duration, Instant},
    };

    use dispatch2::DispatchQueue;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSApplication, NSApplicationDidChangeScreenParametersNotification, NSWorkspace, NSWorkspaceDidWakeNotification,
        NSWorkspaceSessionDidBecomeActiveNotification, NSWorkspaceSessionDidResignActiveNotification,
        NSWorkspaceWillPowerOffNotification, NSWorkspaceWillSleepNotification,
    };
    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use objc2_foundation::{NSDistributedNotificationCenter, NSNotificationCenter, NSNotificationName, NSString};
    use sucrose_platform::{
        DesktopSurface, EventLoop, Flow, LoopEnd, LoopEvent, LoopSignals, MonitorInfo, PlacementVerdict, PlatformError,
        PowerEvent, RectPx, SessionEvent, SessionSnapshot,
        macos::{WindowEntry, surface_level, window_server_windows},
    };

    /// A loop that never ends fails the run instead of hanging it.
    const WATCHDOG: Duration = Duration::from_secs(120);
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
    /// Drives the steps of the notification checks.
    const STEP: u32 = 13;
    /// How often [`STEP`] fires.
    const STEP_MS: u32 = 100;
    /// How long one step of the notification checks may take.
    const STEP_LIMIT: Duration = Duration::from_secs(15);
    /// The ticks a step's result has to stay as it is, so that a second event of the same kind fails it.
    const HOLD: u32 = 10;
    /// How long nobody asks for the screen saver before the check that its observers went.
    const QUIET: Duration = Duration::from_secs(13);
    /// The argument that makes this binary run the power-off check instead of the whole run.
    pub(super) const POWER_OFF_CHILD: &str = "--power-off-child";
    /// What the power-off child prints when its handler got [`LoopEvent::EndSession`].
    const ENDED: &str = "macos_main_thread: the power-off child got EndSession";

    pub(super) fn run() {
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("macos_main_thread: timed out");
            process::exit(1);
        });
        refused_off_the_main_thread();
        event_loop_checks();
        notification_checks();
        power_off_check();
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

    /// One step of [`run_steps`]: `act` once, then wait until `done` holds for what arrived since and stay at it for
    /// `hold` ticks.
    struct Step {
        what: &'static str,
        act: Box<dyn FnOnce()>,
        done: Done,
        hold: u32,
    }

    /// Whether a step's result is there.
    type Done = Box<dyn Fn(&[LoopEvent]) -> bool>;

    fn step(what: &'static str, act: impl FnOnce() + 'static, done: impl Fn(&[LoopEvent]) -> bool + 'static) -> Step {
        Step {
            what,
            act: Box::new(act),
            done: Box::new(done),
            hold: HOLD,
        }
    }

    /// Runs the steps one after another in one run of `event_loop`, each from inside the handler.
    fn run_steps(event_loop: EventLoop, steps: Vec<Step>) {
        let timers = event_loop.timers();
        timers.set(STEP, STEP_MS);
        let mut steps = VecDeque::from(steps);
        let mut current: Option<(Step, Instant)> = None;
        let mut seen = Vec::new();
        let mut held = 0;
        let end = event_loop.run(|event| {
            if event != LoopEvent::Timer(STEP) {
                seen.push(event);
                return Flow::Continue;
            }
            let Some((active, started)) = current.as_mut() else {
                let Some(mut next) = steps.pop_front() else {
                    timers.kill(STEP);
                    return Flow::Exit;
                };
                seen.clear();
                held = 0;
                let started = Instant::now();
                let act = std::mem::replace(&mut next.act, Box::new(|| {}));
                // What it posts on this thread is delivered after this call returns.
                act();
                current = Some((next, started));
                return Flow::Continue;
            };
            if (active.done)(&seen) {
                held += 1;
            } else {
                held = 0;
            }
            assert!(
                started.elapsed() < STEP_LIMIT + Duration::from_millis(u64::from(active.hold * STEP_MS)),
                "step '{}' did not finish, seen: {seen:?}",
                active.what
            );
            if held > active.hold {
                eprintln!(
                    "macos_main_thread: {}: {seen:?} after {:?}",
                    active.what,
                    started.elapsed()
                );
                current = None;
            }
            Flow::Continue
        });
        assert_eq!(end, LoopEnd::Quit);
    }

    /// How often `event` is in `seen`.
    fn count(seen: &[LoopEvent], event: LoopEvent) -> usize {
        seen.iter().filter(|one| **one == event).count()
    }

    /// Posts `name` on a center of this process, as AppKit would.
    fn post(center: &NSNotificationCenter, name: &NSNotificationName) {
        // SAFETY: a notification without an object.
        unsafe { center.postNotificationName_object(name, None) };
    }

    fn post_screen_change() {
        // SAFETY: a constant of AppKit that is never written.
        let name = unsafe { NSApplicationDidChangeScreenParametersNotification };
        post(&NSNotificationCenter::defaultCenter(), name);
    }

    /// Sends this process SIGTERM, as launchd or `kill` would.
    fn send_sigterm() {
        // SAFETY: a signal to the own process; the loop's handler keeps it from ending the process.
        let sent = unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
        assert_eq!(sent, 0, "kill failed");
    }

    /// A program started while the loop catches SIGTERM still ends from it: a caught signal is at its default again
    /// after exec, which an ignored or blocked one would not be.
    fn a_child_still_ends_from_sigterm() {
        let mut child = Command::new("sleep").arg("30").spawn().expect("sleep starts");
        let pid = libc::pid_t::try_from(child.id()).expect("a pid");
        // SAFETY: the pid is this process's own child, not yet waited for.
        let sent = unsafe { libc::kill(pid, libc::SIGTERM) };
        assert_eq!(sent, 0, "kill failed");
        let status = child.wait().expect("sleep ends");
        eprintln!("macos_main_thread: a child got SIGTERM: {status:?}");
        assert_eq!(status.signal(), Some(libc::SIGTERM), "{status:?}");
    }

    fn post_distributed(name: &str) {
        let center = NSDistributedNotificationCenter::defaultCenter();
        // SAFETY: a notification without an object or user info; sent at once, as this process is not the active one.
        unsafe {
            center.postNotificationName_object_userInfo_deliverImmediately(&NSString::from_str(name), None, None, true);
        }
    }

    /// Posts the six session and power notifications, the workspace ones by AppKit's own names, so that the names the
    /// loop listens to are proven to be those.
    fn post_session_and_power() {
        post_distributed("com.apple.screenIsLocked");
        post_distributed("com.apple.screenIsUnlocked");
        // SAFETY: constants of AppKit that are never written.
        let names = unsafe {
            [
                NSWorkspaceSessionDidResignActiveNotification,
                NSWorkspaceSessionDidBecomeActiveNotification,
                NSWorkspaceWillSleepNotification,
                NSWorkspaceDidWakeNotification,
            ]
        };
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        for name in names {
            post(&center, name);
        }
    }

    const SESSION_AND_POWER: [LoopEvent; 6] = [
        LoopEvent::Session(SessionEvent::Locked),
        LoopEvent::Session(SessionEvent::Unlocked),
        LoopEvent::Session(SessionEvent::ConsoleDisconnected),
        LoopEvent::Session(SessionEvent::ConsoleConnected),
        LoopEvent::Power(PowerEvent::Suspend),
        LoopEvent::Power(PowerEvent::Resume),
    ];

    fn screen_saver() -> Option<bool> {
        sucrose_platform::current().screen_saver_running()
    }

    /// Off the main thread nothing is switched on and the screen saver is not read.
    fn session_signals_refused_off_the_main_thread(signals: LoopSignals) {
        thread::spawn(move || {
            assert!(!signals.watch_session(true));
            assert!(!signals.watch_power(true));
            assert_eq!(screen_saver(), None);
        })
        .join()
        .expect("the thread ends");
    }

    /// What the runner's session looks like now.
    fn snapshot_check() {
        let platform = sucrose_platform::current();
        assert!(platform.capabilities().performance_signals);
        let snapshot = platform.session_snapshot();
        eprintln!("macos_main_thread: session {snapshot:?}");
        assert_eq!(
            snapshot,
            Some(SessionSnapshot {
                locked: false,
                console_connected: true,
                remote: false,
            })
        );
    }

    /// The screen saver's state, posted to: no screen saver is started, and none runs on the runner.
    fn screen_saver_steps() -> Vec<Step> {
        let answers = |expected: bool| move |_: &[LoopEvent]| screen_saver() == Some(expected);
        let posts = |name: &'static str| move || post_distributed(name);
        let mut steps = vec![
            step(
                "the screen saver's start",
                || {
                    let before = screen_saver();
                    eprintln!("macos_main_thread: screen saver before any notification: {before:?}");
                    assert_eq!(before, Some(false));
                    post_distributed("com.apple.screensaver.didstart");
                },
                answers(true),
            ),
            step("an unlock ends it", posts("com.apple.screenIsUnlocked"), answers(false)),
            step("a second start", posts("com.apple.screensaver.didstart"), answers(true)),
            step(
                "the screen saver's end",
                posts("com.apple.screensaver.didstop"),
                answers(false),
            ),
            step("a third start", posts("com.apple.screensaver.didstart"), answers(true)),
        ];
        // Nobody asks for longer than the observers live without a question; the loop goes on, a new one would drop
        // them by itself and prove nothing. Timed by the clock, not by ticks, which the OS may space out for an idle
        // process.
        let since = Rc::new(Cell::new(Instant::now()));
        let start = Rc::clone(&since);
        let mut quiet = step(
            "no question",
            move || start.set(Instant::now()),
            move |_| since.get().elapsed() >= QUIET,
        );
        quiet.hold = 0;
        steps.push(quiet);
        steps.push(step(
            "the observers went",
            || {
                let after = screen_saver();
                eprintln!("macos_main_thread: screen saver after the observers went: {after:?}");
                assert_eq!(after, Some(false), "the start was kept although nobody asked");
            },
            |_| true,
        ));
        steps
    }

    /// The notifications this process can post itself, and the quit requests: that our subscriptions deliver, not that
    /// macOS posts them.
    fn notification_checks() {
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let signals = event_loop.signals();
        session_signals_refused_off_the_main_thread(signals);
        snapshot_check();
        a_child_still_ends_from_sigterm();

        let mut steps = vec![
            step("a display change", post_screen_change, |seen| {
                count(seen, LoopEvent::DisplayChanged) == 1
            }),
            step("SIGTERM", send_sigterm, |seen| count(seen, LoopEvent::Quit) == 1),
            // The delegate refuses this quit, so the process goes on and the step sees the event.
            step(
                "a quit request",
                || {
                    let mtm = MainThreadMarker::new().expect("the main thread");
                    NSApplication::sharedApplication(mtm).terminate(None);
                },
                |seen| count(seen, LoopEvent::Quit) == 1 && count(seen, LoopEvent::EndSession) == 0,
            ),
            step(
                "session and power",
                move || {
                    for _ in 0..2 {
                        assert!(signals.watch_session(true), "a second request changes nothing");
                        assert!(signals.watch_power(true), "a second request changes nothing");
                    }
                    post_session_and_power();
                },
                |seen| SESSION_AND_POWER.iter().all(|event| count(seen, *event) == 1),
            ),
            step(
                "session and power switched off",
                move || {
                    assert!(signals.watch_session(false));
                    assert!(signals.watch_power(false));
                    post_session_and_power();
                },
                |seen| !seen.iter().any(|event| SESSION_AND_POWER.contains(event)),
            ),
        ];
        steps.extend(screen_saver_steps());
        run_steps(event_loop, steps);
        eprintln!("macos_main_thread: notification checks passed");
    }

    /// In a process of its own: after the workspace's power-off notice a quit request is the session's end, and AppKit
    /// ends the process, with exit code 0, as soon as the delegate has answered.
    pub(super) fn power_off_child() {
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("macos_main_thread: the power-off child timed out");
            process::exit(1);
        });
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let timers = event_loop.timers();
        timers.set(STEP, STEP_MS);
        let end = event_loop.run(|event| {
            match event {
                LoopEvent::Timer(STEP) => {
                    timers.kill(STEP);
                    // SAFETY: a constant of AppKit that is never written.
                    let name = unsafe { NSWorkspaceWillPowerOffNotification };
                    post(&NSWorkspace::sharedWorkspace().notificationCenter(), name);
                    // Not from inside the handler: a quit request comes from the run loop, and the handler gets the
                    // event before AppKit ends the process only when it is not already being called.
                    DispatchQueue::main().exec_async(|| {
                        let mtm = MainThreadMarker::new().expect("the main thread");
                        NSApplication::sharedApplication(mtm).terminate(None);
                    });
                }
                LoopEvent::EndSession => eprintln!("{ENDED}"),
                _ => {}
            }
            Flow::Continue
        });
        // Not reached: AppKit ends the process inside `terminate:`.
        eprintln!("macos_main_thread: the power-off child's loop ended: {end:?}");
        process::exit(2);
    }

    fn power_off_check() {
        let program = env::current_exe().expect("the own path");
        let child = Command::new(program)
            .arg(POWER_OFF_CHILD)
            .output()
            .expect("the child starts");
        let log = String::from_utf8_lossy(&child.stderr);
        eprintln!(
            "macos_main_thread: the power-off child ended with {}:\n{log}",
            child.status
        );
        assert!(child.status.success(), "{child:?}");
        assert!(log.contains(ENDED), "{log}");
        eprintln!("macos_main_thread: power-off check passed");
    }

    fn event_loop_checks() {
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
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

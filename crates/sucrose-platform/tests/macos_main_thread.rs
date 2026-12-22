//! The macOS loop on the process main thread. The default test harness runs every test on a thread of its own, which
//! AppKit refuses, so this binary has its own `main` (`harness = false`). The checks run only on a Mac.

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
        fs,
        os::unix::fs::MetadataExt,
        path::Path,
        process::{self, Command},
        thread,
        time::Duration,
    };

    use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
    use sucrose_platform::{EventLoop, Flow, LoopEnd, LoopEvent, PlatformError};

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

    pub(super) fn run() {
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("macos_main_thread: timed out");
            process::exit(1);
        });
        refused_off_the_main_thread();
        event_loop_checks();
        identity_checks();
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

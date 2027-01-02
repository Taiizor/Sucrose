//! The test helper of the macOS runner checks (plan 06-11): a second display, another application's fullscreen windows
//! and, for the app test (06-25), the desktop picture, which only a process with an AppKit main thread can reach. It is
//! not part of the product. The private classes of CoreGraphics that make a virtual display
//! (`CGVirtualDisplay` and its descriptor, settings and mode) are used here only, never in the library or in a program
//! of Sucrose (06-CONTEXT D-52 item 5); they are looked up at run time.
//!
//! It reads one command per line on stdin, carries it out on the main thread and answers with one line on stdout:
//!
//! - `display add <width> <height> <scale>` (points, and 1 or 2) → `display added <CGDirectDisplayID>`
//! - `display remove` → `display removed`
//! - `display list` → `displays <id>:<x>,<y>,<w>,<h>,<scale> ...`, one entry per screen in AppKit's order (the order
//!   `window borderless` counts in), with the bounds in CoreGraphics points
//! - `post lock`, `post unlock` → `posted <name>`: the distributed notification macOS posts for the screen lock, which
//!   every program of the session hears
//! - `window borderless <display index>`, `window zoomed`, `window native` → `window shown pid=<pid>`
//! - `window close` → `window closed`
//! - `windows` → `windows <owner> pid=<pid> layer=<level> <x>,<y>,<w>,<h>; ...`: every window on screen, the front one first,
//!   those of the desktop itself too, with the bounds in CoreGraphics points
//! - `picture get` → `picture restorable_by_path=<true|false> os_wallpaper_restorable=<true|false> <path>`: the desktop
//!   picture of the first display, through the calls of `sucrose-platform`, whether a restore sets that path again, and
//!   whether the Portal would ask before it sets another picture
//! - `picture set <path>` → `picture set <what the call answered>`: asks for `path` on every display; what is shown then
//!   is for `picture get` to tell
//! - `responsible <pid>` → `responsible <pid>` or `responsible unknown`: the process macOS holds responsible for that
//!   one (WebKit's processes, which launchd starts, name their renderer this way), through
//!   `responsibility_get_pid_responsible_for_pid`, a function Apple does not document, looked up at run time and
//!   `unknown` where it is gone. 06-CONTEXT D-57 (10) allows it in test code only, never in a program or library of
//!   Sucrose
//! - `scroll <x> <y> <points>` → `scrolled access=<true|false>`: moves the pointer to the point (CoreGraphics points)
//!   and sends scroll wheel events of `points` in all, negative towards the end of a page, so that a test can picture a
//!   part of the Portal below the window's edge. It synthesizes input, so it is refused unless `CI` is `true`: it never
//!   moves a person's pointer. `access` says whether macOS lets this process post events
//! - `input <what>` → `input access=<true|false>`: posts one synthesized event at the HID tap, with CoreGraphics points,
//!   refused like `scroll` unless `CI` is `true`. `<what>` is `move x y`; `press left|right|middle x y <clicks>`, where
//!   `<clicks>` is the click state of the event, so a double click is two presses with 1 and 2;
//!   `release left|right|middle x y`; `drag left x y`, one dragged event; `wheel pixels|lines <n>`, positive away from
//!   the user; `key <code> down|repeat|up <flags>`, with a Mac key code and the event flags as a number: `repeat` is a
//!   press marked as one of a held key, and the key code of a modifier (54 to 62) makes a change of the flags
//! - `input sweep x y <seconds>` → `input access=<true|false> moves=<n>`: a pointer that keeps moving, one move every
//!   16 ms from the point 200 points to the right and back, for that long
//! - `player play <seconds> <title>` → `player playing`: publishes a track of that length as this program's now playing
//!   information, the way a player does (and the way the now playing reader's own test client does), with
//!   `Sucrose fixture` as the artist, `Round D` as the album and a picture of one colour as the cover. It plays no
//!   sound. The reader's stream leaves out what its own test client publishes and reads only a process that macOS lists
//!   as an application, so the fixture is the player of the runner tests
//! - `player pause` → `player paused`, `player clear` → `player cleared`
//! - `awake on|off` → `awake on|off`: asks macOS to keep the display on, as a remote tool does during a session, or
//!   withdraws that
//! - `quit` → `quitting`
//!
//! A command that fails answers `error <reason>`. The end of stdin quits, so a test that dies leaves no display and no
//! window behind. Notes go to stderr.

#![allow(unsafe_code)]
#![allow(clippy::print_stdout, clippy::print_stderr)]

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    imp::run();
}

#[cfg(target_os = "macos")]
mod imp {
    use std::{
        cell::Cell,
        ffi::{CStr, c_void},
        io::{self, BufRead, Write},
        path::Path,
        process::{self, Command},
        ptr::{self, NonNull},
        rc::Rc,
        sync::{
            Arc, Mutex, PoisonError,
            mpsc::{self, TryRecvError},
        },
        thread,
        time::{Duration, Instant},
    };

    use block2::RcBlock;
    use dispatch2::DispatchQueue;
    use objc2::{
        AnyThread, MainThreadMarker, MainThreadOnly, msg_send,
        rc::{Allocated, Retained, autoreleasepool},
        runtime::{AnyClass, AnyObject, Sel},
        sel,
    };
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEventMask, NSImage, NSScreen,
        NSWindow, NSWindowCollectionBehavior, NSWindowDidEnterFullScreenNotification,
        NSWindowDidExitFullScreenNotification, NSWindowStyleMask,
    };
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect};
    use objc2_core_graphics::{
        CGBeginDisplayConfiguration, CGCompleteDisplayConfiguration, CGConfigureDisplayMirrorOfDisplay,
        CGConfigureOption, CGDisplayBounds, CGDisplayCopyAllDisplayModes, CGDisplayMirrorsDisplay, CGDisplayMode,
        CGDisplaySetDisplayMode, CGError, CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventType,
        CGMouseButton, CGPreflightPostEventAccess, CGRectMakeWithDictionaryRepresentation, CGScrollEventUnit,
        CGWindowListCopyWindowInfo, CGWindowListOption, kCGDisplayShowDuplicateLowResolutionModes, kCGNullWindowID,
        kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerName, kCGWindowOwnerPID,
    };
    use objc2_foundation::{
        NSArray, NSData, NSDate, NSDefaultRunLoopMode, NSDistributedNotificationCenter, NSNotification,
        NSNotificationCenter, NSNotificationName, NSNumber, NSPoint, NSRect, NSSize, NSString, NSValue,
    };

    // The keys of the now playing information. No crate of the workspace binds MediaPlayer, and only this example links
    // it.
    #[link(name = "MediaPlayer", kind = "framework")]
    unsafe extern "C" {
        static MPMediaItemPropertyTitle: &'static NSString;
        static MPMediaItemPropertyArtist: &'static NSString;
        static MPMediaItemPropertyAlbumTitle: &'static NSString;
        static MPMediaItemPropertyPlaybackDuration: &'static NSString;
        static MPMediaItemPropertyArtwork: &'static NSString;
        static MPNowPlayingInfoPropertyElapsedPlaybackTime: &'static NSString;
        static MPNowPlayingInfoPropertyPlaybackRate: &'static NSString;
        static MPNowPlayingInfoPropertyMediaType: &'static NSString;
    }

    // The binding of objc2-core-graphics stands behind its feature CGRemoteOperation, which sucrose-platform does not
    // turn on.
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        /// The caller owns the result (Create rule). A null `source` is the default one.
        fn CGEventCreateKeyboardEvent(source: *const c_void, code: u16, down: bool) -> Option<NonNull<CGEvent>>;
    }

    /// `MPNowPlayingPlaybackState`.
    const PLAYING: usize = 1;
    const PAUSED: usize = 2;
    const STOPPED: usize = 3;

    /// How long a display may take to appear or to go, and a window to enter fullscreen.
    const LIMIT: Duration = Duration::from_secs(10);
    const FULLSCREEN_LIMIT: Duration = Duration::from_secs(12);
    /// How large a point of a virtual display is, in millimetres: 1920x1080 points are 600 mm wide, as large as a 27 inch
    /// display, and macOS showed those at two pixels a point on every image.
    const MILLIMETRES_A_POINT: f64 = 600.0 / 1920.0;
    /// How long the main thread has to end by itself after stdin ended.
    const EXIT_LIMIT: Duration = Duration::from_secs(20);
    /// How long a command may take before its calls are written down.
    const HANGS: Duration = Duration::from_secs(12);

    pub(super) fn run() {
        let Some(mtm) = MainThreadMarker::new() else {
            eprintln!("macos_fixture: not on the main thread");
            process::exit(1);
        };
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        app.finishLaunching();
        pump(&app, Duration::from_millis(500));

        let (sender, commands) = mpsc::channel();
        thread::spawn(move || {
            for line in io::stdin().lock().lines() {
                let Ok(line) = line else {
                    break;
                };
                if sender.send(line).is_err() {
                    break;
                }
            }
            drop(sender);
            // A main thread that is stuck in AppKit must not keep the process, and with it the display, alive.
            thread::sleep(EXIT_LIMIT);
            eprintln!("macos_fixture: still running after stdin ended, ending");
            process::exit(1);
        });

        let begun = Arc::new(Mutex::new(None));
        let watched = Arc::clone(&begun);
        thread::spawn(move || say_where_it_hangs(&watched));
        let now_busy = |since| *begun.lock().unwrap_or_else(PoisonError::into_inner) = since;

        let mut fixture = Fixture {
            mtm,
            app,
            display: None,
            window: None,
            player: None,
        };
        loop {
            pump(&fixture.app, Duration::from_millis(50));
            let line = match commands.try_recv() {
                Ok(line) => line,
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => break,
            };
            let words: Vec<&str> = line.split_whitespace().collect();
            let quit = words == ["quit"];
            now_busy(Some(Instant::now()));
            let answer = if quit {
                Ok("quitting".to_owned())
            } else {
                fixture.carry_out(&words)
            };
            now_busy(None);
            let answer = answer.unwrap_or_else(|reason| format!("error {reason}"));
            let mut out = io::stdout().lock();
            if writeln!(out, "{answer}").and_then(|()| out.flush()).is_err() {
                break;
            }
            if quit {
                break;
            }
        }
        fixture.close_window();
        if fixture.display.is_some()
            && let Err(reason) = fixture.remove_display()
        {
            eprintln!("macos_fixture: {reason}");
        }
    }

    /// Writes the calls of this program to stderr, once for a command that began (`begun`) more than [`HANGS`] ago: a test
    /// waits 30 s for an answer, and a log without them does not say what macOS was waited for.
    fn say_where_it_hangs(begun: &Mutex<Option<Instant>>) {
        let mut said = None;
        loop {
            thread::sleep(Duration::from_secs(1));
            let since = *begun.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(since) = since.filter(|since| said != Some(*since) && since.elapsed() > HANGS) else {
                continue;
            };
            said = Some(since);
            let own = process::id().to_string();
            match Command::new("/usr/bin/sample")
                .args([&*own, "1", "-file", "/dev/stdout"])
                .output()
            {
                Ok(sampled) => {
                    eprintln!(
                        "macos_fixture: no answer after {HANGS:?}, sample ended with {}",
                        sampled.status
                    );
                    let calls = String::from_utf8_lossy(&sampled.stdout);
                    for line in calls
                        .lines()
                        .skip_while(|line| !line.starts_with("Call graph"))
                        .take(80)
                    {
                        eprintln!("macos_fixture: {line}");
                    }
                }
                Err(error) => eprintln!("macos_fixture: no answer after {HANGS:?}, and sample cannot run: {error}"),
            }
        }
    }

    /// Serves AppKit's events for `time`, so that windows are drawn and notifications arrive.
    fn pump(app: &NSApplication, time: Duration) {
        let deadline = Instant::now() + time;
        loop {
            autoreleasepool(|_| {
                // SAFETY: a constant of Foundation that is never written.
                let mode = unsafe { NSDefaultRunLoopMode };
                let until = NSDate::dateWithTimeIntervalSinceNow(0.02);
                if let Some(event) =
                    app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true)
                {
                    app.sendEvent(&event);
                }
            });
            if Instant::now() >= deadline {
                break;
            }
        }
    }

    /// Pumps until `done` holds; `false` after `limit`.
    fn pump_until(app: &NSApplication, limit: Duration, done: impl Fn() -> bool) -> bool {
        let started = Instant::now();
        while !done() {
            if started.elapsed() > limit {
                return false;
            }
            pump(app, Duration::from_millis(100));
        }
        true
    }

    struct Fixture {
        mtm: MainThreadMarker,
        app: Retained<NSApplication>,
        display: Option<VirtualDisplay>,
        window: Option<Retained<NSWindow>>,
        player: Option<Player>,
    }

    /// The now playing information of this program.
    struct Player {
        /// `MPNowPlayingInfoCenter`.
        center: Retained<AnyObject>,
        /// The `NSMutableDictionary` of the track that is published.
        track: Option<Retained<AnyObject>>,
        since: Instant,
    }

    /// A virtual display: it lasts as long as the last reference to it.
    struct VirtualDisplay {
        id: u32,
        display: Retained<AnyObject>,
    }

    /// Which window `window <kind>` shows.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Borderless(usize),
        Zoomed,
        Native,
    }

    impl Fixture {
        fn carry_out(&mut self, words: &[&str]) -> Result<String, String> {
            match words {
                ["display", "add", width, height, scale] => {
                    let number = |word: &str| word.parse::<u32>().map_err(|error| format!("{word}: {error}"));
                    let id = self.add_display(number(width)?, number(height)?, number(scale)?)?;
                    Ok(format!("display added {id}"))
                }
                ["display", "remove"] => {
                    self.remove_display()?;
                    Ok("display removed".to_owned())
                }
                ["display", "list"] => Ok(self.list_displays()),
                ["post", "lock"] => Ok(post("com.apple.screenIsLocked")),
                ["post", "unlock"] => Ok(post("com.apple.screenIsUnlocked")),
                ["window", "borderless", index] => {
                    let index = index.parse().map_err(|error| format!("{index}: {error}"))?;
                    self.show_window(Kind::Borderless(index))
                }
                ["window", "zoomed"] => self.show_window(Kind::Zoomed),
                ["window", "native"] => self.show_window(Kind::Native),
                ["window", "close"] => {
                    self.close_window();
                    Ok("window closed".to_owned())
                }
                ["windows"] => Ok(format!("windows {}", windows_on_screen().join("; "))),
                ["picture", "get"] => picture(),
                ["picture", "set", path @ ..] if !path.is_empty() => Ok(set_picture(&path.join(" "))),
                ["responsible", pid] => {
                    let pid = pid.parse().map_err(|error| format!("{pid}: {error}"))?;
                    Ok(responsible(pid))
                }
                ["scroll", x, y, points] => {
                    let number = |word: &str| word.parse::<i32>().map_err(|error| format!("{word}: {error}"));
                    self.scroll(number(x)?, number(y)?, number(points)?)
                }
                ["input", what @ ..] => self.input(what),
                ["player", "play", seconds, title @ ..] if !title.is_empty() => {
                    let seconds = seconds.parse().map_err(|error| format!("{seconds}: {error}"))?;
                    self.play(seconds, &title.join(" "))?;
                    Ok("player playing".to_owned())
                }
                ["player", "pause"] => {
                    self.pause()?;
                    Ok("player paused".to_owned())
                }
                ["player", "clear"] => {
                    let player = self.player.as_mut().ok_or("nothing was played")?;
                    player.track = None;
                    publish(&player.center, None, STOPPED);
                    Ok("player cleared".to_owned())
                }
                ["awake", word @ ("on" | "off")] => sucrose_platform::current()
                    .set_thread_awake(*word == "on")
                    .map(|()| format!("awake {word}"))
                    .map_err(|error| error.to_string()),
                _ => Err("unknown command".to_owned()),
            }
        }

        /// Publishes a track of `seconds` that plays from its start.
        fn play(&mut self, seconds: f64, title: &str) -> Result<(), String> {
            let center = match &self.player {
                Some(player) => player.center.clone(),
                None => now_playing_center()?,
            };
            let track = new_object(class(c"NSMutableDictionary")?)?;
            // SAFETY: constants of MediaPlayer that are never written.
            unsafe {
                put(&track, MPMediaItemPropertyTitle, &NSString::from_str(title));
                put(
                    &track,
                    MPMediaItemPropertyArtist,
                    &NSString::from_str("Sucrose fixture"),
                );
                put(&track, MPMediaItemPropertyAlbumTitle, &NSString::from_str("Round D"));
                put(&track, MPMediaItemPropertyPlaybackDuration, &NSNumber::new_f64(seconds));
                put(
                    &track,
                    MPNowPlayingInfoPropertyElapsedPlaybackTime,
                    &NSNumber::new_f64(0.0),
                );
                put(&track, MPNowPlayingInfoPropertyPlaybackRate, &NSNumber::new_f64(1.0));
                // `MPNowPlayingInfoMediaTypeAudio`.
                put(&track, MPNowPlayingInfoPropertyMediaType, &NSNumber::new_u32(1));
                put(&track, MPMediaItemPropertyArtwork, &*artwork()?);
            }
            publish(&center, Some(&track), PLAYING);
            self.player = Some(Player {
                center,
                track: Some(track),
                since: Instant::now(),
            });
            pump(&self.app, Duration::from_millis(200));
            Ok(())
        }

        fn pause(&mut self) -> Result<(), String> {
            let player = self.player.as_ref().ok_or("nothing was played")?;
            let track = player.track.as_ref().ok_or("no track is published")?;
            let elapsed = NSNumber::new_f64(player.since.elapsed().as_secs_f64());
            // SAFETY: constants of MediaPlayer that are never written.
            unsafe {
                put(track, MPNowPlayingInfoPropertyElapsedPlaybackTime, &elapsed);
                put(track, MPNowPlayingInfoPropertyPlaybackRate, &NSNumber::new_f64(0.0));
            }
            publish(&player.center, Some(track), PAUSED);
            pump(&self.app, Duration::from_millis(200));
            Ok(())
        }

        /// Scrolls by `points` at the point (`x`, `y`), in steps a window takes one by one. Only on a CI runner.
        fn scroll(&mut self, x: i32, y: i32, points: i32) -> Result<String, String> {
            /// The most one event scrolls.
            const STEP: i32 = 50;
            if std::env::var("CI").as_deref() != Ok("true") {
                return Err("input is synthesized on a CI runner only".to_owned());
            }
            let at = CGPoint {
                x: f64::from(x),
                y: f64::from(y),
            };
            let moved = CGEvent::new_mouse_event(None, CGEventType::MouseMoved, at, CGMouseButton::Left)
                .ok_or("no mouse event")?;
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&moved));
            pump(&self.app, Duration::from_millis(200));
            let mut left = points;
            while left != 0 {
                let step = left.clamp(-STEP, STEP);
                let wheel = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 1, step, 0, 0)
                    .ok_or("no scroll event")?;
                CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&wheel));
                pump(&self.app, Duration::from_millis(30));
                left -= step;
            }
            Ok(format!("scrolled access={}", CGPreflightPostEventAccess()))
        }

        /// Posts the one event `words` names, at the HID tap, as a mouse or a keyboard would. Only on a CI runner.
        fn input(&mut self, words: &[&str]) -> Result<String, String> {
            if std::env::var("CI").as_deref() != Ok("true") {
                return Err("input is synthesized on a CI runner only".to_owned());
            }
            let event = match words {
                ["sweep", x, y, seconds] => return sweep(point(x, y)?, seconds),
                ["move", x, y] => mouse_event(CGEventType::MouseMoved, point(x, y)?, CGMouseButton::Left)?,
                ["press", name, x, y, clicks] => {
                    let (button, down, _) = button(name)?;
                    let event = mouse_event(down, point(x, y)?, button)?;
                    let clicks: i64 = clicks.parse().map_err(|error| format!("{clicks}: {error}"))?;
                    CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, clicks);
                    event
                }
                ["release", name, x, y] => {
                    let (button, _, up) = button(name)?;
                    mouse_event(up, point(x, y)?, button)?
                }
                ["drag", "left", x, y] => {
                    mouse_event(CGEventType::LeftMouseDragged, point(x, y)?, CGMouseButton::Left)?
                }
                ["wheel", unit, amount] => {
                    let unit = match *unit {
                        "pixels" => CGScrollEventUnit::Pixel,
                        "lines" => CGScrollEventUnit::Line,
                        other => return Err(format!("{other}: pixels or lines")),
                    };
                    let amount = amount.parse().map_err(|error| format!("{amount}: {error}"))?;
                    CGEvent::new_scroll_wheel_event2(None, unit, 1, amount, 0, 0).ok_or("no scroll event")?
                }
                ["key", code, state, flags] => {
                    let code: u16 = code.parse().map_err(|error| format!("{code}: {error}"))?;
                    let (down, repeat) = match *state {
                        "down" => (true, false),
                        "repeat" => (true, true),
                        "up" => (false, false),
                        other => return Err(format!("{other}: down, repeat or up")),
                    };
                    let flags = flags.parse().map_err(|error| format!("{flags}: {error}"))?;
                    // SAFETY: a null source and any key code are allowed; the result is null or an event.
                    let event = unsafe { CGEventCreateKeyboardEvent(ptr::null(), code, down) };
                    // SAFETY: a non-null result is a CGEvent the caller owns, released when this is dropped.
                    let event = unsafe { CFRetained::from_raw(event.ok_or("no key event")?) };
                    // Shift, Control, Option, Command and Caps Lock change the flags, as a keyboard reports them.
                    if (54..=62).contains(&code) {
                        CGEvent::set_type(Some(&event), CGEventType::FlagsChanged);
                    }
                    if repeat {
                        CGEvent::set_integer_value_field(Some(&event), CGEventField::KeyboardEventAutorepeat, 1);
                    }
                    CGEvent::set_flags(Some(&event), CGEventFlags::from_bits_retain(flags));
                    event
                }
                _ => return Err("unknown input".to_owned()),
            };
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
            pump(&self.app, Duration::from_millis(30));
            Ok(format!("input access={}", CGPreflightPostEventAccess()))
        }

        /// The order of calls of the probe that worked on all four images (06-PROBE.md, `b_virtual_display`).
        fn add_display(&mut self, width: u32, height: u32, scale: u32) -> Result<u32, String> {
            if self.display.is_some() {
                return Err("a display is added already".to_owned());
            }
            if !matches!(scale, 1 | 2) || width == 0 || height == 0 || width > 8192 || height > 8192 {
                return Err("a size in points up to 8192 and a scale of 1 or 2".to_owned());
            }
            let made = autoreleasepool(|_| make_display(width, height, scale))?;
            let id = made.id;
            self.display = Some(made);
            let (app, mtm) = (&self.app, self.mtm);
            if !pump_until(app, LIMIT, || screen_of(mtm, id).is_some()) {
                // A new display may join as a mirror of the main one.
                if CGDisplayMirrorsDisplay(id) != 0 {
                    unmirror(id)?;
                }
                if !pump_until(app, LIMIT, || screen_of(mtm, id).is_some()) {
                    return Err(format!("display {id} did not become a screen"));
                }
            }
            // A display made for two pixels a point has a mode with one as well, and macOS picks between them: for 1280x800
            // points the arm64 image took 2560x1600 at one (run 51793481297).
            let shown = || screen_of(mtm, id).map(|screen| screen.backingScaleFactor());
            let wanted = Some(f64::from(scale));
            if shown() != wanted {
                eprintln!("macos_fixture: display {id} came at scale {:?}, not {scale}", shown());
                set_mode(id, [width, height], scale)?;
                if !pump_until(app, LIMIT, || shown() == wanted) {
                    return Err(format!("display {id} stays at scale {:?}, not {scale}", shown()));
                }
            }
            if let Some(screen) = screen_of(mtm, id) {
                eprintln!(
                    "macos_fixture: display {id} frame {:?} scale {}",
                    screen.frame(),
                    screen.backingScaleFactor()
                );
            }
            Ok(id)
        }

        fn remove_display(&mut self) -> Result<(), String> {
            let Some(VirtualDisplay { id, display }) = self.display.take() else {
                return Err("there is no display to remove".to_owned());
            };
            autoreleasepool(|_| drop(display));
            let mtm = self.mtm;
            if pump_until(&self.app, LIMIT, || screen_of(mtm, id).is_none()) {
                Ok(())
            } else {
                Err(format!("display {id} did not go away"))
            }
        }

        /// Every screen as `id:x,y,w,h,scale`, read after the events that change the displays have been served.
        fn list_displays(&self) -> String {
            let key = NSString::from_str("NSScreenNumber");
            let screens: Vec<String> = NSScreen::screens(self.mtm)
                .to_vec()
                .into_iter()
                .filter_map(|screen| {
                    let number = screen.deviceDescription().objectForKey(&key)?;
                    let id = number.downcast_ref::<NSNumber>()?.unsignedIntValue();
                    let bounds = CGDisplayBounds(id);
                    Some(format!(
                        "{id}:{},{},{},{},{}",
                        bounds.origin.x,
                        bounds.origin.y,
                        bounds.size.width,
                        bounds.size.height,
                        screen.backingScaleFactor()
                    ))
                })
                .collect();
            format!("displays {}", screens.join(" "))
        }

        fn show_window(&mut self, kind: Kind) -> Result<String, String> {
            self.close_window();
            let mtm = self.mtm;
            let screens = NSScreen::screens(mtm).to_vec();
            let index = match kind {
                Kind::Borderless(index) => index,
                Kind::Zoomed | Kind::Native => 0,
            };
            let screen = screens
                .get(index)
                .ok_or_else(|| format!("there is no screen {index}"))?;
            let area = screen.frame();
            let (style, frame) = if matches!(kind, Kind::Borderless(_)) {
                (NSWindowStyleMask::Borderless, area)
            } else {
                (
                    NSWindowStyleMask::Titled
                        | NSWindowStyleMask::Closable
                        | NSWindowStyleMask::Resizable
                        | NSWindowStyleMask::Miniaturizable,
                    NSRect::new(
                        NSPoint::new(area.origin.x + 100.0, area.origin.y + 100.0),
                        NSSize::new(600.0, 400.0),
                    ),
                )
            };
            // SAFETY: on the main thread; a window made in code must not also be released by `close`, turned off below.
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    frame,
                    style,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            // SAFETY: the `Retained` owns the window.
            unsafe { window.setReleasedWhenClosed(false) };
            window.setBackgroundColor(Some(&NSColor::greenColor()));
            if kind == Kind::Native {
                window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
            }
            if matches!(kind, Kind::Borderless(_)) {
                window.setFrame_display(area, true);
                window.orderFrontRegardless();
            } else {
                window.makeKeyAndOrderFront(None);
            }
            // The call that activates on every macOS of the runners, whatever application is in front.
            #[allow(
                deprecated,
                reason = "NSApplication.activate does not take the front from another application"
            )]
            self.app.activateIgnoringOtherApps(true);
            self.window = Some(window.clone());
            pump(&self.app, Duration::from_secs(1));
            match kind {
                Kind::Borderless(_) => {}
                Kind::Zoomed => {
                    window.zoom(None);
                    pump(&self.app, Duration::from_secs(1));
                    let visible = screen.visibleFrame();
                    if window.frame() != visible {
                        window.setFrame_display(visible, true);
                    }
                }
                Kind::Native => {
                    let entered = enter_fullscreen(&self.app, &window);
                    eprintln!("macos_fixture: entered fullscreen: {entered}");
                }
            }
            pump(&self.app, Duration::from_millis(500));
            eprintln!(
                "macos_fixture: window frame {:?}, active {}",
                window.frame(),
                self.app.isActive()
            );
            Ok(format!("window shown pid={}", process::id()))
        }

        fn close_window(&mut self) {
            if let Some(window) = self.window.take() {
                if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
                    // Out of fullscreen first and then only closed: ordering a fullscreen window out can leave macOS
                    // on an empty black Space, where a test would see neither the desktop nor its wallpaper again.
                    let left = leave_fullscreen(&self.app, &window);
                    eprintln!("macos_fixture: left fullscreen: {left}");
                    pump(&self.app, Duration::from_secs(1));
                } else {
                    window.orderOut(None);
                }
                window.close();
                pump(&self.app, Duration::from_secs(1));
            }
        }
    }

    /// The windows on screen as the answer to `windows` lists them. The owner's name needs no permission, a title would.
    fn windows_on_screen() -> Vec<String> {
        autoreleasepool(|_| {
            let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID) else {
                return Vec::new();
            };
            // SAFETY: the list holds Core Foundation objects; the type of each one is checked before it is used.
            let list = unsafe { list.cast_unchecked::<CFType>() };
            (0..list.len())
                .filter_map(|index| list.get(index))
                .filter_map(|window| window_line(window.downcast_ref::<CFDictionary>()?))
                .collect()
        })
    }

    /// One window of [`windows_on_screen`]; `None` when a value every window has is missing or of another type.
    fn window_line(window: &CFDictionary) -> Option<String> {
        // SAFETY: constants of CoreGraphics, set before any code of the process runs and never written again.
        let (name, pid, layer, bounds) =
            unsafe { (kCGWindowOwnerName, kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds) };
        // SAFETY: a window's description has CFString keys and Core Foundation objects as values, and is only read.
        let window = unsafe { window.cast_unchecked::<CFString, CFType>() };
        let value = |key: &CFString| -> Option<CFRetained<CFType>> { window.get(key) };
        let number = |key: &CFString| value(key)?.downcast_ref::<CFNumber>()?.as_i64();
        let owner = value(name).and_then(|name| Some(name.downcast_ref::<CFString>()?.to_string()));
        let bounds = value(bounds)?;
        let mut rect = CGRect::default();
        // SAFETY: `bounds` is a CFDictionary, which the function only reads, and `rect` is writable.
        let read =
            unsafe { CGRectMakeWithDictionaryRepresentation(Some(bounds.downcast_ref::<CFDictionary>()?), &mut rect) };
        read.then_some(())?;
        Some(format!(
            "{} pid={} layer={} {},{},{},{}",
            owner.as_deref().unwrap_or("?"),
            number(pid)?,
            number(layer)?,
            rect.origin.x,
            rect.origin.y,
            rect.size.width,
            rect.size.height
        ))
    }

    /// The answer to `responsible <pid>`. The function is not documented by Apple and may be gone on a later macOS.
    fn responsible(pid: libc::pid_t) -> String {
        type Responsible = unsafe extern "C" fn(libc::pid_t) -> libc::pid_t;
        // SAFETY: a NUL-terminated name, searched in what the process has loaded (libSystem is).
        let symbol = unsafe {
            libc::dlsym(
                libc::RTLD_DEFAULT,
                c"responsibility_get_pid_responsible_for_pid".as_ptr(),
            )
        };
        if symbol.is_null() {
            return "responsible unknown".to_owned();
        }
        // SAFETY: the symbol of this name is the function of this signature: it takes a process id and returns one.
        let call = unsafe { std::mem::transmute::<*mut std::ffi::c_void, Responsible>(symbol) };
        // SAFETY: a plain value; the function only reads what the system knows of that process.
        match unsafe { call(pid) } {
            found if found > 0 => format!("responsible {found}"),
            _ => "responsible unknown".to_owned(),
        }
    }

    /// The desktop picture of the first display, and what the two rules of the library say about it.
    fn picture() -> Result<String, String> {
        let platform = sucrose_platform::current();
        let shown = platform.os_wallpapers().map_err(|error| error.to_string())?;
        let first = shown.first().ok_or("there is no display")?;
        Ok(format!(
            "picture restorable_by_path={} os_wallpaper_restorable={} {}",
            platform.os_picture_restorable(&first.file),
            platform.os_wallpaper_restorable(),
            first.file.display()
        ))
    }

    /// Asks for `path` on every display. On the main thread the library reads the answer back only once, so "kept
    /// another picture" can also mean that macOS was not done yet.
    fn set_picture(path: &str) -> String {
        match sucrose_platform::current().set_os_wallpaper(None, Path::new(path)) {
            Ok(()) => "picture set and shown".to_owned(),
            Err(error) => format!("picture set answered: {error}"),
        }
    }

    /// Posts `name` to every program of the session, delivered at once also to one that is not the active one.
    fn post(name: &str) -> String {
        let center = NSDistributedNotificationCenter::defaultCenter();
        // SAFETY: a notification without an object or user info.
        unsafe {
            center.postNotificationName_object_userInfo_deliverImmediately(&NSString::from_str(name), None, None, true);
        }
        format!("posted {name}")
    }

    /// Asks for native fullscreen and waits for AppKit to say the window is there; `false` when it never does, which
    /// happens on an image (06-PROBE.md, `b_fullscreen_native`).
    fn enter_fullscreen(app: &NSApplication, window: &NSWindow) -> bool {
        // SAFETY: a constant of AppKit that is never written.
        let entered = unsafe { NSWindowDidEnterFullScreenNotification };
        toggle_fullscreen(app, window, entered)
    }

    /// Leaves native fullscreen and waits for AppKit to say the window is out; `false` when it never does.
    fn leave_fullscreen(app: &NSApplication, window: &NSWindow) -> bool {
        // SAFETY: a constant of AppKit that is never written.
        let exited = unsafe { NSWindowDidExitFullScreenNotification };
        toggle_fullscreen(app, window, exited)
    }

    /// Toggles native fullscreen and waits for the notification `done_name`.
    fn toggle_fullscreen(app: &NSApplication, window: &NSWindow, done_name: &NSNotificationName) -> bool {
        let posted = Rc::new(Cell::new(false));
        let seen = Rc::clone(&posted);
        let block = RcBlock::new(move |_: NonNull<NSNotification>| seen.set(true));
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: no queue, so the block runs on the posting thread, which for a window's notification is this one.
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(done_name), None, None, &block) };
        window.toggleFullScreen(None);
        let done = pump_until(app, FULLSCREEN_LIMIT, || posted.get());
        // SAFETY: the token is what this center returned and is removed once.
        unsafe { center.removeObserver((*token).as_ref()) };
        done
    }

    fn screen_of(mtm: MainThreadMarker, id: u32) -> Option<Retained<NSScreen>> {
        let key = NSString::from_str("NSScreenNumber");
        NSScreen::screens(mtm).to_vec().into_iter().find(|screen| {
            screen
                .deviceDescription()
                .objectForKey(&key)
                .and_then(|number| number.downcast_ref::<NSNumber>().map(NSNumber::unsignedIntValue))
                == Some(id)
        })
    }

    /// Makes a display of its own out of a mirror, for the login session.
    fn unmirror(id: u32) -> Result<(), String> {
        let mut configuration = std::ptr::null_mut();
        // SAFETY: a valid out pointer.
        let error = unsafe { CGBeginDisplayConfiguration(&mut configuration) };
        if error != CGError::Success {
            return Err(format!("CGBeginDisplayConfiguration: {}", error.0));
        }
        // SAFETY: the configuration just begun; 0 is the null display, which ends the mirroring.
        let error = unsafe { CGConfigureDisplayMirrorOfDisplay(configuration, id, 0) };
        if error != CGError::Success {
            eprintln!("macos_fixture: CGConfigureDisplayMirrorOfDisplay: {}", error.0);
        }
        // SAFETY: the configuration begun above, completed once.
        let error = unsafe { CGCompleteDisplayConfiguration(configuration, CGConfigureOption::ForSession) };
        if error != CGError::Success {
            return Err(format!("CGCompleteDisplayConfiguration: {}", error.0));
        }
        Ok(())
    }

    /// Puts display `id` in its mode of these points at `scale` pixels a point, and says which modes it has.
    fn set_mode(id: u32, points: [u32; 2], scale: u32) -> Result<(), String> {
        // SAFETY: a constant of CoreGraphics that is never written.
        let duplicates = unsafe { kCGDisplayShowDuplicateLowResolutionModes };
        // Without this option the modes with more pixels than points are left out.
        let options = CFDictionary::from_slices(&[duplicates], &[CFBoolean::new(true)]);
        // SAFETY: the dictionary holds the one option there is, as a CFBoolean.
        let modes = unsafe { CGDisplayCopyAllDisplayModes(id, Some(options.as_opaque())) };
        let modes = modes.ok_or_else(|| format!("display {id} names no modes"))?;
        // SAFETY: CoreGraphics fills this array with CGDisplayMode objects.
        let modes = unsafe { modes.cast_unchecked::<CGDisplayMode>() }.to_vec();
        // Points, then pixels.
        let sizes = |mode: &CGDisplayMode| {
            let mode = Some(mode);
            [
                CGDisplayMode::width(mode),
                CGDisplayMode::height(mode),
                CGDisplayMode::pixel_width(mode),
                CGDisplayMode::pixel_height(mode),
            ]
        };
        let listed: Vec<_> = modes.iter().map(|mode| sizes(mode)).collect();
        eprintln!("macos_fixture: display {id} has the modes (points, pixels) {listed:?}");
        let [width, height] = points;
        let wanted = [width, height, width * scale, height * scale].map(|side| side as usize);
        let mode = modes
            .iter()
            .find(|mode| sizes(mode) == wanted)
            .ok_or_else(|| format!("display {id} has no mode {wanted:?}"))?;
        // SAFETY: a mode of this very display, and no options.
        let error = unsafe { CGDisplaySetDisplayMode(id, Some(mode), None) };
        if error == CGError::Success {
            Ok(())
        } else {
            Err(format!("CGDisplaySetDisplayMode: {}", error.0))
        }
    }

    fn class(name: &CStr) -> Result<&'static AnyClass, String> {
        AnyClass::get(name).ok_or_else(|| format!("there is no class {}", name.to_string_lossy()))
    }

    fn new_object(class: &AnyClass) -> Result<Retained<AnyObject>, String> {
        // SAFETY: `+new` returns an object the caller owns, or nil.
        let object: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
        object.ok_or_else(|| format!("{class:?} gave no object"))
    }

    fn responds(object: &AnyObject, selector: Sel) -> bool {
        // SAFETY: every object of the classes used here is an NSObject, which answers this.
        unsafe { msg_send![object, respondsToSelector: selector] }
    }

    /// Sets the property `key` by key-value coding, which unpacks a number or a value into the property's own type.
    fn set(object: &AnyObject, key: &CStr, setter: Sel, value: &AnyObject) -> Result<(), String> {
        if !responds(object, setter) {
            return Err(format!("no property {}", key.to_string_lossy()));
        }
        let key = NSString::from_str(&key.to_string_lossy());
        // SAFETY: the object has the setter of this key, and each caller passes the kind of value the property holds.
        let () = unsafe { msg_send![object, setValue: value, forKey: &*key] };
        Ok(())
    }

    fn set_number(object: &AnyObject, key: &CStr, setter: Sel, value: u32) -> Result<(), String> {
        set(object, key, setter, &NSNumber::new_u32(value))
    }

    fn make_display(width: u32, height: u32, scale: u32) -> Result<VirtualDisplay, String> {
        let descriptor_class = class(c"CGVirtualDisplayDescriptor")?;
        let display_class = class(c"CGVirtualDisplay")?;
        let settings_class = class(c"CGVirtualDisplaySettings")?;
        let mode_class = class(c"CGVirtualDisplayMode")?;

        let descriptor = new_object(descriptor_class)?;
        let queue: *const DispatchQueue = DispatchQueue::main();
        let queue = queue.cast::<AnyObject>();
        if responds(&descriptor, sel!(setDispatchQueue:)) {
            // SAFETY: the setter takes a dispatch queue, which is an object; the main queue lives as long as the
            // process. What `performSelector:` gives back for it is not used.
            let _: *const AnyObject =
                unsafe { msg_send![&*descriptor, performSelector: sel!(setDispatchQueue:), withObject: queue] };
        } else {
            // SAFETY: as above, the main queue outlives every use.
            let queue = unsafe { &*queue };
            set(&descriptor, c"queue", sel!(setQueue:), queue)?;
        }
        set(
            &descriptor,
            c"name",
            sel!(setName:),
            &NSString::from_str("Sucrose test"),
        )?;
        set_number(&descriptor, c"maxPixelsWide", sel!(setMaxPixelsWide:), width * scale)?;
        set_number(&descriptor, c"maxPixelsHigh", sel!(setMaxPixelsHigh:), height * scale)?;
        let size = NSSize::new(
            f64::from(width) * MILLIMETRES_A_POINT,
            f64::from(height) * MILLIMETRES_A_POINT,
        );
        // SAFETY: an NSSize in an NSValue, what the property holds.
        let millimetres = unsafe { NSValue::valueWithSize(size) };
        set(
            &descriptor,
            c"sizeInMillimeters",
            sel!(setSizeInMillimeters:),
            &millimetres,
        )?;
        set_number(&descriptor, c"vendorID", sel!(setVendorID:), 0x5355)?;
        set_number(&descriptor, c"productID", sel!(setProductID:), scale)?;
        set_number(&descriptor, c"serialNum", sel!(setSerialNum:), 1)?;

        // SAFETY: `+alloc` of a class found above; the initialiser below takes the reference.
        let allocated: Allocated<AnyObject> = unsafe { msg_send![display_class, alloc] };
        // SAFETY: `initWithDescriptor:` takes the descriptor and returns an object the caller owns, or nil.
        let display: Option<Retained<AnyObject>> = unsafe { msg_send![allocated, initWithDescriptor: &*descriptor] };
        let display = display.ok_or("the window server made no display")?;

        // The mode is given in points; with hiDPI the display shows it at two pixels per point.
        // SAFETY: `+alloc` of a class found above.
        let allocated: Allocated<AnyObject> = unsafe { msg_send![mode_class, alloc] };
        // SAFETY: the encoding the probe read is two unsigned 32-bit integers and a double.
        let mode: Option<Retained<AnyObject>> =
            unsafe { msg_send![allocated, initWithWidth: width, height: height, refreshRate: 60.0_f64] };
        let mode = mode.ok_or("no display mode")?;
        let settings = new_object(settings_class)?;
        let modes = NSArray::from_retained_slice(&[mode]);
        set(&settings, c"modes", sel!(setModes:), &modes)?;
        set_number(&settings, c"hiDPI", sel!(setHiDPI:), u32::from(scale == 2))?;
        if !responds(&display, sel!(applySettings:)) {
            return Err("the display takes no settings".to_owned());
        }
        // SAFETY: `applySettings:` takes the settings object and answers whether it took them.
        let applied: bool = unsafe { msg_send![&*display, applySettings: &*settings] };
        if !applied {
            return Err("the display refused the settings".to_owned());
        }
        let key = NSString::from_str("displayID");
        // SAFETY: a readable property of the display, boxed by key-value coding.
        let id: Option<Retained<AnyObject>> = unsafe { msg_send![&*display, valueForKey: &*key] };
        let id = id
            .and_then(|id| id.downcast_ref::<NSNumber>().map(NSNumber::unsignedIntValue))
            .filter(|id| *id != 0)
            .ok_or("the display has no id")?;
        Ok(VirtualDisplay { id, display })
    }

    /// The now playing centre of this program, with an answer to play and to pause: macOS shows as the player a program
    /// that takes commands.
    fn now_playing_center() -> Result<Retained<AnyObject>, String> {
        let commands = class(c"MPRemoteCommandCenter")?;
        // SAFETY: a class method that returns the one shared object.
        let commands: Retained<AnyObject> = unsafe { msg_send![commands, sharedCommandCenter] };
        // `MPRemoteCommandHandlerStatusSuccess`.
        let success = RcBlock::new(|_event: NonNull<AnyObject>| -> isize { 0 });
        // SAFETY: a property of the command centre.
        let play: Retained<AnyObject> = unsafe { msg_send![&*commands, playCommand] };
        // SAFETY: a property of the command centre.
        let pause: Retained<AnyObject> = unsafe { msg_send![&*commands, pauseCommand] };
        for command in [play, pause] {
            // SAFETY: the method takes a block of one event that returns the handler's status, copies it and returns
            // the target it made.
            let _: Retained<AnyObject> = unsafe { msg_send![&*command, addTargetWithHandler: &*success] };
        }
        let center = class(c"MPNowPlayingInfoCenter")?;
        // SAFETY: a class method that returns the one shared object.
        Ok(unsafe { msg_send![center, defaultCenter] })
    }

    /// A picture of one colour as the cover of a track. Not macOS's application icon: with it no track was published
    /// within 50 s on macos-26-intel (run 53096052018), where the probe's player with a picture of its own was heard.
    fn artwork() -> Result<Retained<AnyObject>, String> {
        let mut png = io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(64, 64, image::Rgb([240, 140, 20]))
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|error| format!("the cover cannot be made: {error}"))?;
        let cover = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png.get_ref()))
            .ok_or("macOS does not read the cover")?;
        // The block keeps the image, so the pointer it hands out lasts as long as the block does.
        let picture = RcBlock::new(move |_size: NSSize| -> *const NSImage { Retained::as_ptr(&cover) });
        let item = class(c"MPMediaItemArtwork")?;
        // SAFETY: `+alloc` of a class found above; the initialiser below takes the reference.
        let allocated: Allocated<AnyObject> = unsafe { msg_send![item, alloc] };
        let size = NSSize::new(64.0, 64.0);
        // SAFETY: the initialiser takes the size and a block that returns an NSImage for a size, which it copies.
        let artwork: Option<Retained<AnyObject>> =
            unsafe { msg_send![allocated, initWithBoundsSize: size, requestHandler: &*picture] };
        artwork.ok_or_else(|| "MediaPlayer made no artwork".to_owned())
    }

    fn put(track: &AnyObject, key: &NSString, value: &AnyObject) {
        // SAFETY: a mutable dictionary, which copies the key and keeps the value.
        let () = unsafe { msg_send![track, setObject: value, forKey: key] };
    }

    /// Tells macOS what this program plays, or nothing.
    fn publish(center: &AnyObject, track: Option<&AnyObject>, state: usize) {
        // SAFETY: the setter takes a dictionary of these keys, which it copies, or nil.
        let () = unsafe { msg_send![center, setNowPlayingInfo: track] };
        // SAFETY: the setter takes an `MPNowPlayingPlaybackState`, an `NSUInteger`.
        let () = unsafe { msg_send![center, setPlaybackState: state] };
    }

    /// A point in CoreGraphics points.
    fn point(x: &str, y: &str) -> Result<CGPoint, String> {
        let number = |word: &str| word.parse::<f64>().map_err(|error| format!("{word}: {error}"));
        Ok(CGPoint {
            x: number(x)?,
            y: number(y)?,
        })
    }

    /// Moves the pointer for `seconds`, once every 16 ms, from `from` 200 points to the right and back, 4 points a move.
    /// The caller has checked that this runs on a CI runner.
    fn sweep(from: CGPoint, seconds: &str) -> Result<String, String> {
        let seconds: f64 = seconds.parse().map_err(|error| format!("{seconds}: {error}"))?;
        let started = Instant::now();
        let mut moves = 0_u32;
        while started.elapsed().as_secs_f64() < seconds {
            let step = moves % 100;
            let at = CGPoint {
                x: from.x + f64::from(step.min(100 - step)) * 4.0,
                y: from.y,
            };
            let event = mouse_event(CGEventType::MouseMoved, at, CGMouseButton::Left)?;
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
            moves += 1;
            thread::sleep(Duration::from_millis(16));
        }
        Ok(format!("input access={} moves={moves}", CGPreflightPostEventAccess()))
    }

    /// The button `name` names, with the event types of its press and its release.
    fn button(name: &str) -> Result<(CGMouseButton, CGEventType, CGEventType), String> {
        match name {
            "left" => Ok((
                CGMouseButton::Left,
                CGEventType::LeftMouseDown,
                CGEventType::LeftMouseUp,
            )),
            "right" => Ok((
                CGMouseButton::Right,
                CGEventType::RightMouseDown,
                CGEventType::RightMouseUp,
            )),
            "middle" => Ok((
                CGMouseButton::Center,
                CGEventType::OtherMouseDown,
                CGEventType::OtherMouseUp,
            )),
            other => Err(format!("{other}: left, right or middle")),
        }
    }

    fn mouse_event(kind: CGEventType, at: CGPoint, button: CGMouseButton) -> Result<CFRetained<CGEvent>, String> {
        CGEvent::new_mouse_event(None, kind, at, button).ok_or_else(|| "no mouse event".to_owned())
    }
}

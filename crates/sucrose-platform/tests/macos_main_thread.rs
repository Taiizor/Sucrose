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
        cell::{Cell, RefCell},
        collections::{HashSet, VecDeque},
        env,
        ffi::c_void,
        fs,
        io::{BufRead, BufReader, Write},
        mem,
        os::unix::{fs::MetadataExt, process::ExitStatusExt},
        path::{Path, PathBuf},
        process::{self, Child, ChildStdin, Command, Stdio},
        ptr::{self, NonNull},
        rc::Rc,
        sync::{Arc, Mutex, PoisonError, mpsc},
        thread,
        time::{Duration, Instant},
    };

    use block2::RcBlock;
    use dispatch2::DispatchQueue;
    use objc2::{
        ClassType, MainThreadMarker, MainThreadOnly, Message, msg_send,
        rc::{Retained, autoreleasepool},
        runtime::{AnyClass, AnyObject, AnyProtocol, Imp, NSObject, NSObjectProtocol as _, Sel},
        sel,
    };
    use objc2_app_kit::{
        NSAccessibility, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
        NSApplicationDidChangeScreenParametersNotification, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType,
        NSMenu, NSMenuDidAddItemNotification, NSMenuDidBeginTrackingNotification, NSSavePanel, NSStatusBarButton,
        NSStatusWindowLevel, NSView, NSWindow, NSWindowOcclusionState, NSWorkspace,
        NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidWakeNotification,
        NSWorkspaceSessionDidBecomeActiveNotification, NSWorkspaceSessionDidResignActiveNotification,
        NSWorkspaceWillPowerOffNotification, NSWorkspaceWillSleepNotification,
    };
    use objc2_core_foundation::{CFRetained, CFRunLoop, CGRect, kCFRunLoopDefaultMode};
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGColor, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGRectNull,
        CGWindowImageOption, CGWindowListOption, kCGColorSpaceSRGB,
    };
    use objc2_foundation::{
        NSArray, NSDate, NSDefaultRunLoopMode, NSDistributedNotificationCenter, NSNotification, NSNotificationCenter,
        NSNotificationName, NSPoint, NSRect, NSRunLoopCommonModes, NSSize, NSString,
    };
    use sucrose_platform::{
        DesktopSurface, EventLoop, Flow, ForegroundWindow, LoopEnd, LoopEvent, LoopSignals, MonitorInfo,
        PlacementVerdict, PlatformError, PowerEvent, RectPx, SessionEvent, SessionSnapshot, Tray, TrayAction,
        TrayEntry, TrayImages,
        macos::{WindowEntry, foreground_description, playing_activity, surface_level, window_server_windows},
        pick_save_path,
    };

    /// `data1` of the event the application check posts, and of the one it sends while that one is handled.
    const OUTER_EVENT: isize = 0x0535;
    const INNER_EVENT: isize = 0x0536;
    /// A loop that never ends fails the run instead of hanging it.
    const WATCHDOG: Duration = Duration::from_secs(300);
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
    /// How long the save panel check waits for the panel and its answer. `+savePanel` itself can hold the main thread for
    /// a minute on a hosted Mac before it gives up.
    const PANEL_LIMIT: Duration = Duration::from_secs(120);
    /// How long the status item may take to appear or to go, and a chosen item to arrive.
    const TRAY_LIMIT: Duration = Duration::from_secs(5);
    /// When a menu the loop could not close is closed for it.
    const MENU_GUARD: Duration = Duration::from_secs(10);
    /// Drives the steps of the notification checks.
    const STEP: u32 = 13;
    /// How often [`STEP`] fires.
    const STEP_MS: u32 = 100;
    /// The 50 ms timer of the run loop in the activity checks.
    const CADENCE: u32 = 14;
    /// How long one step of the notification checks may take.
    const STEP_LIMIT: Duration = Duration::from_secs(15);
    /// The ticks a step's result has to stay as it is, so that a second event of the same kind fails it.
    const HOLD: u32 = 10;
    /// How long nobody asks for the screen saver before the check that its observers went.
    const QUIET: Duration = Duration::from_secs(13);
    /// The argument that makes this binary run the power-off check instead of the whole run.
    pub(super) const POWER_OFF_CHILD: &str = "--power-off-child";
    /// How long the power-off child may take. Well under [`WATCHDOG`], which the parent started first: with the same
    /// limit the parent would end before it could print what a hanging child had said.
    const CHILD_WATCHDOG: Duration = Duration::from_secs(30);
    /// What the power-off child prints when its handler got [`LoopEvent::EndSession`].
    const ENDED: &str = "macos_main_thread: the power-off child got EndSession";
    /// The variable that asks for the checks with a second, virtual display (the fixture's).
    const VIRTUAL_DISPLAY: &str = "SUCROSE_TEST_VIRTUAL_DISPLAY";
    /// How long the fixture may take to answer a command.
    const ANSWER_LIMIT: Duration = Duration::from_secs(30);

    pub(super) fn run() {
        thread::spawn(|| {
            thread::sleep(WATCHDOG);
            eprintln!("macos_main_thread: timed out");
            process::exit(1);
        });
        // Before anything of AppKit: what the process that started this one handed down.
        eprintln!(
            "macos_main_thread: a 50 ms sleep at the start (wakes a second, longest gap ms): {}; {}",
            sleeping(Duration::from_secs(2), false)
                .join()
                .expect("the timer thread"),
            timer_policy()
        );
        refused_off_the_main_thread();
        event_loop_checks();
        notification_checks();
        power_off_check();
        identity_checks();
        surface_checks();
        display_checks();
        held_frame_checks();
        foreground_checks();
        activity_checks();
        tray_checks();
        // Last: it makes this process the active application.
        save_panel_checks();
    }

    /// The service's menu bar icon, built from the image the service ships: a template image 18 points high, the tooltip
    /// whole, dimmed and back, a menu of its own that a press of the button opens and that does not hold the loop, changed
    /// in place and filled again, an item chosen, and nothing left when it drops. It reads all of it through AppKit and the
    /// window server: the library exports nothing for it.
    fn tray_checks() {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let png =
            fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/sucrose/assets/TrayIconTemplate.png"))
                .expect("the template image of the service");
        // The ICO files are Windows' own.
        let images = TrayImages {
            ico: &[],
            ico_paused: &[],
            template_png: png.leak(),
        };

        // The status item shows its menu only while it is open, so the NSMenu is taken from the notification AppKit posts
        // for each item that is added to a menu.
        let menus: Rc<RefCell<Vec<Retained<NSMenu>>>> = Rc::default();
        let seen = Rc::clone(&menus);
        let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
            // SAFETY: the center hands the block a notification that lives for the call.
            let object = unsafe { notification.as_ref() }.object();
            if let Some(menu) = object.and_then(|object| object.downcast::<NSMenu>().ok()) {
                seen.borrow_mut().push(menu);
            }
        });
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: a constant of AppKit that is never written.
        let item_added = unsafe { NSMenuDidAddItemNotification };
        // SAFETY: no object filter and no queue, so the block runs inside the post. Only this thread fills a menu here,
        // so the block, whose captures are not `Send`, runs on this thread alone.
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(item_added), None, None, &block) };

        run_loop_for(Duration::from_secs(1));
        assert!(
            status_items(mtm).is_empty(),
            "no status item yet: {:?}",
            app_windows(mtm)
        );
        let resident_before = resident_kib();
        let chosen: Arc<Mutex<Vec<TrayAction>>> = Arc::default();
        let heard = Arc::clone(&chosen);
        let started = Instant::now();
        let mut tray = Tray::new(
            images,
            false,
            "Sucrose",
            &tray_entries("Open Sucrose", true),
            move |action| heard.lock().unwrap_or_else(PoisonError::into_inner).push(action),
        )
        .unwrap_or_else(|error| panic!("cannot build the tray: {error}"));
        let shown = settle_until(|| status_items(mtm).len() == 1);
        let listed = settle_until(|| !menu_bar_windows().is_empty());
        let major = macos_major();
        eprintln!(
            "macos_main_thread: status item on macOS {major} after {:?}: shown {shown}, listed {listed}, windows (class, \
             visible, level, frame) {:?}, window server {:?}",
            started.elapsed(),
            app_windows(mtm),
            window_server_windows(process::id())
        );
        assert!(shown, "waited for one visible window with a status bar button");
        if listed {
            let entry = menu_bar_windows()[0];
            assert!(
                entry.bounds[1] < 40.0 && entry.bounds[3] <= 40.0,
                "not in the menu bar: {entry:?}"
            );
        } else {
            // From macOS 26 on, Control Center draws the menu bar items of the applications in windows of its own.
            assert!(
                major >= 26,
                "the window server lists no window of this process at level 25"
            );
            eprintln!("macos_main_thread: the status item is not listed under this process on macOS {major}");
        }

        {
            let (window, button) = status_items(mtm).remove(0);
            let image = button.image().expect("the button has an image");
            let size = image.size();
            eprintln!(
                "macos_main_thread: status item level {}, image template {} of {} x {} points",
                window.level(),
                image.isTemplate(),
                size.width,
                size.height
            );
            assert!(image.isTemplate(), "not a template image");
            assert!((size.height - 18.0).abs() < 0.01, "{} points high", size.height);
            assert!((size.width - 18.0).abs() < 0.01, "{} points wide", size.width);
            assert!(!button.appearsDisabled(), "built while not paused");

            let views = button.subviews();
            let views: Vec<String> = (0..views.count())
                .map(|index| views.objectAtIndex(index).class().name().to_string_lossy().into_owned())
                .collect();
            let name = button.accessibilityLabel().map(|name| name.to_string());
            eprintln!(
                "macos_main_thread: status button views {views:?}, accessibility label {name:?}, title {:?}, image \
                 description {:?}, element {}",
                button.accessibilityTitle().map(|title| title.to_string()),
                image.accessibilityDescription().map(|text| text.to_string()),
                button.isAccessibilityElement()
            );
            assert!(
                !views.iter().any(|class| class == "TaoTrayTarget"),
                "a view of tray-icon still takes the clicks: {views:?}"
            );
            assert_eq!(name.as_deref(), Some("Sucrose"), "the item has no name for VoiceOver");

            let long = format!("{} end", "é".repeat(296));
            assert_eq!(long.chars().count(), 300);
            tray.set_tooltip(&long);
            assert_eq!(button.toolTip().map(|tooltip| tooltip.to_string()), Some(long));
            tray.set_paused(true);
            assert!(button.appearsDisabled(), "not dimmed");
            tray.set_paused(false);
            assert!(!button.appearsDisabled(), "still dimmed");
        }

        // The top menu is the one whose first item is the entries' first; AppKit may fill menus of its own.
        let menu = menus
            .borrow()
            .iter()
            .find(|menu| {
                menu.numberOfItems() > 0
                    && menu
                        .itemAtIndex(0)
                        .is_some_and(|item| item.title().to_string() == "Open Sucrose")
            })
            .cloned()
            .expect("AppKit posted no added item while the menu was filled");
        // Nothing more is wanted from the notification: the trays built below go with their menus.
        // SAFETY: the token is what this center returned for the block observer and is removed once.
        unsafe { center.removeObserver((*token).as_ref()) };
        menus.borrow_mut().clear();
        // SAFETY: the menu is the tray's, which is alive here, and so is any menu above it.
        let above = unsafe { menu.supermenu() };
        assert!(above.is_none(), "the menu with the first entry is not the top one");
        let title = |index: isize| menu.itemAtIndex(index).map(|item| item.title().to_string());
        eprintln!(
            "macos_main_thread: tray measurement rss_kib_before={resident_before} rss_kib_shown={}",
            resident_kib()
        );
        press_checks(mtm, &menu, 4);
        assert_eq!(menu.numberOfItems(), 4);
        assert_eq!(title(0).as_deref(), Some("Open Sucrose"));
        let submenu = menu.itemAtIndex(3).and_then(|item| item.submenu());
        assert_eq!(submenu.map(|submenu| submenu.numberOfItems()), Some(2));
        tray.apply(&tray_entries("Open Sucrose (running)", true))
            .expect("another label");
        assert_eq!(menu.numberOfItems(), 4, "a new label keeps the items");
        assert_eq!(title(0).as_deref(), Some("Open Sucrose (running)"));
        tray.apply(&tray_entries("Open Sucrose", false))
            .expect("another structure");
        assert_eq!(menu.numberOfItems(), 3, "the menu is filled again");
        assert_eq!(title(0).as_deref(), Some("Open Sucrose"));
        press_checks(mtm, &menu, 3);

        menu.performActionForItemAtIndex(0);
        let reached = settle_until(|| !chosen.lock().unwrap_or_else(PoisonError::into_inner).is_empty());
        let actions = chosen.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert!(reached && actions == [TrayAction::Open], "chosen: {actions:?}");
        let policy = NSApplication::sharedApplication(mtm).activationPolicy();
        assert_eq!(
            policy,
            NSApplicationActivationPolicy::Accessory,
            "the service has no Dock icon"
        );

        drop(menu);
        drop(tray);
        assert!(
            settle_until(|| status_items(mtm).is_empty() && menu_bar_windows().is_empty()),
            "the status item stays after the drop: {:?}",
            app_windows(mtm)
        );
        let windows = app_windows(mtm).len();
        for cycle in 1..=5 {
            let paused = cycle % 2 == 0;
            let tray = Tray::new(images, paused, "Sucrose", &tray_entries("Open Sucrose", true), |_| {})
                .unwrap_or_else(|error| panic!("cycle {cycle}: cannot build the tray: {error}"));
            assert!(
                settle_until(|| status_items(mtm).len() == 1),
                "cycle {cycle}: one status item: {:?}",
                app_windows(mtm)
            );
            assert_eq!(
                status_items(mtm)[0].1.appearsDisabled(),
                paused,
                "cycle {cycle}: a tray built while paused starts dimmed"
            );
            drop(tray);
            assert!(
                settle_until(|| status_items(mtm).is_empty() && menu_bar_windows().is_empty()),
                "cycle {cycle}: the status item stays: {:?}",
                app_windows(mtm)
            );
        }
        eprintln!(
            "macos_main_thread: windows after one tray {windows}, after five more {}",
            app_windows(mtm).len()
        );
        eprintln!("macos_main_thread: tray checks passed");
    }

    /// Presses the status item's button, as the keyboard and VoiceOver do, and asks the loop to end while the menu is
    /// open. The menu AppKit opens has to be `menu` itself, the one the tray changes in place, with `items` rows, and the
    /// loop has to end although nobody closes it.
    fn press_checks(mtm: MainThreadMarker, menu: &NSMenu, items: isize) {
        let opened: Rc<RefCell<Option<Retained<NSMenu>>>> = Rc::default();
        let seen = Rc::clone(&opened);
        let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
            // SAFETY: the center hands the block a notification that lives for the call.
            let object = unsafe { notification.as_ref() }.object();
            if let Some(menu) = object.and_then(|object| object.downcast::<NSMenu>().ok()) {
                seen.borrow_mut().replace(menu);
            }
        });
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: a constant of AppKit that is never written.
        let began = unsafe { NSMenuDidBeginTrackingNotification };
        // SAFETY: no object filter and no queue, so the block runs inside the post. A menu opens on this thread alone, so
        // the block, whose captures are not `Send`, runs on this thread alone.
        let token = unsafe { center.addObserverForName_object_queue_usingBlock(Some(began), None, None, &block) };

        let (_, button) = autoreleasepool(|_| status_items(mtm)).remove(0);
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let timers = event_loop.timers();
        timers.set(STEP, STEP_MS);
        // SAFETY: a constant of Foundation that is never written.
        let common = NSArray::from_slice(&[unsafe { NSRunLoopCommonModes }]);
        // A menu that stays open although the loop was asked to end is closed here, so that it fails and does not hang.
        // SAFETY: `-[NSObject performSelector:withObject:afterDelay:inModes:]` with a selector of the menu that takes no
        // argument; the run loop retains its target.
        let () = unsafe {
            msg_send![
                menu,
                performSelector: sel!(cancelTracking),
                withObject: None::<&AnyObject>,
                afterDelay: MENU_GUARD.as_secs_f64(),
                inModes: &*common
            ]
        };
        // The press comes from the run loop, not from the handler, as the keyboard's does: a quit that arrives while a
        // handler runs waits for it to return.
        // SAFETY: `performClick:` takes the sender, nil here; the run loop retains its target.
        let () = unsafe {
            msg_send![
                &*button,
                performSelector: sel!(performClick:),
                withObject: None::<&AnyObject>,
                afterDelay: 0.3_f64
            ]
        };
        let started = Instant::now();
        let mut asked = None::<Instant>;
        let end = event_loop.run(|event| {
            let waiting = opened.borrow().is_none() && started.elapsed() < TRAY_LIMIT;
            if event != LoopEvent::Timer(STEP) || waiting {
                return Flow::Continue;
            }
            timers.kill(STEP);
            asked = Some(Instant::now());
            Flow::Exit
        });
        let took = asked.map(|asked| asked.elapsed());
        assert_eq!(end, LoopEnd::Quit);
        // SAFETY: the class method that takes back what was asked for above, which has not run.
        let () = unsafe { msg_send![NSObject::class(), cancelPreviousPerformRequestsWithTarget: menu] };
        // SAFETY: the token is what this center returned for the block observer and is removed once.
        unsafe { center.removeObserver((*token).as_ref()) };
        let opened = opened.borrow_mut().take();
        eprintln!(
            "macos_main_thread: a press of the status item opened {:?} rows, the loop ended {took:?} after it was asked to",
            opened.as_ref().map(|menu| menu.numberOfItems())
        );
        let opened = opened.expect("the press opened no menu: the status item has none");
        assert!(
            ptr::eq(&*opened, menu),
            "the press opened another menu than the tray fills"
        );
        assert_eq!(opened.numberOfItems(), items);
        let took = took.expect("the loop was not asked to end");
        assert!(took < TRAY_LIMIT, "an open menu held the loop for {took:?}");
    }

    /// A menu as the service's is made: items, a separator and a submenu; without `settings` one row less.
    fn tray_entries(open: &str, settings: bool) -> Vec<TrayEntry> {
        let item = |action, text: &str| TrayEntry::Item {
            action,
            text: text.to_owned(),
            enabled: true,
        };
        let mut entries = vec![item(TrayAction::Open, open)];
        if settings {
            entries.push(item(TrayAction::Settings, "Settings"));
        }
        entries.push(TrayEntry::Separator);
        entries.push(TrayEntry::Submenu {
            text: "Report Issue".to_owned(),
            enabled: true,
            items: vec![
                item(TrayAction::ReportIssue, "Report an Issue"),
                item(TrayAction::CreateLogFile, "Create Log File"),
            ],
        });
        entries
    }

    /// The visible windows of this process that hold a status bar button, each with it: AppKit draws a menu bar item of
    /// the application in such a window.
    fn status_items(mtm: MainThreadMarker) -> Vec<(Retained<NSWindow>, Retained<NSStatusBarButton>)> {
        // This binary's `main` has no pool of its own: without one here the lists AppKit answers with, and the windows in
        // them, would never be released.
        autoreleasepool(|_| {
            let windows = NSApplication::sharedApplication(mtm).windows();
            (0..windows.count())
                .map(|index| windows.objectAtIndex(index))
                .filter(|window| window.isVisible())
                .filter_map(|window| {
                    let button = button_in(&*window.contentView()?)?;
                    Some((window, button))
                })
                .collect()
        })
    }

    fn button_in(view: &NSView) -> Option<Retained<NSStatusBarButton>> {
        if let Some(button) = view.downcast_ref::<NSStatusBarButton>() {
            return Some(button.retain());
        }
        let children = view.subviews();
        (0..children.count()).find_map(|index| button_in(&children.objectAtIndex(index)))
    }

    /// Every window of this process: class, visible, level and frame, so that a failure says what was there.
    fn app_windows(mtm: MainThreadMarker) -> Vec<(String, bool, isize, NSRect)> {
        autoreleasepool(|_| {
            let windows = NSApplication::sharedApplication(mtm).windows();
            (0..windows.count())
                .map(|index| windows.objectAtIndex(index))
                .map(|window| {
                    (
                        window.class().name().to_string_lossy().into_owned(),
                        window.isVisible(),
                        window.level(),
                        window.frame(),
                    )
                })
                .collect()
        })
    }

    /// The windows of this process the window server shows at the level of the menu bar's items.
    fn menu_bar_windows() -> Vec<WindowEntry> {
        window_server_windows(process::id())
            .into_iter()
            .filter(|window| window.onscreen && isize::try_from(window.layer) == Ok(NSStatusWindowLevel))
            .collect()
    }

    /// Lets the loop run until `done`, at most [`TRAY_LIMIT`]; whether it became so.
    fn settle_until(done: impl Fn() -> bool) -> bool {
        let started = Instant::now();
        loop {
            run_loop_for(Duration::from_millis(200));
            if done() {
                return true;
            }
            if started.elapsed() > TRAY_LIMIT {
                return false;
            }
        }
    }

    /// The resident size of this process, as `ps` reports it.
    fn resident_kib() -> u64 {
        let output = Command::new("/bin/ps")
            .args(["-o", "rss=", "-p", &process::id().to_string()])
            .output()
            .expect("ps runs");
        String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .unwrap_or_else(|error| panic!("no resident size in {output:?}: {error}"))
    }

    /// The major version of the macOS the run is on.
    fn macos_major() -> u32 {
        let output = Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .expect("sw_vers runs");
        let version = String::from_utf8_lossy(&output.stdout);
        version
            .trim()
            .split('.')
            .next()
            .and_then(|major| major.parse().ok())
            .unwrap_or_else(|| panic!("no version in {output:?}"))
    }

    /// The save panel asked for by another thread: the main loop shows it, it is cancelled here, and the thread gets
    /// nothing. The panel is closed again, so no window is left over the later tests. Where macOS makes no panel, the
    /// thread still gets nothing and the process lives, which is all that is checked then, and said.
    fn save_panel_checks() {
        const TITLE: &str = "Sucrose test";
        const FILTER: &str = "Zip Files|*.zip";
        const NAME: &str = "sucrose-test.zip";

        assert!(sucrose_platform::current().capabilities().save_dialog);
        let mtm = MainThreadMarker::new().expect("the main thread");
        // A call from the main thread would wait for itself: it answers at once.
        assert_eq!(pick_save_path(TITLE, FILTER, NAME), None);

        let (answer, answered) = mpsc::channel();
        let asking = thread::spawn(move || {
            let _ = answer.send(pick_save_path(TITLE, FILTER, NAME));
        });
        let panels = move || -> Vec<Retained<NSWindow>> {
            let windows = NSApplication::sharedApplication(mtm).windows();
            (0..windows.count())
                .map(|index| windows.objectAtIndex(index))
                .filter(|window| window.downcast_ref::<NSSavePanel>().is_some() && window.isVisible())
                .collect()
        };

        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let timers = event_loop.timers();
        timers.set(STEP, STEP_MS);
        let started = Instant::now();
        let (mut shown, mut cancelled, mut chosen) = (None::<Duration>, None::<Instant>, None);
        let end = event_loop.run(|event| {
            if event != LoopEvent::Timer(STEP) {
                return Flow::Continue;
            }
            if let Ok(path) = answered.try_recv() {
                chosen = Some(path);
            } else if started.elapsed() < PANEL_LIMIT {
                for window in panels() {
                    let Some(panel) = window.downcast_ref::<NSSavePanel>() else {
                        continue;
                    };
                    let after = *shown.get_or_insert_with(|| {
                        eprintln!(
                            "macos_main_thread: the save panel after {:?}: message {}, name {}, folder {:?}, level {}",
                            started.elapsed(),
                            panel.message(),
                            panel.nameFieldStringValue(),
                            panel.directoryURL().and_then(|url| url.to_file_path()),
                            panel.level()
                        );
                        started.elapsed()
                    });
                    // A moment after it shows, and again each second while it has not answered.
                    if started.elapsed() >= after + Duration::from_millis(500)
                        && cancelled.is_none_or(|last| last.elapsed() >= Duration::from_secs(1))
                    {
                        // SAFETY: the panel's own cancel action, which takes any sender, nil included.
                        unsafe { panel.cancel(None) };
                        cancelled = Some(Instant::now());
                    }
                }
                return Flow::Continue;
            }
            timers.kill(STEP);
            Flow::Exit
        });
        assert_eq!(end, LoopEnd::Quit);

        let windows = NSApplication::sharedApplication(mtm).windows();
        let windows: Vec<(String, bool)> = (0..windows.count())
            .map(|index| windows.objectAtIndex(index))
            .map(|window| (window.class().name().to_string_lossy().into_owned(), window.isVisible()))
            .collect();
        eprintln!(
            "macos_main_thread: the save panel showed after {shown:?}, answer {chosen:?} after {:?}; windows (class, visible) {windows:?}",
            started.elapsed()
        );
        assert_eq!(
            chosen,
            Some(None),
            "waited for the asking thread to be answered with nothing; the panel showed after {shown:?}"
        );
        // Only now: a thread without an answer would never join.
        asking.join().expect("the asking thread ends");
        run_loop_for(Duration::from_millis(500));
        assert!(panels().is_empty(), "the save panel is still on screen");
        if shown.is_some() {
            eprintln!("macos_main_thread: save panel checks passed");
        } else {
            eprintln!("macos_main_thread: the save panel could not be made on this image");
            eprintln!("macos_main_thread: save panel not checked: only the empty answer of pick_save_path was");
        }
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

        put_back_checks(&surface, primary.work, factor);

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

    /// The window of a surface, through the view whose address is its handle.
    fn window_of(surface: &DesktopSurface) -> Retained<NSWindow> {
        view_of(surface).window().expect("the view is in a window")
    }

    fn view_of(surface: &DesktopSurface) -> &NSView {
        let address = usize::try_from(surface.native_handle()).expect("a pointer fits");
        // SAFETY: the handle is the exposed address of the view the live surface owns, the borrow of the surface
        // keeps it alive, and this is the main thread.
        unsafe { &*ptr::with_exposed_provenance::<NSView>(address) }
    }

    /// `rect` in the window server's points, as x, y, width and height.
    fn points_of(rect: RectPx, factor: f64) -> [f64; 4] {
        [rect.left, rect.top, rect.width(), rect.height()].map(|edge| f64::from(edge) / factor)
    }

    fn at(entry: &WindowEntry, want: [f64; 4]) -> bool {
        entry
            .bounds
            .iter()
            .zip(want)
            .all(|(got, want)| (got - want).abs() <= 1.0)
    }

    fn entry_of(number: u32) -> WindowEntry {
        let windows = window_server_windows(process::id());
        *find_window(&windows, number).unwrap_or_else(|| panic!("no window {number} in {windows:?}"))
    }

    /// Runs the loop until the server lists the window of `number` at `want` and at the surface's level.
    fn wait_for_window_at(number: u32, want: [f64; 4], what: &str) {
        let started = Instant::now();
        loop {
            run_loop_for(Duration::from_millis(300));
            let entry = entry_of(number);
            if at(&entry, want) && entry.layer == surface_level() {
                eprintln!("macos_main_thread: {what}: {entry:?} after {:?}", started.elapsed());
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "{what}: {entry:?}, expected bounds {want:?} at level {}",
                surface_level()
            );
        }
    }

    /// A window moved and re-levelled behind the surface's back is put back after a display change and after a Space
    /// change, both posted by the test: that the surface listens and puts back, not that macOS posts them.
    fn put_back_checks(surface: &DesktopSurface, rect: RectPx, factor: f64) {
        let number = surface.window_number();
        let want = points_of(rect, factor);
        // SAFETY: a constant of AppKit that is never written.
        let space = unsafe { NSWorkspaceActiveSpaceDidChangeNotification };
        let changes: [(&str, &dyn Fn()); 2] = [
            ("put back after a display change", &post_screen_change),
            ("put back after a Space change", &|| {
                post(&NSWorkspace::sharedWorkspace().notificationCenter(), space);
            }),
        ];
        for (what, change) in changes {
            let window = window_of(surface);
            window.setFrame_display(NSRect::new(NSPoint::new(40.0, 40.0), NSSize::new(200.0, 150.0)), true);
            window.setLevel(0);
            run_loop_for(Duration::from_millis(500));
            let moved = entry_of(number);
            eprintln!("macos_main_thread: moved away: {moved:?}");
            assert!(!at(&moved, want), "the test did not move the window: {moved:?}");
            change();
            wait_for_window_at(number, want, what);
        }
    }

    /// The count of windows over several attach and drop cycles, and, when the runner has one, a second display.
    fn display_checks() {
        let platform = sucrose_platform::current();
        let monitors = platform.monitors();
        let primary = monitors.first().expect("the OS reports a monitor");
        cycle_checks(primary.rect);
        if env::var_os(VIRTUAL_DISPLAY).is_some_and(|value| value == "1") {
            second_display_checks();
        } else {
            eprintln!("macos_main_thread: second display not tested");
        }
        eprintln!("macos_main_thread: display checks passed");
    }

    /// Surfaces are attached and dropped on every display change, so none may stay in the window server's list.
    fn cycle_checks(rect: RectPx) {
        run_loop_for(Duration::from_secs(1));
        let before = window_server_windows(process::id()).len();
        let mut left = Vec::new();
        for cycle in 1..=5 {
            let surface = DesktopSurface::attach(rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));
            run_loop_for(Duration::from_millis(300));
            drop(surface);
            let started = Instant::now();
            loop {
                run_loop_for(Duration::from_millis(100));
                left = window_server_windows(process::id());
                if left.len() == before || started.elapsed() > Duration::from_secs(5) {
                    break;
                }
            }
            eprintln!(
                "macos_main_thread: cycle {cycle}: {} windows after {:?}",
                left.len(),
                started.elapsed()
            );
        }
        eprintln!(
            "macos_main_thread: windows before the cycles {before}, after {}",
            left.len()
        );
        assert_eq!(
            left.len(),
            before,
            "windows left behind by five attach and drop cycles: {left:?}"
        );
    }

    /// The windows of this process that are on screen at the surface's level, the front one first.
    fn surface_windows() -> Vec<WindowEntry> {
        window_server_windows(process::id())
            .into_iter()
            .filter(|window| window.onscreen && window.layer == surface_level())
            .collect()
    }

    /// Runs the loop until the server lists `count` windows on screen at the surface's level.
    fn wait_for_surface_windows(count: usize) -> Vec<WindowEntry> {
        let started = Instant::now();
        loop {
            run_loop_for(Duration::from_millis(300));
            let windows = surface_windows();
            if windows.len() == count {
                return windows;
            }
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "expected {count} windows at the surface's level: {windows:?}"
            );
        }
    }

    /// `CGWindowListCreateImage`, as src/os_macos/hold.rs looks it up.
    type CreateImage = unsafe extern "C" fn(CGRect, u32, u32, u32) -> *mut CGImage;

    /// The colour of what the window server shows for the window of `surface`: red, green and blue in sRGB, its whole
    /// picture drawn into one pixel.
    fn colour_of(surface: &DesktopSurface) -> [u8; 3] {
        // SAFETY: a NUL-terminated name, searched in what the process has loaded (CoreGraphics is linked).
        let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"CGWindowListCreateImage".as_ptr()) };
        assert!(!symbol.is_null(), "this macOS has no CGWindowListCreateImage");
        // SAFETY: the symbol of this name is the function of this signature (CGWindow.h).
        let create = unsafe { mem::transmute::<*mut c_void, CreateImage>(symbol) };
        // SAFETY: a constant of CoreGraphics that is never written; it asks for the window's own bounds.
        let bounds = unsafe { CGRectNull };
        // SAFETY: plain values; the list is the one window of the surface.
        let image = unsafe {
            create(
                bounds,
                CGWindowListOption::OptionIncludingWindow.0,
                surface.window_number(),
                CGWindowImageOption::BoundsIgnoreFraming.0,
            )
        };
        let image = NonNull::new(image).expect("the window server gives a picture of the own window");
        // SAFETY: a non-null result is an image the caller owns, released once when this is dropped.
        let image = unsafe { CFRetained::from_raw(image) };
        // SAFETY: a constant of CoreGraphics that is never written.
        let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).expect("the sRGB colour space");
        let mut pixel = [0_u8; 4];
        // SAFETY: `pixel` is one row of one pixel of four bytes, as the context is told, and outlives the context, which is
        // dropped before the bytes are read.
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
        CGContext::draw_image(
            Some(&context),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0)),
            Some(&image),
        );
        drop(context);
        [pixel[0], pixel[1], pixel[2]]
    }

    /// The window of `surface` shows the colour whose one lit channel is `channel` (0 red, 1 green, 2 blue).
    fn shows_channel(surface: &DesktopSurface, channel: usize, what: &str) {
        let colour = colour_of(surface);
        eprintln!("macos_main_thread: {what}: the surface shows {colour:?}");
        assert!(
            (0..3).all(|at| if at == channel {
                colour[at] > 180
            } else {
                colour[at] < 90
            }),
            "{what}: {colour:?}"
        );
    }

    /// Whether macOS counts at least a part of the surface's window as visible, which WebKit and Chromium ask before a page
    /// draws a frame.
    fn is_visible(surface: &DesktopSurface) -> bool {
        window_of(surface)
            .occlusionState()
            .contains(NSWindowOcclusionState::Visible)
    }

    /// The held frame of `surface` is a view of the surface's own window: in front of the engine's view, as large as the
    /// window, and no second window that would cover the first.
    fn held_in_the_window(surface: &DesktopSurface, what: &str) {
        let windows = wait_for_surface_windows(1);
        assert_eq!(windows[0].number, surface.window_number(), "{what}: {windows:?}");
        let content = window_of(surface).contentView().expect("the window has a content view");
        let views = content.subviews();
        assert_eq!(views.count(), 2, "{what}: the engine's view and the held frame");
        let front = views.lastObject().expect("two views");
        let (frame, bounds) = (front.frame(), content.bounds());
        let visible = is_visible(surface);
        eprintln!("macos_main_thread: {what}: held at {frame:?} in {bounds:?}, window visible={visible}");
        assert!(
            !ptr::eq(Retained::as_ptr(&front), view_of(surface)),
            "{what}: the engine's view is in front"
        );
        let apart = [
            frame.origin.x - bounds.origin.x,
            frame.origin.y - bounds.origin.y,
            frame.size.width - bounds.size.width,
            frame.size.height - bounds.size.height,
        ];
        assert!(apart.iter().all(|edge| edge.abs() <= 0.5), "{what}: {frame:?}");
        assert!(visible, "{what}: macOS counts the window as covered");
    }

    /// A picture that is not black is held in front of whatever an engine draws, in a window that macOS still counts as
    /// visible, and released again; a black one is not held.
    fn held_frame_checks() {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let platform = sucrose_platform::current();
        let monitors = platform.monitors();
        let primary = monitors.first().expect("the OS reports a monitor");

        let surface = DesktopSurface::attach(primary.rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));
        assert!(!surface.holds_frame());
        assert!(!surface.raise_held_frame(), "nothing is held yet");
        // What an engine would draw.
        let view = view_of(&surface);
        view.setWantsLayer(true);
        let layer = view.layer().expect("a view that wants a layer has one");
        layer.setBackgroundColor(Some(&CGColor::new_srgb(1.0, 0.0, 0.0, 1.0)));
        run_loop_for(Duration::from_secs(1));
        assert!(
            settle_until(|| is_visible(&surface)),
            "macOS counts the surface's window as covered before anything is held"
        );
        shows_channel(&surface, 0, "before the hold");

        let share = surface
            .hold_frame()
            .unwrap_or_else(|error| panic!("cannot hold the frame: {error}"));
        eprintln!("macos_main_thread: held frame share of a red surface {share}");
        assert!(share > 0.9, "share {share}");
        assert!(surface.holds_frame());
        assert!(surface.raise_held_frame());
        // Past the moment macOS needs to tell a window that it is covered.
        run_loop_for(Duration::from_secs(1));
        held_in_the_window(&surface, "held");

        // What an engine does on its resume: the view it draws into changes, and it adds one of its own.
        layer.setBackgroundColor(Some(&CGColor::new_srgb(0.0, 1.0, 0.0, 1.0)));
        let added = NSView::initWithFrame(NSView::alloc(mtm), view.bounds());
        added.setWantsLayer(true);
        view.addSubview(&added);
        added
            .layer()
            .expect("a view that wants a layer has one")
            .setBackgroundColor(Some(&CGColor::new_srgb(0.0, 0.0, 1.0, 1.0)));
        run_loop_for(Duration::from_millis(500));
        shows_channel(&surface, 0, "held above a new view of the engine");

        // It has the size of the surface and stays in front when the surface is put back.
        surface
            .set_rect(primary.work)
            .unwrap_or_else(|error| panic!("cannot move to the work area: {error}"));
        held_in_the_window(&surface, "held after a move");
        post_screen_change();
        run_loop_for(Duration::from_millis(500));
        held_in_the_window(&surface, "held after a display change");
        shows_channel(&surface, 0, "held after a display change");

        surface.release_frame();
        assert!(!surface.holds_frame());
        assert!(!surface.raise_held_frame());
        run_loop_for(Duration::from_millis(500));
        shows_channel(&surface, 2, "after the release");
        assert_eq!(
            window_of(&surface)
                .contentView()
                .expect("a content view")
                .subviews()
                .count(),
            1,
            "the view of the held frame stays"
        );
        let left = wait_for_surface_windows(1);
        assert_eq!(left[0].number, surface.window_number(), "{left:?}");
        drop(surface);
        wait_for_surface_windows(0);

        // The surface alone is black.
        let surface = DesktopSurface::attach(primary.rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));
        run_loop_for(Duration::from_secs(1));
        let black = surface
            .hold_frame()
            .unwrap_or_else(|error| panic!("cannot capture the black surface: {error}"));
        eprintln!("macos_main_thread: held frame share of a black surface {black}");
        assert!(black < 0.01, "share {black}");
        assert!(!surface.holds_frame());
        wait_for_surface_windows(1);
        drop(surface);

        eprintln!("macos_main_thread: held frame checks passed share={share}");
    }

    /// The example the test build made. Cargo puts a test binary some folders below the profile folder (how many depends
    /// on the toolchain) and the examples in the profile folder's `examples`, so the folders above this binary are tried.
    fn fixture_program() -> PathBuf {
        let own = env::current_exe().expect("the own path");
        let name = format!("examples/macos_fixture{}", env::consts::EXE_SUFFIX);
        let tried: Vec<PathBuf> = own.ancestors().skip(1).map(|folder| folder.join(&name)).collect();
        tried.iter().find(|path| path.is_file()).cloned().unwrap_or_else(|| {
            panic!(
                "no macos_fixture above {}, tried {tried:?}; cargo test builds it",
                own.display()
            )
        })
    }

    /// The test helper `examples/macos_fixture.rs`, driven over its stdin.
    struct Fixture {
        child: Child,
        commands: Option<ChildStdin>,
        answers: mpsc::Receiver<String>,
    }

    impl Fixture {
        fn start() -> Self {
            let program = fixture_program();
            let mut child = Command::new(&program)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap_or_else(|error| panic!("cannot start {}: {error}", program.display()));
            let commands = child.stdin.take();
            let out = child.stdout.take().expect("stdout is piped");
            let (sender, answers) = mpsc::channel();
            thread::spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else {
                        break;
                    };
                    if sender.send(line).is_err() {
                        break;
                    }
                }
            });
            Self {
                child,
                commands,
                answers,
            }
        }

        /// Sends `command` and returns the answer, running the loop meanwhile so that this process sees what changes.
        fn send(&mut self, command: &str) -> String {
            let commands = self.commands.as_mut().expect("the fixture is running");
            writeln!(commands, "{command}")
                .and_then(|()| commands.flush())
                .unwrap_or_else(|error| panic!("cannot send '{command}': {error}"));
            let started = Instant::now();
            loop {
                match self.answers.try_recv() {
                    Ok(answer) => {
                        eprintln!("macos_main_thread: fixture: {command} -> {answer}");
                        return answer;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => panic!("the fixture ended at '{command}'"),
                }
                assert!(started.elapsed() < ANSWER_LIMIT, "no answer to '{command}'");
                run_loop_for(Duration::from_millis(200));
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // The end of its stdin ends the fixture, and with it its display and window.
            drop(self.commands.take());
            match self.child.wait() {
                Ok(status) => eprintln!("macos_main_thread: the fixture ended with {status}"),
                Err(error) => eprintln!("macos_main_thread: cannot wait for the fixture: {error}"),
            }
        }
    }

    /// Runs the loop until the platform reports `count` monitors.
    fn wait_for_monitors(count: usize) -> Vec<MonitorInfo> {
        let started = Instant::now();
        loop {
            run_loop_for(Duration::from_millis(500));
            let monitors = sucrose_platform::current().monitors();
            if monitors.len() == count {
                eprintln!("macos_main_thread: monitors {monitors:?}");
                return monitors;
            }
            assert!(
                started.elapsed() < Duration::from_secs(15),
                "expected {count} monitors: {monitors:?}"
            );
        }
    }

    /// RectPx is points times the largest backing scale, which the dpi carries.
    fn factor_of(monitors: &[MonitorInfo]) -> f64 {
        f64::from(monitors.iter().map(|monitor| monitor.dpi).max().unwrap_or(96)) / 96.0
    }

    /// Adds the fixture's display and returns the monitors with the new one second.
    fn add_display(fixture: &mut Fixture, scale: u32) -> Vec<MonitorInfo> {
        let answer = fixture.send(&format!("display add 1920 1080 {scale}"));
        let id = answer
            .strip_prefix("display added ")
            .unwrap_or_else(|| panic!("no display was added: {answer}"));
        let mut monitors = wait_for_monitors(2);
        // Which display is the main one does not change the checks: the new one is found by its id.
        monitors.sort_by_key(|monitor| monitor.id == format!("CGDisplay{id}"));
        assert_eq!(monitors[1].id, format!("CGDisplay{id}"), "{monitors:?}");
        monitors
    }

    /// One surface on each of two displays, at 1x and at 2x, over adding and removing the second one.
    fn second_display_checks() {
        let monitors = sucrose_platform::current().monitors();
        assert_eq!(monitors.len(), 1, "the runner has one display: {monitors:?}");
        let mut fixture = Fixture::start();
        // It stays on the first display through every change, as the renderer of that display does.
        let first = DesktopSurface::attach(monitors[0].rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));

        for scale in [1, 2] {
            let monitors = add_display(&mut fixture, scale);
            let (main, added) = (&monitors[0], &monitors[1]);
            let factor = factor_of(&monitors);
            for monitor in &monitors {
                let uuid = monitor.device_path.as_deref().unwrap_or_default();
                assert_eq!(uuid.len(), 36, "{monitor:?}");
            }
            assert_ne!(main.device_path, added.device_path, "{monitors:?}");
            assert_eq!(added.dpi, 96 * scale, "{monitors:?}");
            assert_eq!(main.rect.intersection(&added.rect), None, "{monitors:?}");

            // The service sends the renderer that stayed its new rectangle.
            let placement = first
                .set_rect(main.rect)
                .unwrap_or_else(|error| panic!("cannot move to the first display: {error}"));
            assert_eq!(placement.verdict, PlacementVerdict::Shown, "{placement:?}");
            let second = DesktopSurface::attach(added.rect).unwrap_or_else(|error| panic!("cannot attach: {error}"));
            let second_points = points_of(added.rect, factor);
            wait_for_window_at(first.window_number(), points_of(main.rect, factor), "first display");
            wait_for_window_at(second.window_number(), second_points, "second display");

            let answer = fixture.send("display remove");
            assert_eq!(answer, "display removed");
            wait_for_monitors(1);
            run_loop_for(Duration::from_secs(2));
            eprintln!(
                "macos_main_thread: with its display gone: {:?}",
                entry_of(second.window_number())
            );

            // The same display again, and no rectangle from the service in between.
            let again = add_display(&mut fixture, scale);
            let returned = points_of(again[1].rect, factor_of(&again));
            if returned == second_points {
                wait_for_window_at(second.window_number(), second_points, "back on the returned display");
            } else {
                eprintln!(
                    "macos_main_thread: the display came back at {returned:?}, not at {second_points:?}: \
                     the return is not checked"
                );
            }

            drop(second);
            let answer = fixture.send("display remove");
            assert_eq!(answer, "display removed");
            let monitors = wait_for_monitors(1);
            first
                .set_rect(monitors[0].rect)
                .unwrap_or_else(|error| panic!("cannot move back: {error}"));
            eprintln!("macos_main_thread: second display at {scale}x checked");
        }
        let answer = fixture.send("quit");
        assert_eq!(answer, "quitting");
    }

    /// The fixture as the application in front, with each kind of window the fullscreen rule has to tell apart, and
    /// what one read of the window in front costs.
    fn foreground_checks() {
        let platform = sucrose_platform::current();
        assert!(platform.capabilities().fullscreen_detection);
        let monitors = platform.monitors();
        let primary = monitors.first().expect("the OS reports a monitor").rect;
        run_loop_for(Duration::from_secs(1));
        eprintln!(
            "macos_main_thread: in front before any window: {:?}; {}",
            platform.foreground_window(),
            foreground_description()
        );

        let mut fixture = Fixture::start();
        let pid = show_window(&mut fixture, "window borderless 0");
        let covers = |window: &ForegroundWindow| window.visible && window.rect.covers(&primary);
        expect_front("borderless", pid, Duration::from_secs(10), |window| {
            window.is_some_and(|window| window.process_id == pid && covers(window))
        });
        // The service reads this once a second while a rule is armed.
        let started = Instant::now();
        for _ in 0..100 {
            std::hint::black_box(platform.foreground_window());
        }
        eprintln!(
            "macos_main_thread: foreground read avg_us={}",
            started.elapsed().as_micros() / 100
        );
        let seen = foreground_description();
        eprintln!("macos_main_thread: with the borderless window: {seen}");
        // The notch rule reads a display without a listed menu bar (level 24) as one in native fullscreen, so the list
        // the service reads has to hold the bar while an ordinary window covers the display.
        assert!(seen.contains("layer: 24,"), "the menu bar is not listed: {seen}");

        assert_eq!(show_window(&mut fixture, "window zoomed"), pid);
        run_loop_for(Duration::from_secs(1));
        expect_front("zoomed", pid, Duration::from_secs(10), |window| {
            window.is_some_and(|window| window.process_id == pid && window.visible && !window.rect.covers(&primary))
        });

        if not_reached_on_this_image() {
            eprintln!(
                "macos_main_thread: native fullscreen not reached on this image: the window would stay halfway, so none \
                 is shown and the check is left out"
            );
        } else {
            assert_eq!(show_window(&mut fixture, "window native"), pid);
            expect_front("native", pid, Duration::from_secs(20), |window| {
                window.is_some_and(|window| window.process_id == pid && covers(window))
            });
            eprintln!(
                "macos_main_thread: with the native fullscreen window: {}",
                foreground_description()
            );
        }

        assert_eq!(fixture.send("window close"), "window closed");
        expect_front("closed", pid, Duration::from_secs(20), |window| {
            !window.is_some_and(|window| window.process_id == pid && window.visible)
        });
        assert_eq!(fixture.send("quit"), "quitting");
        eprintln!("macos_main_thread: foreground checks passed");
    }

    /// The activity of a playing wallpaper (D-087): held, held twice is one, ended. Then the 50 ms timers of this process,
    /// which has a desktop window: uncovered, covered by another application's window, and covered with the activity held.
    /// They are printed and not compared with each other. On macos-latest they were late in all three, uncovered as well
    /// (7.5 wakes a second and a gap of 201 ms, run 51847276534), so neither the cover nor the activity explains it there.
    fn activity_checks() {
        let platform = sucrose_platform::current();
        assert_eq!(playing_activity(), None);
        platform.set_playing_activity(true);
        let first = playing_activity().expect("an activity is held");
        platform.set_playing_activity(true);
        assert_eq!(playing_activity(), Some(first), "held twice is one");
        platform.set_playing_activity(false);
        assert_eq!(playing_activity(), None);
        platform.set_playing_activity(false);
        assert_eq!(playing_activity(), None, "ended twice");

        let monitors = platform.monitors();
        let primary = monitors.first().expect("the OS reports a monitor").rect;
        let surface = DesktopSurface::attach(primary).unwrap_or_else(|error| panic!("cannot attach: {error}"));
        let uncovered = TimerPhase::measure();
        let mut fixture = Fixture::start();
        show_window(&mut fixture, "window borderless 0");
        // Time for macOS to act on the cover, if it does.
        run_loop_for(Duration::from_secs(5));
        let covered = TimerPhase::measure();
        platform.set_playing_activity(true);
        assert_eq!(playing_activity(), Some(first + 1), "a new activity");
        run_loop_for(Duration::from_secs(2));
        let held = TimerPhase::measure();
        platform.set_playing_activity(false);
        assert_eq!(fixture.send("window close"), "window closed");
        assert_eq!(fixture.send("quit"), "quitting");
        drop(surface);
        eprintln!(
            "macos_main_thread: activity, a 50 ms timer (wakes a second, longest gap ms): uncovered {}, covered without \
             the activity {}, covered with it {}",
            uncovered.sleep, covered.sleep, held.sleep
        );
        let phases = [
            ("uncovered", &uncovered),
            ("covered without the activity", &covered),
            ("covered with it", &held),
        ];
        for (when, phase) in phases {
            eprintln!(
                "macos_main_thread: activity, {when}: the same on a user interactive thread {}, as a timer of the main \
                 run loop {}; {}",
                phase.interactive, phase.run_loop, phase.policy
            );
        }
        // The timers go on, whatever macOS does to their cadence.
        for (when, phase) in phases {
            assert!(
                phase.sleep.wakes >= 4.0,
                "{when}: a 50 ms timer woke {} (wakes a second, longest gap ms)",
                phase.sleep
            );
        }
        eprintln!("macos_main_thread: activity checks passed");
    }

    /// How a 50 ms timer went: how often it fired in a second and the longest time between two firings.
    struct Cadence {
        wakes: f64,
        longest: Duration,
    }

    impl std::fmt::Display for Cadence {
        fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(out, "{:.1} {}", self.wakes, self.longest.as_millis())
        }
    }

    /// The firings of a timer so far.
    struct Firings {
        started: Instant,
        last: Instant,
        count: u32,
        longest: Duration,
    }

    impl Firings {
        fn new() -> Self {
            let started = Instant::now();
            Self {
                started,
                last: started,
                count: 0,
                longest: Duration::ZERO,
            }
        }

        fn fired(&mut self) {
            let now = Instant::now();
            self.longest = self.longest.max(now - self.last);
            self.last = now;
            self.count += 1;
        }

        fn cadence(&self) -> Cadence {
            Cadence {
                wakes: f64::from(self.count) / self.started.elapsed().as_secs_f64(),
                longest: self.longest,
            }
        }
    }

    /// The 50 ms timers of this process in one state, measured one after the other, because each wakes the processor for
    /// the others too, and what the kernel says about the process after them. Together they tell why a timer is late: a tier,
    /// App Nap or the background in `policy` holds all timers of the process back; with none of them and only `sleep` late
    /// it is the class of the thread; and with all of them late and no policy it is what `policy` cannot show, a limit
    /// the starting process handed down or a machine that does not run this one in time.
    struct TimerPhase {
        /// A thread that sleeps, as the clock threads of the service and of a renderer wait.
        sleep: Cadence,
        /// The same thread as one the user waits for.
        interactive: Cadence,
        /// A timer of the main run loop, as the timers of the service.
        run_loop: Cadence,
        policy: String,
    }

    impl TimerPhase {
        fn measure() -> Self {
            const SLEEP: Duration = Duration::from_secs(6);
            const OTHERS: Duration = Duration::from_secs(3);
            let while_the_loop_runs = |time, interactive| {
                let sleeper = sleeping(time, interactive);
                run_loop_for(time);
                sleeper.join().expect("the timer thread")
            };
            Self {
                sleep: while_the_loop_runs(SLEEP, false),
                interactive: while_the_loop_runs(OTHERS, true),
                run_loop: loop_timer(OTHERS),
                policy: timer_policy(),
            }
        }
    }

    /// A thread that sleeps 50 ms over and over for `time`, of the class of a thread the user waits for when it is
    /// `interactive`.
    fn sleeping(time: Duration, interactive: bool) -> thread::JoinHandle<Cadence> {
        thread::spawn(move || {
            if interactive {
                // SAFETY: sets the class of the calling thread and touches nothing else.
                let refused =
                    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
                assert_eq!(refused, 0, "the class of the timer thread");
            }
            let mut firings = Firings::new();
            while firings.started.elapsed() < time {
                thread::sleep(Duration::from_millis(50));
                firings.fired();
            }
            firings.cadence()
        })
    }

    /// A repeating 50 ms timer of the main run loop, for `time`.
    fn loop_timer(time: Duration) -> Cadence {
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let timers = event_loop.timers();
        timers.set(SETTLED, u32::try_from(time.as_millis()).expect("a short time"));
        timers.set(CADENCE, 50);
        let mut firings = Firings::new();
        let end = event_loop.run(|event| match event {
            LoopEvent::Timer(CADENCE) => {
                firings.fired();
                Flow::Continue
            }
            LoopEvent::Timer(SETTLED) => {
                timers.kill(CADENCE);
                timers.kill(SETTLED);
                Flow::Exit
            }
            _ => Flow::Continue,
        });
        assert_eq!(end, LoopEnd::Quit);
        firings.cadence()
    }

    /// What the kernel holds against the timers of this process and tells it without a privilege: the marks of
    /// `proc_pidinfo` (proc_get_darwinbgstate of XNU's task_policy.c), and of `task_policy_get` (mach/task_policy.h) its
    /// role, its own latency tier and the one App Nap asks for. XNU lets the timer of a background process be up to 100 ms
    /// late, one of tier 3 up to 75 ms and one without a tier a few ms (`tcoal_prio_params_init` of its arm_timer.c and
    /// i386_timer.c). A call that failed is printed as the number it answered.
    fn timer_policy() -> String {
        const MARKS: [(u32, &str); 5] = [
            (0x8000, "background by itself"),
            (0x1_0000, "background by another"),
            (0x10_0000, "adaptive"),
            (0x80_0000, "suppressed (App Nap)"),
            (0x100_0000, "application"),
        ];
        // The flavors of `task_policy_get` and how many integers each answers. That of App Nap is `struct
        // task_suppression_policy` of XNU's task_policy_private.h, whose first is "active" and whose third is the tier.
        const CATEGORY: (u32, u32) = (1, 1);
        const SUPPRESSION: (u32, u32) = (3, 16);
        const BASE_QOS: (u32, u32) = (8, 2);
        unsafe extern "C" {
            static mach_task_self_: u32;
            fn task_policy_get(task: u32, flavor: u32, info: *mut i32, count: *mut u32, default: *mut i32) -> i32;
        }

        // SAFETY: a plain C structure of integers and character arrays, for which zeros are valid.
        let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
        let size = i32::try_from(size_of::<libc::proc_bsdinfo>()).expect("a small structure");
        let own = i32::try_from(process::id()).expect("a process id");
        // SAFETY: the buffer is `size` bytes and outlives the call, which writes at most that.
        let written = unsafe { libc::proc_pidinfo(own, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
        let marks: Result<Vec<&str>, i32> = if written == size {
            let marked = MARKS.iter().filter(|(mark, _)| info.pbi_flags & mark != 0);
            Ok(marked.map(|(_, name)| *name).collect())
        } else {
            Err(written)
        };

        let ask = |(flavor, count): (u32, u32)| -> Result<[i32; 16], i32> {
            let (mut answer, mut count, mut default) = ([0_i32; 16], count, 0_i32);
            // SAFETY: the port is this process's own, set by libSystem before `main`; `answer` has room for the 16
            // integers the call writes at most, and all three pointers outlive it.
            let status = unsafe {
                task_policy_get(
                    mach_task_self_,
                    flavor,
                    answer.as_mut_ptr(),
                    &raw mut count,
                    &raw mut default,
                )
            };
            if status == 0 { Ok(answer) } else { Err(status) }
        };
        // Tier 0 is coded as 0xFF0001 and so on, no tier as 0.
        let tier = |coded: i32| match coded & 0xFFFF {
            0 => "none".to_owned(),
            tier => (tier - 1).to_string(),
        };
        let role = ask(CATEGORY).map(|answer| answer[0]);
        let base = ask(BASE_QOS).map(|answer| tier(answer[0]));
        let nap = ask(SUPPRESSION).map(|answer| format!("active {} tier {}", answer[0], tier(answer[2])));
        format!("the kernel's policy: marks {marks:?}, role {role:?}, tier {base:?}, App Nap {nap:?}")
    }

    /// Has the fixture show a window and returns its pid.
    fn show_window(fixture: &mut Fixture, command: &str) -> u32 {
        let answer = fixture.send(command);
        answer
            .strip_prefix("window shown pid=")
            .and_then(|pid| pid.parse().ok())
            .unwrap_or_else(|| panic!("no window was shown: {answer}"))
    }

    /// Runs the loop until the window in front passes `wanted`; the last answer either way, as an error after `limit`.
    fn wait_for_front(
        limit: Duration,
        wanted: impl Fn(Option<&ForegroundWindow>) -> bool,
    ) -> Result<Option<ForegroundWindow>, Option<ForegroundWindow>> {
        let started = Instant::now();
        loop {
            // The frontmost application changes only while the main run loop runs.
            run_loop_for(Duration::from_millis(300));
            let window = sucrose_platform::current().foreground_window();
            if wanted(window.as_ref()) {
                return Ok(window);
            }
            if started.elapsed() >= limit {
                return Err(window);
            }
        }
    }

    /// [`wait_for_front`], which has to succeed: the failure names what was in front and lists the windows on screen.
    fn expect_front(what: &str, pid: u32, limit: Duration, wanted: impl Fn(Option<&ForegroundWindow>) -> bool) {
        let started = Instant::now();
        match wait_for_front(limit, wanted) {
            Ok(window) => eprintln!("macos_main_thread: {what}: {window:?} after {:?}", started.elapsed()),
            Err(window) => panic!(
                "{what}: {window:?} after {:?}; the fixture's pid {pid} has {:?}; {}",
                started.elapsed(),
                window_server_windows(pid),
                foreground_description()
            ),
        }
    }

    /// Whether this is the macOS 26 Intel image, where AppKit never said that a window entered native fullscreen or left it
    /// (06-PROBE.md, `b_fullscreen_native`, and every run since). The window stays halfway, as large as the display but below
    /// the menu bar, and is then closed with its fullscreen style on, which can leave an empty black Space behind.
    fn not_reached_on_this_image() -> bool {
        let version = Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .expect("sw_vers runs");
        cfg!(target_arch = "x86_64") && String::from_utf8_lossy(&version.stdout).starts_with("26.")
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
    /// The handler SIGTERM has now.
    fn sigterm_handler() -> libc::sighandler_t {
        // SAFETY: with no new action sigaction only fills `current`, for which all zeroes is a value.
        let mut current: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer and no new action.
        let read = unsafe { libc::sigaction(libc::SIGTERM, std::ptr::null(), &mut current) };
        assert_eq!(read, 0, "cannot read what SIGTERM does");
        current.sa_sigaction
    }

    /// Hands the application's delegate the reopen as AppKit does for a second `open` of the app, with no window visible.
    fn reopen_the_app() {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let app = NSApplication::sharedApplication(mtm);
        let delegate = app.delegate().expect("the delegate of the loop");
        let appkit_reopens = delegate.applicationShouldHandleReopen_hasVisibleWindows(&app, false);
        assert!(!appkit_reopens, "nothing is left for AppKit to reopen");
    }

    fn notification_checks() {
        let mut event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        // A loop that did not ask, as a renderer's, leaves SIGTERM alone.
        assert_eq!(sigterm_handler(), libc::SIG_DFL, "a loop takes SIGTERM unasked");
        event_loop.quit_on_termination();
        event_loop.quit_on_termination();
        assert_ne!(sigterm_handler(), libc::SIG_DFL, "the loop did not take SIGTERM");
        eprintln!("macos_main_thread: SIGTERM is taken only on request");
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
        steps.push(step("the app opened again", reopen_the_app, |seen| {
            count(seen, LoopEvent::Reopen) == 1
        }));
        steps.extend(screen_saver_steps());
        run_steps(event_loop, steps);
        eprintln!("macos_main_thread: notification checks passed");
    }

    /// In a process of its own: after the workspace's power-off notice a quit request is the session's end, and AppKit
    /// ends the process, with exit code 0, as soon as the delegate has answered.
    pub(super) fn power_off_child() {
        thread::spawn(|| {
            thread::sleep(CHILD_WATCHDOG);
            eprintln!("macos_main_thread: the power-off child timed out after {CHILD_WATCHDOG:?}");
            process::exit(1);
        });
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        let timers = event_loop.timers();
        timers.set(STEP, STEP_MS);
        let end = event_loop.run(|event| {
            match event {
                LoopEvent::Timer(STEP) => {
                    timers.kill(STEP);
                    // Not from inside the handler: a quit request comes from the run loop, and the handler gets the
                    // event before AppKit ends the process only when it is not already being called. The notice and
                    // the request are in one block, as AppKit sends them in one call, so a notice that waited for a
                    // queue would come too late here too.
                    DispatchQueue::main().exec_async(|| {
                        // SAFETY: a constant of AppKit that is never written.
                        let name = unsafe { NSWorkspaceWillPowerOffNotification };
                        post(&NSWorkspace::sharedWorkspace().notificationCenter(), name);
                        let mtm = MainThreadMarker::new().expect("the main thread");
                        NSApplication::sharedApplication(mtm).terminate(None);
                    });
                }
                LoopEvent::EndSession => eprintln!("{ENDED}"),
                LoopEvent::Quit => {
                    eprintln!("macos_main_thread: the power-off child got Quit: the notice was not seen in time");
                    process::exit(3);
                }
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

    /// The signature of `-[NSApplication sendEvent:]`.
    type SendEvent = unsafe extern "C-unwind" fn(NonNull<AnyObject>, Sel, NonNull<NSEvent>);

    thread_local! {
        /// The `sendEvent:` of NSApplication while the application check stands in for it.
        static SEND_EVENT: Cell<Option<SendEvent>> = const { Cell::new(None) };
        /// What the application check read of the flag while its events were handled.
        static HANDLING: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    }

    fn is_handling(application: &AnyObject) -> bool {
        // SAFETY: the application object answers isHandlingSendEvent with a BOOL; the caller made sure of its class.
        unsafe { msg_send![application, isHandlingSendEvent] }
    }

    fn marked_event(data1: isize) -> Retained<NSEvent> {
        NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags(0),
            0.0,
            0,
            None,
            0,
            data1,
            0,
        )
        .expect("an application-defined event")
    }

    /// In place of `-[NSApplication sendEvent:]`, which SucroseApplication calls for each event: notes the flag for the
    /// two events of [`application_checks`], sends the second while the first is handled, then does what AppKit does.
    unsafe extern "C-unwind" fn watched_send_event(app: NonNull<AnyObject>, cmd: Sel, event: NonNull<NSEvent>) {
        // SAFETY: AppKit hands this method the application object and the event, both alive for the call.
        let (application, sent) = unsafe { (app.as_ref(), event.as_ref()) };
        if sent.r#type() == NSEventType::ApplicationDefined && [OUTER_EVENT, INNER_EVENT].contains(&sent.data1()) {
            HANDLING.with_borrow_mut(|seen| seen.push(is_handling(application)));
            if sent.data1() == OUTER_EVENT {
                let inner = marked_event(INNER_EVENT);
                // SAFETY: -[NSApplication sendEvent:] with an event that lives for the call, on the main thread.
                let () = unsafe { msg_send![application, sendEvent: &*inner] };
                HANDLING.with_borrow_mut(|seen| seen.push(is_handling(application)));
            }
        }
        if let Some(original) = SEND_EVENT.get() {
            // SAFETY: the method this one stands in for, with the arguments it was called with.
            unsafe { original(app, cmd, event) };
        }
    }

    /// What CEF asks of the application object: the class the loop made it with, the three protocols by name, and the
    /// flag that is set while an event is handled. The flag is read from inside AppKit's own `sendEvent:`, which this
    /// check stands in for while it sends one posted event.
    fn application_checks() {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let app = NSApplication::sharedApplication(mtm);
        // By kind, not by name: an object that something observes has a class of the runtime's own in between
        // (NSKVONotifying_SucroseApplication).
        let class = app.class().name().to_string_lossy().into_owned();
        let ours = AnyClass::get(c"SucroseApplication").is_some_and(|sucrose| app.isKindOfClass(sucrose));
        let conforms = [c"CrAppProtocol", c"CrAppControlProtocol", c"CefAppProtocol"].map(|name| {
            let conforms = AnyProtocol::get(name).is_some_and(|protocol| {
                // SAFETY: -[NSObject conformsToProtocol:] takes a protocol and answers a BOOL.
                unsafe { msg_send![&app, conformsToProtocol: protocol] }
            });
            (name, conforms)
        });
        eprintln!(
            "macos_main_thread: the application is a {class}, a SucroseApplication {ours}, conforms {conforms:?}"
        );
        assert!(ours, "the application is a {class}");
        assert!(conforms.iter().all(|(_, conforms)| *conforms), "{conforms:?}");

        let outside = is_handling(&app);
        // SAFETY: the class was checked above, so the object has setHandlingSendEvent:, which takes a BOOL.
        let () = unsafe { msg_send![&app, setHandlingSendEvent: true] };
        let set = is_handling(&app);
        // SAFETY: as above.
        let () = unsafe { msg_send![&app, setHandlingSendEvent: false] };
        let cleared = is_handling(&app);

        app.postEvent_atStart(&marked_event(OUTER_EVENT), true);
        // SAFETY: a constant of Foundation that is never written.
        let mode = unsafe { NSDefaultRunLoopMode };
        let limit = NSDate::dateWithTimeIntervalSinceNow(5.0);
        let posted = app
            .nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::ApplicationDefined, Some(&limit), mode, true)
            .expect("the posted event");
        assert_eq!(
            posted.data1(),
            OUTER_EVENT,
            "another application-defined event came first"
        );

        let method = <NSApplication as ClassType>::class()
            .instance_method(sel!(sendEvent:))
            .expect("NSApplication has sendEvent:");
        // SAFETY: an Imp is a function pointer whose real signature the method gives, and this one has it.
        let stand_in = unsafe { std::mem::transmute::<SendEvent, Imp>(watched_send_event) };
        // SAFETY: the stand-in takes what sendEvent: takes and calls the method it replaced, which is put back below.
        let original = unsafe { method.set_implementation(stand_in) };
        // SAFETY: the implementation of sendEvent:, so it has that signature.
        SEND_EVENT.set(Some(unsafe { std::mem::transmute::<Imp, SendEvent>(original) }));
        app.sendEvent(&posted);
        // SAFETY: AppKit's own implementation, as it was.
        unsafe { method.set_implementation(original) };
        SEND_EVENT.set(None);

        let inside = HANDLING.take();
        let after = is_handling(&app);
        eprintln!(
            "macos_main_thread: handling an event: outside {outside}, set {set}, cleared {cleared}, inside the posted \
             event, one sent inside it and the posted one again {inside:?}, after {after}"
        );
        assert!(!outside, "set before any event");
        assert!(
            set && !cleared,
            "setHandlingSendEvent: is not what isHandlingSendEvent reads"
        );
        assert_eq!(
            inside,
            [true, true, true],
            "set while an event is handled, also after one that was sent inside it"
        );
        assert!(!after, "still set after the event");
        eprintln!("macos_main_thread: application checks passed");
    }

    /// The mouse is read through monitors of NSEvent: for the mouse alone, for both devices (keys are not read yet) and
    /// for none, which takes the monitors away again. Then one line says what the gate of `InputDesktop` answers for the
    /// middle of the main display and for its menu bar; what covers an image's screen then is not known, so both
    /// answers are expected.
    fn raw_input_checks(event_loop: &EventLoop) {
        event_loop
            .register_raw_input(true, false)
            .unwrap_or_else(|error| panic!("raw input, the mouse alone: {error}"));
        event_loop
            .register_raw_input(true, true)
            .unwrap_or_else(|error| panic!("raw input, both devices: {error}"));
        event_loop
            .register_raw_input(false, false)
            .unwrap_or_else(|error| panic!("raw input, none: {error}"));
        let monitors = sucrose_platform::current().monitors();
        let main = monitors.first().expect("a main display").rect;
        let across = main.left + (main.right - main.left) / 2;
        eprintln!(
            "macos_main_thread: press lands on the desktop: middle {}, menu bar {}",
            sucrose_platform::press_lands_on_desktop((across, main.top + (main.bottom - main.top) / 2)),
            sucrose_platform::press_lands_on_desktop((across, main.top + 5)),
        );
    }

    fn event_loop_checks() {
        let event_loop = EventLoop::new().unwrap_or_else(|error| panic!("the loop cannot start: {error}"));
        application_checks();
        raw_input_checks(&event_loop);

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

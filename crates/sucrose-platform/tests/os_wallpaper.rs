//! The OS desktop picture and slideshow (DESK-09): both capabilities follow the OS on every runner, and the read-only probe
//! lists what the shell reports on this machine. Nothing here writes the desktop picture or the slideshow: the write path
//! is proven against a fake in the service's tests and on the real desktop by the maintainer (05-18 W1 and W2). macOS has
//! the two picture calls, which no test thread makes: they wait for a main queue that nobody empties, and the second one
//! writes a real desktop picture.

#![allow(clippy::print_stdout, reason = "the probe's reading is quoted in the plan summary")]

use sucrose_platform::current;

#[test]
fn os_wallpaper_capability_follows_the_os() {
    assert_eq!(
        current().capabilities().os_wallpaper,
        cfg!(any(windows, target_os = "macos")),
        "the OS desktop picture is set on Windows and macOS, on Linux from Phase 7"
    );
    assert_eq!(
        current().capabilities().os_slideshow,
        cfg!(windows),
        "only Windows has a call that turns the OS slideshow off"
    );
    if !cfg!(windows) {
        let platform = current();
        assert_eq!(platform.slideshow_active(), None);
        assert!(platform.disable_slideshow().is_err());
        if !cfg!(target_os = "macos") {
            assert_eq!(platform.os_wallpapers(), Ok(Vec::new()));
            assert!(platform.set_os_wallpaper(None, std::path::Path::new("x.png")).is_err());
        }
    }
}

/// Lists the monitors, whether each shows a picture, how many of them are a connected display by their device path, and
/// the slideshow state. Prints counts only, no file names and no paths, and calls no write.
#[test]
#[ignore = "reads the real desktop picture state; run by hand on Windows"]
fn os_wallpaper_probe_lists_monitors_and_pictures() {
    let platform = current();
    if !platform.capabilities().os_wallpaper {
        println!("os wallpaper probe: not supported on this OS");
        return;
    }
    let monitors = platform
        .os_wallpapers()
        .expect("the shell's monitors and their pictures can be read");
    let pictures = monitors
        .iter()
        .filter(|monitor| !monitor.file.as_os_str().is_empty())
        .count();
    // The shell keeps a transcoded copy of the picture it was given: whether it names that copy or the original matters
    // to the rule that saves the user's own picture before Sucrose changes it. Counts only.
    let transcoded = monitors
        .iter()
        .filter(|monitor| {
            monitor
                .file
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("TranscodedWallpaper"))
        })
        .count();
    // Per display the service names a monitor to the shell by the device path of its display (`MonitorInfo::device_path`):
    // how many of the shell's monitors are a connected display by that path, whatever the case. A count below the number
    // of connected displays means Background Image cannot set those displays one by one. Counts only.
    let displays = platform.monitors();
    let matched = monitors
        .iter()
        .filter(|monitor| {
            displays.iter().any(|display| {
                display
                    .device_path
                    .as_deref()
                    .is_some_and(|path| path.eq_ignore_ascii_case(&monitor.monitor_path))
            })
        })
        .count();
    println!(
        "os wallpaper probe: monitors={} with_picture={} transcoded_name={} displays={} matched_device_paths={} \
         slideshow_active={:?}",
        monitors.len(),
        pictures,
        transcoded,
        displays.len(),
        matched,
        platform.slideshow_active()
    );
    assert!(!monitors.is_empty(), "the shell reports at least one monitor");
    assert!(monitors.iter().all(|monitor| !monitor.monitor_path.is_empty()));
}

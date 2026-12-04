//! The OS desktop picture and slideshow (DESK-09): the capability follows the OS on every runner, and the read-only probe
//! lists what the shell reports on this machine. Nothing here writes the desktop picture or the slideshow: the write path
//! is proven against a fake in the service's tests and on the real desktop by the maintainer (05-18 W1 and W2).

#![allow(clippy::print_stdout, reason = "the probe's reading is quoted in the plan summary")]

use sucrose_platform::current;

#[test]
fn os_wallpaper_capability_follows_the_os() {
    assert_eq!(
        current().capabilities().os_wallpaper,
        cfg!(windows),
        "the OS desktop picture is Windows only until Phases 6 and 7"
    );
    if !cfg!(windows) {
        let platform = current();
        assert_eq!(platform.os_wallpapers(), Ok(Vec::new()));
        assert_eq!(platform.slideshow_active(), None);
        assert!(platform.disable_slideshow().is_err());
        assert!(platform.set_os_wallpaper(None, std::path::Path::new("x.png")).is_err());
    }
}

/// Lists the monitors, whether each shows a picture and the slideshow state. Prints counts only, no file names, and calls
/// no write.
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
    println!(
        "os wallpaper probe: monitors={} with_picture={} transcoded_name={} slideshow_active={:?}",
        monitors.len(),
        pictures,
        transcoded,
        platform.slideshow_active()
    );
    assert!(!monitors.is_empty(), "the shell reports at least one monitor");
    assert!(monitors.iter().all(|monitor| !monitor.monitor_path.is_empty()));
}

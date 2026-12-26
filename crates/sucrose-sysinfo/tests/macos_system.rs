//! The readers of system data that go through IOKit and the volume list, on a real Mac or a hosted runner: what each one
//! reads beside what Apple's own tools say. The pure parts are tested inside the crate on every OS.

#![cfg(target_os = "macos")]

use std::{io::Write as _, process::Command, thread, time::Duration};

use sucrose_sysinfo::{GraphicSampler, GraphicTarget, StorageSampler, resolve_adapter};

/// One line of a macOS test in the log of CI, straight to the handle of stderr with nothing before the text: the step
/// "Test" runs without `--nocapture`, so the harness keeps what a passing test prints.
fn report(line: std::fmt::Arguments<'_>) {
    writeln!(std::io::stderr(), "{line}").expect("stderr is writable");
}

/// The size of the volume at `path` in KiB as `df -k` gives it.
fn df_kib(path: &str) -> i64 {
    let output = Command::new("/bin/df").args(["-k", path]).output().expect("df runs");
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .nth(1)
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|size| size.parse().ok())
        .unwrap_or_else(|| panic!("df says no size for {path}: {text}"))
}

/// The load of the adapter the Graphic rule would choose is read, or the line says `load=none`. Only a runner whose
/// drivers report no utilization (`SUCROSE_TEST_GPU_LOAD=none`, from the probe's `d_gpu`) may pass without a load. A
/// sample without a load leaves `State` false: no 0 is made up.
#[test]
fn the_graphics_load_of_this_mac_is_read_or_said_to_be_missing() {
    let excused = std::env::var("SUCROSE_TEST_GPU_LOAD").is_ok_and(|value| value == "none");
    let adapters: Vec<GraphicTarget> = sucrose_platform::current()
        .gpu_adapters()
        .into_iter()
        .map(|adapter| GraphicTarget {
            name: adapter.name,
            luid: adapter.luid,
            vendor_id: adapter.vendor_id,
        })
        .collect();

    let Some((target, _)) = resolve_adapter("", &adapters) else {
        report(format_args!("macos system: graphics name=none load=none"));
        assert!(excused, "Metal lists no adapter to measure");
        return;
    };
    let mut sampler = match GraphicSampler::new(&target.luid, &target.name, target.vendor_id) {
        Ok(sampler) => sampler,
        Err(error) => {
            report(format_args!("macos system: graphics name={} load=none", target.name));
            panic!("no accelerator for the adapter of {} listed: {error}", adapters.len());
        }
    };
    let read = sampler.load();
    let load = read.as_ref().ok().copied();
    let text = load.map_or_else(|| "none".to_owned(), |load| load.to_string());
    report(format_args!("macos system: graphics name={} load={text}", target.name));

    assert!(load.is_some() || excused, "no load of the graphics adapter: {read:?}");
    if let Some(load) = load {
        assert!((0.0..=100.0).contains(&load), "{load}");
    }
    let value = sampler.sample();
    assert_eq!(value["State"], load.is_some(), "State says whether a load was read");
    assert_eq!(value["Name"], target.name.as_str());
}

/// `/` is listed with the size `df -k /` gives, a volume macOS hides is not, and the disks have their rates. No volume
/// name and no serial number is written: only counts, sizes and whether a field was filled.
#[test]
fn the_volumes_of_this_mac_are_listed_without_opening_one() {
    let mut sampler = StorageSampler::new().expect("the storage sampler starts");
    thread::sleep(Duration::from_millis(1100));
    let readings = sampler.read().expect("the volumes and disks read");
    let failed = sampler.take_drives_error();
    let disks = readings.physical.iter().filter(|disk| disk.name != "_Total").count();
    report(format_args!(
        "macos system: volumes={} disks={disks}",
        readings.drives.len()
    ));
    assert!(failed.is_none(), "getfsstat lists the volumes: {failed:?}");

    let root = readings
        .drives
        .iter()
        .find(|drive| drive.name == "/")
        .expect("/ is listed");
    let expected = df_kib("/");
    report(format_args!(
        "macos system: root size_kib={} df_kib={expected} free_kib={} file_system={} named={} serial={} name_max={}",
        root.size / 1024,
        root.free_space / 1024,
        root.file_system,
        !root.volume_name.is_empty(),
        !root.volume_serial_number.is_empty(),
        root.maximum_component_length
    ));
    assert_eq!(root.size / 1024, expected, "the size of / is what df says");
    assert!(
        root.free_space > 0 && root.free_space <= root.size,
        "the free space of / is inside its size"
    );
    assert_eq!(root.drive_type, 3, "/ is a local fixed disk");
    assert!(!root.volume_name.is_empty(), "Foundation names /");
    assert!(!root.volume_serial_number.is_empty(), "Foundation gives / a UUID");
    assert!(root.maximum_component_length > 0, "pathconf gives the name length of /");
    assert!(
        readings.drives.iter().all(|drive| drive.name != "/System/Volumes/VM"),
        "a volume the Finder hides is listed"
    );

    assert!(disks > 0, "the Mac has a disk with counters");
    let names =
        |list: &[sucrose_sysinfo::DiskThroughput]| list.iter().map(|disk| disk.name.clone()).collect::<Vec<_>>();
    assert_eq!(
        names(&readings.logical),
        ["_Total"],
        "macOS counts per disk, not per volume"
    );
    assert_eq!(names(&readings.physical).last().map(String::as_str), Some("_Total"));
    for disk in readings.physical.iter().chain(&readings.logical) {
        assert!(
            disk.read.is_finite() && disk.read >= 0.0 && disk.write.is_finite() && disk.write >= 0.0,
            "{disk:?}"
        );
    }
}

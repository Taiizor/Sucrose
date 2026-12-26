//! The readers of system data that go through IOKit, the volume list and the network interfaces, on a real Mac or a
//! hosted runner: what each one reads beside what Apple's own tools say. The pure parts are tested inside the crate on
//! every OS.

#![cfg(target_os = "macos")]

use std::{
    fs::{self, File},
    io::Write as _,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use sucrose_sysinfo::{
    GraphicSampler, GraphicTarget, IcmpBackend, PING_TIMEOUT_MS, PingBackend, ProcessWatch, ProcessorSampler,
    StorageSampler, ThroughputSampler, adapter_counters, adapters, battery_snapshot, bios_snapshot, device_lists,
    memory_snapshot, motherboard_snapshot, read_power_sources, resolve_adapter,
};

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
/// drivers report no utilization (`SUCROSE_TEST_GPU_LOAD=none`, from the probe's `d_gpu`) may pass without a load, and only
/// with that answer: the statistics are there and hold no load. A sample without a load leaves `State` false: no 0 is made
/// up.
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

    let no_utilization = read
        .as_ref()
        .is_err_and(|error| error.to_string().contains("the driver reports no utilization"));
    assert!(
        load.is_some() || excused && no_utilization,
        "no load of the graphics adapter: {read:?}"
    );
    if let Some(load) = load {
        assert!((0.0..=100.0).contains(&load), "{load}");
    }
    let value = sampler.sample();
    assert_eq!(value["State"], load.is_some(), "State says whether a load was read");
    assert_eq!(value["Name"], target.name.as_str());
}

/// A file of this process in the temporary folder, removed when dropped.
struct ScratchFile(PathBuf);

impl ScratchFile {
    /// Writes `bytes` bytes and waits until the disk has them.
    fn written(name: &str, bytes: usize) -> Self {
        let file = Self(std::env::temp_dir().join(format!("sucrose-{name}-{}", std::process::id())));
        let mut handle = File::create(&file.0).expect("the temporary folder takes a file");
        handle.write_all(&vec![0x5A; bytes]).expect("the file is written");
        handle.sync_all().expect("the file reaches the disk");
        file
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        // Nothing can be done about a file that does not go: it is in the temporary folder.
        let _ = fs::remove_file(&self.0);
    }
}

/// `/` is listed with the size `df -k /` gives, a volume macOS hides is not, and the disks have their rates: what the test
/// writes meanwhile is in their sum. No volume name and no serial number is written: only counts, sizes, times and
/// whether a field was filled.
#[test]
fn the_volumes_of_this_mac_are_listed_without_opening_one() {
    let mut sampler = StorageSampler::new().expect("the storage sampler starts");
    let _written = ScratchFile::written("disk-rate", 16 * 1024 * 1024);
    thread::sleep(Duration::from_millis(1100));
    let started = Instant::now();
    let readings = sampler.read().expect("the volumes and disks read");
    let read_ms = started.elapsed().as_secs_f64() * 1000.0;
    let failed = sampler.take_drives_error();
    let disks = readings.physical.iter().filter(|disk| disk.name != "_Total").count();
    let written = readings
        .physical
        .iter()
        .find(|disk| disk.name == "_Total")
        .map(|disk| disk.write);
    report(format_args!(
        "macos system: volumes={} disks={disks} read_ms={read_ms:.1} total_write={written:?}",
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
    assert!(
        written.is_some_and(|rate| rate > 0.0),
        "the 16 MiB the test wrote are in no rate: {:?}",
        readings.physical
    );
    for disk in readings.physical.iter().chain(&readings.logical) {
        assert!(
            disk.read.is_finite() && disk.read >= 0.0 && disk.write.is_finite() && disk.write >= 0.0,
            "{disk:?}"
        );
    }
}

/// The names of the fields of `group` that hold a text. The serial number is one of them and the logs of CI are public,
/// so only the names are ever written.
fn filled(group: &Value) -> Vec<String> {
    group
        .as_object()
        .expect("an object")
        .iter()
        .filter(|(_, value)| value.as_str().is_some_and(|text| !text.is_empty()))
        .map(|(name, _)| name.clone())
        .collect()
}

/// The Bios and Motherboard groups of this Mac hold its firmware version, maker and serial number, and the model
/// identifier `sysctl` gives. No value is written: the release date is only there on an Intel Mac, and the names of the
/// filled fields tell which.
#[test]
fn the_firmware_and_board_of_this_mac_are_read() {
    let bios = bios_snapshot().expect("the firmware reads");
    let board = motherboard_snapshot().expect("the board reads");
    let output = Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.model"])
        .output()
        .expect("sysctl runs");
    let model = String::from_utf8_lossy(&output.stdout).trim().to_owned();

    let filled: Vec<String> = filled(&bios)
        .into_iter()
        .chain(filled(&board).into_iter().map(|name| "board ".to_owned() + &name))
        .collect();
    report(format_args!("macos system: firmware filled={filled:?}"));
    for wanted in [
        "Version",
        "Manufacturer",
        "SerialNumber",
        "board Product",
        "board Manufacturer",
    ] {
        assert!(filled.iter().any(|name| name == wanted), "a field is empty: {filled:?}");
    }
    assert!(
        board["Product"].as_str() == Some(model.as_str()),
        "Product is not what sysctl hw.model gives"
    );
}

/// The BSD name of the interface that carries the default route, as `route` says it.
fn default_route_interface() -> String {
    let output = Command::new("/sbin/route")
        .args(["-n", "get", "default"])
        .output()
        .expect("route runs");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("interface:")
                .map(|name| name.trim().to_owned())
        })
        .expect("there is a default route")
}

/// The bytes the interface `bsd` has sent and received, as `netstat -ibn` says them. Its rows also hold addresses of the
/// interface, so no row is ever written; the counters are taken from the end of the row of the link, whose address column
/// is empty for some interfaces.
fn netstat_counters(bsd: &str) -> (u64, u64) {
    let output = Command::new("/usr/sbin/netstat")
        .args(["-ibn", "-I", bsd])
        .output()
        .expect("netstat runs");
    let text = String::from_utf8_lossy(&output.stdout);
    let fields: Vec<&str> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .find(|fields| fields.get(2).is_some_and(|network| network.starts_with("<Link#")))
        .expect("netstat has a row for the link of the interface");
    // ... Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll
    let from_end = |back: usize| {
        fields
            .len()
            .checked_sub(back)
            .and_then(|at| fields[at].parse::<u64>().ok())
            .expect("a byte count")
    };
    (from_end(2), from_end(5))
}

/// The interface of the default route is listed first under its BSD name, and the 64-bit counters read for it are those
/// `netstat -ibn` shows, within 5 %. While no adapter is chosen that interface is the one measured. Only the names of
/// the interfaces, byte counts and a time are written.
#[test]
fn the_interfaces_of_this_mac_are_listed_and_counted() {
    let started = Instant::now();
    let listed = adapters().expect("the interfaces are listed");
    let list_ms = started.elapsed().as_secs_f64() * 1000.0;
    let names: Vec<&str> = listed
        .iter()
        .map(|label| {
            label
                .rsplit_once('(')
                .map_or(label.as_str(), |(_, name)| name.trim_end_matches(')'))
        })
        .collect();
    report(format_args!("macos system: network interfaces={}", names.join(",")));

    let primary = default_route_interface();
    let first = listed.first().expect("the Mac has a configured interface");
    assert_eq!(
        names.first().copied(),
        Some(primary.as_str()),
        "the default route's interface is not first"
    );
    // The names of macOS are no secret of the computer; they show whether a label holds its BSD name once.
    report(format_args!(
        "macos system: network labels={listed:?} list_ms={list_ms:.1}"
    ));
    for (label, bsd) in listed.iter().zip(&names) {
        assert!(
            label.matches(&format!("({bsd})")).count() <= 1,
            "{label:?} holds its BSD name twice"
        );
    }
    assert!(
        first.ends_with(&format!(" ({primary})")),
        "macOS gave no name for the first interface: {first:?}"
    );

    for stored in ["", "No such adapter (en99)"] {
        let sampler = ThroughputSampler::new(stored).expect("the sampler opens");
        assert_eq!(
            sampler.adapter(),
            Some(first.as_str()),
            "measured for the stored {stored:?}"
        );
    }

    let before = adapter_counters(first).expect("the counters of the first interface read");
    let netstat = netstat_counters(&primary);
    let after = adapter_counters(first).expect("the counters read again");
    report(format_args!(
        "macos system: network counters sent={} received={} netstat sent={} received={}",
        after.0, after.1, netstat.0, netstat.1
    ));
    for (what, before, netstat, after) in [
        ("sent", before.0, netstat.0, after.0),
        ("received", before.1, netstat.1, after.1),
    ] {
        assert!(
            netstat >= before - before / 20 && netstat <= after + after / 20,
            "{what}: netstat says {netstat}, the counters {before} before and {after} after"
        );
    }
}

/// An echo of this Mac's own address is answered without a permission and without an administrator: the socket, the
/// checksum and the parsing of the reply with its IP header work.
#[test]
fn this_mac_answers_its_own_ping() {
    let echo = IcmpBackend.send("127.0.0.1", PING_TIMEOUT_MS);
    report(format_args!(
        "macos system: ping status={} round_trip={} ttl={} fragment={} buffer={}",
        echo.status, echo.round_trip, echo.ttl, echo.fragment, echo.buffer
    ));
    assert!(echo.answered(), "127.0.0.1 did not answer: {echo:?}");
    assert!(echo.round_trip < 1000, "{echo:?}");
    assert_eq!(echo.address, "127.0.0.1");
    assert_eq!(echo.buffer, 32, "the legacy text is echoed");
    assert_eq!(echo.ttl, 64, "{echo:?}");
}

/// The lists of the Analytic post hold this Mac's processor, its interfaces and its core count; the graphics names are the
/// platform's. Only counts are written: the names belong to the computer.
#[test]
fn the_device_lists_of_this_mac_are_filled() {
    let lists = device_lists().expect("the device lists read");
    report(format_args!(
        "macos system: device lists processors={} cores={} networks={} graphics={}",
        lists.processors.len(),
        lists.cores,
        lists.networks.len(),
        lists.graphics.len()
    ));
    assert_eq!(lists.processors.len(), 1, "one processor name");
    assert!(lists.cores > 0, "at least one core");
    assert!(!lists.networks.is_empty(), "a configured interface");
}

/// The list the Remote and Virtual rules read holds the programs of this user by their paths, this test among them, and
/// the question after an incoming Screen Sharing session is answered. No path but the own one is looked for, and none is
/// written: only the count and the times.
#[test]
fn the_processes_of_this_user_are_listed() {
    let own = fs::canonicalize(std::env::current_exe().expect("the own path")).expect("the own file is there");
    let mut watch = ProcessWatch::start().expect("the process list reads");

    let started = Instant::now();
    let paths = watch.names().expect("the process list reads");
    let read_ms = started.elapsed().as_secs_f64() * 1000.0;
    let found = paths
        .iter()
        .any(|path| fs::canonicalize(path).is_ok_and(|path| path == own));
    let started = Instant::now();
    let session = watch.incoming_session();
    let session_ms = started.elapsed().as_secs_f64() * 1000.0;
    report(format_args!(
        "macos system: processes own={} read_ms={read_ms:.1} screen_sharing_session={session:?} session_ms={session_ms:.1}",
        paths.len()
    ));

    assert!(found, "the path of this test is not among the {} listed", paths.len());
    assert!(
        paths.iter().all(|path| path.starts_with('/')),
        "a listed program has no path"
    );
    // It runs as root only.
    assert!(
        !paths.iter().any(|path| path == "/sbin/launchd"),
        "a program of another user is listed"
    );
    assert!(session.is_ok(), "the session question has no answer: {session:?}");
}

/// How often `what_each_reader_costs` reads each group.
const READS: u32 = 20;

/// The mean time of `READS` calls of `read` in microseconds. `gap` is waited before each call and not counted: the
/// processor's sampler keeps its figures when it is asked again within 250 ms.
fn measured(reader: &str, gap: Duration, mut read: impl FnMut()) {
    let mut total = Duration::ZERO;
    for _ in 0..READS {
        thread::sleep(gap);
        let started = Instant::now();
        read();
        total += started.elapsed();
    }
    report(format_args!(
        "macos system measurement {reader} {} per read",
        (total / READS).as_micros()
    ));
}

/// What one read of each group of system data and of the process list costs on this Mac, in microseconds. Nothing that
/// was read is written.
#[test]
fn what_each_reader_costs() {
    measured("memory", Duration::ZERO, || {
        memory_snapshot().expect("the memory reads");
    });

    let mut processor = ProcessorSampler::new().expect("the processor reads");
    measured("processor", Duration::from_millis(260), || {
        processor.sample();
    });

    let adapters_of_the_platform: Vec<GraphicTarget> = sucrose_platform::current()
        .gpu_adapters()
        .into_iter()
        .map(|adapter| GraphicTarget {
            name: adapter.name,
            luid: adapter.luid,
            vendor_id: adapter.vendor_id,
        })
        .collect();
    let graphics = resolve_adapter("", &adapters_of_the_platform)
        .and_then(|(target, _)| GraphicSampler::new(&target.luid, &target.name, target.vendor_id).ok());
    match graphics {
        Some(mut graphics) => measured("graphics", Duration::ZERO, || {
            graphics.sample();
        }),
        None => report(format_args!(
            "macos system measurement graphics none: no adapter with an accelerator on this Mac"
        )),
    }

    let first = adapters().expect("the interfaces are listed").into_iter().next();
    match first {
        Some(first) => {
            let mut throughput = ThroughputSampler::new(&first).expect("the counters open");
            measured("network", Duration::ZERO, || {
                throughput.read().expect("the counters read");
            });
        }
        None => report(format_args!(
            "macos system measurement network none: no configured interface on this Mac"
        )),
    }

    // A new sampler each time: the one that is kept reads the volume list only every 10 s, and this is the read with it.
    let mut total = Duration::ZERO;
    for _ in 0..READS {
        let mut storage = StorageSampler::new().expect("the storage sampler starts");
        let started = Instant::now();
        storage.read().expect("the volumes and disks read");
        total += started.elapsed();
    }
    report(format_args!(
        "macos system measurement storage {} per read",
        (total / READS).as_micros()
    ));

    measured("battery", Duration::ZERO, || {
        std::hint::black_box(battery_snapshot(&read_power_sources().expect("the power sources read")));
    });
    measured("firmware", Duration::ZERO, || {
        bios_snapshot().expect("the firmware reads");
        motherboard_snapshot().expect("the board reads");
    });

    let mut watch = ProcessWatch::start().expect("the process list reads");
    measured("processes", Duration::ZERO, || {
        watch.names().expect("the process list reads");
    });
}

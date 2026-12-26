//! The payload of each system data group against the legacy shape (`Data.cs`, docs/legacy/services.md section 1.2): the
//! same keys in the same order with the same kinds of value, so a page written against the C# payload reads the same
//! names. The tests that read the machine run on Windows, those of Memory and Processor on macOS as well; a system without
//! a provider reports it as unsupported.

#[cfg(any(windows, target_os = "macos"))]
use std::{thread, time::Duration};

use serde_json::Value;
#[cfg(not(target_os = "macos"))]
use sucrose_sysinfo::GraphicSampler;
use sucrose_sysinfo::{
    DiskThroughput, DriveRow, NetworkReading, PingSend, PowerSources, ProcessorSampler, StorageReadings,
    battery_snapshot, battery_unavailable, bios_snapshot, bios_unavailable, graphic_unavailable, memory_snapshot,
    memory_unavailable, motherboard_snapshot, motherboard_unavailable, network_snapshot, network_unavailable,
    processor_unavailable, read_power_sources, storage_snapshot, storage_unavailable, storage_units,
};
#[cfg(windows)]
use sucrose_sysinfo::{GraphicTarget, SysInfoError, resolve_adapter};

/// The keys of the legacy `Data.cs` objects, in the order it writes them.
const MEMORY_KEYS: [&str; 9] = [
    "Name",
    "State",
    "MemoryLoad",
    "MemoryUsed",
    "VirtualName",
    "MemoryAvailable",
    "VirtualMemoryLoad",
    "VirtualMemoryUsed",
    "VirtualMemoryAvailable",
];
const PROCESSOR_KEYS: [&str; 13] = [
    "Max",
    "Min",
    "Now",
    "Core",
    "Name",
    "Type",
    "Cores",
    "State",
    "Thread",
    "CoresMax",
    "CoresMin",
    "CoresNow",
    "ProcessorCount",
];
const GRAPHIC_KEYS: [&str; 6] = ["Max", "Min", "Now", "Name", "State", "Manufacturer"];
const BIOS_KEYS: [&str; 9] = [
    "Name",
    "State",
    "Caption",
    "Version",
    "Description",
    "ReleaseDate",
    "Manufacturer",
    "SerialNumber",
    "CurrentLanguage",
];
const MOTHERBOARD_KEYS: [&str; 5] = ["Name", "State", "Product", "Version", "Manufacturer"];
const BATTERY_KEYS: [&str; 22] = [
    "Name",
    "State",
    "Status",
    "Chemistry",
    "SavingMode",
    "BatteryFlag",
    "Description",
    "LifePercent",
    "SaverStatus",
    "FullLifetime",
    "ACPowerStatus",
    "DesignVoltage",
    "LifeRemaining",
    "ChargeStatus",
    "BatteryLifeTime",
    "PowerPlanType",
    "EstimatedRunTime",
    "EnergySaverType",
    "PowerLineStatus",
    "BatteryLifePercent",
    "BatteryFullLifeTime",
    "EstimatedChargeRemaining",
];
/// The fields of the legacy `CoreSensor` struct, in declaration order (Newtonsoft writes fields that way).
#[cfg(any(windows, target_os = "macos"))]
const CORE_KEYS: [&str; 7] = ["Index", "IsMax", "IsMin", "Now", "Name", "TypeText", "Type"];

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect()
}

/// Whether this machine has an adapter the Graphic group measures: the one `resolve_adapter` picks from the adapters the
/// platform lists, as the service and the data hub do (the same mapping as the service's `graphic_targets`). Only then
/// must the GPU Engine counters open: the product never opens them without one, and a machine with only Microsoft's
/// software renderer (a GPU-less CI runner) may not publish them, since their instances come from WDDM 2 drivers.
#[cfg(windows)]
fn measures_an_adapter() -> bool {
    let adapters: Vec<GraphicTarget> = sucrose_platform::current()
        .gpu_adapters()
        .into_iter()
        .map(|adapter| GraphicTarget {
            name: adapter.name,
            luid: adapter.luid,
            vendor_id: adapter.vendor_id,
        })
        .collect();
    resolve_adapter("", &adapters).is_some()
}

#[cfg(any(windows, target_os = "macos"))]
fn load(value: &Value, key: &str) -> f64 {
    let number = value[key]
        .as_f64()
        .unwrap_or_else(|| panic!("{key} is a number: {}", value[key]));
    assert!((0.0..=100.0).contains(&number), "{key} is a percentage: {number}");
    number
}

#[test]
fn the_unavailable_memory_group_is_the_legacy_default() {
    let value = memory_unavailable();

    assert_eq!(keys(&value), MEMORY_KEYS);
    assert_eq!(value["State"], false);
    assert_eq!(value["Name"], "");
    assert_eq!(value["VirtualName"], "");
    assert_eq!(value["MemoryLoad"].as_f64(), Some(0.0));
}

#[test]
fn the_unavailable_processor_group_is_the_legacy_default() {
    let value = processor_unavailable();

    assert_eq!(keys(&value), PROCESSOR_KEYS);
    assert_eq!(value["State"], false);
    assert_eq!(value["Name"], "");
    assert_eq!(value["Type"], "");
    assert_eq!(value["Cores"], Value::Array(Vec::new()));
    assert_eq!(value["Max"].as_f64(), Some(0.0));
    assert_eq!(value["Min"].as_f64(), Some(100.0), "the legacy minimum starts at 100");
    assert_eq!(value["CoresMin"].as_f64(), Some(100.0));
}

#[test]
fn the_unavailable_graphic_group_is_the_legacy_default() {
    let value = graphic_unavailable();

    assert_eq!(keys(&value), GRAPHIC_KEYS);
    assert_eq!(value["State"], false);
    assert_eq!(value["Name"], "");
    assert_eq!(value["Manufacturer"], "");
    assert_eq!(value["Max"].as_f64(), Some(0.0));
    assert_eq!(value["Now"].as_f64(), Some(0.0));
    assert_eq!(value["Min"].as_f64(), Some(100.0), "the legacy minimum starts at 100");
}

#[test]
fn the_unavailable_bios_and_motherboard_groups_are_the_legacy_default() {
    let bios = bios_unavailable();
    let board = motherboard_unavailable();

    assert_eq!(keys(&bios), BIOS_KEYS);
    assert_eq!(bios["State"], false);
    assert!(
        BIOS_KEYS
            .iter()
            .filter(|key| **key != "State")
            .all(|key| bios[*key] == "")
    );
    assert_eq!(keys(&board), MOTHERBOARD_KEYS);
    assert_eq!(board["State"], false);
    assert!(
        MOTHERBOARD_KEYS
            .iter()
            .filter(|key| **key != "State")
            .all(|key| board[*key] == "")
    );
}

#[test]
fn the_unavailable_battery_group_has_the_22_legacy_keys_in_order() {
    let value = battery_unavailable();

    assert_eq!(keys(&value), BATTERY_KEYS);
    assert_eq!(
        value,
        battery_snapshot(&PowerSources::default()),
        "no source is the legacy default"
    );
    assert_eq!(value["State"], false);
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_battery_group_of_this_machine_has_the_legacy_keys_and_value_types() {
    let value = battery_snapshot(&read_power_sources().expect("the power sources read"));

    assert_eq!(keys(&value), BATTERY_KEYS);
    for text in [
        "Name",
        "Status",
        "BatteryFlag",
        "Description",
        "SaverStatus",
        "ACPowerStatus",
        "ChargeStatus",
        "PowerPlanType",
        "EnergySaverType",
        "PowerLineStatus",
    ] {
        assert!(value[text].is_string(), "{text} is text: {}", value[text]);
    }
    for whole in [
        "Chemistry",
        "FullLifetime",
        "DesignVoltage",
        "LifeRemaining",
        "BatteryLifeTime",
        "EstimatedRunTime",
        "BatteryLifePercent",
        "BatteryFullLifeTime",
        "EstimatedChargeRemaining",
    ] {
        assert!(value[whole].is_i64(), "{whole} is a whole number: {}", value[whole]);
    }
    assert!(value["State"].is_boolean() && value["SavingMode"].is_boolean());
    let life = value["LifePercent"].as_f64().expect("a number");
    assert!((0.0..=1.0).contains(&life), "LifePercent is a fraction: {life}");
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_bios_group_has_the_legacy_keys_and_texts() {
    let value = bios_snapshot().expect("the OS gives the BIOS");

    assert_eq!(keys(&value), BIOS_KEYS);
    assert_eq!(value["State"], true);
    // No message prints a field: the serial number is one of them, and the logs of CI are public.
    for key in BIOS_KEYS.iter().filter(|key| **key != "State") {
        assert!(value[*key].is_string(), "{key} is a text");
    }
    assert!(
        value["Manufacturer"].as_str().is_some_and(|text| !text.is_empty()),
        "the OS knows the BIOS manufacturer"
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_motherboard_group_has_the_legacy_keys_and_the_joined_name() {
    let value = motherboard_snapshot().expect("the OS gives the base board");

    assert_eq!(keys(&value), MOTHERBOARD_KEYS);
    assert_eq!(value["State"], true);
    for key in MOTHERBOARD_KEYS.iter().filter(|key| **key != "State") {
        assert!(value[*key].is_string(), "{key} is a text: {}", value[*key]);
    }
    let name = format!(
        "{} {}",
        value["Manufacturer"].as_str().expect("a text"),
        value["Product"].as_str().expect("a text")
    );
    assert_eq!(
        value["Name"], name,
        "Name is the manufacturer and the product, as the legacy code builds it"
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_memory_group_has_the_legacy_keys_and_gib_values() {
    let value = memory_snapshot().expect("the memory status reads");

    assert_eq!(keys(&value), MEMORY_KEYS);
    assert_eq!(value["State"], true);
    assert_eq!(value["Name"], "Total Memory");
    assert_eq!(value["VirtualName"], "Virtual Memory");
    load(&value, "MemoryLoad");
    load(&value, "VirtualMemoryLoad");
    let used = value["MemoryUsed"].as_f64().expect("MemoryUsed is a number");
    let available = value["MemoryAvailable"].as_f64().expect("MemoryAvailable is a number");
    assert!(
        used > 0.0 && available > 0.0,
        "GiB values: {used} used, {available} available"
    );
    assert!(
        (used + available) < 16384.0,
        "the sum is the installed memory in GiB, not bytes: {}",
        used + available
    );
    assert!(value["VirtualMemoryUsed"].as_f64().is_some_and(|gib| gib > 0.0));
    assert!(value["VirtualMemoryAvailable"].as_f64().is_some());
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn the_second_processor_sample_has_the_legacy_keys_and_consistent_figures() {
    let mut sampler = ProcessorSampler::new().expect("the processor counters open");
    thread::sleep(Duration::from_millis(1200));

    let value = sampler.sample();

    assert_eq!(keys(&value), PROCESSOR_KEYS);
    let now = load(&value, "Now");
    let max = load(&value, "Max");
    let min = load(&value, "Min");
    assert!(min <= now && now <= max, "Min {min} <= Now {now} <= Max {max}");
    let logical = std::thread::available_parallelism().expect("a processor count").get();
    assert_eq!(value["ProcessorCount"].as_u64(), Some(logical as u64));
    let cores = value["Cores"].as_array().expect("Cores is an array");
    assert_eq!(cores.len(), logical, "one entry per logical processor");
    let mut highest: f64 = 0.0;
    for (index, core) in cores.iter().enumerate() {
        assert_eq!(keys(core), CORE_KEYS);
        assert_eq!(core["Index"].as_u64(), Some(index as u64));
        assert_eq!(core["Name"], format!("Core #{index}"));
        assert_eq!(core["TypeText"], "Timer100NsInverse");
        assert_eq!(core["Type"].as_i64(), Some(557_909_248));
        assert!(core["IsMax"].is_boolean() && core["IsMin"].is_boolean());
        highest = highest.max(load(core, "Now"));
    }
    let cores_now = load(&value, "CoresNow");
    assert!(
        (cores_now - highest).abs() < 1e-3,
        "CoresNow {cores_now} is the highest core {highest}"
    );
    assert_eq!(value["Type"], "Timer100NsInverse");
    assert_eq!(value["State"], true);
    assert!(
        value["Name"].as_str().is_some_and(|name| !name.is_empty()),
        "the processor's name"
    );
    assert!(value["Core"].as_u64().is_some_and(|cores| cores >= 1));
    assert!(value["Thread"].as_u64().is_some_and(|threads| threads >= 1));
}

#[cfg(windows)]
#[test]
fn the_graphic_group_has_the_legacy_keys_and_value_types() {
    let measured = measures_an_adapter();
    // A LUID no adapter has: the counter lists nothing for it, so the load is 0 and the group still has its shape.
    let mut sampler = match GraphicSampler::new("0x00000000_0x00000000", "Test GPU", 0x10DE) {
        Ok(sampler) => sampler,
        Err(error) => {
            assert!(
                !measured,
                "the GPU counters open on a machine with an adapter to measure: {error}"
            );
            assert!(matches!(error, SysInfoError::Os { .. }), "{error:?}");
            return;
        }
    };
    thread::sleep(Duration::from_millis(300));

    let value = sampler.sample();

    assert_eq!(keys(&value), GRAPHIC_KEYS);
    let now = load(&value, "Now");
    let max = load(&value, "Max");
    let min = load(&value, "Min");
    assert_eq!(value["Name"], "Test GPU");
    assert_eq!(value["Manufacturer"], "NVIDIA");
    assert!(value["Name"].is_string() && value["Manufacturer"].is_string() && value["State"].is_boolean());
    if measured || value["State"] == true {
        assert_eq!(value["State"], true);
        assert!(min <= now && now <= max, "Min {min} <= Now {now} <= Max {max}");
    } else {
        // No instance list without an adapter to measure: the group keeps the legacy initial figures.
        assert_eq!([now, max, min], [0.0, 0.0, 100.0]);
    }
}

#[cfg(windows)]
#[test]
fn a_graphic_sampler_can_be_created_twice_in_one_process() {
    let measured = measures_an_adapter();
    let mut opened = Vec::new();
    for _ in 0..2 {
        match GraphicSampler::new("0x00000000_0x00000000", "Test GPU", 0x1002) {
            Ok(mut sampler) => {
                thread::sleep(Duration::from_millis(300));
                assert_eq!(keys(&sampler.sample()), GRAPHIC_KEYS);
                opened.push(true);
            }
            Err(error) => {
                assert!(
                    !measured,
                    "the GPU counters open on a machine with an adapter to measure: {error}"
                );
                assert!(matches!(error, SysInfoError::Os { .. }), "{error:?}");
                opened.push(false);
            }
        }
        // The sampler is dropped here, which must release its PDH query.
    }
    assert_eq!(
        opened[0], opened[1],
        "the second sampler opens the counters the first one opened"
    );
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_processor_sampler_can_be_created_twice_in_one_process() {
    for _ in 0..2 {
        let mut sampler = ProcessorSampler::new().expect("the processor counters open");
        thread::sleep(Duration::from_millis(300));
        let value = sampler.sample();
        assert_eq!(keys(&value), PROCESSOR_KEYS);
        // The sampler is dropped here, which must release what it holds (on Windows its PDH query).
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn other_systems_report_bios_and_motherboard_as_unsupported() {
    assert!(matches!(
        bios_snapshot(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
    assert!(matches!(
        motherboard_snapshot(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn other_systems_report_the_battery_sources_as_unsupported() {
    assert!(matches!(
        read_power_sources(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn other_systems_report_the_graphic_counters_as_unsupported() {
    assert!(matches!(
        GraphicSampler::new("0x0_0x0", "Test GPU", 0x10DE),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn other_systems_report_the_memory_as_unsupported() {
    assert!(matches!(
        memory_snapshot(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn other_systems_report_the_processor_as_unsupported() {
    assert!(matches!(
        ProcessorSampler::new(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

const NETWORK_KEYS: [&str; 16] = [
    "Host",
    "Name",
    "Ping",
    "State",
    "Total",
    "Online",
    "Upload",
    "Download",
    "PingData",
    "TotalData",
    "UploadData",
    "PingAddress",
    "DownloadData",
    "FormatTotalData",
    "FormatUploadData",
    "FormatDownloadData",
];

fn echo() -> PingSend {
    PingSend {
        status: 0,
        address: "13.107.21.200".to_owned(),
        round_trip: 23,
        fragment: true,
        buffer: 32,
        ttl: 117,
    }
}

fn reading() -> NetworkReading {
    NetworkReading {
        adapter: "Wi-Fi".to_owned(),
        found: true,
        upload: 1536.0,
        download: 0.0,
        online: true,
        host: "www.bing.com".to_owned(),
        ping: Some(echo()),
    }
}

#[test]
fn the_network_default_has_the_legacy_keys_and_values() {
    let value = network_unavailable();
    assert_eq!(keys(&value), NETWORK_KEYS);
    assert_eq!(value["Host"], "");
    assert_eq!(value["Name"], "");
    assert_eq!(value["Ping"], 0);
    assert_eq!(value["State"], false);
    assert_eq!(value["Online"], false);
    for key in ["Total", "Upload", "Download"] {
        assert_eq!(value[key], 0.0, "{key}");
    }
    for key in ["PingData", "TotalData", "UploadData", "DownloadData"] {
        assert_eq!(value[key], serde_json::json!({}), "{key} is an empty object");
    }
    for key in [
        "PingAddress",
        "FormatTotalData",
        "FormatUploadData",
        "FormatDownloadData",
    ] {
        assert_eq!(value[key], "", "{key}");
    }
}

#[test]
fn a_network_reading_fills_every_key_the_way_the_legacy_task_does() {
    let value = network_snapshot(&reading());
    assert_eq!(keys(&value), NETWORK_KEYS);
    assert_eq!(value["Host"], "www.bing.com");
    assert_eq!(value["Name"], "Wi-Fi");
    assert_eq!(value["Ping"], 23);
    assert_eq!(value["State"], true);
    assert_eq!(value["Online"], true);
    assert_eq!(value["Upload"], 1536.0);
    assert_eq!(value["Download"], 0.0);
    assert_eq!(value["Total"], 1536.0, "Total is Upload plus Download");
    assert_eq!(value["PingAddress"], "13.107.21.200 (www.bing.com)");
    assert_eq!(value["PingData"], echo().json());
    assert_eq!(value["UploadData"], storage_units::auto(1536.0).json());
    assert_eq!(value["TotalData"], storage_units::auto(1536.0).json());
    assert_eq!(value["DownloadData"], storage_units::auto(0.0).json());
    assert_eq!(value["FormatUploadData"], "1.50 Kilobyte");
    assert_eq!(value["FormatTotalData"], "1.50 Kilobyte");
    assert_eq!(value["FormatDownloadData"], "0.00 Byte");
}

#[test]
fn an_adapter_the_machine_does_not_list_gives_state_false_and_its_stored_name() {
    let value = network_snapshot(&NetworkReading {
        adapter: "Unplugged".to_owned(),
        found: false,
        upload: 99.0,
        download: 99.0,
        ..reading()
    });
    assert_eq!(value["State"], false);
    assert_eq!(value["Name"], "Unplugged");
    assert_eq!(value["Upload"], 0.0, "nothing is read from a missing adapter");
    assert_eq!(value["Download"], 0.0);
    assert_eq!(value["Total"], 0.0);
    for key in ["TotalData", "UploadData", "DownloadData"] {
        assert_eq!(value[key], serde_json::json!({}), "{key}");
    }
    assert_eq!(value["FormatUploadData"], "");
    assert_eq!(value["Ping"], 23, "the ping does not depend on the adapter");
}

#[test]
fn before_the_first_ping_and_offline_the_ping_keys_stay_at_their_defaults() {
    let before = network_snapshot(&NetworkReading {
        ping: None,
        online: false,
        host: String::new(),
        ..reading()
    });
    assert_eq!(before["Ping"], 0);
    assert_eq!(before["Online"], false);
    assert_eq!(before["PingData"], serde_json::json!({}));
    assert_eq!(before["PingAddress"], "");
    assert_eq!(before["Host"], "");
    // A ping that got no answer keeps its object but reports a round trip of 0, as the legacy does.
    let lost = network_snapshot(&NetworkReading {
        ping: Some(PingSend {
            status: 11010,
            address: "13.107.21.200".to_owned(),
            round_trip: 0,
            fragment: true,
            buffer: 0,
            ttl: 0,
        }),
        ..reading()
    });
    assert_eq!(lost["Ping"], 0);
    assert_eq!(lost["PingData"]["ResultText"], "TimedOut");
    assert_eq!(lost["PingData"]["Result"], 11010);
}

const STORAGE_KEYS: [&str; 4] = ["State", "Drivers", "LogicalDrivers", "PhysicalDrivers"];
const DRIVE_KEYS: [&str; 21] = [
    "Size",
    "Name",
    "Caption",
    "DriveType",
    "MediaType",
    "SizeData",
    "Compressed",
    "FreeSpace",
    "UsedSpace",
    "FileSystem",
    "VolumeName",
    "Description",
    "FreeSpaceData",
    "UsedSpaceData",
    "FormatSizeData",
    "SupportsDiskQuotas",
    "VolumeSerialNumber",
    "FormatFreeSpaceData",
    "FormatUsedSpaceData",
    "MaximumComponentLength",
    "SupportsFileBasedCompression",
];
const DISK_KEYS: [&str; 7] = [
    "Name",
    "Read",
    "Write",
    "ReadData",
    "WriteData",
    "FormatReadData",
    "FormatWriteData",
];

fn drive() -> DriveRow {
    DriveRow {
        size: 512_110_190_592,
        name: "C:".to_owned(),
        caption: "C:".to_owned(),
        drive_type: 3,
        media_type: 12,
        compressed: false,
        free_space: 256_055_095_296,
        file_system: "NTFS".to_owned(),
        volume_name: "System".to_owned(),
        description: "Local Fixed Disk".to_owned(),
        supports_disk_quotas: true,
        volume_serial_number: "A1B2C3D4".to_owned(),
        maximum_component_length: 255,
        supports_file_based_compression: true,
    }
}

#[test]
fn the_storage_default_has_state_false_and_three_empty_lists() {
    let value = storage_unavailable();
    assert_eq!(keys(&value), STORAGE_KEYS);
    assert_eq!(value["State"], false);
    for key in ["Drivers", "LogicalDrivers", "PhysicalDrivers"] {
        assert_eq!(value[key], serde_json::json!([]), "{key}");
    }
    assert_eq!(
        value,
        storage_snapshot(&StorageReadings::default()),
        "no reading is the legacy default"
    );
}

#[test]
fn a_drive_has_the_21_legacy_keys_in_the_declaration_order_of_the_sensor() {
    let value = storage_snapshot(&StorageReadings {
        drives: vec![drive()],
        ..StorageReadings::default()
    });
    assert_eq!(keys(&value), STORAGE_KEYS);
    assert_eq!(value["State"], true);
    let row = &value["Drivers"][0];
    assert_eq!(keys(row), DRIVE_KEYS);
    assert_eq!(row["Size"], 512_110_190_592_i64);
    assert_eq!(row["Name"], "C:");
    assert_eq!(row["DriveType"], 3);
    assert_eq!(row["MediaType"], 12);
    assert_eq!(row["Compressed"], false);
    assert_eq!(row["FileSystem"], "NTFS");
    assert_eq!(row["VolumeName"], "System");
    assert_eq!(row["SupportsDiskQuotas"], true);
    assert_eq!(row["VolumeSerialNumber"], "A1B2C3D4");
    assert_eq!(row["MaximumComponentLength"], 255);
    assert_eq!(row["SupportsFileBasedCompression"], true);
}

#[test]
fn used_space_is_size_minus_free_space_and_the_sizes_come_with_their_unit_objects() {
    let value = storage_snapshot(&StorageReadings {
        drives: vec![drive()],
        ..StorageReadings::default()
    });
    let row = &value["Drivers"][0];
    assert_eq!(row["FreeSpace"], 256_055_095_296_i64);
    assert_eq!(row["UsedSpace"], 256_055_095_296_i64, "512110190592 minus 256055095296");
    assert_eq!(row["SizeData"], storage_units::auto(512_110_190_592.0).json());
    assert_eq!(row["FreeSpaceData"], storage_units::auto(256_055_095_296.0).json());
    assert_eq!(row["UsedSpaceData"], storage_units::auto(256_055_095_296.0).json());
    assert_eq!(row["FormatSizeData"], "476.93 Gigabyte");
    assert_eq!(row["FormatFreeSpaceData"], "238.46 Gigabyte");
    assert_eq!(row["FormatUsedSpaceData"], "238.46 Gigabyte");
}

#[test]
fn a_disk_instance_has_the_seven_legacy_keys_with_the_rates_in_their_units() {
    let value = storage_snapshot(&StorageReadings {
        drives: Vec::new(),
        logical: vec![
            DiskThroughput {
                name: "C:".to_owned(),
                read: 1536.0,
                write: 0.0,
            },
            DiskThroughput {
                name: "_Total".to_owned(),
                read: 1536.0,
                write: 0.0,
            },
        ],
        physical: vec![DiskThroughput {
            name: "0 C:".to_owned(),
            read: 0.0,
            write: 2048.0,
        }],
    });
    assert_eq!(
        value["State"], false,
        "State follows the drives, as the legacy WMI task sets it"
    );
    let logical = value["LogicalDrivers"].as_array().expect("a list");
    assert_eq!(logical.len(), 2);
    assert_eq!(keys(&logical[0]), DISK_KEYS);
    assert_eq!(logical[0]["Name"], "C:");
    assert_eq!(logical[0]["Read"], 1536.0);
    assert_eq!(logical[0]["Write"], 0.0);
    assert_eq!(logical[0]["ReadData"], storage_units::auto(1536.0).json());
    assert_eq!(logical[0]["WriteData"], storage_units::auto(0.0).json());
    assert_eq!(logical[0]["FormatReadData"], "1.50 Kilobyte");
    assert_eq!(logical[0]["FormatWriteData"], "0.00 Byte");
    assert_eq!(logical[1]["Name"], "_Total");
    let physical = &value["PhysicalDrivers"][0];
    assert_eq!(keys(physical), DISK_KEYS);
    assert_eq!(physical["Name"], "0 C:");
    assert_eq!(physical["Write"], 2048.0);
    assert_eq!(physical["FormatWriteData"], "2.00 Kilobyte");
}

#[cfg(windows)]
#[test]
fn the_storage_group_of_this_machine_has_the_legacy_keys_and_value_types() {
    let mut sampler = sucrose_sysinfo::StorageSampler::new().expect("the disk counters open");
    thread::sleep(Duration::from_millis(1100));
    let readings = sampler.read().expect("the disk counters read");
    assert!(sampler.take_drives_error().is_none(), "WMI gives the logical drives");
    let value = storage_snapshot(&readings);

    assert_eq!(keys(&value), STORAGE_KEYS);
    assert_eq!(value["State"], true, "this machine has a logical drive");
    for row in value["Drivers"].as_array().expect("a list") {
        assert_eq!(keys(row), DRIVE_KEYS);
        assert!(row["Size"].is_i64() && row["FreeSpace"].is_i64() && row["UsedSpace"].is_i64());
        assert!(row["Name"].as_str().is_some_and(|name| name.ends_with(':')), "{row}");
        assert!(row["FormatSizeData"].is_string());
    }
    for list in ["LogicalDrivers", "PhysicalDrivers"] {
        let disks = value[list].as_array().expect("a list");
        assert!(
            disks.iter().any(|disk| disk["Name"] == "_Total"),
            "{list} has the _Total instance: {disks:?}"
        );
        for disk in disks {
            assert_eq!(keys(disk), DISK_KEYS);
            assert!(disk["Read"].as_f64().is_some_and(|rate| rate >= 0.0), "{disk}");
            assert!(disk["Write"].as_f64().is_some_and(|rate| rate >= 0.0), "{disk}");
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn other_systems_report_the_disk_counters_as_unsupported() {
    assert!(matches!(
        sucrose_sysinfo::StorageSampler::new(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

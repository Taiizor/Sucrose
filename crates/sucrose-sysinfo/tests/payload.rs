//! The payload of each system data group against the legacy shape (`Data.cs`, docs/legacy/services.md section 1.2): the
//! same keys in the same order with the same kinds of value, so a page written against the C# payload reads the same
//! names. The tests that read the machine run on Windows; other systems report the providers as unsupported.

use std::{thread, time::Duration};

use serde_json::Value;
use sucrose_sysinfo::{
    GraphicSampler, NetworkReading, PingSend, PowerSources, ProcessorSampler, battery_snapshot, battery_unavailable,
    bios_snapshot, bios_unavailable, graphic_unavailable, memory_snapshot, memory_unavailable, motherboard_snapshot,
    motherboard_unavailable, network_snapshot, network_unavailable, processor_unavailable, read_power_sources,
    storage_units,
};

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
const CORE_KEYS: [&str; 7] = ["Index", "IsMax", "IsMin", "Now", "Name", "TypeText", "Type"];

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect()
}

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

#[cfg(windows)]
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

#[cfg(windows)]
#[test]
fn the_bios_group_has_the_legacy_keys_and_texts() {
    let value = bios_snapshot().expect("WMI gives the BIOS");

    assert_eq!(keys(&value), BIOS_KEYS);
    assert_eq!(value["State"], true);
    for key in BIOS_KEYS.iter().filter(|key| **key != "State") {
        assert!(value[*key].is_string(), "{key} is a text: {}", value[*key]);
    }
    assert!(
        value["Manufacturer"].as_str().is_some_and(|text| !text.is_empty()),
        "WMI knows the BIOS manufacturer"
    );
}

#[cfg(windows)]
#[test]
fn the_motherboard_group_has_the_legacy_keys_and_the_joined_name() {
    let value = motherboard_snapshot().expect("WMI gives the base board");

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

#[cfg(windows)]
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

#[cfg(windows)]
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
        "the WMI name"
    );
    assert!(value["Core"].as_u64().is_some_and(|cores| cores >= 1));
    assert!(value["Thread"].as_u64().is_some_and(|threads| threads >= 1));
}

#[cfg(windows)]
#[test]
fn the_graphic_group_has_the_legacy_keys_and_value_types() {
    // A LUID no adapter has: the counter lists nothing for it, so the load is 0 and the group still has its shape.
    let mut sampler = GraphicSampler::new("0x00000000_0x00000000", "Test GPU", 0x10DE).expect("the GPU counters open");
    thread::sleep(Duration::from_millis(300));

    let value = sampler.sample();

    assert_eq!(keys(&value), GRAPHIC_KEYS);
    let now = load(&value, "Now");
    let max = load(&value, "Max");
    let min = load(&value, "Min");
    assert!(min <= now && now <= max, "Min {min} <= Now {now} <= Max {max}");
    assert_eq!(value["Name"], "Test GPU");
    assert_eq!(value["Manufacturer"], "NVIDIA");
    assert_eq!(value["State"], true);
    assert!(value["Name"].is_string() && value["Manufacturer"].is_string() && value["State"].is_boolean());
}

#[cfg(windows)]
#[test]
fn a_graphic_sampler_can_be_created_twice_in_one_process() {
    for _ in 0..2 {
        let mut sampler =
            GraphicSampler::new("0x00000000_0x00000000", "Test GPU", 0x1002).expect("the GPU counters open");
        thread::sleep(Duration::from_millis(300));
        assert_eq!(keys(&sampler.sample()), GRAPHIC_KEYS);
    }
}

#[cfg(windows)]
#[test]
fn a_processor_sampler_can_be_created_twice_in_one_process() {
    for _ in 0..2 {
        let mut sampler = ProcessorSampler::new().expect("the processor counters open");
        thread::sleep(Duration::from_millis(300));
        let value = sampler.sample();
        assert_eq!(keys(&value), PROCESSOR_KEYS);
        // The sampler is dropped here, which must release its PDH query.
    }
}

#[cfg(not(windows))]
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

#[cfg(not(windows))]
#[test]
fn other_systems_report_the_battery_sources_as_unsupported() {
    assert!(matches!(
        read_power_sources(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

#[cfg(not(windows))]
#[test]
fn other_systems_report_the_graphic_counters_as_unsupported() {
    assert!(matches!(
        GraphicSampler::new("0x0_0x0", "Test GPU", 0x10DE),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
}

#[cfg(not(windows))]
#[test]
fn other_systems_report_memory_and_processor_as_unsupported() {
    assert!(matches!(
        memory_snapshot(),
        Err(sucrose_sysinfo::SysInfoError::Unsupported(_))
    ));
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

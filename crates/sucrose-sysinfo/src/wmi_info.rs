//! The groups the legacy app reads once through WMI: Bios (`Win32_BIOS`), Motherboard (`Win32_BaseBoard`) and the static
//! fields of the Processor group (`Win32_Processor`). Each query asks for the first instance only, as the legacy
//! `foreach … break` does, and a property WMI does not give is an empty text or a zero (`SSSHM.Check` with a default).
//! On macOS Bios and Motherboard come from the IOKit registry (`mac_registry::firmware`), with the same keys.

use serde_json::{Value, json};

use crate::SysInfoError;

/// The fields of the first `Win32_Processor` that the Processor group carries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct ProcessorInfo {
    pub name: String,
    pub cores: u64,
    pub threads: u64,
}

/// The fields of the first `Win32_BIOS`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct BiosInfo {
    pub name: String,
    pub caption: String,
    pub version: String,
    pub description: String,
    pub release_date: String,
    pub manufacturer: String,
    pub serial_number: String,
    pub current_language: String,
}

/// The fields of the first `Win32_BaseBoard`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct MotherboardInfo {
    pub product: String,
    pub version: String,
    pub manufacturer: String,
}

/// What the IOKit registry says about the firmware and the board of a Mac, as `mac_registry::firmware` reads it; a
/// missing entry is an empty text. It holds the serial number, so it cannot be printed.
#[cfg(any(target_os = "macos", test))]
#[derive(Default)]
pub(crate) struct MacFirmware {
    /// `manufacturer` of `IOPlatformExpertDevice`.
    pub manufacturer: String,
    /// `version` of `IOPlatformExpertDevice`: the board's, on an Intel Mac.
    pub board_version: String,
    /// `IOPlatformSerialNumber` of `IOPlatformExpertDevice`.
    pub serial_number: String,
    /// `hw.model`, the model identifier.
    pub model: String,
    /// `system-firmware-version` of `IODeviceTree:/chosen` (Apple silicon).
    pub system_firmware_version: String,
    /// `vendor` of `IODeviceTree:/rom` (Intel).
    pub rom_vendor: String,
    /// `version` of `IODeviceTree:/rom` (Intel).
    pub rom_version: String,
    /// `release-date` of `IODeviceTree:/rom` (Intel).
    pub rom_release_date: String,
}

#[cfg(any(target_os = "macos", test))]
impl MacFirmware {
    /// The fields of the Bios group. The firmware's version stands in the four texts Windows fills with it. An Intel Mac
    /// names the vendor of its firmware and a date; on Apple silicon the maker of the Mac is the vendor and there is no
    /// date. The serial number goes to a page that asks for this group, as on Windows (06-CONTEXT D-17), and nowhere
    /// else.
    fn bios(&self) -> BiosInfo {
        let or = |intel: &str, other: &str| if intel.is_empty() { other } else { intel }.to_owned();
        let version = or(&self.rom_version, &self.system_firmware_version);
        BiosInfo {
            name: version.clone(),
            caption: version.clone(),
            version: version.clone(),
            description: version,
            release_date: cim_date(&self.rom_release_date),
            manufacturer: or(&self.rom_vendor, &self.manufacturer),
            serial_number: self.serial_number.clone(),
            current_language: String::new(),
        }
    }

    /// The fields of the Motherboard group: the model identifier is the product.
    fn board(&self) -> MotherboardInfo {
        MotherboardInfo {
            product: self.model.clone(),
            version: self.board_version.clone(),
            manufacturer: self.manufacturer.clone(),
        }
    }
}

/// `date` in the form WMI gives a BIOS release date, `yyyymmdd000000.000000+000`, from `mm/dd/yyyy` (the SMBIOS form
/// an Intel Mac has) or `yyyymmdd`; empty for any other text.
#[cfg(any(target_os = "macos", test))]
fn cim_date(date: &str) -> String {
    let digits = |text: &str, length: usize| text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit());
    let parts: Vec<&str> = date.split('/').collect();
    let (year, month, day) = match parts[..] {
        [month, day, year] if digits(month, 2) && digits(day, 2) && digits(year, 4) => (year, month, day),
        [all] if digits(all, 8) => (&all[..4], &all[4..6], &all[6..]),
        _ => return String::new(),
    };
    let within = |text: &str, last: u8| text.parse::<u8>().is_ok_and(|number| (1..=last).contains(&number));
    if within(month, 12) && within(day, 31) {
        format!("{year}{month}{day}000000.000000+000")
    } else {
        String::new()
    }
}

/// The legacy Bios object of `info`: the keys in the order of `Data.cs`.
pub(crate) fn bios_payload(info: &BiosInfo, state: bool) -> Value {
    json!({
        "Name": info.name,
        "State": state,
        "Caption": info.caption,
        "Version": info.version,
        "Description": info.description,
        "ReleaseDate": info.release_date,
        "Manufacturer": info.manufacturer,
        "SerialNumber": info.serial_number,
        "CurrentLanguage": info.current_language
    })
}

/// The legacy Motherboard object of `info`; `Name` is the manufacturer and the product joined by a space, as the legacy
/// code builds it.
pub(crate) fn motherboard_payload(info: &MotherboardInfo, state: bool) -> Value {
    let name = if state {
        format!("{} {}", info.manufacturer, info.product)
    } else {
        String::new()
    };
    json!({
        "Name": name,
        "State": state,
        "Product": info.product,
        "Version": info.version,
        "Manufacturer": info.manufacturer
    })
}

/// What the Analytic post lists about the computer (legacy `Sucrose.Shared.Space/Helper/User.cs` `GetGraphic`, `GetNetwork`,
/// `GetProcessor` and `GetNumberOfCores`): the WMI `Name` of every video controller, network adapter and processor, and the core
/// count of the first processor (on macOS the names macOS gives them). A name WMI does not give is `Default` (the legacy fallback text); a list that could not be read
/// is empty. The values describe the person's computer: they are sent only where the person allowed it and never logged.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceLists {
    /// `Win32_VideoController` names.
    pub graphics: Vec<String>,
    /// `Win32_NetworkAdapter` names.
    pub networks: Vec<String>,
    /// `Win32_Processor` names.
    pub processors: Vec<String>,
    /// `NumberOfCores` of the first `Win32_Processor` (0 when WMI gives none).
    pub cores: u64,
}

/// Reads [`DeviceLists`] from WMI now. The caller keeps the result for the run: WMI is slow, so this never belongs on a main loop.
/// On macOS the lists come from the interfaces and `sysctl`.
///
/// # Errors
/// [`SysInfoError::Os`] when no list could be read (WMI is unavailable), [`SysInfoError::Unsupported`] on an OS without a
/// provider. A list that failed while another succeeded is empty, as the legacy code's per-list fallback.
#[cfg(windows)]
pub fn device_lists() -> Result<DeviceLists, SysInfoError> {
    /// The text of an unreadable name, as the legacy code writes it (`SMMRG.Default`).
    const UNREADABLE_NAME: &str = "Default";
    let names = |class: &str| {
        query::rows(&format!("SELECT Name FROM {class}")).map(|rows| {
            rows.iter()
                .map(|row| match query::text(row, "Name") {
                    name if name.trim().is_empty() => UNREADABLE_NAME.to_owned(),
                    name => name,
                })
                .collect::<Vec<_>>()
        })
    };
    let graphics = names("Win32_VideoController");
    let networks = names("Win32_NetworkAdapter");
    let processor_rows = query::rows("SELECT Name, NumberOfCores FROM Win32_Processor");
    if let (Err(error), Err(_), Err(_)) = (&graphics, &networks, &processor_rows) {
        return Err(error.clone());
    }
    let (processors, cores) = match processor_rows {
        Ok(rows) => (
            rows.iter()
                .map(|row| match query::text(row, "Name") {
                    name if name.trim().is_empty() => UNREADABLE_NAME.to_owned(),
                    name => name,
                })
                .collect(),
            rows.first().map_or(0, |row| query::number(row, "NumberOfCores")),
        ),
        Err(_) => (Vec::new(), 0),
    };
    Ok(DeviceLists {
        graphics: graphics.unwrap_or_default(),
        networks: networks.unwrap_or_default(),
        processors,
        cores,
    })
}

/// Reads [`DeviceLists`] of this Mac: the interfaces under their labels, the processor's brand string and its physical
/// cores. The graphics list is empty: the platform's adapter list has the names, and the caller adds them.
///
/// # Errors
/// [`SysInfoError::Os`] when neither an interface nor a processor could be read.
#[cfg(target_os = "macos")]
pub fn device_lists() -> Result<DeviceLists, SysInfoError> {
    let networks = crate::adapters().unwrap_or_default();
    let processors: Vec<String> = crate::mac_sysctl::text(c"machdep.cpu.brand_string")
        .into_iter()
        .filter(|name| !name.trim().is_empty())
        .collect();
    if networks.is_empty() && processors.is_empty() {
        return Err(SysInfoError::Os {
            call: "sysctlbyname",
            message: "neither an interface nor a processor is listed".to_owned(),
        });
    }
    Ok(DeviceLists {
        graphics: Vec::new(),
        networks,
        processors,
        cores: crate::mac_sysctl::number(c"hw.physicalcpu").unwrap_or(0),
    })
}

/// Reads [`DeviceLists`]: this OS has no provider.
///
/// # Errors
/// Always [`SysInfoError::Unsupported`].
#[cfg(not(any(windows, target_os = "macos")))]
pub fn device_lists() -> Result<DeviceLists, SysInfoError> {
    Err(SysInfoError::Unsupported("the device lists"))
}

/// The Bios group of the legacy default: `State` false and empty texts.
#[must_use]
pub fn bios_unavailable() -> Value {
    bios_payload(&BiosInfo::default(), false)
}

/// The Motherboard group of the legacy default: `State` false and empty texts.
#[must_use]
pub fn motherboard_unavailable() -> Value {
    motherboard_payload(&MotherboardInfo::default(), false)
}

#[cfg(windows)]
pub(crate) mod query {
    use std::{collections::HashMap, marker::PhantomData};

    use windows::Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    };
    use wmi::{Variant, WMIConnection};

    use crate::SysInfoError;

    /// One instance of a WMI class: property name to value.
    pub(crate) type Instance = HashMap<String, Variant>;

    fn failed(call: &'static str, error: &wmi::WMIError) -> SysInfoError {
        SysInfoError::Os {
            call,
            message: error.to_string(),
        }
    }

    /// COM on the calling thread for the length of one WMI read. Without it, a thread that never initialised COM runs the read
    /// in the multithreaded apartment of whichever thread holds it at that moment (the wmi crate then skips its own
    /// initialisation), and the read's COM objects die with that apartment when that thread calls `CoUninitialize` (an
    /// audio or media worker that ends, a per-call COM helper): an access violation or a hang in the middle of the read. A
    /// thread that is a single-threaded apartment already keeps its apartment, which lives as long as the thread.
    struct Apartment {
        /// Whether this read initialised COM and so has to pair it with `CoUninitialize`.
        owned: bool,
        /// `CoUninitialize` has to run on the thread that entered, so the guard never leaves it.
        _thread: PhantomData<*const ()>,
    }

    impl Apartment {
        fn enter() -> Result<Self, SysInfoError> {
            // SAFETY: no pointer is passed; a success (S_OK or S_FALSE) is paired with the CoUninitialize in Drop, which runs
            // on this thread because the guard is not Send.
            let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let owned = if result.is_ok() {
                true
            } else if result == RPC_E_CHANGED_MODE {
                false
            } else {
                return Err(SysInfoError::Os {
                    call: "CoInitializeEx",
                    message: windows::core::Error::from(result).to_string(),
                });
            };
            Ok(Self {
                owned,
                _thread: PhantomData,
            })
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            if self.owned {
                // SAFETY: pairs the successful CoInitializeEx of `enter` on this thread; `rows` declares the guard first, so
                // the connection and every COM object of the read are released before it.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Every instance `query` gives. The connection lives only for this call, inside COM entered on the calling thread:
    /// WMI connections belong to the thread that made them, and the data is read once, so nothing is kept open. A row
    /// deserialised into [`Variant`] holds plain values only, so nothing of the read outlives its apartment.
    pub(crate) fn rows(query: &str) -> Result<Vec<Instance>, SysInfoError> {
        // Declared first so it is dropped last.
        let _apartment = Apartment::enter()?;
        let connection = WMIConnection::new().map_err(|error| failed("WMI connect", &error))?;
        connection.raw_query(query).map_err(|error| failed("WMI query", &error))
    }

    /// The first instance of `class` with the listed properties (see [`rows`]).
    pub(crate) fn first_instance(class: &'static str, properties: &str) -> Result<Instance, SysInfoError> {
        let mut rows = rows(&format!("SELECT {properties} FROM {class}"))?;
        if rows.is_empty() {
            return Err(SysInfoError::Os {
                call: "WMI query",
                message: format!("{class} has no instance"),
            });
        }
        Ok(rows.swap_remove(0))
    }

    /// A text property, empty when WMI gives none.
    pub(crate) fn text(instance: &Instance, key: &str) -> String {
        match instance.get(key) {
            Some(Variant::String(text)) => text.clone(),
            _ => String::new(),
        }
    }

    /// A whole-number property, 0 when WMI gives none.
    pub(crate) fn number(instance: &Instance, key: &str) -> u64 {
        match instance.get(key) {
            Some(Variant::UI1(value)) => u64::from(*value),
            Some(Variant::UI2(value)) => u64::from(*value),
            Some(Variant::UI4(value)) => u64::from(*value),
            Some(Variant::UI8(value)) => *value,
            Some(Variant::I1(value)) => u64::try_from(*value).unwrap_or(0),
            Some(Variant::I2(value)) => u64::try_from(*value).unwrap_or(0),
            Some(Variant::I4(value)) => u64::try_from(*value).unwrap_or(0),
            Some(Variant::I8(value)) => u64::try_from(*value).unwrap_or(0),
            _ => 0,
        }
    }
}

/// The name and the core and thread counts of the first processor.
#[cfg(windows)]
pub(crate) fn processor_info() -> Result<ProcessorInfo, SysInfoError> {
    let row = query::first_instance("Win32_Processor", "Name, NumberOfCores, NumberOfLogicalProcessors")?;
    Ok(ProcessorInfo {
        name: query::text(&row, "Name"),
        cores: query::number(&row, "NumberOfCores"),
        threads: query::number(&row, "NumberOfLogicalProcessors"),
    })
}

#[cfg(windows)]
fn read_bios() -> Result<BiosInfo, SysInfoError> {
    let row = query::first_instance(
        "Win32_BIOS",
        "Name, Caption, Version, Description, ReleaseDate, Manufacturer, SerialNumber, CurrentLanguage",
    )?;
    Ok(BiosInfo {
        name: query::text(&row, "Name"),
        caption: query::text(&row, "Caption"),
        version: query::text(&row, "Version"),
        description: query::text(&row, "Description"),
        release_date: query::text(&row, "ReleaseDate"),
        manufacturer: query::text(&row, "Manufacturer"),
        serial_number: query::text(&row, "SerialNumber"),
        current_language: query::text(&row, "CurrentLanguage"),
    })
}

#[cfg(target_os = "macos")]
fn read_bios() -> Result<BiosInfo, SysInfoError> {
    Ok(crate::mac_registry::firmware()?.bios())
}

#[cfg(target_os = "macos")]
fn read_motherboard() -> Result<MotherboardInfo, SysInfoError> {
    Ok(crate::mac_registry::firmware()?.board())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read_bios() -> Result<BiosInfo, SysInfoError> {
    Err(SysInfoError::Unsupported("the BIOS data"))
}

#[cfg(windows)]
fn read_motherboard() -> Result<MotherboardInfo, SysInfoError> {
    let row = query::first_instance("Win32_BaseBoard", "Product, Version, Manufacturer")?;
    Ok(MotherboardInfo {
        product: query::text(&row, "Product"),
        version: query::text(&row, "Version"),
        manufacturer: query::text(&row, "Manufacturer"),
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read_motherboard() -> Result<MotherboardInfo, SysInfoError> {
    Err(SysInfoError::Unsupported("the motherboard data"))
}

/// The Bios group, read from WMI or the IOKit registry now. The caller keeps the result: the data does not change while
/// the service runs.
///
/// # Errors
/// [`SysInfoError::Os`] when WMI is unavailable or has no BIOS instance, or the Mac lists no platform expert device,
/// [`SysInfoError::Unsupported`] on an OS without a provider.
pub fn bios_snapshot() -> Result<Value, SysInfoError> {
    Ok(bios_payload(&read_bios()?, true))
}

/// The Motherboard group, read from WMI or the IOKit registry now. The caller keeps the result.
///
/// # Errors
/// [`SysInfoError::Os`] when WMI is unavailable or has no base board instance, or the Mac lists no platform expert
/// device, [`SysInfoError::Unsupported`] on an OS without a provider.
pub fn motherboard_snapshot() -> Result<Value, SysInfoError> {
    Ok(motherboard_payload(&read_motherboard()?, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_motherboard_name_joins_the_manufacturer_and_the_product() {
        let info = MotherboardInfo {
            product: "B550M".to_owned(),
            version: "Rev 1.0".to_owned(),
            manufacturer: "ASUSTeK".to_owned(),
        };

        let value = motherboard_payload(&info, true);

        assert_eq!(value["Name"], "ASUSTeK B550M");
        assert_eq!(value["State"], true);
    }

    #[test]
    fn apple_silicon_and_intel_firmware_fill_the_same_fields() {
        // Invented entries in the forms the hosted Macs showed (probe run 51989344290).
        let apple_silicon = MacFirmware {
            manufacturer: "Apple Inc.".to_owned(),
            serial_number: "EXAMPLE00001".to_owned(),
            model: "Mac0,0".to_owned(),
            system_firmware_version: "mBoot-1.2.3".to_owned(),
            ..MacFirmware::default()
        };
        let intel = MacFirmware {
            manufacturer: "Apple Inc.".to_owned(),
            board_version: "1.0".to_owned(),
            serial_number: "EXAMPLE00002".to_owned(),
            model: "Macmini0,0".to_owned(),
            rom_vendor: "Example Vendor".to_owned(),
            rom_version: "1.2.3".to_owned(),
            rom_release_date: "01/31/2017".to_owned(),
            ..MacFirmware::default()
        };
        let bios = |firmware: &str, release_date: &str, manufacturer: &str, serial_number: &str| BiosInfo {
            name: firmware.to_owned(),
            caption: firmware.to_owned(),
            version: firmware.to_owned(),
            description: firmware.to_owned(),
            release_date: release_date.to_owned(),
            manufacturer: manufacturer.to_owned(),
            serial_number: serial_number.to_owned(),
            current_language: String::new(),
        };
        let board = |product: &str, version: &str| MotherboardInfo {
            product: product.to_owned(),
            version: version.to_owned(),
            manufacturer: "Apple Inc.".to_owned(),
        };

        assert_eq!(
            apple_silicon.bios(),
            bios("mBoot-1.2.3", "", "Apple Inc.", "EXAMPLE00001")
        );
        assert_eq!(apple_silicon.board(), board("Mac0,0", ""));
        assert_eq!(
            intel.bios(),
            bios("1.2.3", "20170131000000.000000+000", "Example Vendor", "EXAMPLE00002")
        );
        assert_eq!(intel.board(), board("Macmini0,0", "1.0"));
        assert_eq!(MacFirmware::default().bios(), BiosInfo::default());

        let release = |date: &str| {
            MacFirmware {
                rom_release_date: date.to_owned(),
                ..MacFirmware::default()
            }
            .bios()
            .release_date
        };
        assert_eq!(release("20170131"), "20170131000000.000000+000");
        for date in [
            "",
            "2017",
            "31/01/2017",
            "01/32/2017",
            "01/31/17",
            "1/1/2017",
            "01/31/2017/1",
            "Sun Oct 11 23:37:33 PDT 2026",
        ] {
            assert_eq!(release(date), "", "{date:?}");
        }
    }

    /// Only the shape is checked: the names belong to the person's computer and are never written down.
    #[test]
    fn device_lists_name_every_controller_and_the_first_processor_cores() {
        #[cfg(windows)]
        {
            let lists = device_lists().expect("WMI answers");

            assert!(!lists.graphics.is_empty(), "a computer has a video controller");
            assert!(!lists.networks.is_empty(), "a computer has a network adapter");
            assert!(!lists.processors.is_empty(), "a computer has a processor");
            assert!(lists.cores > 0, "the first processor has cores");
            for name in lists.graphics.iter().chain(&lists.networks).chain(&lists.processors) {
                assert!(!name.trim().is_empty(), "an unreadable name is Default, never empty");
            }
        }
        #[cfg(target_os = "macos")]
        {
            let lists = device_lists().expect("the Mac has a processor");

            assert!(
                lists.graphics.is_empty(),
                "the telemetry takes the adapters of the platform"
            );
            assert!(!lists.networks.is_empty(), "a Mac has a configured interface");
            assert!(!lists.processors.is_empty(), "a Mac has a processor");
            assert!(lists.cores > 0, "the processor has cores");
            for name in lists.networks.iter().chain(&lists.processors) {
                assert!(!name.trim().is_empty(), "a name is never empty");
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        assert_eq!(device_lists(), Err(SysInfoError::Unsupported("the device lists")));
    }

    #[test]
    fn the_unavailable_groups_have_state_false_and_empty_texts() {
        let bios = bios_unavailable();
        let board = motherboard_unavailable();

        assert_eq!(bios["State"], false);
        assert_eq!(bios["SerialNumber"], "");
        assert_eq!(board["State"], false);
        assert_eq!(board["Name"], "", "no manufacturer or product to join");
    }

    /// A WMI read keeps its own apartment: another thread that enters and leaves the multithreaded apartment while the read
    /// runs (the audio and media workers, a per-call platform helper) cannot take the read's COM objects away with it.
    #[cfg(windows)]
    #[test]
    fn a_wmi_read_survives_another_thread_leaving_the_multithreaded_apartment() {
        use std::{
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
                mpsc,
            },
            thread,
            time::Duration,
        };

        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

        let stop = Arc::new(AtomicBool::new(false));
        let (entered, first_entry) = mpsc::channel();
        let churn = {
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    // SAFETY: no pointer is passed; the success is paired with the CoUninitialize below, on this thread.
                    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
                        .ok()
                        .expect("the multithreaded apartment can be entered");
                    let _ = entered.send(());
                    thread::sleep(Duration::from_millis(2));
                    // SAFETY: pairs the CoInitializeEx above on this thread, which made no COM object in between.
                    unsafe { CoUninitialize() };
                }
            })
        };
        first_entry.recv().expect("the other thread entered the apartment");

        for _ in 0..20 {
            let row = query::first_instance("Win32_OperatingSystem", "Caption").expect("WMI answers");
            assert!(!query::text(&row, "Caption").is_empty());
        }

        stop.store(true, Ordering::Relaxed);
        churn.join().expect("the other thread ends");
    }
}

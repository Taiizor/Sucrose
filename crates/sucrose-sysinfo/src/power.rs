//! The power state: the battery, the charger and battery saver. On Windows they come from `GetSystemPowerStatus`, plus
//! the `EnergySaverState` registry value, which follows the Windows 11 Energy Saver; on macOS from IOKit's power sources,
//! with Low Power Mode as the battery saver (D-19). The performance rules (PERF-08) read them through [`power_status`]
//! and [`energy_saver_state`] while a battery rule is armed, and the Battery group of the web data API (WAPI-03) is built
//! from them: on Windows with `Win32_Battery` and the active power plan, on macOS from the power sources.

use serde_json::{Value, json};

use crate::{SysInfoError, float};

#[cfg(any(target_os = "macos", test))]
mod mac;

/// The battery flag bit that says the PC has no system battery.
const NO_SYSTEM_BATTERY: u8 = 128;
/// The power schemes Windows ships, as the legacy `Skylark.Wing` constants name them.
const PLAN_BALANCED: u128 = 0x381b4222_f694_41f0_9685_ff5bb260df2e;
const PLAN_POWER_SAVER: u128 = 0xa1841308_3541_4fab_bc81_f71556f20b4a;
const PLAN_HIGH_PERFORMANCE: u128 = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;
const PLAN_ULTIMATE_PERFORMANCE: u128 = 0xe9a42b02_d5df_448d_aa00_03f14749eb61;

/// The names of the battery flag bits and values, in ascending order (the legacy `BatteryChargeStatus`).
const FLAG_NAMES: [(u8, &str); 6] = [
    (1, "High"),
    (2, "Low"),
    (4, "Critical"),
    (8, "Charging"),
    (NO_SYSTEM_BATTERY, "NoSystemBattery"),
    (UNKNOWN, "Unknown"),
];

/// The battery flag, the charge and the line status the API gives when it does not know.
const UNKNOWN: u8 = 255;
/// `ACLineStatus` when the charger is plugged in.
const AC_ONLINE: u8 = 1;
/// The `EnergySaverState` value while the energy saver is on (2 is off).
const ENERGY_SAVER_ON: u32 = 1;

/// What the OS reported, in the fields of Windows' `SYSTEM_POWER_STATUS`; macOS fills the same fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerStatus {
    /// `ACLineStatus`: 0 offline, 1 online, 255 unknown.
    pub ac_line: u8,
    /// `BatteryFlag`: the charge class bits (1 high, 2 low, 4 critical, 8 charging), 128 no system battery, 255 unknown.
    pub flag: u8,
    /// `BatteryLifePercent`: 0 to 100, or 255 when unknown.
    pub percent: u8,
    /// `SystemStatusFlag` was 1: battery saver is on. The Windows 11 Energy Saver leaves the flag at 0 (seen on build
    /// 26300), so the Battery saver rule asks [`PowerStatus::saving_energy`].
    pub saver_on: bool,
    /// The seconds of battery left, -1 when unknown.
    pub life_time_s: i32,
    /// The seconds of battery life at full charge, -1 when unknown.
    pub full_life_time_s: i32,
}

impl PowerStatus {
    /// Builds the status from the raw fields of `SYSTEM_POWER_STATUS`.
    #[must_use]
    pub fn from_raw(
        ac_line: u8,
        flag: u8,
        percent: u8,
        system_status_flag: u8,
        life_time: u32,
        full_life_time: u32,
    ) -> Self {
        Self {
            ac_line,
            flag,
            percent,
            saver_on: system_status_flag == 1,
            life_time_s: life_time as i32,
            full_life_time_s: full_life_time as i32,
        }
    }

    /// Whether the PC has a battery: the flag says neither "no system battery" nor "unknown".
    #[must_use]
    pub fn present(&self) -> bool {
        self.flag != UNKNOWN && self.flag & NO_SYSTEM_BATTERY == 0
    }

    /// Whether the charger is plugged in (the line status is Online).
    #[must_use]
    pub fn on_ac(&self) -> bool {
        self.ac_line == AC_ONLINE
    }

    /// The charge in percent, `None` when the OS does not know it.
    #[must_use]
    pub fn charge_percent(&self) -> Option<u8> {
        (self.percent <= 100).then_some(self.percent)
    }

    /// Whether Windows saves energy now, as the Battery saver rule sees it: this status says battery saver is on, or
    /// `energy_saver` (the `EnergySaverState` registry value of [`energy_saver_state`]) is 1. The Windows 11 Energy
    /// Saver sets only the registry value, and the legacy rule read nothing else.
    #[must_use]
    pub fn saving_energy(&self, energy_saver: Option<u32>) -> bool {
        self.saver_on || energy_saver == Some(ENERGY_SAVER_ON)
    }
}

/// Reads the power state now: `GetSystemPowerStatus` on Windows; the internal battery (IOKit's power sources) and Low
/// Power Mode on macOS.
///
/// # Errors
/// [`SysInfoError::Os`] when the OS refuses the call, [`SysInfoError::Unsupported`] on an OS without a provider.
pub fn power_status() -> Result<PowerStatus, SysInfoError> {
    read_status()
}

#[cfg(windows)]
fn read_status() -> Result<PowerStatus, SysInfoError> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut raw = SYSTEM_POWER_STATUS::default();
    // SAFETY: `raw` is a valid, exclusively borrowed SYSTEM_POWER_STATUS, the only thing the call needs.
    unsafe { GetSystemPowerStatus(&mut raw) }.map_err(|error| SysInfoError::Os {
        call: "GetSystemPowerStatus",
        message: error.to_string(),
    })?;
    Ok(PowerStatus::from_raw(
        raw.ACLineStatus,
        raw.BatteryFlag,
        raw.BatteryLifePercent,
        raw.SystemStatusFlag,
        raw.BatteryLifeTime,
        raw.BatteryFullLifeTime,
    ))
}

#[cfg(target_os = "macos")]
fn read_status() -> Result<PowerStatus, SysInfoError> {
    mac::read_status()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read_status() -> Result<PowerStatus, SysInfoError> {
    Err(SysInfoError::Unsupported("the power status"))
}

/// The fields of the first `Win32_Battery` that the Battery group carries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatteryRow {
    /// `Name`.
    pub name: String,
    /// `Status`.
    pub status: String,
    /// `Chemistry`, the WMI code of the battery chemistry.
    pub chemistry: i64,
    /// `DesignVoltage` in millivolts.
    pub design_voltage: i64,
    /// `EstimatedRunTime` in minutes.
    pub estimated_run_time: i64,
    /// `Description`.
    pub description: String,
    /// `EstimatedChargeRemaining` in percent.
    pub estimated_charge_remaining: i64,
}

/// The kind of the active power plan, as the legacy `PowerPlanType` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerPlan {
    /// Any plan that is not one of the four Windows ones.
    #[default]
    Custom,
    /// The Balanced plan.
    Balanced,
    /// The Power saver plan.
    PowerSaver,
    /// The High performance plan.
    HighPerformance,
    /// The Ultimate performance plan.
    UltimatePerformance,
}

impl PowerPlan {
    /// The plan of a power scheme GUID (given as its 128-bit value, in the order of its text form).
    #[must_use]
    pub fn from_guid(guid: u128) -> Self {
        match guid {
            PLAN_BALANCED => Self::Balanced,
            PLAN_POWER_SAVER => Self::PowerSaver,
            PLAN_HIGH_PERFORMANCE => Self::HighPerformance,
            PLAN_ULTIMATE_PERFORMANCE => Self::UltimatePerformance,
            _ => Self::Custom,
        }
    }

    /// The name the legacy payload writes (the `PowerPlanType` enum name).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Custom => "Custom",
            Self::Balanced => "Balanced",
            Self::PowerSaver => "PowerSaver",
            Self::HighPerformance => "HighPerformance",
            Self::UltimatePerformance => "UltimatePerformance",
        }
    }
}

/// What the Battery group is built from. A source that could not be read stays at the legacy default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PowerSources {
    /// The first `Win32_Battery` instance, `None` when there is none (a desktop PC).
    pub row: Option<BatteryRow>,
    /// `GetSystemPowerStatus`, `None` when it could not be read.
    pub status: Option<PowerStatus>,
    /// The active power plan.
    pub plan: PowerPlan,
    /// The `EnergySaverState` registry value, `None` when it is missing.
    pub energy_saver: Option<u32>,
}

/// The name of a flag value of the Skylark `BatteryFlag` enum, which has no `Flags` attribute: a combination prints as its
/// number.
fn battery_flag_text(flag: u8) -> String {
    FLAG_NAMES
        .iter()
        .find(|(value, _)| *value == flag)
        .map_or_else(|| flag.to_string(), |(_, name)| (*name).to_owned())
}

/// The text of a flag value of the .NET `BatteryChargeStatus` enum, which does have `Flags`: the names of the set bits
/// joined by a comma, or the number when a bit has no name (or none is set).
fn charge_status_text(flag: u8) -> String {
    if let Some((_, name)) = FLAG_NAMES.iter().find(|(value, _)| *value == flag) {
        return (*name).to_owned();
    }
    let mut left = flag;
    let mut names = Vec::new();
    for (value, name) in FLAG_NAMES.iter().rev() {
        if left & value == *value {
            names.push(*name);
            left &= !value;
        }
    }
    if flag == 0 || left != 0 {
        return flag.to_string();
    }
    names.reverse();
    names.join(", ")
}

/// The text of a line status (the .NET `PowerLineStatus` and the Skylark `ACLineStatus`).
fn line_text(status: u8) -> String {
    match status {
        0 => "Offline".to_owned(),
        AC_ONLINE => "Online".to_owned(),
        UNKNOWN => "Unknown".to_owned(),
        other => other.to_string(),
    }
}

/// The text of the energy saver registry value as the legacy code maps it: 1 is On, 2 is Off, anything else Disabled.
fn energy_saver_text(value: Option<u32>) -> &'static str {
    match value {
        Some(ENERGY_SAVER_ON) => "On",
        Some(2) => "Off",
        _ => "Disabled",
    }
}

/// The Battery group of the legacy default, which a page sees while the power state cannot be read.
#[must_use]
pub fn battery_unavailable() -> Value {
    battery_snapshot(&PowerSources::default())
}

/// The legacy Battery object of `sources`: the 22 keys in the order of `Data.cs`. The `Win32_Battery` fields keep their
/// legacy default (`State` false) without an instance; the fields of a power status that could not be read keep the
/// default of the legacy struct.
#[must_use]
pub fn battery_snapshot(sources: &PowerSources) -> Value {
    let state = sources.row.is_some();
    let row = sources.row.clone().unwrap_or_default();
    let status = sources.status;
    let text = |read: fn(&PowerStatus) -> String, unread: &str| status.as_ref().map_or_else(|| unread.to_owned(), read);
    let number = |read: fn(&PowerStatus) -> i64| status.as_ref().map_or(0, read);
    let saver_on = status.is_some_and(|status| status.saver_on);
    let life_percent = status.map_or(0.0, |status| (f32::from(status.percent) / 100.0).min(1.0));
    json!({
        "Name": row.name,
        "State": state,
        "Status": row.status,
        "Chemistry": row.chemistry,
        "SavingMode": saver_on,
        "BatteryFlag": text(|status| battery_flag_text(status.flag), ""),
        "Description": row.description,
        "LifePercent": float(life_percent),
        "SaverStatus": text(|status| (if status.saver_on { "On" } else { "Off" }).to_owned(), ""),
        "FullLifetime": number(|status| i64::from(status.full_life_time_s)),
        "ACPowerStatus": text(|status| line_text(status.ac_line), ""),
        "DesignVoltage": row.design_voltage,
        "LifeRemaining": number(|status| i64::from(status.life_time_s)),
        "ChargeStatus": text(|status| charge_status_text(status.flag), "Unknown"),
        "BatteryLifeTime": number(|status| i64::from(status.life_time_s)),
        "PowerPlanType": sources.plan.name(),
        "EstimatedRunTime": row.estimated_run_time,
        "EnergySaverType": energy_saver_text(sources.energy_saver),
        "PowerLineStatus": text(|status| line_text(status.ac_line), "Unknown"),
        "BatteryLifePercent": number(|status| i64::from(status.percent)),
        "BatteryFullLifeTime": number(|status| i64::from(status.full_life_time_s)),
        "EstimatedChargeRemaining": row.estimated_charge_remaining
    })
}

/// Reads the sources of the Battery group now. On Windows: `Win32_Battery` through WMI, `GetSystemPowerStatus`, the
/// active power scheme and the `EnergySaverState` registry value; a source that cannot be read stays at its legacy
/// default. On macOS: the internal battery of IOKit's power sources and Low Power Mode.
///
/// # Errors
/// [`SysInfoError::Os`] when macOS gives no power source information, [`SysInfoError::Unsupported`] on an OS without a
/// provider.
pub fn read_power_sources() -> Result<PowerSources, SysInfoError> {
    read_sources()
}

#[cfg(windows)]
fn read_sources() -> Result<PowerSources, SysInfoError> {
    use crate::wmi_info::query;

    let row = query::first_instance(
        "Win32_Battery",
        "Chemistry, Name, Status, DesignVoltage, EstimatedRunTime, Description, EstimatedChargeRemaining",
    )
    .ok()
    .map(|row| BatteryRow {
        name: query::text(&row, "Name"),
        status: query::text(&row, "Status"),
        chemistry: whole(query::number(&row, "Chemistry")),
        design_voltage: whole(query::number(&row, "DesignVoltage")),
        estimated_run_time: whole(query::number(&row, "EstimatedRunTime")),
        description: query::text(&row, "Description"),
        estimated_charge_remaining: whole(query::number(&row, "EstimatedChargeRemaining")),
    });
    Ok(PowerSources {
        row,
        status: read_status().ok(),
        plan: active_plan(),
        energy_saver: energy_saver_state(),
    })
}

#[cfg(target_os = "macos")]
fn read_sources() -> Result<PowerSources, SysInfoError> {
    mac::read_sources()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read_sources() -> Result<PowerSources, SysInfoError> {
    Err(SysInfoError::Unsupported("the battery data"))
}

#[cfg(windows)]
fn whole(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// The kind of the active power scheme; a scheme that cannot be asked for is Custom, the legacy default.
#[cfg(windows)]
fn active_plan() -> PowerPlan {
    use windows::{
        Win32::{
            Foundation::{HLOCAL, LocalFree},
            System::Power::PowerGetActiveScheme,
        },
        core::GUID,
    };

    let mut scheme: *mut GUID = std::ptr::null_mut();
    // SAFETY: `scheme` is a valid out pointer; a null root key means the current user's power key.
    let error = unsafe { PowerGetActiveScheme(None, &mut scheme) };
    if error.0 != 0 || scheme.is_null() {
        return PowerPlan::Custom;
    }
    // SAFETY: the call succeeded, so `scheme` points to a GUID the API allocated.
    let guid = unsafe { *scheme }.to_u128();
    // SAFETY: that allocation is owned by the caller and is freed exactly once, here, with LocalFree as documented.
    unsafe { LocalFree(Some(HLOCAL(scheme.cast()))) };
    PowerPlan::from_guid(guid)
}

/// Reads the `EnergySaverState` registry value now: 1 while the energy saver is on, 2 while it is off, `None` when the
/// value is missing or the OS has none.
#[must_use]
pub fn energy_saver_state() -> Option<u32> {
    read_energy_saver()
}

/// The `EnergySaverState` value of the power key, read-only from a fixed path.
#[cfg(windows)]
fn read_energy_saver() -> Option<u32> {
    use windows::{
        Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW},
        core::w,
    };

    let mut data = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `data` and `size` are valid for the call, `size` holds the byte size of `data`, and the key and value
    // names are static NUL-terminated wide strings.
    let error = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SYSTEM\\CurrentControlSet\\Control\\Power"),
            w!("EnergySaverState"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut data).cast()),
            Some(&mut size),
        )
    };
    (error.0 == 0).then_some(data)
}

#[cfg(not(windows))]
fn read_energy_saver() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(ac_line: u8, flag: u8, percent: u8, system_status_flag: u8) -> PowerStatus {
        PowerStatus::from_raw(ac_line, flag, percent, system_status_flag, u32::MAX, 3600)
    }

    #[test]
    fn a_battery_is_present_unless_the_flag_says_none_or_unknown() {
        for flag in [0_u8, 1, 2, 4, 8, 9, 12] {
            assert!(status(0, flag, 50, 0).present(), "flag {flag} has a battery");
        }
        for flag in [NO_SYSTEM_BATTERY, NO_SYSTEM_BATTERY | 1, UNKNOWN] {
            assert!(!status(1, flag, 100, 0).present(), "flag {flag} has none");
        }
    }

    #[test]
    fn only_an_online_line_is_ac_power() {
        assert!(status(1, 1, 90, 0).on_ac());
        assert!(!status(0, 1, 90, 0).on_ac());
        assert!(!status(UNKNOWN, 1, 90, 0).on_ac(), "an unknown line is not the charger");
    }

    #[test]
    fn an_unknown_or_impossible_charge_is_none() {
        assert_eq!(status(0, 1, 0, 0).charge_percent(), Some(0));
        assert_eq!(status(0, 1, 100, 0).charge_percent(), Some(100));
        assert_eq!(status(0, 1, UNKNOWN, 0).charge_percent(), None);
        assert_eq!(status(0, 1, 101, 0).charge_percent(), None);
    }

    #[test]
    fn battery_saver_is_on_only_for_the_system_flag_one() {
        assert!(status(0, 1, 50, 1).saver_on);
        assert!(!status(0, 1, 50, 0).saver_on);
        assert!(!status(0, 1, 50, 2).saver_on);
    }

    #[test]
    fn the_energy_saver_value_one_or_the_battery_saver_flag_means_saving_energy() {
        // Windows 11 build 26300 with the Energy Saver on: the flag stays 0 and only the registry value says 1.
        assert!(
            status(1, 9, 100, 0).saving_energy(Some(1)),
            "the Energy Saver on the charger"
        );
        assert!(
            status(0, 1, 60, 0).saving_energy(Some(1)),
            "the Energy Saver on the battery"
        );
        assert!(
            status(0, 1, 60, 1).saving_energy(Some(2)),
            "battery saver by the flag alone"
        );
        assert!(
            status(0, 1, 60, 1).saving_energy(None),
            "the flag without a registry value"
        );
        for value in [None, Some(0), Some(2), Some(3)] {
            assert!(
                !status(0, 1, 60, 0).saving_energy(value),
                "{value:?} with the flag off is not saving"
            );
        }
        assert!(
            !status(0, 1, 60, 2).saving_energy(Some(2)),
            "flag 2 is not battery saver"
        );
    }

    #[test]
    fn unknown_times_are_minus_one() {
        let status = status(0, 1, 50, 0);
        assert_eq!(status.life_time_s, -1);
        assert_eq!(status.full_life_time_s, 3600);
    }

    const PLAN_BALANCED: u128 = 0x381b4222_f694_41f0_9685_ff5bb260df2e;
    const PLAN_POWER_SAVER: u128 = 0xa1841308_3541_4fab_bc81_f71556f20b4a;
    const PLAN_HIGH_PERFORMANCE: u128 = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;
    const PLAN_ULTIMATE: u128 = 0xe9a42b02_d5df_448d_aa00_03f14749eb61;

    const KEYS: [&str; 22] = [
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

    fn row() -> BatteryRow {
        BatteryRow {
            name: "Internal Battery".to_owned(),
            status: "OK".to_owned(),
            chemistry: 2,
            design_voltage: 11_400,
            estimated_run_time: 90,
            description: "Li-ion".to_owned(),
            estimated_charge_remaining: 18,
        }
    }

    fn keys_of(value: &Value) -> Vec<&str> {
        value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn the_battery_group_has_the_legacy_keys_in_order() {
        assert_eq!(keys_of(&battery_snapshot(&PowerSources::default())), KEYS);
        assert_eq!(keys_of(&battery_unavailable()), KEYS);
    }

    #[test]
    fn a_laptop_on_the_battery_reads_as_the_legacy_code_wrote_it() {
        let sources = PowerSources {
            row: Some(row()),
            status: Some(PowerStatus::from_raw(0, 2, 18, 1, 5400, 14_400)),
            plan: PowerPlan::PowerSaver,
            energy_saver: Some(1),
        };

        let value = battery_snapshot(&sources);

        assert_eq!(value["Name"], "Internal Battery");
        assert_eq!(value["State"], true);
        assert_eq!(value["Status"], "OK");
        assert_eq!(value["Chemistry"], 2);
        assert_eq!(value["SavingMode"], true);
        assert_eq!(value["BatteryFlag"], "Low");
        assert_eq!(value["Description"], "Li-ion");
        assert_eq!(value["LifePercent"].as_f64(), Some(0.18));
        assert_eq!(value["SaverStatus"], "On");
        assert_eq!(value["FullLifetime"], 14_400);
        assert_eq!(value["ACPowerStatus"], "Offline");
        assert_eq!(value["DesignVoltage"], 11_400);
        assert_eq!(value["LifeRemaining"], 5400);
        assert_eq!(value["ChargeStatus"], "Low");
        assert_eq!(value["BatteryLifeTime"], 5400);
        assert_eq!(value["PowerPlanType"], "PowerSaver");
        assert_eq!(value["EstimatedRunTime"], 90);
        assert_eq!(value["EnergySaverType"], "On");
        assert_eq!(value["PowerLineStatus"], "Offline");
        assert_eq!(value["BatteryLifePercent"], 18);
        assert_eq!(value["BatteryFullLifeTime"], 14_400);
        assert_eq!(value["EstimatedChargeRemaining"], 18);
    }

    #[test]
    fn a_charging_laptop_prints_flag_names_and_the_number_of_a_combination() {
        let sources = PowerSources {
            row: Some(row()),
            status: Some(PowerStatus::from_raw(1, 9, 80, 0, u32::MAX, u32::MAX)),
            plan: PowerPlan::Balanced,
            energy_saver: Some(2),
        };

        let value = battery_snapshot(&sources);

        assert_eq!(value["ChargeStatus"], "High, Charging");
        assert_eq!(value["BatteryFlag"], "9", "the Skylark enum has no Flags attribute");
        assert_eq!(value["ACPowerStatus"], "Online");
        assert_eq!(value["PowerLineStatus"], "Online");
        assert_eq!(value["LifePercent"].as_f64(), Some(0.8));
        assert_eq!(value["BatteryLifeTime"], -1, "an unknown time is -1");
        assert_eq!(value["LifeRemaining"], -1);
        assert_eq!(value["BatteryFullLifeTime"], -1);
        assert_eq!(value["SaverStatus"], "Off");
        assert_eq!(value["SavingMode"], false);
        assert_eq!(value["EnergySaverType"], "Off");
        assert_eq!(value["PowerPlanType"], "Balanced");
    }

    #[test]
    fn a_desktop_has_state_false_and_the_legacy_defaults_for_the_wmi_fields() {
        let sources = PowerSources {
            row: None,
            status: Some(PowerStatus::from_raw(1, 128, 255, 0, u32::MAX, u32::MAX)),
            plan: PowerPlan::HighPerformance,
            energy_saver: None,
        };

        let value = battery_snapshot(&sources);

        assert_eq!(value["State"], false);
        assert_eq!(value["Name"], "");
        assert_eq!(value["Status"], "");
        assert_eq!(value["Chemistry"], 0);
        assert_eq!(value["DesignVoltage"], 0);
        assert_eq!(value["EstimatedChargeRemaining"], 0);
        assert_eq!(value["BatteryFlag"], "NoSystemBattery");
        assert_eq!(value["ChargeStatus"], "NoSystemBattery");
        assert_eq!(value["LifePercent"].as_f64(), Some(1.0), "255 percent is capped at 1.0");
        assert_eq!(value["BatteryLifePercent"], 255);
        assert_eq!(value["EnergySaverType"], "Disabled");
        assert_eq!(value["PowerPlanType"], "HighPerformance");
    }

    #[test]
    fn the_unavailable_group_is_the_legacy_struct_default() {
        let value = battery_unavailable();

        assert_eq!(value["State"], false);
        assert_eq!(value["Name"], "");
        assert_eq!(value["BatteryFlag"], "");
        assert_eq!(value["SaverStatus"], "");
        assert_eq!(value["ACPowerStatus"], "");
        assert_eq!(value["ChargeStatus"], "Unknown");
        assert_eq!(value["PowerLineStatus"], "Unknown");
        assert_eq!(value["PowerPlanType"], "Custom");
        assert_eq!(value["EnergySaverType"], "Disabled");
        assert_eq!(value["LifePercent"].as_f64(), Some(0.0));
        assert_eq!(value["BatteryLifePercent"], 0);
        assert_eq!(value["BatteryLifeTime"], 0);
    }

    #[test]
    fn the_four_windows_plans_are_told_apart_from_a_custom_one() {
        assert_eq!(PowerPlan::from_guid(PLAN_BALANCED), PowerPlan::Balanced);
        assert_eq!(PowerPlan::from_guid(PLAN_POWER_SAVER), PowerPlan::PowerSaver);
        assert_eq!(PowerPlan::from_guid(PLAN_HIGH_PERFORMANCE), PowerPlan::HighPerformance);
        assert_eq!(PowerPlan::from_guid(PLAN_ULTIMATE), PowerPlan::UltimatePerformance);
        assert_eq!(PowerPlan::from_guid(0x1234), PowerPlan::Custom);
    }

    #[test]
    fn the_energy_saver_registry_value_maps_one_to_on_two_to_off_else_disabled() {
        let text = |saver| {
            let sources = PowerSources {
                energy_saver: saver,
                ..PowerSources::default()
            };
            battery_snapshot(&sources)["EnergySaverType"].clone()
        };

        assert_eq!(text(Some(1)), "On");
        assert_eq!(text(Some(2)), "Off");
        assert_eq!(text(Some(0)), "Disabled");
        assert_eq!(text(Some(7)), "Disabled");
        assert_eq!(text(None), "Disabled");
    }

    #[test]
    fn the_charge_status_prints_combined_flags_and_an_unknown_bit_as_a_number() {
        let text = |flag| {
            let sources = PowerSources {
                status: Some(PowerStatus::from_raw(0, flag, 50, 0, 0, 0)),
                ..PowerSources::default()
            };
            battery_snapshot(&sources)["ChargeStatus"].clone()
        };

        assert_eq!(text(1), "High");
        assert_eq!(text(12), "Critical, Charging");
        assert_eq!(text(133), "High, Critical, NoSystemBattery");
        assert_eq!(text(255), "Unknown");
        assert_eq!(text(0), "0");
        assert_eq!(text(16), "16", "a bit the enum does not name is printed as the number");
    }
}

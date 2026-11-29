//! The power state: what `GetSystemPowerStatus` says about the battery, the charger and battery saver. The performance rules
//! (PERF-08) read it through [`power_status`] while a battery rule is armed, and the Battery group of the web data API
//! (WAPI-03) is built from it.

use serde_json::{Value, json};

use crate::SysInfoError;

/// The battery flag bit that says the PC has no system battery.
const NO_SYSTEM_BATTERY: u8 = 128;
/// The battery flag, the charge and the line status the API gives when it does not know.
const UNKNOWN: u8 = 255;
/// `ACLineStatus` when the charger is plugged in.
const AC_ONLINE: u8 = 1;

/// What `GetSystemPowerStatus` reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerStatus {
    /// `ACLineStatus`: 0 offline, 1 online, 255 unknown.
    pub ac_line: u8,
    /// `BatteryFlag`: the charge class bits (1 high, 2 low, 4 critical, 8 charging), 128 no system battery, 255 unknown.
    pub flag: u8,
    /// `BatteryLifePercent`: 0 to 100, or 255 when unknown.
    pub percent: u8,
    /// `SystemStatusFlag` was 1: battery saver is on.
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
}

/// Reads the power state now.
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

#[cfg(not(windows))]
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
        let _ = guid;
        Self::Custom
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

/// The Battery group of the legacy default, which a page sees while the power state cannot be read.
#[must_use]
pub fn battery_unavailable() -> Value {
    json!({})
}

/// The legacy Battery object of `sources`: the 22 keys in the order of `Data.cs`.
#[must_use]
pub fn battery_snapshot(sources: &PowerSources) -> Value {
    let _ = sources;
    json!({})
}

/// Reads the sources of the Battery group now.
///
/// # Errors
/// [`SysInfoError::Unsupported`] on an OS without a provider.
pub fn read_power_sources() -> Result<PowerSources, SysInfoError> {
    Err(SysInfoError::Unsupported("the battery data"))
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

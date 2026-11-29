//! The power state: what `GetSystemPowerStatus` says about the battery, the charger and battery saver. The performance rules
//! (PERF-08) read it through [`power_status`] while a battery rule is armed, and the Battery group of the web data API
//! (WAPI-03) is built from it.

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
}

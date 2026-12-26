//! The battery of a Mac through IOKit's power sources and Low Power Mode through `NSProcessInfo` (D-19), put into the
//! same [`PowerStatus`] the Windows reader fills, so that the performance rules work unchanged: Low Power Mode is the
//! battery saver, and a Mac without a battery reads as a PC without one, on AC power.

use super::{AC_ONLINE, BatteryRow, NO_SYSTEM_BATTERY, PowerStatus, UNKNOWN};

#[cfg(target_os = "macos")]
pub(super) use reader::{read_sources, read_status};

/// The battery flag bits of the charge classes, as Windows numbers them.
const HIGH: u8 = 1;
const LOW: u8 = 2;
const CRITICAL: u8 = 4;
/// The battery flag bit that says the battery is charging.
const CHARGING: u8 = 8;

/// What IOKit says about an internal battery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BatterySource {
    /// The name of the power source.
    pub(super) name: String,
    /// The minutes until the battery is empty; -1 while macOS is still working them out.
    pub(super) minutes_left: Option<i64>,
    /// Whether IOKit calls the battery's health good; `None` when it says nothing about it.
    pub(super) health_good: Option<bool>,
    /// The battery is there.
    pub(super) present: bool,
    /// The Mac draws from AC power.
    pub(super) on_ac: bool,
    /// 0 to 100, or 255 when unknown.
    pub(super) percent: u8,
    /// The battery is being charged.
    pub(super) charging: bool,
}

/// The charge in percent of the current and maximum capacity IOKit gives, 255 (unknown) without a usable pair.
fn percent_of(current: Option<i64>, max: Option<i64>) -> u8 {
    match (current, max) {
        (Some(current), Some(max)) if current >= 0 && max > 0 => {
            u8::try_from((current.saturating_mul(100) / max).min(100)).unwrap_or(UNKNOWN)
        }
        _ => UNKNOWN,
    }
}

/// The `Win32_Battery` row of an internal battery.
pub(super) fn row_of(source: &BatterySource) -> BatteryRow {
    let minutes = source.minutes_left.filter(|minutes| !source.on_ac && *minutes >= 0);
    let status = match source.health_good {
        Some(true) => "OK",
        Some(false) => "Degraded",
        None => "",
    };
    BatteryRow {
        name: source.name.clone(),
        status: status.to_owned(),
        // Windows' code for a chemistry that is not known: macOS names none.
        chemistry: 2,
        // macOS gives the present voltage only, and Windows asks for 0 where the design voltage is not supported.
        design_voltage: 0,
        estimated_run_time: minutes.unwrap_or(0),
        description: "Internal Battery".to_owned(),
        estimated_charge_remaining: if source.percent <= 100 {
            i64::from(source.percent)
        } else {
            0
        },
    }
}

/// The status of the internal battery `source` (`None` on a Mac without one) with Low Power Mode on or off.
/// `low_power` goes in as the raw battery saver flag, which by itself makes [`PowerStatus::saver_on`] true. The charge
/// class is the one Windows sets (High above 66 %, Low below 33 %, Critical below 5 %). The time left is IOKit's while
/// the Mac runs on its battery; the life at full charge it does not tell.
pub(super) fn status_of(source: Option<&BatterySource>, low_power: bool) -> PowerStatus {
    let saver = u8::from(low_power);
    match source.filter(|source| source.present) {
        Some(battery) => {
            let class = match battery.percent {
                0..=4 => CRITICAL,
                5..=32 => LOW,
                67..=100 => HIGH,
                _ => 0,
            };
            let charging = if battery.charging { CHARGING } else { 0 };
            let seconds = battery
                .minutes_left
                .filter(|_| !battery.on_ac)
                .and_then(|minutes| u32::try_from(minutes).ok()?.checked_mul(60))
                // The Windows field is read as a signed number.
                .filter(|seconds| i32::try_from(*seconds).is_ok());
            PowerStatus::from_raw(
                u8::from(battery.on_ac),
                class | charging,
                battery.percent,
                saver,
                seconds.unwrap_or(u32::MAX),
                u32::MAX,
            )
        }
        None => PowerStatus::from_raw(AC_ONLINE, NO_SYSTEM_BATTERY, UNKNOWN, saver, u32::MAX, u32::MAX),
    }
}

#[cfg(target_os = "macos")]
mod reader {
    use std::ffi::CStr;

    use objc2::rc::autoreleasepool;
    use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
    use objc2_foundation::NSProcessInfo;
    use objc2_io_kit::{
        IOPSCopyPowerSourcesInfo, IOPSCopyPowerSourcesList, IOPSGetPowerSourceDescription, kIOPSACPowerValue,
        kIOPSBatteryHealthKey, kIOPSCurrentCapacityKey, kIOPSGoodValue, kIOPSInternalBatteryType, kIOPSIsChargingKey,
        kIOPSIsPresentKey, kIOPSMaxCapacityKey, kIOPSNameKey, kIOPSPowerSourceStateKey, kIOPSTimeToEmptyKey,
        kIOPSTypeKey,
    };

    use super::{BatterySource, PowerStatus, percent_of, row_of, status_of};
    use crate::{PowerPlan, PowerSources, SysInfoError};

    /// Reads the internal battery and Low Power Mode now.
    pub(in super::super) fn read_status() -> Result<PowerStatus, SysInfoError> {
        // The signal worker calls this from a thread of its own, which has no autorelease pool.
        autoreleasepool(|_| {
            let battery = internal_battery()?;
            let low_power = NSProcessInfo::processInfo().isLowPowerModeEnabled();
            Ok(status_of(battery.as_ref(), low_power))
        })
    }

    /// The sources of the Battery group now. A Mac without a battery has no row, as a PC without one.
    pub(in super::super) fn read_sources() -> Result<PowerSources, SysInfoError> {
        // The data hub calls this from a thread of its own, which has no autorelease pool.
        autoreleasepool(|_| {
            let battery = internal_battery()?.filter(|battery| battery.present);
            let low_power = NSProcessInfo::processInfo().isLowPowerModeEnabled();
            Ok(PowerSources {
                row: battery.as_ref().map(row_of),
                status: Some(status_of(battery.as_ref(), low_power)),
                // macOS has none of Windows' power plans.
                plan: PowerPlan::Custom,
                // The values Windows' Energy Saver has: 1 on, 2 off.
                energy_saver: Some(if low_power { 1 } else { 2 }),
            })
        })
    }

    /// The first power source of the type InternalBattery, `None` where the Mac lists none.
    fn internal_battery() -> Result<Option<BatterySource>, SysInfoError> {
        let refused = |call| SysInfoError::Os {
            call,
            message: "no power source information".to_owned(),
        };
        let blob = IOPSCopyPowerSourcesInfo().ok_or_else(|| refused("IOPSCopyPowerSourcesInfo"))?;
        // SAFETY: `blob` is what IOPSCopyPowerSourcesInfo returned, which is what the call takes.
        let list =
            unsafe { IOPSCopyPowerSourcesList(Some(&blob)) }.ok_or_else(|| refused("IOPSCopyPowerSourcesList"))?;
        // SAFETY: the list holds CoreFoundation objects, the handles of the power sources.
        let handles = unsafe { list.cast_unchecked::<CFType>() };
        for index in 0..handles.len() {
            let Some(handle) = handles.get(index) else {
                continue;
            };
            // SAFETY: `handle` is one of the handles of the list made from this `blob`, which is alive.
            let Some(description) = (unsafe { IOPSGetPowerSourceDescription(Some(&blob), Some(&handle)) }) else {
                continue;
            };
            // SAFETY: a power source description has CFString keys and CoreFoundation values; each value's type is
            // checked where it is read.
            let description = unsafe { description.cast_unchecked::<CFString, CFType>() };
            if !is_text(description, kIOPSTypeKey, kIOPSInternalBatteryType) {
                continue;
            }
            return Ok(Some(BatterySource {
                name: text(description, kIOPSNameKey).unwrap_or_default(),
                minutes_left: number(description, kIOPSTimeToEmptyKey),
                health_good: text(description, kIOPSBatteryHealthKey)
                    .map(|health| kIOPSGoodValue.to_str().is_ok_and(|good| health == good)),
                present: flag(description, kIOPSIsPresentKey),
                on_ac: is_text(description, kIOPSPowerSourceStateKey, kIOPSACPowerValue),
                percent: percent_of(
                    number(description, kIOPSCurrentCapacityKey),
                    number(description, kIOPSMaxCapacityKey),
                ),
                charging: flag(description, kIOPSIsChargingKey),
            }));
        }
        Ok(None)
    }

    fn entry(description: &CFDictionary<CFString, CFType>, key: &CStr) -> Option<CFRetained<CFType>> {
        description.get(&CFString::from_str(key.to_str().ok()?))
    }

    fn text(description: &CFDictionary<CFString, CFType>, key: &CStr) -> Option<String> {
        entry(description, key)?
            .downcast_ref::<CFString>()
            .map(ToString::to_string)
    }

    fn is_text(description: &CFDictionary<CFString, CFType>, key: &CStr, wanted: &CStr) -> bool {
        text(description, key).is_some_and(|text| wanted.to_str().is_ok_and(|wanted| text == wanted))
    }

    fn flag(description: &CFDictionary<CFString, CFType>, key: &CStr) -> bool {
        entry(description, key).is_some_and(|value| value.downcast_ref::<CFBoolean>().is_some_and(CFBoolean::as_bool))
    }

    fn number(description: &CFDictionary<CFString, CFType>, key: &CStr) -> Option<i64> {
        entry(description, key)?.downcast_ref::<CFNumber>()?.as_i64()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(on_ac: bool, percent: u8, charging: bool) -> BatterySource {
        BatterySource {
            name: "InternalBattery-0".to_owned(),
            minutes_left: None,
            health_good: Some(true),
            present: true,
            on_ac,
            percent,
            charging,
        }
    }

    #[test]
    fn a_mac_on_battery_reads_its_charge_and_no_charger() {
        let status = status_of(Some(&battery(false, percent_of(Some(63), Some(100)), false)), false);
        assert!(status.present());
        assert!(!status.on_ac());
        assert_eq!(status.charge_percent(), Some(63));
        assert!(!status.saver_on);
        assert_eq!((status.flag, status.life_time_s, status.full_life_time_s), (0, -1, -1));

        let charging = status_of(Some(&battery(true, 80, true)), false);
        assert!(charging.present() && charging.on_ac());
        assert_eq!(charging.flag, HIGH | CHARGING);

        // A capacity in other units is scaled; a pair that cannot be used is unknown, never 0 %.
        assert_eq!(percent_of(Some(2500), Some(5000)), 50);
        assert_eq!(percent_of(Some(101), Some(100)), 100);
        for (current, max) in [
            (None, Some(100)),
            (Some(50), None),
            (Some(50), Some(0)),
            (Some(-1), Some(100)),
        ] {
            assert_eq!(percent_of(current, max), UNKNOWN, "{current:?} of {max:?}");
        }
        assert_eq!(
            status_of(Some(&battery(false, UNKNOWN, false)), false).charge_percent(),
            None
        );
    }

    #[test]
    fn the_flags_of_a_mac_battery_follow_the_windows_limits() {
        let flag = |percent: u8, charging: bool| status_of(Some(&battery(charging, percent, charging)), false).flag;
        for (percent, class) in [
            (100, HIGH),
            (67, HIGH),
            (66, 0),
            (33, 0),
            (32, LOW),
            (5, LOW),
            (4, CRITICAL),
            (0, CRITICAL),
            (UNKNOWN, 0),
        ] {
            assert_eq!(flag(percent, false), class, "{percent} %");
            assert_eq!(flag(percent, true), class | CHARGING, "{percent} %, charging");
        }
    }

    #[test]
    fn the_time_left_counts_only_on_battery() {
        let seconds = |on_ac: bool, minutes_left: Option<i64>| {
            let source = BatterySource {
                minutes_left,
                ..battery(on_ac, 50, false)
            };
            status_of(Some(&source), false).life_time_s
        };
        assert_eq!(seconds(false, Some(90)), 5400);
        assert_eq!(seconds(false, Some(0)), 0);
        for minutes in [None, Some(-1), Some(i64::MAX)] {
            assert_eq!(seconds(false, minutes), -1, "{minutes:?}");
        }
        assert_eq!(seconds(true, Some(90)), -1, "a Mac on power has no time left");
    }

    #[test]
    fn the_battery_row_keeps_unknown_what_macos_does_not_tell() {
        let source = BatterySource {
            minutes_left: Some(90),
            ..battery(false, 55, false)
        };
        assert_eq!(
            row_of(&source),
            BatteryRow {
                name: "InternalBattery-0".to_owned(),
                status: "OK".to_owned(),
                chemistry: 2,
                design_voltage: 0,
                estimated_run_time: 90,
                description: "Internal Battery".to_owned(),
                estimated_charge_remaining: 55,
            }
        );
        let status = |health_good| {
            row_of(&BatterySource {
                health_good,
                ..source.clone()
            })
            .status
        };
        assert_eq!(status(Some(false)), "Degraded");
        assert_eq!(status(None), "", "a health IOKit does not tell is not made up");
        for (on_ac, minutes_left) in [(false, None), (false, Some(-1)), (true, Some(90))] {
            let row = row_of(&BatterySource {
                on_ac,
                minutes_left,
                ..source.clone()
            });
            assert_eq!(row.estimated_run_time, 0, "{on_ac} {minutes_left:?}");
        }
        assert_eq!(row_of(&battery(false, UNKNOWN, false)).estimated_charge_remaining, 0);
    }

    #[test]
    fn a_mac_without_a_battery_is_on_ac_power_without_one() {
        let absent = BatterySource {
            present: false,
            ..battery(false, 40, true)
        };
        for source in [None, Some(&absent)] {
            let status = status_of(source, false);
            assert!(!status.present(), "{source:?}");
            assert!(status.on_ac());
            assert_eq!(status.charge_percent(), None);
            assert!(!status.saver_on);
        }
    }

    #[test]
    fn low_power_mode_is_the_battery_saver() {
        // What the signal worker reads: `saving_energy(None)` (macOS has no registry value) and `present()`.
        let source = battery(false, 55, false);
        let on = status_of(Some(&source), true);
        assert!(on.saving_energy(None) && on.present());
        assert!(!status_of(Some(&source), false).saving_energy(None));
        // Without a battery the flag is still carried, and the rule, which needs a battery too, stays off.
        let desktop = status_of(None, true);
        assert!(desktop.saver_on);
        assert!(!desktop.present());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_power_state_of_this_mac_can_be_read() {
        use std::io::Write as _;

        let status = crate::power_status().expect("the power state is read");
        let low_power = objc2_foundation::NSProcessInfo::processInfo().isLowPowerModeEnabled();
        // Straight to the handle: the harness swallows what a passing test prints, and CI has to show it.
        writeln!(
            std::io::stderr(),
            "macos_reads: power state {status:?}, Low Power Mode {low_power}"
        )
        .expect("stderr is writable");
        assert_eq!(status.saver_on, low_power);
    }
}

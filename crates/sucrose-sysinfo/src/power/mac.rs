//! The battery of a Mac through IOKit's power sources and Low Power Mode through `NSProcessInfo` (D-19), put into the
//! same [`PowerStatus`] the Windows reader fills, so that the performance rules work unchanged: Low Power Mode is the
//! battery saver, and a Mac without a battery reads as a PC without one, on AC power.

use super::{AC_ONLINE, NO_SYSTEM_BATTERY, PowerStatus, UNKNOWN};

#[cfg(target_os = "macos")]
pub(super) use reader::read_status;

/// The battery flag bit that says the battery is charging.
const CHARGING: u8 = 8;

/// What IOKit says about an internal battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BatterySource {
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

/// The status of the internal battery `source` (`None` on a Mac without one) with Low Power Mode on or off.
/// `low_power` goes in as the raw battery saver flag, which by itself makes [`PowerStatus::saver_on`] true. IOKit gives
/// no times the Windows fields mean, so both stay unknown.
pub(super) fn status_of(source: Option<&BatterySource>, low_power: bool) -> PowerStatus {
    let saver = u8::from(low_power);
    match source.filter(|source| source.present) {
        Some(battery) => PowerStatus::from_raw(
            u8::from(battery.on_ac),
            if battery.charging { CHARGING } else { 0 },
            battery.percent,
            saver,
            u32::MAX,
            u32::MAX,
        ),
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
        kIOPSCurrentCapacityKey, kIOPSInternalBatteryType, kIOPSIsChargingKey, kIOPSIsPresentKey, kIOPSMaxCapacityKey,
        kIOPSPowerSourceStateKey, kIOPSTypeKey,
    };

    use super::{BatterySource, PowerStatus, percent_of, status_of};
    use crate::SysInfoError;

    /// Reads the internal battery and Low Power Mode now.
    pub(in super::super) fn read_status() -> Result<PowerStatus, SysInfoError> {
        // The signal worker calls this from a thread of its own, which has no autorelease pool.
        autoreleasepool(|_| {
            let battery = internal_battery()?;
            let low_power = NSProcessInfo::processInfo().isLowPowerModeEnabled();
            Ok(status_of(battery.as_ref(), low_power))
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

    fn is_text(description: &CFDictionary<CFString, CFType>, key: &CStr, wanted: &CStr) -> bool {
        entry(description, key).is_some_and(|value| {
            value
                .downcast_ref::<CFString>()
                .is_some_and(|text| wanted.to_str().is_ok_and(|wanted| text.to_string() == wanted))
        })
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
        assert_eq!(charging.flag, CHARGING);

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

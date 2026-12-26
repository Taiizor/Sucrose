//! The Network group on macOS: the interfaces under the names macOS gives them and their 64-bit byte counters. What is
//! decided here is pure and tested on every OS; the calls are in `reader`.

use std::time::Instant;

#[cfg(target_os = "macos")]
pub(super) use reader::{Sampler, counters_of, interfaces};

/// The shortest time a rate is measured over, in seconds, as for the disks: over less, one packet burst that ends in
/// between looks like gigabytes a second.
const SHORTEST_RATE: f64 = 0.1;

/// A network interface macOS has a configuration for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Interface {
    /// Its BSD name (`en0`).
    pub(super) bsd: String,
    /// The name macOS shows for it, in the language of this process (`Wi-Fi`); `None` where it has none.
    pub(super) display: Option<String>,
    /// It carries the default route.
    pub(super) primary: bool,
}

/// What an interface has sent and received since its counters started, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Counters {
    pub(super) sent: u64,
    pub(super) received: u64,
}

/// The reading of an interface's counters that the next rates are measured from, with the index it was read at.
#[derive(Debug, Default)]
pub(super) struct Baseline(Option<(u32, Counters, Instant)>);

impl Interface {
    /// The adapter name the Portal lists and the settings store: `Wi-Fi (en0)`, or the BSD name alone.
    fn label(&self) -> String {
        match &self.display {
            Some(display) => format!("{display} ({})", self.bsd),
            None => self.bsd.clone(),
        }
    }
}

/// The labels of `interfaces`, the one of the default route first and the others in the order macOS lists them.
pub(super) fn labels(mut interfaces: Vec<Interface>) -> Vec<String> {
    interfaces.sort_by_key(|interface| !interface.primary);
    interfaces.iter().map(Interface::label).collect()
}

/// The BSD name of a stored adapter: the text in its last parentheses, else all of it.
pub(super) fn bsd_of(stored: &str) -> &str {
    stored
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once('('))
        .map_or(stored, |(_, bsd)| bsd)
}

/// The label of today of the adapter with the BSD name of `stored`: macOS translates the rest of a label.
pub(super) fn by_bsd(stored: &str, adapters: &[String]) -> Option<String> {
    let wanted = bsd_of(stored);
    adapters.iter().find(|adapter| bsd_of(adapter) == wanted).cloned()
}

/// The bytes per second sent and received between two readings; 0 for a counter that started again, and for a time too
/// short to measure over.
pub(super) fn rates(before: Counters, after: Counters, seconds: f64) -> (f32, f32) {
    if seconds < SHORTEST_RATE {
        return (0.0, 0.0);
    }
    let per_second = |now: u64, then: u64| (now.saturating_sub(then) as f64 / seconds) as f32;
    (
        per_second(after.sent, before.sent),
        per_second(after.received, before.received),
    )
}

impl Baseline {
    /// The rates since the last reading, whose place `read` (the index and counters, `None` for an interface that is
    /// gone), taken at `now`, takes. An interface that was gone or has another index gives 0 once, never a jump; a reading
    /// too soon for a rate leaves the older one in place.
    pub(super) fn next(&mut self, read: Option<(u32, Counters)>, now: Instant) -> (f32, f32) {
        let Some((index, counters)) = read else {
            self.0 = None;
            return (0.0, 0.0);
        };
        if let Some((then_index, then, at)) = self.0
            && then_index == index
        {
            let seconds = now.saturating_duration_since(at).as_secs_f64();
            if seconds < SHORTEST_RATE {
                return (0.0, 0.0);
            }
            self.0 = Some((index, counters, now));
            return rates(then, counters, seconds);
        }
        self.0 = Some((index, counters, now));
        (0.0, 0.0)
    }
}

#[cfg(target_os = "macos")]
mod reader {
    use std::{
        ffi::{CStr, CString, c_int},
        time::Instant,
    };

    use objc2_core_foundation::{CFDictionary, CFString, CFType};
    use objc2_system_configuration::{SCDynamicStore, SCNetworkInterface};

    use super::{Baseline, Counters, Interface, bsd_of};
    use crate::{SysInfoError, mac_sysctl};

    /// The key of the dynamic store that says which interface carries the IPv4 default route.
    const IPV4_STATE: &str = "State:/Network/Global/IPv4";

    /// The BSD name of the interface of the default route; `None` without a network.
    fn primary() -> Option<String> {
        // No session of our own: the store takes none for a single read (`SCDynamicStoreCopyValue` with NULL).
        let value = SCDynamicStore::value(None, &CFString::from_str(IPV4_STATE))?;
        let state = value.downcast::<CFDictionary>().ok()?;
        // SAFETY: a dictionary of the dynamic store has CFString keys and CoreFoundation values; the type of the value
        // is checked before it is used.
        let state = unsafe { state.cast_unchecked::<CFString, CFType>() };
        state
            .get(&CFString::from_str("PrimaryInterface"))?
            .downcast_ref::<CFString>()
            .map(ToString::to_string)
    }

    /// The interfaces macOS has a configuration for: the hardware ones, without the loopback and the tunnels. Their
    /// addresses are never asked for.
    pub(in crate::network) fn interfaces() -> Vec<Interface> {
        let primary = primary();
        let all = SCNetworkInterface::all();
        // SAFETY: `SCNetworkInterfaceCopyAll` answers with an array of `SCNetworkInterface` objects only.
        let all = unsafe { all.cast_unchecked::<SCNetworkInterface>() };
        all.iter()
            .filter_map(|interface| {
                let bsd = interface.bsd_name()?.to_string();
                Some(Interface {
                    primary: primary.as_deref() == Some(bsd.as_str()),
                    display: interface
                        .localized_display_name()
                        .map(|name| name.to_string())
                        .filter(|name| !name.is_empty()),
                    bsd,
                })
            })
            .collect()
    }

    /// The index of the interface named `name`; `None` when there is none.
    fn index_of(name: &CStr) -> Option<u32> {
        // SAFETY: `name` is NUL-terminated.
        let index = unsafe { libc::if_nametoindex(name.as_ptr()) };
        (index != 0).then_some(index)
    }

    /// The 64-bit counters of the interface at `index`, when its name still is `name`. They come from the interface's
    /// own table (`IFMIB_IFDATA`): the list of `NET_RT_IFLIST2` is cut to 32 bits and rounded to 1 KiB for a program that
    /// is not Apple's.
    fn counters(index: u32, name: &CStr) -> Option<Counters> {
        let mib = [
            libc::CTL_NET,
            libc::PF_LINK,
            libc::NETLINK_GENERIC,
            libc::IFMIB_IFDATA,
            c_int::try_from(index).ok()?,
            libc::IFDATA_GENERAL,
        ];
        // SAFETY: an `ifmibdata` holds integers and an array of characters, of which every bit pattern is a value.
        let data = unsafe { mac_sysctl::value::<libc::ifmibdata>(&mib) }?;
        let listed = data.ifmd_name.iter().map(|byte| byte.cast_unsigned());
        if !listed.take_while(|byte| *byte != 0).eq(name.to_bytes().iter().copied()) {
            return None;
        }
        // A copy, because the structure is packed.
        let statistics = data.ifmd_data;
        Some(Counters {
            sent: statistics.ifi_obytes,
            received: statistics.ifi_ibytes,
        })
    }

    /// The counters of the adapter labelled `adapter`, sent and received.
    pub(in crate::network) fn counters_of(adapter: &str) -> Option<(u64, u64)> {
        let name = CString::new(bsd_of(adapter)).ok()?;
        counters(index_of(&name)?, &name).map(|counters| (counters.sent, counters.received))
    }

    /// Reads the throughput of one interface, found by its BSD name.
    pub(in crate::network) struct Sampler {
        name: CString,
        index: u32,
        baseline: Baseline,
    }

    impl Sampler {
        /// Finds the interface of the label `adapter` and takes the first reading, which the first rates start from.
        pub(in crate::network) fn open(adapter: &str) -> Result<Self, SysInfoError> {
            let unknown = || SysInfoError::Os {
                call: "if_nametoindex",
                message: "no interface of that name".to_owned(),
            };
            let name = CString::new(bsd_of(adapter)).map_err(|_| unknown())?;
            let index = index_of(&name).ok_or_else(unknown)?;
            let mut sampler = Self {
                name,
                index,
                baseline: Baseline::default(),
            };
            sampler.read();
            Ok(sampler)
        }

        /// The bytes per second sent and received since the reading before; 0 and 0 for an interface that is gone. An
        /// interface that came back may have another index, so the name is looked up again.
        pub(in crate::network) fn read(&mut self) -> (f32, f32) {
            let mut read = counters(self.index, &self.name);
            if read.is_none()
                && let Some(index) = index_of(&self.name)
            {
                self.index = index;
                read = counters(index, &self.name);
            }
            self.baseline
                .next(read.map(|counters| (self.index, counters)), Instant::now())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Baseline, Counters, Interface, bsd_of, by_bsd, labels, rates};
    use crate::resolve_network_adapter;

    fn interface(bsd: &str, display: Option<&str>, primary: bool) -> Interface {
        Interface {
            bsd: bsd.to_owned(),
            display: display.map(str::to_owned),
            primary,
        }
    }

    #[test]
    fn an_interface_is_named_by_macos_and_its_bsd_name() {
        assert_eq!(interface("en0", Some("Wi-Fi"), false).label(), "Wi-Fi (en0)");
        assert_eq!(interface("en0", None, false).label(), "en0");
    }

    #[test]
    fn the_interface_of_the_default_route_comes_first() {
        let listed = labels(vec![
            interface("en5", Some("USB LAN"), false),
            interface("en0", Some("Wi-Fi"), true),
            interface("bridge0", Some("Thunderbolt Bridge"), false),
        ]);
        assert_eq!(listed, ["Wi-Fi (en0)", "USB LAN (en5)", "Thunderbolt Bridge (bridge0)"]);
    }

    #[test]
    fn the_stored_adapter_is_found_by_its_bsd_name_in_any_language() {
        let adapters = ["Wi-Fi (en0)".to_owned(), "Ethernet Adapter (en4) (en4)".to_owned()];
        assert_eq!(by_bsd("WLAN (en0)", &adapters), Some("Wi-Fi (en0)".to_owned()));
        assert_eq!(
            by_bsd("en4", &adapters),
            Some("Ethernet Adapter (en4) (en4)".to_owned())
        );
        assert_eq!(bsd_of("Ethernet Adapter (en4) (en4)"), "en4");
        assert_eq!(bsd_of("en0"), "en0");
        assert_eq!(by_bsd("x (en9)", &adapters), None);
        assert_eq!(by_bsd("", &adapters), None);
        assert_eq!(
            resolve_network_adapter("x (en9)", &adapters),
            Some(("Wi-Fi (en0)".to_owned(), true)),
            "an interface that vanished falls back to the first, which is saved"
        );
    }

    #[test]
    fn counters_give_rates_and_a_restart_gives_none() {
        let counted = |sent, received| Counters { sent, received };
        let five_gb = 5_000_000_000_u64;
        assert_eq!(
            rates(
                counted(1_000, 2_000),
                counted(1_000 + five_gb, 2_000 + 2 * five_gb),
                2.0
            ),
            (2.5e9, 5.0e9),
            "more than 4 GB is not cut"
        );
        assert_eq!(
            rates(counted(5_000, 5_000), counted(10, 6_000), 1.0),
            (0.0, 1_000.0),
            "a counter that starts again"
        );
        assert_eq!(
            rates(counted(0, 0), counted(five_gb, five_gb), 0.05),
            (0.0, 0.0),
            "too soon for a rate"
        );

        let start = Instant::now();
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        let mut baseline = Baseline::default();
        assert_eq!(
            baseline.next(Some((4, counted(100, 100))), start),
            (0.0, 0.0),
            "the first reading"
        );
        assert_eq!(
            baseline.next(Some((4, counted(150, 150))), after(50)),
            (0.0, 0.0),
            "too soon"
        );
        assert_eq!(
            baseline.next(Some((4, counted(1_100, 2_100))), after(1_000)),
            (1_000.0, 2_000.0),
            "the reading that came too soon is not the one the rate starts from"
        );
        assert_eq!(
            baseline.next(None, after(2_000)),
            (0.0, 0.0),
            "an interface that is gone"
        );
        assert_eq!(
            baseline.next(Some((4, counted(9_000, 9_000))), after(3_000)),
            (0.0, 0.0),
            "and back: no jump"
        );
        assert_eq!(
            baseline.next(Some((7, counted(90_000, 90_000))), after(4_000)),
            (0.0, 0.0),
            "another index: no jump"
        );
        assert_eq!(
            baseline.next(Some((7, counted(90_500, 90_000))), after(5_000)),
            (500.0, 0.0)
        );
    }
}

//! The Network group on macOS: the interfaces under the names macOS gives them, their 64-bit byte counters and an ICMP
//! echo that needs no permission. What is decided here is pure and tested on every OS; the calls are in `reader`.

use std::time::Instant;

use super::PAYLOAD;

#[cfg(target_os = "macos")]
pub use reader::IcmpBackend;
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
    /// The adapter name the Portal lists and the settings store: `Wi-Fi (en0)`, or the BSD name alone. An Ethernet port
    /// without a slot or a product name has its BSD name in the name macOS shows already (`Ethernet Adapter (en4)`,
    /// "generic-ether" and "usb-ether" in configd's SCNetworkInterface.c), so that one is taken off first: a label has
    /// one form for good, because it is stored and compared as a whole.
    fn label(&self) -> String {
        let shown = self.display.as_deref().unwrap_or_default();
        let name = without_bsd(shown, &self.bsd).unwrap_or(shown);
        if name.is_empty() || name == self.bsd {
            return self.bsd.clone();
        }
        format!("{name} ({})", self.bsd)
    }
}

/// `shown` without the BSD name in parentheses at its end, the wide ones of Chinese and Japanese included; `None` when it
/// does not end with it.
fn without_bsd<'a>(shown: &'a str, bsd: &str) -> Option<&'a str> {
    let inside = shown.trim_end().strip_suffix([')', '）'])?.strip_suffix(bsd)?;
    inside.strip_suffix(['(', '（']).map(str::trim_end)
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

/// What an echo reply holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Reply {
    /// The time to live of the IP header.
    pub(super) ttl: u8,
    /// The do-not-fragment bit of the IP header.
    pub(super) dont_fragment: bool,
    /// The bytes of echoed data.
    pub(super) length: usize,
}

/// The type of an ICMP echo request; its reply has type 0.
const ECHO_REQUEST: u8 = 8;

/// The Internet checksum of `message` (RFC 1071), with its checksum field still 0: a datagram ICMP socket of macOS sends
/// what it is given, so the program counts it itself.
fn checksum(message: &[u8]) -> u16 {
    let mut sum: u32 = message
        .chunks(2)
        .map(|word| {
            let low = word.get(1).copied().unwrap_or(0);
            u32::from(u16::from_be_bytes([word[0], low]))
        })
        .sum();
    while sum > 0xFFFF {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

/// An ICMP echo request with the legacy text as its data.
pub(super) fn request(id: u16, sequence: u16) -> Vec<u8> {
    let mut message = vec![ECHO_REQUEST, 0, 0, 0];
    message.extend(id.to_be_bytes());
    message.extend(sequence.to_be_bytes());
    message.extend_from_slice(PAYLOAD);
    let sum = checksum(&message).to_be_bytes();
    message[2..4].copy_from_slice(&sum);
    message
}

/// The reply to the request of `id` and `sequence` in `bytes`, an IPv4 packet as XNU hands it to an ICMP socket, header
/// first. `None` for another message, an echo request among them, and for a packet that is cut. Every ICMP socket of the
/// Mac sees what arrives, so the socket is connected to the address and this reads identifier and sequence.
pub(super) fn reply(bytes: &[u8], id: u16, sequence: u16) -> Option<Reply> {
    let first = *bytes.first()?;
    let header = usize::from(first & 0x0F) * 4;
    if first >> 4 != 4 || header < 20 {
        return None;
    }
    let [
        kind,
        code,
        _,
        _,
        id_high,
        id_low,
        sequence_high,
        sequence_low,
        data @ ..,
    ] = bytes.get(header..)?
    else {
        return None;
    };
    if (*kind, *code) != (0, 0)
        || u16::from_be_bytes([*id_high, *id_low]) != id
        || u16::from_be_bytes([*sequence_high, *sequence_low]) != sequence
    {
        return None;
    }
    // XNU turns the length and the offset of the header into the byte order of the machine before the socket gets the
    // packet (`ip_input.c`), so the flags are not in the byte the wire has them in.
    let offset = u16::from_ne_bytes([*bytes.get(6)?, *bytes.get(7)?]);
    Some(Reply {
        ttl: *bytes.get(8)?,
        dont_fragment: offset & 0x4000 != 0,
        length: data.len(),
    })
}

#[cfg(target_os = "macos")]
mod reader {
    use std::{
        ffi::{CStr, CString, c_int},
        io,
        net::{Ipv4Addr, SocketAddr, UdpSocket},
        os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd},
        sync::atomic::{AtomicU16, Ordering},
        time::{Duration, Instant},
    };

    use objc2::rc::autoreleasepool;
    use objc2_core_foundation::{CFDictionary, CFString, CFType};
    use objc2_system_configuration::{SCDynamicStore, SCNetworkInterface};

    use super::{Baseline, Counters, Interface, Reply, bsd_of, reply, request};
    use crate::{
        SysInfoError, mac_sysctl,
        network::{DEFAULT_TTL, PingBackend, PingSend, STATUS_SUCCESS, STATUS_TIMED_OUT, STATUS_UNKNOWN, lookup},
    };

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
        // The names are looked up through Foundation, and the threads that ask have no pool of their own.
        autoreleasepool(|_| {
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
        })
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

    /// The `IPStatus` of .NET for what a socket call failed with.
    fn status_of(error: &io::Error) -> i32 {
        const DESTINATION_NETWORK_UNREACHABLE: i32 = 11002;
        const DESTINATION_HOST_UNREACHABLE: i32 = 11003;
        match error.raw_os_error() {
            Some(libc::ENETUNREACH | libc::ENETDOWN) => DESTINATION_NETWORK_UNREACHABLE,
            Some(libc::EHOSTUNREACH | libc::EHOSTDOWN) => DESTINATION_HOST_UNREACHABLE,
            _ if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => STATUS_TIMED_OUT,
            _ => STATUS_UNKNOWN,
        }
    }

    /// A datagram ICMP socket, which macOS gives every program. The standard library's datagram socket serves it: the
    /// calls on it (connect, send, receive, the two options) are those of UDP.
    fn icmp_socket() -> io::Result<UdpSocket> {
        // SAFETY: the call has no pointer arguments.
        let descriptor = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, libc::IPPROTO_ICMP) };
        if descriptor < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the descriptor was just opened and nothing else holds it; the value closes it when dropped.
        let socket = UdpSocket::from(unsafe { OwnedFd::from_raw_fd(descriptor) });
        // A renderer the service starts meanwhile must not inherit it.
        // SAFETY: the descriptor is the open one `socket` holds.
        if unsafe { libc::fcntl(socket.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
        // The do-not-fragment flag of the legacy echo. A refusal only leaves the flag out.
        let on: c_int = 1;
        // SAFETY: the descriptor is the open one `socket` holds, and the value is an int of the size the call is told of.
        let refused = unsafe {
            libc::setsockopt(
                socket.as_raw_fd(),
                libc::IPPROTO_IP,
                libc::IP_DONTFRAG,
                (&raw const on).cast(),
                size_of::<c_int>() as libc::socklen_t,
            )
        };
        if refused != 0 {
            tracing::debug!(error = %io::Error::last_os_error(), "the echo goes without the do-not-fragment flag");
        }
        Ok(socket)
    }

    /// The reply to one echo to `address` within `limit`, with the time it took. The time is taken as soon as the reply is
    /// there, before anything else is done with it.
    fn exchange(address: Ipv4Addr, limit: Duration) -> io::Result<(Reply, Duration)> {
        /// One number per echo of the process: two pingers must not take each other's replies.
        static SEQUENCE: AtomicU16 = AtomicU16::new(0);

        let id = (std::process::id() & 0xFFFF) as u16;
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let socket = icmp_socket()?;
        socket.connect(SocketAddr::new(address.into(), 0))?;
        socket.set_ttl(DEFAULT_TTL as u32)?;
        let message = request(id, sequence);
        let started = Instant::now();
        socket.send(&message)?;
        let mut packet = [0_u8; 1500];
        loop {
            // The socket's own limit starts again with every message, so what is left is set before each receive. No
            // time left must not be set: a limit of 0 means no limit.
            let left = limit.saturating_sub(started.elapsed());
            if left < Duration::from_millis(1) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            socket.set_read_timeout(Some(left))?;
            let length = match socket.recv(&mut packet) {
                Ok(length) => length,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            let taken = started.elapsed();
            let received = packet.get(..length).unwrap_or_default();
            // The source address of the header, beside the filter the connected socket has.
            if received.get(12..16) != Some(address.octets().as_slice()) {
                continue;
            }
            if let Some(answer) = reply(received, id, sequence) {
                return Ok((answer, taken));
            }
        }
    }

    /// The echo of macOS: an unprivileged ICMP socket, and the TCP connect of the Windows reader behind a time-out.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct IcmpBackend;

    impl PingBackend for IcmpBackend {
        fn online(&mut self) -> bool {
            lookup::online()
        }

        fn resolve(&mut self, host: &str) -> Vec<String> {
            lookup::resolve(host)
        }

        fn send(&mut self, address: &str, timeout_ms: u32) -> PingSend {
            let Ok(ip) = address.parse::<Ipv4Addr>() else {
                return PingSend::unanswered(STATUS_UNKNOWN, address);
            };
            let echo = match exchange(ip, Duration::from_millis(u64::from(timeout_ms))) {
                Ok((answer, taken)) => PingSend {
                    status: STATUS_SUCCESS,
                    address: ip.to_string(),
                    round_trip: i64::try_from(taken.as_millis()).unwrap_or(i64::MAX),
                    fragment: answer.dont_fragment,
                    buffer: i32::try_from(answer.length).unwrap_or(0),
                    ttl: i32::from(answer.ttl),
                },
                Err(error) => PingSend::unanswered(status_of(&error), address),
            };
            lookup::or_connect(echo, ip, timeout_ms)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Baseline, Counters, Interface, Reply, bsd_of, by_bsd, labels, rates, reply, request};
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
        for (display, wanted) in [
            // What macOS calls an Ethernet port without a slot or a product name.
            ("Ethernet Adapter (en4)", "Ethernet Adapter (en4)"),
            ("以太网适配器（en4）", "以太网适配器 (en4)"),
            ("en4", "en4"),
            ("USB LAN (2)", "USB LAN (2) (en4)"),
            ("Adapter (en40)", "Adapter (en40) (en4)"),
            ("(en4)", "en4"),
        ] {
            let label = interface("en4", Some(display), false).label();
            assert_eq!(label, wanted, "{display}");
            assert_eq!(bsd_of(&label), "en4", "{display}");
        }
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
        let adapters = ["Wi-Fi (en0)".to_owned(), "Ethernet Adapter (en4)".to_owned()];
        assert_eq!(by_bsd("WLAN (en0)", &adapters), Some("Wi-Fi (en0)".to_owned()));
        for stored in ["en4", "Ethernet-Adapter (en4)", "Ethernet Adapter (en4) (en4)"] {
            assert_eq!(
                by_bsd(stored, &adapters),
                Some("Ethernet Adapter (en4)".to_owned()),
                "{stored}"
            );
        }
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

    /// The one's complement sum of the 16-bit words of `bytes`, which is 0xFFFF for a message that carries its checksum.
    fn folded_sum(bytes: &[u8]) -> u32 {
        let mut sum: u32 = bytes
            .chunks(2)
            .map(|word| (u32::from(word[0]) << 8) | u32::from(word.get(1).copied().unwrap_or(0)))
            .sum();
        while sum > 0xFFFF {
            sum = (sum & 0xFFFF) + (sum >> 16);
        }
        sum
    }

    #[test]
    fn an_echo_request_carries_its_checksum() {
        for (id, sequence) in [(0, 0), (0x1234, 1), (u16::MAX, u16::MAX), (0xF7FF, 0)] {
            let bytes = request(id, sequence);
            assert_eq!(bytes.len(), 40, "8 bytes of header and the 32 of the legacy text");
            assert_eq!(bytes[..2], [8, 0], "an echo request");
            assert_eq!(bytes[4..6], id.to_be_bytes());
            assert_eq!(bytes[6..8], sequence.to_be_bytes());
            assert_eq!(&bytes[8..], b"TaiizorSkylark_Ping_Package_Data");
            assert_eq!(folded_sum(&bytes), 0xFFFF, "{id} {sequence}");
        }
    }

    /// An IPv4 packet as XNU hands it to an ICMP socket: a header of `words` 32-bit words, its length and offset in the
    /// byte order of the machine, then an ICMP message of type `kind` with `data` bytes.
    fn packet(words: u8, kind: u8, id: u16, sequence: u16, data: usize) -> Vec<u8> {
        let header = usize::from(words) * 4;
        let mut bytes = vec![0_u8; header];
        bytes[0] = 0x40 | words;
        bytes[6..8].copy_from_slice(&0x4000_u16.to_ne_bytes());
        bytes[8] = 117;
        bytes[9] = 1;
        bytes.extend([kind, 0, 0, 0]);
        bytes.extend(id.to_be_bytes());
        bytes.extend(sequence.to_be_bytes());
        bytes.extend(vec![0x61_u8; data]);
        bytes
    }

    #[test]
    fn only_the_own_reply_is_read() {
        let wanted = Reply {
            ttl: 117,
            dont_fragment: true,
            length: 32,
        };
        for words in [5, 6] {
            assert_eq!(
                reply(&packet(words, 0, 7, 9, 32), 7, 9),
                Some(wanted),
                "{words} words of header"
            );
        }
        let mut fragmentable = packet(5, 0, 7, 9, 0);
        fragmentable[6..8].copy_from_slice(&0_u16.to_ne_bytes());
        assert_eq!(
            reply(&fragmentable, 7, 9),
            Some(Reply {
                ttl: 117,
                dont_fragment: false,
                length: 0
            })
        );

        let own = packet(5, 0, 7, 9, 32);
        assert_eq!(reply(&own, 8, 9), None, "another identifier");
        assert_eq!(reply(&own, 7, 10), None, "another sequence");
        assert_eq!(
            reply(&packet(5, 8, 7, 9, 32), 7, 9),
            None,
            "an echo request, as loopback hands back our own"
        );
        assert_eq!(reply(&packet(5, 3, 7, 9, 32), 7, 9), None, "another type");
        for cut in [0, 1, 19, 20, 27] {
            assert_eq!(reply(&own[..cut], 7, 9), None, "cut at {cut}");
        }
        let mut short_header = own.clone();
        short_header[0] = 0x44;
        assert_eq!(reply(&short_header, 7, 9), None, "a header shorter than IPv4 has");
        let mut long_header = own.clone();
        long_header[0] = 0x4F;
        assert_eq!(reply(&long_header[..40], 7, 9), None, "a header longer than the packet");
        let mut other_version = own;
        other_version[0] = 0x65;
        assert_eq!(reply(&other_version, 7, 9), None, "not IPv4");
    }
}

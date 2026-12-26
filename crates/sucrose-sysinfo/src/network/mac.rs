//! The Network group on macOS: the interfaces under the names macOS gives them, their 64-bit byte counters and an ICMP
//! echo that needs no permission. What is decided here is pure and tested on every OS; the calls are in `reader`.

use std::{
    cmp::Reverse,
    sync::{
        Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use super::PAYLOAD;

#[cfg(target_os = "macos")]
pub use reader::IcmpBackend;
#[cfg(target_os = "macos")]
pub(super) use reader::{Sampler, counters_of, listed};

/// The shortest time a rate is measured over, in seconds, as for the disks: over less, one packet burst that ends in
/// between looks like gigabytes a second.
const SHORTEST_RATE: f64 = 0.1;

/// How often the adapter to measure is looked for again while it is not one the person chose.
const LOOK_EVERY: Duration = Duration::from_secs(10);

/// A network interface macOS has a configuration for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Interface {
    /// Its BSD name (`en0`).
    pub(super) bsd: String,
    /// The name macOS shows for it, in the language of this process (`Wi-Fi`); `None` where it has none.
    pub(super) display: Option<String>,
    /// What it has sent and received since its counters started.
    pub(super) bytes: u64,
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

/// The labels of `interfaces`, the one that is measured while none is chosen first and the others in the order macOS lists
/// them. `routes` are the BSD names of the interfaces that carry the default routes, IPv4 before IPv6, and the first of
/// them that is listed comes first: with IPv6 only it is the one of the IPv6 route. A VPN that takes the default route has
/// a tunnel (`utun4`), which macOS never lists; the data still goes through the interface below it, so where no route is
/// listed the one with the most traffic since its counters started comes first, and before any traffic the built-in `en0`.
/// The order of macOS alone would put an Ethernet port without a cable before the Wi-Fi in use.
pub(super) fn labels(mut interfaces: Vec<Interface>, routes: &[String]) -> Vec<String> {
    let first = routes
        .iter()
        .find_map(|route| interfaces.iter().position(|interface| interface.bsd == *route))
        .or_else(|| {
            let ranked = interfaces.iter().enumerate();
            ranked
                .min_by_key(|(_, interface)| (Reverse(interface.bytes), interface.bsd != "en0"))
                .map(|(at, _)| at)
        });
    if let Some(first) = first {
        interfaces[..=first].rotate_right(1);
    }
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

/// The adapter that is measured for `stored` and whether its name has to be saved: the stored one under its label of
/// today, saved when that label is another, else the first of the list, which is never saved. The legacy app saved it, on
/// Windows this one does too; here the first is the one of the default route now, and a saved one would stay the choice
/// when the Mac leaves that network.
pub(super) fn resolve(stored: &str, adapters: &[String]) -> Option<(String, bool)> {
    match by_bsd(stored, adapters) {
        Some(label) => {
            let renamed = label != stored;
            Some((label, renamed))
        }
        None => adapters.first().map(|first| (first.clone(), false)),
    }
}

/// The adapter that is measured for a stored name. A chosen one is kept while it is there; without a choice, or while the
/// chosen one is away, it is the first of the list, looked for again every [`LOOK_EVERY`]: the default route moves with a
/// cable, a Wi-Fi and a VPN.
#[derive(Debug, Default)]
pub(super) struct Followed {
    stored: String,
    adapter: Option<String>,
    looked: Option<Instant>,
}

impl Followed {
    pub(super) fn new(stored: &str) -> Self {
        Self {
            stored: stored.to_owned(),
            ..Self::default()
        }
    }

    /// The label of the adapter that is measured now; `None` until one was found.
    pub(super) fn adapter(&self) -> Option<&str> {
        self.adapter.as_deref()
    }

    /// Looks for the adapter again when it is time to at `now`. `list` gives the adapters, or `None` to keep what is.
    pub(super) fn look(&mut self, now: Instant, list: impl FnOnce(&Self) -> Option<Vec<String>>) {
        let chosen = self
            .adapter()
            .is_some_and(|adapter| bsd_of(adapter) == bsd_of(&self.stored));
        let due = self
            .looked
            .is_none_or(|at| now.saturating_duration_since(at) >= LOOK_EVERY);
        if chosen || !due {
            return;
        }
        self.looked = Some(now);
        if let Some(adapters) = list(self) {
            self.adapter = resolve(&self.stored, &adapters).map(|(adapter, _)| adapter);
        }
    }

    /// The interface of the adapter is gone: the next look finds another, or the same when it is back.
    pub(super) fn gone(&mut self) {
        self.adapter = None;
    }
}

/// Runs a read that can take minutes on a thread of its own, one at a time, so that who asks waits a limited time.
pub(super) struct OneRead<T>(Mutex<Option<mpsc::Receiver<T>>>);

impl<T: Send + 'static> OneRead<T> {
    pub(super) const fn new() -> Self {
        Self(Mutex::new(None))
    }

    /// What `read` gives, `None` when it takes longer than `limit`. While a read that was given up on still runs, the
    /// answer is `None` at once and no other starts; its result is old by then and is dropped.
    pub(super) fn ask(&self, limit: Duration, read: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let mut given_up = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(earlier) = given_up.take()
            && matches!(earlier.try_recv(), Err(TryRecvError::Empty))
        {
            *given_up = Some(earlier);
            return None;
        }
        let (answer, answered) = mpsc::channel();
        let started = thread::Builder::new().name("network-list".to_owned()).spawn(move || {
            // Nobody listens any more when the read was given up on and another took its place.
            let _ = answer.send(read());
        });
        if let Err(error) = started {
            tracing::warn!(%error, "the thread that lists the network interfaces could not start");
            return None;
        }
        match answered.recv_timeout(limit) {
            Ok(result) => Some(result),
            Err(RecvTimeoutError::Timeout) => {
                *given_up = Some(answered);
                None
            }
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }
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

    use super::{Baseline, Counters, Followed, Interface, OneRead, Reply, bsd_of, labels, reply, request};
    use crate::{
        mac_sysctl,
        network::{DEFAULT_TTL, PingBackend, PingSend, STATUS_SUCCESS, STATUS_TIMED_OUT, STATUS_UNKNOWN, lookup},
    };

    /// The keys of the dynamic store that say which interfaces carry the default routes.
    const ROUTES: [&str; 2] = ["State:/Network/Global/IPv4", "State:/Network/Global/IPv6"];

    /// How long the list of the interfaces is waited for. The first `SCNetworkInterfaceCopyAll` of a process waits until
    /// macOS has named every interface after a start, for up to four minutes (`__wait_for_IOKit_to_quiesce` in configd's
    /// SCNetworkInterface.c), and the service asks for the list on its main loop.
    const LIST_LIMIT: Duration = Duration::from_secs(2);

    /// The BSD names of the interfaces that carry the default routes, IPv4 before IPv6; none without a network.
    fn routes() -> Vec<String> {
        // The text goes through Foundation, and the threads that ask have no pool of their own.
        autoreleasepool(|_| ROUTES.into_iter().filter_map(primary).collect())
    }

    /// The BSD name of the interface the dynamic store names as the primary one under `key`.
    fn primary(key: &str) -> Option<String> {
        // No session of our own: the store takes none for a single read (`SCDynamicStoreCopyValue` with NULL).
        let value = SCDynamicStore::value(None, &CFString::from_str(key))?;
        let state = value.downcast::<CFDictionary>().ok()?;
        // SAFETY: a dictionary of the dynamic store has CFString keys and CoreFoundation values; the type of the value
        // is checked before it is used.
        let state = unsafe { state.cast_unchecked::<CFString, CFType>() };
        state
            .get(&CFString::from_str("PrimaryInterface"))?
            .downcast_ref::<CFString>()
            .map(ToString::to_string)
    }

    /// The labels of the interfaces, the one that is measured while none is chosen first; `None` when macOS has no answer
    /// within [`LIST_LIMIT`].
    pub(in crate::network) fn listed() -> Option<Vec<String>> {
        static LIST: OneRead<Vec<String>> = OneRead::new();
        LIST.ask(LIST_LIMIT, || labels(interfaces(), &routes()))
    }

    /// The interfaces macOS has a configuration for: the hardware ones, without the loopback and the tunnels. A modem and
    /// a serial device are in Apple's list too, under the name of their port, which is no interface of the kernel: they
    /// have no index and are left out. The addresses of the interfaces are never asked for.
    fn interfaces() -> Vec<Interface> {
        // The names are looked up through Foundation, and the thread that asks has no pool of its own.
        autoreleasepool(|_| {
            let all = SCNetworkInterface::all();
            // SAFETY: `SCNetworkInterfaceCopyAll` answers with an array of `SCNetworkInterface` objects only.
            let all = unsafe { all.cast_unchecked::<SCNetworkInterface>() };
            all.iter()
                .filter_map(|interface| {
                    let bsd = interface.bsd_name()?.to_string();
                    let name = CString::new(bsd.as_str()).ok()?;
                    let counted = counters(index_of(&name)?, &name);
                    Some(Interface {
                        bytes: counted.map_or(0, |counted| counted.sent.saturating_add(counted.received)),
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

    /// The index of the interface of the adapter name `adapter`; `None` when there is none.
    fn index_of_adapter(adapter: &str) -> Option<u32> {
        index_of(&CString::new(bsd_of(adapter)).ok()?)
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

    /// Reads the throughput of the interface a stored adapter name stands for, found by its BSD name.
    pub(in crate::network) struct Sampler {
        followed: Followed,
        /// The BSD name of the interface that is read.
        name: Option<CString>,
        index: u32,
        baseline: Baseline,
    }

    impl Sampler {
        /// Finds the interface for the stored adapter name `stored` and takes the first reading, which the first rates
        /// start from. An interface that is not found yet is looked for again by the readings.
        pub(in crate::network) fn open(stored: &str) -> Self {
            let mut sampler = Self {
                followed: Followed::new(stored),
                name: None,
                index: 0,
                baseline: Baseline::default(),
            };
            sampler.read();
            sampler
        }

        /// The label of the adapter that is read now; `None` while there is none.
        pub(in crate::network) fn adapter(&self) -> Option<&str> {
            self.followed.adapter()
        }

        /// The bytes per second sent and received since the reading before; 0 and 0 for an interface that is gone and for
        /// one that was not read before. An interface that came back may have another index, so the name is looked up
        /// again.
        pub(in crate::network) fn read(&mut self) -> (f32, f32) {
            self.follow();
            let read = self.name.as_deref().and_then(|name| {
                counters(self.index, name)
                    .map(|counters| (self.index, counters))
                    .or_else(|| {
                        let index = index_of(name)?;
                        counters(index, name).map(|counters| (index, counters))
                    })
            });
            match read {
                Some((index, _)) => self.index = index,
                None => self.followed.gone(),
            }
            self.baseline.next(read, Instant::now())
        }

        /// Keeps the interface that is read in step with the default route while no chosen one is there.
        fn follow(&mut self) {
            self.followed.look(Instant::now(), |followed| {
                // The list costs a walk over the devices of the Mac; the default route is one question.
                let stays = index_of_adapter(&followed.stored).is_none()
                    && followed
                        .adapter()
                        .is_some_and(|adapter| routes().first().is_some_and(|route| route == bsd_of(adapter)));
                if stays { None } else { listed() }
            });
            let name = self
                .followed
                .adapter()
                .and_then(|adapter| CString::new(bsd_of(adapter)).ok());
            if name != self.name {
                tracing::debug!(adapter = ?self.followed.adapter(), "network adapter measured");
                self.name = name;
                self.index = 0;
            }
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

    use super::{
        Baseline, Counters, Followed, Interface, LOOK_EVERY, OneRead, Reply, bsd_of, by_bsd, labels, rates, reply,
        request, resolve,
    };

    fn interface(bsd: &str, display: Option<&str>, bytes: u64) -> Interface {
        Interface {
            bsd: bsd.to_owned(),
            display: display.map(str::to_owned),
            bytes,
        }
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn an_interface_is_named_by_macos_and_its_bsd_name() {
        assert_eq!(interface("en0", Some("Wi-Fi"), 0).label(), "Wi-Fi (en0)");
        assert_eq!(interface("en0", None, 0).label(), "en0");
        for (display, wanted) in [
            // What macOS calls an Ethernet port without a slot or a product name.
            ("Ethernet Adapter (en4)", "Ethernet Adapter (en4)"),
            ("以太网适配器（en4）", "以太网适配器 (en4)"),
            ("en4", "en4"),
            ("USB LAN (2)", "USB LAN (2) (en4)"),
            ("Adapter (en40)", "Adapter (en40) (en4)"),
            ("(en4)", "en4"),
        ] {
            let label = interface("en4", Some(display), 0).label();
            assert_eq!(label, wanted, "{display}");
            assert_eq!(bsd_of(&label), "en4", "{display}");
        }
    }

    /// The labels of a Mac that lists an Ethernet port, a USB adapter, the Wi-Fi and the Thunderbolt bridge in this order,
    /// with the bytes each has carried and the interfaces of the default routes.
    fn listed(bytes: [u64; 4], routes: &[&str]) -> Vec<String> {
        let [port, usb, wifi, bridge] = bytes;
        let interfaces = vec![
            interface("en3", Some("Ethernet Adapter (en3)"), port),
            interface("en5", Some("USB LAN"), usb),
            interface("en0", Some("Wi-Fi"), wifi),
            interface("bridge0", Some("Thunderbolt Bridge"), bridge),
        ];
        labels(interfaces, &names(routes))
    }

    const WIFI_FIRST: [&str; 4] = [
        "Wi-Fi (en0)",
        "Ethernet Adapter (en3)",
        "USB LAN (en5)",
        "Thunderbolt Bridge (bridge0)",
    ];
    const USB_FIRST: [&str; 4] = [
        "USB LAN (en5)",
        "Ethernet Adapter (en3)",
        "Wi-Fi (en0)",
        "Thunderbolt Bridge (bridge0)",
    ];

    #[test]
    fn the_interface_of_the_default_route_comes_first() {
        assert_eq!(
            listed([0, 900, 10, 0], &["en0", "en5"]),
            WIFI_FIRST,
            "the IPv4 route wins over more traffic and over the IPv6 route"
        );
        assert_eq!(
            listed([0, 900, 10, 0], &["utun4", "en0"]),
            WIFI_FIRST,
            "a tunnel is not listed: the IPv6 route decides"
        );
    }

    #[test]
    fn without_a_listed_route_the_interface_with_the_traffic_comes_first() {
        assert_eq!(listed([0, 900, 10, 0], &["utun4"]), USB_FIRST, "under a VPN");
        assert_eq!(listed([0, 900, 10, 0], &[]), USB_FIRST, "without a network");
        assert_eq!(listed([0; 4], &[]), WIFI_FIRST, "before any traffic the built-in en0");
        assert!(labels(Vec::new(), &names(&["en0"])).is_empty());
    }

    #[test]
    fn the_default_route_is_followed_until_an_adapter_is_chosen() {
        let start = Instant::now();
        let at = |looks: u32| start + LOOK_EVERY * looks;
        let mut followed = Followed::new("");
        followed.look(at(0), |_| None);
        assert_eq!(followed.adapter(), None, "macOS has no answer yet");
        followed.look(at(0) + LOOK_EVERY / 2, |_| panic!("too soon to look again"));
        followed.look(at(1), |_| Some(listed([0; 4], &[])));
        assert_eq!(followed.adapter(), Some("Wi-Fi (en0)"));
        followed.look(at(2), |_| Some(listed([0; 4], &["en5"])));
        assert_eq!(followed.adapter(), Some("USB LAN (en5)"), "the route moved");
        followed.look(at(3), |_| None);
        assert_eq!(followed.adapter(), Some("USB LAN (en5)"), "no answer keeps what is");
    }

    #[test]
    fn a_chosen_adapter_is_kept_and_comes_back_after_it_was_away() {
        let start = Instant::now();
        let at = |looks: u32| start + LOOK_EVERY * looks;
        let all = || Some(listed([0; 4], &["en0"]));
        let mut followed = Followed::new("LAN USB (en5)");
        followed.look(at(0), |_| all());
        assert_eq!(followed.adapter(), Some("USB LAN (en5)"), "not the one of the route");
        followed.look(at(5), |_| panic!("the chosen one is there"));

        followed.gone();
        assert_eq!(followed.adapter(), None);
        followed.look(at(6), |_| Some(names(&["Wi-Fi (en0)"])));
        assert_eq!(followed.adapter(), Some("Wi-Fi (en0)"), "the route's while it is away");
        followed.look(at(7), |_| all());
        assert_eq!(followed.adapter(), Some("USB LAN (en5)"), "it is back");
    }

    #[test]
    fn a_read_without_an_end_is_waited_for_once_and_never_doubled() {
        let (finish, finished) = std::sync::mpsc::channel::<()>();
        let list: OneRead<u32> = OneRead::new();
        let (short, long) = (Duration::from_millis(20), Duration::from_secs(60));
        assert_eq!(list.ask(long, || 1), Some(1));
        let (ended, end) = std::sync::mpsc::channel::<()>();
        let slow = move || {
            let _ = finished.recv();
            drop(ended);
            2
        };
        assert_eq!(list.ask(short, slow), None, "it takes longer than the limit");
        let asked = Instant::now();
        assert_eq!(list.ask(long, || panic!("a second read started")), None);
        assert!(asked.elapsed() < long, "the second question did not wait");

        drop(finish);
        let _ = end.recv();
        // The answer of the slow read reaches the channel just after its end.
        let answer = (0..500).find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            list.ask(long, || 3)
        });
        assert_eq!(answer, Some(3), "the late answer is dropped and a new read made");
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
        for (stored, adapter, saved, why) in [
            ("Wi-Fi (en0)", "Wi-Fi (en0)", false, "the label of today is stored"),
            ("WLAN (en0)", "Wi-Fi (en0)", true, "the label of today takes its place"),
            ("x (en9)", "Wi-Fi (en0)", false, "the first stands in, the choice stays"),
            (
                "",
                "Wi-Fi (en0)",
                false,
                "without a choice the first is followed, never saved",
            ),
        ] {
            assert_eq!(resolve(stored, &adapters), Some((adapter.to_owned(), saved)), "{why}");
        }
        assert_eq!(resolve("", &[]), None);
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

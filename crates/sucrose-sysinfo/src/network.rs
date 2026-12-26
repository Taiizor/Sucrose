//! The Network group and the network rule (PERF-07, WAPI-03): the legacy ping of a fixed host list, the throughput
//! counters of one adapter and the legacy `GetNetworkInfo` object. Nothing here runs unless a rule or a page asks (D-24):
//! the [`Pinger`] and the [`ThroughputSampler`] are made by the caller when needed and end when dropped.

use std::{
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use crate::{SysInfoError, float, storage_units};

#[cfg(any(target_os = "macos", test))]
mod mac;

/// The hosts the ping can go to, as the legacy `PingType` key and the address (Sucrose.Shared.Space Helper/Network.cs
/// `GetHost`). The settings validation (04-58) accepts only these keys.
pub const HOSTS: [(&str, &str); 8] = [
    ("Bing", "www.bing.com"),
    ("Baidu", "www.baidu.com"),
    ("Yahoo", "www.yahoo.com"),
    ("Google", "www.google.com"),
    ("Yandex", "www.yandex.com"),
    ("Microsoft", "www.microsoft.com"),
    ("Cloudflare", "www.cloudflare.com"),
    ("DuckDuckGo", "www.duckduckgo.com"),
];

/// The address of the host with the legacy key `key` (exact, case-sensitive match), `None` for any other text: nothing the
/// user or a page writes ever becomes a host.
#[must_use]
pub fn host_address(key: &str) -> Option<&'static str> {
    HOSTS.iter().find(|(name, _)| *name == key).map(|(_, address)| *address)
}

/// The [`ThroughputSampler`] of this OS takes the stored adapter name as it is, an empty one included: it finds the
/// interface itself and, while none is chosen or the chosen one is away, follows the default route from one interface to
/// the next. Elsewhere it takes a name [`adapters`] lists and stays with it.
pub const SAMPLER_FINDS_ADAPTER: bool = cfg!(target_os = "macos");

/// The adapter that is measured: the stored one when the machine lists it, else the first listed one (the legacy
/// auto-fill). The flag is true when the stored name was empty or unknown, so the choice has to be saved. `None` when the machine
/// lists no adapter. On macOS a stored name is found by its BSD name under the label of today (macOS translates the
/// rest of a label), and that label is saved when it is another; the first one is not saved there
/// ([`SAMPLER_FINDS_ADAPTER`]).
#[must_use]
pub fn resolve_network_adapter(stored: &str, adapters: &[String]) -> Option<(String, bool)> {
    #[cfg(target_os = "macos")]
    {
        mac::resolve(stored, adapters)
    }
    #[cfg(not(target_os = "macos"))]
    {
        if adapters.iter().any(|adapter| adapter == stored) {
            return Some((stored.to_owned(), false));
        }
        adapters.first().map(|first| (first.clone(), true))
    }
}

/// The name .NET prints for an `IPStatus` value; an undefined value prints its number.
#[must_use]
pub fn status_name(status: i32) -> String {
    match status {
        -1 => "Unknown",
        0 => "Success",
        11002 => "DestinationNetworkUnreachable",
        11003 => "DestinationHostUnreachable",
        11004 => "DestinationProtocolUnreachable",
        11005 => "DestinationPortUnreachable",
        11006 => "NoResources",
        11007 => "BadOption",
        11008 => "HardwareError",
        11009 => "PacketTooBig",
        11010 => "TimedOut",
        11012 => "BadRoute",
        11013 => "TtlExpired",
        11014 => "TtlReassemblyTimeExceeded",
        11015 => "ParameterProblem",
        11016 => "SourceQuench",
        11018 => "BadDestination",
        11040 => "DestinationUnreachable",
        11041 => "TimeExceeded",
        11042 => "BadHeader",
        11043 => "UnrecognizedNextHeader",
        11044 => "IcmpError",
        11045 => "DestinationScopeMismatch",
        other => return other.to_string(),
    }
    .to_owned()
}

/// One echo as the legacy `PingSendStruct` holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PingSend {
    /// The `IPStatus` number (0 success, 11010 timed out, -1 unknown).
    pub status: i32,
    /// The address that was pinged.
    pub address: String,
    /// The round trip in milliseconds; 0 when nothing answered.
    pub round_trip: i64,
    /// The do-not-fragment flag.
    pub fragment: bool,
    /// The length of the reply data.
    pub buffer: i32,
    /// The time to live of the reply.
    pub ttl: i32,
}

/// The status of an echo that got an answer.
pub const STATUS_SUCCESS: i32 = 0;
/// The status of an echo that got no answer in time.
pub const STATUS_TIMED_OUT: i32 = 11010;
/// The status of an echo that could not be sent at all.
#[cfg(any(windows, target_os = "macos"))]
pub const STATUS_UNKNOWN: i32 = -1;

/// The legacy default time to live of an echo (Skylark `PingManage.Ttl`).
const DEFAULT_TTL: i32 = 64;
/// The text the legacy sends as the echo data (Skylark `PingManage.Data`, 32 characters).
const PAYLOAD: &[u8] = b"TaiizorSkylark_Ping_Package_Data";

impl PingSend {
    /// Whether the host answered.
    #[must_use]
    pub fn answered(&self) -> bool {
        self.status == STATUS_SUCCESS
    }

    /// An echo that got no answer, with the legacy defaults of the other fields.
    #[must_use]
    pub fn unanswered(status: i32, address: &str) -> Self {
        Self {
            status,
            address: address.to_owned(),
            round_trip: 0,
            fragment: true,
            buffer: 0,
            ttl: 0,
        }
    }

    /// The legacy object: `ResultText`, `Result`, `Address`, `RoundTrip`, `Fragment`, `Buffer`, `Ttl` (the status is the enum's number, as
    /// Newtonsoft writes it).
    #[must_use]
    pub fn json(&self) -> Value {
        json!({
            "ResultText": status_name(self.status),
            "Result": self.status,
            "Address": self.address,
            "RoundTrip": self.round_trip,
            "Fragment": self.fragment,
            "Buffer": self.buffer,
            "Ttl": self.ttl
        })
    }
}

/// What the legacy does with an echo that timed out (`PingExtension.Send`): a TCP connect to port 80 is tried, and one that
/// connects counts as an answer with the time it took (the legacy fills in the default time to live and the length of
/// its payload text); any other status is kept as it is.
#[must_use]
pub fn fallback(echo: PingSend, connect: impl FnOnce() -> Option<i64>) -> PingSend {
    if echo.status != STATUS_TIMED_OUT {
        return echo;
    }
    match connect() {
        Some(round_trip) => PingSend {
            status: STATUS_SUCCESS,
            address: echo.address,
            round_trip,
            fragment: true,
            buffer: i32::try_from(PAYLOAD.len()).unwrap_or(0),
            ttl: DEFAULT_TTL,
        },
        None => echo,
    }
}

/// Splits a multi-string buffer (strings separated by NUL, ended by an empty string) into its strings.
#[must_use]
pub fn split_multi_sz(buffer: &[u16]) -> Vec<String> {
    buffer
        .split(|unit| *unit == 0)
        .take_while(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// What a pinger knows after one cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PingReading {
    /// Some listed host resolves (the legacy `Online`).
    pub online: bool,
    /// The address of the host of the key, empty until a cycle knew it.
    pub host: String,
    /// The last echo, `None` when nothing was sent.
    pub sent: Option<PingSend>,
}

/// What the pinger needs from the OS; a test stands in for it.
pub trait PingBackend: Send + 'static {
    /// Whether any host of the list resolves.
    fn online(&mut self) -> bool;
    /// The IPv4 addresses of `host`, in the order the resolver gives them.
    fn resolve(&mut self, host: &str) -> Vec<String>;
    /// One echo to `address` that waits at most `timeout_ms`.
    fn send(&mut self, address: &str, timeout_ms: u32) -> PingSend;
}

/// The legacy cadence: a new ping starts this long after the last one ended.
pub const PING_EVERY: Duration = Duration::from_secs(1);

/// How long an echo waits for an answer.
pub const PING_TIMEOUT_MS: u32 = 1000;

type SharedReading = Arc<Mutex<Option<PingReading>>>;

/// Pings one host of the list on its own thread, one echo at a time, and keeps the newest completed result. Dropping it
/// ends the thread after the echo in progress (at most about two seconds) without waiting for it, so a rule change never
/// stops the service loop.
pub struct Pinger {
    latest: SharedReading,
    key: Arc<Mutex<String>>,
    /// Dropping it ends the thread's wait.
    stop: Option<mpsc::Sender<()>>,
}

/// One cycle: the online check, the address of the host (resolved again only when the key changed) and one echo.
fn cycle(backend: &mut dyn PingBackend, key: &str, cached: &mut Option<(String, String)>) -> PingReading {
    if !backend.online() {
        *cached = None;
        return PingReading {
            online: false,
            host: String::new(),
            sent: None,
        };
    }
    let Some(host) = host_address(key) else {
        return PingReading {
            online: true,
            host: String::new(),
            sent: None,
        };
    };
    let address = match cached {
        Some((cached_key, address)) if cached_key == key => address.clone(),
        _ => {
            let Some(first) = backend.resolve(host).into_iter().next() else {
                *cached = None;
                return PingReading {
                    online: true,
                    host: host.to_owned(),
                    sent: None,
                };
            };
            *cached = Some((key.to_owned(), first.clone()));
            first
        }
    };
    let sent = backend.send(&address, PING_TIMEOUT_MS);
    PingReading {
        online: true,
        host: host.to_owned(),
        sent: Some(sent),
    }
}

impl Pinger {
    /// Starts a pinger for the host with the legacy key `key` on the real network.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`] on an OS without a provider.
    pub fn start(key: &str) -> Result<Self, SysInfoError> {
        #[cfg(windows)]
        {
            Ok(Self::with_backend(key, Box::new(system::System::new()), PING_EVERY))
        }
        #[cfg(target_os = "macos")]
        {
            Ok(Self::with_backend(key, Box::new(mac::IcmpBackend), PING_EVERY))
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = key;
            Err(SysInfoError::Unsupported("ping"))
        }
    }

    /// Starts a pinger on `backend`, which cycles every `interval` after the last echo ended.
    #[must_use]
    pub fn with_backend(key: &str, mut backend: Box<dyn PingBackend>, interval: Duration) -> Self {
        let latest = SharedReading::default();
        let key = Arc::new(Mutex::new(key.to_owned()));
        let (stop, stopped) = mpsc::channel::<()>();
        let (published, wanted) = (Arc::clone(&latest), Arc::clone(&key));
        let spawned = thread::Builder::new().name("network-ping".to_owned()).spawn(move || {
            let mut cached = None;
            loop {
                let key = wanted.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let reading = cycle(backend.as_mut(), &key, &mut cached);
                *published.lock().unwrap_or_else(PoisonError::into_inner) = Some(reading);
                match stopped.recv_timeout(interval) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        if let Err(error) = spawned {
            tracing::error!(%error, "the ping thread could not start, the network data has no ping");
        }
        Self {
            latest,
            key,
            stop: Some(stop),
        }
    }

    /// Another host: the next cycle resolves its address and pings it.
    pub fn set_host(&self, key: &str) {
        let mut stored = self.key.lock().unwrap_or_else(PoisonError::into_inner);
        if *stored != key {
            key.clone_into(&mut stored);
        }
    }

    /// The newest completed reading, `None` before the first cycle ended. Never waits for a ping.
    #[must_use]
    pub fn latest(&self) -> Option<PingReading> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Pinger {
    fn drop(&mut self) {
        // Closing the channel ends the thread's wait; the echo in progress ends by itself, nothing joins it.
        drop(self.stop.take());
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod lookup {
    //! What the echo of both systems has around it, from the standard library alone: the system resolver and the TCP
    //! connect behind a time-out.

    use std::{
        net::{Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs},
        time::{Duration, Instant},
    };

    use super::{HOSTS, PingSend, fallback};

    /// Whether any host of the list resolves.
    pub(super) fn online() -> bool {
        HOSTS.iter().any(|(_, host)| {
            (*host, 80)
                .to_socket_addrs()
                .is_ok_and(|mut found| found.next().is_some())
        })
    }

    /// The IPv4 addresses of `host`, in the order the resolver gives them.
    pub(super) fn resolve(host: &str) -> Vec<String> {
        (host, 80)
            .to_socket_addrs()
            .map(|found| {
                found
                    .filter_map(|address| match address {
                        SocketAddr::V4(v4) => Some(v4.ip().to_string()),
                        SocketAddr::V6(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `echo`, or for one that timed out the answer of a TCP connect to port 80 of `ip` within `timeout_ms`.
    pub(super) fn or_connect(echo: PingSend, ip: Ipv4Addr, timeout_ms: u32) -> PingSend {
        fallback(echo, || {
            let started = Instant::now();
            TcpStream::connect_timeout(
                &SocketAddr::new(ip.into(), 80),
                Duration::from_millis(u64::from(timeout_ms)),
            )
            .ok()
            .map(|_| i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX))
        })
    }
}

#[cfg(windows)]
mod system {
    //! The echo of Windows: `IcmpSendEcho`.

    use std::net::Ipv4Addr;

    use windows::Win32::{
        Foundation::{GetLastError, HANDLE},
        NetworkManagement::IpHelper::{
            ICMP_ECHO_REPLY, IP_OPTION_INFORMATION, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
        },
    };

    use super::{
        DEFAULT_TTL, PAYLOAD, PingBackend, PingSend, STATUS_SUCCESS, STATUS_TIMED_OUT, STATUS_UNKNOWN, lookup,
    };

    /// The do-not-fragment bit of the IP option flags.
    const FLAG_DONT_FRAGMENT: u8 = 0x02;

    /// The ICMP handle lives as long as the pinger's thread uses it.
    pub(super) struct System {
        icmp: Option<HANDLE>,
    }

    // SAFETY: an ICMP handle is not tied to the thread that created it; the backend is moved into the pinger's thread
    // and used there by one thread only.
    unsafe impl Send for System {}

    impl System {
        pub(super) fn new() -> Self {
            Self { icmp: None }
        }

        fn handle(&mut self) -> Option<HANDLE> {
            if self.icmp.is_none() {
                // SAFETY: the call has no pointer arguments; the handle is closed in drop.
                self.icmp = unsafe { IcmpCreateFile() }.ok();
            }
            self.icmp
        }

        fn echo(&mut self, ip: Ipv4Addr, timeout_ms: u32) -> PingSend {
            let address = ip.to_string();
            let Some(handle) = self.handle() else {
                return PingSend::unanswered(STATUS_UNKNOWN, &address);
            };
            let options = IP_OPTION_INFORMATION {
                Ttl: DEFAULT_TTL as u8,
                Flags: FLAG_DONT_FRAGMENT,
                ..IP_OPTION_INFORMATION::default()
            };
            // The reply holds an ICMP_ECHO_REPLY, the echoed data and room for an ICMP error; 8-byte words keep it aligned.
            let mut reply = vec![0_u64; 128];
            let size = u32::try_from(reply.len() * 8).unwrap_or(1024);
            // SAFETY: `handle` is an open ICMP handle; the payload, the options and the reply buffer are valid for the
            // call and the sizes passed are theirs; the address is in network byte order as the call expects.
            let count = unsafe {
                IcmpSendEcho(
                    handle,
                    u32::from_ne_bytes(ip.octets()),
                    PAYLOAD.as_ptr().cast(),
                    u16::try_from(PAYLOAD.len()).unwrap_or(0),
                    Some(&raw const options),
                    reply.as_mut_ptr().cast(),
                    size,
                    timeout_ms,
                )
            };
            if count == 0 {
                // SAFETY: reads the last error of this thread.
                let code = unsafe { GetLastError() }.0;
                let status = if (11001..11100).contains(&code) {
                    i32::try_from(code).unwrap_or(STATUS_UNKNOWN)
                } else {
                    STATUS_UNKNOWN
                };
                return PingSend::unanswered(status, &address);
            }
            // SAFETY: the call returned at least one reply, so the buffer starts with an initialized ICMP_ECHO_REPLY; the
            // buffer is 8-byte aligned, which is what the structure needs.
            let reply = unsafe { &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>() };
            let status = i32::try_from(reply.Status).unwrap_or(STATUS_UNKNOWN);
            if status != STATUS_SUCCESS {
                return PingSend::unanswered(status, &address);
            }
            PingSend {
                status,
                address: Ipv4Addr::from(reply.Address.to_ne_bytes()).to_string(),
                round_trip: i64::from(reply.RoundTripTime),
                fragment: reply.Options.Flags & FLAG_DONT_FRAGMENT != 0,
                buffer: i32::from(reply.DataSize),
                ttl: i32::from(reply.Options.Ttl),
            }
        }
    }

    impl Drop for System {
        fn drop(&mut self) {
            if let Some(handle) = self.icmp.take() {
                // SAFETY: the handle came from IcmpCreateFile and nothing uses it after this; a failing close cannot be
                // acted on.
                let _ = unsafe { IcmpCloseHandle(handle) };
            }
        }
    }

    impl PingBackend for System {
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
            let echo = self.echo(ip, timeout_ms);
            lookup::or_connect(echo, ip, timeout_ms)
        }
    }

    const _: () = assert!(STATUS_TIMED_OUT == 11010);
}

/// The echo of macOS, for its test against this Mac's own address.
#[cfg(target_os = "macos")]
pub use mac::IcmpBackend;

/// The names of the network interfaces the OS has counters for (the legacy `PerformanceCounterCategory("Network
/// Interface").GetInstanceNames()`). On macOS the interfaces it has a configuration for, each as macOS words it with its
/// BSD name (`Wi-Fi (en0)`), the one of the default route first.
///
/// # Errors
/// [`SysInfoError::Os`] when PDH refuses, and when macOS does not list its interfaces within two seconds, as right after
/// its start; [`SysInfoError::Unsupported`] on an OS without the counters.
pub fn adapters() -> Result<Vec<String>, SysInfoError> {
    #[cfg(windows)]
    {
        use windows::{
            Win32::System::Performance::{
                PDH_MORE_DATA, PERF_DETAIL_WIZARD, PdhEnumObjectItemsW, PdhLookupPerfNameByIndexW,
            },
            core::{PCWSTR, PWSTR},
        };

        /// The counter index of the "Network Interface" object; its name is translated on a localized Windows, so the
        /// name is looked up by index (the English counter paths of PDH do not cover the object enumeration).
        const NETWORK_INTERFACE_INDEX: u32 = 510;

        fn failed(status: u32) -> SysInfoError {
            SysInfoError::Os {
                call: "PdhEnumObjectItems",
                message: format!("PDH status {status:#010x}"),
            }
        }

        let mut name = vec![0_u16; 256];
        let mut name_length = 256_u32;
        // SAFETY: a null machine means the local one; the buffer holds `name_length` wide characters and both outlive the call.
        let status = unsafe {
            PdhLookupPerfNameByIndexW(
                PCWSTR::null(),
                NETWORK_INTERFACE_INDEX,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_length,
            )
        };
        if status != 0 {
            return Err(SysInfoError::Os {
                call: "PdhLookupPerfNameByIndex",
                message: format!("PDH status {status:#010x}"),
            });
        }
        let object = PCWSTR(name.as_ptr());
        // The size can grow between the sizing call and the reading call, so the pair is retried.
        for _ in 0..3 {
            let (mut counters, mut instances) = (0_u32, 0_u32);
            // SAFETY: a null data source and machine mean the live local counters; null buffers with zero sizes ask for
            // the sizes, and the size variables are valid out pointers.
            let status = unsafe {
                PdhEnumObjectItemsW(
                    PCWSTR::null(),
                    PCWSTR::null(),
                    object,
                    None,
                    &mut counters,
                    None,
                    &mut instances,
                    PERF_DETAIL_WIZARD,
                    0,
                )
            };
            if status == 0 {
                return Ok(Vec::new());
            }
            if status != PDH_MORE_DATA {
                return Err(failed(status));
            }
            let mut counter_buffer = vec![0_u16; counters as usize];
            let mut instance_buffer = vec![0_u16; instances as usize];
            // SAFETY: both buffers have the sizes the sizing call asked for and outlive the call; the size variables are
            // valid out pointers.
            let status = unsafe {
                PdhEnumObjectItemsW(
                    PCWSTR::null(),
                    PCWSTR::null(),
                    object,
                    Some(PWSTR(counter_buffer.as_mut_ptr())),
                    &mut counters,
                    Some(PWSTR(instance_buffer.as_mut_ptr())),
                    &mut instances,
                    PERF_DETAIL_WIZARD,
                    0,
                )
            };
            if status == 0 {
                instance_buffer.truncate(instances as usize);
                return Ok(split_multi_sz(&instance_buffer));
            }
            if status != PDH_MORE_DATA {
                return Err(failed(status));
            }
        }
        Err(SysInfoError::Os {
            call: "PdhEnumObjectItems",
            message: "the instance list kept growing".to_owned(),
        })
    }
    #[cfg(target_os = "macos")]
    {
        mac::listed().ok_or_else(|| SysInfoError::Os {
            call: "SCNetworkInterfaceCopyAll",
            message: "macOS is still naming its interfaces".to_owned(),
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err(SysInfoError::Unsupported("the network interface counters"))
    }
}

/// The bytes the interface of the adapter `adapter` (a name from [`adapters`]) has sent and received, as macOS counts
/// them; `None` when there is no such interface.
#[cfg(target_os = "macos")]
#[must_use]
pub fn adapter_counters(adapter: &str) -> Option<(u64, u64)> {
    mac::counters_of(adapter)
}

/// Whether `name` can stand in the instance part of a counter path: an enumerated instance never holds a path
/// separator, a parenthesis, a wildcard or a control character, so anything else was not enumerated.
#[cfg(not(target_os = "macos"))]
fn instance_is_plain(name: &str) -> bool {
    !name.is_empty()
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | '(' | ')' | '*' | '/'))
}

/// Reads the bytes per second one network interface sends and receives (the legacy `Bytes Sent/sec` and `Bytes
/// Received/sec` counters). It exists only while a rule or a page needs it and closes its query when dropped.
#[cfg(windows)]
pub struct ThroughputSampler {
    adapter: String,
    query: crate::processor::pdh::Query,
    sent: crate::processor::pdh::Counter,
    received: crate::processor::pdh::Counter,
}

#[cfg(windows)]
impl ThroughputSampler {
    /// Opens the two counters of the interface `adapter` (a name from [`adapters`]) and takes the first collection, which
    /// only primes the rate counters.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when the name cannot be an instance or PDH refuses.
    pub fn new(adapter: &str) -> Result<Self, SysInfoError> {
        if !instance_is_plain(adapter) {
            return Err(SysInfoError::Os {
                call: "ThroughputSampler",
                message: "the adapter name is not an enumerated instance".to_owned(),
            });
        }
        let query = crate::processor::pdh::Query::open()?;
        let sent = query.add(&format!(r"\Network Interface({adapter})\Bytes Sent/sec"))?;
        let received = query.add(&format!(r"\Network Interface({adapter})\Bytes Received/sec"))?;
        query.collect()?;
        Ok(Self {
            adapter: adapter.to_owned(),
            query,
            sent,
            received,
        })
    }

    /// The adapter that is measured now.
    #[must_use]
    pub fn adapter(&self) -> Option<&str> {
        Some(&self.adapter)
    }

    /// The bytes per second sent and received between the last two readings; a counter PDH has no value for reads 0.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when PDH cannot collect.
    pub fn read(&mut self) -> Result<(f32, f32), SysInfoError> {
        self.query.collect()?;
        let sent = self.query.value(self.sent).unwrap_or(0.0).max(0.0);
        let received = self.query.value(self.received).unwrap_or(0.0).max(0.0);
        Ok((sent as f32, received as f32))
    }
}

/// Reads the bytes per second one network interface sends and receives, from the 64-bit counters of macOS. It exists only
/// while a rule or a page needs it.
#[cfg(target_os = "macos")]
pub struct ThroughputSampler(mac::Sampler);

#[cfg(target_os = "macos")]
impl ThroughputSampler {
    /// Takes the first reading of the interface the stored name `adapter` stands for, found by its BSD name. While
    /// `adapter` is empty or its interface is away, the interface of the default route is measured and followed
    /// ([`SAMPLER_FINDS_ADAPTER`]).
    ///
    /// # Errors
    /// None on macOS: an interface that is not there yet is looked for again by the readings.
    pub fn new(adapter: &str) -> Result<Self, SysInfoError> {
        Ok(Self(mac::Sampler::open(adapter)))
    }

    /// The adapter that is measured now, under its label of today; `None` while there is none.
    #[must_use]
    pub fn adapter(&self) -> Option<&str> {
        self.0.adapter()
    }

    /// The bytes per second sent and received since the reading before; 0 for an interface that is gone and for a counter
    /// that started again.
    ///
    /// # Errors
    /// None on macOS: a counter that cannot be read is an interface that is gone.
    pub fn read(&mut self) -> Result<(f32, f32), SysInfoError> {
        Ok(self.0.read())
    }
}

/// Reads the throughput of one network interface (not available on this OS).
#[cfg(not(any(windows, target_os = "macos")))]
pub struct ThroughputSampler;

#[cfg(not(any(windows, target_os = "macos")))]
impl ThroughputSampler {
    /// Opens the counters.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`]: there is no provider on this OS.
    pub fn new(adapter: &str) -> Result<Self, SysInfoError> {
        let _ = (adapter, instance_is_plain(adapter));
        Err(SysInfoError::Unsupported("the network interface counters"))
    }

    /// The adapter that is measured now.
    #[must_use]
    pub fn adapter(&self) -> Option<&str> {
        None
    }

    /// The bytes per second sent and received.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`]: there is no provider on this OS.
    pub fn read(&mut self) -> Result<(f32, f32), SysInfoError> {
        Err(SysInfoError::Unsupported("the network interface counters"))
    }
}

/// What one reading of the Network group is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct NetworkReading {
    /// The name of the selected adapter (the stored name while the machine does not list it).
    pub adapter: String,
    /// The machine lists the adapter, so its throughput is read.
    pub found: bool,
    /// The bytes per second sent.
    pub upload: f32,
    /// The bytes per second received.
    pub download: f32,
    /// Some listed host resolves.
    pub online: bool,
    /// The address of the host that is pinged, empty before the first ping.
    pub host: String,
    /// The last echo, `None` when none was sent.
    pub ping: Option<PingSend>,
}

/// The Network group of the legacy default, which a page sees before anything was read: nothing found, no ping, empty
/// objects and texts.
#[must_use]
pub fn network_unavailable() -> Value {
    json!({
        "Host": "",
        "Name": "",
        "Ping": 0,
        "State": false,
        "Total": float(0.0),
        "Online": false,
        "Upload": float(0.0),
        "Download": float(0.0),
        "PingData": {},
        "TotalData": {},
        "UploadData": {},
        "PingAddress": "",
        "DownloadData": {},
        "FormatTotalData": "",
        "FormatUploadData": "",
        "FormatDownloadData": ""
    })
}

/// The size object and the text of one figure, or an empty object and an empty text for an adapter that is not read.
fn sized(found: bool, bytes: f32) -> (Value, String) {
    if !found {
        return (json!({}), String::new());
    }
    let storage = storage_units::auto(f64::from(bytes));
    (storage.json(), storage_units::format(&storage))
}

/// The Network group for `reading`: the keys of the legacy `GetNetworkInfo` in its order.
#[must_use]
pub fn network_snapshot(reading: &NetworkReading) -> Value {
    let (ping, ping_data, ping_address) = match &reading.ping {
        Some(sent) => (
            sent.round_trip,
            sent.json(),
            format!("{} ({})", sent.address, reading.host),
        ),
        None => (0, json!({}), String::new()),
    };
    // An adapter the machine does not list is not read: its figures stay at their defaults, as in the legacy task.
    let (upload, download) = if reading.found {
        (reading.upload, reading.download)
    } else {
        (0.0, 0.0)
    };
    let total = upload + download;
    let (upload_data, format_upload) = sized(reading.found, upload);
    let (download_data, format_download) = sized(reading.found, download);
    let (total_data, format_total) = sized(reading.found, total);
    json!({
        "Host": reading.host,
        "Name": reading.adapter,
        "Ping": ping,
        "State": reading.found,
        "Total": float(total),
        "Online": reading.online,
        "Upload": float(upload),
        "Download": float(download),
        "PingData": ping_data,
        "TotalData": total_data,
        "UploadData": upload_data,
        "PingAddress": ping_address,
        "DownloadData": download_data,
        "FormatTotalData": format_total,
        "FormatUploadData": format_upload,
        "FormatDownloadData": format_download
    })
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        thread,
        time::{Duration, Instant},
    };

    use super::{
        HOSTS, PingBackend, PingReading, PingSend, Pinger, fallback, host_address, resolve_network_adapter,
        split_multi_sz, status_name,
    };

    /// The legacy host list in the order of Sucrose.Shared.Space Helper/Network.cs GetHost.
    #[test]
    fn the_host_list_maps_each_key_to_its_address() {
        let wanted = [
            ("Bing", "www.bing.com"),
            ("Baidu", "www.baidu.com"),
            ("Yahoo", "www.yahoo.com"),
            ("Google", "www.google.com"),
            ("Yandex", "www.yandex.com"),
            ("Microsoft", "www.microsoft.com"),
            ("Cloudflare", "www.cloudflare.com"),
            ("DuckDuckGo", "www.duckduckgo.com"),
        ];
        assert_eq!(HOSTS, wanted);
        for (key, address) in wanted {
            assert_eq!(host_address(key), Some(address), "{key}");
        }
    }

    #[test]
    fn a_key_that_is_not_in_the_list_has_no_address_and_the_match_is_exact() {
        assert_eq!(host_address("bing"), None, "the C# comparison is case-sensitive");
        assert_eq!(host_address("evil.example"), None);
        assert_eq!(host_address(""), None);
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// Specification.cs NetworkManagement: an empty or unknown NetworkAdapter becomes the first instance.
    #[test]
    fn the_adapter_is_the_stored_one_when_listed_else_the_first_and_the_choice_is_flagged() {
        let list = names(&["Ethernet", "Wi-Fi"]);
        // macOS follows the first one instead of saving it.
        let saved = !super::SAMPLER_FINDS_ADAPTER;
        assert_eq!(
            resolve_network_adapter("Wi-Fi", &list),
            Some(("Wi-Fi".to_owned(), false))
        );
        assert_eq!(resolve_network_adapter("", &list), Some(("Ethernet".to_owned(), saved)));
        assert_eq!(
            resolve_network_adapter("Unplugged", &list),
            Some(("Ethernet".to_owned(), saved))
        );
        assert_eq!(
            resolve_network_adapter("Wi-Fi", &[]),
            None,
            "no adapter, nothing to measure"
        );
    }

    #[test]
    fn the_status_names_follow_the_dotnet_ip_status_enum() {
        // System.Net.NetworkInformation.IPStatus.
        assert_eq!(status_name(0), "Success");
        assert_eq!(status_name(11003), "DestinationHostUnreachable");
        assert_eq!(status_name(11010), "TimedOut");
        assert_eq!(status_name(11013), "TtlExpired");
        assert_eq!(status_name(-1), "Unknown");
        assert_eq!(status_name(4242), "4242", "an undefined enum value prints its number");
    }

    #[test]
    fn a_ping_is_written_with_the_legacy_keys_and_a_numeric_status() {
        let sent = PingSend {
            status: 0,
            address: "13.107.21.200".to_owned(),
            round_trip: 12,
            fragment: true,
            buffer: 32,
            ttl: 117,
        };
        let value = sent.json();
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "ResultText",
                "Result",
                "Address",
                "RoundTrip",
                "Fragment",
                "Buffer",
                "Ttl"
            ]
        );
        assert_eq!(value["ResultText"], "Success");
        assert_eq!(value["Result"], 0);
        assert_eq!(value["RoundTrip"], 12);
        assert_eq!(value["Ttl"], 117);
    }

    fn success(round_trip: i64) -> PingSend {
        PingSend {
            status: 0,
            address: "1.2.3.4".to_owned(),
            round_trip,
            fragment: true,
            buffer: 32,
            ttl: 64,
        }
    }

    fn timed_out() -> PingSend {
        PingSend {
            status: 11010,
            address: "1.2.3.4".to_owned(),
            round_trip: 0,
            fragment: true,
            buffer: 0,
            ttl: 0,
        }
    }

    /// PingExtension.Send: only a TimedOut reply is tried again with a TCP connect to port 80.
    #[test]
    fn only_a_timed_out_echo_falls_back_to_a_tcp_connect() {
        let kept = fallback(success(7), || panic!("an answered echo is not tried again"));
        assert_eq!(kept, success(7));

        let connected = fallback(timed_out(), || Some(31));
        assert_eq!(connected.status, 0);
        assert_eq!(connected.round_trip, 31);
        assert_eq!(connected.address, "1.2.3.4");
        assert_eq!(connected.ttl, 64, "the legacy fills in the default time to live");
        assert_eq!(connected.buffer, 32, "and the length of its 32 byte payload text");
        assert!(connected.fragment);

        assert_eq!(fallback(timed_out(), || None), timed_out());

        let unreachable = PingSend {
            status: 11003,
            ..timed_out()
        };
        assert_eq!(
            fallback(unreachable.clone(), || panic!("only a timeout is retried")),
            unreachable
        );
    }

    #[test]
    fn a_multi_string_list_is_split_at_the_nul_characters() {
        let text: Vec<u16> = "Ethernet\0Intel[R] Wi-Fi 6\0\0".encode_utf16().collect();
        assert_eq!(split_multi_sz(&text), ["Ethernet", "Intel[R] Wi-Fi 6"]);
        assert!(split_multi_sz(&[0, 0]).is_empty());
        assert!(split_multi_sz(&[]).is_empty());
    }

    /// A backend that counts what the pinger asks of it.
    #[derive(Default)]
    struct Counts {
        sends: AtomicUsize,
        resolves: AtomicUsize,
        running: AtomicUsize,
        most_running: AtomicUsize,
        hosts: Mutex<Vec<String>>,
    }

    struct Fake {
        counts: Arc<Counts>,
        online: bool,
        send_time: Duration,
        gate: Option<mpsc::Receiver<()>>,
    }

    impl PingBackend for Fake {
        fn online(&mut self) -> bool {
            self.online
        }

        fn resolve(&mut self, host: &str) -> Vec<String> {
            self.counts.resolves.fetch_add(1, Ordering::SeqCst);
            self.counts
                .hosts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(host.to_owned());
            vec!["9.9.9.9".to_owned(), "9.9.9.10".to_owned()]
        }

        fn send(&mut self, address: &str, _timeout_ms: u32) -> PingSend {
            let number = self.counts.sends.fetch_add(1, Ordering::SeqCst) + 1;
            let now = self.counts.running.fetch_add(1, Ordering::SeqCst) + 1;
            self.counts.most_running.fetch_max(now, Ordering::SeqCst);
            // After the first ping the gate decides when each next one ends.
            if number > 1
                && let Some(gate) = &self.gate
            {
                let _ = gate.recv();
            }
            thread::sleep(self.send_time);
            self.counts.running.fetch_sub(1, Ordering::SeqCst);
            PingSend {
                status: 0,
                address: address.to_owned(),
                round_trip: i64::try_from(number).unwrap_or(i64::MAX),
                fragment: true,
                buffer: 32,
                ttl: 64,
            }
        }
    }

    fn fake(counts: &Arc<Counts>, send_time: Duration, gate: Option<mpsc::Receiver<()>>) -> Box<Fake> {
        Box::new(Fake {
            counts: Arc::clone(counts),
            online: true,
            send_time,
            gate,
        })
    }

    fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if ready() {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for {what}");
    }

    fn reading(pinger: &Pinger) -> Option<PingReading> {
        pinger.latest()
    }

    #[test]
    fn the_pinger_never_runs_two_pings_at_once() {
        let counts = Arc::new(Counts::default());
        let pinger = Pinger::with_backend(
            "Bing",
            fake(&counts, Duration::from_millis(20), None),
            Duration::from_millis(1),
        );
        wait_until("five pings", || counts.sends.load(Ordering::SeqCst) >= 5);
        drop(pinger);
        assert_eq!(counts.most_running.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_slow_ping_never_blocks_a_reader_and_the_reading_is_the_newest_completed_one() {
        let counts = Arc::new(Counts::default());
        let (release, gate) = mpsc::channel();
        let pinger = Pinger::with_backend(
            "Bing",
            fake(&counts, Duration::ZERO, Some(gate)),
            Duration::from_millis(1),
        );
        wait_until("the first ping", || reading(&pinger).is_some_and(|r| r.sent.is_some()));
        // The second ping is stuck at the gate: reading is still instant and still the first result.
        wait_until("the second ping to start", || counts.sends.load(Ordering::SeqCst) >= 2);
        let started = Instant::now();
        let first = reading(&pinger).expect("a reading exists");
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "a read waits for no ping"
        );
        assert_eq!(first.sent.as_ref().map(|sent| sent.round_trip), Some(1));
        assert!(first.online);
        assert_eq!(first.host, "www.bing.com");

        release.send(()).expect("the pinger waits at the gate");
        wait_until("the second result", || {
            reading(&pinger).and_then(|r| r.sent).map(|sent| sent.round_trip) == Some(2)
        });
        drop(release);
        drop(pinger);
    }

    #[test]
    fn a_pc_with_no_resolvable_host_is_offline_and_is_never_pinged() {
        let counts = Arc::new(Counts::default());
        let mut backend = fake(&counts, Duration::ZERO, None);
        backend.online = false;
        let pinger = Pinger::with_backend("Bing", backend, Duration::from_millis(1));
        wait_until("an offline reading", || reading(&pinger).is_some());
        thread::sleep(Duration::from_millis(30));
        let offline = reading(&pinger).expect("a reading exists");
        assert!(!offline.online);
        assert!(offline.sent.is_none());
        assert_eq!(counts.sends.load(Ordering::SeqCst), 0);
        assert_eq!(counts.resolves.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn the_first_address_is_resolved_once_until_the_host_changes() {
        let counts = Arc::new(Counts::default());
        let pinger = Pinger::with_backend("Bing", fake(&counts, Duration::ZERO, None), Duration::from_millis(1));
        wait_until("four pings", || counts.sends.load(Ordering::SeqCst) >= 4);
        assert_eq!(counts.resolves.load(Ordering::SeqCst), 1, "the address is cached");
        let first = reading(&pinger).and_then(|r| r.sent).expect("a ping was sent");
        assert_eq!(first.address, "9.9.9.9", "the first address of the host");

        pinger.set_host("Google");
        wait_until("the new host", || {
            reading(&pinger).is_some_and(|r| r.host == "www.google.com")
        });
        assert_eq!(counts.resolves.load(Ordering::SeqCst), 2);
        let hosts = counts.hosts.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert_eq!(hosts, ["www.bing.com", "www.google.com"]);
    }

    #[test]
    fn a_key_outside_the_list_pings_nothing() {
        let counts = Arc::new(Counts::default());
        let pinger = Pinger::with_backend(
            "evil.example",
            fake(&counts, Duration::ZERO, None),
            Duration::from_millis(1),
        );
        wait_until("a reading", || reading(&pinger).is_some());
        thread::sleep(Duration::from_millis(30));
        let nothing = reading(&pinger).expect("a reading exists");
        assert!(nothing.sent.is_none());
        assert!(nothing.host.is_empty());
        assert_eq!(counts.sends.load(Ordering::SeqCst), 0);
        assert_eq!(counts.resolves.load(Ordering::SeqCst), 0);
    }

    #[cfg(windows)]
    #[test]
    fn the_interfaces_of_this_machine_can_be_listed_and_read() {
        let list = super::adapters().expect("the counters are listed");
        let Some(first) = list.first() else {
            return;
        };
        let mut sampler = super::ThroughputSampler::new(first).expect("the counters open");
        thread::sleep(Duration::from_millis(300));
        let (sent, received) = sampler.read().expect("the counters are read");
        assert!(sent >= 0.0 && received >= 0.0);
        assert!(
            super::ThroughputSampler::new(r"x)\Processor(_Total").is_err(),
            "a path is not an instance"
        );
    }
}

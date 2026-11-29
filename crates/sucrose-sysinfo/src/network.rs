//! The Network group and the network rule (PERF-07, WAPI-03): the legacy ping of a fixed host list, the throughput
//! counters of one adapter and the legacy `GetNetworkInfo` object. Nothing here runs unless a rule or a page asks (D-24):
//! the [`Pinger`] and the [`ThroughputSampler`] are made by the caller when needed and end when dropped.

use std::{
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use crate::SysInfoError;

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
    let _ = key;
    None
}

/// The adapter that is measured: the stored one when the machine lists it, else the first listed one (the legacy
/// auto-fill). The flag is true when the stored name was empty or unknown, so the choice has to be saved. `None` when the machine
/// lists no adapter.
#[must_use]
pub fn resolve_network_adapter(stored: &str, adapters: &[String]) -> Option<(String, bool)> {
    let _ = (stored, adapters);
    None
}

/// The name .NET prints for an `IPStatus` value; an undefined value prints its number.
#[must_use]
pub fn status_name(status: i32) -> String {
    let _ = status;
    String::new()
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

impl PingSend {
    /// Whether the host answered.
    #[must_use]
    pub fn answered(&self) -> bool {
        self.status == STATUS_SUCCESS
    }

    /// The legacy object: `ResultText`, `Result`, `Address`, `RoundTrip`, `Fragment`, `Buffer`, `Ttl` (the status is the enum's number, as
    /// Newtonsoft writes it).
    #[must_use]
    pub fn json(&self) -> Value {
        json!({})
    }
}

/// What the legacy does with an echo that timed out (`PingExtension.Send`): a TCP connect to port 80 is tried, and one that
/// connects counts as an answer with the time it took (the legacy fills in the default time to live and the length of
/// its payload text); any other status is kept as it is.
#[must_use]
pub fn fallback(echo: PingSend, connect: impl FnOnce() -> Option<i64>) -> PingSend {
    let _ = connect;
    echo
}

/// Splits a multi-string buffer (strings separated by NUL, ended by an empty string) into its strings.
#[must_use]
pub fn split_multi_sz(buffer: &[u16]) -> Vec<String> {
    let _ = buffer;
    Vec::new()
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

impl Pinger {
    /// Starts a pinger for the host with the legacy key `key` on the real network.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`] on an OS without a provider; [`SysInfoError::Os`] when the thread cannot start.
    pub fn start(key: &str) -> Result<Self, SysInfoError> {
        let _ = key;
        Err(SysInfoError::Unsupported("ping"))
    }

    /// Starts a pinger on `backend`, which cycles every `interval` after the last echo ended.
    #[must_use]
    pub fn with_backend(key: &str, backend: Box<dyn PingBackend>, interval: Duration) -> Self {
        let _ = (key, backend, interval);
        let (stop, _stopped) = mpsc::channel::<()>();
        let _ = thread::Builder::new();
        Self {
            latest: Arc::default(),
            key: Arc::default(),
            stop: Some(stop),
        }
    }

    /// Another host: the next cycle resolves its address and pings it.
    pub fn set_host(&self, key: &str) {
        let _ = key;
    }

    /// The newest completed reading, `None` before the first cycle ended. Never waits for a ping.
    #[must_use]
    pub fn latest(&self) -> Option<PingReading> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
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
        assert_eq!(
            resolve_network_adapter("Wi-Fi", &list),
            Some(("Wi-Fi".to_owned(), false))
        );
        assert_eq!(resolve_network_adapter("", &list), Some(("Ethernet".to_owned(), true)));
        assert_eq!(
            resolve_network_adapter("Unplugged", &list),
            Some(("Ethernet".to_owned(), true))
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
}

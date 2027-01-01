//! The one connection to an address of the home network, and what macOS says of it (06-71, D-18, D-65 (8)). It is a
//! part of `local_net.rs`. macOS has no call that tells whether a program may reach the local network; Apple's TN3179
//! names one way to see a refusal: a connection of Network.framework that waits while its path is unsatisfied for the
//! reason "local network denied". The connection carries no data: it is closed as soon as it is made, as soon as the
//! network answered, or after [`LIMIT`]; after "denied" it is looked at once more, [`SECOND_LOOK`] later.
//!
//! The functions are those of Apple's C interface, declared here by hand. Network.framework's objects are counted by
//! references: what a `create` or `copy` function returns is owned by the caller and released once. The state handler
//! is a block the connection copies and calls on the queue set for it, one call at a time; after `cancel` it is called
//! for the last time with the state "cancelled", and only then the connection is released.
//!
//! [`SECOND_LOOK`]: super::SECOND_LOOK

use std::{
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use block2::{Block, RcBlock};
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSOperatingSystemVersion, NSProcessInfo};

use super::{BlockWatch, Next, Sign};

/// How long a connection waits for a first answer.
const LIMIT: Duration = Duration::from_secs(30);
/// Added to the wait for the second look, so that no clock rounds it to less than [`super::SECOND_LOOK`].
const MARGIN: Duration = Duration::from_millis(250);

/// `nw_connection_state_t` (connection.h): the states this file acts on.
const WAITING: i32 = 1;
const READY: i32 = 3;
const FAILED: i32 = 4;
const CANCELLED: i32 = 5;
/// `nw_path_status_t` (path.h).
const SATISFIED: i32 = 1;
const UNSATISFIED: i32 = 2;
/// `nw_path_unsatisfied_reason_local_network_denied` of `nw_path_unsatisfied_reason_t` (Network.framework, path.h);
/// the test `the_reason_number_is_the_one_of_the_sdk` reads it from the SDK.
const LOCAL_NETWORK_DENIED: i32 = 3;

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    /// `nw_endpoint_t nw_endpoint_create_host(const char *hostname, const char *port)`: owned by the caller, or null.
    fn nw_endpoint_create_host(hostname: *const c_char, port: *const c_char) -> *mut c_void;

    /// `nw_parameters_t nw_parameters_create_secure_tcp(configure_tls, configure_tcp)`: both are blocks; owned by the
    /// caller, or null.
    fn nw_parameters_create_secure_tcp(configure_tls: *const c_void, configure_tcp: *const c_void) -> *mut c_void;

    /// `NW_PARAMETERS_DISABLE_PROTOCOL`: the block that leaves a protocol out.
    static _nw_parameters_configure_protocol_disable: *const c_void;

    /// `NW_PARAMETERS_DEFAULT_CONFIGURATION`: the block that takes a protocol as it is.
    static _nw_parameters_configure_protocol_default_configuration: *const c_void;

    /// `nw_connection_t nw_connection_create(endpoint, parameters)`: owned by the caller, or null.
    fn nw_connection_create(endpoint: *mut c_void, parameters: *mut c_void) -> *mut c_void;

    /// `void nw_connection_set_queue(connection, dispatch_queue_t queue)`: where the handler is called.
    fn nw_connection_set_queue(connection: *mut c_void, queue: &DispatchQueue);

    /// `void nw_connection_set_state_changed_handler(connection, ^(nw_connection_state_t, nw_error_t))`.
    fn nw_connection_set_state_changed_handler(connection: *mut c_void, handler: &Block<dyn Fn(i32, *mut c_void)>);

    fn nw_connection_start(connection: *mut c_void);

    fn nw_connection_cancel(connection: *mut c_void);

    /// `nw_path_t nw_connection_copy_current_path(connection)`: owned by the caller, or null.
    fn nw_connection_copy_current_path(connection: *mut c_void) -> *mut c_void;

    /// `nw_path_status_t nw_path_get_status(path)`.
    fn nw_path_get_status(path: *mut c_void) -> i32;

    /// `nw_path_unsatisfied_reason_t nw_path_get_unsatisfied_reason(path)`, macOS 11 and newer.
    fn nw_path_get_unsatisfied_reason(path: *mut c_void) -> i32;

    /// `void nw_release(void *obj)`.
    fn nw_release(object: *mut c_void);
}

/// A reference to an object of Network.framework that this process owns, released when dropped.
struct Object(NonNull<c_void>);

impl Object {
    /// Takes over what a `create` or `copy` function returned; `None` for null.
    fn owned(object: *mut c_void) -> Option<Self> {
        NonNull::new(object).map(Self)
    }

    fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: the one reference this value owns (a Create or Copy result), given back once.
        unsafe { nw_release(self.as_ptr()) };
    }
}

/// A connection, cancelled and then released when dropped.
struct Connection(Object);

impl Connection {
    fn cancel(&self) {
        // SAFETY: a live connection, which this value owns; cancelling a cancelled one does nothing.
        unsafe { nw_connection_cancel(self.0.as_ptr()) };
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // The reference itself goes with the field, after this.
        self.cancel();
    }
}

// SAFETY: the objects of Network.framework may be used and released on any thread. This one is reached only through the
// lock of its `Look`.
unsafe impl Send for Connection {}

/// One look: its connection, what was seen of it and who waits for the answer.
struct Look {
    connection: Option<Connection>,
    watch: BlockWatch,
    /// `None` once the answer is given.
    done: Option<Box<dyn FnOnce(Sign) + Send>>,
}

fn lock(look: &Mutex<Look>) -> MutexGuard<'_, Look> {
    look.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Looks whether macOS keeps Sucrose from `port` of `host` and hands `done` the answer, on another thread or, where
/// macOS asks nothing about the local network, before this returns.
pub(super) fn look(host: &str, port: u16, done: Box<dyn FnOnce(bool) + Send>) {
    if !asks_for_the_local_network() {
        done(false);
        return;
    }
    connect(host, port, Box::new(move |sign| done(sign == Sign::Denied)));
}

/// Whether this macOS asks before a program reaches the local network: 15 and newer.
fn asks_for_the_local_network() -> bool {
    let since = NSOperatingSystemVersion {
        majorVersion: 15,
        minorVersion: 0,
        patchVersion: 0,
    };
    autoreleasepool(|_| NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(since))
}

/// Opens the one connection and hands `done` the sign that decided: [`Sign::Denied`] only when it lasted. Nothing waits
/// for it.
fn connect(host: &str, port: u16, done: Box<dyn FnOnce(Sign) + Send>) {
    autoreleasepool(|_| {
        let Some(connection) = new_connection(host, port) else {
            done(Sign::Unknown);
            return;
        };
        let raw = connection.0.as_ptr();
        // A serial queue of its own: the calls of the handler and the two timers never run side by side.
        let queue = DispatchQueue::new("dev.sucrose.local-network", None);
        let look = Arc::new(Mutex::new(Look {
            connection: None,
            watch: BlockWatch::default(),
            done: Some(done),
        }));
        let handler = {
            let (look, queue) = (Arc::clone(&look), queue.clone());
            RcBlock::new(move |state: i32, _error: *mut c_void| {
                let sign = match state {
                    READY => Sign::Ready,
                    FAILED => Sign::Refused,
                    WAITING => path_sign(&look),
                    CANCELLED => {
                        // The last call of the handler: the reference goes now, outside the lock.
                        let connection = lock(&look).connection.take();
                        drop(connection);
                        return;
                    }
                    _ => return,
                };
                if let Some(after) = seen(&look, sign) {
                    let again = Arc::clone(&look);
                    later(&queue, after + MARGIN, move || {
                        let sign = path_sign(&again);
                        let _ = seen(&again, sign);
                    });
                }
            })
        };
        // SAFETY: a live connection that was not started: its queue and its handler are set before the start, as
        // Network.framework asks. The block is on the heap and the connection copies it; what it holds is reached
        // through a lock or belongs to the queue.
        unsafe {
            nw_connection_set_queue(raw, &queue);
            nw_connection_set_state_changed_handler(raw, &handler);
        }
        // Before the start, so that every call of the handler finds it.
        lock(&look).connection = Some(connection);
        let limit = Arc::clone(&look);
        later(&queue, LIMIT, move || {
            // After "denied" the second look decides.
            if !lock(&limit).watch.saw_denied() {
                let _ = seen(&limit, Sign::TimedOut);
            }
        });
        // SAFETY: a live connection, which the look owns until its handler is told that it is cancelled, and nothing
        // cancels it before it is started.
        unsafe { nw_connection_start(raw) };
    });
}

/// A TCP connection without TLS to `port` of `host`, not started yet.
fn new_connection(host: &str, port: u16) -> Option<Connection> {
    let host = CString::new(host).ok()?;
    let port = CString::new(port.to_string()).ok()?;
    // SAFETY: two NUL-terminated strings, which the call copies.
    let endpoint = Object::owned(unsafe { nw_endpoint_create_host(host.as_ptr(), port.as_ptr()) })?;
    // SAFETY: the two constants are blocks of Network.framework made for this call, set before any code of the process
    // runs and never written: no TLS, and TCP as it is.
    let parameters = Object::owned(unsafe {
        nw_parameters_create_secure_tcp(
            _nw_parameters_configure_protocol_disable,
            _nw_parameters_configure_protocol_default_configuration,
        )
    })?;
    // SAFETY: a live endpoint and live parameters, which the connection keeps references of its own to.
    let connection = Object::owned(unsafe { nw_connection_create(endpoint.as_ptr(), parameters.as_ptr()) })?;
    Some(Connection(connection))
}

/// What the path of the connection tells now, of a connection that waits.
fn path_sign(look: &Mutex<Look>) -> Sign {
    let state = lock(look);
    let Some(connection) = &state.connection else {
        return Sign::Unknown;
    };
    // SAFETY: a live connection; the result is null or a path the caller owns.
    let Some(path) = Object::owned(unsafe { nw_connection_copy_current_path(connection.0.as_ptr()) }) else {
        return Sign::Unknown;
    };
    // SAFETY: a live path.
    match unsafe { nw_path_get_status(path.as_ptr()) } {
        // The route is there: what keeps the connection waiting is an answer of the network.
        SATISFIED => Sign::Refused,
        // SAFETY: a live path.
        UNSATISFIED if unsafe { nw_path_get_unsatisfied_reason(path.as_ptr()) } == LOCAL_NETWORK_DENIED => Sign::Denied,
        _ => Sign::Unknown,
    }
}

/// Feeds `sign` to the watch of `look`. Gives the answer and cancels the connection when it is decided; returns how long
/// to wait when the connection is to be looked at again.
fn seen(look: &Mutex<Look>, sign: Sign) -> Option<Duration> {
    let mut state = lock(look);
    // Answered already: a late call of the handler or a timer.
    state.done.as_ref()?;
    match state.watch.see(sign, Instant::now()) {
        Next::Wait => None,
        Next::LookAgain(after) => Some(after),
        Next::Blocked | Next::NotBlocked => {
            let done = state.done.take();
            if let Some(connection) = &state.connection {
                connection.cancel();
            }
            drop(state);
            if let Some(done) = done {
                done(sign);
            }
            None
        }
    }
}

/// Runs `work` on `queue` after `after`.
fn later(queue: &DispatchQueue, after: Duration, work: impl FnOnce() + Send + 'static) {
    // Neither fails for a wait of seconds.
    let _ = queue.after(DispatchTime::try_from(after).unwrap_or(DispatchTime::NOW), work);
}

#[cfg(test)]
mod tests {
    use std::{net::TcpListener, path::Path, process::Command, sync::mpsc};

    use super::*;
    use crate::local_net::tests::enumerator;

    /// What the real connection says about `port` of this machine, or `None` after 5 s without an answer.
    fn answered(port: u16) -> Option<Sign> {
        let (sender, answers) = mpsc::channel();
        connect(
            "127.0.0.1",
            port,
            Box::new(move |sign| {
                let _ = sender.send(sign);
            }),
        );
        answers.recv_timeout(Duration::from_secs(5)).ok()
    }

    #[test]
    fn the_reason_number_is_the_one_of_the_sdk() {
        let shown = Command::new("xcrun")
            .arg("--show-sdk-path")
            .output()
            .expect("xcrun runs");
        assert!(
            shown.status.success(),
            "no SDK: {}",
            String::from_utf8_lossy(&shown.stderr)
        );
        let sdk = String::from_utf8_lossy(&shown.stdout);
        let path = Path::new(sdk.trim()).join("System/Library/Frameworks/Network.framework/Headers/path.h");
        let header =
            std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        let found: Vec<&str> = header
            .lines()
            .filter(|line| {
                ["_reason", "nw_path_status", "typedef", "enum"]
                    .iter()
                    .any(|part| line.contains(part))
            })
            .collect();

        for (name, number) in [
            ("nw_path_unsatisfied_reason_local_network_denied", LOCAL_NETWORK_DENIED),
            ("nw_path_status_satisfied", SATISFIED),
            ("nw_path_status_unsatisfied", UNSATISFIED),
        ] {
            assert_eq!(
                enumerator(&header, name),
                Some(i64::from(number)),
                "{name} in {}:\n{}",
                path.display(),
                found.join("\n")
            );
        }
    }

    #[test]
    fn a_reachable_and_a_closed_port_are_no_block() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let reachable = listener.local_addr().expect("its address").port();
        assert_eq!(answered(reachable), Some(Sign::Ready));
        // The connection was a real one: the listener has it.
        listener.accept().expect("the connection of the test");

        let closed = {
            let gone = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
            gone.local_addr().expect("its address").port()
        };
        let sign = answered(closed);
        assert!(matches!(sign, Some(Sign::Refused | Sign::Unknown)), "{sign:?}");

        // The way in that the service takes, with its test of the macOS version.
        let (sender, answers) = mpsc::channel();
        look(
            "127.0.0.1",
            reachable,
            Box::new(move |blocked| {
                let _ = sender.send(blocked);
            }),
        );
        assert_eq!(answers.recv_timeout(Duration::from_secs(5)), Ok(false));
    }
}

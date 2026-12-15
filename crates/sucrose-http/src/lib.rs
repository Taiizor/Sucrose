//! The one HTTP client of Sucrose (SEC-01, D-40).
//!
//! Every request Sucrose's own code makes goes through [`Client`]: the prerequisite download of the service, the
//! engine fetch of `cargo xtask fetch-engines`, and, in later rounds, the store, the update check and the report upload.
//! This is the only crate that names `ureq` (a policy test keeps it that way), so the rules below hold everywhere:
//!
//! - the certificate chain is validated against the operating system's trusted roots ([`ureq::tls::RootCerts::PlatformVerifier`],
//!   so company and antivirus roots work); nothing here switches validation off (policy test);
//! - only `https` addresses are fetched, and a redirect to anything else is refused before a connection is made;
//!   redirects are followed by this crate, in order, up to [`MAX_REDIRECTS`];
//! - rustls speaks TLS 1.2 and 1.3 only: SSL 2, SSL 3, TLS 1.0 and TLS 1.1 do not exist in this stack;
//! - every call has a byte cap that is counted on the bytes read (never trusted from `Content-Length`), and timeouts on
//!   the name lookup, on connecting and on every read;
//! - a write ([`Client::post_json`], the Soferity posts and the theme upload [`Client::post_file`] of [`soferity`]) goes through the same address policy, is never retried (a
//!   second try could double it) and ends after [`POST_TIMEOUT`], so a server that does not answer never holds the caller long;
//! - a whole request, body included, may take [`TOTAL_TIMEOUT`]; a download may take as long as its cap needs at
//!   [`MIN_BYTES_PER_SECOND`] (64 KiB/s, the slowest average rate a download is given time for) when that is longer, so a
//!   large file on a slow line still arrives and no call runs without an end;
//! - the `User-Agent` is `General.UserAgent` only when it matches the pattern the Soferity server checks
//!   (digits, dots and fixed words, so no user name or path can be in it), else [`DEFAULT_USER_AGENT`].
//!
//! Agent-level calls: the agent carries [`TOTAL_TIMEOUT`], so a request with that total is sent with the agent's own config
//! (an agent-level call, in ureq's words). That is every `get_bytes`, and a `download_to` whose cap needs no more time than
//! that at [`MIN_BYTES_PER_SECOND`] (a cap of 112 MiB or less). Only a download that gets a longer total carries a config of
//! its own (a request-level call), which differs in the total time alone. ureq 3.5 treats the two differently: an
//! agent-level call builds the rustls client config (the platform verifier and the store of TLS sessions) on the first TLS
//! connection and the agent keeps it; a request-level call never fills that cache: it uses the cached value when there is
//! one and the TLS settings are the same, and builds a new one for each new connection when there is none. So a client that
//! has made one agent-level call sets TLS up once, for its larger downloads too; a client that only makes downloads with a
//! larger cap (the installer download of the service, 128 MiB) sets it up once per new connection, a few times per download.
//!
//! Test seam (D-03): with the cargo feature `test-support` (dev-dependencies only, enforced by `tests/policy.rs`),
//! `Client::for_test` builds a client that fetches plain `http` from one `127.0.0.1` origin and nothing else, and directly:
//! it uses no proxy, whatever the proxy variables of the machine say. No app flag, setting or environment variable reaches it.
//!
//! Proxy: ureq takes a proxy from `ALL_PROXY`, `HTTPS_PROXY` or `HTTP_PROXY` (`NO_PROXY` lists the exceptions), so today a user
//! behind a proxy sets `HTTPS_PROXY`. The system proxy of Windows, which the C# app used, is not read: the pinned ureq can
//! read a static one through its cargo feature `win-system-proxy`, and the workspace does not turn that feature on. Whether
//! to turn it on is an open choice that waits for the maintainer (docs/FEATURES.md, "Legacy problems not to carry over").

use std::{
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    net::ToSocketAddrs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub mod analytic;
pub mod soferity;

use ureq::{
    Agent, Body, RequestBuilder, SendBody,
    http::{Response, Uri},
    tls::{RootCerts, TlsConfig},
    typestate::WithoutBody,
};

/// The `General.UserAgent` default of the C# app (equal to `sucrose_config::model::DEFAULT_USER_AGENT`, tested).
pub const DEFAULT_USER_AGENT: &str = "Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit";

/// How long the name lookup may take, and how long connecting after it (TCP and the TLS handshake): each has this budget.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// How long one read of the response may wait for the next bytes.
pub const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// How long one whole request, body included, may take; a download gets more when its cap needs more at
/// [`MIN_BYTES_PER_SECOND`].
pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// The slowest average rate a download is given time for: 64 KiB/s (about 0.5 Mbit/s). A download may take the time its cap
/// needs at this rate, and at least [`TOTAL_TIMEOUT`]: about 34 minutes for the 128 MiB cap of an installer and about 4.5
/// hours for a 1 GiB cap.
pub const MIN_BYTES_PER_SECOND: u64 = 64 * 1024;

/// How long one write (a POST) may take, body and answer included: a post is a few hundred bytes, so a server that holds it
/// longer is treated as not answering and the caller goes on.
pub const POST_TIMEOUT: Duration = Duration::from_secs(20);

/// The most redirects a request follows; the next one is an error.
pub const MAX_REDIRECTS: u32 = 3;

/// How often a download reports its progress.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// The waits before the second and the third try of a GET that could not connect.
const RETRY_WAITS: &[Duration] = &[Duration::from_secs(1), Duration::from_secs(3)];

/// The size of one read of a download.
const READ_CHUNK: usize = 64 * 1024;

/// How long a resumable download may take as a whole (its stall time, cap and cancel flag are what end it in practice).
const RESUMABLE_TOTAL: Duration = Duration::from_secs(24 * 60 * 60);

/// How often a resumable download looks at its cancel flag and its stall time while no byte arrives.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// How often a resumable download asks for its rate limit again.
const LIMIT_EVERY: Duration = Duration::from_secs(1);

/// The progress callback of a download: bytes received and bytes expected, when known.
pub type Progress<'a> = &'a mut dyn FnMut(u64, Option<u64>);

/// What went wrong, for the callers that show "broken" and "unknown" differently (D-37).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The network is not reachable or the host name does not resolve (or the connection timed out).
    Unreachable,
    /// The TLS handshake or the certificate check failed.
    Tls,
    /// The server answered with this status (a 3xx without a usable Location is reported the same way).
    Status(u16),
    /// The body is larger than the caller's cap.
    TooLarge,
    /// The caller stopped the download.
    Cancelled,
    /// The address is not https (or, in a test client, not the allowed origin), also after a redirect.
    Insecure,
    /// A resumable download received no byte for the stall time.
    Stalled,
    /// Anything else: a broken connection while reading, too many redirects, a file that cannot be written.
    Io,
}

/// A request that did not produce a body.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    /// The network is not reachable or the host does not resolve.
    #[error("the host could not be reached: {0}")]
    Unreachable(String),
    /// The TLS handshake or the certificate check failed.
    #[error("the secure connection could not be established: {0}")]
    Tls(String),
    /// The server answered with an error status.
    #[error("the server answered with status {0}")]
    Status(u16),
    /// The body is larger than the cap.
    #[error("the body is larger than the allowed {cap} bytes")]
    TooLarge {
        /// The cap the caller gave.
        cap: u64,
    },
    /// The caller stopped the download.
    #[error("the download was cancelled")]
    Cancelled,
    /// The address (or a redirect target) is not allowed.
    #[error("the address is not allowed: {0}")]
    Insecure(String),
    /// A resumable download received no byte for the stall time.
    #[error("the download received no data for too long")]
    Stalled,
    /// A broken connection, too many redirects or a file problem.
    #[error("{0}")]
    Io(String),
}

impl HttpError {
    /// The class of the error.
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        match self {
            Self::Unreachable(_) => ErrorKind::Unreachable,
            Self::Tls(_) => ErrorKind::Tls,
            Self::Status(code) => ErrorKind::Status(*code),
            Self::TooLarge { .. } => ErrorKind::TooLarge,
            Self::Cancelled => ErrorKind::Cancelled,
            Self::Insecure(_) => ErrorKind::Insecure,
            Self::Stalled => ErrorKind::Stalled,
            Self::Io(_) => ErrorKind::Io,
        }
    }
}

/// Whether `user_agent` matches the pattern the Soferity server checks:
/// `^Sucrose/([\d.]+) \((?:Windows NT ([\d.]+); )?Wallpaper Engine\) SucroseWebKit$` (legacy `Readonly.cs`), without a regex crate.
#[must_use]
pub fn is_valid_user_agent(user_agent: &str) -> bool {
    let Some(rest) = user_agent.strip_prefix("Sucrose/") else {
        return false;
    };
    let Some((version, rest)) = rest.split_once(" (") else {
        return false;
    };
    let digits_dots = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.');
    if !digits_dots(version) {
        return false;
    }
    let Some(inner) = rest.strip_suffix(") SucroseWebKit") else {
        return false;
    };
    match inner.strip_prefix("Windows NT ") {
        Some(tail) => tail.strip_suffix("; Wallpaper Engine").is_some_and(digits_dots),
        None => inner == "Wallpaper Engine",
    }
}

/// Which addresses a client fetches.
#[derive(Debug, Clone)]
enum Policy {
    /// The product: https only.
    Https,
    /// Tests: plain http to this origin (`http://127.0.0.1:<port>`) only.
    #[cfg(any(test, feature = "test-support"))]
    Origin(String),
}

/// The shared HTTP client. Cloning is cheap and the clones share one connection pool, so one client serves every thread of a
/// process; each process builds its own with the same policy.
#[derive(Debug, Clone)]
pub struct Client {
    agent: Agent,
    policy: Policy,
    retry_waits: &'static [Duration],
}

impl Client {
    /// The product client. `user_agent` is `General.UserAgent`; it is sent only when [`is_valid_user_agent`] accepts it,
    /// else [`DEFAULT_USER_AGENT`] is.
    #[must_use]
    pub fn new(user_agent: Option<&str>) -> Self {
        Self::build(user_agent, Policy::Https, RETRY_WAITS)
    }

    /// A client for tests (D-03): plain http, to `base_url` (`http://127.0.0.1:<port>`) only, with short retry waits.
    ///
    /// # Panics
    ///
    /// When `base_url` is not an `http://127.0.0.1:<port>` origin.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn for_test(base_url: &str) -> Self {
        Self::for_test_with_user_agent(base_url, None)
    }

    /// [`Client::for_test`] with a `General.UserAgent` value, to test the header.
    ///
    /// # Panics
    ///
    /// When `base_url` is not an `http://127.0.0.1:<port>` origin.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn for_test_with_user_agent(base_url: &str, user_agent: Option<&str>) -> Self {
        let origin = base_url.trim_end_matches('/');
        let port = origin.strip_prefix("http://127.0.0.1:");
        assert!(
            port.is_some_and(|port| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit())),
            "a test client only allows http://127.0.0.1:<port>"
        );
        const TEST_WAITS: &[Duration] = &[Duration::from_millis(10), Duration::from_millis(30)];
        Self::build(user_agent, Policy::Origin(origin.to_owned()), TEST_WAITS)
    }

    fn build(user_agent: Option<&str>, policy: Policy, retry_waits: &'static [Duration]) -> Self {
        let user_agent = user_agent
            .filter(|value| is_valid_user_agent(value))
            .unwrap_or(DEFAULT_USER_AGENT);
        let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
        let config = Agent::config_builder()
            .tls_config(tls)
            .https_only(matches!(policy, Policy::Https))
            .user_agent(user_agent)
            // ureq's connect budget starts after the name lookup, so the lookup gets its own.
            .timeout_resolve(Some(CONNECT_TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            // The total of an agent-level call; `request` sets another total on the request itself.
            .timeout_global(Some(TOTAL_TIMEOUT))
            // Redirects are followed by this crate so every hop meets the address policy (and a test can prove it).
            .max_redirects(0)
            .http_status_as_error(false);
        // ureq takes a proxy from ALL_PROXY, HTTPS_PROXY or HTTP_PROXY, also for 127.0.0.1. The product client keeps that; a
        // test client talks to its fixture server directly, so its tests do not depend on the machine they run on.
        #[cfg(any(test, feature = "test-support"))]
        let config = if matches!(policy, Policy::Origin(_)) {
            config.proxy(None)
        } else {
            config
        };
        let agent: Agent = config.build().into();
        Self {
            agent,
            policy,
            retry_waits,
        }
    }

    /// GETs `url` and returns the body. A body of more than `cap` bytes is [`ErrorKind::TooLarge`]; exactly `cap` is fine and an
    /// empty body is empty bytes. A request that cannot connect is tried twice more, after 1 s and 3 s.
    ///
    /// # Errors
    ///
    /// An [`HttpError`] of the class that says what happened.
    pub fn get_bytes(&self, url: &str, cap: u64) -> Result<Vec<u8>, HttpError> {
        let mut waits = self.retry_waits.iter();
        loop {
            match self.get_bytes_once(url, cap) {
                // Only a failure to connect is tried again: no byte has arrived, so nothing can be doubled.
                Err(error) if error.kind() == ErrorKind::Unreachable => match waits.next() {
                    Some(wait) => {
                        tracing::debug!(%error, "the request could not connect, trying again");
                        thread::sleep(*wait);
                    }
                    None => return Err(error),
                },
                other => return other,
            }
        }
    }

    fn get_bytes_once(&self, url: &str, cap: u64) -> Result<Vec<u8>, HttpError> {
        read_body(self.open(url, TOTAL_TIMEOUT)?, cap)
    }

    /// POSTs `body` as JSON (`Content-Type: application/json; charset=utf-8`) to `url` and returns the answer's body. The address
    /// must pass the same policy as a GET (https only). A write is never tried again, not even after a failed connection: the
    /// server may have taken it, and nothing here makes a post safe to double. A redirect is not followed. An answer of more than
    /// `cap` bytes is [`ErrorKind::TooLarge`], any status outside 200 to 299 is [`ErrorKind::Status`], and the whole request ends
    /// after [`POST_TIMEOUT`].
    ///
    /// # Errors
    ///
    /// An [`HttpError`] of the class that says what happened.
    pub fn post_json(&self, url: &str, body: &[u8], cap: u64) -> Result<Vec<u8>, HttpError> {
        self.post_json_with_status(url, body, cap).map(|(_, bytes)| bytes)
    }

    /// [`Client::post_json`] that also returns the status the server answered (a 2xx), for a caller that logs it.
    ///
    /// # Errors
    ///
    /// An [`HttpError`] of the class that says what happened.
    pub fn post_json_with_status(&self, url: &str, body: &[u8], cap: u64) -> Result<(u16, Vec<u8>), HttpError> {
        let uri = self.check(url)?;
        let response = self
            .agent
            .post(url)
            .config()
            .timeout_global(Some(POST_TIMEOUT))
            .build()
            .content_type("application/json; charset=utf-8")
            .send(body)
            .map_err(|error| classify(error, || lookup_fails(&uri)))?;
        let status = response.status().as_u16();
        if !(200..=299).contains(&status) {
            return Err(HttpError::Status(status));
        }
        read_body(response, cap).map(|bytes| (status, bytes))
    }

    /// POSTs one file as a hand-built `multipart/form-data` body (SEC-01; no ureq `multipart` feature, no crate): one part named `field`
    /// whose file name is `file_name` (quotes, backslashes and line breaks removed; a name that is not ASCII is also sent as
    /// `filename*=utf-8''<percent-encoded>`, as .NET's `MultipartFormDataContent` does) and whose `Content-Type` is `content_type`,
    /// after a boundary of random hex. The Content-Length is known in advance, so the file is streamed from disk and never held in
    /// memory. `progress` gets the bytes of the file sent and its size on the first bytes, at most four times a second after, and
    /// once at the end; `cancel` is looked at before the request and before every read. The address must pass the same policy as a
    /// GET (https only), a redirect is not followed, and the upload is never tried again, not even after a failed connection: the
    /// server may have taken it. The whole request may take [`TOTAL_TIMEOUT`]. An answer of more than `answer_cap` bytes is
    /// [`ErrorKind::TooLarge`] and any status outside 200 to 299 is [`ErrorKind::Status`].
    ///
    /// # Errors
    ///
    /// An [`HttpError`] of the class that says what happened; [`HttpError::Cancelled`] when `cancel` was set.
    #[allow(clippy::too_many_arguments, reason = "the parts of one multipart upload")]
    pub fn post_file(
        &self,
        url: &str,
        field: &str,
        file_name: &str,
        content_type: &str,
        path: &Path,
        answer_cap: u64,
        cancel: &AtomicBool,
        progress: Progress<'_>,
    ) -> Result<(u16, Vec<u8>), HttpError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(HttpError::Cancelled);
        }
        let uri = self.check(url)?;
        let read_error = |error: io::Error| HttpError::Io(format!("the file could not be read: {error}"));
        let file = File::open(path).map_err(read_error)?;
        let size = file.metadata().map_err(read_error)?.len();
        let boundary = boundary();
        let (head, tail) = multipart_frame(&boundary, field, file_name, content_type);
        let length = head.len() as u64 + size + tail.len() as u64;
        let mut body = UploadBody {
            head: Cursor::new(head),
            file,
            file_left: size,
            tail: Cursor::new(tail),
            size,
            cancel,
            progress,
            last_report: None,
            finished: false,
        };
        let result = self
            .agent
            .post(url)
            .content_type(format!("multipart/form-data; boundary={boundary}"))
            .header("Content-Length", length.to_string())
            .send(SendBody::from_reader(&mut body));
        if cancel.load(Ordering::SeqCst) {
            return Err(HttpError::Cancelled);
        }
        let response = result.map_err(|error| classify(error, || lookup_fails(&uri)))?;
        let status = response.status().as_u16();
        if !(200..=299).contains(&status) {
            return Err(HttpError::Status(status));
        }
        read_body(response, answer_cap).map(|bytes| (status, bytes))
    }

    /// GETs `url` into `dest` through `<dest>.part`, which is renamed on success and removed on any failure. `cancel` is looked at
    /// before the request and before every read; `progress` is called on the first bytes, at most every 250 ms after, and once at the
    /// end. A body of more than `cap` bytes, or shorter than a given `Content-Length`, fails. The whole download may take the time
    /// `cap` bytes need at [`MIN_BYTES_PER_SECOND`], and at least [`TOTAL_TIMEOUT`].
    ///
    /// # Errors
    ///
    /// An [`HttpError`] of the class that says what happened.
    pub fn download_to(
        &self,
        url: &str,
        dest: &Path,
        cap: u64,
        cancel: &AtomicBool,
        progress: Progress<'_>,
    ) -> Result<(), HttpError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(HttpError::Cancelled);
        }
        let response = self.open(url, download_total(cap))?;
        let total = response.body().content_length();
        if total.is_some_and(|total| total > cap) {
            return Err(HttpError::TooLarge { cap });
        }
        // A decoded body is not as long as the Content-Length of the encoded one, so the length is compared only without it.
        let encoded = response.headers().contains_key("content-encoding");
        let part = part_path(dest);
        let result = stream_to(
            response.into_body(),
            &part,
            cap,
            cancel,
            progress,
            total.filter(|_| !encoded),
        );
        match result {
            Ok(()) => fs::rename(&part, dest).map_err(|error| {
                let _ = fs::remove_file(&part);
                HttpError::Io(format!("the file could not be moved into place: {error}"))
            }),
            Err(error) => {
                let _ = fs::remove_file(&part);
                Err(error)
            }
        }
    }

    /// GETs `url` into `dest` through `<dest>.part` and continues what an earlier call left: a `.part` file that exists is asked for
    /// with `Range: bytes=<len>-`. A 206 whose `Content-Range` starts at that length is appended; a 200 starts the file again, and a
    /// 206 for another start is thrown away and the file is asked for again from zero. The part is renamed on success and stays after a
    /// failure that a later call can resume (a cut connection, a stall, a stop); a body over `cap` removes it. `cancel` is looked at
    /// every 100 ms and before every read; `progress` counts the bytes already on disk, like [`Client::download_to`].
    ///
    /// `limit` is the most bytes a second the download may use (`None`: no limit); it is asked again every second, so a change takes
    /// effect within one. The limit paces the writes, so the average rate never goes over it. A download that receives no byte for
    /// `stall` fails with [`HttpError::Stalled`]. The whole request may take 24 hours: a limited download needs time that
    /// [`MIN_BYTES_PER_SECOND`] does not give it, and the stall time, the cap and `cancel` are what end it.
    ///
    /// # Errors
    ///
    /// An [`HttpError`] of the class that says what happened.
    #[allow(
        clippy::too_many_arguments,
        reason = "one call carries the whole policy of a resumable, limited download"
    )]
    pub fn download_resumable(
        &self,
        url: &str,
        dest: &Path,
        cap: u64,
        cancel: &AtomicBool,
        progress: Progress<'_>,
        limit: &dyn Fn() -> Option<u64>,
        stall: Duration,
    ) -> Result<(), HttpError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(HttpError::Cancelled);
        }
        let part = part_path(dest);
        let mut offset = fs::metadata(&part).map_or(0, |meta| meta.len());
        if offset > cap {
            let _ = fs::remove_file(&part);
            offset = 0;
        }
        let (response, offset) = loop {
            let from = (offset > 0).then_some(offset);
            let response = match self.open_from(url, RESUMABLE_TOTAL, from) {
                Ok(response) => response,
                // The part is as long as the file or longer: nothing of it can be used.
                Err(HttpError::Status(416)) if from.is_some() => {
                    let _ = fs::remove_file(&part);
                    offset = 0;
                    continue;
                }
                Err(error) => return Err(error),
            };
            match (response.status().as_u16(), from) {
                (206, Some(start)) if content_range(&response).is_some_and(|range| range.start == start) => {
                    break (response, start);
                }
                (206, Some(_)) => {
                    tracing::debug!("the server answered for another offset, the download starts again");
                    drop(response);
                    let _ = fs::remove_file(&part);
                    offset = 0;
                }
                (206, None) => {
                    return Err(HttpError::Io(
                        "the server answered 206 to a request without Range".to_owned(),
                    ));
                }
                _ => break (response, 0),
            }
        };
        let range = content_range(&response);
        let length = response.body().content_length();
        // A decoded body is not as long as the Content-Length of the encoded one, so the length is compared only without it.
        let encoded = response.headers().contains_key("content-encoding");
        let total = if response.status().as_u16() == 206 {
            range
                .and_then(|range| range.total)
                .or_else(|| length.map(|length| offset + length))
        } else {
            length
        };
        let total = total.filter(|_| !encoded);
        if total.is_some_and(|total| total > cap) {
            let _ = fs::remove_file(&part);
            return Err(HttpError::TooLarge { cap });
        }
        let mut stream = Resumable {
            part: &part,
            offset,
            cap,
            total,
            cancel,
            limit,
            stall,
        };
        match stream.run(response.into_body(), progress) {
            Ok(()) => fs::rename(&part, dest).map_err(|error| {
                let _ = fs::remove_file(&part);
                HttpError::Io(format!("the file could not be moved into place: {error}"))
            }),
            Err(error) => {
                if matches!(error, HttpError::TooLarge { .. }) {
                    let _ = fs::remove_file(&part);
                }
                Err(error)
            }
        }
    }

    /// Sends the GET and follows redirects, each hop checked against the address policy; returns the 2xx response. `total` is
    /// how long a request of the chain may take, its body included (the budget runs on while the caller reads the body).
    fn open(&self, url: &str, total: Duration) -> Result<Response<Body>, HttpError> {
        self.open_from(url, total, None)
    }

    /// [`Client::open`] that asks for the bytes from `from` on when it is set; every hop of a redirect carries the header.
    fn open_from(&self, url: &str, total: Duration, from: Option<u64>) -> Result<Response<Body>, HttpError> {
        let mut current = url.to_owned();
        for followed in 0..=MAX_REDIRECTS {
            let uri = self.check(&current)?;
            let response = self
                .request(&current, total, from)
                .call()
                .map_err(|error| classify(error, || lookup_fails(&uri)))?;
            let status = response.status().as_u16();
            match status {
                200..=299 => return Ok(response),
                301 | 302 | 303 | 307 | 308 => {
                    if followed == MAX_REDIRECTS {
                        return Err(HttpError::Io(format!("more than {MAX_REDIRECTS} redirects")));
                    }
                    let next = response
                        .headers()
                        .get("location")
                        .and_then(|value| value.to_str().ok())
                        .and_then(|location| resolve(&uri, location))
                        .ok_or(HttpError::Status(status))?;
                    tracing::debug!(status, "following a redirect");
                    current = next;
                }
                other => return Err(HttpError::Status(other)),
            }
        }
        Err(HttpError::Io(format!("more than {MAX_REDIRECTS} redirects")))
    }

    /// The GET of `url` that may take `total`. The agent carries [`TOTAL_TIMEOUT`], so a request with that total is an
    /// agent-level call, the only kind that lets ureq keep the TLS setup of the agent; only another total is set on the
    /// request itself ("Agent-level calls" in the crate doc).
    fn request(&self, url: &str, total: Duration, from: Option<u64>) -> RequestBuilder<WithoutBody> {
        let request = self.agent.get(url);
        let request = match from {
            Some(start) => request.header("Range", format!("bytes={start}-")),
            None => request,
        };
        if total == TOTAL_TIMEOUT {
            request
        } else {
            request.config().timeout_global(Some(total)).build()
        }
    }

    /// Refuses an address the policy does not allow, before any connection is made.
    fn check(&self, url: &str) -> Result<Uri, HttpError> {
        let uri: Uri = url
            .parse()
            .map_err(|_| HttpError::Insecure("the address cannot be read".to_owned()))?;
        let allowed = match &self.policy {
            Policy::Https => uri.scheme_str() == Some("https") && uri.host().is_some_and(|host| !host.is_empty()),
            #[cfg(any(test, feature = "test-support"))]
            Policy::Origin(origin) => url
                .strip_prefix(origin.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/') || rest.starts_with('?')),
        };
        if allowed {
            Ok(uri)
        } else {
            Err(HttpError::Insecure(format!(
                "only https addresses are fetched (scheme {:?})",
                uri.scheme_str().unwrap_or("none")
            )))
        }
    }
}

/// A random boundary of 32 hex characters (two randomly keyed hashers, so no two uploads share one).
fn boundary() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let mut text = String::from("sucrose-");
    for _ in 0..2 {
        text.push_str(&format!("{:016x}", RandomState::new().build_hasher().finish()));
    }
    text
}

/// `value` as a header parameter: the characters that could end the quoted value or the line are removed.
fn header_text(value: &str) -> String {
    value
        .chars()
        .filter(|character| !matches!(character, '"' | '\\' | '\r' | '\n') && !character.is_control())
        .collect()
}

/// `text` percent-encoded byte by byte (UTF-8): only letters, digits and `-._~` stay, so the result is safe in a path segment and
/// is a valid RFC 8187 `ext-value`.
pub(crate) fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// The bytes before and after the file of a one-part multipart body.
fn multipart_frame(boundary: &str, field: &str, file_name: &str, content_type: &str) -> (Vec<u8>, Vec<u8>) {
    let name = header_text(file_name);
    let ascii: String = name.chars().map(|c| if c.is_ascii() { c } else { '_' }).collect();
    let mut disposition = format!("form-data; name=\"{}\"; filename=\"{ascii}\"", header_text(field));
    if !name.is_ascii() {
        disposition.push_str(&format!("; filename*=utf-8''{}", percent_encode(&name)));
    }
    let head = format!(
        "--{boundary}\r\nContent-Disposition: {disposition}\r\nContent-Type: {}\r\n\r\n",
        header_text(content_type)
    );
    (head.into_bytes(), format!("\r\n--{boundary}--\r\n").into_bytes())
}

/// The body of an upload: the head of the frame, the file, the tail. It counts the bytes of the file for the progress and stops
/// at the next read once the cancel flag is set.
struct UploadBody<'a> {
    head: Cursor<Vec<u8>>,
    file: File,
    file_left: u64,
    tail: Cursor<Vec<u8>>,
    size: u64,
    cancel: &'a AtomicBool,
    progress: Progress<'a>,
    last_report: Option<Instant>,
    finished: bool,
}

impl Read for UploadBody<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(io::Error::other("the upload was cancelled"));
        }
        let count = self.head.read(buffer)?;
        if count > 0 {
            return Ok(count);
        }
        if self.file_left > 0 {
            let wanted = usize::try_from(self.file_left).map_or(buffer.len(), |left| left.min(buffer.len()));
            let count = self.file.read(&mut buffer[..wanted])?;
            if count == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "the file got shorter while it was sent",
                ));
            }
            self.file_left -= count as u64;
            let sent = self.size - self.file_left;
            if self.file_left == 0 {
                if !self.finished {
                    self.finished = true;
                    (self.progress)(sent, Some(self.size));
                }
            } else if self.last_report.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) {
                self.last_report = Some(Instant::now());
                (self.progress)(sent, Some(self.size));
            }
            return Ok(count);
        }
        if !self.finished {
            // An empty file: nothing was read, so the end is reported here.
            self.finished = true;
            (self.progress)(self.size, Some(self.size));
        }
        self.tail.read(buffer)
    }
}

/// Reads the body of a 2xx response into memory, counting the bytes (never trusting `Content-Length`).
fn read_body(response: Response<Body>, cap: u64) -> Result<Vec<u8>, HttpError> {
    let total = response.body().content_length();
    if total.is_some_and(|total| total > cap) {
        return Err(HttpError::TooLarge { cap });
    }
    let mut body = response.into_body();
    let mut reader = body.with_config().limit(cap.saturating_add(1)).reader();
    let mut bytes = Vec::new();
    let mut buffer = vec![0_u8; READ_CHUNK];
    loop {
        let count = reader.read(&mut buffer).map_err(read_error)?;
        if count == 0 {
            return Ok(bytes);
        }
        if bytes.len() as u64 + count as u64 > cap {
            return Err(HttpError::TooLarge { cap });
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

/// The total time a download with this cap may take: the cap at [`MIN_BYTES_PER_SECOND`], and at least [`TOTAL_TIMEOUT`].
fn download_total(cap: u64) -> Duration {
    TOTAL_TIMEOUT.max(Duration::from_secs(cap / MIN_BYTES_PER_SECOND))
}

/// `<dest>.part`, appended to the whole file name.
fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// Copies the body into `part`, counting what is read.
fn stream_to(
    mut body: Body,
    part: &Path,
    cap: u64,
    cancel: &AtomicBool,
    progress: Progress<'_>,
    total: Option<u64>,
) -> Result<(), HttpError> {
    let write_error = |error: io::Error| HttpError::Io(format!("the file could not be written: {error}"));
    let mut reader = body.with_config().limit(cap.saturating_add(1)).reader();
    let mut out = File::create(part).map_err(write_error)?;
    let mut buffer = vec![0_u8; READ_CHUNK];
    let mut received = 0_u64;
    let mut last_report: Option<Instant> = None;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(HttpError::Cancelled);
        }
        let count = reader.read(&mut buffer).map_err(read_error)?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > cap {
            return Err(HttpError::TooLarge { cap });
        }
        out.write_all(&buffer[..count]).map_err(write_error)?;
        if last_report.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) {
            last_report = Some(Instant::now());
            progress(received, total);
        }
    }
    out.flush().map_err(write_error)?;
    drop(out);
    if total.is_some_and(|total| total != received) {
        return Err(HttpError::Io(format!("{received} of {total:?} bytes arrived")));
    }
    progress(received, total);
    Ok(())
}

/// What a 206 says about the bytes it holds (`Content-Range: bytes <start>-<end>/<total>`).
struct ContentRange {
    start: u64,
    total: Option<u64>,
}

fn content_range(response: &Response<Body>) -> Option<ContentRange> {
    let value = response.headers().get("content-range")?.to_str().ok()?;
    let (span, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, _end) = span.split_once('-')?;
    Some(ContentRange {
        start: start.trim().parse().ok()?,
        total: total.trim().parse().ok(),
    })
}

/// Reads the body in chunks and hands them over; an empty chunk is the end. It stops when the receiver is gone.
fn read_chunks(mut reader: impl Read, sender: &mpsc::SyncSender<io::Result<Vec<u8>>>) {
    loop {
        let mut chunk = vec![0_u8; READ_CHUNK];
        match reader.read(&mut chunk) {
            Ok(count) => {
                chunk.truncate(count);
                if sender.send(Ok(chunk)).is_err() || count == 0 {
                    return;
                }
            }
            Err(error) => {
                let _ = sender.send(Err(error));
                return;
            }
        }
    }
}

/// Spaces the writes of a limited download so the average rate stays under the limit.
struct Pacer<'a> {
    limit: &'a dyn Fn() -> Option<u64>,
    current: Option<u64>,
    read_at: Option<Instant>,
    /// The moment the next piece may be written.
    due: Instant,
}

impl<'a> Pacer<'a> {
    fn new(limit: &'a dyn Fn() -> Option<u64>) -> Self {
        Self {
            limit,
            current: None,
            read_at: None,
            due: Instant::now(),
        }
    }

    /// The limit now; asked again when the last answer is a second old.
    fn limit_now(&mut self) -> Option<u64> {
        if self.read_at.is_none_or(|at| at.elapsed() >= LIMIT_EVERY) {
            self.current = (self.limit)().filter(|limit| *limit > 0);
            self.read_at = Some(Instant::now());
        }
        self.current
    }

    /// How many of `available` bytes to write next: a quarter of the limit at most, so a low limit still moves in small steps.
    fn piece(&mut self, available: usize) -> usize {
        match self.limit_now() {
            Some(limit) => available.min(usize::try_from((limit / 4).max(1)).unwrap_or(usize::MAX)),
            None => available,
        }
    }

    /// Waits until the next piece may be written; `Cancelled` when the flag is set meanwhile.
    fn wait(&self, cancel: &AtomicBool) -> Result<(), HttpError> {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(HttpError::Cancelled);
            }
            let now = Instant::now();
            if self.due <= now {
                return Ok(());
            }
            thread::sleep((self.due - now).min(Duration::from_millis(50)));
        }
    }

    /// Books `written` bytes: the next piece waits as long as they take at the limit. A line that is not limited books nothing.
    fn spent(&mut self, written: usize) {
        let now = Instant::now();
        match self.current {
            Some(limit) => {
                let nanos = u128::from(written as u64) * 1_000_000_000 / u128::from(limit);
                self.due = self.due.max(now) + Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX));
            }
            None => self.due = now,
        }
    }
}

/// One resumable download that was answered: where its bytes go and what limits it.
struct Resumable<'a> {
    part: &'a Path,
    /// The bytes already in the part.
    offset: u64,
    cap: u64,
    /// The size of the whole file, when the server said.
    total: Option<u64>,
    cancel: &'a AtomicBool,
    limit: &'a dyn Fn() -> Option<u64>,
    stall: Duration,
}

impl Resumable<'_> {
    /// Copies the body into the part (appending when `offset` is not 0), paced and watched for a stall.
    fn run(&mut self, body: Body, progress: Progress<'_>) -> Result<(), HttpError> {
        let write_error = |error: io::Error| HttpError::Io(format!("the file could not be written: {error}"));
        let mut out = if self.offset > 0 {
            fs::OpenOptions::new().append(true).open(self.part)
        } else {
            File::create(self.part)
        }
        .map_err(write_error)?;
        let reader = body
            .into_with_config()
            .limit((self.cap - self.offset).saturating_add(1))
            .reader();
        // The read runs on a thread of its own so a server that sends nothing cannot hold this one past the stall time; the
        // small queue keeps the thread from running ahead of a paced writer.
        let (sender, receiver) = mpsc::sync_channel::<io::Result<Vec<u8>>>(2);
        thread::Builder::new()
            .name("download-read".to_owned())
            .spawn(move || read_chunks(reader, &sender))
            .map_err(|error| HttpError::Io(format!("the download could not start: {error}")))?;
        let poll = self.stall.min(POLL_EVERY).max(Duration::from_millis(1));
        let mut pacer = Pacer::new(self.limit);
        let mut received = self.offset;
        let mut last_byte = Instant::now();
        let mut last_report: Option<Instant> = None;
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                return Err(HttpError::Cancelled);
            }
            let chunk = match receiver.recv_timeout(poll) {
                Ok(Ok(chunk)) => chunk,
                Ok(Err(error)) => return Err(read_error(error)),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if last_byte.elapsed() >= self.stall {
                        return Err(HttpError::Stalled);
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(HttpError::Io("the download broke off".to_owned()));
                }
            };
            if chunk.is_empty() {
                break;
            }
            let mut rest = chunk.as_slice();
            while !rest.is_empty() {
                let piece = pacer.piece(rest.len());
                pacer.wait(self.cancel)?;
                if received + piece as u64 > self.cap {
                    return Err(HttpError::TooLarge { cap: self.cap });
                }
                out.write_all(&rest[..piece]).map_err(write_error)?;
                received += piece as u64;
                rest = &rest[piece..];
                pacer.spent(piece);
                if last_report.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY) {
                    last_report = Some(Instant::now());
                    progress(received, self.total);
                }
            }
            // Time spent waiting for the pacer is not time without bytes.
            last_byte = Instant::now();
        }
        out.flush().map_err(write_error)?;
        drop(out);
        if self.total.is_some_and(|total| total != received) {
            return Err(HttpError::Io(format!("{received} of {:?} bytes arrived", self.total)));
        }
        progress(received, self.total);
        Ok(())
    }
}

/// Resolves a `Location` value against the address that was fetched.
fn resolve(base: &Uri, location: &str) -> Option<String> {
    if let Some((scheme, _)) = location.split_once("://")
        && !scheme.is_empty()
        && scheme.bytes().all(|byte| byte.is_ascii_alphabetic())
    {
        return Some(location.to_owned());
    }
    let scheme = base.scheme_str()?;
    let authority = base.authority()?;
    if let Some(rest) = location.strip_prefix("//") {
        Some(format!("{scheme}://{rest}"))
    } else if location.starts_with('/') {
        Some(format!("{scheme}://{authority}{location}"))
    } else {
        let path = base.path();
        let directory = &path[..path.rfind('/').map_or(0, |index| index + 1)];
        Some(format!("{scheme}://{authority}{directory}{location}"))
    }
}

/// An error while reading the body (after the connection was made).
fn read_error(error: io::Error) -> HttpError {
    if let Some(ureq::Error::BodyExceedsLimit(_)) =
        error.get_ref().and_then(|inner| inner.downcast_ref::<ureq::Error>())
    {
        return HttpError::Io("the body is longer than the limit".to_owned());
    }
    HttpError::Io(format!("the download broke off: {error}"))
}

/// Maps a ureq error of the request (connect, handshake, headers) onto the classes the callers know. `lookup_fails` says
/// whether the host name does not resolve; it is asked only for an io error that has no class of its own.
fn classify(error: ureq::Error, lookup_fails: impl FnOnce() -> bool) -> HttpError {
    let text = error.to_string();
    match error {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => {
            HttpError::Unreachable(text)
        }
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) | ureq::Error::Pem(_) | ureq::Error::TlsRequired => {
            HttpError::Tls(text)
        }
        ureq::Error::RequireHttpsOnly(_) => HttpError::Insecure(text),
        ureq::Error::StatusCode(code) => HttpError::Status(code),
        ureq::Error::Io(ref io_error) => classify_request_io(io_error, text, lookup_fails),
        _ => HttpError::Io(text),
    }
}

/// An io error of the request phase. ureq 3.5 passes a failed name lookup on as the operating system's own io error (it
/// returns `HostNotFound` only for a lookup that succeeds with no address), and std has no kind for that error on Windows,
/// Linux or macOS. So an error that is neither TLS nor one of the connection kinds is `Unreachable` when the name does not
/// resolve (D-37: the usual offline case), and stays `Io` when it does.
fn classify_request_io(error: &io::Error, text: String, lookup_fails: impl FnOnce() -> bool) -> HttpError {
    match classify_io(error, text) {
        HttpError::Io(text) if lookup_fails() => HttpError::Unreachable(text),
        other => other,
    }
}

/// Whether the host of `uri` does not resolve right now: one lookup through the operating system, which an address literal
/// passes without a query. std's lookup has no timeout, so it runs on a thread of its own (as ureq's does) and is given up
/// after [`CONNECT_TIMEOUT`]; a lookup that takes longer counts as failed.
fn lookup_fails(uri: &Uri) -> bool {
    let Some(host) = uri.host() else {
        return false;
    };
    let default_port = if uri.scheme_str() == Some("http") { 80 } else { 443 };
    let address = format!("{host}:{}", uri.port_u16().unwrap_or(default_port));
    let (sender, receiver) = mpsc::sync_channel(1);
    let lookup = move || {
        let resolved = address
            .to_socket_addrs()
            .is_ok_and(|mut addresses| addresses.next().is_some());
        let _ = sender.send(resolved);
    };
    if thread::Builder::new().spawn(lookup).is_err() {
        // Nothing is known without the lookup, so the error keeps its class.
        return false;
    }
    match receiver.recv_timeout(CONNECT_TIMEOUT) {
        Ok(resolved) => !resolved,
        Err(mpsc::RecvTimeoutError::Timeout) => true,
        Err(mpsc::RecvTimeoutError::Disconnected) => false,
    }
}

/// Whether a message is one of rustls's handshake and certificate errors.
fn looks_like_tls(message: &str) -> bool {
    const MARKERS: [&str; 7] = [
        "invalid peer certificate",
        "received fatal alert",
        "received corrupt message",
        "peer is incompatible",
        "peer misbehaved",
        "peer sent no certificates",
        "no server certificate",
    ];
    MARKERS.iter().any(|marker| message.contains(marker))
}

fn classify_io(error: &io::Error, text: String) -> HttpError {
    use io::ErrorKind as Kind;
    // A handshake failure arrives as an io error whose inner error is rustls's own (ureq 3.5 wraps it that way). Naming that
    // type would need a direct dependency on rustls, so its messages are matched instead; this path only sees errors of the
    // request phase, before any body byte.
    let mut source: Option<&(dyn std::error::Error + 'static)> = error.get_ref().map(|inner| inner as _);
    while let Some(inner) = source {
        if matches!(
            inner.downcast_ref::<ureq::Error>(),
            Some(ureq::Error::Rustls(_) | ureq::Error::Tls(_))
        ) || looks_like_tls(&inner.to_string())
        {
            return HttpError::Tls(text);
        }
        source = inner.source();
    }
    match error.kind() {
        Kind::ConnectionRefused
        | Kind::ConnectionReset
        | Kind::ConnectionAborted
        | Kind::NotConnected
        | Kind::TimedOut
        | Kind::HostUnreachable
        | Kind::NetworkUnreachable
        | Kind::NetworkDown
        | Kind::AddrNotAvailable => HttpError::Unreachable(text),
        _ => HttpError::Io(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rustls_certificate_messages_are_tls_errors() {
        for message in [
            "invalid peer certificate: Expired",
            "invalid peer certificate: UnknownIssuer",
            "invalid peer certificate: NotValidForName",
            "received fatal alert: HandshakeFailure",
        ] {
            let error = io::Error::other(message);
            assert_eq!(
                classify_io(&error, message.to_owned()).kind(),
                ErrorKind::Tls,
                "{message}"
            );
        }
    }

    #[test]
    fn plain_io_errors_keep_their_class() {
        let refused = io::Error::from(io::ErrorKind::ConnectionRefused);
        assert_eq!(
            classify_io(&refused, "refused".to_owned()).kind(),
            ErrorKind::Unreachable
        );
        let broken = io::Error::other("the pipe broke");
        assert_eq!(classify_io(&broken, "broken".to_owned()).kind(), ErrorKind::Io);
    }

    /// What a failed name lookup looks like: Windows gives the raw `WSAHOST_NOT_FOUND`, Unix an error with this message;
    /// std has no kind for either.
    fn lookup_errors() -> [io::Error; 2] {
        [
            io::Error::from_raw_os_error(11001),
            io::Error::other("failed to lookup address information: Name or service not known"),
        ]
    }

    #[test]
    fn an_io_error_without_a_class_is_unreachable_when_the_name_does_not_resolve() {
        for error in lookup_errors() {
            assert_eq!(
                classify_request_io(&error, "lookup".to_owned(), || true).kind(),
                ErrorKind::Unreachable,
                "{error}"
            );
            assert_eq!(
                classify_request_io(&error, "lookup".to_owned(), || false).kind(),
                ErrorKind::Io,
                "the name resolves, so it is not the lookup: {error}"
            );
        }
        let [windows, _] = lookup_errors();
        assert_eq!(
            classify(ureq::Error::Io(windows), || true).kind(),
            ErrorKind::Unreachable,
            "the request path asks the lookup for ureq's io error"
        );
    }

    #[test]
    fn a_tls_or_connection_error_keeps_its_class_whatever_the_lookup_says() {
        for lookup_failed in [true, false] {
            let asked = std::cell::Cell::new(false);
            let lookup = || {
                asked.set(true);
                lookup_failed
            };
            let tls = io::Error::other("invalid peer certificate: Expired");
            assert_eq!(
                classify_request_io(&tls, "tls".to_owned(), lookup).kind(),
                ErrorKind::Tls
            );
            let refused = io::Error::from(io::ErrorKind::ConnectionRefused);
            assert_eq!(
                classify_request_io(&refused, "refused".to_owned(), lookup).kind(),
                ErrorKind::Unreachable
            );
            assert!(!asked.get(), "an error with a class of its own costs no lookup");
        }
    }

    #[test]
    fn an_address_literal_resolves_without_a_query() {
        for address in ["http://127.0.0.1:9/x", "https://127.0.0.1/", "https://[::1]:8443/x"] {
            let uri: Uri = address.parse().expect("uri");
            assert!(!lookup_fails(&uri), "{address}");
        }
    }

    #[test]
    fn the_name_lookup_has_a_timeout_of_its_own() {
        let timeouts = Client::new(None).agent.config().timeouts();
        assert_eq!(timeouts.resolve, Some(CONNECT_TIMEOUT));
        assert_eq!(timeouts.connect, Some(CONNECT_TIMEOUT));
    }

    #[test]
    fn a_download_gets_the_time_its_cap_needs_at_the_floor_rate_and_never_less_than_the_total() {
        assert_eq!(download_total(0), TOTAL_TIMEOUT);
        assert_eq!(download_total(1 << 20), TOTAL_TIMEOUT);
        // The installer cap of the service (128 MiB) stays near 30 minutes.
        let installer = download_total(128 << 20);
        assert!(installer >= TOTAL_TIMEOUT);
        assert!(
            installer <= TOTAL_TIMEOUT + Duration::from_secs(5 * 60),
            "{installer:?}"
        );
        // The largest pinned engine archive and a 1 GiB cap get more, exactly what the floor rate gives.
        for cap in [175_156_160_u64, 1 << 30] {
            let total = download_total(cap);
            assert!(total > TOTAL_TIMEOUT, "{cap}");
            assert_eq!(total, Duration::from_secs(cap / MIN_BYTES_PER_SECOND), "{cap}");
        }
        assert_eq!(download_total(1 << 30), Duration::from_secs(16_384));
        // ureq adds the budget to the current instant, so the largest cap must still give an instant.
        assert!(Instant::now().checked_add(download_total(u64::MAX)).is_some());
    }

    #[test]
    fn the_agent_carries_the_total_time_of_an_agent_level_call() {
        let timeouts = Client::new(None).agent.config().timeouts();
        assert_eq!(timeouts.global, Some(TOTAL_TIMEOUT));
        assert_eq!(timeouts.per_call, None);
    }

    #[test]
    fn only_a_request_with_another_total_carries_a_config_of_its_own() {
        let client = Client::new(None);
        // ureq 3.5 keeps the config of a request in the extensions of the request and puts nothing else there for a GET, so
        // an agent-level call has none. Nothing is sent here.
        let own_config = |total: Duration| {
            !client
                .request("https://example.com/file", total, None)
                .extensions_ref()
                .expect("the address is valid")
                .is_empty()
        };
        assert!(!own_config(TOTAL_TIMEOUT), "what get_bytes asks for");
        assert!(
            !own_config(download_total(112 << 20)),
            "a download whose cap needs no more than the total of the agent"
        );
        assert!(
            own_config(download_total(128 << 20)),
            "the installer cap of the service needs more"
        );
        assert!(own_config(download_total(1 << 30)));
    }

    #[test]
    fn a_request_that_gets_no_answer_ends_when_its_total_time_is_over() {
        // The listener never accepts: the operating system completes the connection in its queue and takes the request, and
        // no answer comes. Nothing serves the port, so no thread can outlive the test.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port is free");
        let origin = format!("http://{}", listener.local_addr().expect("the listener has an address"));
        let client = Client::for_test(&origin);
        let total = Duration::from_millis(200);
        let started = Instant::now();
        let result = client.open(&format!("{origin}/stalled"), total);
        let waited = started.elapsed();
        drop(listener);
        let error = result.expect_err("no answer arrives");
        assert_eq!(error.kind(), ErrorKind::Unreachable, "{error}");
        assert!(
            waited >= total / 2,
            "the request waited for the answer ({waited:?}): {error}"
        );
        // Without a total of its own the request ends only with the read timeout, after READ_TIMEOUT.
        assert!(
            waited < READ_TIMEOUT / 2,
            "the total of {total:?} ended the request, not the read timeout ({waited:?}): {error}"
        );
    }

    #[test]
    fn a_test_client_uses_no_proxy() {
        // Only a machine with ALL_PROXY, HTTPS_PROXY or HTTP_PROXY set can fail this; the fixture tests then fail with it.
        let client = Client::for_test("http://127.0.0.1:1");
        assert!(client.agent.config().proxy().is_none());
    }

    #[test]
    fn relative_locations_resolve_against_the_fetched_address() {
        let base: Uri = "https://example.com/a/b?x=1".parse().expect("uri");
        assert_eq!(resolve(&base, "/c").as_deref(), Some("https://example.com/c"));
        assert_eq!(resolve(&base, "c").as_deref(), Some("https://example.com/a/c"));
        assert_eq!(
            resolve(&base, "//other.example/d").as_deref(),
            Some("https://other.example/d")
        );
        assert_eq!(
            resolve(&base, "http://other.example/d").as_deref(),
            Some("http://other.example/d")
        );
        assert_eq!(
            resolve(&base, "HTTP://other.example/d").as_deref(),
            Some("HTTP://other.example/d")
        );
    }
}

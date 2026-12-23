//! A tiny HTTP/1.1 fixture server on 127.0.0.1 for the client tests of every round (D-03): std only, no TLS, no crate.
//! Routes answer a status, headers and a body, or redirect; every request is recorded so a test can assert on the headers.

#![allow(dead_code, reason = "each test target uses a different part of the fixture")]

use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// What the server's `OnlineTelemetryController` answers to `POST /v8/Telemetry/Online/<guid>`: 415 without a JSON body, 422 for the
/// zero GUID, an invalid User-Agent, a missing field, a `Time` outside 1..=150 and an `AppVersion` of more than 15 UTF-16 code
/// units, else 200. A test passes it to [`FakeServer::start_handler`].
pub fn online_rules(request: &Recorded) -> Route {
    let Some(guid) = request.path.strip_prefix("/v8/Telemetry/Online/") else {
        return Route::status(404);
    };
    if request.method != "POST" {
        return Route::status(405);
    }
    if !request
        .headers
        .get("content-type")
        .is_some_and(|value| value.starts_with("application/json"))
    {
        return Route::status(415);
    }
    let agent_ok = request
        .headers
        .get("user-agent")
        .is_some_and(|agent| sucrose_http::is_valid_user_agent(agent));
    if guid == sucrose_http::soferity::ZERO_GUID || !agent_ok {
        return Route::status(422);
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&request.body) else {
        return Route::status(422);
    };
    let (Some(time), Some(version)) = (value["Time"].as_i64(), value["AppVersion"].as_str()) else {
        return Route::status(422);
    };
    if !(1..=150).contains(&time) || version.encode_utf16().count() > 15 {
        return Route::status(422);
    }
    Route::ok("{\"Success\":true}")
}

/// What the server's `UpdateTelemetryController` answers to `POST /v8/Telemetry/Update/<guid>`: 415 without a JSON body, 422 for the
/// zero GUID, an invalid User-Agent, a missing field, an empty `AppVersion` or `UpdateAutoType`, an `AppVersion` of more than 15 and
/// an `UpdateAutoType` of more than 25 UTF-16 code units, else 200. A test passes it to [`FakeServer::start_handler`].
pub fn update_rules(request: &Recorded) -> Route {
    let Some(guid) = request.path.strip_prefix("/v8/Telemetry/Update/") else {
        return Route::status(404);
    };
    if request.method != "POST" {
        return Route::status(405);
    }
    if !request
        .headers
        .get("content-type")
        .is_some_and(|value| value.starts_with("application/json"))
    {
        return Route::status(415);
    }
    let agent_ok = request
        .headers
        .get("user-agent")
        .is_some_and(|agent| sucrose_http::is_valid_user_agent(agent));
    if guid == sucrose_http::soferity::ZERO_GUID || !agent_ok {
        return Route::status(422);
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&request.body) else {
        return Route::status(422);
    };
    let (Some(version), Some(auto_type)) = (value["AppVersion"].as_str(), value["UpdateAutoType"].as_str()) else {
        return Route::status(422);
    };
    let units = |text: &str| text.encode_utf16().count();
    if version.is_empty() || auto_type.is_empty() || units(version) > 15 || units(auto_type) > 25 {
        return Route::status(422);
    }
    Route::ok("{\"Success\":true}")
}

/// What the server's `AnalyticTelemetryController` answers to `POST /v8/Telemetry/Analytic/<guid>`: 415 without a JSON body, 422 for the
/// zero GUID, an invalid User-Agent, a missing or mistyped field, an empty required text, a text over its length (UTF-16 code units, as
/// C# counts) and a number outside its range, else 200. Written from the controller, not from the Rust payload type.
pub fn analytic_rules(request: &Recorded) -> Route {
    const BOOLS: [&str; 26] = [
        "AppExit",
        "IsServer",
        "AppVisible",
        "StoreAdult",
        "StoreStart",
        "UpdateAuto",
        "IsException",
        "IsTelemetry",
        "LibraryMove",
        "LibraryStart",
        "StorePreview",
        "VolumeSilent",
        "CyclingActive",
        "DeveloperMode",
        "IsWorkstation",
        "WallpaperLoop",
        "DiscordConnect",
        "LibraryPreview",
        "WallpaperShuffle",
        "AdvertisingActive",
        "EngineInputDesktop",
        "PerformanceCounter",
        "EngineVolumeDesktop",
        "LibraryDeleteConfirm",
        "LibraryDeleteCorrupt",
        "AdvertisingMenuVisible",
    ];
    // (name, most characters, must not be empty)
    const TEXTS: [(&str, usize, bool); 60] = [
        ("UserName", 250, true),
        ("EngineGif", 25, true),
        ("EngineUrl", 25, true),
        ("EngineWeb", 25, true),
        ("ThemeType", 25, true),
        ("AppVersion", 15, true),
        ("CultureCode", 2, true),
        ("CultureName", 10, true),
        ("DeviceModel", 250, true),
        ("EngineVideo", 25, true),
        ("StretchType", 25, true),
        ("AppFramework", 25, true),
        ("EngineYouTube", 25, true),
        ("CultureDisplay", 100, true),
        ("GraphicAdapter", 250, false),
        ("NetworkAdapter", 250, false),
        ("UpdateAutoType", 25, true),
        ("UserIdentifier", 100, true),
        ("AppArchitecture", 10, true),
        ("BackgroundImage", 4096, false),
        ("EngineInputType", 25, true),
        ("GraphicAdapters", 10240, false),
        ("InputModuleType", 25, true),
        ("LibraryLocation", 4096, true),
        ("LockPerformance", 25, true),
        ("NetworkAdapters", 10240, false),
        ("OperatingSystem", 50, true),
        ("StoreServerType", 25, true),
        ("UserIdentifying", 100, true),
        ("DeviceProcessors", 10240, true),
        ("EngineScreenType", 25, true),
        ("FocusPerformance", 25, true),
        ("PausePerformance", 25, true),
        ("SleepPerformance", 25, true),
        ("UpdateModuleType", 25, true),
        ("UpdateServerType", 25, true),
        ("BackgroundStretch", 25, true),
        ("CommunicationType", 25, true),
        ("DisplayScreenType", 25, true),
        ("EngineApplication", 25, true),
        ("ManufacturerBrand", 250, true),
        ("MemoryPerformance", 25, true),
        ("RemotePerformance", 25, true),
        ("UpdateChannelType", 25, true),
        ("BatteryPerformance", 25, true),
        ("ConsolePerformance", 25, true),
        ("GraphicPerformance", 25, true),
        ("NetworkPerformance", 25, true),
        ("SessionPerformance", 25, true),
        ("VirtualPerformance", 25, true),
        ("ProcessArchitecture", 10, true),
        ("UpdateExtensionType", 25, true),
        ("OperatingSystemBuild", 25, true),
        ("ProcessorPerformance", 25, true),
        ("CyclingTransitionType", 25, true),
        ("FullScreenPerformance", 25, true),
        ("ProcessorArchitecture", 10, true),
        ("ScreenSaverPerformance", 25, true),
        ("BatterySaverPerformance", 25, true),
        ("OperatingSystemArchitecture", 25, true),
    ];
    // (name, least, most)
    const NUMBERS: [(&str, i64, i64); 13] = [
        ("RunStartup", 0, i64::MAX),
        ("TotalMemory", 0, i64::MAX),
        ("DeveloperPort", 0, 65535),
        ("NumberOfCores", 0, i64::MAX),
        ("StoreDuration", 1, 24),
        ("StorePagination", 1, 100),
        ("WallpaperVolume", 0, 100),
        ("AdvertisingDelay", 30, 720),
        ("BackgroundOpacity", 0, 100),
        ("LibraryPagination", 1, 100),
        ("NumberOfProcessors", 0, i64::MAX),
        ("CyclingTransitionTime", 1, 99999),
        ("VolumeSilentSensitivity", 1, 10),
    ];
    let Some(guid) = request.path.strip_prefix("/v8/Telemetry/Analytic/") else {
        return Route::status(404);
    };
    if request.method != "POST" {
        return Route::status(405);
    }
    if !request
        .headers
        .get("content-type")
        .is_some_and(|value| value.starts_with("application/json"))
    {
        return Route::status(415);
    }
    let agent_ok = request
        .headers
        .get("user-agent")
        .is_some_and(|agent| sucrose_http::is_valid_user_agent(agent));
    if guid == sucrose_http::soferity::ZERO_GUID || !agent_ok {
        return Route::status(422);
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&request.body) else {
        return Route::status(422);
    };
    // Newtonsoft's `Required.Always`: every property is there and has its type.
    if BOOLS.iter().any(|name| !value[*name].is_boolean())
        || TEXTS.iter().any(|(name, ..)| !value[*name].is_string())
        || NUMBERS.iter().any(|(name, ..)| !value[*name].is_i64())
    {
        return Route::status(422);
    }
    if TEXTS
        .iter()
        .any(|(name, _, required)| *required && value[*name].as_str().is_some_and(str::is_empty))
    {
        return Route::status(422);
    }
    if TEXTS.iter().any(|(name, limit, _)| {
        value[*name]
            .as_str()
            .is_some_and(|text| text.encode_utf16().count() > *limit)
    }) {
        return Route::status(422);
    }
    if NUMBERS.iter().any(|(name, least, most)| {
        value[*name]
            .as_i64()
            .is_some_and(|number| number < *least || number > *most)
    }) {
        return Route::status(422);
    }
    Route::ok("{\"Success\":true}")
}

/// What the server's `ThrowExceptionController` answers to `POST /v8/Exception/Throw/<guid>`: 415 without a JSON body, 422 for the zero GUID,
/// an invalid User-Agent, a missing or mistyped property, an empty required text, a text over its length (UTF-16 code units, as C# counts),
/// an `Exception` that is not an object or whose indented text is over 50,000 characters, else 200. Written from the controller and
/// `ThrowExceptionData.cs`, not from the Rust report type.
pub fn exception_rules(request: &Recorded) -> Route {
    // (name, most characters); every one is required and not empty
    const TEXTS: [(&str, usize); 15] = [
        ("AppName", 100),
        ("UserName", 250),
        ("AppVersion", 15),
        ("CultureCode", 2),
        ("CultureName", 10),
        ("DeviceModel", 250),
        ("AppFramework", 25),
        ("CultureDisplay", 100),
        ("AppArchitecture", 10),
        ("OperatingSystem", 50),
        ("ManufacturerBrand", 250),
        ("ProcessArchitecture", 10),
        ("OperatingSystemBuild", 25),
        ("ProcessorArchitecture", 10),
        ("OperatingSystemArchitecture", 25),
    ];
    let Some(guid) = request.path.strip_prefix("/v8/Exception/Throw/") else {
        return Route::status(404);
    };
    if request.method != "POST" {
        return Route::status(405);
    }
    if !request
        .headers
        .get("content-type")
        .is_some_and(|value| value.starts_with("application/json"))
    {
        return Route::status(415);
    }
    let agent_ok = request
        .headers
        .get("user-agent")
        .is_some_and(|agent| sucrose_http::is_valid_user_agent(agent));
    if guid == sucrose_http::soferity::ZERO_GUID || !agent_ok {
        return Route::status(422);
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&request.body) else {
        return Route::status(422);
    };
    // Newtonsoft's `Required.Always`: every property is there and has its type; the three ids are GUIDs.
    if ["Id", "Sid", "AppId"]
        .iter()
        .any(|name| !value[*name].as_str().is_some_and(sucrose_http::soferity::is_guid_text))
        || !value["IsServer"].is_boolean()
        || !value["IsWorkstation"].is_boolean()
        || TEXTS.iter().any(|(name, _)| !value[*name].is_string())
        || !value["Exception"].is_object()
    {
        return Route::status(422);
    }
    if TEXTS.iter().any(|(name, limit)| {
        value[*name]
            .as_str()
            .is_some_and(|text| text.is_empty() || text.encode_utf16().count() > *limit)
    }) {
        return Route::status(422);
    }
    let exception = serde_json::to_string_pretty(&value["Exception"]).unwrap_or_default();
    if exception.encode_utf16().count() > 50_000 {
        return Route::status(422);
    }
    Route::ok("{\"Success\":true}")
}

/// What a path answers.
#[derive(Clone)]
pub struct Route {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Whether the response carries a Content-Length (without it the body ends when the server closes the connection).
    pub content_length: bool,
    /// A Content-Length that differs from the body (the connection then closes early or late).
    pub declared_length: Option<usize>,
    /// How long the connection stays open after the body was sent, so a client waits for bytes that never come.
    pub pause: Option<Duration>,
}

impl Route {
    /// 200 with this body and its Content-Length.
    pub fn ok(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            headers: Vec::new(),
            body: body.into(),
            content_length: true,
            declared_length: None,
            pause: None,
        }
    }

    /// An answer with this status and an empty body.
    pub fn status(status: u16) -> Self {
        Self {
            status,
            ..Self::ok(Vec::new())
        }
    }

    /// A redirect (302) to `location`.
    pub fn redirect(location: &str) -> Self {
        Self {
            status: 302,
            headers: vec![("Location".to_owned(), location.to_owned())],
            ..Self::ok(Vec::new())
        }
    }

    /// 200 without a Content-Length.
    pub fn without_length(body: impl Into<Vec<u8>>) -> Self {
        Self {
            content_length: false,
            ..Self::ok(body)
        }
    }

    /// 200 that declares `declared` bytes and sends the body (fewer) before closing.
    pub fn truncated(body: impl Into<Vec<u8>>, declared: usize) -> Self {
        Self {
            declared_length: Some(declared),
            ..Self::ok(body)
        }
    }

    /// 200 that declares `declared` bytes, sends the body (fewer) and then keeps the connection open for `pause`.
    pub fn stalling(body: impl Into<Vec<u8>>, declared: usize, pause: Duration) -> Self {
        Self {
            pause: Some(pause),
            ..Self::truncated(body, declared)
        }
    }

    /// 206 with the bytes of `full` from `start` on and the `Content-Range` that says so.
    pub fn partial(full: &[u8], start: usize) -> Self {
        Self {
            status: 206,
            headers: vec![(
                "Content-Range".to_owned(),
                format!("bytes {start}-{}/{}", full.len().saturating_sub(1), full.len()),
            )],
            ..Self::ok(full.get(start..).unwrap_or_default().to_vec())
        }
    }

    /// What a file server answers: 206 from the offset of a `Range: bytes=N-` header, 416 for an offset past the end, else 200 with
    /// the whole file.
    pub fn ranged(full: &[u8], request: &Recorded) -> Self {
        let Some(start) = request
            .headers
            .get("range")
            .and_then(|value| value.strip_prefix("bytes="))
            .and_then(|value| value.strip_suffix('-'))
            .and_then(|value| value.parse::<usize>().ok())
        else {
            return Self::ok(full);
        };
        if start >= full.len() {
            return Self::status(416);
        }
        Self::partial(full, start)
    }
}

/// One request the server saw.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    /// Header names lower-cased.
    pub headers: HashMap<String, String>,
    /// The request body (a POST's; empty for a GET).
    pub body: Vec<u8>,
}

/// The one file part of a `multipart/form-data` request, as the server reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePart {
    /// The `name` of the part's Content-Disposition.
    pub name: String,
    /// The whole Content-Disposition line (its value), so a test can look at every parameter.
    pub disposition: String,
    /// The `filename` parameter, unquoted.
    pub file_name: String,
    /// The part's Content-Type.
    pub content_type: String,
    /// The bytes between the part's headers and the closing boundary.
    pub bytes: Vec<u8>,
}

impl Recorded {
    /// The only part of a one-part `multipart/form-data` body, or `None` when the request is not one (no boundary, no part, no
    /// closing boundary, no `name` or `filename`).
    pub fn file_part(&self) -> Option<FilePart> {
        let content_type = self.headers.get("content-type")?;
        let boundary = content_type
            .strip_prefix("multipart/form-data; boundary=")?
            .trim_matches('"');
        let opening = format!("--{boundary}\r\n").into_bytes();
        let closing = format!("\r\n--{boundary}--\r\n").into_bytes();
        let rest = self.body.strip_prefix(opening.as_slice())?;
        let end = rest.len().checked_sub(closing.len())?;
        if !rest[end..].eq(closing.as_slice()) {
            return None;
        }
        let rest = &rest[..end];
        let split = rest.windows(4).position(|window| window == b"\r\n\r\n")?;
        let headers = String::from_utf8_lossy(&rest[..split]).into_owned();
        let header = |wanted: &str| {
            headers
                .split("\r\n")
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.trim().eq_ignore_ascii_case(wanted))
                .map(|(_, value)| value.trim().to_owned())
        };
        let disposition = header("content-disposition")?;
        let parameter = |key: &str| {
            let start = disposition.find(&format!("{key}=\""))? + key.len() + 2;
            let tail = &disposition[start..];
            Some(tail[..tail.find('"')?].to_owned())
        };
        Some(FilePart {
            name: parameter("name")?,
            file_name: parameter("filename")?,
            content_type: header("content-type").unwrap_or_default(),
            bytes: rest[split + 4..].to_vec(),
            disposition,
        })
    }
}

/// What answers a request: the routes of `start`, or the function of `start_handler`.
type Handler = dyn Fn(&Recorded) -> Route + Send + Sync;

pub struct FakeServer {
    address: SocketAddr,
    seen: Arc<Mutex<Vec<Recorded>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeServer {
    /// Starts the server on a free port; unknown paths answer 404.
    pub fn start(routes: Vec<(&str, Route)>) -> Self {
        Self::start_with(|_| {
            routes
                .into_iter()
                .map(|(path, route)| (path.to_owned(), route))
                .collect()
        })
    }

    /// Starts the server on a free port with the routes `make` builds from the origin (`http://127.0.0.1:<port>`), for
    /// answers that name the server's own address, such as a folder listing with download addresses.
    pub fn start_with(make: impl FnOnce(&str) -> Vec<(String, Route)>) -> Self {
        Self::start_answering(|origin| {
            let routes: HashMap<String, Route> = make(origin).into_iter().collect();
            Arc::new(move |request: &Recorded| {
                routes
                    .get(request.path.split('?').next().unwrap_or_default())
                    .cloned()
                    .unwrap_or_else(|| Route::status(404))
            })
        })
    }

    /// Starts the server on a free port; `handler` decides every answer from the recorded request, so a test can apply the rules
    /// of a server controller (a write is answered by what it carries).
    pub fn start_handler(handler: impl Fn(&Recorded) -> Route + Send + Sync + 'static) -> Self {
        Self::start_answering(|_| Arc::new(handler))
    }

    fn start_answering(make: impl FnOnce(&str) -> Arc<Handler>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port on 127.0.0.1");
        let address = listener.local_addr().expect("the bound address");
        let handler = make(&format!("http://{address}"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (seen, stop) = (Arc::clone(&seen), Arc::clone(&stop));
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let (handler, seen) = (Arc::clone(&handler), Arc::clone(&seen));
                    thread::spawn(move || serve(stream, &*handler, &seen));
                }
            })
        };
        Self {
            address,
            seen,
            stop,
            thread: Some(thread),
        }
    }

    /// The origin, `http://127.0.0.1:<port>`.
    pub fn url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// The address of `path`.
    pub fn at(&self, path: &str) -> String {
        format!("{}{path}", self.url())
    }

    /// Every request so far, in arrival order.
    pub fn requests(&self) -> Vec<Recorded> {
        self.seen.lock().expect("requests").clone()
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the accept loop so it sees the flag.
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Reads one request and answers it. It waits for the bytes as long as the client keeps the connection: the time limits are the
/// client's. A limit here would end a request whose connection only stalls, and the client would read a reset, not the answer.
#[allow(
    clippy::print_stderr,
    reason = "why a request was lost belongs to the output of the failing test"
)]
fn serve(mut stream: TcpStream, handler: &Handler, seen: &Mutex<Vec<Recorded>>) {
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let mut lines = text.split("\r\n");
    let mut request_line = lines.next().unwrap_or_default().split(' ');
    let method = request_line.next().unwrap_or_default().to_owned();
    let path = request_line.next().unwrap_or_default().to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    // A write carries its body after the head, as many bytes as Content-Length says.
    let length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0_u8; length];
    if length > 0
        && let Err(error) = stream.read_exact(&mut body)
    {
        // Shown when the test fails, so a connection that ended early is not mistaken for a lost answer.
        eprintln!("fake server: the {length} bytes of {method} {path} did not arrive: {error}");
        return;
    }
    let recorded = Recorded {
        method,
        path,
        headers,
        body,
    };
    seen.lock().expect("requests").push(recorded.clone());

    let route = handler(&recorded);
    let mut response = format!("HTTP/1.1 {} Fake\r\nConnection: close\r\n", route.status);
    for (name, value) in &route.headers {
        response.push_str(&format!("{name}: {value}\r\n"));
    }
    if route.content_length {
        response.push_str(&format!(
            "Content-Length: {}\r\n",
            route.declared_length.unwrap_or(route.body.len())
        ));
    }
    response.push_str("\r\n");
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.write_all(&route.body);
    let _ = stream.flush();
    if let Some(pause) = route.pause {
        thread::sleep(pause);
    }
    let _ = stream.shutdown(Shutdown::Both);
}

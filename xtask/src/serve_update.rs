//! The local update fixture server of the Sandbox trials (SVC-03, D-08): `cargo xtask serve-update --root <dir> [--port <n>]`.
//!
//! It stands in for Soferity while the update trial runs inside Windows Sandbox. It binds `127.0.0.1` only and serves two
//! things from the root folder: `GET /v8/Kernel/Release` answers `<root>/release.json` (the v8 list, see [`release_json`]), and
//! `GET /Release/<tag>/<name>` answers `<root>/Release/<tag>/<name>`, with `Range` (206 and `Content-Range`) so that the resume of the
//! updater's download is exercised against a server that is not Soferity. Everything else is 404; a name that is not a plain file name
//! is refused before the file system is asked. std only, one thread for each connection, no TLS.

use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// The port the update trial build of `sucrose` reads releases from.
const DEFAULT_PORT: u16 = 8787;

const USAGE: &str = "usage: cargo xtask serve-update --root <dir> [--port <n>]";

/// The path of the release list, as Soferity serves it.
const RELEASE_LIST: &str = "/v8/Kernel/Release";

/// The folder of the files inside the root, and the start of their path.
const RELEASE_FILES: &str = "Release";

/// The list file inside the root.
const LIST_FILE: &str = "release.json";

/// A connection that sends nothing for this long is dropped.
const IO_TIMEOUT: Duration = Duration::from_secs(30);

/// The most bytes of a request head that are read.
const MAX_HEAD_BYTES: u64 = 16 * 1024;

/// The bytes of a file copied at a time.
const CHUNK: usize = 64 * 1024;

/// What the server reads of a request.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    method: String,
    path: String,
    range: Option<String>,
}

/// What a response carries after its head.
#[derive(Debug, PartialEq, Eq)]
enum Body {
    Empty,
    /// `length` bytes of the file from `start`.
    File {
        path: PathBuf,
        start: u64,
        length: u64,
    },
}

#[derive(Debug, PartialEq, Eq)]
struct Response {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Body,
}

impl Response {
    fn status(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Body::Empty,
        }
    }

    fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        416 => "Range Not Satisfiable",
        _ => "Error",
    }
}

/// How a `Range` header applies to a file of `length` bytes.
#[derive(Debug, PartialEq, Eq)]
enum RangeAnswer {
    /// No usable header: the whole file.
    Whole,
    /// The bytes `start..=end`.
    Part { start: u64, end: u64 },
    /// The range starts after the last byte.
    Unsatisfiable,
}

/// Reads one `bytes=` range: `a-b`, `a-` and `-n`. A header that is not a single byte range is ignored (the whole file), as the
/// HTTP rules allow.
fn range_of(header: Option<&str>, length: u64) -> RangeAnswer {
    let Some(spec) = header.and_then(|text| text.trim().strip_prefix("bytes=")) else {
        return RangeAnswer::Whole;
    };
    if spec.contains(',') {
        return RangeAnswer::Whole;
    }
    let Some((first, last)) = spec.split_once('-') else {
        return RangeAnswer::Whole;
    };
    let (first, last) = (first.trim(), last.trim());
    let part = |start: u64, end: u64| {
        if start >= length {
            RangeAnswer::Unsatisfiable
        } else {
            RangeAnswer::Part {
                start,
                end: end.min(length - 1),
            }
        }
    };
    match (first.parse::<u64>(), last.parse::<u64>()) {
        (Ok(start), Ok(end)) if end >= start => part(start, end),
        (Ok(start), Err(_)) if last.is_empty() => part(start, u64::MAX),
        (Err(_), Ok(count)) if first.is_empty() => {
            if count == 0 || length == 0 {
                RangeAnswer::Unsatisfiable
            } else {
                part(length.saturating_sub(count), u64::MAX)
            }
        }
        _ => RangeAnswer::Whole,
    }
}

/// The file `<root>/Release/<tag>/<name>` of the path after `/Release/`, or `None` when it is not exactly two plain names (letters,
/// digits, `.`, `_`, `-` and `+`; never a name made of dots only): no `..`, no separator, no drive, no escape.
fn resolve(root: &Path, rest: &str) -> Option<PathBuf> {
    let plain = |name: &str| {
        !name.is_empty()
            && !name.bytes().all(|byte| byte == b'.')
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
    };
    let mut names = rest.split('/');
    let (tag, name) = (names.next()?, names.next()?);
    if names.next().is_some() || !plain(tag) || !plain(name) {
        return None;
    }
    Some(root.join(RELEASE_FILES).join(tag).join(name))
}

/// The answer for a regular file, with `Range`.
fn file_response(path: &Path, range: Option<&str>, content_type: &'static str) -> Response {
    let Ok(meta) = std::fs::metadata(path) else {
        return Response::status(404);
    };
    if !meta.is_file() {
        return Response::status(404);
    }
    let length = meta.len();
    let base = |status: u16| {
        Response::status(status)
            .with("Accept-Ranges", "bytes")
            .with("Content-Type", content_type)
    };
    let file = |start: u64, length: u64| Body::File {
        path: path.to_path_buf(),
        start,
        length,
    };
    match range_of(range, length) {
        RangeAnswer::Whole => {
            let mut response = base(200);
            response.body = file(0, length);
            response
        }
        RangeAnswer::Part { start, end } => {
            let mut response = base(206).with("Content-Range", format!("bytes {start}-{end}/{length}"));
            response.body = file(start, end - start + 1);
            response
        }
        RangeAnswer::Unsatisfiable => Response::status(416).with("Content-Range", format!("bytes */{length}")),
    }
}

/// What the server answers to `request`.
fn respond(root: &Path, request: &Request) -> Response {
    if request.method != "GET" && request.method != "HEAD" {
        return Response::status(405);
    }
    let path = request.path.split('?').next().unwrap_or_default();
    if path == RELEASE_LIST {
        return file_response(&root.join(LIST_FILE), None, "application/json");
    }
    let prefix = format!("/{RELEASE_FILES}/");
    match path.strip_prefix(prefix.as_str()).and_then(|rest| resolve(root, rest)) {
        Some(file) => file_response(&file, request.range.as_deref(), "application/octet-stream"),
        None => Response::status(404),
    }
}

/// The v8 release list of one release whose files the server holds: `browser_download_url` is `<base>/Release/<tag>/<name>`.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the Sandbox generator of the same plan writes the list with it")
)]
pub(crate) fn release_json(base: &str, tag: &str, files: &[(String, u64)]) -> String {
    let base = base.trim_end_matches('/');
    let assets: Vec<serde_json::Value> = files
        .iter()
        .map(|(name, size)| {
            serde_json::json!({
                "name": name,
                "size": size,
                "browser_download_url": format!("{base}/{RELEASE_FILES}/{tag}/{name}"),
            })
        })
        .collect();
    let list = serde_json::json!([{ "tag_name": tag, "prerelease": false, "assets": assets }]);
    serde_json::to_string_pretty(&list).unwrap_or_default()
}

/// Reads the request line and the headers of one request.
fn read_request(stream: &TcpStream) -> io::Result<Request> {
    let mut reader = BufReader::new(stream.take(MAX_HEAD_BYTES));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (Some(method), Some(path)) = (parts.next(), parts.next()) else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "no request line"));
    };
    let (method, path) = (method.to_owned(), path.to_owned());
    let mut range = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the head ended early"));
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("range")
        {
            range = Some(value.trim().to_owned());
        }
    }
    Ok(Request { method, path, range })
}

/// Writes `response` (the head only for a `HEAD` request); the connection closes after it.
fn write_response(stream: &mut TcpStream, response: &Response, head_only: bool) -> io::Result<()> {
    let length = match &response.body {
        Body::Empty => 0,
        Body::File { length, .. } => *length,
    };
    let mut head = format!("HTTP/1.1 {} {}\r\n", response.status, reason(response.status));
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!("Content-Length: {length}\r\nConnection: close\r\n\r\n"));
    stream.write_all(head.as_bytes())?;
    if head_only {
        return stream.flush();
    }
    if let Body::File { path, start, length } = &response.body {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(*start))?;
        let mut left = *length;
        let mut buffer = vec![0_u8; CHUNK];
        while left > 0 {
            let want = usize::try_from(left).map_or(CHUNK, |left| left.min(CHUNK));
            let got = file.read(&mut buffer[..want])?;
            if got == 0 {
                break;
            }
            stream.write_all(&buffer[..got])?;
            left -= got as u64;
        }
    }
    stream.flush()
}

fn serve_connection(mut stream: TcpStream, root: &Path) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let (response, head_only) = match read_request(&stream) {
        Ok(request) => (respond(root, &request), request.method == "HEAD"),
        Err(_) => (Response::status(400), false),
    };
    let _ = write_response(&mut stream, &response, head_only);
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// A running server; dropping it stops it.
pub(crate) struct Server {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Server {
    /// Binds `127.0.0.1:<port>` (0 picks a free port) and serves `root`.
    pub(crate) fn start(root: PathBuf, port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let address = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let root = Arc::new(root);
        let accept = thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let root = Arc::clone(&root);
                thread::spawn(move || serve_connection(stream, &root));
            }
        });
        Ok(Self {
            address,
            stop,
            accept: Some(accept),
        })
    }

    /// The port the server listens on.
    pub(crate) fn port(&self) -> u16 {
        self.address.port()
    }

    /// Blocks until the server is stopped (the task runs until its process is ended).
    fn wait(mut self) {
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The accept loop wakes up on a connection; one to ourselves lets it see the flag.
        let _ = TcpStream::connect(self.address);
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
    }
}

/// `cargo xtask serve-update --root <dir> [--port <n>]`.
pub fn run(args: &[String]) -> ExitCode {
    let mut root: Option<PathBuf> = None;
    let mut port = DEFAULT_PORT;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--root" => root = rest.next().map(PathBuf::from),
            "--port" => match rest.next().and_then(|value| value.parse::<u16>().ok()) {
                Some(value) => port = value,
                None => {
                    eprintln!("--port needs a number\n{USAGE}");
                    return ExitCode::FAILURE;
                }
            },
            other => {
                eprintln!("unknown argument '{other}'\n{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }
    let Some(root) = root else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    if !root.is_dir() {
        eprintln!("{} is not a folder", root.display());
        return ExitCode::FAILURE;
    }
    match Server::start(root.clone(), port) {
        Ok(server) => {
            println!("serving {} on http://127.0.0.1:{}", root.display(), server.port());
            server.wait();
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot listen on 127.0.0.1:{port}: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, fs};

    use sucrose_update::release::parse_releases;

    use super::*;

    /// A scratch folder removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-xtask-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// What a raw request got: status, lower-case header names, body.
    struct Answer {
        status: u16,
        headers: HashMap<String, String>,
        body: Vec<u8>,
    }

    /// Sends `GET <path>` with the given extra headers, exactly as written (no normalisation), and reads to the end.
    fn get(port: u16, path: &str, extra: &[(&str, &str)]) -> Answer {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect");
        let mut request = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
        for (name, value) in extra {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).expect("send");
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).expect("read");
        let split = raw.windows(4).position(|window| window == b"\r\n\r\n").expect("a head") + 4;
        let head = String::from_utf8_lossy(&raw[..split]).into_owned();
        let mut lines = head.lines();
        let status = lines
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .expect("a status");
        let headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        Answer {
            status,
            headers,
            body: raw[split..].to_vec(),
        }
    }

    fn pattern(len: usize) -> Vec<u8> {
        (0..len)
            .map(|index| u8::try_from(index % 251).expect("a number below 251 is a byte"))
            .collect()
    }

    /// A root holding `Release/v26.11.22.2/package.bin` of `len` bytes, and two secrets: one next to the root, one inside it.
    fn root_with_package(scratch: &Scratch, len: usize) -> (PathBuf, Vec<u8>) {
        let root = scratch.0.join("root");
        let folder = root.join(RELEASE_FILES).join("v26.11.22.2");
        fs::create_dir_all(&folder).expect("release folder");
        let bytes = pattern(len);
        fs::write(folder.join("package.bin"), &bytes).expect("package");
        fs::write(scratch.0.join("secret.txt"), b"outside the root").expect("secret");
        fs::write(root.join("secret.txt"), b"outside the root").expect("root file");
        (root, bytes)
    }

    #[test]
    fn a_range_request_gets_206_and_the_right_bytes() {
        let scratch = Scratch::new("serve-range");
        let (root, bytes) = root_with_package(&scratch, 1000);
        let server = Server::start(root, 0).expect("server");
        let path = "/Release/v26.11.22.2/package.bin";

        let whole = get(server.port(), path, &[]);
        assert_eq!(whole.status, 200);
        assert_eq!(whole.headers.get("accept-ranges").map(String::as_str), Some("bytes"));
        assert_eq!(whole.body, bytes);

        let middle = get(server.port(), path, &[("Range", "bytes=100-199")]);
        assert_eq!(middle.status, 206);
        assert_eq!(
            middle.headers.get("content-range").map(String::as_str),
            Some("bytes 100-199/1000")
        );
        assert_eq!(middle.body, bytes[100..200]);

        let open = get(server.port(), path, &[("Range", "bytes=900-")]);
        assert_eq!(open.status, 206);
        assert_eq!(open.body, bytes[900..]);

        let tail = get(server.port(), path, &[("Range", "bytes=-50")]);
        assert_eq!(tail.status, 206);
        assert_eq!(
            tail.headers.get("content-range").map(String::as_str),
            Some("bytes 950-999/1000")
        );
        assert_eq!(tail.body, bytes[950..]);

        let past = get(server.port(), path, &[("Range", "bytes=2000-")]);
        assert_eq!(past.status, 416);
        assert_eq!(
            past.headers.get("content-range").map(String::as_str),
            Some("bytes */1000")
        );
    }

    #[test]
    fn several_range_requests_of_one_file_at_once_each_get_their_own_bytes() {
        let scratch = Scratch::new("serve-concurrent");
        let (root, bytes) = root_with_package(&scratch, 1_000_000);
        let server = Server::start(root, 0).expect("server");
        let port = server.port();
        let bytes = Arc::new(bytes);

        let workers: Vec<_> = (0..12_usize)
            .map(|index| {
                let bytes = Arc::clone(&bytes);
                thread::spawn(move || {
                    let start = index * 70_000;
                    let end = start + 99_999;
                    let range = format!("bytes={start}-{end}");
                    let answer = get(port, "/Release/v26.11.22.2/package.bin", &[("Range", range.as_str())]);
                    assert_eq!(answer.status, 206, "request {index}");
                    assert_eq!(answer.body, bytes[start..=end], "request {index}");
                })
            })
            .collect();
        for worker in workers {
            worker.join().expect("a worker finished without a failed assertion");
        }
    }

    #[test]
    fn the_release_list_names_the_local_assets() {
        let scratch = Scratch::new("serve-list");
        let (root, _) = root_with_package(&scratch, 10);
        let files = vec![("package.bin".to_owned(), 10_u64), ("package.sig".to_owned(), 99_u64)];
        let json = release_json("http://127.0.0.1:8787", "v26.11.22.2", &files);
        fs::write(root.join(LIST_FILE), &json).expect("list");

        let releases = parse_releases(json.as_bytes()).expect("the v8 shape parses");
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0].tag, "v26.11.22.2");
        assert!(!releases[0].prerelease);
        let urls: Vec<&str> = releases[0].assets.iter().map(|asset| asset.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "http://127.0.0.1:8787/Release/v26.11.22.2/package.bin",
                "http://127.0.0.1:8787/Release/v26.11.22.2/package.sig"
            ]
        );
        assert_eq!(releases[0].assets[1].size, 99);

        let server = Server::start(root, 0).expect("server");
        assert!(
            server.address.ip().is_loopback(),
            "the server listens on the loopback only"
        );
        let answer = get(server.port(), "/v8/Kernel/Release", &[]);
        assert_eq!(answer.status, 200);
        assert_eq!(answer.body, json.as_bytes());
    }

    #[test]
    fn paths_outside_the_root_are_refused() {
        let scratch = Scratch::new("serve-outside");
        let (root, _) = root_with_package(&scratch, 10);
        let server = Server::start(root.clone(), 0).expect("server");
        for path in [
            "/Release/../secret.txt",
            "/Release/v26.11.22.2/../../secret.txt",
            "/Release/v26.11.22.2/../../../secret.txt",
            "/Release/..%2fsecret.txt",
            "/Release/%2e%2e/secret.txt",
            "/Release/v26.11.22.2/..\\..\\secret.txt",
            "/Release/C:/Windows/win.ini",
            "/Release//v26.11.22.2/package.bin",
            "/Release/v26.11.22.2/",
            "/Release/v26.11.22.2/package.bin/extra",
            "/secret.txt",
            "/release.json",
            "/",
        ] {
            let answer = get(server.port(), path, &[]);
            assert_eq!(answer.status, 404, "{path}");
            assert!(
                !String::from_utf8_lossy(&answer.body).contains("outside the root"),
                "{path} leaked a file"
            );
        }
        assert_eq!(
            resolve(&root, "v26.11.22.2/package.bin").map(|file| file.is_file()),
            Some(true)
        );
        for rest in ["../x", "v1/..", "v1/a/b", "v1", "v1/a:b", "v1/a b", "./a", "v1/...", ""] {
            assert_eq!(resolve(&root, rest), None, "{rest:?}");
        }
        let post = {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).expect("connect");
            stream
                .write_all(b"POST /Release/v26.11.22.2/package.bin HTTP/1.1\r\nHost: x\r\n\r\n")
                .expect("send");
            let mut raw = String::new();
            stream.read_to_string(&mut raw).expect("read");
            raw
        };
        assert!(post.starts_with("HTTP/1.1 405"), "{post}");
    }

    #[test]
    fn a_range_header_is_read_as_one_byte_range_and_anything_else_is_ignored() {
        assert_eq!(range_of(None, 10), RangeAnswer::Whole);
        assert_eq!(range_of(Some("bytes=0-3"), 10), RangeAnswer::Part { start: 0, end: 3 });
        assert_eq!(range_of(Some("bytes=8-99"), 10), RangeAnswer::Part { start: 8, end: 9 });
        assert_eq!(range_of(Some("bytes=3-"), 10), RangeAnswer::Part { start: 3, end: 9 });
        assert_eq!(range_of(Some("bytes=-4"), 10), RangeAnswer::Part { start: 6, end: 9 });
        assert_eq!(range_of(Some("bytes=-40"), 10), RangeAnswer::Part { start: 0, end: 9 });
        assert_eq!(range_of(Some("bytes=10-"), 10), RangeAnswer::Unsatisfiable);
        assert_eq!(range_of(Some("bytes=-0"), 10), RangeAnswer::Unsatisfiable);
        assert_eq!(range_of(Some("bytes=0-1,4-5"), 10), RangeAnswer::Whole);
        assert_eq!(range_of(Some("bytes=5-2"), 10), RangeAnswer::Whole);
        assert_eq!(range_of(Some("items=0-1"), 10), RangeAnswer::Whole);
    }
}

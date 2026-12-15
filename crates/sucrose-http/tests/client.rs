//! Tests of the shared client against the fixture server (no network), plus the ignored live tests (SEC-01, D-40).

#[path = "support/fake_server.rs"]
mod fake_server;

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use fake_server::{FakeServer, Route};
use sucrose_http::{Client, DEFAULT_USER_AGENT, ErrorKind, MAX_REDIRECTS, is_valid_user_agent};

/// A scratch folder of this process, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sucrose-http-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("the scratch folder can be created");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn client_for(server: &FakeServer) -> Client {
    Client::for_test(&server.url())
}

fn kind_of<T: std::fmt::Debug>(result: Result<T, sucrose_http::HttpError>) -> ErrorKind {
    result.expect_err("the request must fail").kind()
}

#[test]
fn default_user_agent_is_the_one_of_sucrose_config() {
    assert_eq!(DEFAULT_USER_AGENT, sucrose_config::model::DEFAULT_USER_AGENT);
    assert!(is_valid_user_agent(DEFAULT_USER_AGENT));
}

#[test]
fn user_agent_vectors() {
    assert!(is_valid_user_agent(
        "Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit"
    ));
    assert!(
        is_valid_user_agent("Sucrose/2.4 (Wallpaper Engine) SucroseWebKit"),
        "the macOS form has no Windows NT part"
    );
    assert!(!is_valid_user_agent(
        "Sucrose/26.12.3+1 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit"
    ));
    assert!(
        !is_valid_user_agent("Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine)"),
        "the suffix is missing"
    );
    assert!(!is_valid_user_agent(
        "Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit/x"
    ));
    assert!(!is_valid_user_agent("Sucrose/ (Wallpaper Engine) SucroseWebKit"));
    assert!(!is_valid_user_agent(
        "Mozilla/5.0 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit"
    ));
    assert!(!is_valid_user_agent(
        "Sucrose/2.4 (Windows NT 10.0; alice; Wallpaper Engine) SucroseWebKit"
    ));
    assert!(!is_valid_user_agent(""));
}

#[test]
fn client_is_clone_and_send() {
    fn shared<T: Clone + Send + Sync + 'static>() {}
    shared::<Client>();
}

#[test]
fn two_threads_share_one_client() {
    let server = FakeServer::start(vec![("/a", Route::ok("alpha")), ("/b", Route::ok("beta"))]);
    let client = client_for(&server);
    let second = client.clone();
    let (a_url, b_url) = (server.at("/a"), server.at("/b"));
    let worker = thread::spawn(move || second.get_bytes(&b_url, 1024));
    let a = client.get_bytes(&a_url, 1024).expect("a");
    let b = worker.join().expect("the thread ends").expect("b");
    assert_eq!(a, b"alpha");
    assert_eq!(b, b"beta");
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].headers.get("user-agent"),
        requests[1].headers.get("user-agent")
    );
}

#[test]
fn a_body_is_returned_with_its_bytes_counted() {
    let server = FakeServer::start(vec![("/ok", Route::ok("hello"))]);
    assert_eq!(
        client_for(&server).get_bytes(&server.at("/ok"), 16).expect("body"),
        b"hello"
    );
}

#[test]
fn status_errors_carry_the_code() {
    let server = FakeServer::start(vec![("/gone", Route::status(404)), ("/boom", Route::status(503))]);
    let client = client_for(&server);
    assert_eq!(
        kind_of(client.get_bytes(&server.at("/gone"), 16)),
        ErrorKind::Status(404)
    );
    assert_eq!(
        kind_of(client.get_bytes(&server.at("/boom"), 16)),
        ErrorKind::Status(503)
    );
    assert_eq!(
        kind_of(client.get_bytes(&server.at("/missing"), 16)),
        ErrorKind::Status(404)
    );
}

#[test]
fn a_body_exactly_at_the_cap_is_accepted_and_one_byte_more_is_refused() {
    let server = FakeServer::start(vec![
        ("/exact", Route::ok(vec![7_u8; 16])),
        ("/over", Route::ok(vec![7_u8; 17])),
        ("/over-no-length", Route::without_length(vec![7_u8; 17])),
        ("/exact-no-length", Route::without_length(vec![7_u8; 16])),
    ]);
    let client = client_for(&server);
    assert_eq!(
        client.get_bytes(&server.at("/exact"), 16).expect("at the cap").len(),
        16
    );
    assert_eq!(kind_of(client.get_bytes(&server.at("/over"), 16)), ErrorKind::TooLarge);
    assert_eq!(
        kind_of(client.get_bytes(&server.at("/over-no-length"), 16)),
        ErrorKind::TooLarge
    );
    assert_eq!(
        client
            .get_bytes(&server.at("/exact-no-length"), 16)
            .expect("at the cap")
            .len(),
        16
    );
}

#[test]
fn an_empty_body_is_empty_bytes_and_a_missing_content_length_is_fine() {
    let server = FakeServer::start(vec![
        ("/empty", Route::ok("")),
        ("/open", Route::without_length("until close")),
    ]);
    let client = client_for(&server);
    assert_eq!(
        client.get_bytes(&server.at("/empty"), 16).expect("empty"),
        Vec::<u8>::new()
    );
    assert_eq!(
        client.get_bytes(&server.at("/open"), 64).expect("open ended"),
        b"until close"
    );
}

#[test]
fn redirects_are_followed_in_order_up_to_the_limit() {
    assert_eq!(MAX_REDIRECTS, 3);
    let server = FakeServer::start(vec![
        ("/a", Route::redirect("/b")),
        ("/b", Route::redirect("c")),
        ("/c", Route::redirect("/d")),
        ("/d", Route::ok("end")),
        ("/e", Route::redirect("/a")),
    ]);
    let client = client_for(&server);
    assert_eq!(client.get_bytes(&server.at("/a"), 16).expect("three redirects"), b"end");
    let paths: Vec<String> = server.requests().into_iter().map(|request| request.path).collect();
    assert_eq!(paths, ["/a", "/b", "/c", "/d"], "in order");
    assert_eq!(
        kind_of(client.get_bytes(&server.at("/e"), 16)),
        ErrorKind::Io,
        "four redirects are too many"
    );
}

#[test]
fn a_redirect_to_a_non_local_or_non_origin_address_is_refused_before_it_is_fetched() {
    let server = FakeServer::start(vec![
        ("/https", Route::redirect("https://example.invalid/x")),
        ("/other", Route::redirect("http://127.0.0.2:1/x")),
        ("/ftp", Route::redirect("ftp://127.0.0.1/x")),
    ]);
    let client = client_for(&server);
    for path in ["/https", "/other", "/ftp"] {
        assert_eq!(
            kind_of(client.get_bytes(&server.at(path), 16)),
            ErrorKind::Insecure,
            "{path}"
        );
    }
    assert_eq!(server.requests().len(), 3, "only the first hop of each was requested");
}

#[test]
fn an_address_outside_the_allowed_origin_is_refused_without_a_connection() {
    let server = FakeServer::start(vec![("/ok", Route::ok("x"))]);
    let client = client_for(&server);
    assert_eq!(
        kind_of(client.get_bytes("http://example.com/", 16)),
        ErrorKind::Insecure
    );
    assert_eq!(
        kind_of(client.get_bytes("https://example.com/", 16)),
        ErrorKind::Insecure
    );
    assert_eq!(kind_of(client.get_bytes("not a url", 16)), ErrorKind::Insecure);
    assert!(server.requests().is_empty());
}

#[test]
fn the_product_client_refuses_an_http_address_before_connecting() {
    let client = Client::new(None);
    assert_eq!(
        kind_of(client.get_bytes("http://127.0.0.1:9/x", 16)),
        ErrorKind::Insecure
    );
    assert_eq!(
        kind_of(client.get_bytes("ftp://example.com/x", 16)),
        ErrorKind::Insecure
    );
}

#[test]
#[should_panic(expected = "a test client only allows")]
fn a_test_client_refuses_any_other_origin() {
    let _ = Client::for_test("http://example.com");
}

#[test]
fn a_closed_port_is_unreachable() {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        listener.local_addr().expect("address").port()
    };
    let client = Client::for_test(&format!("http://127.0.0.1:{port}"));
    assert_eq!(
        kind_of(client.get_bytes(&format!("http://127.0.0.1:{port}/x"), 16)),
        ErrorKind::Unreachable
    );
}

#[test]
fn the_user_agent_is_general_user_agent_when_valid_and_the_default_when_not() {
    let server = FakeServer::start(vec![("/ua", Route::ok("x"))]);
    let valid = "Sucrose/9.9 (Windows NT 11.0; Wallpaper Engine) SucroseWebKit";
    Client::for_test_with_user_agent(&server.url(), Some(valid))
        .get_bytes(&server.at("/ua"), 8)
        .expect("valid");
    Client::for_test_with_user_agent(&server.url(), Some("Mozilla/5.0 (alice's laptop)"))
        .get_bytes(&server.at("/ua"), 8)
        .expect("invalid");
    Client::for_test(&server.url())
        .get_bytes(&server.at("/ua"), 8)
        .expect("none");
    let agents: Vec<String> = server
        .requests()
        .into_iter()
        .map(|request| request.headers.get("user-agent").cloned().unwrap_or_default())
        .collect();
    assert_eq!(agents, [valid, DEFAULT_USER_AGENT, DEFAULT_USER_AGENT]);
}

#[test]
fn a_download_lands_at_the_destination_and_leaves_no_part_file() {
    let scratch = Scratch::new("download");
    let dest = scratch.0.join("file.bin");
    let server = FakeServer::start(vec![("/file", Route::ok(vec![1_u8; 300_000]))]);
    let mut reports = Vec::new();
    client_for(&server)
        .download_to(
            &server.at("/file"),
            &dest,
            1 << 20,
            &AtomicBool::new(false),
            &mut |got, total| {
                reports.push((got, total));
            },
        )
        .expect("download");
    assert_eq!(fs::metadata(&dest).expect("dest").len(), 300_000);
    assert!(!scratch.0.join("file.bin.part").exists());
    assert_eq!(
        reports.last(),
        Some(&(300_000, Some(300_000))),
        "the last report is the whole file"
    );
}

#[test]
fn a_cancelled_download_removes_the_part_file() {
    let scratch = Scratch::new("cancel");
    let dest = scratch.0.join("file.bin");
    let server = FakeServer::start(vec![("/file", Route::ok(vec![1_u8; 2 << 20]))]);
    let cancel = AtomicBool::new(false);
    let error = client_for(&server)
        .download_to(&server.at("/file"), &dest, 4 << 20, &cancel, &mut |_, _| {
            cancel.store(true, Ordering::SeqCst)
        })
        .expect_err("cancelled");
    assert_eq!(error.kind(), ErrorKind::Cancelled);
    assert!(!dest.exists());
    assert!(!scratch.0.join("file.bin.part").exists());

    let before = AtomicBool::new(true);
    let error = client_for(&server)
        .download_to(&server.at("/file"), &dest, 4 << 20, &before, &mut |_, _| {})
        .expect_err("cancelled before the request");
    assert_eq!(error.kind(), ErrorKind::Cancelled);
}

#[test]
fn a_download_over_the_cap_or_short_of_its_length_leaves_nothing() {
    let scratch = Scratch::new("limits");
    let dest = scratch.0.join("file.bin");
    let server = FakeServer::start(vec![
        ("/big", Route::ok(vec![1_u8; 100])),
        ("/big-open", Route::without_length(vec![1_u8; 100])),
        ("/short", Route::truncated(vec![1_u8; 10], 100)),
    ]);
    let client = client_for(&server);
    let never = AtomicBool::new(false);
    for path in ["/big", "/big-open"] {
        let error = client
            .download_to(&server.at(path), &dest, 99, &never, &mut |_, _| {})
            .expect_err(path);
        assert_eq!(error.kind(), ErrorKind::TooLarge, "{path}");
    }
    let error = client
        .download_to(&server.at("/short"), &dest, 1000, &never, &mut |_, _| {})
        .expect_err("short");
    assert_eq!(error.kind(), ErrorKind::Io);
    assert_eq!(
        fs::read_dir(&scratch.0).expect("dir").count(),
        0,
        "no file and no part file"
    );
}

#[test]
fn a_download_status_error_leaves_nothing() {
    let scratch = Scratch::new("status");
    let dest = scratch.0.join("file.bin");
    let server = FakeServer::start(vec![("/gone", Route::status(404))]);
    let error = client_for(&server)
        .download_to(&server.at("/gone"), &dest, 100, &AtomicBool::new(false), &mut |_, _| {})
        .expect_err("404");
    assert_eq!(error.kind(), ErrorKind::Status(404));
    assert_eq!(fs::read_dir(&scratch.0).expect("dir").count(), 0);
}

#[test]
#[ignore = "needs the network"]
#[allow(clippy::print_stdout, reason = "the result is quoted in the plan summary")]
fn live_soferity_release_over_validated_tls() {
    let bytes = Client::new(None)
        .get_bytes("https://sucrose.soferity.com/v8/Kernel/Release", 1 << 20)
        .expect("the release list is fetched over validated TLS");
    let json: serde_json::Value = serde_json::from_slice(&bytes).expect("the answer is JSON");
    println!(
        "release answer: {} bytes, JSON {}",
        bytes.len(),
        if json.is_object() { "object" } else { "value" }
    );
}

/// A negative live test: the answer must be a TLS error, never a body.
#[allow(clippy::print_stdout, reason = "the error kind is quoted in the plan summary")]
fn live_refused(url: &str) {
    let result = Client::new(None).get_bytes(url, 1 << 20);
    match &result {
        Ok(bytes) => println!("{url}: ANSWERED with {} bytes (a TLS error was expected)", bytes.len()),
        Err(error) => println!("{url}: kind {:?}: {error}", error.kind()),
    }
    assert_eq!(
        result
            .map(|_| ())
            .expect_err("an invalid certificate must be refused")
            .kind(),
        ErrorKind::Tls
    );
}

#[test]
#[ignore = "needs the network"]
fn live_expired_certificate_is_refused() {
    live_refused("https://expired.badssl.com/");
}

#[test]
#[ignore = "needs the network"]
fn live_self_signed_certificate_is_refused() {
    live_refused("https://self-signed.badssl.com/");
}

#[test]
#[ignore = "needs the network"]
fn live_wrong_host_is_refused() {
    live_refused("https://wrong.host.badssl.com/");
}

/// A name under the reserved `.invalid` top-level domain never resolves (RFC 2606), with or without a network: the usual
/// offline case (D-37). It must be `Unreachable`, not the catch-all, and `get_bytes` must have tried three times.
#[test]
#[ignore = "asks the resolver of this machine and waits for the two retries"]
#[allow(clippy::print_stdout, reason = "the error kind is quoted in the plan summary")]
fn live_unresolved_host_is_unreachable() {
    let url = "https://name-that-does-not-resolve.invalid/";
    let started = Instant::now();
    let result = Client::new(None).get_bytes(url, 1 << 20);
    match &result {
        Ok(bytes) => println!(
            "{url}: ANSWERED with {} bytes (a failed lookup was expected)",
            bytes.len()
        ),
        Err(error) => println!("{url}: kind {:?}: {error}", error.kind()),
    }
    assert_eq!(
        result
            .map(|_| ())
            .expect_err("a name that does not resolve gives no body")
            .kind(),
        ErrorKind::Unreachable
    );
    assert!(
        started.elapsed() >= Duration::from_secs(4),
        "a failed lookup is tried again after 1 s and after 3 s"
    );
}

/// A body of `len` bytes that is not the same byte twice in a row, so a wrong offset shows.
fn body_of(len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| u8::try_from(index % 251).expect("a number below 251 is a byte"))
        .collect()
}

/// `download_resumable` with the checks every test shares: nothing cancels it, no limit, five seconds of stall time.
fn resume(
    client: &Client,
    url: &str,
    dest: &std::path::Path,
    limit: Option<u64>,
) -> Result<(), sucrose_http::HttpError> {
    client.download_resumable(
        url,
        dest,
        1 << 20,
        &AtomicBool::new(false),
        &mut |_, _| {},
        &move || limit,
        Duration::from_secs(5),
    )
}

#[test]
fn a_download_resumes_with_range_after_a_cut() {
    let scratch = Scratch::new("resume");
    let full = body_of(10_000);
    let served = full.clone();
    let server = FakeServer::start_handler(move |request| {
        if request.headers.contains_key("range") {
            Route::ranged(&served, request)
        } else {
            Route::truncated(served[..4_000].to_vec(), served.len())
        }
    });
    let client = client_for(&server);
    let dest = scratch.0.join("package.bin");
    let part = scratch.0.join("package.bin.part");

    let first = resume(&client, &server.at("/file"), &dest, None);

    assert!(first.is_err(), "a body that ends early is an error");
    assert!(!dest.exists());
    assert_eq!(fs::metadata(&part).expect("the part stays for the resume").len(), 4_000);
    let mut last = (0, None);
    client
        .download_resumable(
            &server.at("/file"),
            &dest,
            1 << 20,
            &AtomicBool::new(false),
            &mut |done, total| last = (done, total),
            &|| None,
            Duration::from_secs(5),
        )
        .expect("the resumed download completes");
    assert_eq!(fs::read(&dest).expect("the file"), full);
    assert!(!part.exists(), "the part is renamed into place");
    assert_eq!(
        last,
        (10_000, Some(10_000)),
        "progress counts the bytes already on disk"
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].headers.get("range"), None);
    assert_eq!(
        requests[1].headers.get("range").map(String::as_str),
        Some("bytes=4000-")
    );
}

#[test]
fn a_server_that_ignores_range_starts_again_from_zero() {
    let scratch = Scratch::new("ignore-range");
    let full = body_of(5_000);
    let served = full.clone();
    let server = FakeServer::start_handler(move |_| Route::ok(served.clone()));
    let dest = scratch.0.join("package.bin");
    fs::write(scratch.0.join("package.bin.part"), b"leftover!!").expect("a part of an earlier run");

    resume(&client_for(&server), &server.at("/file"), &dest, None).expect("the download completes");

    assert_eq!(fs::read(&dest).expect("the file"), full, "the old bytes are not kept");
    assert_eq!(
        server.requests()[0].headers.get("range").map(String::as_str),
        Some("bytes=10-")
    );
}

#[test]
fn a_range_answer_for_another_offset_starts_again() {
    let scratch = Scratch::new("other-offset");
    let full = body_of(5_000);
    let served = full.clone();
    let server = FakeServer::start_handler(move |request| {
        if request.headers.contains_key("range") {
            Route::partial(&served, 3)
        } else {
            Route::ok(served.clone())
        }
    });
    let dest = scratch.0.join("package.bin");
    fs::write(scratch.0.join("package.bin.part"), b"leftover!!").expect("a part of an earlier run");

    resume(&client_for(&server), &server.at("/file"), &dest, None).expect("the download completes");

    assert_eq!(fs::read(&dest).expect("the file"), full);
    let requests = server.requests();
    assert_eq!(
        requests.len(),
        2,
        "the answer for offset 3 was thrown away and the file asked for again"
    );
    assert_eq!(requests[1].headers.get("range"), None);
}

#[test]
fn the_rate_limit_keeps_the_average_under_the_limit() {
    let scratch = Scratch::new("limit");
    let full = body_of(300_000);
    let served = full.clone();
    let server = FakeServer::start_handler(move |_| Route::ok(served.clone()));
    let dest = scratch.0.join("package.bin");
    let limit = 200_000_u64;

    let started = Instant::now();
    resume(&client_for(&server), &server.at("/file"), &dest, Some(limit)).expect("the download completes");
    let elapsed = started.elapsed();

    assert_eq!(fs::read(&dest).expect("the file"), full);
    // 300000 bytes at 200000 bytes a second take 1.5 s; the wait for the last piece is not made.
    assert!(
        elapsed >= Duration::from_millis(1_200),
        "too fast for the limit: {elapsed:?}"
    );
    assert!(elapsed < Duration::from_secs(10), "far too slow: {elapsed:?}");
    let average = 300_000.0 / elapsed.as_secs_f64();
    assert!(average <= 250_000.0, "the average rate {average} is over the limit");
}

#[test]
fn a_download_without_a_byte_for_the_stall_time_fails_as_stalled() {
    let scratch = Scratch::new("stall");
    let server = FakeServer::start_handler(|_| Route::stalling(vec![7_u8; 10], 100, Duration::from_secs(3)));
    let dest = scratch.0.join("package.bin");

    let started = Instant::now();
    let result = client_for(&server).download_resumable(
        &server.at("/file"),
        &dest,
        1 << 20,
        &AtomicBool::new(false),
        &mut |_, _| {},
        &|| None,
        Duration::from_millis(300),
    );

    assert_eq!(kind_of(result), ErrorKind::Stalled);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the stall ends the download at once"
    );
    assert!(!dest.exists());
}

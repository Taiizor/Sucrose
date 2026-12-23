//! The writes of the shared client and the Soferity Download and Search posts against the fixture server (D-03: no write of any
//! test reaches the real server). The fixture applies the rules of the v8 `DownloadTelemetryController` (`rules` below) and of
//! the `SearchTelemetryController` (`search_rules`), so a post that passes here is one the server accepts.

#[path = "support/fake_server.rs"]
mod fake_server;

use std::{
    collections::HashMap,
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use fake_server::{FakeServer, Recorded, Route};
use md5::{Digest, Md5};
use serde_json::Value;
use sucrose_core::crash_report::{AppKind, CrashReport, exception_object};
use sucrose_http::{
    Client, ErrorKind, HttpError,
    analytic::{AnalyticTelemetry, PLACEHOLDER, post_analytic},
    is_valid_user_agent,
    soferity::{
        DownloadPostError, DownloadTelemetry, OnlineTelemetry, ReportPayload, SearchTelemetry, UPLOAD_MAX_BYTES,
        UpdateTelemetry, ZERO_GUID, check_report, check_upload, post_download, post_exception, post_online,
        post_report, post_search, post_update, post_upload,
    },
};

const GUID: &str = "3d3b197b-1833-6444-106f-41ddf733783b";

/// What the server's controller answers to `POST /v8/Telemetry/Download/<guid>`: 415 without a JSON body, 422 for the zero GUID,
/// an invalid User-Agent, a missing or empty field and a field over its limit (lengths in UTF-16 code units, as C# counts), else 200.
fn rules(request: &Recorded) -> Route {
    let Some(guid) = request.path.strip_prefix("/v8/Telemetry/Download/") else {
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
        .is_some_and(|agent| is_valid_user_agent(agent));
    if guid == ZERO_GUID || !agent_ok {
        return Route::status(422);
    }
    let Ok(value) = serde_json::from_slice::<Value>(&request.body) else {
        return Route::status(422);
    };
    let fields = [
        ("AppVersion", 15),
        ("WallpaperTitle", 100),
        ("WallpaperVersion", 15),
        ("WallpaperLocation", 200),
        ("WallpaperAppVersion", 15),
    ];
    let texts: Vec<Option<&str>> = fields.iter().map(|(name, _)| value[*name].as_str()).collect();
    if texts.iter().any(|text| text.is_none_or(str::is_empty)) {
        return Route::status(422);
    }
    let too_long = fields
        .iter()
        .zip(&texts)
        .any(|((_, limit), text)| text.is_some_and(|text| text.encode_utf16().count() > *limit));
    if too_long {
        return Route::status(422);
    }
    Route::ok("{\"Success\":true}")
}

fn payload() -> DownloadTelemetry {
    DownloadTelemetry {
        app_version: "26.11.22.1".to_owned(),
        wallpaper_title: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
        wallpaper_version: "1.0.0.0".to_owned(),
        wallpaper_location: "Wallpaper/AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
        wallpaper_app_version: "2.4.0.0".to_owned(),
    }
}

fn rule_server() -> FakeServer {
    FakeServer::start_handler(rules)
}

fn client_for(server: &FakeServer) -> Client {
    Client::for_test(&server.url())
}

/// The payload with one field replaced.
fn with_field(name: &str, value: String) -> DownloadTelemetry {
    let mut payload = payload();
    match name {
        "AppVersion" => payload.app_version = value,
        "WallpaperTitle" => payload.wallpaper_title = value,
        "WallpaperVersion" => payload.wallpaper_version = value,
        "WallpaperLocation" => payload.wallpaper_location = value,
        "WallpaperAppVersion" => payload.wallpaper_app_version = value,
        other => panic!("no field {other}"),
    }
    payload
}

const LIMITS: [(&str, usize); 5] = [
    ("AppVersion", 15),
    ("WallpaperTitle", 100),
    ("WallpaperVersion", 15),
    ("WallpaperLocation", 200),
    ("WallpaperAppVersion", 15),
];

/// The legacy GUID of one text: the MD5 of its UTF-8 bytes read as a .NET `Guid` (the first three groups little-endian), in the "D"
/// form, lower case. Test only (D-43): the app no longer derives an identity; 05-59 proves the crash-report AppIds with this.
fn md5_guid(text: &str) -> String {
    let digest = Md5::digest(text.as_bytes());
    let mut bytes: [u8; 16] = digest.into();
    bytes[0..4].reverse();
    bytes[4..6].reverse();
    bytes[6..8].reverse();
    let hex = |range: std::ops::Range<usize>| {
        bytes[range]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    format!(
        "{}-{}-{}-{}-{}",
        hex(0..4),
        hex(4..6),
        hex(6..8),
        hex(8..10),
        hex(10..16)
    )
}

#[test]
fn md5_guid_equals_the_dotnet_guid_of_the_md5_of_the_text() {
    // python3 -I -c 'import hashlib,uuid; print(uuid.UUID(bytes_le=hashlib.md5(b"a-b-c").digest()))'
    assert_eq!(md5_guid("a-b-c"), GUID);
    // python3 -I -c 'import hashlib,uuid; print(uuid.UUID(bytes_le=hashlib.md5("\u00fc-\u00e9-S".encode()).digest()))'
    assert_eq!(
        md5_guid("\u{fc}-\u{e9}-S"),
        "d4b26119-41fe-0343-20d5-b82a6388aaea",
        "the text is hashed as UTF-8"
    );
}

#[test]
fn the_app_ids_are_the_legacy_md5_guids_of_the_app_names() {
    // `Unique.Generate(AppName)` of the legacy Watchdog; the app keeps the three results as constants and runs no MD5.
    for kind in [AppKind::Portal, AppKind::Service, AppKind::Renderer] {
        assert_eq!(kind.app_id(), md5_guid(kind.app_name()), "{kind:?}");
    }
    assert_eq!(AppKind::Portal.app_name(), "Sucrose.Portal");
    assert_eq!(AppKind::Service.app_name(), "Sucrose.Service");
    assert_eq!(AppKind::Renderer.app_name(), "Sucrose.Renderer");
}

#[test]
fn download_post_is_accepted_by_the_controller_rules() {
    let server = rule_server();
    let client = client_for(&server);

    let status = post_download(&client, &server.url(), GUID, &payload()).expect("the server accepts it");

    assert_eq!(status, 200);
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "one post, no retry");
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("/v8/Telemetry/Download/{GUID}"));
    assert_eq!(
        request.headers.get("content-type").map(String::as_str),
        Some("application/json; charset=utf-8")
    );
    assert!(is_valid_user_agent(&request.headers["user-agent"]));
    let text = String::from_utf8(request.body.clone()).expect("the body is text");
    let positions: Vec<usize> = LIMITS
        .iter()
        .map(|(name, _)| text.find(&format!("\"{name}\":")).expect("the field is there"))
        .collect();
    assert!(positions.is_sorted(), "the fields are in the legacy order: {text}");
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["WallpaperLocation"], "Wallpaper/AbCdEfGhIjKlMnOpQrStUvWxY");
    assert_eq!(value["AppVersion"], "26.11.22.1");
}

#[test]
fn the_controller_rules_refuse_what_the_server_refuses() {
    let server = rule_server();
    let client = client_for(&server);
    let url = |guid: &str| server.at(&format!("/v8/Telemetry/Download/{guid}"));
    let status_of = |result: Result<Vec<u8>, HttpError>| result.expect_err("refused").kind();
    let body = serde_json::to_vec(&payload()).expect("json");

    assert_eq!(
        status_of(client.post_json(&url(ZERO_GUID), &body, 1024)),
        ErrorKind::Status(422),
        "the zero GUID"
    );
    for (name, limit) in LIMITS {
        let empty = serde_json::to_vec(&with_field(name, String::new())).expect("json");
        assert_eq!(
            status_of(client.post_json(&url(GUID), &empty, 1024)),
            ErrorKind::Status(422),
            "{name} empty"
        );
        let over = serde_json::to_vec(&with_field(name, "x".repeat(limit + 1))).expect("json");
        assert_eq!(
            status_of(client.post_json(&url(GUID), &over, 1024)),
            ErrorKind::Status(422),
            "{name} one over"
        );
        let exact = serde_json::to_vec(&with_field(name, "x".repeat(limit))).expect("json");
        client
            .post_json(&url(GUID), &exact, 1024)
            .unwrap_or_else(|error| panic!("{name} at the limit: {error}"));
    }
    // The User-Agent rule is the server's too; the client never sends an invalid one, so the rule is tried on a request by hand.
    let mut headers = std::collections::HashMap::new();
    headers.insert("content-type".to_owned(), "application/json".to_owned());
    headers.insert("user-agent".to_owned(), "curl/8.0".to_owned());
    let by_hand = Recorded {
        method: "POST".to_owned(),
        path: format!("/v8/Telemetry/Download/{GUID}"),
        headers,
        body,
    };
    assert_eq!(rules(&by_hand).status, 422);
}

#[test]
fn validate_refuses_the_payloads_the_server_would_refuse() {
    assert_eq!(payload().validate(), Ok(()));
    for (name, limit) in LIMITS {
        assert_eq!(with_field(name, String::new()).validate(), Err(name));
        assert_eq!(with_field(name, "x".repeat(limit + 1)).validate(), Err(name));
        assert_eq!(with_field(name, "x".repeat(limit)).validate(), Ok(()));
    }
    // The server counts UTF-16 code units: 50 characters outside the basic plane are 100 units, 51 are 102.
    assert_eq!(with_field("WallpaperTitle", "\u{1F600}".repeat(50)).validate(), Ok(()));
    assert_eq!(
        with_field("WallpaperTitle", "\u{1F600}".repeat(51)).validate(),
        Err("WallpaperTitle")
    );
}

#[test]
fn a_post_the_server_would_refuse_is_not_sent() {
    let server = rule_server();
    let client = client_for(&server);

    assert_eq!(
        post_download(&client, &server.url(), ZERO_GUID, &payload()),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        post_download(&client, &server.url(), "../../x", &payload()),
        Err(DownloadPostError::NotSent("identity")),
        "an identity that is not a GUID never reaches the address"
    );
    assert_eq!(
        post_download(
            &client,
            &server.url(),
            GUID,
            &with_field("WallpaperVersion", String::new())
        ),
        Err(DownloadPostError::NotSent("WallpaperVersion"))
    );
    assert!(server.requests().is_empty(), "nothing was sent");
}

#[test]
fn a_post_answered_with_an_error_is_made_once() {
    let server = FakeServer::start_handler(|_| Route::status(500));
    let client = client_for(&server);

    let error = post_download(&client, &server.url(), GUID, &payload()).expect_err("500");

    assert_eq!(error, DownloadPostError::Http(HttpError::Status(500)));
    assert_eq!(server.requests().len(), 1, "a write is never tried again");
}

#[test]
fn a_post_that_loses_its_connection_is_made_once() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let origin = format!("http://{}", listener.local_addr().expect("address"));
    let accepted = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&accepted);
    // Takes every connection and closes it without an answer.
    let acceptor = thread::spawn(move || {
        for stream in listener.incoming().take(1) {
            counter.fetch_add(1, Ordering::SeqCst);
            drop(stream);
        }
    });
    let client = Client::for_test(&origin);

    let result = post_download(&client, &origin, GUID, &payload());
    acceptor.join().expect("the acceptor ends");
    // The test client waits 10 ms and 30 ms between the tries of a GET; a retried post would have connected again by now.
    thread::sleep(Duration::from_millis(300));

    assert!(result.is_err(), "no answer came");
    assert_eq!(accepted.load(Ordering::SeqCst), 1, "one connection, no second try");
}

/// What the server's controller answers to `POST /v8/Telemetry/Search/<guid>`: 415 without a JSON body, 422 for the zero GUID, an
/// invalid User-Agent, a missing or empty field and a field over its limit (QueryText 50, ActivePage 25, AppVersion 15; lengths
/// in UTF-16 code units, as C# counts), else 200.
fn search_rules(request: &Recorded) -> Route {
    let Some(guid) = request.path.strip_prefix("/v8/Telemetry/Search/") else {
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
        .is_some_and(|agent| is_valid_user_agent(agent));
    if guid == ZERO_GUID || !agent_ok {
        return Route::status(422);
    }
    let Ok(value) = serde_json::from_slice::<Value>(&request.body) else {
        return Route::status(422);
    };
    let fields = [("QueryText", 50), ("ActivePage", 25), ("AppVersion", 15)];
    let texts: Vec<Option<&str>> = fields.iter().map(|(name, _)| value[*name].as_str()).collect();
    if texts.iter().any(|text| text.is_none_or(str::is_empty)) {
        return Route::status(422);
    }
    let too_long = fields
        .iter()
        .zip(&texts)
        .any(|((_, limit), text)| text.is_some_and(|text| text.encode_utf16().count() > *limit));
    if too_long {
        return Route::status(422);
    }
    Route::ok("{\"Success\":true}")
}

fn search() -> SearchTelemetry {
    SearchTelemetry {
        query_text: "rain".to_owned(),
        active_page: "Store".to_owned(),
        app_version: "26.11.22.1".to_owned(),
    }
}

const SEARCH_LIMITS: [(&str, usize); 3] = [("QueryText", 50), ("ActivePage", 25), ("AppVersion", 15)];

/// The search payload with one field replaced.
fn search_with(name: &str, value: String) -> SearchTelemetry {
    let mut payload = search();
    match name {
        "QueryText" => payload.query_text = value,
        "ActivePage" => payload.active_page = value,
        "AppVersion" => payload.app_version = value,
        other => panic!("no field {other}"),
    }
    payload
}

#[test]
fn search_post_is_accepted_by_the_controller_rules() {
    let server = FakeServer::start_handler(search_rules);
    let client = client_for(&server);

    let status = post_search(&client, &server.url(), GUID, &search()).expect("the server accepts it");
    let library = post_search(
        &client,
        &server.url(),
        GUID,
        &search_with("ActivePage", "Library".to_owned()),
    )
    .expect("the Library page is accepted too");

    assert_eq!((status, library), (200, 200));
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "one post each, no retry");
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("/v8/Telemetry/Search/{GUID}"));
    assert_eq!(
        request.headers.get("content-type").map(String::as_str),
        Some("application/json; charset=utf-8")
    );
    assert!(is_valid_user_agent(&request.headers["user-agent"]));
    let text = String::from_utf8(request.body.clone()).expect("the body is text");
    let positions: Vec<usize> = SEARCH_LIMITS
        .iter()
        .map(|(name, _)| text.find(&format!("\"{name}\":")).expect("the field is there"))
        .collect();
    assert!(positions.is_sorted(), "the fields are in the legacy order: {text}");
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["QueryText"], "rain");
    assert_eq!(value["ActivePage"], "Store");
    assert_eq!(value["AppVersion"], "26.11.22.1");
}

#[test]
fn the_search_controller_rules_refuse_what_the_server_refuses() {
    let server = FakeServer::start_handler(search_rules);
    let client = client_for(&server);
    let url = |guid: &str| server.at(&format!("/v8/Telemetry/Search/{guid}"));
    let status_of = |result: Result<Vec<u8>, HttpError>| result.expect_err("refused").kind();
    let body = serde_json::to_vec(&search()).expect("json");

    assert_eq!(
        status_of(client.post_json(&url(ZERO_GUID), &body, 1024)),
        ErrorKind::Status(422),
        "the zero GUID"
    );
    for (name, limit) in SEARCH_LIMITS {
        let empty = serde_json::to_vec(&search_with(name, String::new())).expect("json");
        assert_eq!(
            status_of(client.post_json(&url(GUID), &empty, 1024)),
            ErrorKind::Status(422),
            "{name} empty"
        );
        let over = serde_json::to_vec(&search_with(name, "x".repeat(limit + 1))).expect("json");
        assert_eq!(
            status_of(client.post_json(&url(GUID), &over, 1024)),
            ErrorKind::Status(422),
            "{name} one over"
        );
        let exact = serde_json::to_vec(&search_with(name, "x".repeat(limit))).expect("json");
        client
            .post_json(&url(GUID), &exact, 1024)
            .unwrap_or_else(|error| panic!("{name} at the limit: {error}"));
    }
}

#[test]
fn an_empty_or_too_long_search_is_not_sent() {
    let server = FakeServer::start_handler(search_rules);
    let client = client_for(&server);

    assert_eq!(search().validate(), Ok(()));
    for (name, limit) in SEARCH_LIMITS {
        assert_eq!(search_with(name, String::new()).validate(), Err(name));
        assert_eq!(search_with(name, "x".repeat(limit + 1)).validate(), Err(name));
        assert_eq!(search_with(name, "x".repeat(limit)).validate(), Ok(()));
        assert_eq!(
            post_search(&client, &server.url(), GUID, &search_with(name, String::new())),
            Err(DownloadPostError::NotSent(name))
        );
        assert_eq!(
            post_search(&client, &server.url(), GUID, &search_with(name, "x".repeat(limit + 1))),
            Err(DownloadPostError::NotSent(name))
        );
    }
    // The server counts UTF-16 code units: 25 characters outside the basic plane are 50 units, 26 are 52.
    assert_eq!(search_with("QueryText", "\u{1F600}".repeat(25)).validate(), Ok(()));
    assert_eq!(
        search_with("QueryText", "\u{1F600}".repeat(26)).validate(),
        Err("QueryText")
    );
    assert_eq!(
        post_search(&client, &server.url(), ZERO_GUID, &search()),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        post_search(&client, &server.url(), "../../x", &search()),
        Err(DownloadPostError::NotSent("identity")),
        "an identity that is not a GUID never reaches the address"
    );
    assert!(server.requests().is_empty(), "nothing was sent");
}

#[test]
fn a_search_post_answered_with_an_error_is_made_once() {
    let server = FakeServer::start_handler(|_| Route::status(500));
    let client = client_for(&server);

    let error = post_search(&client, &server.url(), GUID, &search()).expect_err("500");

    assert_eq!(error, DownloadPostError::Http(HttpError::Status(500)));
    assert_eq!(server.requests().len(), 1, "a write is never tried again");
}

fn online(time: u32) -> OnlineTelemetry {
    OnlineTelemetry {
        app_version: "26.11.22.1".to_owned(),
        time,
    }
}

#[test]
fn online_post_reaches_the_fake_server_with_the_installation_id() {
    let server = FakeServer::start_handler(fake_server::online_rules);
    let client = client_for(&server);

    let status = post_online(&client, &server.url(), GUID, &online(1)).expect("the server accepts it");

    assert_eq!(status, 200);
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "one post, no retry");
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("/v8/Telemetry/Online/{GUID}"));
    assert!(is_valid_user_agent(&request.headers["user-agent"]));
    let text = String::from_utf8(request.body.clone()).expect("the body is text");
    assert!(
        text.find("\"AppVersion\":").expect("AppVersion") < text.find("\"Time\":").expect("Time"),
        "the fields are in the legacy order: {text}"
    );
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["AppVersion"], "26.11.22.1");
    assert_eq!(value["Time"], 1);
}

#[test]
fn online_time_outside_1_to_150_is_not_sent() {
    let server = FakeServer::start_handler(fake_server::online_rules);
    let client = client_for(&server);

    for time in [0, 151, 1000] {
        assert_eq!(online(time).validate(), Err("Time"));
        assert_eq!(
            post_online(&client, &server.url(), GUID, &online(time)),
            Err(DownloadPostError::NotSent("Time"))
        );
    }
    for time in [1, 120, 149, 150] {
        assert_eq!(online(time).validate(), Ok(()));
    }
    let long = OnlineTelemetry {
        app_version: "x".repeat(16),
        time: 1,
    };
    assert_eq!(
        post_online(&client, &server.url(), GUID, &long),
        Err(DownloadPostError::NotSent("AppVersion"))
    );
    let fifteen = OnlineTelemetry {
        app_version: "x".repeat(15),
        time: 1,
    };
    assert_eq!(fifteen.validate(), Ok(()));
    assert_eq!(
        post_online(&client, &server.url(), ZERO_GUID, &online(1)),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        post_online(&client, &server.url(), "../../x", &online(1)),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert!(server.requests().is_empty(), "nothing was sent");
}

#[test]
fn the_fake_server_refuses_an_online_post_like_the_controller() {
    let server = FakeServer::start_handler(fake_server::online_rules);
    let client = client_for(&server);
    let url = |guid: &str| server.at(&format!("/v8/Telemetry/Online/{guid}"));
    let body = |text: &str| text.as_bytes().to_vec();

    assert_eq!(
        client
            .post_json_with_status(&url(GUID), &body("{\"AppVersion\":\"1.0\",\"Time\":150}"), 1024)
            .expect("ok")
            .0,
        200
    );
    for refused in [
        "{\"AppVersion\":\"1.0\",\"Time\":0}",
        "{\"AppVersion\":\"1.0\",\"Time\":151}",
        "{\"AppVersion\":\"1234567890123456\",\"Time\":5}",
        "{\"AppVersion\":\"1.0\"}",
        "{\"Time\":5}",
        "not json",
    ] {
        assert_eq!(
            client
                .post_json_with_status(&url(GUID), &body(refused), 1024)
                .expect_err(refused),
            HttpError::Status(422),
            "{refused}"
        );
    }
    assert_eq!(
        client
            .post_json_with_status(&url(ZERO_GUID), &body("{\"AppVersion\":\"1.0\",\"Time\":5}"), 1024)
            .expect_err("zero guid"),
        HttpError::Status(422)
    );
}

fn update_payload(auto_type: &str) -> UpdateTelemetry {
    UpdateTelemetry {
        app_version: "26.11.22.1".to_owned(),
        update_auto_type: auto_type.to_owned(),
    }
}

#[test]
fn update_post_reaches_the_fake_server_with_the_installation_id() {
    let server = FakeServer::start_handler(fake_server::update_rules);
    let client = client_for(&server);

    let status = post_update(&client, &server.url(), GUID, &update_payload("Visible")).expect("the server accepts it");

    assert_eq!(status, 200);
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "one post, no retry");
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("/v8/Telemetry/Update/{GUID}"));
    assert!(is_valid_user_agent(&request.headers["user-agent"]));
    let text = String::from_utf8(request.body.clone()).expect("the body is text");
    assert!(
        text.find("\"AppVersion\":").expect("AppVersion") < text.find("\"UpdateAutoType\":").expect("UpdateAutoType"),
        "the fields are in the legacy order: {text}"
    );
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["AppVersion"], "26.11.22.1");
    assert_eq!(value["UpdateAutoType"], "Visible");
}

#[test]
fn update_fields_outside_the_controller_rules_are_not_sent() {
    let server = FakeServer::start_handler(fake_server::update_rules);
    let client = client_for(&server);
    let with = |app_version: &str, auto_type: &str| UpdateTelemetry {
        app_version: app_version.to_owned(),
        update_auto_type: auto_type.to_owned(),
    };

    assert_eq!(with("", "Visible").validate(), Err("AppVersion"));
    assert_eq!(with(&"x".repeat(16), "Visible").validate(), Err("AppVersion"));
    assert_eq!(with("1.0", "").validate(), Err("UpdateAutoType"));
    assert_eq!(with("1.0", &"x".repeat(26)).validate(), Err("UpdateAutoType"));
    assert_eq!(with(&"x".repeat(15), &"y".repeat(25)).validate(), Ok(()));
    for refused in [
        with("", "Visible"),
        with(&"x".repeat(16), "Visible"),
        with("1.0", ""),
        with("1.0", &"x".repeat(26)),
    ] {
        assert!(matches!(
            post_update(&client, &server.url(), GUID, &refused),
            Err(DownloadPostError::NotSent(_))
        ));
    }
    assert_eq!(
        post_update(&client, &server.url(), ZERO_GUID, &update_payload("Visible")),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        post_update(&client, &server.url(), "../../x", &update_payload("Visible")),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert!(server.requests().is_empty(), "nothing was sent");
}

#[test]
fn the_fake_server_refuses_an_update_post_like_the_controller() {
    let server = FakeServer::start_handler(fake_server::update_rules);
    let client = client_for(&server);
    let url = |guid: &str| server.at(&format!("/v8/Telemetry/Update/{guid}"));
    let body = |text: &str| text.as_bytes().to_vec();

    assert_eq!(
        client
            .post_json_with_status(
                &url(GUID),
                &body("{\"AppVersion\":\"1.0\",\"UpdateAutoType\":\"SemiSilent\"}"),
                1024
            )
            .expect("ok")
            .0,
        200
    );
    for refused in [
        "{\"AppVersion\":\"\",\"UpdateAutoType\":\"Visible\"}",
        "{\"AppVersion\":\"1234567890123456\",\"UpdateAutoType\":\"Visible\"}",
        "{\"AppVersion\":\"1.0\",\"UpdateAutoType\":\"\"}",
        "{\"AppVersion\":\"1.0\",\"UpdateAutoType\":\"12345678901234567890123456\"}",
        "{\"AppVersion\":\"1.0\"}",
        "{\"UpdateAutoType\":\"Visible\"}",
        "not json",
    ] {
        assert_eq!(
            client
                .post_json_with_status(&url(GUID), &body(refused), 1024)
                .expect_err(refused),
            HttpError::Status(422),
            "{refused}"
        );
    }
    assert_eq!(
        client
            .post_json_with_status(
                &url(ZERO_GUID),
                &body("{\"AppVersion\":\"1.0\",\"UpdateAutoType\":\"Visible\"}"),
                1024
            )
            .expect_err("zero guid"),
        HttpError::Status(422)
    );
}

fn analytic() -> AnalyticTelemetry {
    AnalyticTelemetry {
        app_exit: false,
        is_server: false,
        run_startup: 0,
        app_visible: false,
        store_adult: false,
        store_start: false,
        update_auto: false,
        user_name: "-".to_owned(),
        engine_gif: "Sample".to_owned(),
        engine_url: "Sample".to_owned(),
        engine_web: "Sample".to_owned(),
        is_exception: false,
        is_telemetry: true,
        library_move: false,
        theme_type: "Sample".to_owned(),
        total_memory: 17179869184,
        app_version: "26.11.22.1".to_owned(),
        developer_port: 0,
        library_start: false,
        number_of_cores: 8,
        store_duration: 12,
        store_preview: false,
        volume_silent: false,
        culture_code: "TR".to_owned(),
        culture_name: "tr-TR".to_owned(),
        cycling_active: false,
        developer_mode: false,
        device_model: "Sample".to_owned(),
        engine_video: "Sample".to_owned(),
        is_workstation: false,
        stretch_type: "Sample".to_owned(),
        wallpaper_loop: false,
        app_framework: "Rust".to_owned(),
        discord_connect: false,
        library_preview: false,
        store_pagination: 10,
        wallpaper_volume: 50,
        advertising_delay: 30,
        engine_you_tube: "Sample".to_owned(),
        background_opacity: 100,
        culture_display: "Sample".to_owned(),
        graphic_adapter: "".to_owned(),
        library_pagination: 10,
        network_adapter: "".to_owned(),
        update_auto_type: "Sample".to_owned(),
        user_identifier: "-".to_owned(),
        wallpaper_shuffle: false,
        advertising_active: false,
        app_architecture: "Sample".to_owned(),
        background_image: "".to_owned(),
        engine_input_type: "Sample".to_owned(),
        graphic_adapters: "Adapter A,Adapter B".to_owned(),
        input_module_type: "Sample".to_owned(),
        library_location: "-".to_owned(),
        lock_performance: "Sample".to_owned(),
        network_adapters: "Network A".to_owned(),
        number_of_processors: 16,
        operating_system: "Sample".to_owned(),
        store_server_type: "Sample".to_owned(),
        user_identifying: "-".to_owned(),
        device_processors: "Processor A".to_owned(),
        engine_screen_type: "Sample".to_owned(),
        focus_performance: "Sample".to_owned(),
        engine_input_desktop: false,
        pause_performance: "Sample".to_owned(),
        performance_counter: false,
        sleep_performance: "Sample".to_owned(),
        update_module_type: "Sample".to_owned(),
        update_server_type: "Sample".to_owned(),
        background_stretch: "Sample".to_owned(),
        communication_type: "Sample".to_owned(),
        display_screen_type: "Sample".to_owned(),
        engine_application: "Sample".to_owned(),
        engine_volume_desktop: false,
        manufacturer_brand: "Sample".to_owned(),
        memory_performance: "Sample".to_owned(),
        remote_performance: "Sample".to_owned(),
        update_channel_type: "Sample".to_owned(),
        battery_performance: "Sample".to_owned(),
        console_performance: "Sample".to_owned(),
        cycling_transition_time: 1800,
        graphic_performance: "Sample".to_owned(),
        library_delete_confirm: false,
        library_delete_corrupt: false,
        network_performance: "Sample".to_owned(),
        session_performance: "Sample".to_owned(),
        virtual_performance: "Sample".to_owned(),
        process_architecture: "Sample".to_owned(),
        update_extension_type: "Sample".to_owned(),
        advertising_menu_visible: false,
        operating_system_build: "Sample".to_owned(),
        processor_performance: "Sample".to_owned(),
        volume_silent_sensitivity: 5,
        cycling_transition_type: "Sample".to_owned(),
        full_screen_performance: "Sample".to_owned(),
        processor_architecture: "Sample".to_owned(),
        screen_saver_performance: "Sample".to_owned(),
        battery_saver_performance: "Sample".to_owned(),
        operating_system_architecture: "Sample".to_owned(),
    }
}

/// The 99 JSON names of the legacy `AnalyticTemeletryData` model, in its order.
const ANALYTIC_ORDER: [&str; 99] = [
    "AppExit",
    "IsServer",
    "RunStartup",
    "AppVisible",
    "StoreAdult",
    "StoreStart",
    "UpdateAuto",
    "UserName",
    "EngineGif",
    "EngineUrl",
    "EngineWeb",
    "IsException",
    "IsTelemetry",
    "LibraryMove",
    "ThemeType",
    "TotalMemory",
    "AppVersion",
    "DeveloperPort",
    "LibraryStart",
    "NumberOfCores",
    "StoreDuration",
    "StorePreview",
    "VolumeSilent",
    "CultureCode",
    "CultureName",
    "CyclingActive",
    "DeveloperMode",
    "DeviceModel",
    "EngineVideo",
    "IsWorkstation",
    "StretchType",
    "WallpaperLoop",
    "AppFramework",
    "DiscordConnect",
    "LibraryPreview",
    "StorePagination",
    "WallpaperVolume",
    "AdvertisingDelay",
    "EngineYouTube",
    "BackgroundOpacity",
    "CultureDisplay",
    "GraphicAdapter",
    "LibraryPagination",
    "NetworkAdapter",
    "UpdateAutoType",
    "UserIdentifier",
    "WallpaperShuffle",
    "AdvertisingActive",
    "AppArchitecture",
    "BackgroundImage",
    "EngineInputType",
    "GraphicAdapters",
    "InputModuleType",
    "LibraryLocation",
    "LockPerformance",
    "NetworkAdapters",
    "NumberOfProcessors",
    "OperatingSystem",
    "StoreServerType",
    "UserIdentifying",
    "DeviceProcessors",
    "EngineScreenType",
    "FocusPerformance",
    "EngineInputDesktop",
    "PausePerformance",
    "PerformanceCounter",
    "SleepPerformance",
    "UpdateModuleType",
    "UpdateServerType",
    "BackgroundStretch",
    "CommunicationType",
    "DisplayScreenType",
    "EngineApplication",
    "EngineVolumeDesktop",
    "ManufacturerBrand",
    "MemoryPerformance",
    "RemotePerformance",
    "UpdateChannelType",
    "BatteryPerformance",
    "ConsolePerformance",
    "CyclingTransitionTime",
    "GraphicPerformance",
    "LibraryDeleteConfirm",
    "LibraryDeleteCorrupt",
    "NetworkPerformance",
    "SessionPerformance",
    "VirtualPerformance",
    "ProcessArchitecture",
    "UpdateExtensionType",
    "AdvertisingMenuVisible",
    "OperatingSystemBuild",
    "ProcessorPerformance",
    "VolumeSilentSensitivity",
    "CyclingTransitionType",
    "FullScreenPerformance",
    "ProcessorArchitecture",
    "ScreenSaverPerformance",
    "BatterySaverPerformance",
    "OperatingSystemArchitecture",
];

/// The payload with the JSON field `name` set to `value` (through the JSON form, so every field is reachable by its name).
fn analytic_with(name: &str, value: Value) -> AnalyticTelemetry {
    let mut json = serde_json::to_value(analytic()).expect("json");
    json[name] = value;
    serde_json::from_value(json).expect("a payload of the same shape")
}

#[test]
fn analytic_payload_keys_follow_the_legacy_model_order() {
    let text = serde_json::to_string(&analytic()).expect("json");

    let mut at = 0;
    for name in ANALYTIC_ORDER {
        let found = text[at..]
            .find(&format!("\"{name}\":"))
            .unwrap_or_else(|| panic!("{name} follows the one before it: {text}"));
        at += found + name.len();
    }
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value.as_object().expect("an object").len(), 99, "exactly the 99 fields");
    assert_eq!(analytic().validate(), Ok(()));
}

#[test]
fn analytic_post_reaches_the_fake_server_with_the_placeholders() {
    let server = FakeServer::start_handler(fake_server::analytic_rules);
    let client = client_for(&server);

    let status = post_analytic(&client, &server.url(), GUID, &analytic()).expect("the server accepts it");

    assert_eq!(status, 200);
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "one post, no retry");
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("/v8/Telemetry/Analytic/{GUID}"));
    assert!(is_valid_user_agent(&request.headers["user-agent"]));
    let value: Value = serde_json::from_slice(&request.body).expect("json");
    for name in ["UserName", "UserIdentifier", "UserIdentifying", "LibraryLocation"] {
        assert_eq!(value[name], PLACEHOLDER, "{name}");
    }
    assert_eq!(value["BackgroundImage"], "");
    assert_eq!(value["AppFramework"], "Rust");
    assert_eq!(value["TotalMemory"], 17_179_869_184_i64);
    assert_eq!(PLACEHOLDER, "-");

    assert_eq!(
        post_analytic(&client, &server.url(), ZERO_GUID, &analytic()),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        post_analytic(&client, &server.url(), "../../x", &analytic()),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        server.requests().len(),
        1,
        "an identity the server refuses is never sent"
    );
}

#[test]
fn analytic_validation_refuses_what_the_controller_refuses() {
    let server = FakeServer::start_handler(fake_server::analytic_rules);
    let client = client_for(&server);
    let url = server.at(&format!("/v8/Telemetry/Analytic/{GUID}"));
    let sends = |payload: &AnalyticTelemetry| {
        let body = serde_json::to_vec(payload).expect("json");
        match client.post_json_with_status(&url, &body, 1024) {
            Ok((200, _)) => true,
            Err(HttpError::Status(422)) => false,
            other => panic!("unexpected answer {other:?}"),
        }
    };
    let base: Value = serde_json::to_value(analytic()).expect("json");

    // Every field with values around every limit the controller has: validate and the controller agree on all of them.
    let mut refused = 0;
    for (name, value) in base.as_object().expect("an object") {
        let candidates: Vec<Value> = if value.is_string() {
            [
                0_usize, 1, 2, 3, 10, 11, 15, 16, 25, 26, 50, 100, 101, 250, 251, 4096, 4097, 10240, 10241,
            ]
            .iter()
            .map(|length| Value::from("x".repeat(*length)))
            .collect()
        } else if value.is_i64() || value.is_u64() {
            [
                -1_i64, 0, 1, 10, 11, 24, 25, 29, 30, 99, 100, 101, 720, 721, 65535, 65536, 99999, 100_000,
            ]
            .iter()
            .map(|number| Value::from(*number))
            .collect()
        } else {
            continue;
        };
        for candidate in candidates {
            let payload = analytic_with(name, candidate.clone());
            let accepted = sends(&payload);
            assert_eq!(
                payload.validate().is_ok(),
                accepted,
                "{name} = {candidate}: validate and the controller disagree"
            );
            if !accepted {
                refused += 1;
                assert_eq!(
                    payload.validate(),
                    Err(ANALYTIC_ORDER[ANALYTIC_ORDER.iter().position(|n| n == name).expect("known")])
                );
            }
        }
    }
    assert!(refused > 300, "the sweep reached the limits of every field: {refused}");

    // The rules the plan names, one by one.
    let named: [(&str, Value, bool); 17] = [
        ("UserName", Value::from(""), false),
        ("LibraryLocation", Value::from(""), false),
        ("DeviceProcessors", Value::from(""), false),
        ("BackgroundImage", Value::from(""), true),
        ("GraphicAdapters", Value::from(""), true),
        ("CultureCode", Value::from("TRX"), false),
        ("RunStartup", Value::from(-1), false),
        ("StoreDuration", Value::from(25), false),
        ("StorePagination", Value::from(101), false),
        ("LibraryPagination", Value::from(0), false),
        ("WallpaperVolume", Value::from(101), false),
        ("AdvertisingDelay", Value::from(29), false),
        ("CyclingTransitionTime", Value::from(100_000), false),
        ("VolumeSilentSensitivity", Value::from(11), false),
        ("DeveloperPort", Value::from(65536), false),
        ("TotalMemory", Value::from(-1), false),
        ("NumberOfProcessors", Value::from(-1), false),
    ];
    for (name, value, accepted) in named {
        let payload = analytic_with(name, value);
        assert_eq!(payload.validate().is_ok(), accepted, "{name}");
        if !accepted {
            assert_eq!(
                payload.validate(),
                Err(ANALYTIC_ORDER[ANALYTIC_ORDER.iter().position(|n| *n == name).expect("known")])
            );
        }
    }
    assert_eq!(
        analytic_with("NumberOfCores", Value::from(-1)).validate(),
        Err("NumberOfCores")
    );
    // The post of a payload validate refuses sends nothing.
    let before = server.requests().len();
    assert_eq!(
        post_analytic(
            &client,
            &server.url(),
            GUID,
            &analytic_with("UserName", Value::from(""))
        ),
        Err(DownloadPostError::NotSent("UserName"))
    );
    assert_eq!(server.requests().len(), before);
}

#[test]
fn the_fake_server_refuses_an_empty_required_analytic_field_like_the_controller() {
    let server = FakeServer::start_handler(fake_server::analytic_rules);
    let client = client_for(&server);
    let url = |guid: &str| server.at(&format!("/v8/Telemetry/Analytic/{guid}"));
    let post = |guid: &str, value: &Value| client.post_json_with_status(&url(guid), value.to_string().as_bytes(), 1024);
    let base: Value = serde_json::to_value(analytic()).expect("json");

    assert_eq!(post(GUID, &base).expect("ok").0, 200);
    let mut emptied = base.clone();
    emptied["EngineGif"] = Value::from("");
    assert_eq!(
        post(GUID, &emptied).expect_err("an empty required text"),
        HttpError::Status(422)
    );
    let mut missing = base.clone();
    missing.as_object_mut().expect("an object").remove("AppExit");
    assert_eq!(
        post(GUID, &missing).expect_err("a missing field"),
        HttpError::Status(422)
    );
    let mut mistyped = base.clone();
    mistyped["StoreAdult"] = Value::from("true");
    assert_eq!(
        post(GUID, &mistyped).expect_err("a text for a flag"),
        HttpError::Status(422)
    );
    let mut long = base.clone();
    long["AppVersion"] = Value::from("x".repeat(16));
    assert_eq!(post(GUID, &long).expect_err("over its length"), HttpError::Status(422));
    let mut range = base.clone();
    range["StoreDuration"] = Value::from(0);
    assert_eq!(
        post(GUID, &range).expect_err("outside its range"),
        HttpError::Status(422)
    );
    assert_eq!(post(ZERO_GUID, &base).expect_err("zero guid"), HttpError::Status(422));
    assert_eq!(
        client
            .post_json_with_status(&url(GUID), b"not json", 1024)
            .expect_err("not json"),
        HttpError::Status(422)
    );
}

#[test]
fn a_post_goes_only_to_an_https_address() {
    let result = Client::new(None).post_json("http://127.0.0.1:9/v8/x", b"{}", 1024);

    assert_eq!(result.expect_err("refused").kind(), ErrorKind::Insecure);
}

#[test]
fn an_answer_over_the_cap_is_refused() {
    let server = FakeServer::start_handler(|_| Route::ok(vec![b'x'; 17]));
    let client = client_for(&server);

    let at_cap = client.post_json(&server.at("/a"), b"{}", 17).expect("exactly the cap");
    let over = client.post_json(&server.at("/a"), b"{}", 16);

    assert_eq!(at_cap.len(), 17);
    assert_eq!(over.expect_err("one byte over").kind(), ErrorKind::TooLarge);
}

/// What the server's controller answers to `GET /v8/Optional/Report/Check/<guid>` and `POST /v8/Optional/Report/<guid>`
/// (`ReportOptionalController`): 422 for the zero GUID and an invalid User-Agent, 415 without a JSON body, 422 for a missing or empty
/// field and a field over its limit (lengths in UTF-16 code units, as C# counts), else 200.
fn report_rules(request: &Recorded) -> Route {
    let agent_ok = request
        .headers
        .get("user-agent")
        .is_some_and(|agent| is_valid_user_agent(agent));
    if let Some(guid) = request.path.strip_prefix("/v8/Optional/Report/Check/") {
        if request.method != "GET" {
            return Route::status(405);
        }
        return if guid == ZERO_GUID || !agent_ok {
            Route::status(422)
        } else {
            Route::ok("{\"Success\":true}")
        };
    }
    let Some(guid) = request.path.strip_prefix("/v8/Optional/Report/") else {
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
    if guid == ZERO_GUID || !agent_ok {
        return Route::status(422);
    }
    let Ok(value) = serde_json::from_slice::<Value>(&request.body) else {
        return Route::status(422);
    };
    let texts: Vec<Option<&str>> = REPORT_LIMITS.iter().map(|(name, _)| value[*name].as_str()).collect();
    if texts.iter().any(|text| text.is_none_or(str::is_empty)) {
        return Route::status(422);
    }
    let too_long = REPORT_LIMITS
        .iter()
        .zip(&texts)
        .any(|((_, limit), text)| text.is_some_and(|text| text.encode_utf16().count() > *limit));
    if too_long {
        return Route::status(422);
    }
    Route::ok("{\"Success\":true}")
}

/// The report fields in the legacy order with the limits of the controller.
const REPORT_LIMITS: [(&str, usize); 8] = [
    ("AppVersion", 15),
    ("ContactEmail", 250),
    ("WallpaperTitle", 100),
    ("RelatedCategory", 100),
    ("WallpaperVersion", 15),
    ("WallpaperLocation", 200),
    ("DescriptionMessage", 2500),
    ("WallpaperAppVersion", 15),
];

fn report() -> ReportPayload {
    ReportPayload {
        app_version: "26.11.22.1".to_owned(),
        contact_email: "someone@example.com".to_owned(),
        wallpaper_title: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
        related_category: "CopyrightViolation".to_owned(),
        wallpaper_version: "1.0.0.0".to_owned(),
        wallpaper_location: "Wallpaper/AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
        description_message: "It is not theirs.".to_owned(),
        wallpaper_app_version: "2.4.0.0".to_owned(),
    }
}

/// The report with one field replaced.
fn report_with(name: &str, value: String) -> ReportPayload {
    let mut payload = report();
    match name {
        "AppVersion" => payload.app_version = value,
        "ContactEmail" => payload.contact_email = value,
        "WallpaperTitle" => payload.wallpaper_title = value,
        "RelatedCategory" => payload.related_category = value,
        "WallpaperVersion" => payload.wallpaper_version = value,
        "WallpaperLocation" => payload.wallpaper_location = value,
        "DescriptionMessage" => payload.description_message = value,
        "WallpaperAppVersion" => payload.wallpaper_app_version = value,
        other => panic!("no field {other}"),
    }
    payload
}

#[test]
fn report_check_then_post_follow_the_controller_rules() {
    let server = FakeServer::start_handler(report_rules);
    let client = client_for(&server);

    let checked = check_report(&client, &server.url(), GUID).expect("the server agrees");
    let sent = post_report(&client, &server.url(), GUID, &report()).expect("the server accepts it");

    assert_eq!((checked, sent), (200, 200));
    let requests = server.requests();
    assert_eq!(requests.len(), 2, "one check and one post, no retry");
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, format!("/v8/Optional/Report/Check/{GUID}"));
    let post = &requests[1];
    assert_eq!(post.method, "POST");
    assert_eq!(post.path, format!("/v8/Optional/Report/{GUID}"));
    assert_eq!(
        post.headers.get("content-type").map(String::as_str),
        Some("application/json; charset=utf-8")
    );
    assert!(is_valid_user_agent(&post.headers["user-agent"]));
    let text = String::from_utf8(post.body.clone()).expect("the body is text");
    let positions: Vec<usize> = REPORT_LIMITS
        .iter()
        .map(|(name, _)| text.find(&format!("\"{name}\":")).expect("the field is there"))
        .collect();
    assert!(positions.is_sorted(), "the fields are in the legacy order: {text}");
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["RelatedCategory"], "CopyrightViolation");
    assert_eq!(value["WallpaperLocation"], "Wallpaper/AbCdEfGhIjKlMnOpQrStUvWxY");
}

#[test]
fn a_report_over_a_limit_is_not_sent() {
    let server = FakeServer::start_handler(report_rules);
    let client = client_for(&server);
    let url = |guid: &str| server.at(&format!("/v8/Optional/Report/{guid}"));
    let status_of = |result: Result<Vec<u8>, HttpError>| result.expect_err("refused").kind();

    assert_eq!(report().validate(), Ok(()));
    for (name, limit) in REPORT_LIMITS {
        assert_eq!(report_with(name, String::new()).validate(), Err(name));
        assert_eq!(report_with(name, "x".repeat(limit + 1)).validate(), Err(name));
        assert_eq!(report_with(name, "x".repeat(limit)).validate(), Ok(()));
        assert_eq!(
            post_report(&client, &server.url(), GUID, &report_with(name, String::new())),
            Err(DownloadPostError::NotSent(name))
        );
        assert_eq!(
            post_report(&client, &server.url(), GUID, &report_with(name, "x".repeat(limit + 1))),
            Err(DownloadPostError::NotSent(name))
        );
    }
    assert!(server.requests().is_empty(), "nothing was sent");
    // The fixture applies the server's own rules: what the client refuses the server refuses too, and the limit itself passes.
    let body = |payload: &ReportPayload| serde_json::to_vec(payload).expect("json");
    assert_eq!(
        status_of(client.post_json(&url(ZERO_GUID), &body(&report()), 1024)),
        ErrorKind::Status(422),
        "the zero GUID"
    );
    for (name, limit) in REPORT_LIMITS {
        assert_eq!(
            status_of(client.post_json(&url(GUID), &body(&report_with(name, "x".repeat(limit + 1))), 1024)),
            ErrorKind::Status(422),
            "{name} one over"
        );
        client
            .post_json(&url(GUID), &body(&report_with(name, "x".repeat(limit))), 1024)
            .unwrap_or_else(|error| panic!("{name} at the limit: {error}"));
    }
    // The server counts UTF-16 code units: 1250 characters outside the basic plane are 2500 units, 1251 are 2502.
    assert_eq!(
        report_with("DescriptionMessage", "\u{1F600}".repeat(1250)).validate(),
        Ok(())
    );
    assert_eq!(
        report_with("DescriptionMessage", "\u{1F600}".repeat(1251)).validate(),
        Err("DescriptionMessage")
    );
}

#[test]
fn a_report_never_goes_out_with_the_zero_identity_or_an_address_that_is_not_a_guid() {
    let server = FakeServer::start_handler(report_rules);
    let client = client_for(&server);

    for guid in [ZERO_GUID, "../../x"] {
        assert_eq!(
            check_report(&client, &server.url(), guid),
            Err(DownloadPostError::NotSent("identity"))
        );
        assert_eq!(
            post_report(&client, &server.url(), guid, &report()),
            Err(DownloadPostError::NotSent("identity"))
        );
    }
    assert!(server.requests().is_empty(), "nothing was sent");
}

#[test]
fn a_refused_check_and_a_failed_post_are_told_apart_and_made_once() {
    let refused = FakeServer::start_handler(|_| Route::status(422));
    let client = client_for(&refused);
    assert_eq!(
        check_report(&client, &refused.url(), GUID),
        Err(DownloadPostError::Http(HttpError::Status(422)))
    );
    assert_eq!(
        post_report(&client, &refused.url(), GUID, &report()),
        Err(DownloadPostError::Http(HttpError::Status(422)))
    );
    assert_eq!(refused.requests().len(), 2, "one request each, no retry of the post");

    let broken = FakeServer::start_handler(|_| Route::status(500));
    let client = client_for(&broken);
    assert_eq!(
        post_report(&client, &broken.url(), GUID, &report()),
        Err(DownloadPostError::Http(HttpError::Status(500)))
    );
    assert_eq!(broken.requests().len(), 1, "a write is never tried again");
}

#[test]
fn the_report_debug_text_leaves_out_the_email_and_the_notes() {
    let text = format!("{:?}", report());

    assert!(!text.contains("someone@example.com"), "{text}");
    assert!(!text.contains("It is not theirs."), "{text}");
    assert!(text.contains("AbCdEfGhIjKlMnOpQrStUvWxY"), "{text}");
}

/// A per-process scratch folder for the files an upload test sends; removed when it drops.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sucrose-http-posts-{}-{}-{name}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).expect("a scratch folder");
        Self(dir)
    }

    /// A file of `bytes` bytes: a repeating pattern first, then zeros.
    fn file(&self, name: &str, bytes: u64) -> PathBuf {
        let path = self.0.join(name);
        let pattern: Vec<u8> = (0..bytes.min(4096)).map(|n| (n % 251) as u8).collect();
        fs::write(&path, pattern).expect("a scratch file");
        if bytes > 4096 {
            let file = fs::OpenOptions::new().write(true).open(&path).expect("reopen");
            file.set_len(bytes).expect("its length");
        }
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The daily limit of the server (`SucroseUploadConst.MaxUploadThemeCount`).
const DAILY_UPLOADS: u32 = 3;

/// The uploads the fake server has accepted, by identity (one test day).
type Counts = Arc<Mutex<HashMap<String, u32>>>;

/// `%XX` sequences of a path segment, as ASP.NET decodes them.
fn decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && let Some(hex) = segment.get(at + 1..at + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What the server's controller answers to `GET /v8/Optional/Upload/Theme/Check/<guid>` and `POST /v8/Optional/Upload/Theme/<guid>/<category>/<appVersion>`
/// (`UploadOptionalController.cs`): 422 for the zero GUID, an invalid User-Agent and an identity that has uploaded 3 themes today; for the
/// post also 422 for a missing or empty file, one of more than 100 MiB, an extension other than `.zip`, a category of 0 or more than 100 characters
/// and an appVersion of 0 or more than 15; else 200 (and the upload is counted).
fn upload_rules(counts: Counts) -> impl Fn(&Recorded) -> Route + Send + Sync + 'static {
    move |request: &Recorded| {
        const BASE: &str = "/v8/Optional/Upload/Theme/";
        let Some(rest) = request.path.strip_prefix(BASE) else {
            return Route::status(404);
        };
        let agent_ok = request
            .headers
            .get("user-agent")
            .is_some_and(|agent| is_valid_user_agent(agent));
        let identity_ok = |guid: &str| {
            let done = counts.lock().expect("counts").get(guid).copied().unwrap_or(0);
            guid != ZERO_GUID && agent_ok && done < DAILY_UPLOADS
        };
        let refused = Route::status(422);
        if let Some(guid) = rest.strip_prefix("Check/") {
            return if request.method == "GET" && identity_ok(guid) {
                Route::ok("{\"Success\":true}")
            } else if request.method == "GET" {
                refused
            } else {
                Route::status(405)
            };
        }
        if request.method != "POST" {
            return Route::status(405);
        }
        let segments: Vec<&str> = rest.split('/').collect();
        let [guid, category, app_version] = segments.as_slice() else {
            return Route::status(404);
        };
        if !identity_ok(guid) {
            return refused;
        }
        let Some(part) = request.file_part() else {
            return refused;
        };
        let extension = Path::new(&part.file_name)
            .extension()
            .map(|extension| format!(".{}", extension.to_string_lossy().to_ascii_lowercase()));
        let length = part.bytes.len() as u64;
        let (category, app_version) = (decode(category), decode(app_version));
        let bad = part.name != "file"
            || length == 0
            || length > 100 * 1024 * 1024
            || extension.as_deref() != Some(".zip")
            || category.is_empty()
            || category.encode_utf16().count() > 100
            || app_version.is_empty()
            || app_version.encode_utf16().count() > 15;
        if bad {
            return refused;
        }
        *counts.lock().expect("counts").entry((*guid).to_owned()).or_insert(0) += 1;
        Route::ok("{\"Success\":true}")
    }
}

fn upload_server() -> (FakeServer, Counts) {
    let counts: Counts = Arc::default();
    (FakeServer::start_handler(upload_rules(Arc::clone(&counts))), counts)
}

fn ignore_progress() -> impl FnMut(u64, Option<u64>) {
    |_, _| {}
}

#[test]
fn upload_check_then_post_follow_the_controller_rules() {
    let (server, _) = upload_server();
    let client = client_for(&server);
    let scratch = Scratch::new("rules");
    let theme = scratch.file("Rain.zip", 3000);
    let cancel = AtomicBool::new(false);

    assert_eq!(check_upload(&client, &server.url(), GUID), Ok(200));
    let status = post_upload(
        &client,
        &server.url(),
        GUID,
        "Line Art",
        "26.11.22.1",
        "Rain.zip",
        &theme,
        &cancel,
        &mut ignore_progress(),
    )
    .expect("the server accepts it");
    assert_eq!(status, 200);

    let requests = server.requests();
    assert_eq!(requests.len(), 2, "one check and one post, no retry");
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, format!("/v8/Optional/Upload/Theme/Check/{GUID}"));
    let post = &requests[1];
    assert_eq!(post.method, "POST");
    assert_eq!(
        post.path,
        format!("/v8/Optional/Upload/Theme/{GUID}/Line%20Art/26.11.22.1"),
        "the category is percent-encoded in the path"
    );
    assert!(is_valid_user_agent(&post.headers["user-agent"]));
    assert_eq!(
        post.headers["content-length"].parse::<usize>().ok(),
        Some(post.body.len()),
        "the Content-Length is the length of the body"
    );
    assert!(!post.headers.contains_key("transfer-encoding"), "no chunked body");
    let part = post.file_part().expect("a multipart body with one file");
    assert_eq!(part.name, "file");
    assert_eq!(part.file_name, "Rain.zip");
    assert_eq!(part.content_type, "application/zip");
    assert_eq!(
        part.bytes,
        fs::read(&theme).expect("the file"),
        "the file arrives whole"
    );
    let boundary = post.headers["content-type"]
        .strip_prefix("multipart/form-data; boundary=")
        .expect("a boundary");
    assert!(boundary.len() >= 24 && boundary.is_ascii(), "{boundary}");

    // The zero GUID and a bad identity are never sent.
    for guid in [ZERO_GUID, "../../x"] {
        assert_eq!(
            check_upload(&client, &server.url(), guid),
            Err(DownloadPostError::NotSent("identity"))
        );
        assert_eq!(
            post_upload(
                &client,
                &server.url(),
                guid,
                "Anime",
                "1.0",
                "a.zip",
                &theme,
                &cancel,
                &mut ignore_progress()
            ),
            Err(DownloadPostError::NotSent("identity"))
        );
    }
    assert_eq!(server.requests().len(), 2, "nothing more was sent");
}

#[test]
fn upload_refuses_what_the_server_refuses() {
    let (server, counts) = upload_server();
    let client = client_for(&server);
    let scratch = Scratch::new("refusals");
    let cancel = AtomicBool::new(false);
    // Every post is made by an identity of its own, so the daily limit of three does not end the run.
    let next_identity = std::cell::Cell::new(0_u32);
    let post_by_hand = |segments: &str, name: &str, path: &Path| {
        next_identity.set(next_identity.get() + 1);
        let guid = format!("00000000-0000-0000-0000-{:012}", next_identity.get());
        client
            .post_file(
                &server.at(&format!("/v8/Optional/Upload/Theme/{guid}/{segments}")),
                "file",
                name,
                "application/zip",
                path,
                1024,
                &cancel,
                &mut ignore_progress(),
            )
            .map(|(status, _)| status)
    };
    let good = scratch.file("good.zip", 1000);

    assert_eq!(post_by_hand("Anime/1.0", "good.zip", &good), Ok(200));
    assert_eq!(
        post_by_hand("Anime/1.0", "good.ZIP", &good),
        Ok(200),
        "the extension is compared in lower case"
    );
    assert_eq!(
        post_by_hand("Anime/1.0", "good.rar", &good),
        Err(HttpError::Status(422)),
        "an extension other than .zip"
    );
    assert_eq!(
        post_by_hand("Anime/1.0", "good", &good),
        Err(HttpError::Status(422)),
        "no extension"
    );
    let empty = scratch.file("empty.zip", 0);
    assert_eq!(
        post_by_hand("Anime/1.0", "empty.zip", &empty),
        Err(HttpError::Status(422)),
        "an empty file"
    );
    assert_eq!(
        post_by_hand(&format!("{}/1.0", "c".repeat(101)), "good.zip", &good),
        Err(HttpError::Status(422)),
        "a category of 101 characters"
    );
    assert_eq!(
        post_by_hand(&format!("{}/1.0", "c".repeat(100)), "good.zip", &good),
        Ok(200)
    );
    assert_eq!(
        post_by_hand(&format!("Anime/{}", "1".repeat(16)), "good.zip", &good),
        Err(HttpError::Status(422)),
        "an appVersion of 16 characters"
    );
    assert_eq!(
        post_by_hand(&format!("Anime/{}", "1".repeat(15)), "good.zip", &good),
        Ok(200)
    );
    let too_big = scratch.file("big.zip", 100 * 1024 * 1024 + 1);
    assert_eq!(
        post_by_hand("Anime/1.0", "big.zip", &too_big),
        Err(HttpError::Status(422)),
        "more than 100 MiB"
    );
    assert_eq!(
        counts.lock().expect("counts").values().sum::<u32>(),
        4,
        "the refused posts were not counted"
    );

    // What the server checks of the identity is tried on a request by hand: the client never sends a bad User-Agent.
    let rules = upload_rules(Arc::default());
    let mut headers = HashMap::new();
    headers.insert("user-agent".to_owned(), "curl/8.0".to_owned());
    let by_hand = Recorded {
        method: "GET".to_owned(),
        path: format!("/v8/Optional/Upload/Theme/Check/{GUID}"),
        headers,
        body: Vec::new(),
    };
    assert_eq!(rules(&by_hand).status, 422, "a bad User-Agent");
    let zero = Recorded {
        path: format!("/v8/Optional/Upload/Theme/Check/{ZERO_GUID}"),
        ..by_hand
    };
    assert_eq!(rules(&zero).status, 422, "the zero GUID");

    // The client's own limits are the ones of the server, with the 90 MiB of the legacy limit instead of 100.
    assert_eq!(UPLOAD_MAX_BYTES, 90 * 1024 * 1024);
    let over = scratch.file("over.zip", UPLOAD_MAX_BYTES + 1);
    for (category, version, file, field) in [
        ("", "1.0", &good, "category"),
        ("a/b", "1.0", &good, "category"),
        ("Anime", "", &good, "appVersion"),
        ("Anime", "1234567890123456", &good, "appVersion"),
        ("Anime", "1.0", &empty, "file"),
        ("Anime", "1.0", &over, "file"),
    ] {
        assert_eq!(
            post_upload(
                &client,
                &server.url(),
                GUID,
                category,
                version,
                "a.zip",
                file,
                &cancel,
                &mut ignore_progress()
            ),
            Err(DownloadPostError::NotSent(field)),
            "{category} {version}"
        );
    }
    assert_eq!(
        post_upload(
            &client,
            &server.url(),
            GUID,
            "Anime",
            "1.0",
            "a.zip",
            &scratch.0.join("missing.zip"),
            &cancel,
            &mut ignore_progress()
        ),
        Err(DownloadPostError::NotSent("file"))
    );
}

/// The fixture has no time limit of its own: an upload whose connection stalls gets its answer once its bytes arrive. The fixture once
/// closed the connection after 5 s without a byte, and the client read a reset instead of the status (seen on a macOS runner).
#[test]
fn an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer() {
    const STALL: Duration = Duration::from_millis(5_500);
    let (server, counts) = upload_server();
    let client = client_for(&server);
    let scratch = Scratch::new("stall");
    let theme = scratch.file("Rain.zip", 3000);
    let mut stalls = 0;

    let status = post_upload(
        &client,
        &server.url(),
        GUID,
        "Anime",
        "26.11.22.1",
        "Rain.zip",
        &theme,
        &AtomicBool::new(false),
        // Called once for a file of one read, before its bytes are sent: the server has the head and waits for the body.
        &mut |_, _| {
            stalls += 1;
            thread::sleep(STALL);
        },
    );

    assert_eq!(status, Ok(200));
    assert_eq!(stalls, 1, "one stall, longer than the old limit");
    assert_eq!(server.requests().len(), 1, "one request, no retry");
    assert_eq!(counts.lock().expect("counts").get(GUID), Some(&1));
}

#[test]
fn upload_daily_limit_answers_422_after_three() {
    let (server, counts) = upload_server();
    let client = client_for(&server);
    let scratch = Scratch::new("limit");
    let theme = scratch.file("Rain.zip", 500);
    let cancel = AtomicBool::new(false);
    let upload = |guid: &str| {
        post_upload(
            &client,
            &server.url(),
            guid,
            "Anime",
            "26.11.22.1",
            "Rain.zip",
            &theme,
            &cancel,
            &mut ignore_progress(),
        )
    };

    for _ in 0..DAILY_UPLOADS {
        assert_eq!(check_upload(&client, &server.url(), GUID), Ok(200));
        assert_eq!(upload(GUID), Ok(200));
    }

    assert_eq!(
        check_upload(&client, &server.url(), GUID),
        Err(DownloadPostError::Http(HttpError::Status(422))),
        "the fourth check of the day is refused"
    );
    assert_eq!(upload(GUID), Err(DownloadPostError::Http(HttpError::Status(422))));
    assert_eq!(counts.lock().expect("counts").get(GUID).copied(), Some(3));
    let other = "11111111-2222-3333-4444-555555555555";
    assert_eq!(
        check_upload(&client, &server.url(), other),
        Ok(200),
        "another identity has its own count"
    );
}

#[test]
fn post_file_streams_with_progress_and_stops_on_cancel() {
    let (server, _) = upload_server();
    let client = client_for(&server);
    let scratch = Scratch::new("progress");
    let size = 6 * 1024 * 1024;
    let theme = scratch.file("Big.zip", size);
    let url = server.at(&format!("/v8/Optional/Upload/Theme/{GUID}/Anime/1.0"));

    let cancel = AtomicBool::new(false);
    let mut seen: Vec<(u64, Option<u64>)> = Vec::new();
    let started = Instant::now();
    let (status, _) = client
        .post_file(
            &url,
            "file",
            "Big.zip",
            "application/zip",
            &theme,
            1024,
            &cancel,
            &mut |sent, total| seen.push((sent, total)),
        )
        .expect("the upload works");
    let elapsed = started.elapsed();
    assert_eq!(status, 200);
    assert!(seen.len() >= 2, "a first and a last call: {seen:?}");
    assert!(
        seen.windows(2).all(|pair| pair[0].0 <= pair[1].0),
        "the bytes only grow"
    );
    assert!(seen.iter().all(|(sent, total)| *total == Some(size) && *sent <= size));
    assert_eq!(seen.last(), Some(&(size, Some(size))), "the last call is the end");
    assert!(seen[0].0 > 0, "the first call comes with the first bytes");
    let most = 2 + elapsed.as_millis() / 250;
    assert!(
        seen.len() as u128 <= most + 1,
        "at most four calls a second: {} in {elapsed:?}",
        seen.len()
    );

    // A stop between two chunks ends the upload: the server never sees a whole body, and the answer says so.
    let cancel = AtomicBool::new(false);
    let result = client.post_file(
        &url,
        "file",
        "Big.zip",
        "application/zip",
        &theme,
        1024,
        &cancel,
        &mut |_, _| cancel.store(true, Ordering::SeqCst),
    );
    assert_eq!(result, Err(HttpError::Cancelled));
    // A stop that is set before the request sends nothing at all.
    let before = server.requests().len();
    assert_eq!(
        client.post_file(
            &url,
            "file",
            "Big.zip",
            "application/zip",
            &theme,
            1024,
            &AtomicBool::new(true),
            &mut ignore_progress()
        ),
        Err(HttpError::Cancelled)
    );
    assert_eq!(server.requests().len(), before, "no request was made");
    // The address policy is the one of every request.
    assert_eq!(
        Client::new(None)
            .post_file(
                "http://example.com/x",
                "file",
                "a.zip",
                "application/zip",
                &theme,
                1024,
                &AtomicBool::new(false),
                &mut ignore_progress()
            )
            .map_err(|error| error.kind()),
        Err(ErrorKind::Insecure)
    );
}

#[test]
fn post_file_part_names_a_non_ascii_title_with_filename_star() {
    let (server, _) = upload_server();
    let client = client_for(&server);
    let scratch = Scratch::new("names");
    let theme = scratch.file("a.zip", 100);
    let url = server.at(&format!("/v8/Optional/Upload/Theme/{GUID}/Anime/1.0"));
    let cancel = AtomicBool::new(false);
    let send = |name: &str| {
        client
            .post_file(
                &url,
                "file",
                name,
                "application/zip",
                &theme,
                1024,
                &cancel,
                &mut ignore_progress(),
            )
            .expect("accepted");
        server.requests().last().expect("a request").clone()
    };

    let plain = send("Rain at Night.zip");
    let part = plain.file_part().expect("a part");
    assert_eq!(part.file_name, "Rain at Night.zip");
    assert!(
        !part.disposition.contains("filename*"),
        "an ASCII name has no filename*: {}",
        part.disposition
    );

    // Quotes, backslashes and line breaks are removed, so the title cannot end the parameter or the header.
    let hostile = send("Ya\u{11f}mur \"q\"\\z\r\nX-Evil: 1.zip");
    let part = hostile.file_part().expect("a part still parses");
    assert_eq!(part.file_name, "Ya_mur qzX-Evil: 1.zip");
    assert!(
        part.disposition
            .ends_with("filename*=utf-8''Ya%C4%9Fmur%20qzX-Evil%3A%201.zip"),
        "{}",
        part.disposition
    );
    let text = String::from_utf8_lossy(&hostile.body).into_owned();
    assert_eq!(text.matches("Content-Disposition").count(), 1);
    assert!(!text.contains("\r\nX-Evil"), "no injected header line");
}

/// A report as the service writes it, serialised the way the module posts it.
fn crash_report() -> CrashReport {
    CrashReport {
        id: "9d1f8c8e-7a38-4f43-9e55-0c1a3f6b2d10".to_owned(),
        sid: GUID.to_owned(),
        app_id: AppKind::Service.app_id().to_owned(),
        is_server: false,
        app_name: AppKind::Service.app_name().to_owned(),
        user_name: PLACEHOLDER.to_owned(),
        app_version: "26.11.22.1".to_owned(),
        exception: exception_object("it broke", "src/a.rs:1:2", "0: a\n1: b"),
        culture_code: "EN".to_owned(),
        culture_name: "en-US".to_owned(),
        device_model: "Model A".to_owned(),
        is_workstation: true,
        app_framework: "Rust".to_owned(),
        culture_display: "English".to_owned(),
        app_architecture: "x64".to_owned(),
        operating_system: "Windows11".to_owned(),
        manufacturer_brand: "Maker A".to_owned(),
        process_architecture: "X64".to_owned(),
        operating_system_build: "10.0.26100".to_owned(),
        processor_architecture: "AMD64".to_owned(),
        operating_system_architecture: "X64".to_owned(),
    }
}

#[test]
fn exception_post_reaches_the_fake_server_with_the_installation_id() {
    let server = FakeServer::start_handler(fake_server::exception_rules);
    let client = client_for(&server);
    let report = crash_report();
    assert_eq!(report.validate(), Ok(()));
    let bytes = serde_json::to_vec(&report).expect("json");

    let status = post_exception(&client, &server.url(), GUID, &bytes).expect("the server accepts it");

    assert_eq!(status, 200);
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "one post, no retry");
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, format!("/v8/Exception/Throw/{GUID}"));
    assert!(is_valid_user_agent(&request.headers["user-agent"]));
    let value: Value = serde_json::from_slice(&request.body).expect("json");
    assert_eq!(value["AppName"], "Sucrose.Service");
    assert_eq!(value["UserName"], "-");
    assert_eq!(value["Sid"], GUID);
    assert_eq!(value["AppFramework"], "Rust");
    assert_eq!(value["Exception"]["Message"], "it broke");

    // Nothing leaves for the zero identity, a text that is not a GUID or an empty report.
    assert_eq!(
        post_exception(&client, &server.url(), ZERO_GUID, &bytes),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        post_exception(&client, &server.url(), "../../x", &bytes),
        Err(DownloadPostError::NotSent("identity"))
    );
    assert_eq!(
        post_exception(&client, &server.url(), GUID, b""),
        Err(DownloadPostError::NotSent("payload"))
    );
    assert_eq!(server.requests().len(), 1, "nothing else was sent");
}

#[test]
fn the_fake_server_refuses_an_exception_post_like_the_controller() {
    let server = FakeServer::start_handler(fake_server::exception_rules);
    let client = client_for(&server);
    let url = |guid: &str| server.at(&format!("/v8/Exception/Throw/{guid}"));
    let good = serde_json::to_value(crash_report()).expect("json");
    let send = |guid: &str, value: &Value| client.post_json_with_status(&url(guid), value.to_string().as_bytes(), 1024);
    let with = |name: &str, replacement: Value| {
        let mut value = good.clone();
        value[name] = replacement;
        value
    };

    assert_eq!(send(GUID, &good).expect("ok").0, 200);
    let refused: Vec<(&str, Value)> = vec![
        ("empty AppName", with("AppName", Value::from(""))),
        ("long AppName", with("AppName", Value::from("a".repeat(101)))),
        ("long AppVersion", with("AppVersion", Value::from("1".repeat(16)))),
        ("long CultureCode", with("CultureCode", Value::from("EEN"))),
        ("null Exception", with("Exception", Value::Null)),
        ("string Exception", with("Exception", Value::from("text"))),
        ("bad Id", with("Id", Value::from("x"))),
        ("number IsServer", with("IsServer", Value::from(1))),
        (
            "huge Exception",
            with("Exception", serde_json::json!({ "Message": "m".repeat(50_000) })),
        ),
    ];
    for (what, value) in &refused {
        assert_eq!(send(GUID, value).expect_err(what), HttpError::Status(422), "{what}");
    }
    let mut missing = good.clone();
    missing.as_object_mut().expect("an object").remove("DeviceModel");
    assert_eq!(send(GUID, &missing).expect_err("missing"), HttpError::Status(422));
    assert_eq!(send(ZERO_GUID, &good).expect_err("zero guid"), HttpError::Status(422));
    assert_eq!(
        client
            .post_json_with_status(&url(GUID), b"not json", 1024)
            .expect_err("not json"),
        HttpError::Status(422)
    );
}

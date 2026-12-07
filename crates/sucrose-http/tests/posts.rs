//! The writes of the shared client and the Soferity Download and Search posts against the fixture server (D-03: no write of any
//! test reaches the real server). The fixture applies the rules of the v8 `DownloadTelemetryController` (`rules` below) and of
//! the `SearchTelemetryController` (`search_rules`), so a post that passes here is one the server accepts.

#[path = "support/fake_server.rs"]
mod fake_server;

use std::{
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::Duration,
};

use fake_server::{FakeServer, Recorded, Route};
use serde_json::Value;
use sucrose_http::{
    Client, ErrorKind, HttpError, is_valid_user_agent,
    soferity::{
        DownloadPostError, DownloadTelemetry, ReportPayload, SearchTelemetry, ZERO_GUID, check_report, identity_guid,
        post_download, post_report, post_search,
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

#[test]
fn identity_guid_equals_the_dotnet_guid_of_the_md5_of_the_text() {
    // python3 -I -c 'import hashlib,uuid; print(uuid.UUID(bytes_le=hashlib.md5(b"a-b-c").digest()))'
    assert_eq!(identity_guid("a", "b", "c"), GUID);
    // python3 -I -c 'import hashlib,uuid; print(uuid.UUID(bytes_le=hashlib.md5("\u00fc-\u00e9-S".encode()).digest()))'
    assert_eq!(
        identity_guid("\u{fc}", "\u{e9}", "S"),
        "d4b26119-41fe-0343-20d5-b82a6388aaea",
        "the text is hashed as UTF-8"
    );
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

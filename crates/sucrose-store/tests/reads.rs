//! The store reads against a fixture server (D-03): the index and Pattern with their TTL, the stages, the legacy cache
//! layout and the per-card folders. Nothing here reaches the real server.

#[path = "../../sucrose-http/tests/support/fake_server.rs"]
mod fake_server;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use fake_server::{FakeServer, Route};
use sucrose_http::Client;
use sucrose_store::{
    CacheLayout, IndexKind, Stage, WallpaperEntry, classify, fetch_card, fetch_index, fetch_preview, parse_index,
    read_index,
};

/// The trimmed live Pattern list: Abstract, Ambience and Animals with three wallpapers each, and Tavern with three adult ones.
const PATTERN: &[u8] = include_bytes!("fixtures/Pattern.json");

/// A small Store.json, so a test can tell which of the two lists is shown.
const STORE: &str = r#"{
  "Categories": {
    "Abstract": {
      "Wallpapers": {
        "Plain": { "Live": "preview.gif", "Cover": "thumbnail.jpg", "Source": "src/Abstract" }
      }
    }
  }
}"#;

/// A scratch cache folder of its own, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "store-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the scratch folder can be created");
        Self(dir)
    }

    fn layout(&self) -> CacheLayout {
        CacheLayout::new(&self.0)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Sets the modified time of a file or a folder.
fn set_modified(path: &Path, time: SystemTime) {
    let mut options = fs::OpenOptions::new();
    options.write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_BACKUP_SEMANTICS opens a folder.
        options.custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    {
        if path.is_dir() {
            options.write(false).read(true);
        }
    }
    options
        .open(path)
        .expect("the path can be opened")
        .set_modified(time)
        .expect("the modified time can be set");
}

fn modified(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .expect("the modified time can be read")
}

fn hours_ago(hours: u64) -> SystemTime {
    SystemTime::now() - Duration::from_secs(hours * 3600)
}

fn index_routes() -> Vec<(&'static str, Route)> {
    vec![
        ("/Store/src/Store.json", Route::ok(STORE)),
        ("/v8/Kernel/Pattern", Route::ok(PATTERN)),
    ]
}

fn first_wallpaper() -> (String, WallpaperEntry) {
    let index = parse_index(PATTERN).expect("the fixture is an index");
    let category = &index.categories[0];
    (category.key.clone(), category.wallpapers[0].clone())
}

fn requested(server: &FakeServer) -> Vec<String> {
    server.requests().into_iter().map(|request| request.path).collect()
}

#[test]
fn the_fixture_is_read_in_file_order_with_the_legacy_fields() {
    let index = parse_index(PATTERN).expect("the fixture is an index");
    let keys: Vec<&str> = index.categories.iter().map(|category| category.key.as_str()).collect();
    assert_eq!(keys, ["Abstract", "Ambience", "Animals", "Tavern"]);
    assert!(index.categories.iter().all(|category| category.wallpapers.len() == 3));
    assert!(index.categories[3].wallpapers.iter().all(|wallpaper| wallpaper.adult));
    let first = &index.categories[0].wallpapers[0];
    assert_eq!(first.key, "Firewatch Tower-1");
    assert_eq!(first.size, 35_270_093);
    assert_eq!(first.live, "preview.gif");
    assert_eq!(first.cover, "thumbnail.jpg");
    assert_eq!(first.source, "src/Abstract");
    assert_eq!(first.pattern.as_deref(), Some("firewatch tower live wallpaper"));
}

#[test]
fn size_and_adult_are_optional_and_the_other_fields_are_required() {
    let index = parse_index(STORE.as_bytes()).expect("a wallpaper may leave Size, Adult and Pattern out");
    let plain = &index.categories[0].wallpapers[0];
    assert_eq!((plain.size, plain.adult, plain.pattern.as_deref()), (0, false, None));

    assert!(parse_index(b"{}").is_err(), "Categories is required");
    assert!(parse_index(b"not json").is_err());
    assert!(parse_index(b"").is_err());
    for missing in ["Live", "Cover", "Source"] {
        let mut fields = vec![("Live", "a.gif"), ("Cover", "a.jpg"), ("Source", "src/A")];
        fields.retain(|(name, _)| *name != missing);
        let body: Vec<String> = fields
            .iter()
            .map(|(name, value)| format!("\"{name}\": \"{value}\""))
            .collect();
        let text = format!(
            "{{\"Categories\": {{\"A\": {{\"Wallpapers\": {{\"K\": {{{}}}}}}}}}}}",
            body.join(", ")
        );
        assert!(parse_index(text.as_bytes()).is_err(), "{missing} is required");
    }
    let empty = parse_index(br#"{"Categories": {"A": {}}}"#).expect("a category may have no Wallpapers");
    assert!(empty.categories[0].wallpapers.is_empty());
}

#[test]
fn a_fresh_index_is_read_without_a_request() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    fs::create_dir_all(layout.store_dir()).expect("the store folder");
    fs::write(layout.index_file(IndexKind::Store), STORE).expect("store");
    fs::write(layout.index_file(IndexKind::Pattern), PATTERN).expect("pattern");
    let before = (
        modified(&layout.index_file(IndexKind::Store)),
        modified(&layout.index_file(IndexKind::Pattern)),
    );
    let server = FakeServer::start(index_routes());
    let client = Client::for_test(&server.url());

    let outcome = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());

    assert_eq!(
        (outcome.stage, outcome.shown, outcome.fetched),
        (Stage::Full, Some(IndexKind::Pattern), false)
    );
    assert!(server.requests().is_empty(), "{:?}", requested(&server));
    assert_eq!(
        fs::read(layout.index_file(IndexKind::Pattern)).expect("pattern"),
        PATTERN
    );
    assert_eq!(modified(&layout.index_file(IndexKind::Store)), before.0);
    assert_eq!(modified(&layout.index_file(IndexKind::Pattern)), before.1);
    // The second refresh within the TTL changes nothing either.
    let again = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());
    assert!(!again.fetched);
    assert!(server.requests().is_empty());
    assert_eq!(modified(&layout.index_file(IndexKind::Store)), before.0);
}

#[test]
fn a_missing_index_is_fetched_once_and_then_served_from_the_cache() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let server = FakeServer::start(index_routes());
    let client = Client::for_test(&server.url());

    let first = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());

    assert_eq!(
        (first.stage, first.shown, first.fetched),
        (Stage::Full, Some(IndexKind::Pattern), true)
    );
    assert_eq!(requested(&server), ["/Store/src/Store.json", "/v8/Kernel/Pattern"]);
    // The cache holds the server's bytes under the legacy names.
    assert_eq!(
        fs::read(layout.index_file(IndexKind::Store)).expect("store"),
        STORE.as_bytes()
    );
    assert_eq!(
        fs::read(layout.index_file(IndexKind::Pattern)).expect("pattern"),
        PATTERN
    );
    assert_eq!(
        layout
            .index_file(IndexKind::Store)
            .file_name()
            .and_then(|name| name.to_str()),
        Some("Store.json")
    );
    let stamp = modified(&layout.index_file(IndexKind::Pattern));

    let second = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());

    assert!(!second.fetched);
    assert_eq!(server.requests().len(), 2, "no further request");
    assert_eq!(modified(&layout.index_file(IndexKind::Pattern)), stamp);
    assert!(!layout.store_dir().join("Store.json.part").exists());
}

#[test]
fn a_stale_or_unparsable_index_is_fetched_again() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    fs::create_dir_all(layout.store_dir()).expect("the store folder");
    fs::write(layout.index_file(IndexKind::Store), "old").expect("store");
    fs::write(layout.index_file(IndexKind::Pattern), "{ not an index").expect("pattern");
    // Store.json is valid but older than the TTL; Pattern.json is young but unparsable.
    fs::write(layout.index_file(IndexKind::Store), STORE).expect("store");
    set_modified(&layout.index_file(IndexKind::Store), hours_ago(4));
    let server = FakeServer::start(index_routes());
    let client = Client::for_test(&server.url());

    let outcome = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());

    assert_eq!(
        (outcome.stage, outcome.shown, outcome.fetched),
        (Stage::Full, Some(IndexKind::Pattern), true)
    );
    assert_eq!(requested(&server), ["/Store/src/Store.json", "/v8/Kernel/Pattern"]);
    assert_eq!(
        fs::read(layout.index_file(IndexKind::Pattern)).expect("pattern"),
        PATTERN
    );
    assert!(modified(&layout.index_file(IndexKind::Store)) > hours_ago(1));
    // A longer TTL would have kept the four-hour-old Store.json.
    let again = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());
    assert!(!again.fetched);
}

#[test]
fn a_fresh_cache_is_broken_when_the_host_does_not_resolve() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    fs::create_dir_all(layout.store_dir()).expect("the store folder");
    fs::write(layout.index_file(IndexKind::Store), STORE).expect("store");
    fs::write(layout.index_file(IndexKind::Pattern), PATTERN).expect("pattern");
    let server = FakeServer::start(index_routes());
    let client = Client::for_test(&server.url());

    let outcome = fetch_index(
        &client,
        "https://store.sucrose-test.invalid",
        &layout,
        3,
        SystemTime::now(),
    );

    assert_eq!(
        (outcome.stage, outcome.shown, outcome.fetched),
        (Stage::Broken, None, false)
    );
    assert!(server.requests().is_empty());
    assert_eq!(
        fs::read(layout.index_file(IndexKind::Pattern)).expect("pattern"),
        PATTERN,
        "the cache is left alone"
    );
}

#[test]
fn an_unreachable_host_is_broken() {
    let scratch = Scratch::new();
    // A port nobody listens on: the listener is closed before the request.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let origin = format!("http://{}", listener.local_addr().expect("the address"));
    drop(listener);
    let client = Client::for_test(&origin);

    let outcome = fetch_index(&client, &origin, &scratch.layout(), 3, SystemTime::now());

    assert_eq!(
        (outcome.stage, outcome.shown, outcome.fetched),
        (Stage::Broken, None, true)
    );
    assert!(!scratch.layout().index_file(IndexKind::Store).exists());
}

#[test]
fn an_error_status_is_unknown_and_the_class_follows_the_http_error() {
    let scratch = Scratch::new();
    let server = FakeServer::start(vec![("/Store/src/Store.json", Route::status(500))]);
    let client = Client::for_test(&server.url());

    let outcome = fetch_index(&client, &server.url(), &scratch.layout(), 3, SystemTime::now());

    assert_eq!(
        (outcome.stage, outcome.shown, outcome.fetched),
        (Stage::Unknown, None, true)
    );
    assert_eq!(classify(&sucrose_http::HttpError::Status(404)), Stage::Unknown);
    assert_eq!(
        classify(&sucrose_http::HttpError::Unreachable(String::new())),
        Stage::Broken
    );
    assert_eq!(classify(&sucrose_http::HttpError::Tls(String::new())), Stage::Unknown);
}

#[test]
fn a_failed_download_leaves_no_partial_index() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    // Store.json is cut short: the connection ends before the declared length.
    let server = FakeServer::start(vec![(
        "/Store/src/Store.json",
        Route::truncated(&STORE.as_bytes()[..40], STORE.len()),
    )]);
    let client = Client::for_test(&server.url());

    let outcome = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());

    assert_eq!((outcome.stage, outcome.shown), (Stage::Unknown, None));
    assert!(!layout.index_file(IndexKind::Store).exists());
    assert!(!layout.store_dir().join("Store.json.part").exists());
    assert!(!layout.index_file(IndexKind::Pattern).exists());
}

#[test]
fn a_pattern_that_fails_falls_back_to_the_store_list_and_leaves_no_partial_file() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    for pattern in [
        Route::truncated(&PATTERN[..100], PATTERN.len()),
        Route::ok("this is not an index"),
        Route::status(502),
    ] {
        let server = FakeServer::start(vec![
            ("/Store/src/Store.json", Route::ok(STORE)),
            ("/v8/Kernel/Pattern", pattern),
        ]);
        let client = Client::for_test(&server.url());

        let outcome = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());

        assert_eq!((outcome.stage, outcome.shown), (Stage::Full, Some(IndexKind::Store)));
        assert!(!layout.index_file(IndexKind::Pattern).exists());
        assert!(!layout.store_dir().join("Pattern.json.part").exists());
        fs::remove_file(layout.index_file(IndexKind::Store)).expect("the next round starts empty");
    }
}

#[test]
fn a_store_list_that_is_not_an_index_is_unknown_and_deleted() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let server = FakeServer::start(vec![("/Store/src/Store.json", Route::ok("<html>maintenance</html>"))]);
    let client = Client::for_test(&server.url());

    let outcome = fetch_index(&client, &server.url(), &layout, 3, SystemTime::now());

    assert_eq!(
        (outcome.stage, outcome.shown, outcome.fetched),
        (Stage::Unknown, None, true)
    );
    assert!(!layout.index_file(IndexKind::Store).exists());
    assert!(read_index(&layout.index_file(IndexKind::Store)).is_err());
}

/// Writes a card folder the way the C# app does: the server's bytes under the legacy names.
fn write_card(layout: &CacheLayout, category: &str, wallpaper: &WallpaperEntry) -> PathBuf {
    let dir = layout.card_dir(category, &wallpaper.key).expect("a plain card");
    fs::create_dir_all(&dir).expect("the card folder");
    fs::write(dir.join("SucroseInfo.json"), b"{\"AppVersion\":\"1.0.0.0\"}").expect("info");
    fs::write(dir.join(&wallpaper.cover), b"cover-bytes").expect("cover");
    dir
}

fn card_routes() -> Vec<(&'static str, Route)> {
    vec![
        (
            "/Store/src/Abstract/Firewatch%20Tower-1/SucroseInfo.json",
            Route::ok(b"{\"AppVersion\":\"1.0.0.0\"}".to_vec()),
        ),
        (
            "/Store/src/Abstract/Firewatch%20Tower-1/thumbnail.jpg",
            Route::ok(b"cover-bytes".to_vec()),
        ),
    ]
}

#[test]
fn a_card_is_fetched_with_spaces_as_percent_twenty_and_then_read_from_its_folder() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let (category, wallpaper) = first_wallpaper();
    let server = FakeServer::start(card_routes());
    let client = Client::for_test(&server.url());

    let first = fetch_card(
        &client,
        &server.url(),
        &layout,
        &category,
        &wallpaper,
        3,
        SystemTime::now(),
    );

    assert_eq!(first.map(|outcome| outcome.fetched), Ok(true));
    assert_eq!(
        requested(&server),
        [
            "/Store/src/Abstract/Firewatch%20Tower-1/SucroseInfo.json",
            "/Store/src/Abstract/Firewatch%20Tower-1/thumbnail.jpg"
        ]
    );
    let dir = layout.card_dir(&category, &wallpaper.key).expect("a plain card");
    assert_eq!(
        fs::read(dir.join("SucroseInfo.json")).expect("info"),
        b"{\"AppVersion\":\"1.0.0.0\"}"
    );
    assert_eq!(fs::read(dir.join("thumbnail.jpg")).expect("cover"), b"cover-bytes");
    assert!(dir.ends_with(Path::new("Store").join("Abstract").join("Firewatch Tower-1")));

    let second = fetch_card(
        &client,
        &server.url(),
        &layout,
        &category,
        &wallpaper,
        3,
        SystemTime::now(),
    );

    assert_eq!(second.map(|outcome| outcome.fetched), Ok(false));
    assert_eq!(server.requests().len(), 2, "the second read makes no request");
}

#[test]
fn a_fresh_card_is_read_without_a_request() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let (category, wallpaper) = first_wallpaper();
    let dir = write_card(&layout, &category, &wallpaper);
    let stamps = (
        modified(&dir),
        modified(&dir.join("SucroseInfo.json")),
        modified(&dir.join("thumbnail.jpg")),
    );
    let server = FakeServer::start(card_routes());
    let client = Client::for_test(&server.url());

    let outcome = fetch_card(
        &client,
        &server.url(),
        &layout,
        &category,
        &wallpaper,
        3,
        SystemTime::now(),
    );

    assert_eq!(outcome.map(|outcome| outcome.fetched), Ok(false));
    assert!(server.requests().is_empty());
    assert_eq!(
        (
            modified(&dir),
            modified(&dir.join("SucroseInfo.json")),
            modified(&dir.join("thumbnail.jpg"))
        ),
        stamps
    );
}

#[test]
fn an_old_card_folder_or_one_with_a_missing_file_is_fetched_again() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let (category, wallpaper) = first_wallpaper();
    let server = FakeServer::start(card_routes());
    let client = Client::for_test(&server.url());

    // The folder's own modified time decides, not its files' (legacy).
    let dir = write_card(&layout, &category, &wallpaper);
    fs::write(dir.join("thumbnail.jpg"), b"old").expect("old cover");
    set_modified(&dir, hours_ago(4));
    let old = fetch_card(
        &client,
        &server.url(),
        &layout,
        &category,
        &wallpaper,
        3,
        SystemTime::now(),
    );
    assert_eq!(old.map(|outcome| outcome.fetched), Ok(true));
    assert_eq!(fs::read(dir.join("thumbnail.jpg")).expect("cover"), b"cover-bytes");
    assert_eq!(server.requests().len(), 2);

    // One file missing: both are fetched again.
    fs::remove_file(dir.join("SucroseInfo.json")).expect("remove");
    let missing = fetch_card(
        &client,
        &server.url(),
        &layout,
        &category,
        &wallpaper,
        3,
        SystemTime::now(),
    );
    assert_eq!(missing.map(|outcome| outcome.fetched), Ok(true));
    assert_eq!(server.requests().len(), 4);
    assert!(dir.join("SucroseInfo.json").is_file());
}

#[test]
fn a_card_that_cannot_be_fetched_leaves_neither_file() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let (category, wallpaper) = first_wallpaper();
    // The info arrives, the cover is missing on the server.
    let server = FakeServer::start(vec![card_routes().remove(0)]);
    let client = Client::for_test(&server.url());

    let outcome = fetch_card(
        &client,
        &server.url(),
        &layout,
        &category,
        &wallpaper,
        3,
        SystemTime::now(),
    );

    assert_eq!(outcome.map(|outcome| outcome.fetched), Err(Stage::Unknown));
    let dir = layout.card_dir(&category, &wallpaper.key).expect("a plain card");
    assert!(!dir.join("SucroseInfo.json").exists());
    assert!(!dir.join("thumbnail.jpg").exists());
}

#[test]
fn names_that_could_leave_the_cache_are_refused_before_any_request() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let (category, wallpaper) = first_wallpaper();
    let server = FakeServer::start(card_routes());
    let client = Client::for_test(&server.url());
    let now = SystemTime::now();
    let with = |change: &dyn Fn(&mut WallpaperEntry)| {
        let mut entry = wallpaper.clone();
        change(&mut entry);
        entry
    };

    for cover in ["", ".", "..", "../x.jpg", "a/b.jpg", "a\\b.jpg", "c:x.jpg"] {
        let entry = with(&|entry| entry.cover = cover.to_owned());
        assert_eq!(
            fetch_card(&client, &server.url(), &layout, &category, &entry, 3, now),
            Err(Stage::Unknown),
            "cover {cover:?}"
        );
    }
    for source in ["", "src/../../x", "..", "src\\Abstract"] {
        let entry = with(&|entry| entry.source = source.to_owned());
        assert_eq!(
            fetch_card(&client, &server.url(), &layout, &category, &entry, 3, now),
            Err(Stage::Unknown),
            "source {source:?}"
        );
    }
    for key in ["", "..", "a/../b", "?"] {
        let entry = with(&|entry| entry.key = key.to_owned());
        assert_eq!(
            fetch_card(&client, &server.url(), &layout, &category, &entry, 3, now),
            Err(Stage::Unknown),
            "key {key:?}"
        );
    }
    for category in ["", "..", "a/b", "..\\x"] {
        assert_eq!(
            fetch_card(&client, &server.url(), &layout, category, &wallpaper, 3, now),
            Err(Stage::Unknown),
            "category {category:?}"
        );
    }
    assert!(server.requests().is_empty(), "{:?}", requested(&server));
    assert!(!layout.store_dir().exists() || fs::read_dir(layout.store_dir()).expect("store").next().is_none());
}

#[test]
fn a_csharp_written_cache_is_used_as_it_is() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    // What the C# app leaves: the server's bytes under the legacy names, young modified times.
    fs::create_dir_all(layout.store_dir()).expect("the store folder");
    fs::write(layout.index_file(IndexKind::Store), STORE).expect("store");
    fs::write(layout.index_file(IndexKind::Pattern), PATTERN).expect("pattern");
    let (category, wallpaper) = first_wallpaper();
    let dir = write_card(&layout, &category, &wallpaper);
    let server = FakeServer::start(index_routes());
    let client = Client::for_test(&server.url());
    let now = SystemTime::now();
    let stamps = (
        modified(&layout.index_file(IndexKind::Store)),
        modified(&layout.index_file(IndexKind::Pattern)),
        modified(&dir),
    );

    let index = fetch_index(&client, &server.url(), &layout, 3, now);
    let card = fetch_card(&client, &server.url(), &layout, &category, &wallpaper, 3, now);

    assert_eq!((index.stage, index.fetched), (Stage::Full, false));
    assert_eq!(card.map(|outcome| outcome.fetched), Ok(false));
    assert!(server.requests().is_empty());
    assert_eq!(
        fs::read(layout.index_file(IndexKind::Store)).expect("store"),
        STORE.as_bytes()
    );
    assert_eq!(
        fs::read(layout.index_file(IndexKind::Pattern)).expect("pattern"),
        PATTERN
    );
    assert_eq!(fs::read(dir.join("thumbnail.jpg")).expect("cover"), b"cover-bytes");
    assert_eq!(
        (
            modified(&layout.index_file(IndexKind::Store)),
            modified(&layout.index_file(IndexKind::Pattern)),
            modified(&dir)
        ),
        stamps
    );
    // The index the cache holds reads as the fixture does.
    assert_eq!(
        read_index(&layout.index_file(IndexKind::Pattern)).expect("index"),
        parse_index(PATTERN).expect("fixture")
    );
}

#[test]
fn a_preview_is_kept_while_fresh_and_refused_when_unsafe() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let (category, wallpaper) = first_wallpaper();
    let preview_path = "/Store/src/Abstract/Firewatch%20Tower-1/preview.gif";
    let server = FakeServer::start(vec![(preview_path, Route::ok(b"GIF89a-bytes".to_vec()))]);
    let client = Client::for_test(&server.url());
    let now = SystemTime::now();

    let file = fetch_preview(&client, &server.url(), &layout, &category, &wallpaper, 3, now).expect("fetched");

    assert_eq!(requested(&server), [preview_path]);
    assert_eq!(
        file,
        layout
            .temporary_dir()
            .join("Preview-Abstract-Firewatch Tower-1-preview.gif")
    );
    assert_eq!(fs::read(&file).expect("the preview"), b"GIF89a-bytes");

    // Younger than the hours: used as it is, no request.
    let again = fetch_preview(&client, &server.url(), &layout, &category, &wallpaper, 3, now).expect("kept");
    assert_eq!(again, file);
    assert_eq!(server.requests().len(), 1, "a fresh preview makes no request");

    // Older than the hours: fetched again.
    set_modified(&file, hours_ago(5));
    fetch_preview(&client, &server.url(), &layout, &category, &wallpaper, 3, now).expect("fetched again");
    assert_eq!(server.requests().len(), 2);

    // Names that could leave the cache or the server folder are refused before any request.
    let with = |change: &dyn Fn(&mut WallpaperEntry)| {
        let mut entry = wallpaper.clone();
        change(&mut entry);
        entry
    };
    for live in ["", "..", "../x.gif", "a/b.gif", "a\\b.gif", "c:x.gif"] {
        let entry = with(&|entry| entry.live = live.to_owned());
        assert_eq!(
            fetch_preview(&client, &server.url(), &layout, &category, &entry, 3, now),
            Err(Stage::Unknown),
            "live {live:?}"
        );
    }
    for source in ["", "src/../../x", "src\\Abstract"] {
        let entry = with(&|entry| entry.source = source.to_owned());
        assert_eq!(
            fetch_preview(&client, &server.url(), &layout, &category, &entry, 3, now),
            Err(Stage::Unknown),
            "source {source:?}"
        );
    }
    for category in ["", "..", "a/b"] {
        assert_eq!(
            fetch_preview(&client, &server.url(), &layout, category, &wallpaper, 3, now),
            Err(Stage::Unknown),
            "category {category:?}"
        );
    }
    assert_eq!(server.requests().len(), 2, "none of those reached the server");
}

#[test]
fn a_preview_over_the_cap_or_that_fails_leaves_no_file() {
    let scratch = Scratch::new();
    let layout = scratch.layout();
    let (category, wallpaper) = first_wallpaper();
    let preview_path = "/Store/src/Abstract/Firewatch%20Tower-1/preview.gif";
    let now = SystemTime::now();

    // The server declares more than 64 MiB: refused before the body is read.
    let server = FakeServer::start(vec![(
        preview_path,
        Route::truncated(b"x".to_vec(), (sucrose_store::PREVIEW_CAP + 1) as usize),
    )]);
    let client = Client::for_test(&server.url());
    assert!(fetch_preview(&client, &server.url(), &layout, &category, &wallpaper, 3, now).is_err());
    let leftovers = fs::read_dir(layout.temporary_dir())
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(leftovers, 0, "no preview and no part file is left");

    // An error status is Unknown and leaves nothing either.
    let server = FakeServer::start(vec![(preview_path, Route::status(404))]);
    let client = Client::for_test(&server.url());
    assert_eq!(
        fetch_preview(&client, &server.url(), &layout, &category, &wallpaper, 3, now),
        Err(Stage::Unknown)
    );
    assert_eq!(
        fs::read_dir(layout.temporary_dir())
            .map(|entries| entries.count())
            .unwrap_or(0),
        0
    );
}

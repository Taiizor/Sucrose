//! The store install against a fixture server (D-03): the listing walk, the checks before anything is written, the exact
//! size of every file and the progress. Nothing here reaches the real server.

#[path = "../../sucrose-http/tests/support/fake_server.rs"]
mod fake_server;

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use fake_server::{FakeServer, Route};
use sucrose_http::Client;
use sucrose_store::install::{InstallError, MAX_DEPTH, MAX_FILES, download_theme};

const SOURCE: &str = "src/Cat";

/// A scratch folder of its own, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "install-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the scratch folder can be created");
        Self(dir)
    }

    fn theme(&self) -> PathBuf {
        self.0.join("theme")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// One file of the fixture theme: its path below the theme folder, its body and the size the listing gives.
struct Item {
    relative: String,
    body: Vec<u8>,
    listed: u64,
}

fn item(relative: &str, body: &[u8]) -> Item {
    Item {
        relative: relative.to_owned(),
        body: body.to_vec(),
        listed: body.len() as u64,
    }
}

/// The key as it is written in a path of the server.
fn encoded(key: &str) -> String {
    key.replace(' ', "%20")
}

/// A server that lists the theme `key` with the files given (a folder is listed again) and serves their bodies. `tweak` may
/// change each entry's JSON (name, path, download_url, type, size) before it is served.
fn theme_server(key: &str, items: Vec<Item>, tweak: impl Fn(&mut serde_json::Value)) -> FakeServer {
    let key = key.to_owned();
    FakeServer::start_with(move |origin| {
        let mut routes: Vec<(String, Route)> = Vec::new();
        let mut folders: Vec<String> = vec![String::new()];
        for item in &items {
            let parts: Vec<&str> = item.relative.split('/').collect();
            for depth in 1..parts.len() {
                let folder = parts[..depth].join("/");
                if !folders.contains(&folder) {
                    folders.push(folder);
                }
            }
            routes.push((
                format!(
                    "/Store/{SOURCE}/{}/{}",
                    encoded(&key),
                    item.relative.replace(' ', "%20")
                ),
                Route::ok(item.body.clone()),
            ));
        }
        for folder in &folders {
            let mut entries: Vec<serde_json::Value> = Vec::new();
            let prefix = if folder.is_empty() {
                String::new()
            } else {
                format!("{folder}/")
            };
            let mut seen_folders: Vec<String> = Vec::new();
            for item in &items {
                let Some(rest) = item.relative.strip_prefix(&prefix) else {
                    continue;
                };
                let path = format!("Store/{SOURCE}/{key}/{}", item.relative);
                if let Some((first, _)) = rest.split_once('/') {
                    if !seen_folders.contains(&first.to_owned()) {
                        seen_folders.push(first.to_owned());
                        entries.push(serde_json::json!({
                            "name": first,
                            "path": format!("Store/{SOURCE}/{key}/{prefix}{first}"),
                            "sha": "x", "size": 0, "type": "dir",
                        }));
                    }
                } else {
                    entries.push(serde_json::json!({
                        "name": rest,
                        "path": path,
                        "sha": "x",
                        "size": item.listed,
                        "download_url": format!("{origin}/{path}"),
                        "type": "file",
                    }));
                }
            }
            for entry in &mut entries {
                tweak(entry);
            }
            let url = if folder.is_empty() {
                format!("/v8/Kernel/File/Store/{SOURCE}/{}", encoded(&key))
            } else {
                format!(
                    "/v8/Kernel/File/Store/{SOURCE}/{}/{}",
                    encoded(&key),
                    folder.replace(' ', "%20")
                )
            };
            routes.push((url, Route::ok(serde_json::Value::Array(entries).to_string())));
        }
        routes
    })
}

fn listing_requests(server: &FakeServer) -> usize {
    server
        .requests()
        .iter()
        .filter(|request| request.path.starts_with("/v8/Kernel/File/"))
        .count()
}

fn file_requests(server: &FakeServer) -> usize {
    server
        .requests()
        .iter()
        .filter(|request| request.path.starts_with("/Store/"))
        .count()
}

fn run(server: &FakeServer, key: &str, dir: &std::path::Path, size: u64) -> (Result<u64, InstallError>, Vec<u8>) {
    let client = Client::for_test(&server.url());
    let mut percents = Vec::new();
    let result = download_theme(&client, &server.url(), SOURCE, key, dir, size, &mut |value| {
        percents.push(value)
    });
    (result, percents)
}

fn tree(dir: &std::path::Path) -> Vec<String> {
    let mut names = Vec::new();
    fn walk(dir: &std::path::Path, prefix: &str, names: &mut Vec<String>) {
        for entry in fs::read_dir(dir).expect("the folder reads") {
            let entry = entry.expect("entry");
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type().expect("type").is_dir() {
                walk(&entry.path(), &format!("{name}/"), names);
            } else {
                names.push(name);
            }
        }
    }
    walk(dir, "", &mut names);
    names.sort();
    names
}

#[test]
fn install_downloads_every_file_into_nested_folders_with_the_listed_bytes() {
    let scratch = Scratch::new();
    let server = theme_server(
        "My Key",
        vec![
            item("SucroseInfo.json", b"{\"a\":1}"),
            item("a b.txt", b"hello"),
            item("sub/deep/x.bin", &[1, 2, 3, 4]),
            item("sub/y.txt", b"y"),
            item("empty.txt", b""),
        ],
        |_| {},
    );

    let (result, percents) = run(&server, "My Key", &scratch.theme(), 0);

    assert_eq!(result.expect("the download works"), 7 + 5 + 4 + 1);
    assert_eq!(
        tree(&scratch.theme()),
        [
            "SucroseInfo.json",
            "a b.txt",
            "empty.txt",
            "sub/deep/x.bin",
            "sub/y.txt"
        ]
    );
    assert_eq!(fs::read(scratch.theme().join("a b.txt")).expect("reads"), b"hello");
    assert_eq!(
        fs::read(scratch.theme().join("sub/deep/x.bin")).expect("reads"),
        [1, 2, 3, 4]
    );
    assert_eq!(percents.first(), Some(&0));
    assert!(percents.windows(2).all(|pair| pair[0] <= pair[1]), "{percents:?}");
    assert!(percents.iter().all(|percent| *percent <= 99), "{percents:?}");
    assert!(
        server.requests().iter().all(|request| request.method == "GET"),
        "only reads"
    );
    // The whole listing (three folders) is read and checked before the first file is requested.
    let paths: Vec<String> = server.requests().into_iter().map(|request| request.path).collect();
    assert_eq!(listing_requests(&server), 3);
    let first_file = paths
        .iter()
        .position(|path| path.starts_with("/Store/"))
        .expect("a file is requested");
    assert!(
        paths[..first_file]
            .iter()
            .all(|path| path.starts_with("/v8/Kernel/File/")),
        "{paths:?}"
    );
    assert!(
        paths.contains(&format!("/v8/Kernel/File/Store/{SOURCE}/My%20Key")),
        "{paths:?}"
    );
    assert!(
        paths.contains(&format!("/Store/{SOURCE}/My%20Key/a%20b.txt")),
        "{paths:?}"
    );
}

#[test]
fn install_progress_is_in_bytes_when_the_size_is_known_and_per_file_when_it_is_not() {
    let scratch = Scratch::new();
    let server = theme_server("K", vec![item("a", &[0; 100]), item("b", &[0; 100])], |_| {});

    let (result, percents) = run(&server, "K", &scratch.theme(), 400);
    result.expect("the download works");
    assert!(
        percents.contains(&25) && percents.contains(&50),
        "bytes of 400: {percents:?}"
    );
    assert_eq!(percents.last(), Some(&50));

    let other = Scratch::new();
    let (result, percents) = run(&server, "K", &other.theme(), 0);
    result.expect("the download works");
    assert!(percents.contains(&50), "per file: {percents:?}");
    assert_eq!(percents.last(), Some(&99));
}

fn refused(result: Result<u64, InstallError>) {
    match result {
        Err(InstallError::Refused(_)) => {}
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn install_refuses_an_unsafe_entry_before_anything_is_written_or_downloaded() {
    for (what, tweak) in [
        (
            "a name with a separator",
            Box::new(|entry: &mut serde_json::Value| entry["name"] = "a/b".into())
                as Box<dyn Fn(&mut serde_json::Value)>,
        ),
        ("a name of dots", Box::new(|entry| entry["name"] = "..".into())),
        ("an empty name", Box::new(|entry| entry["name"] = "".into())),
        (
            "a path that climbs",
            Box::new(|entry| entry["path"] = format!("Store/{SOURCE}/K/../../x").into()),
        ),
        (
            "a path of another theme",
            Box::new(|entry| {
                entry["path"] = format!("Store/{SOURCE}/Other/{}", entry["name"].as_str().unwrap_or_default()).into()
            }),
        ),
        (
            "an address on another host",
            Box::new(|entry| entry["download_url"] = "http://127.0.0.2:9/x".into()),
        ),
        ("an empty address", Box::new(|entry| entry["download_url"] = "".into())),
    ] {
        let scratch = Scratch::new();
        // The unsafe entry is the second of the root listing; the first is fine.
        let server = theme_server("K", vec![item("a.txt", b"aaa"), item("b.txt", b"bbb")], |entry| {
            if entry["name"] == "b.txt" {
                tweak(entry);
            }
        });

        let (result, percents) = run(&server, "K", &scratch.theme(), 0);

        refused(result);
        assert!(percents.is_empty(), "{what}: no progress");
        assert!(!scratch.theme().exists(), "{what}: nothing was written");
        assert_eq!(file_requests(&server), 0, "{what}: no file was requested");
    }
}

#[test]
fn install_refuses_a_file_one_byte_longer_or_shorter_than_listed() {
    for (body, listed) in [(&b"abcdef"[..], 5), (&b"abcd"[..], 5)] {
        let scratch = Scratch::new();
        let server = theme_server(
            "K",
            vec![Item {
                relative: "a.bin".to_owned(),
                body: body.to_vec(),
                listed,
            }],
            |_| {},
        );

        let (result, _) = run(&server, "K", &scratch.theme(), 0);

        refused(result);
    }
}

#[test]
fn install_a_listing_that_fails_is_an_http_error_and_writes_nothing() {
    let scratch = Scratch::new();
    let server = FakeServer::start(vec![]);
    let (result, _) = run(&server, "K", &scratch.theme(), 0);
    match result {
        Err(InstallError::Http(error)) => assert_eq!(error.kind(), sucrose_http::ErrorKind::Status(404)),
        other => panic!("expected an http error, got {other:?}"),
    }
    assert!(!scratch.theme().exists());

    let server = FakeServer::start(vec![(
        &format!("/v8/Kernel/File/Store/{SOURCE}/K"),
        Route::ok("not a listing"),
    )]);
    refused(run(&server, "K", &scratch.theme(), 0).0);
    assert!(!scratch.theme().exists());
}

#[test]
fn install_a_file_that_fails_is_an_http_error() {
    let scratch = Scratch::new();
    let server = FakeServer::start_with(|origin| {
        let path = format!("Store/{SOURCE}/K/a.txt");
        vec![(
            format!("/v8/Kernel/File/Store/{SOURCE}/K"),
            Route::ok(
                serde_json::json!([{ "name": "a.txt", "path": path, "size": 3, "type": "file",
                    "download_url": format!("{origin}/{path}") }])
                .to_string(),
            ),
        )]
    });
    let (result, _) = run(&server, "K", &scratch.theme(), 0);
    match result {
        Err(InstallError::Http(error)) => assert_eq!(error.kind(), sucrose_http::ErrorKind::Status(404)),
        other => panic!("expected an http error, got {other:?}"),
    }
}

#[test]
fn install_an_unreachable_host_is_unreachable() {
    let scratch = Scratch::new();
    // Nothing listens on port 1 of the loopback address.
    let base = "http://127.0.0.1:1";
    let client = Client::for_test(base);
    let error = download_theme(&client, base, SOURCE, "K", &scratch.theme(), 0, &mut |_| {}).expect_err("no host");
    assert!(error.is_unreachable(), "{error:?}");
    assert!(!scratch.theme().exists());
}

#[test]
fn install_a_theme_name_that_could_climb_is_refused_before_any_request() {
    let scratch = Scratch::new();
    let server = FakeServer::start(vec![]);
    let client = Client::for_test(&server.url());
    for (source, key) in [
        ("src/../x", "K"),
        (SOURCE, ".."),
        (SOURCE, ""),
        (SOURCE, "a?b"),
        (SOURCE, "a#b"),
        ("", "K"),
    ] {
        let result = download_theme(&client, &server.url(), source, key, &scratch.theme(), 0, &mut |_| {});
        refused(result);
    }
    assert!(server.requests().is_empty(), "no request was made");
    assert!(!scratch.theme().exists());
}

#[test]
fn install_an_empty_theme_too_many_files_or_too_deep_a_tree_is_refused() {
    let scratch = Scratch::new();
    let server = theme_server("K", vec![], |_| {});
    refused(run(&server, "K", &scratch.theme(), 0).0);

    let many: Vec<Item> = (0..=MAX_FILES).map(|number| item(&format!("f{number}"), b"")).collect();
    let server = theme_server("K", many, |_| {});
    refused(run(&server, "K", &scratch.theme(), 0).0);
    assert_eq!(file_requests(&server), 0);

    let deep = ["d"; MAX_DEPTH + 1].join("/");
    let server = theme_server("K", vec![item(&format!("{deep}/x"), b"x")], |_| {});
    refused(run(&server, "K", &scratch.theme(), 0).0);
    assert_eq!(file_requests(&server), 0);

    let allowed = ["d"; MAX_DEPTH].join("/");
    let server = theme_server("K", vec![item(&format!("{allowed}/x"), b"x")], |_| {});
    run(&server, "K", &scratch.theme(), 0)
        .0
        .expect("the deepest allowed tree downloads");
}

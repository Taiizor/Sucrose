//! The store reads of the service against the real Soferity server (STOR-01, STOR-02, FMT-05).
//!
//! Every test here is ignored and reads only (D-03): GETs of the index, the Pattern list and per-card files. They write
//! only under the scratch data folder of their own service, never the maintainer's %APPDATA%\Sucrose, and run with
//! `General.TelemetryData` off. Run one with `cargo test -p sucrose --test store -- --ignored <name>`.

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use common::{
    Need, PortalClient, TestService, needs, process_alive, service_log, service_runs, wait_for_service_log,
    wait_until_gone,
};
use serde_json::json;
use sucrose_core::{
    library::check_theme,
    store_marker::{MarkerState, read_marker},
    theme::{WallpaperType, read_info},
    version::app_version,
};
use sucrose_ipc::portal::{
    PortalEvent, PortalRequest, StoreCardRef, StoreIndexSource, StoreIndexView, StoreInstallView, StoreStageView,
};
use sucrose_store::{CacheLayout, IndexKind, StoreIndex, parse_index};

/// How long a live read may take.
const LIVE_WAIT: Duration = Duration::from_secs(60);

/// How long a live install may take (the smallest theme is a few dozen kilobytes; the rest is a slow network).
const INSTALL_WAIT: Duration = Duration::from_secs(5 * 60);

/// A service on a scratch data folder with telemetry off and the store TTL of `hours`.
fn service(name: &str, hours: u8, filter: Option<&str>) -> TestService {
    let overrides = json!({ "General": { "TelemetryData": false }, "Portal": { "StoreDuration": hours } });
    match filter {
        Some(filter) => TestService::start_logging(name, &overrides, filter),
        None => TestService::start(name, &overrides),
    }
}

/// Reads events until one is accepted by `pick`, up to [`LIVE_WAIT`].
fn wait_for<T>(portal: &PortalClient, what: &str, pick: impl FnMut(&PortalEvent) -> Option<T>) -> T {
    wait_for_within(portal, what, LIVE_WAIT, pick)
}

/// [`wait_for`] with the time it may take.
fn wait_for_within<T>(
    portal: &PortalClient,
    what: &str,
    limit: Duration,
    mut pick: impl FnMut(&PortalEvent) -> Option<T>,
) -> T {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if let Some(event) = portal.next_event_any()
            && let Some(found) = pick(&event)
        {
            return found;
        }
    }
    panic!("no {what} within {limit:?}");
}

fn wait_for_index(portal: &PortalClient) -> StoreIndexView {
    wait_for(portal, "StoreIndex", |event| match event {
        PortalEvent::StoreIndex(view) => Some(*view),
        _ => None,
    })
}

fn wait_for_cards(portal: &PortalClient, count: usize) -> Vec<(StoreCardRef, bool)> {
    let mut found = Vec::new();
    wait_for(portal, "StoreCard answers", |event| {
        if let PortalEvent::StoreCard { card, ready } = event {
            found.push((card.clone(), *ready));
        }
        (found.len() >= count).then_some(())
    });
    found
}

fn modified(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .expect("the modified time can be read")
}

fn shown_file(layout: &CacheLayout, view: &StoreIndexView) -> PathBuf {
    let kind = match view.source {
        Some(StoreIndexSource::Pattern) => IndexKind::Pattern,
        _ => IndexKind::Store,
    };
    layout.index_file(kind)
}

fn read_shown(layout: &CacheLayout, view: &StoreIndexView) -> StoreIndex {
    let bytes = fs::read(shown_file(layout, view)).expect("the shown index file exists");
    parse_index(&bytes).expect("the shown index file parses")
}

/// The first `count` wallpapers that are not adult, of the first category that has that many.
fn first_cards(index: &StoreIndex, count: usize) -> Vec<StoreCardRef> {
    for category in &index.categories {
        let cards: Vec<StoreCardRef> = category
            .wallpapers
            .iter()
            .filter(|wallpaper| !wallpaper.adult)
            .take(count)
            .map(|wallpaper| StoreCardRef {
                category: category.key.clone(),
                key: wallpaper.key.clone(),
            })
            .collect();
        if cards.len() == count {
            return cards;
        }
    }
    panic!("no category has {count} wallpapers that are not adult");
}

#[test]
#[ignore = "reads the real store server"]
fn live_store_refresh_fills_the_legacy_cache() {
    if !service_runs("live_store_refresh_fills_the_legacy_cache") {
        return;
    }
    let service = service("store-live-refresh", 3, None);
    let layout = CacheLayout::new(&service.dir.join("Cache"));
    let (mut portal, _) = PortalClient::hello(&service, None);

    portal.request(&PortalRequest::StoreRefresh);
    let view = wait_for_index(&portal);

    assert_eq!(view.stage, StoreStageView::Full, "{view:?}");
    assert_eq!(view.source, Some(StoreIndexSource::Pattern));
    for kind in [IndexKind::Store, IndexKind::Pattern] {
        let file = layout.index_file(kind);
        let index = parse_index(&fs::read(&file).expect("the cache file exists")).expect("the cache file parses");
        assert!(!index.categories.is_empty(), "{file:?}");
    }
    let stamps = (
        modified(&layout.index_file(IndexKind::Store)),
        modified(&layout.index_file(IndexKind::Pattern)),
    );

    portal.request(&PortalRequest::StoreRefresh);
    let again = wait_for_index(&portal);

    assert_eq!(again.stage, StoreStageView::Full);
    assert_eq!(
        (
            modified(&layout.index_file(IndexKind::Store)),
            modified(&layout.index_file(IndexKind::Pattern))
        ),
        stamps,
        "the second refresh within the TTL leaves both files alone"
    );
    let log = service_log(&service);
    assert!(log.contains("store index"), "{log}");
    assert!(
        log.contains("fetched=false"),
        "the second refresh made no request: {log}"
    );
}

#[test]
#[ignore = "reads the real store server"]
fn live_store_cards_fill_the_per_card_cache() {
    if !service_runs("live_store_cards_fill_the_per_card_cache") {
        return;
    }
    let service = service("store-live-cards", 3, None);
    let layout = CacheLayout::new(&service.dir.join("Cache"));
    let (mut portal, _) = PortalClient::hello(&service, None);
    portal.request(&PortalRequest::StoreRefresh);
    let view = wait_for_index(&portal);
    assert_eq!(view.stage, StoreStageView::Full, "{view:?}");
    let cards = first_cards(&read_shown(&layout, &view), 3);

    portal.request(&PortalRequest::StoreCards { cards: cards.clone() });
    let answers = wait_for_cards(&portal, 3);

    assert_eq!(answers.len(), 3);
    assert!(answers.iter().all(|(_, ready)| *ready), "{answers:?}");
    let index = read_shown(&layout, &view);
    let mut stamps = Vec::new();
    for card in &cards {
        let dir = layout.card_dir(&card.category, &card.key).expect("a plain card");
        let cover = index
            .categories
            .iter()
            .find(|category| category.key == card.category)
            .and_then(|category| category.wallpapers.iter().find(|wallpaper| wallpaper.key == card.key))
            .map(|wallpaper| wallpaper.cover.clone())
            .expect("the card is in the index");
        assert!(dir.join("SucroseInfo.json").is_file(), "{dir:?}");
        assert!(dir.join(&cover).is_file(), "{dir:?}");
        stamps.push((modified(&dir.join("SucroseInfo.json")), modified(&dir.join(&cover))));
    }

    portal.request(&PortalRequest::StoreCards { cards: cards.clone() });
    let again = wait_for_cards(&portal, 3);

    assert!(again.iter().all(|(_, ready)| *ready));
    for (card, (info, cover_stamp)) in cards.iter().zip(&stamps) {
        let dir = layout.card_dir(&card.category, &card.key).expect("a plain card");
        let cover = fs::read_dir(&dir)
            .expect("the card folder")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .find(|name| name != "SucroseInfo.json")
            .expect("the cover");
        assert_eq!(
            modified(&dir.join("SucroseInfo.json")),
            *info,
            "repeating the request leaves the files alone"
        );
        assert_eq!(modified(&dir.join(cover)), *cover_stamp);
    }
}

/// Copies `from` into `to` with the modified time of every file and folder kept (folders last, so adding their files
/// does not change them).
fn copy_keeping_times(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("the target folder can be created");
    for entry in fs::read_dir(from)
        .expect("the seed folder can be read")
        .filter_map(Result::ok)
    {
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            copy_keeping_times(&source, &target);
        } else {
            fs::copy(&source, &target).expect("a seed file can be copied");
            set_modified(&target, modified(&source));
        }
    }
    set_modified(to, modified(from));
}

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

/// What a folder holds, as (relative path, bytes) of every file, sorted.
fn files_of(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(dir)
            .expect("the folder can be read")
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                let relative = path.strip_prefix(root).expect("inside the root").to_path_buf();
                found.push((relative, fs::read(&path).expect("a file can be read")));
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

#[test]
#[ignore = "needs target/csharp-store-seed (05-33 fills it with a read-only copy of a C# Cache/Store); reads the real store server for the host check"]
#[allow(clippy::print_stderr)]
fn live_store_reads_a_csharp_written_cache() {
    if !service_runs("live_store_reads_a_csharp_written_cache") {
        return;
    }
    let seed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/csharp-store-seed");
    if !seed.is_dir() {
        eprintln!("csharp-store-seed: skipped, no {} folder", seed.display());
        return;
    }
    // The longest TTL, so a seed copied a day ago is still young.
    let service = TestService::start_logging(
        "store-live-seed",
        &json!({ "General": { "TelemetryData": false }, "Portal": { "StoreDuration": 24 } }),
        "info,sucrose=debug",
    );
    let layout = CacheLayout::new(&service.dir.join("Cache"));
    copy_keeping_times(&seed, layout.store_dir());
    let seeded = files_of(layout.store_dir());
    let (mut portal, _) = PortalClient::hello(&service, None);

    portal.request(&PortalRequest::StoreRefresh);
    let view = wait_for_index(&portal);
    assert_eq!(view.stage, StoreStageView::Full, "{view:?}");
    let index = read_shown(&layout, &view);
    // Three cards whose folders the seed holds.
    let cards: Vec<StoreCardRef> = index
        .categories
        .iter()
        .flat_map(|category| {
            category.wallpapers.iter().map(|wallpaper| StoreCardRef {
                category: category.key.clone(),
                key: wallpaper.key.clone(),
            })
        })
        .filter(|card| {
            layout
                .card_dir(&card.category, &card.key)
                .is_some_and(|dir| dir.join("SucroseInfo.json").is_file())
        })
        .take(3)
        .collect();
    assert_eq!(cards.len(), 3, "the seed holds at least three cards");
    portal.request(&PortalRequest::StoreCards { cards });
    let answers = wait_for_cards(&portal, 3);
    assert!(answers.iter().all(|(_, ready)| *ready), "{answers:?}");

    let log = wait_for_service_log(&service, "store card", 10);
    let index_line = log
        .lines()
        .find(|line| line.contains("store index"))
        .expect("the index line");
    assert!(
        index_line.contains("fetched=false"),
        "the seeded index was used as it is: {index_line}"
    );
    let card_lines: Vec<&str> = log.lines().filter(|line| line.contains("store card ")).collect();
    assert!(card_lines.len() >= 3, "{log}");
    assert!(
        card_lines.iter().all(|line| line.contains("fetched=false")),
        "every seeded card was used as it is: {card_lines:?}"
    );
    assert_eq!(
        files_of(layout.store_dir()),
        seeded,
        "no seeded file was rewritten or removed"
    );
}

#[test]
#[ignore = "reads the real store server"]
fn live_store_preview_downloads_one_gif() {
    if !service_runs("live_store_preview_downloads_one_gif") {
        return;
    }
    let service = service("store-live-preview", 3, Some("info,sucrose=debug"));
    let layout = CacheLayout::new(&service.dir.join("Cache"));
    let (mut portal, _) = PortalClient::hello(&service, None);
    portal.request(&PortalRequest::StoreRefresh);
    let view = wait_for_index(&portal);
    assert_eq!(view.stage, StoreStageView::Full, "{view:?}");
    let index = read_shown(&layout, &view);
    let card = first_cards(&index, 1).remove(0);
    let live = index
        .find(&card.category, &card.key)
        .map(|wallpaper| wallpaper.live.clone())
        .expect("the card is in the index");

    portal.request(&PortalRequest::StorePreview { card: card.clone() });
    let (answered, ready) = wait_for(&portal, "StorePreview", |event| match event {
        PortalEvent::StorePreview { card, ready } => Some((card.clone(), *ready)),
        _ => None,
    });

    assert_eq!(answered, card);
    assert!(ready, "the preview was fetched");
    let file = layout.temporary_dir().join(format!(
        "Preview-{}-{}-{live}",
        sucrose_store::sanitize_file_name(&card.category),
        sucrose_store::sanitize_file_name(&card.key)
    ));
    let bytes = fs::read(&file).expect("the preview file is in Cache/Store/Temporary");
    assert!(bytes.starts_with(b"GIF8"), "a GIF file: {} bytes", bytes.len());
    let stamp = modified(&file);

    // A second request within the TTL uses the file as it is.
    portal.request(&PortalRequest::StorePreview { card });
    let (_, again) = wait_for(&portal, "the second StorePreview", |event| match event {
        PortalEvent::StorePreview { card, ready } => Some((card.clone(), *ready)),
        _ => None,
    });
    assert!(again);
    assert_eq!(modified(&file), stamp, "a fresh preview is not fetched again");
    let log = service_log(&service);
    assert!(log.contains("store preview"), "{log}");
}

/// The names of the entries of a folder, sorted; empty when it does not exist.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
#[ignore = "reads the real store server and installs one theme into its own scratch library"]
#[allow(
    clippy::print_stderr,
    reason = "the chosen theme is part of the proof the SUMMARY quotes"
)]
fn live_store_install_of_the_smallest_theme() {
    if !service_runs("live_store_install_of_the_smallest_theme") {
        return;
    }
    // Telemetry off (no write reaches the server) and the store not started with the engine (no wallpaper is placed).
    let overrides = json!({
        "General": { "TelemetryData": false },
        "Portal": { "StoreDuration": 3 },
        "Engine": { "StoreStart": false },
    });
    let service = TestService::start("store-live-install", &overrides);
    // Machine safety: the data folder and its library are the scratch folders under the workspace's target/, never the
    // maintainer's library or %APPDATA%\Sucrose.
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let library = service.dir.join("Library");
    assert!(
        service.dir.starts_with(&scratch),
        "{:?} is not under {scratch:?}",
        service.dir
    );
    assert!(
        library.starts_with(&service.dir),
        "{library:?} is not under {:?}",
        service.dir
    );
    assert!(
        scratch.components().any(|part| part.as_os_str() == "target"),
        "{scratch:?} is not under the workspace's target/"
    );
    let layout = CacheLayout::new(&service.dir.join("Cache"));
    let (mut portal, _) = PortalClient::hello(&service, None);

    portal.request(&PortalRequest::StoreRefresh);
    let view = wait_for_index(&portal);
    assert_eq!(view.stage, StoreStageView::Full, "{view:?}");
    let index = read_shown(&layout, &view);
    let (category, wallpaper) = index
        .categories
        .iter()
        .flat_map(|category| category.wallpapers.iter().map(move |wallpaper| (category, wallpaper)))
        .filter(|(_, wallpaper)| !wallpaper.adult && wallpaper.size > 0)
        .min_by_key(|(_, wallpaper)| wallpaper.size)
        .expect("the store lists a wallpaper that is not adult and has a size");
    let card = StoreCardRef {
        category: category.key.clone(),
        key: wallpaper.key.clone(),
    };
    eprintln!(
        "live install: category={} key={} size={} bytes",
        card.category, card.key, wallpaper.size
    );
    portal.request(&PortalRequest::StoreCards {
        cards: vec![card.clone()],
    });
    let answers = wait_for_cards(&portal, 1);
    assert!(answers.iter().all(|(_, ready)| *ready), "{answers:?}");

    portal.request(&PortalRequest::StoreInstall { card: card.clone() });
    let mut percents = Vec::new();
    let end = wait_for_within(&portal, "the end of the install", INSTALL_WAIT, |event| match event {
        PortalEvent::StoreInstall { card: answered, stage } if *answered == card => match stage {
            StoreInstallView::Downloading { percent } => {
                percents.push(*percent);
                None
            }
            other => Some(other.clone()),
        },
        _ => None,
    });

    let StoreInstallView::Done { folder } = end else {
        panic!("the install did not end with Done: {end:?}\n{}", service_log(&service));
    };
    eprintln!("live install: percents seen {percents:?}, folder {folder}");
    assert!(percents.iter().all(|percent| *percent <= 99), "{percents:?}");
    assert!(percents.windows(2).all(|pair| pair[0] <= pair[1]), "{percents:?}");
    assert_eq!(folder.len(), 25);
    assert!(folder.bytes().all(|byte| byte.is_ascii_alphanumeric()), "{folder}");
    let theme = library.join(&folder);
    assert!(
        theme.starts_with(&service.dir),
        "the theme went into the scratch library"
    );
    match read_marker(&theme) {
        MarkerState::Store(marker) => {
            assert_eq!(
                (marker.category.as_str(), marker.key.as_str()),
                (card.category.as_str(), card.key.as_str())
            );
            assert_eq!(marker.source, wallpaper.source);
            eprintln!("live install: marker {marker:?}");
        }
        other => panic!("expected a store marker, got {other:?}"),
    }
    check_theme(&theme, &app_version()).expect("the installed theme passes the library's own check");
    let in_library = names_in(&library);
    assert!(in_library.contains(&folder), "{in_library:?}");
    assert!(
        in_library
            .iter()
            .all(|name| !name.to_ascii_lowercase().ends_with(".tmp")),
        "no staging folder is left: {in_library:?}"
    );
    assert!(
        !names_in(&layout.temporary_dir()).contains(&folder),
        "no download folder is left"
    );
    let log = wait_for_service_log(&service, "store install done", 10);
    let line = log
        .lines()
        .find(|line| line.contains("store install done"))
        .expect("the log has the line");
    eprintln!("live install: {line}");
    assert!(log.contains("store install started"), "{log}");
}

/// Auto Start (STOR-04, D-38) against the real store: a finished install is applied where Use would put it.
///
/// This test puts ONE renderer window on the desktop surface of the target monitor while it runs. It writes nothing
/// else to the desktop: its scratch settings turn Background Image, both slideshow keys, Stay Awake and the tray off, so
/// no OS wallpaper, slideshow, power or tray state is changed. Dropping the service ends it and, through the kill-on-close
/// job, its renderer; the test then checks that the renderer process named in the Service log is gone within 5 s, so the
/// user's own desktop picture shows again because it was never changed. Everything it writes lies in its own scratch data
/// folder under `target/` with its own `Library`; the test asserts that.
#[test]
#[ignore = "reads the real store server, installs one theme into a scratch library and plays it in one renderer window"]
#[allow(
    clippy::print_stderr,
    reason = "the chosen theme and the placed line are part of the proof the SUMMARY quotes"
)]
fn live_store_install_auto_starts_where_use_would() {
    const NAME: &str = "live_store_install_auto_starts_where_use_would";
    if !service_runs(NAME) || !needs(NAME, Need::Libmpv) {
        return;
    }
    // Machine safety: no OS picture, slideshow, power or tray state is written; one monitor plays one renderer (Per display).
    let overrides = json!({
        "General": { "TelemetryData": false, "AppVisible": false },
        "Portal": { "StoreDuration": 3 },
        "Engine": {
            "StoreStart": true,
            "BackgroundImage": false,
            "DisableSlideshow": false,
            "DisableSlideshowLive": false,
            "StayAwake": false,
            "DisplayScreenType": "PerDisplay",
            "ScreenDevice": "",
            "Gif": "XavierLive",
        },
    });
    let service = TestService::start(NAME, &overrides);
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let library = service.dir.join("Library");
    assert!(
        service.dir.starts_with(&scratch),
        "{:?} is not under {scratch:?}",
        service.dir
    );
    assert!(
        library.starts_with(&service.dir),
        "{library:?} is not under {:?}",
        service.dir
    );
    assert!(
        scratch.components().any(|part| part.as_os_str() == "target"),
        "{scratch:?} is not under the workspace's target/"
    );
    let layout = CacheLayout::new(&service.dir.join("Cache"));
    let (mut portal, _) = PortalClient::hello(&service, None);

    portal.request(&PortalRequest::StoreRefresh);
    let view = wait_for_index(&portal);
    assert_eq!(view.stage, StoreStageView::Full, "{view:?}");
    let index = read_shown(&layout, &view);
    // The smallest non-adult Video or Gif wallpaper: the type is in the card's own SucroseInfo.json, so the cards of the
    // smallest few are read first.
    let mut smallest: Vec<(StoreCardRef, u64)> = index
        .categories
        .iter()
        .flat_map(|category| {
            category
                .wallpapers
                .iter()
                .filter(|wallpaper| !wallpaper.adult && wallpaper.size > 0)
                .map(move |wallpaper| {
                    (
                        StoreCardRef {
                            category: category.key.clone(),
                            key: wallpaper.key.clone(),
                        },
                        wallpaper.size,
                    )
                })
        })
        .collect();
    smallest.sort_by_key(|(_, size)| *size);
    smallest.truncate(8);
    portal.request(&PortalRequest::StoreCards {
        cards: smallest.iter().map(|(card, _)| card.clone()).collect(),
    });
    wait_for_cards(&portal, smallest.len());
    let (card, size) = smallest
        .iter()
        .find(|(card, _)| {
            layout
                .card_dir(&card.category, &card.key)
                .and_then(|dir| read_info(&dir).ok())
                .is_some_and(|info| matches!(info.kind, WallpaperType::Video | WallpaperType::Gif))
        })
        .cloned()
        .expect("one of the smallest wallpapers is a Video or Gif theme");
    eprintln!(
        "live auto start: category={} key={} size={size} bytes",
        card.category, card.key
    );

    portal.request(&PortalRequest::StoreInstall { card: card.clone() });
    let end = wait_for_within(&portal, "the end of the install", INSTALL_WAIT, |event| match event {
        PortalEvent::StoreInstall { card: answered, stage } if *answered == card => match stage {
            StoreInstallView::Downloading { .. } => None,
            other => Some(other.clone()),
        },
        _ => None,
    });
    let StoreInstallView::Started { folder } = end else {
        panic!(
            "the install did not end with Started: {end:?}\n{}",
            service_log(&service)
        );
    };
    let theme = library.join(&folder);
    assert!(
        theme.starts_with(&service.dir),
        "the theme went into the scratch library"
    );
    assert!(theme.is_dir(), "the installed theme is in the scratch library");
    // Per display places the renderer through the Use path of the target monitor: the log names the Use and the Assign the
    // renderer got, and the stored assignment of that monitor names the new folder.
    let log = wait_for_service_log(&service, "renderer connected", 30);
    let used = log
        .lines()
        .find(|line| line.contains("theme used"))
        .unwrap_or_else(|| panic!("the Use path did not run: {log}"));
    assert!(used.contains("started=1 failed=0"), "{used}");
    let assigned = log
        .lines()
        .find(|line| line.contains("Hello answered with an Assign"))
        .unwrap_or_else(|| panic!("no renderer was assigned a monitor: {log}"));
    eprintln!("live auto start: {used}");
    eprintln!("live auto start: {assigned}");
    let settings = service.settings_file();
    assert_eq!(settings["Library"]["Selected"], folder.as_str());
    let assignments = settings["Engine"]["DisplayAssignments"]
        .as_array()
        .expect("Per display stores the target monitor's assignment");
    assert!(
        assignments.len() == 1 && assignments[0]["Theme"] == folder.as_str(),
        "{assignments:?}"
    );
    let pid: u32 = log
        .lines()
        .rev()
        .find(|line| line.contains("renderer spawned"))
        .and_then(|line| {
            let after = line.split("pid=").nth(1)?;
            after.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
        })
        .expect("the log names the renderer that was spawned");
    assert!(process_alive(pid), "the renderer {pid} runs while the service does");

    // The service ends, and its kill-on-close job ends the renderer: the desktop is as it was.
    drop(portal);
    drop(service);
    assert!(
        wait_until_gone(pid, 5.0).is_some(),
        "the renderer {pid} is still running 5 s after the service ended"
    );
    eprintln!("live auto start: renderer {pid} is gone");
}

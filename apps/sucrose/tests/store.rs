//! The store reads of the service against the real Soferity server (STOR-01, STOR-02, FMT-05).
//!
//! Every test here is ignored and reads only (D-03): GETs of the index, the Pattern list and per-card files. They write
//! only under the scratch data folder of their own service, never the maintainer's %APPDATA%\Sucrose, and run with
//! `General.TelemetryData` off. Run one with `cargo test -p sucrose --test store -- --ignored <name>`.

mod common;

use std::{
    fs,
    path::Path,
    time::{Duration, Instant, SystemTime},
};

use common::{PortalClient, TestService, service_log, service_runs};
use serde_json::json;
use sucrose_ipc::portal::{PortalEvent, PortalRequest, StoreIndexSource, StoreIndexView, StoreStageView};
use sucrose_store::{CacheLayout, IndexKind, parse_index};

/// How long a live read may take.
const LIVE_WAIT: Duration = Duration::from_secs(60);

/// A service on a scratch data folder with telemetry off and the store TTL of `hours`.
fn service(name: &str, hours: u8, filter: Option<&str>) -> TestService {
    let overrides = json!({ "General": { "TelemetryData": false }, "Portal": { "StoreDuration": hours } });
    match filter {
        Some(filter) => TestService::start_logging(name, &overrides, filter),
        None => TestService::start(name, &overrides),
    }
}

/// Reads events until one is accepted by `pick`, up to [`LIVE_WAIT`].
fn wait_for<T>(portal: &PortalClient, what: &str, mut pick: impl FnMut(&PortalEvent) -> Option<T>) -> T {
    let deadline = Instant::now() + LIVE_WAIT;
    while Instant::now() < deadline {
        if let Some(event) = portal.next_event_any()
            && let Some(found) = pick(&event)
        {
            return found;
        }
    }
    panic!("no {what} within {LIVE_WAIT:?}");
}

fn wait_for_index(portal: &PortalClient) -> StoreIndexView {
    wait_for(portal, "StoreIndex", |event| match event {
        PortalEvent::StoreIndex(view) => Some(*view),
        _ => None,
    })
}

fn modified(path: &Path) -> SystemTime {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .expect("the modified time can be read")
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

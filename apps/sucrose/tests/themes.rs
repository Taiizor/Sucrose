//! Theme operations through a running service (Round C, THEM-03, D-27): the delete of a theme from the library.
//!
//! Every test starts the real `sucrose` binary on a scratch data folder under the target directory and ends it when the test ends
//! (the service is killed when its handle drops). The recycle bin is not faked in a running service, so only the one ignored
//! live test moves anything into the real bin: a scratch theme folder it created itself, whose name says it is a Sucrose test.
//! Run it once with `cargo test -p sucrose --test themes themes_delete_live -- --ignored`.

mod common;

use std::{
    fs,
    time::{Duration, Instant},
};

use common::{
    PortalClient, TestService, service_log, service_runs, use_theme, wait_for_engine_starts_on_every_slot,
    wait_for_service_log, write_gif_theme,
};
use serde_json::json;
use sucrose_ipc::portal::{DeleteOutcome, PortalEvent, PortalRequest, UseOutcome};

/// How long the service gets to answer a delete.
const ANSWER_WAIT: Duration = Duration::from_secs(20);

/// A service on a scratch data folder with telemetry off and the built-in GIF renderer for GIF themes.
fn service(name: &str) -> TestService {
    TestService::start(
        name,
        &json!({ "General": { "TelemetryData": false }, "Engine": { "Gif": "XavierLive" } }),
    )
}

/// Sends a delete of `folder` and returns how it ended, skipping the other events.
fn delete(portal: &mut PortalClient, folder: &str) -> DeleteOutcome {
    portal.request(&PortalRequest::DeleteTheme {
        folder: folder.to_owned(),
    });
    let deadline = Instant::now() + ANSWER_WAIT;
    while Instant::now() < deadline {
        if let Some(PortalEvent::ThemeDeleted {
            folder: answered,
            outcome,
        }) = portal.next_event_any()
        {
            assert_eq!(answered, folder, "the answer names the folder it is for");
            return outcome;
        }
    }
    panic!("no ThemeDeleted for {folder:?} within {ANSWER_WAIT:?}");
}

#[test]
fn themes_delete_of_a_missing_folder_answers_missing() {
    const NAME: &str = "themes_delete_of_a_missing_folder_answers_missing";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-delete-missing");
    fs::create_dir_all(service.dir.join("Library").join("Staged.tmp")).expect("a staging folder can be created");
    write_gif_theme(&service, "kept");
    let (mut portal, _) = PortalClient::hello(&service, None);

    // A name the library does not hold: the theme worker looks and answers Missing.
    assert_eq!(
        delete(&mut portal, "NoSuchThemeFolder0123456789"),
        DeleteOutcome::Missing
    );
    let log = wait_for_service_log(&service, "theme delete refused folder=NoSuchThemeFolder0123456789", 10);
    assert!(
        log.contains("theme worker started"),
        "the first job started the worker: {log}"
    );
    // A name that is no library folder is refused by the service itself, and nothing is queued for it.
    for name in ["..", "../Library", "Staged.tmp", "a/b", "C:kept"] {
        assert_eq!(delete(&mut portal, name), DeleteOutcome::Missing, "{name:?}");
    }
    assert!(
        service.dir.join("Library").join("Staged.tmp").is_dir(),
        "a staging folder is never touched"
    );
    assert!(service.dir.join("Library").join("kept").is_dir(), "another theme stays");
    assert!(
        service_log(&service).contains("reason=\"not a library folder\""),
        "the refusal is logged with its reason: {}",
        service_log(&service)
    );
}

/// A selected and running theme is never deleted (D-27): the service answers Playing from its own runtime view, queues
/// nothing, and the folder stays. It plays a GIF on the built-in renderer from a scratch data folder.
#[test]
fn themes_delete_of_the_playing_theme_is_refused() {
    const NAME: &str = "themes_delete_of_the_playing_theme_is_refused";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-delete-playing");
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    wait_for_engine_starts_on_every_slot(&service, 1);

    assert_eq!(delete(&mut portal, "gif-anim"), DeleteOutcome::Playing);

    assert!(
        service
            .dir
            .join("Library")
            .join("gif-anim")
            .join("SucroseInfo.json")
            .is_file(),
        "the folder stays whole"
    );
    let log = service_log(&service);
    assert!(log.contains("theme delete refused folder=gif-anim"), "{log}");
    assert!(log.contains("reason=\"playing\""), "{log}");
    assert!(
        !log.contains("theme worker started"),
        "a refused delete queues nothing: {log}"
    );
}

/// Moves one scratch theme folder into the REAL recycle bin of this machine (the bin cannot be faked in a running service):
/// the folder is made here under the target directory and its name says it is a Sucrose test, so the maintainer can empty
/// it from the bin. Its property files are deleted for good. Run it once, never in a loop.
#[test]
#[ignore = "moves a scratch theme folder into the real recycle bin"]
#[allow(clippy::print_stderr)]
fn themes_delete_live_moves_a_scratch_theme_to_the_bin() {
    const NAME: &str = "themes_delete_live_moves_a_scratch_theme_to_the_bin";
    if !service_runs(NAME) {
        return;
    }
    let folder = format!("SucroseTestScratchTheme{}", std::process::id());
    let service = service("themes-delete-live");
    write_gif_theme(&service, &folder);
    // The theme's property files: its cache file and two working copies of the service's own Properties folder.
    let cache = service.dir.join("Cache").join("Properties");
    let copies = service.dir.join("Properties");
    fs::create_dir_all(&cache).expect("the cache folder can be created");
    fs::create_dir_all(&copies).expect("the properties folder can be created");
    let files = [
        cache.join(format!("{folder}.json")),
        copies.join(format!("{folder}Base")),
        copies.join(format!("{folder}WebView")),
    ];
    for file in &files {
        fs::write(file, b"{}").expect("a property file can be written");
    }
    let (mut portal, _) = PortalClient::hello(&service, None);

    let outcome = delete(&mut portal, &folder);

    assert_eq!(outcome, DeleteOutcome::Deleted);
    assert!(
        !service.dir.join("Library").join(&folder).exists(),
        "the folder is out of the library"
    );
    for file in &files {
        assert!(!file.exists(), "{} is deleted", file.display());
    }
    let log = wait_for_service_log(&service, &format!("theme deleted folder={folder}"), 10);
    assert!(log.contains("theme worker started"), "{log}");
    eprintln!("{NAME}: the folder {folder} is in the recycle bin now; the maintainer may empty it");
}

---
phase: 05-m4-product-features
plan: 25
subsystem: store
tags: [store, install, soferity, marker, ipc, gpui]

requires:
  - phase: 05-m4-product-features
    provides: "05-22 store worker and sucrose-store reads, 05-23 store page and cards, 05-24 previews and the Temporary folder"
provides:
  - "sucrose_store::install: ListingEntry, EntryKind, parse_listing, check_entry, download_theme, install_key, InstallError and the caps"
  - "sucrose_core::store_marker (SucroseStore.json) and the .tmp staging rule of the library scan, public check_theme"
  - "PortalRequest::StoreInstall, PortalEvent::StoreInstall, StoreInstallView, StoreInstallFailure (protocol 15)"
  - "store_ops::install_theme and the install thread of the store worker"
  - "the card's install control: idle cloud button, ring, CloudCheck, CloudOff"
affects: [05-26, 05-27, 05-28, 05-29, 05-33]

actuals:
  tokens: 34900
  tasks: 2
  commits: 2
plan_head_before: 89f98bd234f03332d01407eb4c0d1d098517eec4
plan_head_after: d8e2bf3ee7f58dfed766cbbe3241c14d73ce1486

tech-stack:
  added: []
  patterns:
    - "an install stages in Temporary/<key> and <library>/<key>.tmp; one cleanup function removes both on every failure"
    - "the install runs on its own thread so the cards and previews of the page go on"

key-files:
  created:
    - crates/sucrose-core/src/store_marker.rs
    - crates/sucrose-store/src/install.rs
    - crates/sucrose-store/tests/install.rs
  modified:
    - crates/sucrose-core/src/library.rs
    - crates/sucrose-core/src/lib.rs
    - crates/sucrose-core/tests/library.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - crates/sucrose-store/src/lib.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/library_ops.rs
    - apps/sucrose/tests/store.rs
    - apps/sucrose-portal/src/store/card.rs
    - apps/sucrose-portal/src/store/mod.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/assets.rs
    - docs/ARCHITECTURE.md

key-decisions:
  - "The install runs on a thread of its own (one at a time, a FIFO of waiting installs), not on the worker thread: a theme can take minutes and the page's cards and previews must not stop; the worker does not end while one runs"
  - "The marker's Version is the version of the staged theme's own SucroseInfo.json (what was installed), not of the cached card"
  - "A key is checked against <key>, <key>.tmp and Temporary/<key>; cleanup removes only those two staging names"

patterns-established:
  - "check_entry before any write: safe names (no separators, no device names, no trailing dot or space), path under Store/<Source>/<Key>, address on the base's origin, size caps"

requirements-completed: []

coverage:
  - id: D1
    description: "A store card installs into the library: listing, Temporary download, .tmp staging, check, marker last, rename, Done, library scan (live install of the smallest theme in a scratch library)"
    requirement: STOR-04
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/store.rs#live_store_install_of_the_smallest_theme"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_install_puts_a_whole_marked_theme_into_the_library"
        status: pass
    human_judgment: false
  - id: D2
    description: "Untrusted listing and file checks before anything is written (names, paths, addresses, exact sizes, caps)"
    requirement: STOR-04
    verification:
      - kind: integration
        ref: "crates/sucrose-store/tests/install.rs#install_refuses_an_unsafe_entry_before_anything_is_written_or_downloaded"
        status: pass
      - kind: unit
        ref: "crates/sucrose-store/src/install.rs#store_install_names_with_a_separator_dots_or_nothing_are_refused"
        status: pass
    human_judgment: false
  - id: D3
    description: "Every failure step leaves no <key>, <key>.tmp or Temporary/<key> of the install; the library scan and the corrupt clean-up ignore *.tmp"
    requirement: STOR-04
    verification:
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_install_a_rename_that_fails_leaves_nothing_of_its_own"
        status: pass
      - kind: unit
        ref: "crates/sucrose-core/tests/library.rs#a_staging_folder_is_neither_a_theme_nor_corrupt"
        status: pass
    human_judgment: false
  - id: D4
    description: "SucroseStore.json with content (D-39), a legacy empty marker stays valid and is never rewritten"
    requirement: FMT-05
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/store_marker.rs#reading_a_legacy_marker_does_not_rewrite_it"
        status: pass
    human_judgment: false
  - id: D5
    description: "The install control of the card in the real Portal window (ring, check, cloud-off, hover button, toast) looks as UI-SPEC says"
    requirement: STOR-04
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/store/mod.rs#store_the_ring_follows_the_percent_and_a_late_percent_is_dropped"
        status: pass
    human_judgment: true
    rationale: "The GPUI tests prove which control is drawn in which state; how it looks in the real window is 05-33's visual check, not run here"

duration: 25 min
completed: 2026-12-07
status: complete
---

# Phase 5 Plan 25: Store install Summary

**A store card installs into the library: the folder is listed and every entry checked before a byte is written, the files go through Temporary/<key> and <library>/<key>.tmp, the library's own check and the SucroseStore.json marker come last, and every failure removes both staging folders.**

## Performance

- **Duration:** 25 min
- **Started:** 2026-12-07T18:22:55Z
- **Completed:** 2026-12-07T18:48Z
- **Tasks:** 2
- **Files modified:** 18 (3 new)

## Accomplishments

- `sucrose_store::install` lists the theme (folders are listed again, at most 2,000 files, 8 levels, 2 GiB per file, 4 GiB in all), refuses an unsafe entry before anything is written, downloads each file with its listed size as the cap and checks the exact size; progress is by bytes when the index size is above 0, else by file, never 100 before the end.
- `sucrose_core::store_marker` (STORE_MARKER, StoreMarker, MarkerState, read_marker, write_marker, iso_utc, now_iso): the content marker with the legacy JSON names, written through a `.part` file and a rename; an empty or unparsable file is Legacy and reading never writes.
- The library scan skips `*.tmp` folders (counted as ignored), so DeleteCorrupt never takes a theme being installed; `check_theme` is public.
- IPC under protocol 15: `StoreInstall` request and event (Downloading, Done, Failed with Offline, Download, Integrity, Library, Incompatible).
- The service runs an install on its own thread (one at a time; a second click on a queued or running card is ignored); it sends Downloading at most four times a second.
- The Portal card: a click on an idle card or its cloud button asks once; 28 px ring with the percent in the tooltip, then CloudCheck (success) or CloudOff (destructive) for 3 s with the Installed or install-failed toast; the library page scans again after a Done. The state is kept by category/key, so a card built again finds its ring.

## Live listing (Flagged assumption) and live install (quoted)

- Live listing of a small wallpaper (read with `curl.exe` before relying on it): entries have `name`, `path` (`Store/<Source>/<Key>/<file>`), `sha`, `size`, `url`, `download_url`, `direct_download_url`, `type` (`file`); the download addresses are on `https://sucrose.soferity.com/Store/<Source>/<Key>/<file>` with raw spaces (the install sends them as %20). The origin is the one the plan assumed; the origin rule was not widened.
- Live install (`live_store_install_of_the_smallest_theme`, scratch folder `target/tmp/portal/store-live-install`, telemetry off, `Engine.StoreStart=false`): category `Workshop`, key `Fenerbahce Bayragi-1`, size 74807 bytes, percents seen [0, 99], folder `lF2EDKy6NK7DTig4STdtLTLe2`, marker `StoreMarker { category: "Workshop", key: "Fenerbahce Bayragi-1", source: "src/Workshop", version: "1.0.0.1", installed_at: "2026-12-07T18:41:11Z" }`, log line `INFO sucrose::store_ops: store install done folder=lF2EDKy6NK7DTig4STdtLTLe2`. The test asserts that the data folder and the theme folder lie under the workspace's target/, that the marker reads as `MarkerState::Store`, that `check_theme` accepts the folder and that no `.tmp` folder and no `Temporary/<key>` is left.

## Task Commits

1. **Task 1: a store card installs into the library (tracer)** - `57835055` (feat)
2. **Task 2: failure paths leave the library clean, legacy marker readable** - `d8e2bf3e` (test); the failure-path tests themselves live in files of the Task 1 commit (see Deviations 4)

**Plan metadata:** the docs commit that holds this file (after `d8e2bf3e`).

## What was run and what was only read

- Run: `cargo test -p sucrose-core store_marker` (6 passed), `-p sucrose-core --test library` (24), `-p sucrose-store --test install` (9; the 8 of the first run plus the name test), `-p sucrose store_ops` (32), `-p sucrose-portal store` (76), the live install test (1 passed, against the real server), `cargo clippy --workspace --all-targets -- -D warnings` (clean), `cargo fmt --all`, and `cargo xtask ci` (exit 0; 3292 passed, 0 failed, 134 ignored in 83 binaries). The tracer's `<verify>` was run on the final tree, not on the tree of the first commit.
- Only read, not run: the install control in a real Portal window (no capture, no input; 05-33 owns the visual checks), the macOS and Linux builds (no code under non-Windows cfg was added; CI runs those), `cargo deny` (no dependency added).

## Files Created/Modified

See the front matter; the new files are `store_marker.rs`, `install.rs` and `tests/install.rs`.

## Decisions Made

See key-decisions. No docs/DECISIONS.md entry: D-39 (the marker) was settled in 05-CONTEXT and no new one-way door was opened.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The fixture server could not name its own address in a listing**
- **Found during:** Task 1 (the listing's download addresses must be on the server's origin, which is unknown before the server starts)
- **Fix:** `FakeServer::start_with(make)` builds the routes from the origin; `start` calls it. Backward compatible.
- **Files modified:** crates/sucrose-http/tests/support/fake_server.rs (not in the plan's list)
- **Committed in:** 57835055

**2. [Rule 2 - Missing critical] Stricter name checks than the plan lists**
- **Found during:** Task 1 (T-05-51)
- **Issue:** a plain-name check does not stop a Windows device name (`NUL`, `COM1`, with an extension too), a trailing dot or space, or a source or key with `?` or `#`; and the first listing request was built from the index's source and key before any entry was checked.
- **Fix:** `check_entry` also refuses device names and trailing dots and spaces; `download_theme` refuses a source or key that is not plain (or holds `?` or `#`) before the first request; tests for each.
- **Files modified:** crates/sucrose-store/src/install.rs, crates/sucrose-store/tests/install.rs
- **Committed in:** 57835055

**3. [Rule 3 - Blocking] Icons and files the plan does not list**
- `CloudCheck`, `CloudDownload`, `CloudOff` and `Download` are registered in `apps/sucrose-portal/src/assets.rs` (an unregistered icon renders as nothing, docs/GPUI.md); `docs/ARCHITECTURE.md` was corrected in the same change.

### Other differences

4. **Commits split by file.** The two tasks share files (the failure tests are in `store_ops.rs` and `tests/install.rs`, which are also the tracer's files), so `57835055` holds the whole feature with its failure-path tests and `d8e2bf3e` only the staging-folder test of the library maintenance (`apps/sucrose/src/library_ops.rs`, `crates/sucrose-core/tests/library.rs`). Tests were run on the final tree only.
5. **The install does not run on the worker's own thread.** The plan says "the install job on the store worker"; the worker's loop starts it, but it runs on a thread named `store-install` with its own HTTP client, because a large theme takes minutes and the page's cards and previews would otherwise wait. The worker stays alive while it runs (tests: `store_ops_install_keeps_the_worker_alive_until_it_ends`, `store_ops_install_does_not_stop_the_cards_of_the_page`).
6. **Marker Version** comes from the staged theme's own `SucroseInfo.json`, not the cached card (the cached card is only used for the early Incompatible refusal).
7. **sucrose-store does not use sucrose-core** (as in 05-22): `check_theme`, the marker and the copy are in `apps/sucrose/src/store_ops.rs`.

**Total deviations:** 3 auto-fixed (1 Rule 2, 2 Rule 3) plus 4 notes. **Impact:** no scope growth beyond the install path, the fixture server's helper and four icon registrations.

## Issues Encountered

- A first draft of two new files carried literal backslash-backtick pairs in comments (a template-literal slip while writing them); fixed before the first commit.
- Nothing else failed. `cargo deny` findings named in the orchestrator notes (serde_json 1.0.154, pin-project-lite 0.2.18) were not touched.

## Known Stubs

None. The install control is wired end to end. Not yet there by design: auto-start after install and the install queue's visible order (05-26), the failure toasts with their own text per failure (05-26: every failure shows `Portal.StorePage.InstallFailedToast` now), the More button (05-28; the install control sits at the top end edge, 8 px from it, and moves inward when More arrives), the Download telemetry post (05-27).

## Threat Flags

None beyond the plan's threat model: the new surface is the install thread (reads only) and the library write of an install, both inside T-05-51..54.

## Names later plans rely on

- `sucrose_store::install`: `ListingEntry { name, path, size, kind, download_url }`, `EntryKind { File, Dir, Other }`, `parse_listing`, `check_entry(entry, base, source, key)`, `download_theme(client, base, source, key, dir, total_size, progress: &mut dyn FnMut(u8)) -> Result<u64, InstallError>`, `install_key(exists)`, `InstallError { Http, Refused, Io }` with `is_unreachable`, `MAX_FILES`, `MAX_DEPTH`, `MAX_FILE_BYTES`, `MAX_TOTAL_BYTES`, `KEY_LENGTH`.
- `sucrose_core::store_marker`: `STORE_MARKER`, `StoreMarker { category, key, source, version, installed_at }`, `MarkerState { Absent, Legacy, Store }`, `read_marker`, `write_marker`, `iso_utc`, `now_iso`. `sucrose_core::library`: `check_theme(dir, &LegacyVersion)`, `is_staging`, `STAGING_SUFFIX`.
- IPC under protocol 15: `PortalRequest::StoreInstall { card }`, `PortalEvent::StoreInstall { card, stage }`, `StoreInstallView { Downloading { percent }, Done { folder }, Failed(StoreInstallFailure) }`, `StoreInstallFailure { Offline, Download, Integrity, Library, Incompatible }`.
- `apps/sucrose/src/store_ops.rs`: `StoreWorker::install(card, library, params)`, `install_theme(fetch, library, card, wallpaper, progress) -> Result<String, StoreInstallFailure>` (05-26 adds auto-start after it and cleans interrupted installs: the leftovers are `*.tmp` folders of the library and `Temporary/<key>` folders, and `remove_staging(download, staging)` removes one pair), `StoreFetch::{temporary_dir, card_info, download}`, `progress_sender`, `PROGRESS_EVERY`, `InstallRequest`, `failure_text`, `download_failure`. The service arm `PortalRequest::StoreInstall` in `service.rs` reads the library folder from the settings when the request arrives (05-26's StoreStart goes there).
- Portal: `store::card::{InstallControl { Idle, Running { percent }, Added, Failed }, InstallHandler}`, `StoreCardData.install` and `.on_install`, `StoreView::{install_card, on_install(card, stage, window, cx) -> bool (true when the library changed), end_install}`, fields `installs` and `install_timers`, `INSTALL_RESULT_SHOWN` (3 s), debug selectors `store-install-idle-<n>`, `store-install-ring-<n>`, `store-install-added-<n>`, `store-install-failed-<n>`.
- Log lines: `store install started key=<..>`, `store install done folder=<..>`, `store install failed reason=<offline|download|integrity|library|incompatible|not listed|no library|name too long>` (info, service).
- Test helper: `FakeServer::start_with(make)`; live test `live_store_install_of_the_smallest_theme` (ignored).

## Next Phase Readiness

05-26 can add auto-start, the per-failure texts and the card menu on top of `install_theme` and `on_install`. STOR-04, FMT-05 and STOR-01 are not marked Complete here (the plan builds its part and marks nothing; 05-33 marks them).

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

## Self-Check: PASSED

The three new files, `store_ops.rs` and both commits (`57835055`, `d8e2bf3e`) exist.

---
phase: 05-m4-product-features
plan: 24
subsystem: store
tags: [stor-03, store-search, hover-preview, portal, service, ipc, gpui, sidebar-keyboard]
requires:
  - phase: 05-m4-product-features
    provides: "05-23 store page (StoreView, browse, card, sidebar), 05-22 sucrose-store and the store worker, PORTAL_PROTOCOL_VERSION 15"
provides:
  - "Store search: browse::search_words and browse::search (legacy SearchService and GetSortedWallpapers), StoreView::set_query, one search text per page in the header"
  - "Hover previews end to end: sucrose_store::fetch_preview, PortalRequest::StorePreview and PortalEvent::StorePreview, the worker's one-at-a-time preview job, the Portal's PreviewState on the store page"
  - "PortalSettings.store_preview and store_preview_hide; the store page's page shown debug line read by cargo xtask measure --portal-log; the sidebar as one tab stop with a keyboard cursor"
affects: [05-25, 05-26, 05-28, 05-30, 05-33]
requirements-completed: []
status: complete
duration: 26 min
completed: 2026-12-07
commits: 2
plan_head_before: 5b34cf79ca161cdef8889ef01ec66d2e8258dd47
plan_head_after: 156d7fbe96b18972e99689897d58609ff0c2e332
actuals:
  tokens: 31900
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns: ["a search computed on the background executor whose result carries a generation number and is dropped when a newer listing was asked for", "the library's PreviewState, load_preview and atlas::release_image reused for store cards", "one search text per page kept in the header; set_value is silent, so a tab switch applies no query"]
key-files:
  created: []
  modified:
    - crates/sucrose-store/src/lib.rs
    - crates/sucrose-store/src/cache.rs
    - crates/sucrose-store/tests/reads.rs
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-core/src/library.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/tests/store.rs
    - apps/sucrose-portal/src/store/mod.rs
    - apps/sucrose-portal/src/store/browse.rs
    - apps/sucrose-portal/src/store/card.rs
    - apps/sucrose-portal/src/store/sidebar.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - xtask/src/measure.rs
    - docs/ARCHITECTURE.md
    - docs/GPUI.md
key-decisions:
  - "The store search lists the owned (category key, wallpaper key) pairs the background task found and the page looks each of a page's cards up in the index, so no borrow crosses the executor"
  - "A preview request goes before the queued cards in the worker (a hover waits for a person); one preview waits at a time and a newer one replaces it"
coverage:
  - id: D1
    description: "The header search box searches the store with its own text (500 ms debounce, 20 characters, lowercased); words, scores, order, category and adult rules as the legacy page; page 1 on a new query; the legacy SearchStorePage state for no result"
    requirement: STOR-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/store/browse.rs#store_search_scores_the_words_a_pattern_contains_and_falls_back_to_the_key"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/store/mod.rs#store_search_resets_to_page_one_and_keeps_the_category"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/header.rs#store_and_library_keep_their_own_query"
        status: pass
    human_judgment: false
  - id: D2
    description: "Hover previews: 200 ms dwell, the service fetches into Cache/Store/Temporary (fresh while younger than StoreDuration, 64 MiB cap), only the hovered card animates, Hide Details hides the strip, frames leave the atlas on leave, page, category, search and leaving the page"
    requirement: STOR-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/store/mod.rs#store_preview_frames_leave_the_atlas_on_leave_and_page_change"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/store.rs#live_store_preview_downloads_one_gif"
        status: pass
    human_judgment: true
    rationale: "The preview was never seen playing in a real window and reduced motion was not toggled on this machine; the store page is reached only by a click and the visual checks of the store page are 05-33's"
  - id: D3
    description: "Browsing state across tabs, page-shown log lines for the measure tool, the sidebar keyboard"
    requirement: STOR-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/store/mod.rs#store_state_survives_a_switch_to_library_and_back"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/store/mod.rs#store_sidebar_arrow_keys_move_and_enter_selects"
        status: pass
      - kind: unit
        ref: "xtask/src/measure.rs#portal_log_of_the_store_page_splits_into_rounds_like_the_library_page"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 24: Store search, hover previews and the browsing state Summary

**The store page searches with the header's box in the legacy order of matches, plays a hovered card's preview fetched by the service into Cache/Store/Temporary within the library's memory caps, keeps its category, query and page across tab switches, and has a keyboard-operable sidebar.**

## Performance

- **Duration:** 26 min
- **Started:** 2026-12-07T17:50Z
- **Completed:** 2026-12-07T18:16Z
- **Tasks:** 2
- **Files modified:** 20 (including two docs)

## Accomplishments

- Task 1 (tracer): `browse::search_words` removes punctuation as `\p{P}`, lowercases and splits at spaces; `browse::search` scores a wallpaper by how many words some space-separated word of its Pattern (else its lowercased key) contains, lists score above 0 highest first and in index order among equals, inside the category and the adult rule. `StoreView::set_query` runs it on the background executor with a generation number; no result shows the legacy SearchStorePage state beside the sidebar; clearing the box lists the category again. The header keeps one text per page and sends the debounced query to the page that is shown (a pending debounce is applied to the page it was typed on when the tab changes); Ctrl+F works on both pages.
- Task 2: `fetch_preview` (file `Preview-<category>-<key>-<live>` through the new `CacheLayout::preview_file`, fresh while younger than `StoreDuration`, 64 MiB cap through `download_to`, any name with a separator or `..` refused before a request); `StorePreview` request and event and the two PortalSettings fields (appended under protocol 15); the worker's preview job; the store page's hover preview (`PreviewState` keyed `<category>/<key>`, `load_preview` on the background executor, `atlas::release_image` on every drop); the `page shown` line (target `sucrose_portal::store`) logged on every page or card-set change; `xtask measure` reads those lines; the sidebar as one tab stop (Up, Down, Home, End move a keyboard cursor, Enter selects).

## Task Commits

1. **Task 1 (tracer): search** - `cdc5abc5` (feat)
2. **Task 2: previews, browsing state, sidebar keyboard** - `156d7fbe` (feat)

**Plan metadata:** the docs commit that holds this file, STATE.md and ROADMAP.md.

## What was run and what was only read

- Run: `cargo test -p sucrose-portal store` (69 passed), `header` (12), `cargo test -p sucrose-store` (19 integration tests, 4 unit), `cargo test -p sucrose store_ops` (12), `cargo test -p xtask measure` (64), `cargo test -p sucrose-ipc`, `cargo test -p sucrose settings_host`, clippy with `-D warnings` over the touched crates and `cargo fmt`. The new Portal tests were looped 60 times as one binary run (25 tests, 0 failures). `cargo xtask ci` failed once on `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (the known load-sensitive WebView2 exit bound); it passed alone, and `cargo test --workspace --no-fail-fast` then gave 3230 passed, 0 failed, 133 ignored, 82 binaries. `live_store_preview_downloads_one_gif` ran against the real Soferity server (GETs only, telemetry off, scratch data folder): passed, the file is a GIF in `Cache/Store/Temporary` and a second request within the TTL left it untouched.
- Only read, not run: the store page in a real window (no app was started, no screenshot, no hover on a real card), reduced motion on the OS, the `xtask measure` run on a real Portal log (only the log parser test), the Linux and macOS clippy arms (no non-Windows code was added; `cfg` arms were not touched).

## Decisions Made

- The search result held by the page is the list of owned key pairs; a page's cards are looked up in the index (`browse::find`), which keeps a background result free of borrows and bounded by the index.
- A preview request is served before queued cards. A slow preview download therefore delays the next card batch by at most one preview; one preview waits at a time, so the delay does not stack.

## Deviations from Plan

**1. [Rule 3 - Blocking] A public `sucrose_core::library::is_punctuation`**
- **Found during:** Task 1. The legacy `RemovePunctuation` (`\p{P}`) lives only as a private function of sucrose-core's library search, and a second copy in the Portal would drift.
- **Fix:** made it `pub` with a doc line (`crates/sucrose-core/src/library.rs`, not in the plan's file list). No behaviour change.

**2. [Rule 3 - Blocking] Signature changes the plan did not list**
- `Header::new` takes the `StoreView` entity (after `library`) and `Header::set_page` takes the window (the box text is swapped with `set_value`); the three call sites changed (`app.rs`, the header tests and a test in `dialogs/display.rs`). `LibraryView::query` and `StoreView::query` are test-only accessors.

**3. [Rule 1 - Bug in the plan's assumption] `set_value` is silent**
- gpui-component's `InputState::set_value` does not emit `InputEvent::Change`, so a tab switch puts the other page's text back without applying a query; the header test emits `Change` itself to model typing.

**4. [Rule 3 - Blocking] The atlas test asks per frame**
- `Window::has_image_atlas_entry` is true only when every frame of an image is in the atlas, and a playing preview has only the frames painted so far there. The preview tests use `has_image_frame_atlas_entry` per frame (`some_frame_in_atlas`) and first assert that the playing preview is in the atlas, so the later "gone" assertions can fail.

**5. [Plan wording] New helpers**
- `CacheLayout::preview_file` (also used by the Portal to find the file), `StoreIndex::find`, `browse::find`, `PREVIEW_CAP`, `store_ops::take_preview`; `docs/ARCHITECTURE.md` and `docs/GPUI.md` were corrected in the same change. `docs/FEATURES.md` rows are left to 05-33, as the plan says.

**Total deviations:** 3 auto-fixed (Rule 3, Rule 3, Rule 1) plus 2 notes. **Impact:** no scope growth beyond the store page, the preview path and one visibility change.

## Issues Encountered

- One load-related failure of a WebView2 exit-bound test in the first `cargo xtask ci`; passed alone and in the full no-fail-fast run (see above).

## Known Stubs

None. The Store Preview and Store Preview Hide Details settings are read from `PortalSettings`; their Personal-page rows and `SettingChange` variants arrive with 05-30.

## Threat Flags

None. The only new network read is the preview GET through `sucrose-http` under the plan's T-05-49 mitigations (64 MiB cap, one job at a time, names checked, bounded decoder, frames released); the search text stays in the Portal (T-05-50). No crate was added.

## Names later plans rely on

- `browse::{search_words, search, find}` (`search` has the plan's signature); `StoreView::{set_query, on_preview}`; private `relist(keep, cx)`, `settle`, `place`, `on_searched(generation, keep, hits, cx)`, `hover_card(category, key, hovered, cx)`, `stop_preview`, `after_preview_change`, `log_page`, `on_sidebar_key`; fields `query`, `words`, `hits`, `search_generation`, `preview`, `preview_job`, `preview_failed`, `sidebar_focus`, `sidebar_cursor`. `StoreCardData` gained `preview`, `preview_hide`, `on_hover`. Debug selectors `store-card-preview-<n>` and `store-card-strip-<n>`. `sidebar::{Key, KeyHandler, Keyboard, step}`.
- `sucrose_store::{fetch_preview, PREVIEW_CAP}`, `CacheLayout::preview_file`, `StoreIndex::find`; `store_ops::{StoreWorker::preview, StoreFetch::preview, take_preview}`.
- IPC under protocol 15: `PortalRequest::StorePreview { card }`, `PortalEvent::StorePreview { card, ready }`, `PortalSettings.store_preview`, `PortalSettings.store_preview_hide`.
- Log lines: `store preview category=.. key=.. ready=..` (debug, service); the store page's `page shown` (debug, target `sucrose_portal::store`) with the library's fields.
- `Header::new(library, store, display, link, mode, window, cx)` and `Header::set_page(page, window, cx)`.

## Next Phase Readiness

05-25 can use the card hover handler and `StoreCardData`; 05-30 adds the `SettingChange` variants for the two preview fields. 05-33 owns the real-window checks of store search and previews, the `measure` run over the store page and the requirement marks (this plan marks none).

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

## Self-Check: PASSED

Files named above exist, both task commits (cdc5abc5, 156d7fbe) are ancestors of HEAD, and the workspace run reported 0 failures.

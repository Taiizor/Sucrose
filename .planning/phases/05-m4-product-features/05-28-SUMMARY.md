---
phase: 05-m4-product-features
plan: 28
subsystem: store
tags: [telemetry, search, soferity, ipc, header]

requires:
  - phase: 05-m4-product-features
    provides: "05-27 Client::post_json_with_status, soferity identity and Download post, the cached machine_guid, StoreParams.telemetry; 05-23/05-24 Header with the Library and Store pages"
provides:
  - "PortalRequest::Searched { page: SearchPageView, query } and SearchPageView { Library, Store } (appended, protocol 15)"
  - "soferity::SearchTelemetry (validate), soferity::post_search, SearchPostError (alias of DownloadPostError)"
  - "StoreWorker::search, StoreFetch::post_search, MAX_WAITING_SEARCHES: the Search post only with General.TelemetryData on"
  - "the header sends Searched once per settled, non-empty search of either page"
affects: [05-33]

actuals:
  tokens: 21000
  tasks: 2
  commits: 2
commits: 2
plan_head_before: ecc2bb92b76eebc411ccb275c4d8f26a69dd8edf
plan_head_after: d79a2baa61daa8ec16189a4e0a40466074510229

tech-stack:
  added: []
  patterns: ["a telemetry post is a job of the store worker, gated by the setting read when the request arrives; the log carries the page and the text's length, never the text"]

key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose-portal/src/header.rs
    - docs/FEATURES.md

key-decisions:
  - "The gate (TelemetryData) sits in StoreWorker::search, called by the service with the setting read when Searched arrives; with it off the worker is not even started"
  - "SearchPostError is a type alias of DownloadPostError instead of a second identical enum, so the names later plans rely on keep working"
  - "A blank text and one the server would refuse are not queued; at most 8 posts wait and the oldest is dropped beyond that"

requirements-completed: []

duration: 12 min
completed: 2026-12-07
status: complete
coverage:
  - id: D1
    description: "A settled search (500 ms after typing stops, non-empty trimmed text) on the Library or Store page sends one PortalRequest::Searched with the page and the text as typed; an emptied or blank box and keystrokes inside the debounce send nothing"
    requirement: SVC-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/header.rs#header_a_settled_search_sends_one_searched_request_per_page"
        status: pass
    human_judgment: false
  - id: D2
    description: "The Search post matches the legacy payload and the controller's rules (non-empty fields, QueryText 50, ActivePage 25, AppVersion 15 UTF-16 units), is validated before sending and never retried"
    requirement: SVC-06
    verification:
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#search_post_is_accepted_by_the_controller_rules"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#an_empty_or_too_long_search_is_not_sent"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#a_search_post_answered_with_an_error_is_made_once"
        status: pass
    human_judgment: false
  - id: D3
    description: "With TelemetryData off nothing is queued or sent and the worker is not started; with it on one post per settled search, on the store worker, the queue bounded"
    requirement: SVC-06
    verification:
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_search_with_telemetry_off_sends_nothing"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_search_with_telemetry_on_posts_once"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_searches_wait_in_a_bounded_queue"
        status: pass
    human_judgment: false
  - id: D4
    description: "docs/FEATURES.md says what the search sends and when"
    verification: []
    human_judgment: true
    rationale: "A documentation sentence; no test asserts its wording"
---

# Phase 5 Plan 28: The Search post Summary

**A settled search on the Library or the Store page now sends the legacy Search post (QueryText, ActivePage, AppVersion) from the store worker, only while Share Usage Statistics is on, with the rules of the server's controller applied before anything is sent.**

## Performance

- **Duration:** 12 min
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments

- `PortalRequest::Searched` and `SearchPageView` appended under protocol 15; the header sends it from the debounced path (also for a query that a page change applies early) when the trimmed text is not empty.
- `soferity::SearchTelemetry` with `validate` and `post_search`; the shared `send` helper now serves the Download post and the Search post.
- `StoreWorker::search` gates on `General.TelemetryData`, validates, queues (at most 8 waiting) and the worker sends it between its other jobs; log lines `search post sent|refused|failed|not sent` carry the page and the length only, and `search post skipped` (telemetry off) is logged when the setting is off.
- docs/FEATURES.md: the library row no longer says the query has no telemetry; the Telemetry row describes the Search post.

## Task Commits

1. **Task 1: a settled search sends one Search post when TelemetryData is on** - `1a1163a9` (feat)
2. **Task 2: FEATURES says what the search sends and when** - `d79a2baa` (docs)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A finished debounce left the page change applying (and reporting) the same query twice**
- **Found during:** Task 1 (the header test)
- **Issue:** `Header::pending` kept the finished timer task, so `set_page` thought a search was still waiting and applied the query again; with the new request this would have sent a second Searched for one settled query.
- **Fix:** the timer clears `pending` (detaching the finished task) before it applies the query.
- **Files modified:** apps/sucrose-portal/src/header.rs
- **Committed in:** 1a1163a9

### Choices where the plan left room (not errors)

- `SearchPostError` is an alias of `DownloadPostError`; the Search path reuses the identity (`machine_guid`, private, unchanged) through `SystemStore::post_search`, so it was not made `pub(crate)`.
- The service passes the text to the worker and does not trim it again beyond the worker's `trim`; the header already sends it trimmed.

**Total deviations:** 1 auto-fixed (Rule 1). **Impact:** none on scope.

## Issues Encountered

During `cargo xtask ci` the WebView2 test `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` failed once (load-sensitive, listed in the orchestrator notes); alone it passed, and `cargo test --workspace --no-fail-fast` then passed in full.

## What was run and what was only read

- Run: `cargo test -p sucrose-http --test posts` (13 passed), `cargo test -p sucrose store_ops` (50 passed, 1 ignored), `cargo test -p sucrose-portal header` (13 passed), `cargo test -p sucrose-ipc` (94 passed plus the rest), `cargo clippy --workspace --all-targets -- -D warnings` clean, `cargo fmt --all`, `cargo test --workspace --no-fail-fast`: 3338 passed, 0 failed, 136 ignored. All touched files show `i/lf w/lf`.
- Not run: no app was started and no post left the machine: the Search post was exercised only against the local fixture server (the `posts` tests) and the fake poster (`store_ops` tests). The real identity read and the real server's answer to a Search post are not checked here (05-33).
- Linux and macOS arms: no `cfg` code was added; the only identity-dependent path is the existing `machine_guid`.

## Known Stubs

None.

## Threat Flags

None: the one new write is T-05-61 and T-05-62 of the plan's register, mitigated as written (setting checked when the request arrives, one post per settled query on the store worker, never retried, the text never logged).

## Names later plans rely on

New public names: `sucrose_ipc::portal::{PortalRequest::Searched { page, query }, SearchPageView}`; `sucrose_http::soferity::{SearchTelemetry, SearchPostError, post_search}`; `StoreFetch::post_search`; `StoreWorker::search(page, &str, StoreParams)`; `store_ops::MAX_WAITING_SEARCHES`; the Header test helper `header_over_both` now also returns the request queue. Unchanged: `machine_guid` (private), `DownloadPostError`, `post_download`.

## Next Phase Readiness

Ready for 05-29. SVC-06 stays partial (not in `requirements-completed`); 05-33 marks Round B's requirements and owns the one real write.

## Self-Check: PASSED

- Files exist: all seven listed in key-files.modified.
- Commits exist: 1a1163a9, d79a2baa (ancestors of HEAD).
- Acceptance: `Searched {` is in portal.rs, `SearchTelemetry` in soferity.rs, `search post skipped telemetry=off` in store_ops.rs, `no telemetry, D-15` is gone from FEATURES.md and `Search post` appears 2 times.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

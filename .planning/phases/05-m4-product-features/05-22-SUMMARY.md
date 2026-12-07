---
phase: 05-m4-product-features
plan: 22
subsystem: store
tags: [stor-01, stor-02, fmt-05, sucrose-store, store-worker, portal-protocol-15, soferity, cache]
requires:
  - phase: 05-m4-product-features
    provides: "05-21 toolchain and gpui-kit 0.13 (D-056); sucrose-http (D-40); the install worker pattern; TestService and PortalClient"
provides:
  - "crates/sucrose-store: parse_index, read_index, Stage and classify (D-37), fetch_index, fetch_card, CacheLayout, sanitize_file_name, is_fresh"
  - "the service's store worker (apps/sucrose/src/store_ops.rs): an optional thread that exists only while store work is queued"
  - "PORTAL_PROTOCOL_VERSION 15 with StoreRefresh, StoreCards, StoreIndex, StoreCard"
  - "three ignored live tests (apps/sucrose/tests/store.rs)"
affects: [05-23, 05-24, 05-27, 05-29, 05-33]
plan_head_before: dc9807000c0e14f06f3f1c51a1819c085bcd65ad
plan_head_after: 9decb0bac41c842001103590305816bdbcecd23a
tech-stack:
  added: []
  patterns: ["worker that exists only while work is queued (Mutex+Condvar state, running flag cleared in the locked step that decides to end)", "StoreFetch trait so the queue, the coalescing and the end of the worker are tested with a fake"]
key-files:
  created:
    - crates/sucrose-store/Cargo.toml
    - crates/sucrose-store/src/lib.rs
    - crates/sucrose-store/src/cache.rs
    - crates/sucrose-store/tests/reads.rs
    - crates/sucrose-store/tests/fixtures/Pattern.json
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/tests/store.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose-portal/src/app.rs
    - crates/sucrose-ipc/src/portal.rs
    - docs/ARCHITECTURE.md
key-decisions:
  - "No new decision id: D-37 (stage) and D-022 (v8 endpoints) are applied as written; D-057 stays free"
  - "A store card's source and key (raw) must have no .. segment, backslash or control character, and its cover must be one plain file name, before any request is made"
requirements-completed: []
duration: 24 min
completed: 2026-12-07
status: complete
actuals:
  tokens: 30000
  tasks: 2
  commits: 2
coverage:
  - id: D1
    description: "StoreRefresh makes the service read Store.json and Pattern.json from Soferity into Cache/Store with the legacy TTL, answering StoreIndex with the stage and the file to read"
    requirement: STOR-01
    verification:
      - kind: unit
        ref: "crates/sucrose-store/tests/reads.rs (a_fresh_index_is_read_without_a_request, a_missing_index_is_fetched_once_and_then_served_from_the_cache, a_stale_or_unparsable_index_is_fetched_again, a_pattern_that_fails_falls_back_to_the_store_list_and_leaves_no_partial_file)"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/store.rs#live_store_refresh_fills_the_legacy_cache (ignored, live read-only)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The Broken and Unknown stages (D-37): an unresolvable host is Broken even with a fresh cache, an HTTP or parse error is Unknown"
    requirement: STOR-02
    verification:
      - kind: unit
        ref: "crates/sucrose-store/tests/reads.rs (a_fresh_cache_is_broken_when_the_host_does_not_resolve, an_unreachable_host_is_broken, an_error_status_is_unknown_and_the_class_follows_the_http_error)"
        status: pass
    human_judgment: false
  - id: D3
    description: "StoreCards fills each card's legacy folder; the store worker is bounded (200 queued refs, four fetches at once, no card queued twice) and ends when idle"
    requirement: STOR-02
    verification:
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs (store_ops_* tests) and crates/sucrose-store/tests/reads.rs (card tests)"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/store.rs#live_store_cards_fill_the_per_card_cache (ignored, live read-only)"
        status: pass
    human_judgment: false
  - id: D4
    description: "A Cache/Store written the way the C# app writes it is used as it is, and the Rust app writes only whole files under the legacy names"
    requirement: FMT-05
    verification:
      - kind: unit
        ref: "crates/sucrose-store/tests/reads.rs#a_csharp_written_cache_is_used_as_it_is (fixture bytes)"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/store.rs#live_store_reads_a_csharp_written_cache (ignored; skips without target/csharp-store-seed)"
        status: unknown
    human_judgment: true
    rationale: "The two-way proof against the maintainer's real C# cache is 05-33 U2; here only a fixture and a simulated seed were used"
---

# Phase 5 Plan 22: The store reads Summary

**The service now reads the Soferity store into the legacy Cache/Store layout (index, Pattern and per-card files) through a new platform-neutral sucrose-store crate and a bounded store worker that exists only while store work is queued; the Portal protocol is at 15.**

## Performance

- **Duration:** 24 min
- **Started:** 2026-12-07T16:46:40Z
- **Completed:** 2026-12-07T17:11Z
- **Tasks:** 2 (Task 1 was the tracer)
- **Files:** 15 changed in the two task commits (7 created, 8 modified)

## Accomplishments

- **sucrose-store.** The index model keeps the file order (Categories and Wallpapers are read through an ordered map visitor, so a repeated key keeps the last value at the place of the first, as the legacy dictionary read does); Size and Adult are optional; Live, Cover and Source are required. fetch_index resolves the Soferity host first (a thread with a 10 s bound, nothing sent), so a name that does not resolve is Broken even with a fresh cache; then Store.json and Pattern go through the cache (fresh and parsable: no request; else deleted and fetched with download_to, cap 16 MiB; an unparsable download is deleted). Pattern shown when valid, else Store. fetch_card fills SucroseInfo.json and the cover (caps 1 MiB and 16 MiB), spaces as %20 only, freshness by the folder's mtime, both files or neither.
- **Store worker.** One thread started by the first job, ended 30 s after its queue empties. It holds one HTTP client, at most one parsed index (parsed on the worker, on the first card job after a refresh), at most MAX_QUEUED_CARDS = 200 queued card refs (oldest dropped first), at most four card fetches at once (batches in a thread scope), and never queues a card twice (also not while it is in flight). Refresh requests that arrive while a fetch runs are answered by that fetch, one StoreIndex per request.
- **Protocol 15.** StoreRefresh, StoreCards, StoreIndex, StoreCard appended; StoreCards is cut to MAX_STORE_CARDS = 100 cards of names up to MAX_STORE_NAME = 256 bytes.

## Task Commits

1. **Task 1 (tracer): the index through the service** - 8397026c (feat)
2. **Task 2: cards, the C# cache, ARCHITECTURE** - 9decb0ba (feat)

**Plan metadata:** the docs commit that follows this SUMMARY.

## What was run and what was only read

Run on this machine (Windows toolchain): the Task 1 and Task 2 verify commands in full (sucrose-store 4+17 tests, sucrose-ipc 93+, sucrose store_ops 8, the live refresh and live cards tests against the real Soferity server, GET only, telemetry off, scratch data folders under target/tmp), clippy for sucrose-store, sucrose-ipc, sucrose and sucrose-portal with -D warnings, and the plan-level `cargo xtask ci` (fmt, clippy, workspace tests): exit 0, 3176 passed, 0 failed, 132 ignored (05-21 gate: 3143 passed, 129 ignored; the three new ignored tests are the live ones). The service was started only by the tests (TestService, --no-portal, killed on drop); no Portal or other window was opened; no process of mine is left (checked with tasklist).

Only read, not run: the non-Windows arms. set_modified in the two test files has a cfg(windows) arm (FILE_FLAG_BACKUP_SEMANTICS opens a folder) and a cfg(not(windows)) arm (a folder is opened read-only) that were not compiled here; the library code of sucrose-store has no cfg at all. Linux and macOS clippy was not run (CI and the Docker harness do that). The "worker holds at most one index / 200 refs" bounds are proven by unit tests with a fake, not measured; the service memory before and after store browsing is 05-33 M4.

live_store_reads_a_csharp_written_cache was run once against a simulated seed (a copy of the Cache/Store the live cards test had just written, folder mtimes kept) to prove the test's own logic: it passed with fetched=false in the log for the index and for the three cards, and the seeded bytes unchanged. That folder was removed afterwards; without it the test prints "csharp-store-seed: skipped" and passes, which 05-33 counts as a FAIL of its U2. The real C# cache proof is 05-33's, so FMT-05 is not claimed here.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The Portal's event match is exhaustive**
- **Found during:** Task 1 (clippy over the Portal)
- **Issue:** apps/sucrose-portal/src/app.rs matches every PortalEvent; the two new variants did not compile there. The file is not in the plan's files_modified.
- **Fix:** one arm that ignores StoreIndex and StoreCard with a comment that the store page of the next plan reads them.
- **Files modified:** apps/sucrose-portal/src/app.rs
- **Committed in:** 8397026c, 9decb0ba

**2. [Rule 1 - Bug] The largest StoreCards request did not fit one frame**
- **Found during:** Task 1 (a test over the frame limit failed: 100 cards of 4096-byte names are about 800 KiB, MAX_FRAME is 64 KiB)
- **Fix:** MAX_STORE_NAME = 256 bytes per name; take_cards refuses longer names, so 100 cards stay near 51 KiB. Test the_largest_store_cards_request_fits_one_frame.
- **Files modified:** crates/sucrose-ipc/src/portal.rs, apps/sucrose/src/store_ops.rs
- **Committed in:** 9decb0ba

**3. [Rule 2 - Missing critical] URL parts of a card are checked too**
- **Found during:** Task 2 (T-05-44)
- **Issue:** the plan refuses cover names with a separator or ..; Source and Key go into the request address, where a .. segment could name another file of the server.
- **Fix:** fetch_card also refuses a Source or Key with a .. segment, a backslash or a control character, and a cover or category with any character .NET's GetInvalidFileNameChars lists, before any request (test names_that_could_leave_the_cache_are_refused_before_any_request).
- **Files modified:** crates/sucrose-store/src/lib.rs, crates/sucrose-store/src/cache.rs
- **Committed in:** 9decb0ba

### Other differences

- sucrose-store does not depend on sucrose-core (the plan lists it): nothing in the crate needs it, the cache folder is an argument.
- fetch_card and fetch_index have exactly the named signatures, so they take no cancel flag: their downloads use a flag that is never set. Quit and Close Applications call StoreWorker::stop, which ends the worker after its current job; a download that is cut by the process exit leaves at most a .part file, never a half Store.json.
- PortalEvent has no kind() (only PortalRequest has one), so only the request got kind() arms.
- The Task 1 commit was made from a copy of the finished work cut back to the tracer's scope (the card parts removed, its verify command run, then the card parts restored for Task 2). Both task states were built and tested; the two commits are 8397026c and 9decb0ba.
- A category key is refused as a folder name when it holds any invalid file-name character; the legacy app did not sanitize categories (a ':' would have thrown there).
- docs/FEATURES.md was not touched: the plan names ARCHITECTURE only, and the store rows are marked by 05-33.

**Total deviations:** 3 auto-fixed (1 blocking, 1 bug, 1 missing critical). **Impact:** no scope growth beyond one match arm and two checks.

## Issues Encountered

- A first version of the live cards test waited for six answers on the repeat request (three arrive); fixed in the test, not the worker.
- cargo deny advisories named in the orchestrator note were not touched.

## Known Stubs

None. The Portal ignores StoreIndex and StoreCard on purpose until 05-23.

## Threat Flags

None beyond the plan's register: the new network surface is GET reads of the constant SOFERITY through sucrose-http, and every cache path comes from a validated name.

## Names later plans rely on

- crate sucrose-store: SOFERITY, INDEX_CAP, StoreIndex { categories }, CategoryEntry { key, wallpapers }, WallpaperEntry { key, size, adult, live, cover, source, pattern }, StoreError, parse_index, read_index, Stage, classify, IndexOutcome { stage, shown, fetched }, CardOutcome { fetched }, fetch_index(client, base, layout, hours, now), fetch_card(client, base, layout, category, wallpaper, hours, now); cache module: IndexKind (file_name), CacheLayout (new, store_dir, index_file, card_dir, temporary_dir), sanitize_file_name, is_plain_name, is_fresh(modified, now, hours).
- apps/sucrose/src/store_ops.rs: StoreWorker (new, refresh, cards, stop), StoreFetch (refresh, load_index, card), StoreParams { hours, user_agent }, SystemStore, MAX_QUEUED_CARDS = 200, IDLE_END = 30 s, take_cards. Event::Store(PortalEvent) in service.rs.
- IPC (PORTAL_PROTOCOL_VERSION 15): PortalRequest::StoreRefresh, PortalRequest::StoreCards { cards }, PortalEvent::StoreIndex(StoreIndexView), PortalEvent::StoreCard { card, ready }, StoreCardRef { category, key }, StoreIndexView { stage, source }, StoreStageView, StoreIndexSource, MAX_STORE_CARDS = 100, MAX_STORE_NAME = 256. Later Round B plans append under 15.
- Log lines: "store index stage=<Full|Broken|Unknown> source=<Store|Pattern|none> fetched=<bool>" (info), "store card category=.. key=.. ready=.. fetched=.." (debug), "store worker started" and "store worker stopped" (info).
- Files: Cache/Store/Store.json, Pattern.json, <Category>/<sanitized key>/SucroseInfo.json and the cover; Cache/Store/Temporary is named by CacheLayout::temporary_dir and not used yet. A seed for the live C# test goes in target/csharp-store-seed.
- Tests: the live tests live_store_refresh_fills_the_legacy_cache, live_store_cards_fill_the_per_card_cache, live_store_reads_a_csharp_written_cache.

## Complete rule

requirements-completed: []: this plan builds its part and marks nothing; STOR-01, STOR-02 and FMT-05 are marked by 05-33 from these tests and its re-run (FMT-05's two-way proof needs the real C# cache there).

## Next Phase Readiness

Ready for 05-23 (the store page reads StoreIndex and the cache files). Nothing was pushed.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

## Self-Check: PASSED

Files found: crates/sucrose-store/{Cargo.toml,src/lib.rs,src/cache.rs,tests/reads.rs,tests/fixtures/Pattern.json}, apps/sucrose/src/store_ops.rs, apps/sucrose/tests/store.rs. Commits found on HEAD: 8397026c, 9decb0ba. The files are LF.

---
phase: 05-m4-product-features
plan: 40
subsystem: theme-archives-and-service-import
tags: [zip, archive, compatibility-type, safe-extraction, theme-worker, ipc, import]

requires:
  - phase: 05-m4-product-features
    provides: "05-39 theme worker (ThemeWorker, ThemeDirs, is_library_folder, IDLE_END, the report closure), IPC v16, library::check_theme and is_staging, sucrose_store::install::install_key"
provides:
  - "sucrose_core::archive: CompatibilityType (53 legacy values), validate_archive, extract_theme with ExtractCaps, compress_theme, is_mail, is_youtube_all"
  - "IPC (appended under v16): PortalRequest::ImportThemes, PortalEvent::ImportRow and ImportDone, ImportOutcome, MAX_IMPORT_FILES"
  - "ThemeWorker::import and theme_ops::import_unavailable: the import job (check, extract into <key>.tmp, library check, rename)"
affects: [05-41, 05-48, 05-49, 05-50, 05-52, 05-53, 05-54]

actuals:
  tokens: 33000
  tasks: 2
  commits: 3

tech-stack:
  added: ["zip 9.9.0 (deflate-flate2 and deflate-flate2-zlib-rs), with constant_time_eq 0.6.2, typed-path 0.13.0 and nix 0.32.0 (macOS and BSD only) new in Cargo.lock"]
  patterns:
    - "A pure check that returns the first failure of a fixed legacy order, with one generated archive per reachable code in the test"
    - "Extraction into a new folder with create_new files, a plan pass over every entry before the first write, and the caps counted on the bytes written"

key-files:
  created:
    - crates/sucrose-core/src/archive.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-core/Cargo.toml
    - crates/sucrose-core/src/lib.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose-portal/src/app.rs
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md

key-decisions:
  - "zip carries the deflate-flate2-zlib-rs feature besides deflate-flate2: flate2 alone refuses to compile when sucrose-core builds on its own (no backend); zlib-rs was already in Cargo.lock, so no package is added"
  - "The import does not remove old .tmp folders itself: it cannot tell a leftover from a store install that is running; the store worker's existing clean_leftovers and the scan's .tmp rule cover a crash"
  - "A control of an unknown type in SucroseProperties.json is InvalidProperties in the archive check (the legacy reader threw), although the Portal's parser keeps such a control"
  - "An archive over its extraction caps or breaking a name, link or collision rule is shown as InvalidFile; a damaged or unreadable archive at extraction time is InvalidFile too; only a write error of the library is LocationError"

patterns-established:
  - "Names of folders and files in an archive are checked as a whole (collisions without regard to case, a file that is also a folder) before the first byte is written"

requirements-completed: []

duration: 38 min
completed: 2026-12-08
status: complete
plan_head_before: 333841d2adef63b9268a17d518e39427d88b7489
plan_head_after: 392740f3a18e8a778605b1ad4f1b9402f302dce2
coverage:
  - id: D1
    description: "validate_archive returns the first failure in the legacy order of Archive.Check, with the 53 legacy values; an archive made by compress_theme passes"
    requirement: FMT-04
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/archive.rs#archive_every_reachable_code_has_an_archive"
        status: pass
      - kind: unit
        ref: "crates/sucrose-core/src/archive.rs#archive_the_first_checks_follow_the_legacy_order"
        status: pass
      - kind: unit
        ref: "crates/sucrose-core/src/archive.rs#archive_compatibility_type_has_the_53_legacy_values_in_order"
        status: pass
    human_judgment: false
  - id: D2
    description: "Extraction refuses name escapes, links, collisions, too many entries, too many bytes and a bomb ratio, writes only a new folder and leaves nothing when it refuses"
    requirement: THEM-04
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/archive.rs#archive_extraction_refuses_slip_links_and_bombs"
        status: pass
      - kind: unit
        ref: "crates/sucrose-core/src/archive.rs#archive_extraction_refuses_colliding_and_device_names"
        status: pass
    human_judgment: false
  - id: D3
    description: "ImportThemes through the service: one archive lands whole in the library, a refused archive leaves nothing, one import runs at a time"
    requirement: THEM-04
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/themes.rs#themes_import_one_archive_through_the_service"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/themes.rs#themes_import_of_a_text_file_is_refused_with_its_code"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_two_imports_run_one_after_the_other_in_order"
        status: pass
    human_judgment: false
  - id: D4
    description: "An archive the C# app made (the .NET writer) passes this check, and an archive this check passes is accepted by the C# app"
    requirement: FMT-04
    verification: []
    human_judgment: true
    rationale: "No archive made by the .NET writer was available and the C# app was not run (read-only install); 05-41 adds archives made by the .NET writer and 05-54 the two-way proof"
---

# Phase 5 Plan 40: Import .zip themes through the service Summary

**The service imports .zip themes: sucrose_core::archive checks an archive in the legacy order with the 53 CompatibilityType values, extracts it safely into <key>.tmp, and the theme worker renames it into the library and answers each file with ImportRow and the run with ImportDone.**

## Performance

- **Duration:** 38 min (including the wait at the package checkpoint)
- **Started:** 2026-12-08T21:34:00Z
- **Completed:** 2026-12-08T22:07:00Z
- **Tasks:** 2
- **Files modified:** 11 (one new)

## Accomplishments

- `zip` 9.9.0 is a workspace dependency used only by `sucrose-core`. **Packages new in Cargo.lock: `zip`, `constant_time_eq` 0.6.2, `typed-path` 0.13.0 and `nix` 0.32.0** (diffed against the lock before the change; nothing else appeared; the lock grew by 47 lines).
- `sucrose_core::archive`: `CompatibilityType` (53 values in the legacy order, `legacy_name`, `ALL`), `validate_archive` (pure, read only, the order of the legacy `Archive.Check`), `extract_theme` (`ExtractCaps::DEFAULT`: 20,000 entries, 4 GiB in total, 1000:1 above 1 MiB), `compress_theme` (files at the root, deflate level 9, `.part` then rename, links skipped), `is_mail` and `is_youtube_all` written as code.
- IPC appended under v16 (no bump): `ImportThemes { paths }`, `ImportRow { index, total, file, outcome }`, `ImportDone { imported, total }`, `ImportOutcome { Running, Imported { folder, duplicate }, Refused(CompatibilityType), LocationError }`, `MAX_IMPORT_FILES = 100`, with kind arms, wire-index entries and round trips.
- The theme worker's import job: absolute path and length check, `validate_archive` (with `sucrose_platform::file_in_use`), a key from `install_key`, `extract_theme` into `<library>/<key>.tmp`, `check_theme` on the staged folder, the duplicate test (same title and author) and the rename; every failure removes the staging folder. Logs `theme import file=<name> code=<legacy name>` and `theme imported folder=<key>`.
- The service arm cuts the list to 100, refuses (all rows as LocationError, then ImportDone 0) while the library moves or has no place, and queues the rest.

## Task Commits

1. **Task 1 (tracer): ImportThemes to the library through the worker** - `0d35ece0` (feat). The whole check order was written once with this task, so the Task 2 code was already in it.
2. **Task 2: one archive per reachable code and the order of the check** - `46936b6e` (feat: the four Task 2 tests, and the unknown-control rule they exposed)
3. **Docs** - `392740f3` (docs: ARCHITECTURE and the two FEATURES rows)

**Plan metadata:** the commit that carries this SUMMARY, STATE and ROADMAP.

## What was run and what was only read

Run (this machine, Windows toolchain):
- `cargo test -p sucrose-core archive_`: 9 passed (the four Task 1 tests, the four Task 2 tests and the collision test); looped 20 times: 20 of 20.
- `cargo test -p sucrose-ipc import`: the two new tests pass; the whole crate (98 tests) passes, including the wire-index tests with the new variants and `portal_protocol_version_is_16`.
- `cargo test -p sucrose theme_ops_`: 11 passed (5 import tests among them); looped 20 times: 20 of 20. The whole `sucrose` binary test run: 956 passed, 3 ignored.
- `cargo test -p sucrose --test themes import -- --test-threads=1`: 2 passed against the real `sucrose` binary on a scratch data folder; looped 20 times: 20 of 20; `tasklist.exe` showed no sucrose process afterwards.
- `cargo test -p sucrose-core -p sucrose-ipc --no-fail-fast`: all passed.
- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- The Access and Locked codes are proven on Windows by holding the archive with a share mode of none; on other targets the test leaves the two out of its coverage list (its `cfg` arms are written for both and were not compiled on Linux or macOS here).

Not run:
- `cargo deny check`: **`cargo-deny` is not installed on this machine** (`cargo deny` says there is no such command) and I did not install it. So no comparison with the serde_json and pin-project-lite reports was made; this is open for the orchestrator or CI. Read by hand: `zip` MIT, `typed-path` MIT OR Apache-2.0, `constant_time_eq` CC0-1.0 OR MIT-0 OR Apache-2.0 and `nix` MIT, all in the licence allow list of deny.toml; the advisory database was not consulted.
- `cargo xtask ci` as one command (its parts fmt, clippy and the tests above were run separately; the full workspace test run is the orchestrator's gate).
- The sucrose-portal tests: the only Portal change is a no-op arm for the two new events.
- No Portal window was opened, no app was started by hand and no screen was captured; no archive made by the .NET writer was tried (see D4 of the coverage).
- Linux and macOS were not built: the new code has no OS `cfg` apart from the Windows-only lock test.

## Files Created/Modified

- `crates/sucrose-core/src/archive.rs` - the check, the extraction, the export and their 9 tests
- `crates/sucrose-ipc/src/portal.rs` - the import messages, two tests, the wire-index entries
- `apps/sucrose/src/theme_ops.rs` - the import job, `ThemeWorker::import`, `import_unavailable`, a small `queue` helper shared with delete, five new tests
- `apps/sucrose/src/service.rs` - the ImportThemes arm
- `apps/sucrose/tests/themes.rs` - two service tests
- `apps/sucrose-portal/src/app.rs` - a debug-logging arm for the two new events (the dialog is 05-41)
- `Cargo.toml`, `Cargo.lock`, `crates/sucrose-core/Cargo.toml`, `crates/sucrose-core/src/lib.rs`
- `docs/ARCHITECTURE.md`, `docs/FEATURES.md` - the module, the worker, the import and archive rows (🟨 until 05-54)

## Decisions Made

- The maintainer approved `nix` 0.32.0 at the package checkpoint (their answer was exactly "nix onaylandı"); the orchestrator recorded it in 05-CONTEXT D-01 (Round C scope, Planner confirmations item 1, "Addendum (2026-12-09, at the 05-40 checkpoint)", commit `333841d2`). The planner expected three new packages; `Cargo.lock` covers all targets, and zip's manifest names `nix` (features `fs`, no default features) for macOS and the BSDs, so it appears although it is never built on Windows or Linux. No `zip` feature switches it off.
- The other decisions are in the front matter.

## Deviations from Plan

**1. [Rule 3 - Blocking] zip needs a flate2 backend**
- **Found during:** Task 1 (first `cargo check -p sucrose-core`)
- **Issue:** `features = ["deflate-flate2"]` alone does not compile when sucrose-core builds without the other workspace members: flate2 stops with "You need to choose a zlib backend" (in the whole workspace the PNG decoder's flate2 happens to bring one, which hides it).
- **Fix:** `features = ["deflate-flate2", "deflate-flate2-zlib-rs"]` (a zip feature that adds flate2's `zlib-rs` backend; `zlib-rs` 0.6.8 was in Cargo.lock already). The set of new lock packages is unchanged. No direct dependency on flate2 was added.
- **Files modified:** Cargo.toml (comment and features)
- **Committed in:** 0d35ece0

**2. [Rule 2 - Missing critical] A control of an unknown type is InvalidProperties**
- **Found during:** Task 2 (the `archive_every_reachable_code_has_an_archive` case returned Pass)
- **Issue:** `sucrose_core::properties::parse_properties` keeps a control of an unknown type (its documented choice), the legacy `ModelConverter` throws on it, and the legacy check returned InvalidProperties.
- **Fix:** the check refuses a list that holds a `ControlKind::Unknown` control; the Portal's parser is unchanged.
- **Committed in:** 46936b6e

**3. [Plan text not met] The import does not remove an old .tmp folder before its first job**
- The plan said the import removes "a leftover .tmp of its own earlier runs". The worker cannot tell such a folder from the staging folder of a running store install (the two workers are independent), so removing by name could destroy a live install. The store worker already clears leftovers (`clean_leftovers`, to the bin) before its next install while none runs, and the library scan ignores `.tmp` folders; a service killed during an import therefore leaves at most one `.tmp` folder that nothing reads. Recorded in FEATURES. If the maintainer wants the import itself to clean, it needs a marker of its own staging folders (a decision for a later plan).

**4. [Order of work] Task 1 holds the whole check**
- The check function was written once, so Task 1's commit already contains the steps of Task 2; Task 2's commit adds the four tests and the unknown-control rule. The tests of both tasks pass at HEAD.

**Total deviations:** 2 auto-fixed (1 blocking, 1 missing critical), 2 plan-text differences recorded above.

## Issues Encountered

- `cargo-deny` is not installed, so the advisory comparison asked for after the lock change was not made (see "Not run").
- `extract_theme` opens the archive itself: an archive that vanishes between the check and the extraction is InvalidFile, not LocationError (a file that cannot be opened is reported as an unreadable archive).

## Findings for later plans

- **A request is one frame of 64 KiB (`MAX_FRAME`).** `MAX_IMPORT_FILES` is 100 and `MAX_PATH_TEXT` is 4096 bytes, but 100 paths of 4096 bytes would not fit a frame; 100 paths of 600 bytes do (a test pins that). The sender (05-41's picker, 05-50's drop) must send the list in several requests when `sucrose_ipc::frame::encoded_len` says it is too long; the service answers each request with its own rows and its own ImportDone, indexed from 0.
- The rows carry the file name only (at most 255 bytes), never the path.
- `ImportOutcome::Refused(CompatibilityType::InvalidFile)` covers the extraction refusals, a staged folder that fails the library check and an unreadable archive at extraction time; the dialog text for InvalidFile must say "the file is damaged or not safe to import".
- Importing the same path twice in one request imports it twice (two themes), as the plan's idempotency edge says.
- sucrose-portal has a debug-log arm for the two new events in `app.rs`; 05-41 replaces it.

## Names later plans rely on

New public names:
- `sucrose_core::archive::{CompatibilityType (ALL, legacy_name), validate_archive, extract_theme, compress_theme, ExtractCaps (fields entries, total_bytes, ratio, ratio_from_bytes; DEFAULT), ExtractStats, ExtractError (Refused, Archive, Io), Refusal, CompressStats, is_mail, is_youtube_all}`
- IPC: `PortalRequest::ImportThemes { paths }`, `PortalEvent::{ImportRow { index, total, file, outcome }, ImportDone { imported, total }}`, `ImportOutcome`, `MAX_IMPORT_FILES`; `PORTAL_PROTOCOL_VERSION` is still 16 (`portal_protocol_version_is_16` kept)
- `theme_ops::{ThemeWorker::import(paths, library), import_unavailable(paths)}`; a new job is a variant of the private `ThemeJob` and goes through `ThemeWorker::queue` (which answers Taken, Refused or Closing). 05-48 (export) calls `compress_theme` from a new job; 05-49 (publish) calls `validate_archive` with the same `in_use` argument.
- Log lines: `theme import file=<name> code=<legacy name>`, `theme imported folder=<key>`
- Tests: `archive_a_compressed_theme_passes_and_extracts_into_the_staging_folder`, `archive_the_first_checks_follow_the_legacy_order`, `archive_extraction_refuses_slip_links_and_bombs`, `archive_extraction_refuses_colliding_and_device_names`, `archive_default_caps_are_the_accepted_numbers`, `archive_compatibility_type_has_the_53_legacy_values_in_order`, `archive_every_reachable_code_has_an_archive`, `archive_type_seven_is_type_not_invalid_info`, `archive_mail_url_and_youtube_follow_the_legacy_expressions`; `theme_ops_import_stages_checks_and_renames`, `theme_ops_import_removes_the_staging_folder_on_failure`, `theme_ops_import_marks_a_duplicate_title_and_author`, `theme_ops_import_ends_without_a_summary_when_the_service_closes`, `theme_ops_two_imports_run_one_after_the_other_in_order`; `themes_import_one_archive_through_the_service`, `themes_import_of_a_text_file_is_refused_with_its_code`; IPC `import_messages_round_trip_and_keep_their_kinds`, `an_import_request_of_the_most_files_fits_a_frame_with_ordinary_paths`.

## Known Stubs

None. The Portal's arm for the two new events only logs, by design: nothing sends `ImportThemes` before 05-41.

## Next Phase Readiness

- 05-41 can build the picker and the Theme Import dialog on `ImportRow`/`ImportDone`; it needs the texts for the codes (the legacy names are in `CompatibilityType::legacy_name`) and the batching rule above.
- Open: `cargo deny check` for the four new packages, and the two-way proof with the C# app (05-54).

## Self-Check: PASSED

- `crates/sucrose-core/src/archive.rs` exists; commits `0d35ece0`, `46936b6e` and `392740f3` are on this branch; `git status --short` was clean before this file.

---
phase: quick-261216-mos
plan: 01
subsystem: library
tags: [logging, library, cycling, fresh-install]
status: complete
requirements-completed: []
key-files:
  modified:
    - crates/sucrose-core/src/library.rs
    - crates/sucrose-core/tests/library.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose-portal/src/library/mod.rs
    - docs/FEATURES.md
commits: 1
plan_head_before: 3870d2b0f5852114cafd021875df612638aa0d4c
plan_head_after: e3c38908294cc537ad672220ab02890c26ece0a4
actuals:
  tasks: 3
  commits: 1
---

# Quick 261216-mos: no warning while the library folder does not exist yet

A library folder that does not exist yet is now a quiet, empty library in both the Portal and the service. A folder still missing after the maintenance reported, or a location that exists but cannot be listed, keeps its WARN.

## What changed

- `sucrose_core::library::folder_missing(location, error)`: true only when the scan error is `NotFound` and `symlink_metadata(location)` is `NotFound` too (so a file or a link at the location is not "missing").
- Service: `scan_cycle_themes` answers `Ok(no themes)` with a DEBUG line "cycling finds no library folder yet" for a missing folder. Other errors still reach the unchanged WARN "cycling cannot read the library" in `cycle_input` and `cycle_wallpaper`.
- Portal: `scan_library` returns `ScanFailure::Missing` or `Unreadable`; `judge_scan(result, maintained)` logs and decides (`Loaded`, `NotCreatedYet`, `Unreadable`). Before this connection's maintenance reported, a missing folder gives the existing Empty page with a DEBUG line. `LibraryView` got `maintained` and `folder_missing`; `on_maintained` sets `maintained` and scans again while `folder_missing`, so a folder still missing is then judged Unreadable (WARN, Try Again page). The Ok branch body moved into `show_scanned`, shared with the empty case.
- docs/FEATURES.md: library page row and cycling row, each tagged quick 261216-mos.

Legacy grounding: the C# library page created a missing folder and showed the empty page (`LibraryPage.xaml.cs` CheckShowcase lines 101-104, InitializeThemes else branch line 198, `Directory.CreateDirectory`); C# cycling returned quietly (`Cycyling.cs` lines 25 and 79, `Directory.Exists`). These were taken from the plan; I did not re-read the C# files.

Commit: e3c38908 (one commit, the five files of files_modified, LF, not pushed). The plan asks for one commit by pathspec, so tasks 1 to 3 share it.

## Tests (all on per-process scratch roots, no app started)

- sucrose-core `folder_missing_is_true_only_when_nothing_is_at_the_location`: 1 passed.
- service `missing_library_folder_gives_cycling_no_themes_and_no_warning` and `missing_library_folder_rule_keeps_the_cycling_warning_for_a_location_that_is_a_file`: 2 passed (logs: target/vlog/261216-mos-service.log).
- Portal `missing_library_folder_before_the_maintenance_is_an_empty_library_without_a_warning`, `..._after_the_maintenance_is_unreadable_with_a_warning`, `..._rule_keeps_the_warning_for_a_location_that_is_a_file` (also covers an existing empty folder): 3 passed.
- `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` exit 0.
- `cargo test -j 4 --no-fail-fast -p sucrose-core -p sucrose-portal -p sucrose`: exit 0, 2395 passed, 0 failed, 84 ignored (summed over all test result lines; target/vlog/261216-mos-test.log). No test needed adjusting.

## Deviations from Plan

None. The Portal's rescan flow (`on_maintained` reloading on `folder_missing`) and the `show_scanned` sharing are covered by the pure `judge_scan` tests only; no GPUI view test drives the `on_scanned`/`on_maintained` sequence.

## Names later plans rely on

`library::folder_missing`; Portal-private `ScanFailure`, `ScanVerdict`, `judge_scan`, `LibraryView::show_scanned`, fields `maintained` and `folder_missing`; `Scanned` now derives `Default`. No rename, no new text key, no decision change.

## Not run

- macOS and Linux tests and clippy (CI after the maintainer pushes; no cfg arm was added).
- A fresh-install run in Windows Sandbox: the next Sandbox UAT should show neither "the library folder cannot be read" in the Portal log nor "cycling cannot read the library" in the Service log (the Portal DEBUG line only shows at debug level).
- The real library-maintenance-then-rescan sequence in a running Portal (only its pieces are tested).

## Known Stubs

None.

## Self-Check: PASSED

Commit e3c38908 exists on develop-rust; the five files are in it; test and clippy logs end with exit 0.

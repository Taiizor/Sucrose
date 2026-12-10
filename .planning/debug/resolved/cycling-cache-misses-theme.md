---
status: resolved
trigger: "Flaky service test the_cycling_input_comes_from_the_library_and_the_monitors_and_is_kept_until_the_library_changes: after a third theme folder is added, cycle_input still lists two themes. Found by plan 05-70 (deferred-items.md); the cycling theme cache (05-64) keys only on the library folder's modified time."
created: 2026-12-10T12:45:29.924Z
updated: 2026-12-10T13:01:07.461Z
goal: find_and_fix
---

## Current Focus

hypothesis: "confirmed and fixed (see Resolution)"
bug_class: Bohrbug
next_action: "none: resolved by machine verification as the orchestrator asked; the fix is b0ad7c4f"

## Symptoms

- expected: a theme added to the library (or completed after its folder appeared) is in the cycling list at the next cycle_input call
- actual: cycle_input returned ["main", "other"] instead of ["main", "other", "third"] after the test added "third"
- reproduction: 05-70 executor: failed once in cargo xtask ci and in 2 of 5 runs of the test alone; orchestrator on 2026-12-10: 12 of 12 alone passed (timing dependent)
- started: plan 05-64 (commit 0b1c8f74) added ThemeCache and the test
- errors: assertion failure at the last assert_eq of the test (left: ["main", "other"])

## Eliminated

## Evidence

- timestamp: 2026-12-10T12:45:29.924Z
  checked: apps/sucrose/src/cycling.rs ThemeCache::themes
  found: "the key is ThemeKey { location, modified: fs::metadata(location).modified(), mode, kind, locale }; the scan closure runs only when the key differs"
  implication: "only a change of the library folder's own modified time (or sort, language, location, invalidate()) triggers a rescan; writes inside a theme folder never do"
- timestamp: 2026-12-10T12:45:29.924Z
  checked: git grep ThemeCache / invalidate in apps/sucrose/src
  found: "service.rs:2241 calls self.cycle_themes.invalidate() in one place; no library folder watcher exists in service.rs"
  implication: "the cache relies on the folder time alone for imports, store installs, deletes and edits"

- timestamp: 2026-12-10T12:50:27.734Z
  checked: legacy src/Shared/Sucrose.Shared.Space/Helper/Cycyling.cs (Check, Change)
  found: "the C# app keeps no list: Check and Change call Directory.GetDirectories(Library.Location) and read each SucroseInfo.json (ReadCheck, AppVersion <= the app's) every time they run"
  implication: "legacy behaviour = the cycling list always reflects the folders and info files on disk now; a cache must never be staler than a fresh listing"
- timestamp: 2026-12-10T12:50:27.734Z
  checked: service.rs callers of cycle_input (tray_state, Portal cycling view) and cycle_wallpaper
  found: "the cache feeds only the tray's Change Wallpaper (can_change) and the Portal's CyclingView (too_few, single_wallpaper); the timer's and the tray's step itself (cycle_wallpaper) scans the library fresh every time"
  implication: "a stale cache hides or shows Change Wallpaper and the Portal's 'too few' note wrongly; the wallpaper change itself picks from a fresh scan"
- timestamp: 2026-12-10T12:50:27.734Z
  checked: crates/sucrose-core/src/library.rs scan/classify
  found: "the cycling list depends on: the non-staging top-level entry names, each folder's SucroseInfo.json (existence, content: AppVersion, Type, Title used by the sort, Thumbnail/Preview/Source names) and the existence/containment of the thumbnail, preview and source files; the sort also uses the folder's created time and the info file's modified time"
  implication: "a key of (entry names, each folder's own modified time, each SucroseInfo.json's modified time) moves with every change the scan can see, except a file inside a folder rewritten in place (content of thumbnail/preview/source is not read) and a change within one clock step after the key was taken"
- timestamp: 2026-12-10T12:50:27.734Z
  checked: service paths that write theme files (theme_ops.rs, store_ops.rs, the loop's event arms)
  found: "import/create and store install stage the theme (<key>.tmp, skipped by the scan) and rename it into the library; theme save writes a part file and renames it over SucroseInfo.json; Event::Theme (create, import, delete, save, publish), Event::LibraryOps, a clear that stopped the wallpapers and a library move call tray_memo.invalidate(); Event::Store calls it only when Auto Start applied the installed theme"
  implication: "a store install without Auto Start relies on the library folder's time alone (also for the tray's Open Wallpaper startable memo); every other service path invalidates at its end"

- timestamp: 2026-12-10T12:52:02.609Z
  checked: "pwsh probe on this machine (E:, NTFS) under target/cycling-probe-*: 300 sub folders created back to back, the parent's LastWriteTimeUtc read before and after each"
  found: "201 of 300 creations left the parent's modified time unchanged (a second run: 17 of 25 with no pause, 0 of 25 once a pause of a clock step or more separated them); a file written inside a sub folder never moves the parent's time"
  implication: "H1 confirmed as a mechanism: two library changes close together share one modified time, so a key on the library folder's time misses the second; H2 confirmed: writes inside a theme folder never reach the library folder's time"
- timestamp: 2026-12-10T12:52:02.609Z
  checked: "pwsh probe: a sub folder's time read from the parent's directory listing (find data, what std's DirEntry::metadata returns on Windows) versus from the folder itself (GetFileAttributesEx / an open handle, what std::fs::metadata returns)"
  found: "after a file is added inside the sub folder, the folder's own time moved but the listing's copy did not, also after the file's handle was closed"
  implication: "a key must read each theme folder's time with fs::metadata(path), never DirEntry::metadata, or it stays stale on Windows"

- timestamp: 2026-12-10T12:54:18.954Z
  checked: "new tests run against HEAD's ThemeCache (cargo test -p sucrose --bin sucrose cycl, then the test binary 10 times with the three names)"
  found: "10 of 10 runs fail each of the three: cycling::tests::a_theme_added_filled_edited_or_removed_is_seen_even_when_the_library_folder_keeps_its_time at 'the new folder is seen by its name' (left [a], H1); service::tests::the_cycling_input_comes_from_the_library_and_the_monitors_and_is_kept_until_the_library_changes at the last assert (left [main, other], the reported symptom, now deterministic); service::tests::the_cycling_input_sees_a_theme_filled_after_its_folder_appeared_and_a_description_edited_in_place at 'the filled folder is a theme' (left [main, other], H2)"
  implication: "H1 and H2 both confirmed by deterministic reproduction; the original flake is H1 (the library folder's time left unmoved by the third folder)"

- timestamp: 2026-12-10T12:58:18.342Z
  checked: "fix applied (ThemeKey.entries = library_stamp: non-staging entry names, fs::metadata time of each entry and of its SucroseInfo.json); cargo test -p sucrose --bin sucrose cycl"
  found: "39 passed, 0 failed, including the three new or changed tests"
  implication: "the key now moves with every change the tests model"
- timestamp: 2026-12-10T12:58:18.342Z
  checked: "hand mutants of the fix site (Rust has no Stryker here), each built and run with the cycl filter, the file restored after each"
  found: "M0 (the old library-time key, i.e. the fix reverted) fails all three tests; M1 (no SucroseInfo.json time) fails 'a theme that needs a newer app is no candidate' in both the cycling and the service test; M2 (no folder time) fails 'its files arrived'; M3 (no name) fails 'the renamed folder is seen by its new name'; M4 (staging folders not skipped) fails 'nothing the scan looks at changed'"
  implication: "every part of the key is pinned by an assertion; no part is dead weight"
- timestamp: 2026-12-10T12:58:18.342Z
  checked: "temporary ignored test (removed again): 300 synthetic video themes in a scratch folder under %TEMP%, debug build, 20 runs each"
  found: "library_stamp 23.2 ms per call versus the full scan plus library_order 173.8 ms per call (about 7.5 times cheaper; about 38 us per metadata read on this machine)"
  implication: "the loop keeps the purpose of the cache (no theme file opened, no JSON read per event) but pays two metadata reads per theme per cycle_input call; with the tray and the Portal both asking, a 300-theme library costs about 46 ms per loop event in a debug build"

- timestamp: 2026-12-10T13:01:07.461Z
  checked: "cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings (Windows toolchain); the sucrose unit-test binary with the filters cycl, tray_state and startable 60 times; cargo test -p sucrose --bin sucrose 5 times"
  found: "fmt no change beyond the fix; clippy exit 0, no warning; 60 of 60 loop runs green (42 tests each, 2520 passed, 0 failed); 5 of 5 full runs 1125 passed, 0 failed, 2 ignored; no test binary left running"
  implication: "the fix holds, the former flake is deterministic, the neighbours of cycling.rs and service.rs are green"

## Resolution

root_cause: "cycling::ThemeCache (apps/sucrose/src/cycling.rs, plan 05-64) kept the cycling list while the library folder's own modified time stayed the same. Two conditions together made it stale: the key held no other library state (code), and the change left that time unmoved (environment): (H1) NTFS gives changes close together the same time (201 of 300 back-to-back folder creations left the parent's time unchanged), so a theme folder added right after the previous change left the key equal (the reported flake); (H2) files written inside a theme folder (an import or copy that fills the folder after it appears, SucroseInfo.json edited in place) never move the library folder's time. The tray's Change Wallpaper and the Portal's CyclingView then missed (or kept) a theme until some other library change or invalidate()."
fix: "ThemeKey.modified is replaced by entries: Option<Vec<EntryStamp>> from library_stamp(location): for every entry the scan looks at (staging *.tmp folders skipped, as library::scan skips them) its name, its own modified time and its SucroseInfo.json's modified time (None while missing), sorted by name, each time read with fs::metadata from the item itself (the copy a folder listing returns on Windows was shown to be updated late). No theme file is opened, so the loop still skips the full compatibility check while nothing changed (D-012 note kept); one listing plus two metadata reads per theme (300 themes, debug build: 23 ms versus 174 ms for the full scan). No invalidate() call was added: import and store install rename a complete staged folder (an exact name change), and every service path that writes inside a theme folder (save, publish, delete, create, import) already invalidates through Event::Theme. No watcher thread, no new crate."
oracle_type: "specified: the expected list is every compatible, playable theme folder on disk now, which is the legacy rule (Cycyling.cs Check and Change list the folders and read each SucroseInfo.json every time)"
boundary_neighbors: "added, filled after it appeared (info last, and info first with the files later), edited in place to incompatible and back, removed, renamed, a staging folder (must not rescan), nothing changed (must not rescan)"
verification:
  target_test: { result: pass, tests: ["cycling::tests::a_theme_added_filled_edited_or_removed_is_seen_even_when_the_library_folder_keeps_its_time", "service::tests::the_cycling_input_comes_from_the_library_and_the_monitors_and_is_kept_until_the_library_changes", "service::tests::the_cycling_input_sees_a_theme_filled_after_its_folder_appeared_and_a_description_edited_in_place"] }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; five hand mutants of library_stamp/ThemeKey were built and run instead", mutant_killed: "M0 old key, M1 no info time, M2 no folder time, M3 no name, M4 staging not skipped: all killed" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "the only removal is the library-folder time in the key, replaced by the entry stamps that subsume it" }
  adjacent_tests: { result: pass, suites_run: ["cargo test -p sucrose --bin sucrose x5 (1125 passed, 0 failed, 2 ignored each)", "sucrose test binary filters cycl, tray_state, startable x60 (42 tests, 0 failures)", "cargo clippy --workspace --all-targets -- -D warnings (Windows)", "cargo fmt --all"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "before the fix the three tests failed 10 of 10 runs; the M0 mutant (old key) failed all three again; with the fix restored they pass 60 of 60" }
  guardrail_verdict: accepted
  machine_verification_only: "the orchestrator asked for machine verification only (no human check); not run: the Linux/macOS builds (the new code is plain std; the test helper's non-Windows arm is the one crates/sucrose-store/tests/reads.rs already runs on Linux and macOS CI), a release-build measurement, a real service run"
files_changed: ["apps/sucrose/src/cycling.rs", "apps/sucrose/src/service.rs"]
commit: "b0ad7c4f"
blind_spots_left: "a file inside a theme folder (or SucroseInfo.json) changed by another program within one clock step after the key was taken keeps the times equal until the next change; a source file in a sub folder of a theme changes only the sub folder's time; a thumbnail, preview or source rewritten in place is not seen (the scan does not read their contents either)"
out_of_scope_findings: "(1) TrayMemo's StartableCheck (tray Open Wallpaper) is keyed by the location and the folders asked about only, and Event::Store invalidates only when Auto Start applied the theme, so a store install (without Auto Start) of a selected theme that was missing, or a Clear Library that did not have to stop the wallpapers, leaves the old answer until another invalidating event; not changed here. (2) tray_state and the Portal view each call cycle_input after every loop event, so the stamp is read twice per event while both are on; computing it once per loop turn would halve the cost for a large library."
prevention:
  five_whys: "code branch: the cache was keyed on one coarse signal (the parent folder's time) chosen as a cheap proxy for 'the library changed', without checking what the scan really depends on; environment branch: NTFS folder times are coarse and do not reflect writes in sub folders, and the test that covered the cache added a folder fast enough to land in the same clock step only sometimes"
  why_not_caught: "the 05-64 test asserted the happy path with real time passing, so it passed whenever the clock happened to move (12 of 12 for the orchestrator) and failed only under some timing (05-70: 2 of 5); no test pinned the file times, and review accepted 'the folder time moves when a theme is added' as a fact"
  recurrence_guard: "the three tests above pin the file times with cycling::tests::set_modified, and the mutants show each key part is asserted; KB pattern: a cache keyed on a folder's modified time misses close changes and changes inside sub folders on NTFS"

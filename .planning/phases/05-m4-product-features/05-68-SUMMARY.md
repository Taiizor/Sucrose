---
phase: 05-m4-product-features
plan: 68
subsystem: service-clears
tags: [clear-cache, clear-store, clear-library, system-sizes, system-worker, recycle-bin, svc-08]
requires:
  - phase: 05-m4-product-features
    provides: "05-60/05-67: the system worker, SystemReport, SystemWorker::busy; 05-39: Delete Theme and its Properties-copy deletion; library move machinery (close_for_move, resume_wallpaper)"
provides:
  - "clean::{clear_cache, clear_store, clear_library, clear_selection, library_is_safe, gate, ClearBusy, sizes, SystemSizes, Emptied, LibraryCleared, LibraryRefused}"
  - "PortalRequest::{ClearCache, ClearStore, ClearLibrary, GetSystemSizes}, SystemActionView::{ClearCache, ClearStore, ClearLibrary}, PortalEvent::SystemSizes(SystemSizesView)"
  - "system_ops::{SystemJob::{ClearCache, ClearStore, ClearLibrary, Sizes}, clear_cache_job, clear_store_job, clear_library_job, sizes_job}, StoreWorker::busy, ThemeWorker::busy"
  - "log lines: cache cleared bytes=, store cache cleared bytes=, library cleared themes=, a clear started (action, renderers, unselect), system sizes measured (debug)"
affects: [05-69, 05-70, 05-75]
plan_head_before: bbea89f4cd5ec606021b898d0001f3993a4a8a10
plan_head_after: 56605b1e1e5f0d600661fc94d4db1ec6f46eba2f
actuals:
  tokens: 30500
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A clear that must not run under a renderer reuses the library move's slot (Fleet::library_move with a ClearFlow and MoveStage::Clearing): the renderers are closed and awaited, the system worker runs the job, the answer ends the move-like state and the wallpapers start again; every existing Busy and exit rule of a move applies to it for free"
    - "A request that would stack identical jobs (the 3 s sizes) is coalesced inside the worker queue, and a read-only job never counts as work for a Busy decision"
key-files:
  created:
    - apps/sucrose/src/clean.rs
  modified:
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/system_ops.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/clean.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/app.rs
    - crates/sucrose-ipc/src/portal.rs
    - docs/FEATURES.md
key-decisions:
  - "Clear Library empties Engine.DisplayAssignments by removing the entries, not by emptying each Theme: an entry with an empty Theme would become a Target with theme \"\" in placement::plan_targets"
  - "SystemActionView::ClearLibrary answers the number of themes moved in the `bytes` field of Done (documented on the variant)"
  - "The clears share Fleet::library_move with the library move, so the Portal's runtime state says the library is moving while a clear runs and the tray Exit is ignored meanwhile"
requirements-completed: []
coverage:
  - id: D1
    description: "Clear Cache empties Cache and keeps the web data and the working copies; Clear Store Cache empties only Cache/Store"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/clean.rs#clear_cache_empties_the_cache_folder_and_keeps_web_data_and_properties"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/clean.rs#clear_store_empties_only_cache_store"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#system_clear_store_and_sizes_round_trip"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#system_clear_cache_empties_the_cache_and_keeps_web_data_and_properties"
        status: pass
    human_judgment: false
  - id: D2
    description: "Clear Library unselects, moves the theme folders to the recycle bin through the trash seam and deletes their Properties copies"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/clean.rs#clear_library_moves_every_theme_to_the_bin_and_unselects"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/clean.rs#clear_library_deletes_the_properties_copies_of_the_themes"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#system_clear_library_unselects_and_leaves_what_is_not_a_theme"
        status: pass
    human_judgment: true
    rationale: "Clear Library against the real Recycle Bin with themes in it, and with a wallpaper of that library playing, was not run (a real bin move on the maintainer's machine); the 05-75 eye check covers it"
  - id: D3
    description: "The wallpapers stop before Clear Cache and start again after it, with the answer last"
    requirement: SVC-08
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#a_clear_cache_stops_the_wallpaper_and_starts_it_again (ignored, run once by hand)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The folder sizes, coalesced while one sizes job is queued or running; a clear answers Busy while other work holds the store, themes, system worker or a move"
    requirement: SVC-08
    verification:
      - kind: unit
        ref: "apps/sucrose/src/system_ops.rs#a_sizes_request_while_one_is_queued_or_running_is_answered_by_it"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/clean.rs#a_clear_while_the_store_or_theme_worker_runs_answers_busy"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/clean.rs#the_log_sizes_hold_the_clearable_bytes_of_the_clear_plan"
        status: pass
    human_judgment: false
duration: 26 min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 68: Clear Cache, Clear Store Cache, Clear Library and the folder sizes Summary

**Three live clears in the service (the cache and the library behind a wallpaper stop and restart, the store cache on its own, the library to the Recycle Bin with its Properties copies) plus coalesced folder sizes for the System page, with no process killed or relaunched.**

## Performance

- **Duration:** 26 min
- **Started:** 2026-12-10T11:15:50Z
- **Completed:** 2026-12-10T11:42:00Z
- **Tasks:** 2
- **Files modified:** 10 (1 created)

## Accomplishments

- `clean.rs`: `clear_cache` / `clear_store` empty a folder by an own walk (a link, symbolic or junction, is removed as the link and never followed; a read-only file is made writable first; what cannot go is counted and the rest goes on); `clear_library` goes through `theme_ops::delete` for every library folder, so the bin seam and the Properties-copy deletion are the ones Delete Theme uses (D-27, D-30); `library_is_safe` refuses a relative path, a root and a folder that holds the data folder; `sizes` measures without following links and takes the clearable log bytes from `logs::clear_plan`.
- `system_ops`: four new jobs; a sizes job that finds one queued or running is not queued again (the running one answers), and a read-only sizes job never makes a restore, reset or clear Busy; `SystemWorker::stop` now answers the queued jobs it drops as failed, so a clear that waits for its answer cannot wait for ever.
- `service.rs`: Clear Cache and Clear Library reuse the library-move state (`ClearFlow`, `MoveStage::Clearing`): every renderer is closed and awaited, the system worker runs the job, its answer ends the state, the wallpapers start again (`resume_wallpaper`; after Clear Library nothing is left to start, so the closed slots are forgotten and the tray says no wallpaper) and the answer goes out last. Clear Library also saves and closes the open property documents first and sends the whole settings view. Clear Store Cache stops nothing.
- Busy: `clean::gate` over a library move or another clear, the library maintenance, the store worker, the theme worker and another system job (`StoreWorker::busy`, `ThemeWorker::busy` are new; an idle thread that waits for work does not count).
- Proven against a real wallpaper once: the ignored `a_clear_cache_stops_the_wallpaper_and_starts_it_again` closed one GIF renderer (`renderers=1`), emptied the scratch cache and started a second renderer.

## Task Commits

1. **Task 1: Clear Store frees the store cache and the sizes show it (tracer; also Clear Cache, Clear Library, the IPC round trip)** - `8bd1b12e` (feat)
2. **Task 2: FEATURES rows of the clears** - `56605b1e` (docs)

**Plan metadata:** the commit that carries this SUMMARY (docs: complete plan).

## Files Created/Modified

- `apps/sucrose/src/clean.rs` - the clears, the gate, the sizes and their 9 unit tests
- `apps/sucrose/src/system_ops.rs` - jobs, coalescing, Busy count, stop answers
- `apps/sucrose/src/service.rs` - requests, `ClearFlow`, `begin_clear` / `run_clear` / `end_clear`, `clear_busy`, `clear_waits_for`, `OsBin` made `pub(crate)`
- `apps/sucrose/src/store_ops.rs`, `apps/sucrose/src/theme_ops.rs` - `busy()`
- `crates/sucrose-ipc/src/portal.rs` - appended messages and `round_d_clean_messages_round_trip`
- `apps/sucrose/tests/portal.rs` - three integration tests and one ignored live test
- `apps/sucrose-portal/src/app.rs` - an arm for the new event
- `docs/FEATURES.md` - the System row and the legacy-problems bullet

## Decisions Made

See key-decisions. Clear Cache deletes everything inside `Cache`, which also holds the crash-report folder (`Cache/Report`, 05-61): a report that waits for the person's consent goes with the cache, as the plan's truth says (and the legacy Temp clear did with its folder). Flagged for the maintainer in case the reports should be kept.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The Portal's exhaustive `PortalEvent` match**
- **Found during:** workspace clippy after Task 1
- **Issue:** `apps/sucrose-portal/src/app.rs` did not compile with the appended event.
- **Fix:** an arm that logs at trace level; the System page of 05-69/05-70 shows the sizes.
- **Files modified:** apps/sucrose-portal/src/app.rs (not in the plan's files_modified)
- **Commit:** 8bd1b12e

**2. [Rule 2 - Missing critical] Busy needs the workers' state**
- **Issue:** the plan's Busy rule needs to know whether the store and theme workers have work, and neither exposed it (a preview or search job leaves no queued entry, and the idle thread lingers).
- **Fix:** `busy()` on both, backed by a `working` flag set in the locked step that takes a job.
- **Files modified:** store_ops.rs, theme_ops.rs (not in files_modified)
- **Commit:** 8bd1b12e

**3. [Rule 1 - Bug avoided] `DisplayAssignments` are removed, not emptied**
- **Issue:** the plan says every `DisplayAssignments[].Theme` is emptied; `plan_targets` turns an entry into a Target with that theme, so an empty one would name the theme `""` to every later monitor change.
- **Fix:** `clean::clear_selection` empties `Library.Selected` and clears the list (a file with no list stays without one), as Remove Wallpaper does per entry.

**4. Existing definition changed: `SystemWorker::busy()`** now counts only jobs other than the sizes (05-67 used it for restore and reset); with the Portal asking for sizes every 3 s a restore would otherwise answer Busy at random. `SystemJob::action()` became `Option<SystemActionView>` (the sizes job has none).

**5. Task 2's round-trip test** (`round_d_clean_messages_round_trip`) is in Task 1's commit, because the type changes it exercises landed there (as in 05-67).

**6. Extra tests:** `a_library_that_is_a_root_or_holds_the_data_folder_is_refused`, `a_queued_job_that_a_closing_worker_drops_is_answered_as_failed`, the integration tests `system_clear_cache_empties_the_cache_and_keeps_web_data_and_properties` and `system_clear_library_unselects_and_leaves_what_is_not_a_theme`, and the ignored live test.

**7. AWAITING_TRANSLATION:** no Portal or service key was added; xtask/src/localize.rs is untouched.

**Total deviations:** 3 auto-fixed (Rule 3, Rule 2, Rule 1) plus 4 notes. **Impact:** none on scope.

## Issues Encountered

- The first sizes test made its link with `cmd mklink /J` and a forward-slash path (read as a switch), and the test line was split by interleaved cargo output; the link is now a symbolic link first (a junction only when that is refused), joined part by part, which also makes the test instant.

## Verification

Ran: `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` (clean); `cargo xtask ci` exit 0: 87 binaries, 3859 passed, 0 failed, 139 ignored (3844 before; +15). The plan's two verify commands' tests all passed (every named test shows its `... ok` line; the nine clean/system_ops tests, the integration round trip, the IPC round trip). The new unit tests were looped 40 times and the three integration tests 15 times, all green. The ignored live test ran once against a real GIF wallpaper from a scratch data folder (Discord off, no tray) and passed; no Sucrose process was left (tasklist). Clear Library with the real Recycle Bin was not run: its integration test uses an empty scratch library, and the bin move is proven through a fake bin seam only.

Only read, not run: Clear Library while a wallpaper of the library plays; the quit-while-a-clear-waits path (`stop()` answering dropped jobs is unit-tested, the loop end of it is not); non-Windows targets (cfg arms written warning-free, not compiled here).

## Names later plans rely on

- `clean::{clear_cache(&Path) -> Emptied, clear_store(&Path) -> Emptied, clear_library(library, &ThemeDirs, &dyn Trash, data_dir) -> Result<LibraryCleared, LibraryRefused>, clear_selection(&mut Settings), library_is_safe, gate(action, ClearBusy) -> Option<PortalEvent>, sizes(..) -> SystemSizes}`.
- IPC: `PortalRequest::{ClearCache, ClearStore, ClearLibrary, GetSystemSizes}`; `SystemActionView::{ClearCache, ClearStore, ClearLibrary}` (for ClearLibrary `Done.bytes` is the number of themes moved); `PortalEvent::SystemSizes(SystemSizesView { log_bytes, log_clearable_bytes, cache_bytes, store_bytes, library_bytes, library_themes })`; the Busy answer is `PortalEvent::System` with `Failed(Busy)`. The Portal ignores the new event until 05-69.
- `system_ops::{clear_cache_job, clear_store_job, clear_library_job, sizes_job}`, `SystemWorker::{busy (sizes excluded), queue}`, `StoreWorker::busy`, `ThemeWorker::busy`.
- Tests: `clean::tests::*` (9), `system_ops::tests::a_sizes_request_while_one_is_queued_or_running_is_answered_by_it`, `round_d_clean_messages_round_trip`, `system_clear_store_and_sizes_round_trip`, `system_clear_cache_empties_the_cache_and_keeps_web_data_and_properties`, `system_clear_library_unselects_and_leaves_what_is_not_a_theme`, helpers `sizes_answer` and `put_bytes` in apps/sucrose/tests/portal.rs.
- Log lines: `cache cleared bytes=`, `store cache cleared bytes=`, `library cleared themes=`, `a clear started` (fields `action`, `renderers`, `unselect`), `system sizes measured` (debug).

## Known Stubs

None. (The Portal logs `SystemSizes` at trace level until the System page of 05-69/05-70 shows it: planned, not a stub of this plan.)

## Threat Flags

None: T-05-143 (links never followed: a link is removed as itself, tested with a link to a folder outside the cache) and T-05-144 (themes only go to the bin, each clear logged with its count; the Portal's confirmation is 05-69) are mitigated as written; the new data-folder guard (`library_is_safe`) is an addition inside that register.

## Next Phase Readiness

05-69 and 05-70 add the System page, its confirmations and the sizes timer on these requests. This plan marks nothing; SVC-08 is marked by 05-75.

## Self-Check: PASSED

- Created file found: apps/sucrose/src/clean.rs
- Commits found in HEAD: 8bd1b12e, 56605b1e

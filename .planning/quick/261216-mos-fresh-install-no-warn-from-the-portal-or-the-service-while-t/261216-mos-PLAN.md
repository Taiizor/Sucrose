---
phase: quick-261216-mos
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - crates/sucrose-core/src/library.rs
  - crates/sucrose-core/tests/library.rs
  - apps/sucrose/src/service.rs
  - apps/sucrose-portal/src/library/mod.rs
  - docs/FEATURES.md
autonomous: true
requirements-completed: []

must_haves:
  truths:
    - "On a data folder whose library folder does not exist yet, the service's cycling path (cycle_input, which runs when a Portal registers, and scan_cycle_themes, which cycle_wallpaper also calls) gets no themes and logs no WARN or ERROR, only the DEBUG line 'cycling finds no library folder yet'; proven by a test with a level-aware log capture on a per-process scratch root"
    - "The Portal's scan of a library folder that does not exist yet, before this connection's library maintenance has reported, shows the empty library (Phase::Ready, LibraryState::Empty, the existing Empty page) and logs no WARN or ERROR, only the DEBUG line 'the library folder does not exist yet, the library is empty until the service creates it'; when the maintenance reports, the Portal scans again"
    - "A library folder that is still missing after the maintenance reported, or a location that exists but cannot be listed (a file where the folder should be), keeps the WARN 'the library folder cannot be read' and the unreadable page (Try Again, Change Library Location) in the Portal, and the WARN 'cycling cannot read the library' in the service; proven by tests"
    - "The rule lives once, in sucrose-core: library::folder_missing(location, error) is true only when the scan error is NotFound and nothing, not even a link, is at the location; the Portal runs it inside scan_library on the background executor, never on the GPUI thread"
    - "Legacy grounding: the C# library page created a missing library folder (src/Portal/Sucrose.Portal/Views/Pages/LibraryPage.xaml.cs, CheckShowcase lines 101-104 and the else branch of InitializeThemes, line 198, Directory.CreateDirectory(SMML.Location)) and showed the empty page; the C# cycling returned quietly when the folder was missing (src/Shared/Sucrose.Shared.Space/Helper/Cycyling.cs lines 25 and 79, Directory.Exists). The Rust service's library maintenance (apps/sucrose/src/library_ops.rs maintain_with, create_dir_all) stays the one place that creates it, unchanged"
    - "Tests use per-process scratch roots under std::env::temp_dir with injected data roots (SettingsHost::open(dir, None), no legacy root, so no migration stores the maintainer's C# library path); nothing reads or writes the real %APPDATA%\\Sucrose, and no app is started"
    - "docs/FEATURES.md says both behaviours (the library page row and the cycling row, each tagged quick 261216-mos); cargo fmt --all --check, cargo clippy --workspace --all-targets -- -D warnings and cargo test -j 4 --no-fail-fast -p sucrose-core -p sucrose-portal -p sucrose pass; one commit by pathspec holds exactly the five files of files_modified, LF; nothing is pushed"
  artifacts:
    - path: crates/sucrose-core/src/library.rs
      provides: "folder_missing, the one rule that tells a library folder that does not exist yet from one that cannot be read"
      contains: "pub fn folder_missing"
    - path: crates/sucrose-core/tests/library.rs
      provides: "folder_missing_is_true_only_when_nothing_is_at_the_location"
      contains: "folder_missing_is_true_only_when_nothing_is_at_the_location"
    - path: apps/sucrose/src/service.rs
      provides: "scan_cycle_themes answers no themes with a DEBUG line for a missing folder; the two cycling tests"
      contains: "cycling finds no library folder yet"
    - path: apps/sucrose-portal/src/library/mod.rs
      provides: "ScanFailure, ScanVerdict, judge_scan, the maintained and folder_missing fields, the rescan after the maintenance; the three Portal tests"
      contains: "the library folder does not exist yet"
    - path: docs/FEATURES.md
      provides: "the library page row and the cycling row describe the missing folder"
      contains: "261216-mos"
  key_links:
    - from: crates/sucrose-core/src/library.rs
      to: apps/sucrose/src/service.rs
      via: "scan_cycle_themes matches library::scan and maps an error for which library::folder_missing is true to Ok(no themes) with a DEBUG line; other errors still reach the unchanged WARN of cycle_input and cycle_wallpaper"
    - from: crates/sucrose-core/src/library.rs
      to: apps/sucrose-portal/src/library/mod.rs
      via: "scan_library (background executor) turns a scan error into ScanFailure::Missing or ScanFailure::Unreadable with library::folder_missing; judge_scan logs and decides the page"
    - from: apps/sucrose/src/library_ops.rs
      to: apps/sucrose-portal/src/library/mod.rs
      via: "the service's maintenance creates the folder and answers PortalEvent::LibraryMaintained; LibraryView::on_maintained sets maintained and scans again while folder_missing is set, so a folder still missing then is judged unreadable"
---

<objective>
On a fresh install the library folder does not exist until the service's library maintenance creates it, yet the Sandbox re-run of 2026-12-16 (05-UAT.md "Log notes for /gsd-quick" (2); logs target/sandbox/round-e/out-uat3/now/Log) shows two warnings for that normal state: the Portal's WARN "the library folder cannot be read error=... (os error 3)" (Portal log line 18, 03:20:18.024897Z, the first scan, 1 ms before the service logged "library maintained") and the service's WARN "cycling cannot read the library error=... (os error 3)" (Service log line 35, 03:20:14.350439Z, when the Portal registered). Make a library folder that does not exist yet a quiet, empty library in both processes (DEBUG at most), and keep the WARN for a folder that is still missing after the maintenance and for a location that exists but cannot be read.

Legacy (read-only reference, src/): the C# library page created the missing folder itself and then showed the empty page (LibraryPage.xaml.cs CheckShowcase lines 101-104 and the else branch of InitializeThemes, line 198, Directory.CreateDirectory(SMML.Location)); the C# cycling returned false quietly (Cycyling.cs Check line 25, Change line 79, Directory.Exists). The Rust port already moved the creation into the service's library maintenance (library_ops::maintain_with, create_dir_all, which the Portal asks for right after its first scan, D-11 of Phase 3: the service decides everything itself), so this plan keeps that one creator and makes the short window before it quiet: the Portal shows the empty library as the legacy page did, and cycling answers no themes as the legacy cycling did. No new text key, no UI change, no new decision.

Purpose: a fresh install's logs should hold warnings only for real problems, so the next Sandbox run and a user's log file are read without false alarms.

Output: one commit (the five files of files_modified); gitignored logs under target/vlog/ that the SUMMARY quotes. STATE.md is left to the quick workflow.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.claude/rules/rust.md
@.claude/rules/docs.md
@crates/sucrose-core/src/library.rs
@crates/sucrose-core/tests/library.rs
@apps/sucrose-portal/src/library/mod.rs

Large file, read by range only: apps/sucrose/src/service.rs (scan_cycle_themes at about line 8304, cycle_input at about 8336 with the WARN at 8353, cycle_wallpaper with the WARN at about 8417, the tests module from about line 9784, per_display_fleet at about 11983, InfoCollector and info_lines_during at about 12234-12276). Log-capture pattern to copy: the tests module of apps/sucrose-portal/src/ipc.rs (LogBuffer and captured, about lines 540-580).

Executor environment (from the coordinator):
- cargo is the Windows toolchain behind a WSL wrapper; it builds Windows binaries. Run every cargo test with -j 4 (os error 1455, the Windows commit limit) and write its output to a file under target/vlog/ (gitignored), then read the file; never re-run a long suite only to see its output.
- Before the commit: cargo fmt --all, cargo clippy --workspace --all-targets -- -D warnings (workspace lints include clippy unwrap_used: tests use expect). This plan adds no cfg arm and only std APIs that exist on every OS, so the Linux and macOS clippy legs of CI see the same code; no Linux harness run is needed.
- Text files are LF (the five files are i/lf w/lf). No /mnt path, Windows user path or real data path in committed files.
- Safety on the maintainer's machine: no screen capture, no synthesized input, no focus or minimize of other windows; no UAC, no install or uninstall, no HKLM write; the maintainer's real data (%APPDATA%\Sucrose, the library, the C# install, its tasks, registry keys and shortcuts) is read-only. This plan starts no app: every proof is a unit or integration test on per-process scratch roots. The sucrose package's integration tests, which the Task 3 gate runs as every plan's gate does, start scratch services and may place a wallpaper on the desktop for a moment; close nothing you did not start. No request to sucrose.soferity.com. Remote git only as GIT_TERMINAL_PROMPT=0 git -c credential.helper= ...; never push.
- Careful (coordinator note): a scratch SUCROSE_DATA_DIR service whose first start migrates from the C# folder stores the real C# library path as Library.Location. Tests here never migrate: SettingsHost::open(&dir, None) (no legacy root) and explicit scratch roots, so an empty Library.Location resolves to <scratch>/Library (sucrose-config Settings::library_location).

Planning-time observations (2026-12-16, HEAD 269d1689; they guide the work, the code decides it):
- Portal flow today: reload() spawns scan_library on the background executor; on_scanned logs the WARN on any io error and sets Phase::Failed (the LoadError page); on_scanned then calls request_maintenance (once per connection, maintain_sent); on_maintained reloads when showcase_copied > 0, corrupt_moved > 0 or phase == Failed. In the Sandbox log the WARN came 1 ms before "library loaded themes=0", the rescan after the maintenance created the folder.
- Service flow today: scan_cycle_themes (library::scan of settings.library_location(root)) returns the io error; cycle_input (ThemeCache, called after loop events, for the tray and the Portal) and cycle_wallpaper (the cycling timer and the tray's Change Wallpaper) each log tracing::warn!(%error, "cycling cannot read the library"). ThemeCache keys on library_stamp, which is None while the folder cannot be listed, so a missing folder is scanned once until it appears.
- Other library readers already treat NotFound quietly (clean.rs empty_folder and clear_library, the System sizes via .ok(), theme_ops remove_stale_staging); library_ops::maintain_with keeps WARN "the library folder cannot be created, nothing is maintained" when the creation fails. The service answers NOTHING_MAINTAINED when a library move runs, the library-ops thread cannot start or there is no data root.
- Other fresh-install WARNs in the same logs (six "legacy setting file read as defaults" lines of sucrose_config::legacy, "no wallpaper, the service waits in the tray") are not about the library folder and are out of scope.
- Gate baselines below were measured on this tree with comment lines filtered out (grep -v '^\s*//').

Planner contributions (orchestrator addendum): api-coverage, the detector (gsd-core bin/lib/api-coverage.cjs --json over this plan body, run with bun) returned detected false, so no COVERAGE.md is needed; no external API is integrated (the change is the handling of a local folder that does not exist); assumption-delta, not applicable (a quick task has no ROADMAP phase section, no identity model changes); schema-gate, no ORM schema files, skipped; security, threat_model below at ASVS level 1, block on high.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer, the shared rule in sucrose-core and the service's cycling scan: a library folder that does not exist yet gives no themes and no WARN</name>
  <files>crates/sucrose-core/src/library.rs, crates/sucrose-core/tests/library.rs, apps/sucrose/src/service.rs</files>
  <precondition>git status --short -- crates/sucrose-core/src/library.rs crates/sucrose-core/tests/library.rs apps/sucrose/src/service.rs apps/sucrose-portal/src/library/mod.rs docs/FEATURES.md prints nothing; otherwise stop and report what is uncommitted.</precondition>
  <behavior>
    - folder_missing is true for a scratch location that was never created and for one whose parent does not exist; library::scan errs for both
    - folder_missing is false for a location that is a regular file, although library::scan errs for it (whatever kind Windows gives the error)
    - cycle_input on a scratch data root without a Library folder returns Some(input) with no themes; scan_cycle_themes returns Ok with no themes; the captured log has no WARN or ERROR line and has "cycling finds no library folder yet"
    - with a file at <root>/Library, scan_cycle_themes returns Err and cycle_input logs exactly one WARN line, "cycling cannot read the library"
  </behavior>
  <reversibility rating="reversible">A log level and an early return; git revert of one commit restores the WARN.</reversibility>
  <action>
1. crates/sucrose-core/src/library.rs: add pub fn folder_missing(location: &Path, error: &io::Error) -> bool, #[must_use], right after scan. It is true only when error.kind() is io::ErrorKind::NotFound and fs::symlink_metadata(location) also fails with NotFound, so nothing, not even a link, is at the location. Doc comment: whether an error that scan returned for location means the library folder does not exist (yet); a location that holds a file, a link to nothing or a folder that cannot be listed exists and is not missing; it reads the file system once, so callers run it where they run the scan, never on a UI thread; legacy: the C# library page created a missing folder (LibraryPage.xaml.cs InitializeThemes) and the C# cycling returned quietly (Cycyling.cs Check and Change); here the service's library maintenance creates it. Why the second check: read_dir on a file reports NotADirectory on Linux and usually on Windows, but some Windows paths report ERROR_PATH_NOT_FOUND, which is NotFound too; the metadata check keeps a file where the folder should be a read failure on every OS. Extend the last sentence of scan's doc comment by one sentence: folder_missing tells a folder that does not exist yet from one that cannot be read.

2. crates/sucrose-core/tests/library.rs: add folder_missing to the sucrose_core::library import list and add the test folder_missing_is_true_only_when_nothing_is_at_the_location with Scratch::new("folder-missing"): (a) the never-created scratch.0.join("Library"): scan(..., &app_version()) is an Err and folder_missing of that error is true; (b) scratch.0.join("gone").join("Library"): the same; (c) fs::write of an empty file at scratch.0.join("file"): scan is an Err and folder_missing is false; (d) fs::create_dir of scratch.0.join("empty"): scan is Ok with no theme. Use expect and expect_err, never unwrap. Leave a_missing_location_is_an_error_and_an_empty_one_is_an_empty_scan as it is.

3. apps/sucrose/src/service.rs, scan_cycle_themes (about line 8304): take the location once (settings.library_location(root)) and match library::scan(&location, &app_version()): Ok keeps today's cycling::library_order call; an Err for which library::folder_missing(&location, &error) is true logs tracing::debug!(%error, "cycling finds no library folder yet") and returns Ok(Vec::new()); any other Err is returned as today, so cycle_input (about line 8353) and cycle_wallpaper (about line 8417) keep their tracing::warn!(%error, "cycling cannot read the library") unchanged. Do not log the location (it holds the user name); the io error text is what the WARN logs today. Add to scan_cycle_themes' doc comment: a library folder that does not exist yet (a fresh install, before the library maintenance the Portal asks for creates it) gives no themes with a debug line, as the legacy Cycyling.Check and Change returned quietly when Directory.Exists was false; an error is a location that exists but cannot be listed. Nothing else changes: ThemeCache keeps the empty list while the folder stays missing (library_stamp is None both times), and cycle_wallpaper with no themes reaches its existing INFO "cycling has nothing to change".

4. Tests in the service.rs tests module (use super::* is there). Add a level-aware capture helper next to info_lines_during; do not change InfoCollector, whose field-only lines other tests compare. Model the helper on captured in the apps/sucrose-portal/src/ipc.rs tests: tracing_subscriber::fmt() with with_writer over a shared Arc<Mutex<Vec<u8>>> buffer (a small MakeWriter/io::Write type like LogBuffer), with_ansi(false), without_time(), with_max_level(tracing::Level::TRACE), run under tracing::subscriber::with_default and returned as a String with the closure's value; each event is one line that names its level (WARN, DEBUG, ...). tracing-subscriber is already a dependency of the sucrose package. Two tests, both names starting with missing_library_folder so one filter runs them:
   - missing_library_folder_gives_cycling_no_themes_and_no_warning: let (fleet, _renderers, _logs, host, dir) = per_display_fleet(&[(D1, "main")], &both_monitors(), "cycling-library-missing"); assert dir.join("Library") does not exist; inside the capture call cycle_input(&host, &fleet, Some(&dir), &mut cycling::ThemeCache::default()) and scan_cycle_themes(host.settings(), &dir); assert the input is Some with input.themes empty, the scan is Ok and empty, no captured line contains WARN or ERROR, and the text contains "cycling finds no library folder yet"; remove dir at the end (let _ = std::fs::remove_dir_all(&dir)).
   - missing_library_folder_rule_keeps_the_cycling_warning_for_a_location_that_is_a_file: per_display_fleet with the name "cycling-library-file", write an empty file at dir.join("Library"), then inside the capture: scan_cycle_themes(host.settings(), &dir) is an Err for which library::folder_missing is false, and cycle_input with a fresh ThemeCache gives Some(input) with no themes; exactly one captured line contains WARN and it contains "cycling cannot read the library"; remove dir.
   per_display_fleet opens its settings with SettingsHost::open(&dir, None) under std::env::temp_dir with the process id, so the library is <dir>/Library and never the real profile. If the cycling module path differs (crate::cycling::ThemeCache), use what the module already imports.

5. Run the verify block. Do not commit yet: Task 3 commits the whole plan by pathspec.
  </action>
  <verify>
    <automated>mkdir -p target/vlog && cargo test -j 4 -p sucrose-core --test library folder_missing > target/vlog/261216-mos-core.log 2>&1; cargo test -j 4 -p sucrose --bin sucrose missing_library_folder > target/vlog/261216-mos-service.log 2>&1; grep -q 'test result: ok. 1 passed; 0 failed' target/vlog/261216-mos-core.log && grep -q 'test result: ok. 2 passed; 0 failed' target/vlog/261216-mos-service.log && test "$(grep -v '^\s*//' crates/sucrose-core/src/library.rs | grep -c 'pub fn folder_missing')" -ge 1 && test "$(grep -v '^\s*//' apps/sucrose/src/service.rs | grep -c 'library::folder_missing')" -ge 1 && test "$(grep -v '^\s*//' apps/sucrose/src/service.rs | grep -c 'tracing::debug!(%error, "cycling finds no library folder yet")')" -ge 1 && test "$(grep -v '^\s*//' apps/sucrose/src/service.rs | grep -c 'tracing::warn!(%error, "cycling cannot read the library")')" -ge 2</automated>
    Gate baselines (comment lines filtered, measured at planning time):
    - pub fn folder_missing in crates/sucrose-core/src/library.rs [HEAD=0 EXPECT>=1 @269d1689]
    - library::folder_missing in apps/sucrose/src/service.rs [HEAD=0 EXPECT>=1 @269d1689]
    - the DEBUG line tracing::debug!(%error, "cycling finds no library folder yet") in service.rs [HEAD=0 EXPECT>=1 @269d1689]
    - tracing::warn!(%error, "cycling cannot read the library") in service.rs [HEAD=2 EXPECT>=2 @269d1689 GUARD MUTATION: the WARN for a location that cannot be read removed from cycle_input or cycle_wallpaper, or turned into a DEBUG as well]
    - test result line "1 passed; 0 failed" in the core log [HEAD=absent EXPECT==1 UNPINNED] (a filter that matches no test prints 0 passed and fails the gate)
    - test result line "2 passed; 0 failed" in the service log [HEAD=absent EXPECT==1 UNPINNED]
  </verify>
  <done>library::folder_missing exists with its test; scan_cycle_themes answers no themes with the DEBUG line for a library folder that does not exist yet and returns the error otherwise; the two service tests prove no WARN for the missing folder and exactly one WARN for a file at the location; nothing is committed yet.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Expansion, the Portal shows the empty library without a WARN until the service's maintenance has reported, and scans again when it has</name>
  <files>apps/sucrose-portal/src/library/mod.rs</files>
  <behavior>
    - scan_library on a scratch location that was never created returns Err(ScanFailure::Missing); judge_scan of it with maintained false is ScanVerdict::NotCreatedYet, the captured log has no WARN or ERROR line and has "the library folder does not exist yet"
    - judge_scan of the same missing scan with maintained true is ScanVerdict::Unreadable with exactly one WARN line, "the library folder cannot be read"
    - scan_library on a location that is a regular file returns Err(ScanFailure::Unreadable); judge_scan with maintained false is ScanVerdict::Unreadable with exactly one WARN line
    - scan_library on an existing empty scratch folder is Ok; judge_scan is ScanVerdict::Loaded with no theme and no WARN line
  </behavior>
  <reversibility rating="reversible">Two fields, one enum pair and a branch in one file; git revert restores today's Failed page on a missing folder.</reversibility>
  <action>
1. ScanFailure: a private enum next to Scanned with Missing(io::Error) (library::folder_missing is true: the folder does not exist) and Unreadable(io::Error) (anything else). scan_library returns Result<Scanned, ScanFailure>: on a library::scan error it classifies with library::folder_missing(location, &error). scan_library runs on the background executor (reload spawns it), so the extra metadata read never runs on the GPUI thread, the rule the Scanned thumb_times comment states. reload's spawned closure and on_scanned's result parameter take the new type; no other caller exists.

2. ScanVerdict and judge_scan: a private enum with Loaded(Scanned), NotCreatedYet and Unreadable, and fn judge_scan(result: Result<Scanned, ScanFailure>, maintained: bool) -> ScanVerdict that also does the logging, so tests can capture it: Ok gives Loaded and logs nothing here (on_scanned keeps its INFO "library loaded"); Missing with maintained false logs tracing::debug!(%error, "the library folder does not exist yet, the library is empty until the service creates it") and gives NotCreatedYet; Missing with maintained true and every Unreadable log tracing::warn!(%error, "the library folder cannot be read") (today's line, moved here from on_scanned, same text) and give Unreadable. Do not log the location. Doc comment: until this connection's library maintenance has reported, a missing folder is one the service has not created yet (legacy: the C# library page created it and showed the empty page, LibraryPage.xaml.cs InitializeThemes); afterwards it is a real failure (a drive that is gone, a maintenance that could not create it, which logs its own WARN in the service). Add #[derive(Default)] to Scanned if the NotCreatedYet branch uses an empty Scanned.

3. LibraryView fields, both initialised to false in the constructor next to maintain_sent: maintained (doc: whether this connection's library maintenance has reported; until then a missing library folder is one the service has not created yet) and folder_missing (doc: the last scan found no library folder before the maintenance reported; the maintenance's report scans again). set_connected(false) sets maintained = false next to maintain_sent = false (a new connection brings a new maintenance); folder_missing is left as it is, so the next connection's report scans again.

4. on_scanned: match judge_scan(result, self.maintained). Loaded(scanned): today's Ok branch unchanged, plus folder_missing = false. NotCreatedYet: the page an empty Loaded gives (stop_preview, themes, thumb_times and preview_failed cleared, refilter, page clamped, Phase::Ready, request_page), which shows the existing Empty page (LibraryState::Empty, grid::empty with Change Library Location); sharing the Loaded code with an empty Scanned is fine, and whether the INFO "library loaded themes=0" line then also appears is left to the implementation (it is not a warning); set folder_missing = true. Unreadable: today's Err branch without its warn (now in judge_scan): themes cleared, refilter, Phase::Failed, folder_missing = false. The tail (request_maintenance, cx.emit(ScanFinished), cx.notify) stays as it is.

5. on_maintained: set self.maintained = true before anything else; the reload condition becomes report.showcase_copied > 0 || report.corrupt_moved > 0 || self.phase == Phase::Failed || self.folder_missing. Update its doc comment: the folder is scanned again when the maintenance changed it (themes copied or moved), when the first scan found no folder (the maintenance creates it, as the legacy library page did) or when the first scan failed. A folder still missing on that scan is then judged Unreadable: the WARN and the unreadable page with Try Again and Change Library Location, as today. reload keeps Phase::Ready during that rescan, so no skeleton or error flashes on a fresh install.

6. No new or changed text key, no layout change: the Empty and LoadError pages are the existing ones. The Phase::Failed doc ("The library folder cannot be read.") stays true.

7. Tests in library::tests (#[cfg(test)] mod tests, about line 1509): a capture helper like Task 1's (tracing-subscriber is a dependency of sucrose-portal; model it on captured in the ipc.rs tests; the capture is thread-local, which fits because judge_scan is synchronous). A per-process scratch root: std::env::temp_dir().join(format!("sucrose-portal-library-missing-{}-{name}", std::process::id())), removed before and after each test. Three tests, all names starting with missing_library_folder: missing_library_folder_before_the_maintenance_is_an_empty_library_without_a_warning (behavior 1), missing_library_folder_after_the_maintenance_is_unreadable_with_a_warning (behavior 2), missing_library_folder_rule_keeps_the_warning_for_a_location_that_is_a_file (behavior 3, and behavior 4 for an existing empty folder in the same test or a fourth one with the same prefix; if a fourth is added, the verify count becomes 4). Call scan_library(&location, mode, kind, "en") with a SortMode and SortKind value the existing tests of this module already use; assert with matches!, since Scanned has no Debug. Use expect, never unwrap.

8. Run the verify block. Do not commit yet.
  </action>
  <verify>
    <automated>mkdir -p target/vlog && cargo test -j 4 -p sucrose-portal --bin sucrose-portal missing_library_folder > target/vlog/261216-mos-portal.log 2>&1; grep -qE 'test result: ok\. [34] passed; 0 failed' target/vlog/261216-mos-portal.log && test "$(grep -v '^\s*//' apps/sucrose-portal/src/library/mod.rs | grep -c 'tracing::warn!(%error, "the library folder cannot be read")')" -ge 1 && test "$(grep -v '^\s*//' apps/sucrose-portal/src/library/mod.rs | grep -c 'the library folder does not exist yet')" -ge 1 && test "$(grep -v '^\s*//' apps/sucrose-portal/src/library/mod.rs | grep -c 'library::folder_missing')" -ge 1 && test "$(grep -v '^\s*//' apps/sucrose-portal/src/library/mod.rs | grep -c 'self.folder_missing')" -ge 2</automated>
    Gate baselines (comment lines filtered, measured at planning time):
    - tracing::warn!(%error, "the library folder cannot be read") in apps/sucrose-portal/src/library/mod.rs [HEAD=1 EXPECT>=1 @269d1689 GUARD MUTATION: the WARN removed for every scan error, so a folder that cannot be read goes quiet too]
    - the text "the library folder does not exist yet" in mod.rs [HEAD=0 EXPECT>=1 @269d1689] (the DEBUG line; tests may repeat it)
    - library::folder_missing in mod.rs [HEAD=0 EXPECT>=1 @269d1689]
    - self.folder_missing in mod.rs [HEAD=0 EXPECT>=2 @269d1689] (set in on_scanned, read in on_maintained)
    - test result line of the filter: 3 or 4 passed, 0 failed [HEAD=absent EXPECT==1 UNPINNED]
  </verify>
  <done>The Portal's scan of a library folder that does not exist yet, before the maintenance reported, gives the Empty page and a DEBUG line only; the maintenance's report scans again; a folder still missing then, or a location that is a file, gives today's WARN and unreadable page; the Portal tests pass; nothing is committed yet.</done>
</task>

<task type="auto">
  <name>Task 3: Expansion, FEATURES rows, the full gates of the three packages and one commit by pathspec</name>
  <files>docs/FEATURES.md</files>
  <precondition>Tasks 1 and 2 verified: target/vlog/261216-mos-core.log, 261216-mos-service.log and 261216-mos-portal.log end with passing test result lines.</precondition>
  <action>
1. docs/FEATURES.md, row "Pagination, adaptive layout (margin, max per row)" (about line 99): after the sentence that ends "Change Library Location joins them with the settings pages." add one sentence: a library folder that does not exist yet (a fresh install, before the first theme) is the empty library, not an unreadable one, and is logged at debug level; the service's library maintenance, which the Portal asks for after its first scan, creates it, as the legacy library page did (LibraryPage.xaml.cs InitializeThemes and CheckShowcase call Directory.CreateDirectory), and the Portal scans again when the maintenance reports; a folder still missing then, or a location that exists but cannot be listed (a file, a broken link, no permission), keeps the warning and the unreadable page (quick 261216-mos). Keep the row's status cell as it is.

2. docs/FEATURES.md, row "Wallpaper cycling (interval, random/sequential, exclusions)" (about line 153): at the end of its Rust description cell, before the status cell, add one sentence: a library folder that does not exist yet gives cycling no themes with a debug line instead of a warning, as the legacy Cycyling.Check and Change returned quietly when Directory.Exists was false; a location that exists but cannot be listed keeps the warning "cycling cannot read the library" (quick 261216-mos). Keep the status cell. Both edits keep the table one row per line, LF, no path of this machine.

3. Gates from the repository root, each with output in target/vlog/ and an appended exit line:
   - cargo fmt --all, then cargo fmt --all --check (must print nothing).
   - cargo clippy --workspace --all-targets -- -D warnings > target/vlog/261216-mos-clippy.log 2>&1; echo "clippy-exit=$?" >> target/vlog/261216-mos-clippy.log.
   - cargo test -j 4 --no-fail-fast -p sucrose-core -p sucrose-portal -p sucrose > target/vlog/261216-mos-test.log 2>&1; echo "test-exit=$?" >> target/vlog/261216-mos-test.log. This takes several minutes (the sucrose integration tests start scratch services); give the command a long timeout and read the log instead of re-running it. Sum the passed, failed and ignored counts of all test result lines for the SUMMARY.
   - If a test fails: decide from the log whether this plan caused it (a test that expected the old Failed phase or the old WARN for a missing folder: fix the test only when its old expectation is exactly the behaviour this plan changes, and say so in the SUMMARY) or it is unrelated (a desktop-state test): re-run that one test once on its own; if it still fails, report it with its log lines and any earlier SUMMARY or STATE record of the same failure, and treat it as blocking unless that evidence shows it predates this plan.

4. Commit by pathspec, exactly the five files: git add crates/sucrose-core/src/library.rs crates/sucrose-core/tests/library.rs apps/sucrose/src/service.rs apps/sucrose-portal/src/library/mod.rs docs/FEATURES.md, then git commit with those paths only (no add -A, no commit -a; other quick items of this batch share the working tree). Message in English: fix(quick-261216-mos): no warning while the library folder does not exist yet, with a body saying that the Portal shows the empty library and cycling finds no themes until the service's library maintenance creates the folder (legacy LibraryPage InitializeThemes, Cycyling Check and Change), and that a folder still missing after the maintenance or a location that cannot be listed keeps the warnings. Never push. Run git show --stat HEAD and git ls-files --eol for the five files (all i/lf w/lf).

5. Not run here, for the SUMMARY: macOS and Linux tests and clippy (CI after the maintainer pushes; no cfg arm was added); a fresh-install run in Windows Sandbox (the next Sandbox UAT reads the two log lines: the Portal's DEBUG line only shows at the debug level, and the WARN lines named in the objective must be gone from the Portal and Service logs).
  </action>
  <verify>
    <automated>cargo fmt --all --check && grep -q '^clippy-exit=0$' target/vlog/261216-mos-clippy.log && grep -q '^test-exit=0$' target/vlog/261216-mos-test.log && test "$(grep -c 'test result: FAILED' target/vlog/261216-mos-test.log)" -eq 0 && test "$(grep -c 'test result: ok' target/vlog/261216-mos-test.log)" -gt 0 && test "$(grep -c '261216-mos' docs/FEATURES.md)" -ge 2 && NAMES="$(git show --name-only --format= HEAD)" && CHANGED="$(printf '%s\n' "$NAMES" | sort | tr '\n' ' ')" && test "$CHANGED" = "apps/sucrose-portal/src/library/mod.rs apps/sucrose/src/service.rs crates/sucrose-core/src/library.rs crates/sucrose-core/tests/library.rs docs/FEATURES.md " && DIFF="$(git show HEAD)" && test "$(printf '%s' "$DIFF" | grep -c $'\r')" -eq 0</automated>
    Gate baselines:
    - quick id 261216-mos in docs/FEATURES.md [HEAD=0 EXPECT>=2 @269d1689] (one sentence in each of the two rows)
    - the five files of files_modified among the files of the HEAD commit, and nothing else [HEAD=0 EXPECT==5 @269d1689 GUARD MUTATION: a git add -A that sweeps another batch item's work or target/ into the commit] (the gate compares the sorted file list of the commit with exactly these five paths)
    - test result: FAILED lines in the test log [HEAD=absent EXPECT==0 UNPINNED]; test result: ok lines [HEAD=absent EXPECT>0 UNPINNED]
    - clippy-exit=0 line in the clippy log [HEAD=absent EXPECT==1 UNPINNED]
    - test-exit=0 line in the test log [HEAD=absent EXPECT==1 UNPINNED]
    - carriage returns in the HEAD commit's diff [HEAD=0 EXPECT==0 @269d1689 GUARD MUTATION: an editor writing CRLF into an LF file]
  </verify>
  <done>Both FEATURES rows say the new behaviour with the quick id; fmt, clippy -D warnings and the tests of sucrose-core, sucrose-portal and sucrose pass with the totals logged; one commit holds exactly the five files, LF, not pushed; the not-run list is ready for the SUMMARY.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| file system to the library scan | The library location comes from the settings (a user-chosen folder or the data folder's Library); what is there (nothing, a folder, a file, a link) decides the log level and the page |
| service to Portal (LibraryMaintained) | The Portal trusts the service's report to know that the folder had its chance to be created |
| log files | Portal and Service logs are shared by users in reports; a log line must not carry the library path (it holds the user name) |
| tests on the maintainer's machine | Tests create and delete folders; the maintainer's real %APPDATA%\Sucrose and library must stay untouched |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261216-mos-01 | Repudiation | Portal judge_scan, service scan_cycle_themes (a real failure hidden at DEBUG) | medium | mitigate | Only NotFound with nothing at the location is quiet, and in the Portal only until this connection's maintenance reported; a folder still missing after it, a file, a broken link or a permission error keep the WARN (tests in Tasks 1 and 2, and the WARN-count gates of their verify blocks); the service's own WARN when it cannot create the folder is unchanged |
| T-261216-mos-02 | Tampering | library::folder_missing (a link or junction placed at the location) | low | mitigate | fs::symlink_metadata sees the link itself, so any entry at the location, also a link to nothing, counts as existing and keeps the WARN; the scan's own link rules are unchanged |
| T-261216-mos-03 | Information disclosure | the new DEBUG lines | low | mitigate | They log the io error text only, as the existing WARN lines do, never the location path |
| T-261216-mos-04 | Tampering | the maintainer's real data during tests | medium | mitigate | Per-process scratch roots under std::env::temp_dir, injected data roots, SettingsHost::open(dir, None) with no legacy root (no migration of the C# library path), removed after each test; no app run |
| T-261216-mos-05 | Denial of service | GPUI thread blocked by disk access | low | mitigate | folder_missing runs inside scan_library on the background executor; on_scanned and judge_scan only read values |
| T-261216-mos-SC | Tampering | npm/pip/cargo installs | high | mitigate | No install: no new crate, Cargo.toml and Cargo.lock untouched (the commit gate allows exactly the five files); tracing-subscriber is already a dependency of both apps |
</threat_model>

<verification>
- target/vlog/261216-mos-core.log: folder_missing_is_true_only_when_nothing_is_at_the_location passed.
- target/vlog/261216-mos-service.log: the two missing_library_folder service tests passed (no WARN for a missing folder, exactly one WARN for a file at the location).
- target/vlog/261216-mos-portal.log: the missing_library_folder Portal tests passed (empty library without a WARN before the maintenance, WARN after it, WARN for a file).
- target/vlog/261216-mos-clippy.log clippy-exit=0; cargo fmt --all --check clean; target/vlog/261216-mos-test.log test-exit=0 with no FAILED line for sucrose-core, sucrose-portal and sucrose.
- docs/FEATURES.md: the library page row and the cycling row each carry one sentence tagged quick 261216-mos.
- One commit with exactly the five files, LF, not pushed. Not run locally: macOS and Linux (CI), the fresh-install Sandbox run (next UAT).
</verification>

<success_criteria>
While the library folder does not exist yet, neither the Portal nor the service logs a WARN about it: the Portal shows the empty library and the service's cycling finds no themes, each with a DEBUG line at most, until the service's library maintenance creates the folder as the legacy library page did; a folder that is still missing after that maintenance, or a location that exists but cannot be read, keeps its WARN and the Portal's unreadable page. Tests on scratch roots prove both cases in both processes, the three packages pass fmt, clippy and their tests, and the change is one commit of five files.
</success_criteria>

<output>
Create .planning/quick/261216-mos-fresh-install-no-warn-from-the-portal-or-the-service-while-t/261216-mos-SUMMARY.md when done: the legacy grounding (LibraryPage.xaml.cs lines 101-104 and 198, Cycyling.cs lines 25 and 79), the commit hash, the new tests and their results, the test totals of the three packages, the clippy and fmt results, any test adjusted because it expected the old behaviour, and the not-run list (macOS and Linux in CI, the fresh-install Sandbox run in the next UAT).
</output>

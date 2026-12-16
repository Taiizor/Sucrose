---
phase: quick-261216-mou
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose/tests/common/mod.rs
  - apps/sucrose/tests/portal.rs
autonomous: true
requirements: [SVC-03, SVC-02]  # both Complete; this hardens the test harness of the update check (SVC-03) and Discord (SVC-02), the status does not change
requirements-completed: []

must_haves:
  truths:
    - "Every service started through TestService::start_migrated (and the new TestService::start_migrated_from) starts on a Setting/Sucrose.json that the harness wrote before the process started: the classic settings migrated with the same sucrose_config::migrate::migrate and keep_legacy_library calls the service's own first start runs, then Update.Auto false, General.ConsentAnswered true, General.TelemetryData false, General.ExceptionData false and Hook.DiscordConnect false, then the test's overrides; so no such run starts an automatic update check, an Update post, the telemetry module or a Discord try unless a test passes an override on purpose"
    - "A non-ignored test that runs on every OS proves the written file from a fake classic folder (all four switches on) in a per-process folder outside the repository: the five quiet keys hold, a migrated value that is not one of them (Portal.LibraryPagination 12, General.AppVisible false) and the classic library kept by its path survive, the file parses with sucrose_config::model::Settings::from_slice into those typed values, and an override (Update.Auto true, Portal.LibraryPagination 20) wins while the other quiet keys stay"
    - "A non-ignored Windows test starts the real service from such a fake classic folder through TestService::start_migrated_from and reads its Service log: outcome=Loaded (the service read the harness file, it did not migrate by itself), module off for update, telemetry and discord, and no update automatic check line"
    - "The maintainer's real data stays read-only: the new non-ignored tests read only the fake classic folder; only the ignored start_migrated path reads the real C# Setting folder (read-only, as before); the executor runs no ignored test"
    - "No product code, flag, CLI switch or setting is added or changed: the commits of this item touch only apps/sucrose/tests/common/mod.rs and apps/sucrose/tests/portal.rs"
    - "The IPC Discord step the old start_migrated sent after the endpoint opened, and the portal.rs test that proved it, are gone, and no doc comment still says the migrated start has no settings file or turns Discord off over IPC"
  artifacts:
    - path: apps/sucrose/tests/common/mod.rs
      provides: "write_migrated_settings (migrate + keep_legacy_library + quiet keys + overrides into <dir>/Setting/Sucrose.json), TestService::start_migrated_from (any classic folder) and TestService::start_migrated(name, overrides) (this machine's classic folder)"
      contains: "pub fn write_migrated_settings("
    - path: apps/sucrose/tests/portal.rs
      provides: "a_migrated_start_writes_the_quiet_keys_over_the_classic_settings (every OS) and a_migrated_start_starts_no_update_check_telemetry_or_discord (Windows), the fake classic folder helper, and the updated a_loop_change_reaches_the_running_renderer call and doc"
      contains: "fn a_migrated_start_starts_no_update_check_telemetry_or_discord"
  key_links:
    - from: apps/sucrose/tests/common/mod.rs
      to: crates/sucrose-config/src/migrate.rs
      via: "write_migrated_settings calls sucrose_config::migrate::migrate(<classic>/Setting, <classic>) and keep_legacy_library(settings, <classic>, <scratch data dir>), the pair the service's load_settings runs on a first start"
    - from: apps/sucrose/tests/common/mod.rs
      to: apps/sucrose/src/service.rs
      via: "spawn_on sets SUCROSE_DATA_DIR to the scratch folder; the service opens the written Setting/Sucrose.json (LoadOutcome::Loaded) and decides Update.Auto (the update automatic check branch near service.rs:2901), TelemetryHost::start and the Discord module from it before any IPC client connects"
    - from: apps/sucrose/tests/portal.rs
      to: apps/sucrose/tests/common/mod.rs
      via: "the two new tests call common::write_migrated_settings and TestService::start_migrated_from; a_loop_change_reaches_the_running_renderer calls TestService::start_migrated with an empty override object"
---

<objective>
Make every service the test harness starts from the maintainer's migrated classic settings (TestService::start_migrated, used by the ignored desktop test a_loop_change_reaches_the_running_renderer) run with Update.Auto off, the consent answered with statistics and exception reports off, and Discord off, unless the test asks otherwise through an overrides argument. Do it in the harness only, by writing the scratch Setting/Sucrose.json before the service starts (the --set pattern of xtask synth-library, done in the harness), and prove it with non-ignored tests.

Purpose: 05-82-SUMMARY and 05-98-SUMMARY (open finding of 05-82) record that start_migrated starts the service on an empty scratch folder, so the service migrates the maintainer's own Update.Auto, TelemetryData and ExceptionData and can start an automatic update check (and an Update post, Online and Analytic posts to sucrose.soferity.com from a scratch installation ID) at start. The existing IPC step after the endpoint opens comes too late: the service decides the update check and the telemetry module from the settings it opens at start (apps/sucrose/src/service.rs, the update automatic check branch and TelemetryHost::start right after it), before any client can connect. The maintainer rejects test-only app switches, so the fix lives in the harness.

Output: two commits (Task 1, Task 2) touching only apps/sucrose/tests/common/mod.rs and apps/sucrose/tests/portal.rs; logs under target/vlog/ (gitignored) that the SUMMARY quotes. STATE.md is left to the quick workflow.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.claude/rules/rust.md
@apps/sucrose/tests/common/mod.rs

Read these ranges, not the whole files (portal.rs is over 6,000 lines):
- apps/sucrose/tests/portal.rs lines 1-35 (imports), 1238-1300 (a_loop_change_reaches_the_running_renderer, the only caller of start_migrated), 6570-6600 (the_test_harness_turns_discord_off and the IPC Discord harness test after it)
- apps/sucrose/src/service.rs lines 9222-9290 (load_settings, settle_library, settle_privacy: what a first start does after it opens the settings) and 2890-2910 (the update automatic check at start and TelemetryHost::start)
- crates/sucrose-config/src/migrate.rs lines 120-135 (migrate) and 258-272 (keep_legacy_library); crates/sucrose-config/src/model.rs lines 764-786 (Settings::from_slice, Settings::to_bytes)
- crates/sucrose-core/src/paths.rs lines 62-72 (legacy_data_dir: the C# folder, read-only, ignores SUCROSE_DATA_DIR)
- .planning/phases/05-m4-product-features/05-82-SUMMARY.md line 135 and 05-98-SUMMARY.md line 247 (the finding)

Planning-time facts (HEAD 269d1689):
- common/mod.rs: TestService::start_in writes a base Sucrose.json with Hook.DiscordConnect false and Update.Auto false merged with overrides by the private fn merged (section by section, key by key); consent stays unanswered there (Settings::default), which already sends nothing, so start, start_logging and start_at are not changed. start_migrated(name) creates an empty scratch folder, calls spawn_on, then sends SettingChange::DiscordConnect(false) over IPC through a TestService method that only start_migrated and one portal.rs harness test use.
- service.rs: with no Sucrose.json, load_settings migrates (LoadOutcome::Migrated), settle_library keeps the C# library by its path (keep_legacy_library), settle_privacy creates the installation ID and marks the consent answered from the classic files only when both data switches are off. With a Sucrose.json present the outcome is Loaded: settle_library does nothing (the harness has already applied keep_legacy_library) and settle_privacy only creates the ID. The settings log line carries outcome=Loaded or outcome=Migrated. With Update.Auto off the service logs module off name="update"; TelemetryHost::start logs module off name="telemetry" when neither statistics nor reports may be sent; Discord off logs module off name="discord" (the_test_harness_turns_discord_off waits up to 20 s for it).
- Classic setting files are JSON objects with a Properties object (the service.rs unit test a_first_start_into_another_data_folder_keeps_the_csharp_library writes Library.json as {"Properties": {"Selected": "Some Theme"}}). Keys used here: General.json TelemetryData, ExceptionData, AppVisible (migrate defaults: true, true, true); Hook.json DiscordConnect (default true); Update.json Auto (default true); Portal.json LibraryPagination (default 30). A missing file reads as its defaults at once (no retry pause).
- Settings::from_slice turns an invalid value into the legacy default (so a string "false" for Update.Auto would read as true); the typed parse in the new test guards that.
- sucrose-config, sucrose-core and serde_json are normal dependencies of the sucrose package, so its integration tests can use them; sucrose_config::migrate and sucrose_config::model are public modules.
- Sibling helpers checked: no other test or xtask path starts the service on a folder without a settings file (TestService::start, start_logging and start_at write one; xtask synth-library writes prepared settings; the service.rs child test only calls load_settings). Only start_migrated needs the change.
- apps/sucrose/tests/common/mod.rs and portal.rs are i/lf w/lf; write LF.

Executor environment and safety (from the coordinator):
- cargo is the Windows toolchain behind a WSL wrapper; run it from the repository root. Use -j 4 on every cargo build, clippy and test (os error 1455, the Windows commit limit). Redirect test and clippy output to a file under target/vlog/ and read the file instead of re-running.
- Before the SUMMARY: cargo fmt --all, cargo clippy --workspace --all-targets -- -D warnings. No cfg arm is added, so Linux and macOS clippy see the same code; CI checks them after the maintainer pushes (record as not run locally).
- No screen capture, no synthesized input, no focus or minimize of other windows; no UAC, no install or uninstall, no HKLM writes. The maintainer's real data (%APPDATA%\Sucrose, the library, the C# install, its tasks, registry keys and shortcuts) is read-only. Do not run any ignored test: a_loop_change_reaches_the_running_renderer plays the maintainer's selected Video theme on the real desktop from the real C# settings and library. The non-ignored tests of this plan start a scratch service with no wallpaper, no tray icon and no window, as the other harness tests do.
- No writes to sucrose.soferity.com; remote git only as GIT_TERMINAL_PROMPT=0 git -c credential.helper= ...; never push. Commit by pathspec (git add of the two files, no add -A, no commit -a); every commit message of this item names 261216-mou (for example test(261216-mou): ...), the last gate reads the files of those commits.

Planner contributions: api-coverage, the detector over this plan body returned no integration (no external API is integrated; the change keeps the harness from reaching one), so no COVERAGE.md; assumption-delta, not applicable (a quick task has no ROADMAP phase section; no identity model changes); schema gate, no ORM schema files; security, threat_model below at ASVS level 1, block on high. No package is installed. No user-visible text or translation key changes. No sentence of docs/FEATURES.md, docs/DECISIONS.md, docs/ARCHITECTURE.md or docs/GPUI.md names this harness (git grep over docs found no reference), so no doc file changes; the code comments that describe the old start are rewritten in Task 2.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Tracer, the harness writes the quiet migrated settings before the start, and a Windows test proves the service starts no update check, telemetry or Discord from them</name>
  <files>apps/sucrose/tests/common/mod.rs, apps/sucrose/tests/portal.rs</files>
  <precondition>git status --short -- apps/sucrose/tests prints nothing (another item of the batch may have changed other files; these two must be clean), and no sucrose.exe started by an earlier run of this checkout is still running (Windows locks it; do not kill a process you did not start, ask instead).</precondition>
  <reversibility rating="reversible">Test-harness code only; reverting one commit restores the old start.</reversibility>
  <action>
1. In apps/sucrose/tests/common/mod.rs add a public free function write_migrated_settings(dir: &Path, legacy_root: &Path, overrides: &Value). It builds the settings the service's own first start would migrate into the data folder dir: sucrose_config::migrate::migrate(&legacy_root.join("Setting"), legacy_root), then sucrose_config::migrate::keep_legacy_library(&mut settings, legacy_root, dir) (the same pair as load_settings plus settle_library in apps/sucrose/src/service.rs). It turns them into a serde_json Value through Settings::to_bytes and serde_json::from_slice, merges a quiet object with the existing private merged function, then merges overrides the same way, creates dir/Setting and writes Sucrose.json with serde_json::to_vec_pretty, as start_in does. The quiet object is exactly: General with ConsentAnswered true, TelemetryData false and ExceptionData false; Hook with DiscordConnect false; Update with Auto false. Use expect with a message that says why on the encode, parse, create and write steps, as the rest of the harness does. Doc comment (English): it writes the classic settings as the service would migrate them, with the update check, the data question (answered, statistics and reports off) and Discord off, so a scratch service never checks for updates, posts anything or looks for the maintainer's Discord by itself (SVC-03, SVC-02, D-42); the file is written before the start because the service decides the update check and the telemetry module from the settings it opens at start, before any client connects; the service then logs outcome=Loaded, not Migrated, so a test about the migration itself cannot use it (the service.rs and privacy.rs unit tests cover that); an override may turn a key back on, only on purpose; it reads legacy_root and never writes there.

2. Add TestService::start_migrated_from(name: &str, legacy_root: &Path, overrides: &Value) -> Self (public): the scratch folder is the CARGO_TARGET_TMPDIR/portal/name folder start_migrated uses today (removed first when it exists, then created), write_migrated_settings(&dir, legacy_root, overrides), then spawn_on(dir, None). No IPC step. Doc comment: starts the service on the classic settings of legacy_root as write_migrated_settings writes them; a test passes a fake classic folder, start_migrated passes the C# folder of this machine. Leave start_migrated itself and its callers for Task 2.

3. In apps/sucrose/tests/portal.rs add a private helper that creates a fake classic folder for one test: std::env::temp_dir() joined with sucrose-harness-{name}-{std::process::id()} (outside the repository and unique per process; removed first when it exists), with a Library folder and a Setting folder holding General.json {"Properties": {"TelemetryData": true, "ExceptionData": true, "AppVisible": false}}, Hook.json {"Properties": {"DiscordConnect": true}}, Update.json {"Properties": {"Auto": true}} and Portal.json {"Properties": {"LibraryPagination": 12}}; no Library.json, so nothing is selected and no wallpaper plays, and AppVisible false keeps the tray icon away in a non-ignored run. Every switch the harness must turn off is on here, so the test fails if the harness ever passes a classic value through. Return the folder path.

4. Add the test a_migrated_start_starts_no_update_check_telemetry_or_discord next to the_test_harness_turns_discord_off, with a doc comment (the harness writes the quiet keys over migrated classic settings before the start, so the service starts no update check, no telemetry and no Discord; proven on a fake classic folder with every switch on, because start_migrated itself reads the maintainer's settings and plays a real wallpaper). It returns early through service_runs like its neighbours. It creates the fake classic folder, starts TestService::start_migrated_from with a scratch name such as harness-migrated-quiet and an empty override object, waits with common::wait_for_service_log for the line module off name="discord" (20 s; portal.rs has another function of the same name, so call the common one by path as the neighbour test does), and asserts on that log: it contains outcome=Loaded and not outcome=Migrated (the service read the harness file; a file it rejected as corrupt would make it migrate the classic switches); it contains module off name="update" and module off name="telemetry"; it does not contain update automatic check, module started name="telemetry" or discord connected. Also assert service.settings_file() has Update.Auto false and General.ConsentAnswered true. Drop the service, then remove the fake folder (best effort).

5. Run the Task 1 verify command (it writes target/vlog/261216-mou-t1.txt; read the file). If the test fails, read the service log under target/tmp/portal/harness-migrated-quiet/Log (the CARGO_TARGET_TMPDIR of the sucrose package) before changing anything; a missing module off line may only mean a different log text, so check the text in apps/sucrose/src/modules.rs and service.rs instead of weakening an assertion. Then cargo fmt --all and commit the two files by pathspec with a message that names 261216-mou, for example test(261216-mou): the harness writes the quiet migrated settings before the service starts.
  </action>
  <verify>
    <automated>mkdir -p target/vlog && { cargo test -j 4 -p sucrose --test portal -- --exact a_migrated_start_starts_no_update_check_telemetry_or_discord --nocapture > target/vlog/261216-mou-t1.txt 2>&1; echo "exit=$?" >> target/vlog/261216-mou-t1.txt; } && grep -q '^exit=0$' target/vlog/261216-mou-t1.txt && grep -q 'test a_migrated_start_starts_no_update_check_telemetry_or_discord ... ok' target/vlog/261216-mou-t1.txt && test "$(grep -c 'a_migrated_start_starts_no_update_check_telemetry_or_discord: skipped' target/vlog/261216-mou-t1.txt)" -eq 0 && test "$(grep -vE '^s*//' apps/sucrose/tests/common/mod.rs | grep -c 'pub fn write_migrated_settings(')" -eq 1 && test "$(grep -vE '^s*//' apps/sucrose/tests/common/mod.rs | grep -c 'pub fn start_migrated_from(')" -eq 1 && test "$(grep -vE '^s*//' apps/sucrose/tests/common/mod.rs | grep -c 'keep_legacy_library')" -ge 1 && test "$(grep -vE '^s*//' apps/sucrose/tests/common/mod.rs | grep -cE '"ConsentAnswered": *true')" -eq 1</automated>
    Gate baselines measured at planning time:
    - test line a_migrated_start_starts_no_update_check_telemetry_or_discord ... ok in t1.txt [HEAD=absent EXPECT==1 @269d1689]
    - skipped line of that test in t1.txt [HEAD=absent EXPECT==0 @269d1689 GUARD MUTATION: the test returns early through service_runs on Windows and proves nothing]
    - non-comment pub fn write_migrated_settings( in common/mod.rs [HEAD=0 EXPECT==1 @269d1689]
    - non-comment pub fn start_migrated_from( in common/mod.rs [HEAD=0 EXPECT==1 @269d1689]
    - non-comment keep_legacy_library in common/mod.rs [HEAD=0 EXPECT>=1 @269d1689 GUARD MUTATION: the harness skips the library step and the migrated wallpaper is looked up in the empty scratch library]
    - non-comment "ConsentAnswered": true in common/mod.rs [HEAD=0 EXPECT==1 @269d1689]
  </verify>
  <done>write_migrated_settings and TestService::start_migrated_from exist in the harness; on Windows the real service started from a fake classic folder with every switch on logs outcome=Loaded, module off for update, telemetry and discord, and no update automatic check; the test passed by name and was not skipped; one commit naming 261216-mou with the two test files.</done>
</task>

<task type="auto">
  <name>Task 2: Expansion, start_migrated takes overrides and uses the new path, the old IPC Discord step goes, a cross-OS test proves the file and the overrides, full gates</name>
  <files>apps/sucrose/tests/common/mod.rs, apps/sucrose/tests/portal.rs</files>
  <precondition>Task 1 is committed: git log -1 --format=%s names 261216-mou and git status --short -- apps/sucrose/tests prints nothing.</precondition>
  <reversibility rating="reversible">Test-harness code only; reverting one commit restores the old start and the removed harness test.</reversibility>
  <behavior>
    - a_migrated_start_writes_the_quiet_keys_over_the_classic_settings, every OS, no service started: write_migrated_settings into a data folder inside the fake classic folder with an empty override object gives a Sucrose.json whose Update.Auto is false, Hook.DiscordConnect false, General.ConsentAnswered true, General.TelemetryData false, General.ExceptionData false, Portal.LibraryPagination 12, General.AppVisible false, and Library.Location equal to the fake folder's Library path as a string; sucrose_config::model::Settings::from_slice of the same bytes gives update.auto false, hook.discord_connect false, general.consent_answered true, general.telemetry_data false, general.exception_data false and portal.library_pagination 12.
    - Same test, second write with overrides Update.Auto true and Portal.LibraryPagination 20: Update.Auto true and LibraryPagination 20, while Hook.DiscordConnect stays false and General.ConsentAnswered stays true.
  </behavior>
  <action>
1. Write the cross-OS test of the behavior block first in apps/sucrose/tests/portal.rs, next to the Task 1 test, using the Task 1 fake classic folder helper (another name, so the two tests never share a folder) and remove the folder at its end (best effort). It calls common::write_migrated_settings directly and reads dir/Setting/Sucrose.json; it does not call service_runs, because it starts no service, so it also runs on Linux and macOS in CI. Doc comment: it proves the file write_migrated_settings makes from classic settings with every switch on, and that an override wins only for the key it names. Run it with the verify command's test filter before the rest of this task (it passes against Task 1's function; that run is the behavior check of the harness function, there is no product code to turn red).

2. Change start_migrated to pub fn start_migrated(name: &str, overrides: &Value) -> Self: it takes the C# folder of this machine from sucrose_core::paths::legacy_data_dir() (expect with a message that this OS reports a config directory) and returns TestService::start_migrated_from(name, &that folder, overrides). Rewrite its doc comment: the harness writes the scratch settings from this machine's classic settings (read-only) through write_migrated_settings, with the update check, the data question (answered, both switches off) and Discord off unless overrides turn one on on purpose; the service plays the Video theme they select, a real wallpaper on the desktop, so only an ignored test that says so may use it. Drop the old sentence about starting without a settings file and the old comment about turning the module off once the endpoint answers.

3. Remove the TestService method that sent SettingChange::DiscordConnect(false) over IPC and waited for the Changed event (the old start_migrated was its only harness caller), and remove the portal.rs test that proved that method on a harness service (the one whose doc comment starts with The way TestService::start_migrated turns Discord off before the module's first try: over IPC). The new tests replace it: Discord is off in the file before the start, so the module never starts. Drop any import that only the removed code used (clippy -D warnings flags it); keep everything else in place.

4. Update the one caller: a_loop_change_reaches_the_running_renderer in portal.rs passes an empty override object (&json!({})) as the new second argument. Rewrite the sentence of its doc comment that says the scratch folder starts without a settings file and the service migrates by itself: the harness writes the scratch settings from the maintainer's legacy settings (read-only) with the update check, the data switches and Discord off, and the service plays the Video theme they select; keep the rest of that comment (a real wallpaper on the desktop, runs only when asked for with --include-ignored, the service is stopped when it ends) and the ignore attribute unchanged. Do not run this ignored test.

5. cargo fmt --all, then the Task 2 verify command: it runs clippy on the workspace and every test of the sucrose package (no-fail-fast; output in target/vlog/261216-mou-tests.txt, several minutes, give it a long timeout and read the file). The package's non-ignored desktop tests start scratch services and place wallpapers briefly, as in every plan; close nothing you did not start. If a test fails, decide from the log whether this change caused it (a harness test, a binary that no longer compiles) or not; re-run an unrelated failure once alone (the 05-98 SUMMARY names two known load-sensitive tests: a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once and system_clear_cache_empties_the_cache_and_keeps_web_data_and_properties) and report it with its log lines if it fails again.

6. Commit the two files by pathspec with a message that names 261216-mou, for example test(261216-mou): start_migrated writes the quiet settings and takes overrides. For the SUMMARY: the two new tests and their results, the removed harness test and method, the total passed, failed and ignored counts of the sucrose package, and the not-run list (the ignored desktop tests by design; Linux and macOS clippy and tests left to CI after the maintainer pushes).
  </action>
  <verify>
    <automated>cargo fmt --all --check && { cargo clippy -j 4 --workspace --all-targets -- -D warnings > target/vlog/261216-mou-clippy.txt 2>&1; echo "exit=$?" >> target/vlog/261216-mou-clippy.txt; } && grep -q '^exit=0$' target/vlog/261216-mou-clippy.txt && { cargo test -j 4 -p sucrose --no-fail-fast > target/vlog/261216-mou-tests.txt 2>&1; echo "exit=$?" >> target/vlog/261216-mou-tests.txt; } && grep -q '^exit=0$' target/vlog/261216-mou-tests.txt && test "$(grep -c 'test result: FAILED' target/vlog/261216-mou-tests.txt)" -eq 0 && test "$(grep -c 'test result: ok' target/vlog/261216-mou-tests.txt)" -gt 0 && grep -q 'test a_migrated_start_writes_the_quiet_keys_over_the_classic_settings ... ok' target/vlog/261216-mou-tests.txt && grep -q 'test a_migrated_start_starts_no_update_check_telemetry_or_discord ... ok' target/vlog/261216-mou-tests.txt && test "$(cat apps/sucrose/tests/common/mod.rs apps/sucrose/tests/portal.rs | grep -c 'turn_discord_off')" -eq 0 && test "$(grep -c 'the_harness_turns_discord_off_over_ipc' apps/sucrose/tests/portal.rs)" -eq 0 && test "$(grep -c 'with no settings file at all' apps/sucrose/tests/common/mod.rs)" -eq 0 && test "$(grep -c 'The scratch folder has no settings file' apps/sucrose/tests/portal.rs)" -eq 0 && test "$(grep -c -F 'TestService::start_migrated("loop-live")' apps/sucrose/tests/portal.rs)" -eq 0 && test "$(grep -c -F 'TestService::start_migrated("loop-live", &json!({}))' apps/sucrose/tests/portal.rs)" -eq 1 && test "$(grep -vE '^s*//' apps/sucrose/tests/common/mod.rs | grep -c -F 'pub fn start_migrated(name: &str, overrides: &Value) -> Self')" -eq 1 && test "$(grep -vE '^s*//' apps/sucrose/tests/common/mod.rs | grep -c 'legacy_data_dir')" -ge 1 && MOU_FILES="$(git log --format= --name-only --grep='261216-mou' -- apps crates xtask docs)" && test -n "$MOU_FILES" && test -z "$(printf '%s\n' "$MOU_FILES" | sed '/^$/d' | sort -u | grep -v -x -e 'apps/sucrose/tests/common/mod.rs' -e 'apps/sucrose/tests/portal.rs')" && git diff --quiet HEAD -- apps/sucrose/tests</automated>
    Gate baselines measured at planning time:
    - test result: FAILED count in tests.txt [HEAD=absent EXPECT==0 UNPINNED]
    - test result: ok count in tests.txt [HEAD=absent EXPECT>0 UNPINNED]
    - test a_migrated_start_writes_the_quiet_keys_over_the_classic_settings ... ok in tests.txt [HEAD=absent EXPECT==1 @269d1689]
    - test a_migrated_start_starts_no_update_check_telemetry_or_discord ... ok in tests.txt [HEAD=absent EXPECT==1 @269d1689]
    - turn_discord_off in common/mod.rs plus portal.rs [HEAD=3 EXPECT==0 @269d1689 GUARD MUTATION: the IPC step stays beside the file and its proof test keeps saying it is how start_migrated turns Discord off]
    - the_harness_turns_discord_off_over_ipc in portal.rs [HEAD=1 EXPECT==0 @269d1689]
    - with no settings file at all in common/mod.rs [HEAD=1 EXPECT==0 @269d1689 GUARD MUTATION: the doc of start_migrated still describes the old start]
    - The scratch folder has no settings file in portal.rs [HEAD=1 EXPECT==0 @269d1689]
    - the one-argument loop-live start call in portal.rs [HEAD=1 EXPECT==0 @269d1689]
    - the loop-live start call with an empty override object in portal.rs [HEAD=0 EXPECT==1 @269d1689]
    - non-comment pub fn start_migrated(name: &str, overrides: &Value) -> Self in common/mod.rs [HEAD=0 EXPECT==1 @269d1689]
    - non-comment legacy_data_dir in common/mod.rs [HEAD=0 EXPECT>=1 @269d1689]
    - files of the commits naming 261216-mou under apps, crates, xtask and docs other than the two test files [HEAD=0 EXPECT==0 @269d1689 GUARD MUTATION: a product flag, setting or service change slips in] (the git log output is captured first and must be non-empty, so a failing git or commit messages without 261216-mou fail the gate instead of passing it)
  </verify>
  <done>start_migrated(name, overrides) writes this machine's classic settings with the five quiet keys and the overrides before the service starts; the IPC Discord step and its harness test are gone and no comment describes the old start; the cross-OS file test and the Windows service test pass by name; cargo fmt, workspace clippy -D warnings and every test of the sucrose package pass (output in target/vlog/); the commits of this item touch only the two test files; no ignored test was run; nothing pushed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| test harness to the maintainer's C# data folder | start_migrated reads the real classic Setting folder (read-only) of the maintainer's machine |
| scratch service to sucrose.soferity.com | an automatic update check reads the release list and can post an Update record; the telemetry module posts Online and Analytic records under a scratch installation ID |
| scratch service to the maintainer's Discord | the Discord module looks for a local discord-ipc pipe and sets a presence |
| test process to the file system | the new tests write a fake classic folder in the OS temp folder and scratch data under the target folder |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261216-mou-01 | Information disclosure | TestService::start_migrated (Update post, Online and Analytic posts from a scratch installation ID that the maintainer must then delete on the server) | high | mitigate | write_migrated_settings writes Update.Auto false, ConsentAnswered true, TelemetryData false and ExceptionData false before the service starts; the Windows test asserts module off for update and telemetry, no update automatic check and outcome=Loaded |
| T-261216-mou-02 | Spoofing | Discord presence on the maintainer's own Discord | medium | mitigate | Hook.DiscordConnect false is in the file before the start (no window in which the module could try); the Windows test asserts module off name="discord" and no discord connected |
| T-261216-mou-03 | Tampering | the maintainer's real C# Setting folder and library | high | mitigate | the harness only calls migrate, which reads the classic files, and writes only under the scratch data folder; the non-ignored tests read a fake classic folder in a per-process temp folder; the executor runs no ignored test |
| T-261216-mou-04 | Elevation of privilege | a test-only product switch | medium | mitigate | no product code, flag or setting changes; the last Task 2 gate fails when a commit naming 261216-mou touches any file under apps, crates, xtask or docs other than the two test files |
| T-261216-mou-05 | Denial of service | a written file the service rejects (it would move it aside as corrupt and migrate the classic switches again) | medium | mitigate | the cross-OS test parses the file with Settings::from_slice into the typed quiet values; the Windows test asserts outcome=Loaded and not outcome=Migrated |
| T-261216-mou-SC | Tampering | npm/pip/cargo installs | low | accept | no package or crate is added; sucrose-config and sucrose-core are already dependencies of the sucrose package |
</threat_model>

<verification>
- target/vlog/261216-mou-t1.txt: the Windows service test passed by name, not skipped.
- target/vlog/261216-mou-clippy.txt and 261216-mou-tests.txt: workspace clippy -D warnings exit 0; every test of the sucrose package passed (no-fail-fast), including a_migrated_start_writes_the_quiet_keys_over_the_classic_settings and a_migrated_start_starts_no_update_check_telemetry_or_discord.
- cargo fmt --all --check passes; the two test files are LF.
- The commits naming 261216-mou touch only apps/sucrose/tests/common/mod.rs and apps/sucrose/tests/portal.rs; nothing pushed.
- Not run: the ignored desktop tests (by design, they play the maintainer's real wallpaper); Linux and macOS clippy and tests (CI after the maintainer pushes; no cfg arm was added and the cross-OS test uses no OS-specific call).
</verification>

<success_criteria>
No service the test harness starts from the maintainer's migrated settings can check for updates, post anything or look for Discord by itself: the harness writes Update.Auto off, the consent answered with both data switches off and Discord off into the scratch Sucrose.json before the start, a test can override a key on purpose, a cross-OS test proves the file and a Windows test proves the running service starts none of the three, with no product code or setting changed.
</success_criteria>

<output>
Create .planning/quick/261216-mou-ignored-desktop-tests-started-through-testservice-start-migr/261216-mou-SUMMARY.md when done: the two commits, the new harness functions and tests, the removed IPC harness method and test, the quoted log lines of the Windows test (outcome=Loaded and the three module off lines), the package test totals, and the not-run list.
</output>

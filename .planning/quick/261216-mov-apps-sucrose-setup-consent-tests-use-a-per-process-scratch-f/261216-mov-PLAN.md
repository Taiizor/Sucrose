---
phase: quick-261216-mov
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose-setup/src/consent.rs
autonomous: true
requirements: [SVC-05, SVC-06]  # Complete since Phase 5: the consent store these tests cover; a test-only change, the status does not change
requirements-completed: []

estimate:
  tokens: 30000  # estimate-calibration 2026-12-16: factor 1, 0 samples, applied false
  raw_tokens: 30000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "The four consent tests of apps/sucrose-setup (consent::tests::a_stored_choice_is_what_the_service_reads_as_answered, a_classic_settings_folder_is_migrated_before_the_answer_is_stored, the_answer_is_read_without_writing_anything, a_silent_install_stores_nothing) make their scratch folder through tests::Scratch below std::env::temp_dir(), named sucrose-setup-consent-{pid}-{tag}, removed on drop; consent.rs no longer builds any path below the workspace target"
    - "A fifth test, consent::tests::the_scratch_folder_is_outside_the_repository_and_removed_on_drop, asserts that the folder is below std::env::temp_dir(), not below the workspace root, carries this process's id and is gone after drop; it FAILED against the old helper (target/vlog/mov-red.log) and passes after the change (target/vlog/mov-consent.log)"
    - "cargo test -p sucrose-setup -j 4 passes on Windows (target/vlog/mov-setup.log); cargo fmt --all -- --check and cargo clippy --workspace --all-targets -- -D warnings pass"
    - "The Linux container run with the repository mounted read-only and CARGO_TARGET_DIR in the named volume sucrose-linux-target shows the mount is read-only and the five consent tests ok with no read-only error (target/linux-check/mov.log), or the SUMMARY says plainly that it did not run and why"
    - "The other scratch folders of apps/sucrose-setup and apps/sucrose-elevate are listed in the SUMMARY: the three integration-test helpers on CARGO_TARGET_TMPDIR stay, no other test there writes below the workspace target; only apps/sucrose-setup/src/consent.rs changes and no manifest or lockfile does"
  artifacts:
    - path: apps/sucrose-setup/src/consent.rs
      provides: "tests::Scratch below the system temp folder and the guard test the_scratch_folder_is_outside_the_repository_and_removed_on_drop"
      contains: "sucrose-setup-consent-"
  key_links:
    - from: apps/sucrose-setup/src/consent.rs
      to: apps/sucrose-setup/src/consent.rs
      via: "every consent::tests test makes its folders through tests::Scratch::new(tag), the one place the scratch path is built; the guard test checks that place"
---

<objective>
Move the scratch folder of the apps/sucrose-setup consent unit tests from the workspace target (built from the crate's manifest folder two levels up) to a per-process folder below the system temp folder, removed on drop, so the tests run on a read-only checkout. In the 05-98 Linux container check (repository mounted read-only, target/linux-check/round-e.log lines 4715-4761) exactly these four tests failed at consent.rs:113 while creating the scratch folder; every other test of the package passed. Add one guard test that fails when the helper puts the folder anywhere but below the temp folder.

Purpose: closes 05-98 open finding (b) (05-98-SUMMARY "Open findings", and U2 / auto-fix 5), so the next Linux container check of a round needs no writable repository volume, and two test runs never share a folder.

Output: one changed file (apps/sucrose-setup/src/consent.rs, test module only), one test commit, Windows test and lint logs under target/vlog/, and the Linux container log target/linux-check/mov.log (or a plain "not run" with its reason). No push.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.claude/rules/rust.md
@apps/sucrose-setup/src/consent.rs

Executor environment (orchestrator notes, apply to every step):
- cargo is the Windows toolchain behind a WSL wrapper. Run cargo test with -j 4 (os error 1455, the Windows commit limit), write test and lint output to a file under target/vlog/ and read the file. cargo fmt --all and cargo clippy --workspace --all-targets -- -D warnings before the SUMMARY. The change has no cfg arm; it must stay warning-free on Linux and macOS (CI runs clippy there).
- Text files are LF (consent.rs is i/lf w/lf at HEAD). No /mnt paths in committed files.
- Safety: no app is started in this task, so no SUCROSE_DATA_DIR is needed; the tests write only below the system temp folder (Windows: the user's %TEMP%). No screen capture, no synthesized input, no focus change, no UAC, no install or uninstall, no HKLM write; the maintainer's real data (%APPDATA%\Sucrose, the library, the C# install) is read-only. No write to sucrose.soferity.com. The executor never pushes; remote git only as GIT_TERMINAL_PROMPT=0 git -c credential.helper= ...
- Do not edit .planning/STATE.md (the batch coordinator records the task).

Findings made at planning time (2026-12-16, HEAD 269d1689), so the executor does not repeat the research:
- The failing helper: consent.rs lines 101-122, #[cfg(test)] mod tests, struct Scratch(PathBuf). Scratch::new(tag) joins the manifest folder, two parent steps, the workspace target and a subfolder for these tests, then a folder named {tag}-{pid}; it removes and recreates it; Drop removes it. Its callers are the four tests with the tags answered (created four times in a loop, each dropped before the next), classic, already and silent. Inside each scratch the tests use data/ and legacy/ subfolders only.
- The evidence: target/linux-check/round-e.log has exactly four read-only error lines, all at consent.rs:113:38 (the create_dir_all of Scratch::new), and "error: test failed, to rerun pass -p sucrose-setup --lib"; tests/install.rs, tests/migrate.rs and tests/uninstall.rs of the same package passed in that run. target/linux-check/round-e-rerun.log, with a writable volume mounted over /src/target, passed setup 37 of 37.
- The pattern to copy: xtask/src/localize.rs (about line 1153) struct Scratch on std::env::temp_dir().join(format!("sucrose-localize-{}-{tag}", std::process::id())), remove, create, Drop removes, and its test a_scratch_folder_belongs_to_this_process_and_is_removed_on_drop; xtask/src/fetch_engines.rs (about line 1300) the same on sucrose-xtask-{pid}-{name}. apps/sucrose/src/clean.rs line 305 already asserts a scratch path starts_with(std::env::temp_dir()).
- Survey of the other test scratch folders (the item asked to check them; listed again in the SUMMARY):
  - apps/sucrose-setup/tests/install.rs (line 38), tests/migrate.rs (line 32), tests/uninstall.rs (line 31): Scratch on CARGO_TARGET_TMPDIR, Cargo's own scratch folder for integration tests ({target dir}/tmp), which follows CARGO_TARGET_DIR. Already per-process (pid in the name) and removed on drop. In the round-e container run CARGO_TARGET_DIR was the writable volume /target and all three passed with the repository read-only. Kept unchanged.
  - The other source files of apps/sucrose-setup/src: no test writes a file (the only fs::write / create_dir calls outside consent.rs are production code in install.rs, prereq.rs and uninstall.rs). i18n.rs line 204 reads the locales folder and tests/migrate.rs line 748 reads the service and Portal sources through the manifest folder: reads only, they work on a read-only checkout.
  - apps/sucrose-elevate: its tests make no scratch folder.
  - Outside this item, not changed and not flagged by the 05-98 run: crates/sucrose-platform/src/os_windows/install.rs tests::Scratch (about line 432) also builds a folder below the workspace target from the manifest folder, but it is Windows-only (os_windows) and never compiles in the Linux container; its tests copy and start cmd.exe from that folder. apps/sucrose/tests/common/mod.rs, apps/sucrose/tests/portal.rs, themes.rs, store.rs, crates/sucrose-engine-mpv/tests/deny_list.rs and crates/sucrose-engine-mf/tests/*.rs only look up prebuilt files below target (is_file checks), they write nothing there.
- Docs: no sentence in docs/ names the consent tests or their scratch folder (rg over docs/ for consent.rs, consent::tests and consent tests finds nothing), so no doc changes. The doc of the production function store already says "a test a temp folder", which this change makes literally true. No user-visible text and no translation key is involved.
- The Linux harness (05-98 U2, 261208-jwm, 261202-p5l): image rust:latest is present locally (no pull needed); the named volumes sucrose-linux-target, sucrose-linux-registry and sucrose-linux-rustup exist and are warm (round-e built sucrose-setup with rustc 1.100.1 on 2026-12-15); rustup toolchain install honours rust-toolchain.toml. The volume sucrose-linux-repotarget (the 05-98 workaround over /src/target) must NOT be mounted: the point is a read-only /src. In 05-98 U1, Windows cargo commands started while Docker was building failed at once with a WSL interop error (UtilAcceptVsock accept4 failed 110), so nothing else runs while the container runs.
</context>

<planner_contributions_record>
- ai-integration (API coverage): the detector ran over this plan's text at planning time and returned detected false (exit 1, no signals); no COVERAGE.md is needed. No external service is integrated: the change is a test helper's folder.
- assumption-delta: skipped, a quick task has no ROADMAP phase section to scan (phase_unresolved); nothing becomes plural, optional or chosen here.
- schema-gate: no ORM schema file in scope (Rust workspace, no Prisma/Drizzle/Payload/Supabase/TypeORM files); no push task.
- security: threat_model below at ASVS level 1, block on high.
- reversibility: reversible (test code only, one commit; git revert restores the old helper).
</planner_contributions_record>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Guard test for the consent scratch folder, see it fail, move the folder below the temp folder</name>
  <files>apps/sucrose-setup/src/consent.rs</files>
  <precondition>git ls-files --eol apps/sucrose-setup/src/consent.rs shows i/lf w/lf and consent.rs line 113 is the create_dir_all of tests::Scratch::new (the line the round-e Linux log names).</precondition>
  <behavior>
    - Before the change: the new test the_scratch_folder_is_outside_the_repository_and_removed_on_drop FAILS at its temp-folder assertion (the old helper puts the folder in the workspace target); the four existing consent tests pass.
    - After the change: all five consent::tests tests pass on Windows.
    - The scratch folder is below std::env::temp_dir(), not below the workspace root, its name holds the process id, a file written into it disappears with it on drop.
  </behavior>
  <action>
Start with mkdir -p target/vlog (gitignored).

RED. In the #[cfg(test)] mod tests of apps/sucrose-setup/src/consent.rs add, right after impl Drop for Scratch, the test the_scratch_folder_is_outside_the_repository_and_removed_on_drop with a one-sentence doc comment: the scratch folder belongs to this test process and lies below the system temp folder, so a read-only checkout (the Linux container mounts the repository so) runs these tests and two runs never share a folder. Body, in this order, modelled on xtask/src/localize.rs a_scratch_folder_belongs_to_this_process_and_is_removed_on_drop:
- let scratch = Scratch::new("scratch") (a tag no other test uses) and keep a clone of its path;
- assert the path starts_with(std::env::temp_dir()), the message naming the path;
- take the workspace root as Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2) with expect("the crate sits two folders below the workspace root") and assert the path does not start with it, the message saying the scratch folder must be outside the repository;
- assert the folder name (file_name, to_string_lossy) contains std::process::id().to_string();
- assert the path is a directory, write one small file into it with fs::write and expect("a scratch file"), drop(scratch), assert the path no longer exists.
Follow .claude/rules/rust.md (expect with a message that says why, no unwrap, no println).

Run cargo test -p sucrose-setup --lib -j 4 consent::tests:: with stdout and stderr redirected to target/vlog/mov-red.log (a non-zero exit is expected here) and read the log: the new test must be FAILED at the temp-folder assertion and the four existing consent tests ok. If the new test passes, or another consent test fails, stop and report: the plan's premise no longer holds.

GREEN. Change only the body of Scratch::new: the folder becomes std::env::temp_dir().join(format!("sucrose-setup-consent-{}-{tag}", std::process::id())), followed by the same ignored remove_dir_all and the same create_dir_all with expect("a scratch folder") as today; impl Drop stays as it is. The old path expression (manifest folder, two parent steps, the workspace target, the subfolder for these tests) is removed completely. Rewrite the doc comment of struct Scratch to say: a scratch folder of this test process below the system temp folder, outside the repository, that starts empty and is removed on drop; a read-only checkout (the Linux container mounts the repository so) still runs these tests, two test runs never share a folder, and it is never a path of the real profile. No comment may describe the old path expression. The imports stay minimal (fs and PathBuf remain in use; add nothing clippy does not ask for). Nothing outside the test module changes: store, already_answered, store_answer and their doc comments stay as they are.

Run cargo test -p sucrose-setup --lib -j 4 consent::tests:: with output to target/vlog/mov-consent.log (exit 0, five lines "test consent::tests::... ok"), then cargo fmt --all and cargo clippy -p sucrose-setup --all-targets -- -D warnings with output to target/vlog/mov-clippy-setup.log (exit 0). Commit only apps/sucrose-setup/src/consent.rs (LF) as: test(quick-261216-mov): consent tests use a per-process scratch folder below the temp folder. Record the commit hash for the SUMMARY. No push.
  </action>
  <verify>
    <automated>cargo test -p sucrose-setup --lib -j 4 consent::tests:: > target/vlog/mov-consent.log 2>&1</automated>
    <automated>grep -c '^test consent::tests::.* \.\.\. ok' target/vlog/mov-consent.log  [HEAD=4 EXPECT==5] (HEAD: the four existing tests pass on Windows, the guard test does not exist)</automated>
    <automated>grep -c '^test consent::tests::the_scratch_folder_is_outside_the_repository_and_removed_on_drop \.\.\. FAILED' target/vlog/mov-red.log  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'join("target")' apps/sucrose-setup/src/consent.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'sucrose-setup-consent-' apps/sucrose-setup/src/consent.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'std::env::temp_dir()' apps/sucrose-setup/src/consent.rs  [HEAD=0 EXPECT>=2]</automated>
    <automated>cargo fmt --all -- --check</automated>
    <automated>cargo clippy -p sucrose-setup --all-targets -- -D warnings > target/vlog/mov-clippy-setup.log 2>&1</automated>
  </verify>
  <done>mov-red.log shows the guard test FAILED against the old helper with the four old tests ok; with the new helper all five consent tests pass on Windows; consent.rs builds no path below the workspace target; fmt and the package clippy are clean; one test commit holds consent.rs only.</done>
</task>

<task type="auto">
  <name>Task 2: Prove the package on Windows and on a read-only Linux checkout, list the checked scratch folders</name>
  <files>none committed (logs only: target/vlog/mov-setup.log, target/vlog/mov-clippy.log, target/linux-check/mov.log, all gitignored)</files>
  <action>
Windows first, one command at a time:
1. cargo test -p sucrose-setup -j 4 with stdout and stderr to target/vlog/mov-setup.log; exit 0. Read the log: every "test result:" line is ok with 0 failed, and the five consent::tests lines are ok (05-98 U1 counted 79 passing setup tests; one more now).
2. cargo fmt --all -- --check, then cargo clippy --workspace --all-targets -- -D warnings with output to target/vlog/mov-clippy.log; both exit 0.
3. Survey re-check: rg -n over apps/sucrose-setup and apps/sucrose-elevate for CARGO_MANIFEST_DIR, CARGO_TARGET_TMPDIR and temp_dir, and compare with the planning-time list in the context block (the three integration-test helpers on CARGO_TARGET_TMPDIR, i18n.rs and tests/migrate.rs reads, main.rs production temp folder, consent.rs now). Write the list into the SUMMARY with the reason each one stays. If a test writing below a path built from the manifest folder shows up that the list does not have, do not fix it here: name it in the SUMMARY as a finding.

Linux proof (05-98 U2 harness), only after every Windows command has ended and with nothing else running (the WSL interop error of 05-98 U1): from the repository root in WSL run docker run --rm --pull never --name sucrose-quick-mov -v "$(pwd)":/src:ro -w /src -v sucrose-linux-target:/target -v sucrose-linux-registry:/usr/local/cargo/registry -v sucrose-linux-rustup:/usr/local/rustup -e CARGO_TARGET_DIR=/target -e CARGO_BUILD_JOBS=8 -e CARGO_TERM_COLOR=never -e DEBIAN_FRONTEND=noninteractive rust:latest bash -c with this script in single quotes: if touch /src/target/.mov-probe 2>/dev/null; then rm -f /src/target/.mov-probe; echo "mount is WRITABLE"; exit 3; fi; echo "mount is read-only"; apt-get update -qq and apt-get install -y -qq libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev libfreetype-dev libvulkan-dev libasound2-dev libssl-dev libzstd-dev with output to /dev/null, rustup toolchain install with output to /dev/null, rustc --version, then cargo test -p sucrose-setup --locked --no-fail-fast (chain the steps with &&). Redirect the whole docker output to target/linux-check/mov.log. Do not mount the volume sucrose-linux-repotarget or anything else over /src/target. Await it for up to 45 minutes; if it is still running then, docker stop sucrose-quick-mov and record "Linux proof not finished". If docker is not reachable, the image is missing (do not pull), or the WSL interop error appears, record "Linux proof not run" with the exact reason; that is not a task failure, but the SUMMARY must say it plainly.

When it ran, read mov.log: "mount is read-only", the rustc 1.100.1 line, the five consent::tests lines ok and no read-only error line from any test. A failure in another sucrose-setup test in the container is recorded as a finding with its message, not fixed here.

Write the SUMMARY (.planning/quick/261216-mov-apps-sucrose-setup-consent-tests-use-a-per-process-scratch-f/261216-mov-SUMMARY.md): RED and GREEN log lines, the commit hash, the gates with their results, the Windows test counts, the Linux result (ran with counts, or not run and why), the survey list, and that 05-98 open finding (b) is closed by this task. Note in it, as an observation outside this item, the Windows-only crates/sucrose-platform os_windows/install.rs tests::Scratch below the workspace target (unchanged). Nothing else is committed in this task; the SUMMARY commit is the workflow's.
  </action>
  <verify>
    <automated>cargo test -p sucrose-setup -j 4 > target/vlog/mov-setup.log 2>&1</automated>
    <automated>grep -c '^test consent::tests::.* \.\.\. ok' target/vlog/mov-setup.log  [HEAD=0 EXPECT==5] (no log at HEAD)</automated>
    <automated>cargo clippy --workspace --all-targets -- -D warnings > target/vlog/mov-clippy.log 2>&1</automated>
    <automated>! grep -rqF 'join("target")' --include='*.rs' apps/sucrose-setup apps/sucrose-elevate  [HEAD=1 EXPECT==0] (value: Rust files of the two apps that still build a path below the workspace target; consent.rs at HEAD)</automated>
    <automated>git diff --quiet -- Cargo.toml Cargo.lock apps/sucrose-setup/Cargo.toml</automated>
    <automated>test -f target/linux-check/mov.log && grep -c '^mount is read-only' target/linux-check/mov.log  [HEAD=0 EXPECT==1] (only when the Linux proof ran; no log at HEAD)</automated>
    <automated>test -f target/linux-check/mov.log && grep -c '^test consent::tests::.* \.\.\. ok' target/linux-check/mov.log  [HEAD=0 EXPECT==5] (only when the Linux proof ran; HEAD value from the same container run at HEAD, target/linux-check/round-e.log, where all four FAILED)</automated>
    <automated>test -f target/linux-check/mov.log && grep -c 'Read-only file system' target/linux-check/mov.log  [HEAD=4 EXPECT==0] (only when the Linux proof ran; HEAD value from the same container run at HEAD, target/linux-check/round-e.log)</automated>
  </verify>
  <done>sucrose-setup passes on Windows with -j 4, workspace clippy and fmt are clean, no manifest or lockfile changed; the Linux container log shows a read-only /src and the five consent tests ok with no read-only error, or the SUMMARY says plainly that the Linux proof did not run (or did not finish) and why; the SUMMARY lists every checked scratch folder with the reason it stays.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| test process -> system temp folder | The consent tests now write synthetic settings files into a folder of the shared temp folder that other local processes can see; no real data, no network, no app start |
| WSL -> Docker container (Linux proof) | The repository is mounted read-only; the container installs Debian packages from the network into its own throwaway filesystem and builds into the existing named volumes |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-mov-01 | Tampering | consent.rs tests::Scratch (remove_dir_all of a predictable temp path) | low | accept | The path is a fixed prefix plus the process id and a test tag below std::env::temp_dir(); std's remove_dir_all does not follow a symbolic link at that path (it removes the link itself), and only that one path is removed; test-only code on a single-user machine or a throwaway CI runner |
| T-mov-02 | Tampering | the maintainer's real data (%APPDATA%\Sucrose) | medium | mitigate | The helper never derives a path from the profile or the data folder; the guard test asserts the folder is below std::env::temp_dir() and outside the repository, and the tests only use data/ and legacy/ inside it |
| T-mov-03 | Information disclosure | files in the temp folder | low | accept | Only synthetic settings the tests write (consent switches, a classic Culture value) live there, and Drop removes the folder |
| T-mov-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package install into the project and no new crate, feature or dev-dependency (T-04-SC); Task 2 checks that Cargo.toml, Cargo.lock and apps/sucrose-setup/Cargo.toml are unchanged and the container runs cargo with --locked; the Debian packages stay inside the throwaway container |
</threat_model>

<verification>
- cargo test -p sucrose-setup --lib -j 4 consent::tests:: failed on the guard test before the helper change (target/vlog/mov-red.log) and passes all five after it (target/vlog/mov-consent.log).
- cargo test -p sucrose-setup -j 4, cargo fmt --all -- --check and cargo clippy --workspace --all-targets -- -D warnings pass on Windows.
- The grep gates of both tasks hold; only apps/sucrose-setup/src/consent.rs is in the task commit; no manifest or lockfile changed.
- The Linux container log target/linux-check/mov.log shows a read-only /src and the consent tests ok, or the SUMMARY says plainly why it did not run.
- One commit on develop-rust (test), no push; .planning/STATE.md untouched by the executor.
</verification>

<success_criteria>
- The apps/sucrose-setup consent tests make a per-process scratch folder below the system temp folder, outside the repository, removed on drop, and a guard test keeps it there.
- The package's tests run on a read-only checkout (proved in the Linux container, or the SUMMARY says why that proof is missing).
- The SUMMARY lists every other test scratch folder of apps/sucrose-setup and apps/sucrose-elevate with the reason it stays, and closes 05-98 open finding (b).
</success_criteria>

<output>
Create `.planning/quick/261216-mov-apps-sucrose-setup-consent-tests-use-a-per-process-scratch-f/261216-mov-SUMMARY.md` when done (RED and GREEN log lines, the commit hash, the gate results, the Windows test counts, the Linux result or the reason it did not run, the survey list).
</output>

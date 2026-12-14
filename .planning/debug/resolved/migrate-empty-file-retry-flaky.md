---
status: resolved
trigger: "migrate-empty-file-retry-flaky: the sucrose-config test tests/migrate.rs a_file_that_is_empty_while_the_c_sharp_app_writes_it_is_retried failed once on GitHub Actions (Rust workflow run of commit 1b642cc7, 2026-12-10, ubuntu-latest x86_64 and macos-latest: assertion left 100, right 12) and passed on the next run (42c46ad7, all 8 jobs green) with no change to sucrose-config in between. It looks timing-dependent: the retry of an empty settings file ends before the 60 ms writer of the test finishes on slow runners. Goal: find the root cause and make the test (or the retry, if the product code is wrong) deterministic so CI cannot go red on it by chance; fetch the failed job log with gh if needed."
created: 2026-12-14T21:45:40.465Z
updated: 2026-12-14T22:09:41.543Z
goal: find_and_fix
---

## Current Focus

bug_class: Bohrbug-in-test (deterministic mechanism; the test's trigger is OS scheduling)
status_note: "resolved by machine verification (orchestrator sign-off, no human-verify checkpoint for this machine-only session)"
hypothesis: CONFIRMED (see Evidence: forced 10/10, natural 2/200 under core contention)
reasoning_checkpoint:
  hypothesis: "a_file_that_is_empty_while_the_c_sharp_app_writes_it_is_retried races a writer thread (60 ms sleep, write, rename) against legacy::read's fixed retry budget (3 attempts, 2 x 50 ms sleeps, last read >= 100 ms after the first). When the writer's lag beyond the reader's own oversleep exceeds 40 ms (loaded runner, writer descheduled), all 3 reads see the empty file and migrate returns the default BackgroundOpacity 100."
  confirming_evidence:
    - "forced: writer sleep 200 ms -> 10/10 failures with exactly left 100, right 12 (the CI assertion)"
    - "natural: pinned to one core with competing busy loops -> 2/200 failures, both left 100; unloaded 40/40 pass"
    - "CI logs: ubuntu failure ~110 ms after the binary started (reader window spent), both jobs in the same run under parallel test load"
  falsification_test: "if a writer that renames well inside the window (e.g. during the reader's first pause) still produced 100, or a writer past the window produced 12, the hypothesis would be wrong"
  fix_rationale: "the root cause is a thread racing the reader's clock, so no margin makes it deterministic. Give the reader's pause a seam (legacy::read_pausing / migrate_pausing with the pause as a parameter; read and migrate pass the real 50 ms sleep) and let the test do the C# app's rewrite inside the reader's first pause. The rename then always happens after an empty read and before the next read, so the test proves the retry every run and can neither fail by chance nor pass vacuously. Product behavior (attempts, delay, order) is unchanged."
  blind_spots: "the real 50 ms sleep is no longer exercised by this test (it is a one-line function); the test moves from tests/migrate.rs to the migrate unit tests because the seam is crate-private"
  candidate_causes:
    - "code (test): writer thread timed against the reader's retry clock - CONFIRMED"
    - "code (product): retry budget too short vs the legacy reader - eliminated, legacy has no retry"
    - "environment: CI runner load / timer overshoot on macOS - contributing trigger only, not a cause to fix"
    - "data/platform: rename semantics on Linux/macOS - eliminated, reproduced on Windows"
  and_gate: "no - the race alone produces the failure (forced repro needs nothing else); load only changes how often the 40 ms margin is exceeded"
next_action: "none - resolved; fix 46e2cde4, session archived"

## Symptoms

DATA_START
expected: crates/sucrose-config/tests/migrate.rs a_file_that_is_empty_while_the_c_sharp_app_writes_it_is_retried passes on every run on every CI runner (the migration of a legacy Setting file that is empty while the C# app rewrites it retries and reads the rewritten value, BackgroundOpacity 12).
actual: it failed once in GitHub Actions run 48596426731 (Rust workflow, commit 1b642cc7, 2026-12-10T16:44Z) on two jobs, check (ubuntu-latest, x86_64) (job 149330229631) and check (macos-latest, aarch64) (job 149330229647): "panicked at crates/sucrose-config/tests/migrate.rs:367:5: assertion left == right failed, left: 100, right: 12" (100 = the default background opacity, so migrate gave up on the empty file before the writer's rename). The next run (42c46ad7, 2026-12-10T17:31Z) passed on all 8 jobs; nothing under crates/sucrose-config changed between the two commits (1b642cc7..42c46ad7 touched crash and tray-notice code only). Earlier red runs of 05-70..05-75 failed on a different test (the Portal backup-name test, fixed in e42e257c).
error: assertion left == right failed (left 100, right 12) at crates/sucrose-config/tests/migrate.rs:367:5; test result: FAILED. 28 passed; 1 failed; 1 ignored; finished in 0.20s (ubuntu).
timeline: seen only on 1b642cc7 (ubuntu x86_64 and macos aarch64 in the same run); passes locally on Windows and passed on the following CI run. When the retry and the test were added is in git history (git log -S on the test name).
repro: not reproduced yet. The test spawns a writer thread that sleeps 60 ms, writes Portal.tmp and renames it over the empty Portal.json, while the main thread calls migrate(dir, ROOT) at once; it asserts the migrated background_opacity is 12. On a loaded runner the migrate retry window can end before the writer's rename (or the 60 ms sleep can overshoot), so the empty file gives the default 100.
DATA_END

## Eliminated

- hypothesis: "the product retry is wrong compared with the legacy C# reader and must change"
  evidence: "the C# reader has no retry at all (named Mutex per file + catch-all default; ControlFile rewrites an empty file); the Rust 3 x 50 ms retry is a Rust-only design (02-04) that never fails for a writer that renames within the window. The CI failure is the test's own writer missing that window."
  timestamp: 2026-12-14T22:02:17.615Z
- hypothesis: "a platform-specific bug (Linux or macOS file system semantics of rename over an open/empty file)"
  evidence: "the same left 100 is reproduced on Windows under core contention and deterministically with a late writer on Windows; both CI platforms failed in the same run (load), and passed on the next"
  timestamp: 2026-12-14T22:02:17.615Z

## Evidence

- timestamp: 2026-12-14T21:51:40.124Z
  checked: crates/sucrose-config/src/legacy.rs read() lines 17-19, 250-292
  found: "ATTEMPTS = 3, RETRY_DELAY = 50 ms; ReadError::Empty (all-whitespace file) is transient; read() sleeps RETRY_DELAY between attempts and after the 3rd failed attempt logs a warning and returns empty properties (defaults). The 3rd read happens at >= 100 ms after the 1st (thread::sleep never returns early)."
  implication: "the retry window for an empty file is ~100 ms plus the reader's own oversleep; anything that lands later is never seen"
- timestamp: 2026-12-14T21:51:40.124Z
  checked: crates/sucrose-config/tests/migrate.rs:354-368 and src/migrate.rs:125-129
  found: "the writer thread sleeps 60 ms, then fs::write Portal.tmp and fs::rename over Portal.json, while the main thread calls migrate() at once. migrate reads MIGRATED_FILES in order General, Portal, ...; General.json is missing in the scratch folder (NotFound is not transient, no wait), so Portal's first read happens right after the spawn. The test's margin is 100 - 60 = 40 ms of writer lag (spawn + sleep overshoot + write + rename) beyond the reader's oversleep. If the writer is early instead (reader delayed > 60 ms), the first read already sees 12 and the test passes without exercising the retry at all (vacuous pass)."
  implication: "the outcome is decided by OS scheduling, not by the code under test; the test can fail (left 100) and can pass vacuously"
- timestamp: 2026-12-14T21:51:40.124Z
  checked: CI job logs 149330229631 (ubuntu-26.04 x86_64) and 149330229647 (macos-26-arm64)
  found: "both: panicked at tests/migrate.rs:367:5, left 100, right 12, while the other 28 tests of the binary ran in parallel (test threads = runner cores). ubuntu: the test's FAILED line is ~110 ms after the binary started (16:46:44.0709 Running -> .1800 FAILED), i.e. the reader gave up after its ~100 ms window. macOS: FAILED at 22.0713 among parallel tests; whole binary 0.56 s (vs 0.20 s ubuntu), a slow, loaded runner."
  implication: "consistent with the reader finishing its 3 attempts before the writer's rename; no other assertion or error"
- timestamp: 2026-12-14T21:51:40.124Z
  checked: legacy C# reader src/Library/Sucrose.Manager/SettingManager.cs, Helper/Reader.cs, Helper/Writer.cs
  found: "C# has no retry: reader and writer serialize through a named Mutex per file; WriteStream truncates in place (FileMode.Truncate) then writes; GetSetting falls back to the default on any exception; ControlFile rewrites an empty file with defaults. The Rust reader is read-only and does not take the C# mutex, so the 3 x 50 ms retry (02-04, FMT-08) is the Rust stand-in for that lock."
  implication: "the product retry budget is a Rust design, not a legacy value to match; the test, not the product, is wrong. No product behavior change is needed, so no maintainer checkpoint"
- timestamp: 2026-12-14T21:51:40.124Z
  checked: git history of the test (git log -S)
  found: "added in 760d90b5 (03-04, 2026-11-24) with the 60 ms writer; first CI failure on 1b642cc7 (2026-12-10); 42c46ad7 passed on all 8 jobs with no sucrose-config change"
  implication: "a latent race present since 03-04, surfaced by runner load"
- timestamp: 2026-12-14T22:02:17.615Z
  checked: unchanged test binary (Windows, debug) looped, single test, --exact
  found: "unloaded: 40/40 pass. 48 WSL busy loops (WSL vCPUs only): 200/200 pass. Test process pinned to CPU 0 (ProcessorAffinity=1, inherited) with 2 then 4 pinned PowerShell busy loops on the same core: 99/100 and 99/100 pass; both failures are exactly 'left: 100, right: 12', the CI signature."
  implication: "the failure is reproduced naturally under contention for the core the writer needs (about 1 % here); the trigger is scheduling, not the platform"
- timestamp: 2026-12-14T22:02:17.615Z
  checked: forced repro, writer sleep set to 200 ms (past the >= 100 ms retry window), reverted after the run
  found: "10/10 runs fail with left 100, right 12; git status clean after the revert"
  implication: "CONFIRMED: whenever the writer's rename lands after the reader's 3rd attempt the result is the default 100; the test's 40 ms margin is the only thing between pass and fail"
- timestamp: 2026-12-14T22:09:41.544Z
  checked: fix applied (legacy::read_pausing + retry_pause, migrate::migrate_pausing; test moved to migrate unit tests with the rewrite inside the reader's pause; racy integration test and its thread/Duration imports removed)
  found: "cargo test -p sucrose-config: 43 + 19 + 28 (1 ignored) + 17 pass; new test looped 200/200 pinned to CPU 0 with 4 competing busy loops (the setup that failed the old test 2/200); 4 seeded mutants killed (Empty not transient, pause call removed, attempt <= ATTEMPTS, migrate bypassing the seam); cargo fmt --all -- --check clean; cargo clippy --workspace --all-targets -D warnings clean"
  implication: "the retry proof no longer depends on scheduling and cannot pass vacuously (the pause count is asserted)"

## Resolution

root_cause: "test-only race: tests/migrate.rs a_file_that_is_empty_while_the_c_sharp_app_writes_it_is_retried timed a writer thread (60 ms sleep + write + rename) against legacy::read's fixed retry budget for an empty file (3 attempts, 50 ms apart, last read >= 100 ms after the first). On a loaded runner the writer was descheduled past the reader's last attempt, so migrate read only the empty file and gave the default BackgroundOpacity 100 (and on an early writer the test could pass without exercising the retry). The product retry is correct; the test had no synchronization with the reader."
fix: "46e2cde4 fix(debug): test-only change plus a crate-private seam for the retry clock. legacy::read now calls read_pausing(dir, file, retry_pause) and migrate calls migrate_pausing(dir, root, retry_pause); retry_pause is the unchanged thread::sleep(50 ms) and ATTEMPTS stays 3 (now pub(crate) so tests name it). The test a_file_that_is_empty_while_the_c_sharp_app_writes_it_is_retried moved from tests/migrate.rs to src/migrate.rs unit tests: the C# app's write (truncate in place, then write) happens inside the reader's first pause, and the test asserts (BackgroundOpacity, pauses) == (12, 1). Boundary neighbors: a_file_rewritten_in_the_last_pause_is_still_read (12, ATTEMPTS-1) and a_file_that_stays_empty_is_read_every_attempt_and_gives_the_default (100, ATTEMPTS-1). No product behavior change (attempts, delay, file order, defaults)."
oracle_type: specified (the rewritten value 12 must be migrated; the default 100 when the file stays empty) plus a derived count oracle (pauses = attempts - 1, from the retry contract)
verification:
  guardrail_verdict: accepted
  signal_1_repro_before_fix: "old test: 2/200 failures (left 100) pinned to one core with competing busy loops, 10/10 with the writer forced past the window; unloaded 40/40 pass"
  signal_2_original_steps_after_fix: "new test 200/200 pass under the same pinned load; cargo test -p sucrose-config all green (43/19/28+1 ignored/17)"
  signal_3_mutation_at_fix_site: "4/4 seeded mutants killed: Empty not transient (3 tests fail), pause() removed (3 fail), attempt <= ATTEMPTS (boundary test fails, (100,3) vs (100,2)), migrate bypassing read_pausing (3 fail)"
  signal_4_revert: "the reverted tree is HEAD before 46e2cde4, on which signal 1 observed the failure (natural 2/200, forced 10/10); the new tests cannot exist without the seam"
  signal_5_diff_shape: "+71/-23 in 3 files of sucrose-config; the deletion is the racy test, replaced by three deterministic ones; no sleep margin changed"
  static: "cargo fmt --all -- --check clean; cargo clippy --workspace --all-targets -- -D warnings clean"
files_changed: [crates/sucrose-config/src/legacy.rs, crates/sucrose-config/src/migrate.rs, crates/sucrose-config/tests/migrate.rs]
prevention:
  why_chain: "CI red <- reader gave up before the writer's rename <- writer thread timed with a 60 ms sleep against a 100 ms retry window <- the test proved a timing contract with real threads and the real clock <- the reader had no seam for its pause"
  why_not_caught: "review/verify: the test passed on every local and CI run from 03-04 (2026-11-24) to 1b642cc7; a 40 ms scheduling margin only fails on a loaded runner, and nothing looped the test under load before it was accepted"
  recurrence_guard: "crates/sucrose-config/src/migrate.rs migrate::tests::a_file_that_is_empty_while_the_c_sharp_app_writes_it_is_retried, a_file_rewritten_in_the_last_pause_is_still_read, a_file_that_stays_empty_is_read_every_attempt_and_gives_the_default (deterministic, kill 4 mutants); KB pattern below"

---
status: resolved
trigger: "i686 flake debug (maintainer's choice 2026-12-05): switching_web_themes_on_webview2_closes_each_renderer_cleanly fails on the Windows i686 CI leg because the WebView2 browser process exits just over BROWSER_EXIT_WAIT"
created: 2026-12-05T06:41:02.391Z
updated: 2026-12-05T07:44:19.000Z
goal: find_and_fix
symptoms_prefilled: true
---

## Current Focus

hypothesis: "RESOLVED. Mechanism confirmed by the probe, source inferred: on the windows-latest runner (4 vCPU) something takes every CPU for about 1.3-1.5 s right after the switching test's first close; the WebView2 browser's shutdown makes no progress meanwhile (exit = contention + 0.1-0.25 s), so it outlasts BROWSER_EXIT_WAIT and the host logs D-040's documented late-exit WARN, which the old blanket no-WARN check (portal.rs:1607) failed on. Fix f4959af7 (the test asserts D-040's contract instead) verified: CI run 47494605298 on head 670e8b8a, 8 of 8 jobs green, the new unit test and the switching test ok on every check leg"
bug_class: Mandelbug (CI-only, load-dependent); SBFL skipped
maintainer_decision: "option A (AskUserQuestion 2026-12-05T07:07Z): no product code change; the switching test allows only D-040's late-exit WARN, every other WARN still fails; each renderer's 'web profile kind=K wanted=W' line must have K == W; the check is a pure helper with unit tests over the two CI failure logs, a retry, a missing folder, K != W, another WARN (fail) and the late-exit WARN alone (pass); D-040 unchanged; probe numbers to docs/MEASUREMENTS.md; local WebView2/CEF portal runs approved"
maintainer_checkpoint_answer: "2026-12-05T07:21Z (AskUserQuestion, via the orchestrator): 'Bitince push et' (push once run 47491788611 has finished); the orchestrator pushed a93fae24..670e8b8a after that run and read run 47494605298; verdict: confirmed fixed"
reasoning_checkpoint:
  hypothesis: "CPU contention on the runner for about 1.3-1.5 s after the switching test's first close holds the WebView2 browser past BROWSER_EXIT_WAIT; the product logs the documented WARN and keeps the profile; the test asserts that no WARN appears at all, an assumption about the runner's spare CPU that the i686 leg breaks in about 2 of 9 runs"
  confirming_evidence:
    - "probe bursts: 4 busy threads on the 4 CPUs the browser may use, from the close on, give exits of burst + 0.1-0.25 s on both arches (1.5 s burst: 1526-1692 ms, WARN in 7 of 12) with start and load at idle speed: the CI signature"
    - "CI failures: start and load at idle speed, WARN at 1517/1519 ms, next renderer kind=Persistent wanted=Persistent, environment up in 0.34-0.41 s, no retry and no missing folder"
    - "i686 only (2 of 9), x86_64 0 of 9, aarch64 0 of 9; probe: the 32-bit host is not slower idle or loaded"
  falsification_test: "the helper must pass the two recorded CI failure logs unchanged and fail each consequence D-040 names (retry, missing folder, K != W) and any other WARN; if a CI leg later fails the switching test on one of those consequences, the late exit did cost something and the product (not the test) is at fault"
  fix_rationale: "the product behaves as D-040 documents (bounded wait, WARN, folder kept for the next renderer); the defect is the test's assumption that the runner never holds the browser past the bound. The test now asserts D-040's contract: the late-exit WARN is allowed, every consequence it could have (retry, no folder, wrong profile kind) and every other WARN still fail, so the test keeps its power to catch a real switching regression"
  blind_spots: "the contention source on the runner is inferred (no CPU trace); a real regression that only shows as a late exit (no retry, no K != W) would now pass the switching test; the early-close test still asserts exits under the bound and could hit the same contention (passed 9 of 9 on i686); i686 flake proof from a few green runs is weak ((7/9)^N)"
  candidate_causes:
    - "environment: CPU contention on the 4-vCPU runner from the portal binary's parallel wallpaper tests (mechanism confirmed by the probe, source inferred)"
    - "code (test): portal.rs:1607 fails on every WARN, including D-040's documented late-exit WARN (confirmed)"
    - "code (platform): the 32-bit host is slower (eliminated by the probe)"
    - "config: BROWSER_EXIT_WAIT too tight (eliminated as a fix)"
  and_gate: "yes: contention of about >= 1.3 s right after a close AND a test that treats D-040's late-exit WARN as a failure; the fix removes the second condition only"
test: "CI run 47494605298 (rust.yml) on head 670e8b8a, pushed by the orchestrator after run 47491788611 finished; head contains the fix f4959af7"
expecting: "Met (Evidence 2026-12-05T07:44:19.000Z): conclusion success, 8 of 8 jobs green; on each of the six check legs 'the_webview2_switch_check_allows_the_late_browser_exit_and_nothing_else ... ok' and 'switching_web_themes_on_webview2_closes_each_renderer_cleanly ... ok', no FAILED or panicked line"
next_action: "None. Session archived to .planning/debug/resolved/i686-webview2-exit-wait-flaky.md, knowledge base updated, .planning/STATE.md marks the i686 WebView2 exit-wait observation resolved. If a CI leg later fails the switching test on a retry, a missing profile folder or kind != wanted, the late exit did cost something: open a new session on the product (D-040), not on the test"

## Symptoms

expected: "apps/sucrose/tests/portal.rs switching_web_themes_on_webview2_closes_each_renderer_cleanly passes on every CI leg: each renderer of slot 0 logs 'webview2 closed' and no ' WARN ' (portal.rs:1607)."
actual: "Only on check (windows-latest, i686) (32-bit build on the x64 runner), twice on 2026-12-05: run 47478931003 attempt 1 (job 145544973190) 'WARN sucrose_engine_webview2::host::imp: the WebView2 browser process did not exit in time; its profile folder may still be in use elapsed_ms=1519' and run 47487300147 attempt 2 (job 145574314192) the same WARN with elapsed_ms=1517. In both, the failing renderer is the first of the test's three: 'the service asked this renderer to close' about 40 ms after 'page loaded' on a never-used persistent profile (target\\i686-pc-windows-msvc\\tmp\\portal\\webview2-switch\\Web\\WebView2); the later renderers' browsers exit in 197-211 ms. BROWSER_EXIT_WAIT is 1.5 s (crates/sucrose-engine-webview2/src/host.rs:322)."
errors: "portal.rs:1607 'no renderer of slot 0 warned: <renderer log with the WARN line>'; test result: FAILED. 44 passed; 1 failed; 41 ignored"
reproduction: "CI only so far. Saved logs: /tmp/claude-1000/s/852570765816/scratchpad/ci-47478931003/i686.log (fail), ci-47478931003-a2/{x64,i686,arm}.log (pass), ci-47487300147/{x64,i686,arm}.log (attempt 1, pass), ci-47487300147-a2/{x64,i686,arm}.log (attempt 2: i686 fail). More job logs: gh api repos/Taiizor/Sucrose/actions/jobs/<job-id>/logs. Locally the test is part of cargo test --workspace and opens real WebView2 wallpapers on the maintainer's desktop."
started: "Passed in all 14 earlier Windows leg logs checked (runs 46989991190, 47210174026, 47364557523, 47465463502). Failed in 2 of the 4 i686 runs on 2026-12-05 (after the CEF placement fix let CEF and WebView2 tests run together on warm caches; whether that matters is unknown). Related resolved sessions: webview2-browser-exit-can-exce (bound 1 s -> 1.5 s, f5d57b98; local max 1.25 s under the suite) and webview2-browser-exit-slow (SmartScreen, D-041)."

## Eliminated

- hypothesis: H2: the 32-bit (i686) host itself (its x86 WebView2 client DLL or slower 32-bit debug code in the close path) makes the browser exit later
  evidence: probe on one machine and runtime: idle x86_64 282-336 ms vs i686 286-363 ms (20 closes each); under 2/3/4 busy threads and under 0.5/1/1.5 s bursts both arches within the same ranges
  timestamp: 2026-12-05T07:02:05.993Z

- hypothesis: the bound (1.5 s) is too tight for a fixed Runtime slow path on the runner, so a somewhat larger bound would end the failures
  evidence: probe: the exit tracks the length of CPU contention after the close (+0.1-0.25 s) with no fixed mode; saturation holds it 5-16 s; any bound under SHUTDOWN_GRACE (2 s) only moves the contention length that still fits
  timestamp: 2026-12-05T07:02:05.993Z

## Evidence

- timestamp: 2026-12-05T06:49:11.014Z
  checked: knowledge base (Phase 0) against the symptoms
  found: match webview2-browser-exit-can-exce (Runtime slow shutdown path; a close in the first second of a new folder's start under the parallel suite nearly always takes it, 0.82-1.25 s locally; CPU saturation holds the browser > 2.5 s, documented as degraded in D-040) and windows-ci-red-05-18-f2 (it already saw a 1519 ms exit on i686 and left it out of scope)
  implication: candidate mechanism is the documented slow path stretched by the CI leg; the bound was set from the maintainer's 16-CPU machine (max 1251 ms under the suite)

- timestamp: 2026-12-05T06:49:11.014Z
  checked: the two failing i686 renderer logs (ci-47478931003/i686.log, ci-47487300147-a2/i686.log)
  found: both failures are slot 0's first renderer on the never-used persistent folder: web profile -> close 0.71 s / 0.73 s (page loaded 38 ms / 191 ms before the close; hello page, no audio; the page had just become Master, unmuted, level 100); WARN elapsed_ms=1519 / 1517; renderer stopped 2-10 ms later. The next renderer took kind=Persistent 0.37 s / 0.10 s after the WARN and its environment came up in 0.41 s / 0.34 s (first renderer: 0.49 s / 0.38 s), with no 'trying once more' and no 'no web profile folder'; closes 2 exited in 211 ms / 197 ms. Close -> next renderer's Hello: 1.90 s / 1.64 s against 0.29 s / 0.21 s for the second switch
  implication: the product cost in both CI cases was the WARN and a switch about 1.3-1.6 s longer; the persistent profile survived (no retry, no missing folder). The real exit time is unknown (only > 1.52 s); the next environment coming up normally suggests the browser was gone within about 0.1-0.4 s after the WARN, or did not block

- timestamp: 2026-12-05T06:49:11.014Z
  checked: every saved Windows leg log (runs 46989991190, 47210174026, 47364557523, 47465463502, 47478931003 a1/a2, 47487300147 a1/a2, 47489685104 downloaded to the scratchpad) for the five portal tests that play real web wallpapers
  found: libtest captures the output of passing tests, so only the two failing runs show renderer logs: no exit-time distribution exists in CI logs (the Current Focus 'expecting' cannot be checked from them). Switching test: i686 failed 2 of 9 runs (CEF running in 8 of them; 47465463502 had CEF missing), x86_64 0 of 9, aarch64 0 of 9. The early-close test (same first-second close, asserts < 1500 ms) passed 9 of 9 on i686. The portal binary takes 6.2-12.0 s on i686, 4.2-9.4 s on x86_64, 4.5-5.2 s on aarch64. In both failures the two CEF tests finished 1.5-1.6 s before the switching test ended (running at its first close); in passing i686 runs they also overlap it (finish 0.35-0.4 s before it ends)
  implication: the failure is i686-only and intermittent (about 1 in 4-5); CEF overlap is present in passes too, so it is at most a contributing load, not sufficient; whether the 32-bit host itself is slower cannot be told from CI logs

- timestamp: 2026-12-05T07:02:05.993Z
  checked: differential probe (target/exit-probe, outside the workspace, gitignored): the real sucrose_engine_webview2::host::Host on an off-screen no-activate popup (no wallpaper, no desktop surface, no Sucrose process), hello fixture, the CI switch list, a never-used user data folder per close, close 40 ms after page load, close -> browser exit timed with the browser's own process handle (not capped by the 1.5 s bound); debug builds for x86_64 and i686; WebView2 Runtime 158.0.4370.61; maintainer's machine (16 logical CPUs); raw output in the scratchpad probe-*.out/.err
  found: idle, interleaved blocks: x86_64 282-336 ms (20 closes), i686 286-363 ms (20 closes), every one 'exited', none on a slow path. Steady load with the probe and every WebView2 process it starts pinned to 4 logical CPUs (mask 0x55, inherited by the child processes): 2 busy threads x86_64 328-382 / i686 341-427 ms; 3 busy x86_64 353-492 / i686 325-445 ms; 4 busy (saturated) x86_64 5.2-16.5 s and i686 9.0-16.6 s (15 s wait cap; every close WARN; page loads 1.4-3.8 s)
  implication: the 32-bit host is not slower than the 64-bit one (idle or loaded); the exit is not stretched by partial load at all and is held for seconds once the CPUs it can use are all taken (a cliff, as v-l1/v-l8 of webview2-browser-exit-can-exce found on 16 CPUs)

- timestamp: 2026-12-05T07:02:05.993Z
  checked: the same probe with 4 busy threads on those 4 CPUs only during a burst that starts at the close (500, 1000, 1500 ms), 6 closes per arch and burst
  found: burst 500 ms: x86_64 639-756, i686 626-745 ms; 1000 ms: x86_64 1154-1251, i686 1112-1319 ms; 1500 ms: x86_64 1543-1692 (3 of 6 logged the WARN), i686 1526-1691 ms (4 of 6 WARN). Start and page load stayed at idle speed (0.6-0.7 s), and the next start was normal
  implication: the browser's shutdown makes no progress while every CPU it can use is taken; the exit comes 0.1-0.25 s after the contention ends, on both arches. A burst of about 1.3-1.5 s right after the close reproduces the CI signature exactly (fast start and load, WARN at 1517-1519 ms, next renderer normal). No bound covers it: a bound only moves the contention length that still fits

- timestamp: 2026-12-05T07:14:29.167Z
  checked: option A applied (apps/sucrose/tests/portal.rs webview2_switch_problems + profile_kinds + unit test the_webview2_switch_check_allows_the_late_browser_exit_and_nothing_else over the fixtures apps/sucrose/tests/fixtures/renderer-logs/webview2-switch-late-exit-i686-{47478931003,47487300147}.txt, slot 0's 56-line renderer log of each CI failure with the GitHub timestamps stripped); cargo test -p sucrose --test portal on the unit test, the switching test and renderer_logs_are_grouped_by_the_slot_in_their_file_name (x86_64 debug, 2 monitors DISPLAY1 + DISPLAY9)
  found: 3 passed. The switching test really ran: slot 0 kind=Persistent wanted=Persistent and slot 1 kind=Ephemeral wanted=Ephemeral on all three renderers, browser exits 374-399 ms, no WARN. Manual mutants at the fix site, each against the unit test: M1 old blanket WARN check (fails: the late-exit WARN alone), M2 every WARN allowed (fails: retry), M3 kind check dropped (fails: kind=Ephemeral wanted=Persistent), M4 profile-count check dropped (fails: no profile line); 4 of 4 killed. clippy --workspace --all-targets -D warnings clean. No new sucrose/msedgewebview2 process left after the run
  implication: the helper passes the two recorded CI failures and fails every consequence D-040 names; the old check (any ' WARN ') fails both fixtures (each holds one WARN line), which is the revert-and-reconfirm signal for a CI-only flake

- timestamp: 2026-12-05T07:18:27.638Z
  checked: local gates after the fix (x86_64 debug unless named): cargo fmt --all -- --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace (WebView2/CEF portal tests approved by the maintainer); cargo test -p sucrose --target i686-pc-windows-msvc --test portal on the unit test and the switching test, 4 runs (incremental i686 build)
  found: fmt clean; clippy clean; workspace 78 test binaries ok, 0 failed (portal: 46 passed, 41 ignored; it was 44 passed + 1 failed on CI before, plus the new unit test); i686 4 of 4 green, exits 332-418 ms, kind == wanted on both slots, no late exit locally (idle 16-CPU machine). No sucrose.exe / msedgewebview2.exe / CEF process from the runs left (tasklist before/after: no new PID)
  implication: the gates pass; the local i686 runs only show the test still runs green there, they do not prove the flake gone (0 failures in 4 runs at a 2-in-9 failure rate happens by luck with (7/9)^4 = 0.37); the proof is the unit test over the recorded CI failure logs plus green CI on every leg

- timestamp: 2026-12-05T07:44:19.000Z
  checked: CI run 47494605298 (rust.yml, push a93fae24..670e8b8a by the orchestrator after the maintainer's 'Bitince push et'; head 670e8b8a contains f4959af7); the six check legs' job logs saved in /tmp/claude-1000/s/852570765816/scratchpad/ci-47494605298/ (windows x86_64 job 145594763576, windows i686 145594763692, windows-11-arm 145594763584, macOS 145594763572, ubuntu x64 145594763670, ubuntu arm 145594763610); line counts re-checked from the saved logs
  found: conclusion success, 8 of 8 jobs green; each of the six check logs has exactly one 'the_webview2_switch_check_allows_the_late_browser_exit_and_nothing_else ... ok' line, exactly one 'switching_web_themes_on_webview2_closes_each_renderer_cleanly ... ok' line and zero FAILED or panicked lines. On Linux and macOS the switching test returns early (service_runs / no WebView2), so its ok there says nothing; the pure-text unit test really runs on every leg
  implication: the fix holds on every leg. One green i686 run alone is weak proof of a flake that failed 2 of 9 runs (a pass comes with p = 7/9 by luck); the proof is the unit test over the two recorded CI failure logs (which the old any-WARN check fails, mutant M1) plus every leg green

## Resolution

root_cause: "CPU contention on the 4-vCPU windows-latest runner for about 1.3-1.5 s right after the switching test's first close holds the WebView2 browser's shutdown (exit = contention + 0.1-0.25 s, probe) past BROWSER_EXIT_WAIT (1.5 s), so the host logs D-040's documented late-exit WARN; AND apps/sucrose/tests/portal.rs switching_web_themes_on_webview2_closes_each_renderer_cleanly failed on every ' WARN ' line, treating that documented outcome as a defect. Only i686 because that leg carries more CPU work (its portal binary is the slowest), not because the 32-bit host is slower (probe: identical)"
fix: "option A (maintainer, 2026-12-05): no product code change. The switching test checks each slot's log with a pure helper webview2_switch_problems: every WARN except D-040's late browser exit is a problem, every 'web profile kind=K wanted=W' line needs K == W, and every engine start needs its profile line. Unit test over the two CI failure logs (fixtures) and synthetic variants: retry, missing folder, K != W, another WARN, a start without its profile line all fail; the late-exit WARN alone and a clean log pass. Probe numbers recorded in docs/MEASUREMENTS.md; D-040 unchanged"
verification:
  target_test: { result: pass, note: "the_webview2_switch_check_allows_the_late_browser_exit_and_nothing_else passes the two CI failure logs (which failed the old check: each holds one ' WARN ' line); switching test green on x86_64 (1 run, 2 monitors) and i686 (4 runs)" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust: manual mutants at the fix site instead", mutant_killed: "4 of 4 (M1 old blanket WARN check, M2 every WARN allowed, M3 kind check dropped, M4 profile-count check dropped), each killed by the driving unit test" }
  no_op_deletion: { result: flagged, deletion_justified_by_rca: true, note: "the switching test's WARN check is relaxed for exactly one documented line (D-040's late browser exit, the maintainer's option A); it gains the K == W check and the profile-count check, so the consequences of a late exit still fail it" }
  adjacent_tests: { result: pass, suites_run: [cargo test --workspace, cargo clippy --workspace --all-targets -D warnings, cargo fmt --check] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "CI-only flake: the revert is mutant M1 (the old any-WARN check), which fails on the recorded CI logs' late-exit WARN; the reapplied helper passes them. The real flake cannot be reproduced locally without the probe's CPU burst; green CI on every leg is still owed" }
  ci_end_to_end: { result: pass, run: 47494605298, head: 670e8b8a, jobs: "8 of 8 green (conclusion success); check legs: windows x86_64 145594763576, windows i686 145594763692, windows-11-arm 145594763584, macOS 145594763572, ubuntu x64 145594763670, ubuntu arm 145594763610", discriminating_markers: "on every check leg 'the_webview2_switch_check_allows_the_late_browser_exit_and_nothing_else ... ok' and 'switching_web_themes_on_webview2_closes_each_renderer_cleanly ... ok', no FAILED or panicked line", note: "one green i686 run alone is weak proof of a 2-in-9 flake (p = 7/9 of a pass by luck); the real proof is the unit test over the two recorded CI failure logs (which the old any-WARN check fails) plus every leg green" }
  human_verify: { result: pass, date: "2026-12-05", by: "maintainer's checkpoint answer 'Bitince push et' (AskUserQuestion 2026-12-05T07:21Z); the orchestrator pushed after run 47491788611 and read run 47494605298", verdict: "confirmed fixed" }
  guardrail_verdict: accepted
  oracle_type: "specified (D-040's contract: the late browser exit WARN is allowed; a retry of the environment, a missing profile folder, a renderer on another profile kind than it wanted, a start without its profile line and any other WARN fail); fixtures are the two recorded CI failure logs"
  commits: [f4959af7 (fix: test helper, fixtures, MEASUREMENTS), 670e8b8a (session doc before the push)]
files_changed: [apps/sucrose/tests/portal.rs, apps/sucrose/tests/fixtures/renderer-logs/webview2-switch-late-exit-i686-47478931003.txt, apps/sucrose/tests/fixtures/renderer-logs/webview2-switch-late-exit-i686-47487300147.txt, docs/MEASUREMENTS.md]

## Prevention

five_whys:
  - branch: "environment (CI runner)"
    chain: "The switching test failed on the i686 leg -> the first renderer's browser exit passed BROWSER_EXIT_WAIT (WARN at 1519 / 1517 ms) -> the WebView2 browser's shutdown makes no progress while every CPU it may use is taken and ends 0.1-0.25 s after the contention (probe) -> the 4-vCPU windows-latest runner runs the portal binary's tests in parallel and the i686 leg carries the most CPU work (slowest portal binary, CEF tests overlapping) -> nothing gives the browser's shutdown CPU, and D-040 already accepts a late exit as a bounded, logged outcome."
  - branch: "code (test)"
    chain: "The test failed on any ' WARN ' line -> it was written when every exit stayed under the bound on the maintainer's 16-CPU machine (max 1.25 s under the suite) -> it encoded 'the runner always has spare CPU' instead of D-040's contract (bounded wait, WARN, profile folder kept for the next renderer) -> the earlier session webview2-browser-exit-can-exce raised the bound to 1.5 s from local numbers, which contention on a 4-vCPU runner can exceed by any amount."
and_gate: "yes: CPU contention of about >= 1.3 s right after a close AND a test that treated D-040's documented late-exit WARN as a failure; the fix removes the second condition only (the product behaviour is unchanged and documented)."
why_not_caught: "No gate exercised the test under the runner's CPU budget: locally (16 CPUs) the exit stays at 0.3-0.4 s; libtest captures the output of passing tests, so CI logs held no exit-time distribution; the windows-ci-red-05-18-f2 session saw the first 1519 ms exit and left it out of scope; code review accepted a blanket no-WARN assertion over a path whose WARN is a documented outcome."
recurrence_guard: "apps/sucrose/tests/portal.rs the_webview2_switch_check_allows_the_late_browser_exit_and_nothing_else over the fixtures apps/sucrose/tests/fixtures/renderer-logs/webview2-switch-late-exit-i686-{47478931003,47487300147}.txt (mutants M1-M4 killed); the helper webview2_switch_problems used by switching_web_themes_on_webview2_closes_each_renderer_cleanly fails on a retry, a missing profile folder, kind != wanted, a start without its profile line and any WARN but D-040's late exit; probe numbers in docs/MEASUREMENTS.md (2026-12-05 row); KB pattern: a test asserting 'no WARN' over a path whose WARN is a documented bounded-wait outcome flakes on CI under contention; assert the documented consequences instead, with the recorded CI failure logs as fixtures."

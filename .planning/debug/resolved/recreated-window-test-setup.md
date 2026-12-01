---
status: resolved
trigger: "04-81 F7: ignored desktop test a_recreated_main_window_is_embedded_again fails on its own setup (04-79), behaviour is right (maintainer chose: önce düzelt)"
created: 2026-12-01T02:17:02.043Z
updated: 2026-12-01T02:33:33.981Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

status_note: resolved 2026-12-01, fix aae962c3
bug_class: Mandelbug in the test setup (the outcome depends on how much of the first, killed service start reaches the log file); the cause itself (assertion scope) is deterministic once the first start's warning is in the file.
hypothesis: the negative assertion "no failure is reported" (engines.rs:1345) reads the whole Service log, which holds the first service start of single_app_service_ruled; that start always selects a theme whose folder does not exist yet and logs "no wallpaper: The folder of the selected theme ... does not exist.", but restart() kills it right after its endpoint answers, so the line reaches the file only when the start got that far and the non_blocking log worker flushed it before the kill. 04-81: 2/2 runs got that far (red); today 7/7 did not (green).
test: step 1 (red): make the setup deterministic by waiting in single_app_service_ruled until the first start logged its settled "no wallpaper, the service waits in the tray" line before the theme is written and the service restarted; the unchanged assertion must then fail on every run. Step 2 (green): scope the assertion to the log of the last service start (new common::last_start); must pass 3+ runs on the real desktop.
expecting: step 1 red with the first-start warning in the panic text; step 2 green on every run.
next_action: none (resolved; archived to .planning/debug/resolved/)

reasoning_checkpoint:
  hypothesis: "a_recreated_main_window_is_embedded_again fails because its negative assertion reads the Service log of BOTH service starts of single_app_service_ruled, and the first start (theme folder not yet written) logs 'no wallpaper:' whenever it gets that far and the non_blocking writer flushes before restart() kills it"
  confirming_evidence:
    - "04-81 panic texts (both runs): the only 'no wallpaper:' line is in the first start (pid 33128 / 28596), before 'dropping a connection' of the endpoint probe; the second start plays app-recreate and logs no failure"
    - "today 7/7 unchanged runs are green and the first start's file section stops after 2 or 7 lines (killed before its status), so presence of the line is timing-dependent"
    - "crates/sucrose-log uses tracing_appender::non_blocking: lines buffered at a TerminateProcess are lost"
  falsification_test: "if, with the first start forced to finish (wait for its no-wallpaper line), the unchanged assertion still passes, or if a 'no wallpaper:' line appears in the second start's log, the hypothesis is wrong (the latter would be a product defect)"
  fix_rationale: "the assertion is about the restarted service that plays the theme; scoping it to the log after the last 'the service is starting' line removes the first start (a setup artefact) from what it reads, and waiting for the first start to settle makes the setup state (and the guard) the same on every run instead of depending on kill timing"
  blind_spots: "the marker line 'the service is starting' is info level; a test started with a SUCROSE_LOG filter that hides it would fall back to the whole log (documented); other ignored tests were not rerun for the ~40 ms added setup wait beyond the single_app_service tests run here"
  candidate_causes:
    - "code (test): negative assertion over the whole multi-start Service log (confirmed)"
    - "environment/timing: kill of the first start vs non_blocking flush decides whether the line is in the file (contributing, explains 04-81 red vs today green)"
    - "code (product): the restarted service reports no wallpaper on a recreated window (eliminated by the 04-81 logs: the second start logs playing, no failure)"
  and_gate: "yes: red needs (1) the assertion reading the first start AND (2) the first start's warning flushed before the kill; the fix removes (1) and makes (2) deterministic"

## Symptoms
<!-- Written during gathering, then immutable -->

expected: the ignored desktop test `a_recreated_main_window_is_embedded_again` (apps/sucrose/tests/engines.rs) passes when the product behaviour is right: the Application test app (app-recreate fixture, `recreate` argument) destroys and recreates its main window, the renderer embeds the new window again, and no failure is reported.
actual: in 04-81 Task 1 (U3) the test failed on 2 of 2 runs, panicking at apps/sucrose/tests/engines.rs:1204 ("no failure is reported"), while its own logs show the behaviour is right: `application window embedded`, then `application window embedded again`, the old handle gone and the new window filling [0, 0, 1920, 1080]. The negative assertion `!service_log().contains("no wallpaper:")` reads the WHOLE Service log, which includes the test helper's first service start before `write_app_theme` created the theme folder; that start logs `WARN ... no wallpaper ... The folder of the selected theme app-recreate does not exist.`. The other Application tests use the same helper but have no such assertion.
errors: panic at engines.rs:1204 "no failure is reported" (target/round-e-probe/u3/ holds the 04-81 run logs).
timeline: test added in 04-79; first run red in 04-81 Task 1 (2026-11-30). Note: engines.rs changed since (976ab81e and d0b3f36e added tests); re-locate the assertion by name.
reproduction: `cargo test -p sucrose --test engines a_recreated_main_window_is_embedded_again -- --ignored --nocapture` on the real desktop (debug build; the test starts the service on its own scratch data).

## Eliminated
<!-- APPEND only -->

- hypothesis: the failure is deterministic on every run (Bohrbug in the setup)
  evidence: 7/7 runs of the unchanged test today (1 via cargo test into target/f7-red.log, 6 via the test binary into target/f7-red-loop-*.log) passed; the first start's file section stopped after 2 or 7 lines and never held "no wallpaper:"
  timestamp: 2026-12-01T02:22:23.970Z

- hypothesis: the product reports a failure for the recreated window
  evidence: in both 04-81 panic texts the second (restarted) start logs "wallpaper status status=Sucrose — playing Sucrose fixture: app-recreate" and no "no wallpaper" line; the renderer logs embed again with a new hwnd of the same pid filling [0, 0, 1920, 1080]; today's runs show the same
  timestamp: 2026-12-01T02:22:23.970Z

## Evidence
<!-- APPEND only -->

- timestamp: 2026-12-01T02:18:54.578Z
  checked: target/round-e-probe/u3/a_recreated_main_window_is_embedded_again.log (04-81 run)
  found: the panic text (Service log) holds two service starts, pid=33128 then pid=17760. The only "no wallpaper:" line is in the first start (13.353972Z WARN ... The folder of the selected theme app-recreate does not exist.) with start_wallpaper=false. The second start selects app-recreate (kind=Application, engine=AppEmbedder), spawns the renderer, logs "wallpaper status status=Sucrose — playing Sucrose fixture: app-recreate" and no "no wallpaper" line. The renderer logs show "application window embedded" (hwnd 0x5c09ac) then "embedded again" (hwnd 0x5d09ac, same pid 6128) filling [0, 0, 1920, 1080].
  implication: the product behaviour is right in that run; the assertion fails only on the first start's warning.

- timestamp: 2026-12-01T02:18:54.578Z
  checked: apps/sucrose/tests/engines.rs single_app_service_ruled (lines 70-101), apps/sucrose/tests/common/mod.rs TestService::start/restart (70-142), write_app_theme (592-615), service_log (668-682)
  found: single_app_service_ruled calls TestService::start (which deletes and recreates the scratch folder and selects the theme in Sucrose.json), then write_app_theme, then service.restart(). restart() spawns a new service on the same data folder; service_log joins every Log/Service.<date>.log, so both starts are in it. The design is deliberate ("The service is started again after the theme was written, as a restart of Sucrose would"), and TestService::start deletes the folder, so the theme cannot be written before the first start without changing the shared helper used by ~15 tests.
  implication: the defect is the test's assertion scope, not the product; the first-start warning is guaranteed on every run of every single_app_service test.

- timestamp: 2026-12-01T02:18:54.578Z
  checked: rg for negative assertions on service_log / logs in apps/sucrose/tests
  found: engines.rs:1345 is the only negative assertion on the Service log of a restarted service; the other single_app_service tests only wait for positive Service-log lines (wait_for_service_log) or read renderer logs (the first start spawns no renderer).
  implication: only a_recreated_main_window_is_embedded_again is affected; the fix belongs in that assertion (with a shared helper for the last start's log).

- timestamp: 2026-12-01T02:22:23.970Z
  checked: unchanged test on the real desktop at HEAD de0745e5 (debug build, app_wallpaper example rebuilt), 7 runs
  found: 7/7 green. Scratch Service log: the first start (killed by restart() about 70 ms after "the service is starting") wrote only 2 lines ("starting", "service started") in 5 runs and 7 lines in 2 runs, never its status line; the second start then imported the C# property caches itself. In 04-81 both runs' first starts wrote through "no wallpaper" and "dropping a connection" (the endpoint probe) in about 33 ms and the second start skipped the import.
  implication: whether the first start's warning is in the file is a race between the kill in restart() and the start's progress plus the log flush; the setup state (who imports the caches) also varies run to run.

- timestamp: 2026-12-01T02:22:23.970Z
  checked: crates/sucrose-log/src/lib.rs:43, apps/sucrose/src/main.rs:81
  found: the service logs through tracing_appender::non_blocking (a worker thread writes buffered lines; a TerminateProcess loses the buffer). Every start logs "the service is starting" (info) first, in main.rs.
  implication: "the service is starting" marks the start of each service's section of the joined Service log; the last one begins the log of the service the test is about.

- timestamp: 2026-12-01T02:23:10.768Z
  checked: step 1, the unchanged assertion with the setup made deterministic (single_app_service_ruled waits for "no wallpaper, the service waits in the tray" before write_app_theme and restart), real desktop, 3 runs (target/f7-red-settled.log, f7-red-settled-2.log, f7-red-settled-3.log)
  found: 3/3 red, each panicking at engines.rs:1347 ("no failure is reported"); the panic text holds exactly one "no wallpaper:" line, the first start's "The folder of the selected theme app-recreate does not exist.", followed by its endpoint probe drop; the second start plays app-recreate.
  implication: confirmed: the assertion fails whenever the first start's warning is in the file, independent of the product; the 04-81 red is reproduced deterministically.

- timestamp: 2026-12-01T02:25:26.052Z
  checked: step 2, the assertion scoped to common::last_start(service_log) with the deterministic setup, real desktop, 5 runs (target/f7-green-1..5.log) and the pure test the_log_of_the_last_start_leaves_out_the_starts_before_it (target/f7-pure.log)
  found: 5/5 green; in runs 2-5 the scratch Service log was checked and held the first start's "no wallpaper:" line each time (so the scoping, not luck, kept it out), and the renderer logged "embedded again". The pure test passes.
  implication: the fix removes the failure while the first-start warning is present on every run.

- timestamp: 2026-12-01T02:25:26.052Z
  checked: the 9 desktop tests that use single_app_service* (target/f7-app-tests.log, --test-threads=1)
  found: 9 passed, 0 failed in 50.5 s; no sucrose.exe or app_wallpaper.exe left running.
  implication: the settle wait in the shared setup does not break the other Application tests.

- timestamp: 2026-12-01T02:33:33.981Z
  checked: Phase 0 knowledge base (.planning/debug/knowledge-base.md, checked at archive time; it was not read before the investigation)
  found: no entry matches a negative assertion over a restarted test service's joined Service log; audio-bars-silent (a test expectation, not code) is the nearest class.
  implication: no known-pattern shortcut was missed.

- timestamp: 2026-12-01T02:33:33.981Z
  checked: cargo xtask ci (target/f7-xtask-ci.log, then target/f7-xtask-ci-2.log), cargo test --workspace --no-fail-fast (target/f7-test-workspace.log)
  found: first xtask ci: fmt and clippy ok; tests stopped at portal.rs switching_web_themes_on_webview2_closes_each_renderer_cleanly = Refused(RulePaused) with SPI_GETSCREENSAVERRUNNING=True and "rule active condition=ScreenSaver action=Pause" in its scratch Service log (the maintainer's 60 s screen saver, orchestrator note 12). The no-fail-fast run also had service::tests::a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused fail once (known load-sensitive; passed alone, target/f7-svc-alone.log). After the screen saver ended: the portal test passed alone (target/f7-portal-switch.log) and the second cargo xtask ci exited 0 (fmt, clippy, every test binary ok).
  implication: no regression from the change (portal.rs only gains an unused helper through common/mod.rs).

- timestamp: 2026-12-01T02:33:33.981Z
  checked: git commits
  found: aae962c3 fix(04-81): the recreated-window test reads only the restarted service's log (apps/sucrose/tests/common/mod.rs, apps/sucrose/tests/engines.rs; both w/lf before and after, nothing restored); 3f0c983a docs(04-81): F7 fixed, the recreated-window test reads only the restarted service's log (deferred-items.md, w/lf).
  implication: fix committed; F7 recorded as fixed.

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: test-setup defect (AND-gate of two conditions): (1) the negative assertion "no failure is reported" of a_recreated_main_window_is_embedded_again read the whole Service log of the scratch folder, which joins both service starts of single_app_service_ruled, and the first start always selects a theme whose folder is not written yet and logs "no wallpaper: The folder of the selected theme app-recreate does not exist."; (2) restart() kills that first start right after its endpoint answers, so the line is in the file only when the start got that far and the non_blocking log worker flushed it first (04-81: 2/2 red; 2026-12-01 at HEAD de0745e5: 7/7 green). The product is right: the restarted service plays the theme and embeds the recreated window.
fix: apps/sucrose/tests/common/mod.rs gets last_start(log), the part of a Service log from the last "the service is starting" line on (the whole log without one); the test asserts on last_start(&service_log(..)). single_app_service_ruled waits for the first start's "no wallpaper, the service waits in the tray" line before it writes the theme and restarts, so every run has the same setup and the guard is exercised on every run. A pure test the_log_of_the_last_start_leaves_out_the_starts_before_it covers last_start.
oracle_type: specified (the restarted service must not report "no wallpaper:"; last_start contract asserted with equality on the 04-81 two-start log, a one-start log, an empty log and a log without a start line)
verification:
  reproduction_before: real desktop, unchanged assertion with the settled setup: red 3/3 (target/f7-red-settled.log, -2, -3), panic at engines.rs:1347 with only the first start's "no wallpaper:" line; the unchanged test with the old setup was green 7/7 at de0745e5 (race), red 2/2 in 04-81
  reproduction_after: real desktop, scoped assertion: green 5/5 (target/f7-green-1..5.log), the first start's warning present in the scratch Service log in each checked run
  revert_signal: reverting the scoping (old whole-log assertion) with the final setup is exactly step 1: red 3/3
  regression: the 9 single_app_service desktop tests 9/9 green (target/f7-app-tests.log); pure test the_log_of_the_last_start_leaves_out_the_starts_before_it green; cargo xtask ci exit 0 (target/f7-xtask-ci-2.log)
  environment: real desktop runs on the maintainer's Windows 11 (DISPLAY1 + DISPLAY9), debug build; no maintainer check needed (test-only change)
  guardrail_verdict: accepted
commit: aae962c3
files_changed: [apps/sucrose/tests/common/mod.rs, apps/sucrose/tests/engines.rs]

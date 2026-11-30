---
status: resolved
trigger: "04-81 F4 (A5/A6): Portal'da Kullan ile başlatılan Application temaları SucroseInfo Arguments değerini uygulamaya iletmiyor — app-sound \"sound\" olmadan, app-launcher \"launcher\" olmadan başladı (maintainer chose: önce düzelt)"
created: 2026-11-30T22:25:36.668Z
updated: 2026-11-30T22:52:01.168Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: Bohrbug (deterministic)
hypothesis: CONFIRMED and FIXED (976ab81e), confirmed by the maintainer on the release build. Fleet::adopt_job refreshes the stored Assignment of a running slot field by field and leaves out Job::arguments (and Job::input), so every path that restarts an existing renderer onto a new job (Use with the Restart transition, Per display Use, display-mode Replace, engine change, the Restart prompt) brings the renderer back with the Arguments of the theme the slot was spawned for.
next_action: none: resolved (fix commit 976ab81e, session archived to .planning/debug/resolved/, knowledge base and 04 deferred-items F4 updated)

reasoning_checkpoint:
  hypothesis: "An Application program starts without its Arguments after a Portal Use because Fleet::adopt_job copies source/settings/kind/theme_dir/engine/web/properties into the slot's stored Assignment but not arguments, and the restarted renderer reads that stored Assignment at its Hello"
  confirming_evidence:
    - "service.rs adopt_job body lists the copied fields; arguments and input are absent; spawn() is the only place that builds a fresh Assignment (job.assignment) and it is not used when a slot already runs"
    - "unit tests a_restart_onto_... and a_per_display_use_onto_... fail before the fix: stored arguments None instead of Some(\"sound\") / Some(\"launcher\")"
    - "desktop test a_use_gives_the_program_of_an_application_theme_its_arguments fails before the fix: after the Use over IPC, app-engine logged started pid=8272 cmdline=...app_wallpaper.exe with no \"engine-class\" (target/dbg-args-red-desktop.log); same as the maintainer's 04-81 logs (app-sound pid 10616, app-launcher x4, app-engine x2)"
    - "a service start with the theme selected goes through spawn() and passes the Arguments (04-81 Task 1 and arguments_reach_the_application_as_one_quoted_argument)"
  falsification_test: "If after making adopt_job write arguments the desktop test still logs a command line without \"engine-class\", the loss is elsewhere (renderer argument_tail, Hello catch-up, app launch) and the hypothesis is wrong"
  fix_rationale: "The stored Assignment is the single source a restarted renderer reads; making adopt_job derive the whole assignment from the job (same constructor as spawn, exhaustive literal) removes the divergence between the spawn path and the restart path for arguments, input and any future Assignment field"
  blind_spots: "The release build in the Portal workflow was not rerun by me (the desktop test uses the debug service binary and the IPC Use the Portal sends); Span/Duplicate restart_with on the real desktop is covered only by the unit test (the desktop test is Per display); the Hello catch-up path (LoadSource when source/settings changed between reply and registration) does not resend arguments, but it only fires for an in-place load, which Application never uses"
  candidate_causes:
    - "code: adopt_job omits Assignment fields (arguments, input) -> CONFIRMED"
    - "data: the theme's SucroseInfo.json Arguments not parsed in the Use path (theme.info.arguments missing) -> ELIMINATED, job_for is shared with the start path and reads the same theme info"
    - "code (renderer): argument_tail in render/app.rs drops the tail on a restart -> ELIMINATED, the renderer only formats assignment.arguments, which unit tests show is None in the stored assignment"
  and_gate: "no: a single missing copy suffices; the start path differs only because spawn builds a fresh Assignment"

## Symptoms
<!-- Written during gathering, then immutable -->

expected: an Application theme whose SucroseInfo.json has "Arguments" (app-sound: "sound", app-launcher: "launcher", app-engine: "engine-class sound") starts its exe with those arguments whatever path starts it: the service starting with the theme already selected, AND a Use from the Portal (theme used kind=Some(Application) transition=Restart), AND (by the same rule) a display-mode change, a Duplicate/Span re-placement or an engine restart.
actual: in the 04-81 maintainer run (release build of HEAD 77e74e69 plus docs commits; Portal with SUCROSE_DATA_DIR=target\round-e, library target\round-e-lib\Library) every Application theme started by Use from the Portal ran WITHOUT its arguments. The test app logs its own command line: target/round-e-lib/Library/app-sound/app-wallpaper.log has `started pid=28312 cmdline="E:\...\app-sound\app_wallpaper.exe" "sound"` followed by `sound on` (Task 1, an unattended service start with app-sound already selected) and `started pid=10616 cmdline="E:\...\app-sound\app_wallpaper.exe"` with no argument and no `sound on` (Portal Use at 21:23:34Z, Service: `theme used kind=Some(Application) transition=Restart renderers=1`). target/round-e-lib/Library/app-launcher/app-wallpaper.log: pids 8512, 24572, 35632 and 13324 all started without `launcher` (Portal Uses at 21:21:56Z, 21:22:23Z, 21:22:30Z, 21:23:05Z). Consequences: the launcher path (Play! click) never ran; app-sound opened no audio session (audio-probe A6 read sessions=0); any real application that needs its Arguments starts wrong after a Use.
errors: none. No WARN or ERROR line about arguments in target/round-e/Log/Service.2026-11-30.log or Renderer-*.log; the renderer logs `application window embedded class=SucroseAppFixture ...` and `engine started engine="Application"` normally.
timeline: Application wallpapers arrived in 04-78 (Assignment.arguments added, PROTOCOL_VERSION 16), 04-79 (display modes, launchers) and 04-80. Their tests and the 04-81 Task 1 unattended proofs started the theme with the service (or through test helpers) and passed with arguments; the Portal Use path was first exercised by the maintainer in 04-81 (2026-11-30). Never worked on that path as far as known.
reproduction: with the release build, start the service with a scratch SUCROSE_DATA_DIR whose Library.Selected is another theme, then Use app-sound (the Portal's card menu → Use, i.e. the service's Use request over IPC) and read app-sound/app-wallpaper.log: the new `started pid=... cmdline=` line has no "sound". Starting the service with app-sound already selected passes "sound". Fixtures: `cargo xtask synth-library --app-fixtures` writes the seven app-* themes; the 04-81 scratch library target/round-e-lib/Library already has them.

## Eliminated
<!-- APPEND only -->

- hypothesis: the Use path reads the theme without its Arguments (a different theme loader or a cached library view)
  evidence: handle_use and the start path both call check_selected + job_for, and job_for sets Job::arguments from theme.info.arguments for an Application theme
  timestamp: 2026-11-30T22:31:13.413Z

- hypothesis: the renderer (render/app.rs argument_tail) drops the arguments when it restarts
  evidence: the unit tests show the stored Assignment the restarted renderer reads already has arguments None; the renderer formats only what the assignment carries
  timestamp: 2026-11-30T22:31:13.413Z

## Evidence
<!-- APPEND only -->

- timestamp: 2026-11-30T22:27:46.746Z
  checked: knowledge-base.md for argument / Application / Use / assignment entries
  found: no matching entry (volume entries concern Fleet::new, not assignment refresh)
  implication: no known pattern; investigate fresh

- timestamp: 2026-11-30T22:27:46.746Z
  checked: apps/sucrose/src/service.rs job_for (6531-6585), handle_use (5546-5700), selected_job (739)
  found: job_for sets Job::arguments = theme.info.arguments for an Application theme; the service start (selected_job/plan_for) and the Portal Use (handle_use) both call job_for, so the Job of a Use DOES carry the arguments
  implication: the arguments are lost after the Job is built, between the Job and the Assignment the restarted renderer reads

- timestamp: 2026-11-30T22:27:46.746Z
  checked: Fleet::spawn (service.rs ~5297), Fleet::adopt_job (~6023), restart_with (~6213), retarget (~6127), replace_theme (~5255)
  found: spawn inserts job.assignment(...) (exhaustive struct literal incl. arguments). adopt_job only overwrites source, settings, kind, theme_dir, engine, web, properties, properties_kind and time_base of the existing assignments; it never touches arguments (or input). restart_with, retarget (Per display Use, display-mode Replace via replace_theme) call adopt_job and then send Close; the renderer comes back and reads its stored assignment again (restart_slot doc: "reading its assignment again")
  implication: any restart of an existing slot onto a new theme keeps the arguments of the theme the slot was spawned for

- timestamp: 2026-11-30T22:27:46.746Z
  checked: target/round-e/Log/Service.2026-11-30.log and target/round-e-lib/Library/app-*/app-wallpaper.log
  found: every Application Use (21:17:02, 21:21:56, 21:22:21, 21:22:23, 21:22:28, 21:22:30, 21:23:05 x2, 21:23:34) logged transition=Restart renderers=1 (renderer already running -> restart_with). app-sound started with "sound" six times (service starts with it selected, spawn path) and without it once (pid 10616, the Use at 21:23:34). app-launcher (4 starts) and app-engine (2 starts) never got their arguments; the slot had been spawned for a Video/app-plain theme (arguments None)
  implication: matches the hypothesis exactly: spawn path passes, Restart-after-adopt_job path drops

- timestamp: 2026-11-30T22:30:39.735Z
  checked: new unit tests in apps/sucrose/src/service.rs (a_restart_onto_an_application_theme_gives_the_next_start_its_arguments, a_per_display_use_onto_an_application_theme_gives_the_next_start_its_arguments), run before any fix (target/dbg-args-red-unit.log)
  found: both FAILED: stored assignment arguments left None, right Some("sound") / Some("launcher") after restart_with and retarget+restart_slot
  implication: hypothesis confirmed at unit level for the Restart transition (Span/Duplicate/single, engine change, Restart prompt) and the Per display / display-mode Replace path

- timestamp: 2026-11-30T22:31:13.413Z
  checked: ignored desktop test a_use_gives_the_program_of_an_application_theme_its_arguments (apps/sucrose/tests/engines.rs), run before the fix on the real desktop, scratch data under target/tmp/portal/app-use-arguments (target/dbg-args-red-desktop.log)
  found: FAILED: app-plain embedded, Use app-engine over the Portal IPC -> UseOutcome::Applied, the program logged started pid=8272 cmdline="...\\app-engine\\app_wallpaper.exe" without "engine-class"
  implication: the defect reproduces end to end through the service's Use request, as in the maintainer run

- timestamp: 2026-11-30T22:39:15.842Z
  checked: after the fix: the two unit tests, the desktop test (4 runs), the adjacent desktop launcher test, cargo xtask ci
  found: unit tests ok (target/dbg-args-green-unit.log); desktop test ok 4/4: the program's command line ends with "engine-class" and the newest embedded window has class Engine (target/dbg-args-green-desktop.log, dbg-args-stab-0..2.log); the_play_button_of_a_launcher_is_clicked_and_its_window_embeds ok (spawn path unchanged); cargo xtask ci exit 0 (fmt, clippy -D warnings, 67 test binaries ok, target/dbg-args-ci.log); nothing left running (tasklist: no sucrose.exe, no app_wallpaper.exe)
  implication: the fix works through the service's real Use request on the desktop and breaks nothing

- timestamp: 2026-11-30T22:39:15.842Z
  checked: revert-and-reconfirm and manual mutants (no cargo-mutants/Stryker in the repo)
  found: adopt_job hunk reverted -> both unit tests FAIL (target/dbg-args-revert.log); mutant "arguments: None" in Job::assignment_at -> both FAIL (dbg-args-mutant-args.log); mutant "*assignment = next" -> "let _ = next" -> both FAIL (dbg-args-mutant-noassign.log); reapplied -> both pass (dbg-args-reapply.log)
  implication: the driving tests check the root cause (the stored assignment), not a symptom

- timestamp: 2026-11-30T22:52:01.168Z
  checked: maintainer re-check of 04-81 A5/A6 on the release build (target/release/sucrose.exe built 01:38 local after the service.rs change; Portal started 22:40:38Z with SUCROSE_DATA_DIR=target\round-e, old logs moved to target/round-e/Log-04-81), run by the orchestrator, logs read by the orchestrator
  found: app-launcher Use (Service 22:41:59.514 `theme used kind=Some(Application) transition=Restart renderers=1`): target/round-e-lib/Library/app-launcher/app-wallpaper.log `started pid=16272 cmdline="E:\...\app-launcher\app_wallpaper.exe" "launcher"`, `launcher shown`, `launcher play clicked`; Renderer 22:41:59.852 `sucrose_platform::os_windows::app: application launcher clicked pid=16272`, 22:42:00.808 `application window embedded class=SucroseAppFixture hwnd=0x310c46 pid=16272 ... rect=[0, 0, 1920, 1080]`. app-sound Use (22:42:18.342 theme used ... Restart): app-sound/app-wallpaper.log `started pid=22152 cmdline="...\app-sound\app_wallpaper.exe" "sound"`, `sound on`; `cargo xtask audio-probe --label a6-recheck --duration-ms 8000`: `audio session pid=22152 role=application level=1.000 peak=0.049994 audible=0.049994`, sessions=1 audible_sessions=1. Extra on the same run (04-81 addendum, not this fix): Heavy + Focus Pause -> `audio level applied sessions=1 level=0.00`, probe level=0.000 audible=0, back to level 1.00 / audible 0.049994 after each resume (target/round-e-probe/A6b-probe.txt; maintainer "a6 tamam"). Maintainer verdict on F4: "f4 tamam" (confirmed fixed). Portal and service stopped with taskkill; no sucrose or app_wallpaper process left
  implication: the Portal Use path (Restart transition onto an already running renderer) now gives the program its Arguments on the release build; the original 04-81 symptom (app-sound pid 10616 and app-launcher pids 8512/24572/35632/13324 without arguments) no longer occurs

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: Fleet::adopt_job (apps/sucrose/src/service.rs) refreshed the stored Assignment of the slots of a theme field by field and left out Job::arguments (and Job::input). Every restart of an already running renderer onto a new job (Use with the Restart transition, Per display Use, display-mode Replace, engine change, Restart prompt) therefore came back with the Arguments (and input settings) of the theme the slot was first spawned for; only spawn() built a fresh Assignment, so a service start with the theme already selected worked.
fix: Job::assignment_at builds every Assignment field with an exhaustive struct literal; Job::assignment (spawn) and the new Job::reassigned (restart) both go through it; Fleet::adopt_job replaces each stored assignment of the theme's slots with job.reassigned(kept) (keeping slot, monitor, rect, web_profile, time_base) plus the sound-rule settings (playback_for), instead of copying fields one by one. The theme's Arguments and the input settings now reach a restarted renderer, and a future Assignment field cannot be left out of the restart path. docs/FEATURES.md Application row (F4 sentence -> Fixed note) and Mouse/keyboard row (input settings on a restart) updated.
oracle_type: derived (model: a restarted renderer's stored assignment must equal what a fresh spawn of the same job stores, job.assignment + playback_for) plus specified (the program's command line ends with the theme's quoted Arguments, D-30)
verification:
  target_test: { result: pass, tests: [service::tests::a_restart_onto_an_application_theme_gives_the_next_start_its_arguments, service::tests::a_per_display_use_onto_an_application_theme_gives_the_next_start_its_arguments, engines.rs a_use_gives_the_program_of_an_application_theme_its_arguments (ignored, real desktop, 4/4)] }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker/cargo-mutants; two manual mutants at the fix site", mutant_killed: true }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a (the per-field copies are replaced by a full rebuild that writes more fields, not fewer) }
  adjacent_tests: { result: pass, suites_run: [cargo xtask ci (fmt, clippy -D warnings, cargo test --workspace), engines.rs the_play_button_of_a_launcher_is_clicked_and_its_window_embeds (ignored, desktop)] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  guardrail_verdict: accepted
  real_desktop_vs_tests: "real desktop, debug build (scratch target/tmp/portal/app-use-arguments): Per display Use over the service's IPC Use request, red before and green after the fix. Real desktop, release build, maintainer workflow (Portal, SUCROSE_DATA_DIR=target\\round-e): Use of app-launcher started the program with \"launcher\", Play! clicked, main window embedded; Use of app-sound started it with \"sound\" and the audio probe read its session audible (level 1.000, peak 0.049994); maintainer: \"f4 tamam\". Span/Duplicate restart_with, engine change and Restart prompt proven by unit tests only"
  human_verification: { result: confirmed, by: maintainer, verdict: "f4 tamam", build: release, date: 2026-11-30 }
files_changed: [apps/sucrose/src/service.rs, apps/sucrose/tests/engines.rs, docs/FEATURES.md]
eol: service.rs w/lf (unchanged), engines.rs w/lf (unchanged), docs/FEATURES.md w/crlf kept (202 CR, no final newline) after the A5/A6 re-check sentence was added; no restore was needed
commit: 976ab81e fix(04-81): a Use restarts an Application wallpaper with its theme's Arguments

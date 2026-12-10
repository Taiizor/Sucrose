---
status: resolved
trigger: "gpui-panic-logged-twice: A panic inside a GPUI callback of the Portal is logged twice: the real panic and, 26 ms later, a second `panicked` at library/core/src/panicking.rs:225:5 (the abort of a panic that cannot unwind through an extern callback). Found by 05-75 log check G1 (SVC-05), 2026-12-10."
created: 2026-12-10T16:00:37.453Z
updated: 2026-12-10T16:55:19.662Z
goal: find_and_fix
---

## Current Focus

status: resolved (machine-proven; fix commit 89f7b8ab)
bug_class: Bohrbug (deterministic)
reasoning_checkpoint:
  hypothesis: "A panic that reaches a nounwind frame (GPUI's platform window_procedure, unsafe extern \"system\", no catch_unwind in release builds) makes Rust raise a second panic with the fixed text 'panic in a function that cannot unwind' and run the hook again before abort; the hooks log (and the service/renderer hook reports) every hook call as a crash, so one crash gives two ERROR 'panicked' lines (and two reports in the service/renderer)."
  confirming_evidence:
    - "RED child-process tests with the real hooks and a panic inside a Rust extern \"C\" fn: two ERROR panicked lines, the second at /rustc/20ddd017.../library/core\\src\\panicking.rs:225:5 (same as the 05-75 log); service hook 'crash report saved' twice"
    - "real crash-test Portal stderr (target/debug-gpui-panic/real-run-portal-stderr.txt): second panic 'panic in a function that cannot unwind' with frames panic_nounwind (225) <- panic_cannot_unwind (350) <- gpui_windows platform window procedure <- async_task RawTask run <- CallWindowProcW; then 'thread caused non-unwinding panic. aborting.'"
  falsification_test: "the hypothesis is wrong if the second hook call carried another text or no earlier panic preceded it; the RED tests and the real stderr show exactly the predicted text after the first panic"
  fix_rationale: "the hook now recognizes Rust's follow-up abort (fixed text + an earlier panic seen) and logs it once at INFO without reporting or handing over; the first panic is still the one crash, so the cause (double counting of one crash) is addressed, not the log symptom"
  blind_spots: "the text match depends on Rust keeping 'panic in a function that cannot unwind' / 'panic in a destructor during cleanup' (core says to keep them in sync with UnwindTerminateReason::as_str); if a toolchain changes them the follow-up becomes a second panicked line again, which the child tests catch; PanicHookInfo::can_unwind would be the exact signal but is unstable"
  candidate_causes:
    - "code: the hooks count every hook call as a crash (CONFIRMED)"
    - "code (dependency): gpui-pre-windows runs tasks inside an extern \"system\" window procedure without catch_unwind in release (contributing; pinned D-059 fork, not patched)"
    - "environment: release vs debug build (debug gpui wraps handle_msg in catch_unwind + process::abort, so no second hook call)"
    - "config: non-blocking log writer losing lines before abort (eliminated, see Eliminated)"
  and_gate: "yes: the duplicate needs both a panic inside a nounwind frame (GPUI/OS callback, release build) AND a hook that counts the follow-up; only the hook part is ours to change"

## Symptoms

- expected: one panic of the Portal is logged once (`panicked` with its location; for the crash-test build `note=crash test`), no other ERROR line; the crash dialog opens once and the report is saved as now
- actual: the Portal log has two `panicked` lines at ERROR: crash.rs:274:9 (note=crash test, 15:29:11.236Z) and 26 ms later library/core/src/panicking.rs:225:5. The crash process had already started and the report was saved, so what the user sees worked
- errors: second `panicked` line at core/src/panicking.rs:225:5 (target/round-d-logs/Portal.2026-12-10.log)
- started: 05-61 (Portal panic hook and crash dialog); measured by 05-75 G1 (target/crash-test build, SUCROSE_CRASH_TEST=portal)
- reproduction: build the `crash-test` feature into target/crash-test (see apps/sucrose-portal/Cargo.toml and crash.rs arm_crash_test, CRASH_TEST_VARIABLE), run the Portal with SUCROSE_CRASH_TEST=portal on scratch data, read the Portal log for `panicked` lines

## Eliminated

- hypothesis: "the non-blocking log writer (tracing_appender::non_blocking) loses the panic lines because Rust aborts right after the hook"
  evidence: "probe (temporary test, removed): 8 child runs with the real sucrose_log::init, reporting off (fastest hook path), panic in an extern \"C\" fn: every log file had the panicked line and the INFO abort line (target/debug-gpui-panic/probe-flush.log); the real crash-test run also kept every line"
  timestamp: 2026-12-10T16:55:19.662Z
- hypothesis: "a second crash dialog or report comes from the Portal's second hook call"
  evidence: "HANDED_OVER.swap already returned early on the second call; the 05-75 log and the real run show one 'crash process started' and one 'crash dialog shown'"
  timestamp: 2026-12-10T16:55:19.662Z

## Evidence

- timestamp: 2026-12-10T16:26:31.764Z
  checked: target/round-d-logs/Portal.2026-12-10.log lines 47-50
  found: "ERROR panicked crash.rs:274:9 note=crash test (15:29:11.236), INFO crash process started (.245), ERROR panicked /rustc/20ddd017.../library/core\\src\\panicking.rs:225:5 (.262), INFO crash report saved (.264, from the crash process). No second crash process (HANDED_OVER guard held)."
  implication: the hook ran twice in the crashed Portal; only the log line is duplicated, the hand-over guard already prevents a second dialog
- timestamp: 2026-12-10T16:26:31.764Z
  checked: rust-src core/src/panicking.rs (1.99 source on this machine; 1.100.1 is rustc 20ddd0171, the hash in the log)
  found: "line 225:5 is the panic_nounwind_fmt call inside panic_nounwind. panic_cannot_unwind (lang item, called by codegen when an unwind reaches a nounwind function such as extern \"system\") calls panic_nounwind(\"panic in a function that cannot unwind\"); panic_in_cleanup calls panic_nounwind_nobacktrace(\"panic in a destructor during cleanup\") at line 233. Both texts are fixed ('Keep the text in sync with UnwindTerminateReason::as_str'). PanicHookInfo::can_unwind is unstable (feature panic_can_unwind), so a stable hook can only tell the follow-up by its text."
  implication: the second line is the std-generated follow-up of the first panic, not a new fault; it can be recognized by its fixed text
- timestamp: 2026-12-10T16:26:31.764Z
  checked: std rust_panic_with_hook (panicking.rs) behaviour
  found: "panic_count::increase aborts without the hook only for a panic inside the hook (PanicInHook) or always-abort; a nounwind panic raised during unwinding runs the custom hook again, then 'thread caused non-unwinding panic. aborting.'"
  implication: the hook sees exactly one extra call per panic that reaches a nounwind boundary, followed by abort
- timestamp: 2026-12-10T16:26:31.764Z
  checked: gpui-pre-windows 6043e55 src/dispatcher.rs, src/platform.rs, src/window.rs
  found: "foreground tasks (cx.spawn) run in run_foreground_task, reached from the platform window's window_procedure (unsafe extern \"system\"); it wraps handle_msg in catch_unwind + process::abort only under cfg!(debug_assertions); release builds call handle_msg bare. The window procedure of GPUI windows (window.rs:1566, extern \"system\") has no catch_unwind at all, and background tasks run in run_work_callback / run_timer_callback (extern \"system\" threadpool callbacks)."
  implication: in a release Portal every panic in GPUI code (tasks, render, events, background executor) ends with the follow-up abort and a second hook call; a debug build aborts via catch_unwind without a second hook call
- timestamp: 2026-12-10T16:26:31.764Z
  checked: apps/sucrose-portal/src/crash.rs on_panic and apps/sucrose/src/crash.rs on_panic
  found: "Portal: logs ERROR 'panicked' for every hook call, then HANDED_OVER.swap guards the hand-over (one dialog). Service/renderer: logs ERROR 'panicked' and calls record_panic for every hook call, no once-guard, so with reporting allowed a follow-up writes a SECOND report (message 'panic in a function that cannot unwind', location core panicking.rs)."
  implication: same root cause in the 05-59 hook, with a worse effect (duplicate report sent by telemetry)
- timestamp: 2026-12-10T16:26:31.764Z
  checked: extern callbacks reachable in the service and renderers (grep unsafe extern \"system\"/\"C\" fn)
  found: "service main loop: sucrose-platform event_loop loop_proc only queues events and run() drains after DispatchMessageW returns, so the service's handler does not run inside a nounwind frame; but platform callbacks (app.rs watch_window/note_window WinEvent hooks, surface.rs surface_proc/above_proc/order_guard_proc/location_watch_proc), engine callbacks (gif present window_proc, MF window_proc and notify_event COM callbacks, mpv/vlc/CEF C callbacks, WebView2 windows-rs COM handlers) are all nounwind frames without catch_unwind"
  implication: the renderers (and the service through its platform callbacks) can hit the same follow-up, so the fix belongs in both hooks
- timestamp: 2026-12-10T16:30:41.187Z
  checked: RED run of the new child-process tests (target/debug-gpui-panic/red-portal.log, red-service.log): a child installs the real hook and panics inside a Rust extern "C" fn (the same nounwind boundary as GPUI's window_procedure)
  found: "child stderr has 'panic in a function that cannot unwind' and the child aborts. Portal hook: two ERROR panicked lines, crash.rs:828:9 then /rustc/20ddd017.../library/core\\src\\panicking.rs:225:5 (the exact location of the 05-75 log). Service hook (reporting on): two ERROR panicked lines AND 'crash report saved' twice (two reports for one crash)."
  implication: hypothesis CONFIRMED by direct reproduction; the service/renderer hook has the same defect with a duplicate report as extra effect
- timestamp: 2026-12-10T16:55:19.662Z
  checked: GREEN after the fix (target/debug-gpui-panic/green-*.log)
  found: "Portal crash tests 12 passed, service crash tests 7 passed, sucrose-core crash_report 8 passed; child logs show one ERROR panicked and one INFO 'the panic cannot unwind further, the process ends note=panic in a function that cannot unwind'; the service child wrote one report whose Message is the original panic"
  implication: target tests green
- timestamp: 2026-12-10T16:55:19.662Z
  checked: unattended real run of the crash-test build (cargo build --release -p sucrose -p sucrose-portal --features sucrose/crash-test,sucrose-portal/crash-test --target-dir target/crash-test), sucrose-portal.exe --no-focus with SUCROSE_CRASH_TEST=portal on fresh scratch target/debug-gpui-panic/data (ConsentAnswered true, TelemetryData/ExceptionData/DiscordConnect false, AppVisible false); log copy target/debug-gpui-panic/real-run-Portal.log
  found: "16:38:31.779 ERROR panicked location=apps\\sucrose-portal\\src\\crash.rs:292:9 note=crash test; .789 INFO crash process started; .790 INFO the panic cannot unwind further, the process ends note=panic in a function that cannot unwind; .811 crash process: crash report not saved reporting=off; 16:38:32.193 crash dialog shown reporting=off. One panicked line, no other ERROR line, one crash process. The service exited by itself when the Portal was gone; the crash dialog process (PID 4200) was closed by taskkill /PID; no sucrose process or WerFault left."
  implication: the user-visible contract holds on the real GPUI path: one panicked line, one dialog; the report path is proven by the service child test (one report) and unchanged in the crash process (HANDED_OVER guard, one hand-over)
- timestamp: 2026-12-10T16:55:19.662Z
  checked: fix-acceptance signals (revert, mutants, adjacent tests)
  found: "revert of the fix branch in both hooks (tests kept): both child tests fail with left 2 right 1; reapplied: pass. Hand mutants: M1 drop 'earlier_panic &&' in panic_kind -> core test fails; M2 change the cleanup text in the list -> core test fails; M3 PANICKED.swap -> PANICKED.load in the Portal hook -> child test fails. cargo xtask ci (fmt, clippy -D warnings, test --workspace) exit 0; cargo test --workspace 3891 passed, 0 failed"
  implication: the fix is what removes the duplicate, and the tests bite at the fix site

## Resolution

root_cause: "A panic that reaches a frame that cannot unwind (GPUI runs every foreground task and window event inside unsafe extern \"system\" window procedures, release builds without catch_unwind) makes Rust raise a second, non-unwinding panic with the fixed text 'panic in a function that cannot unwind' (core::panicking::panic_cannot_unwind -> panic_nounwind, panicking.rs:225:5), and std runs the panic hook again for it before aborting. Both hooks (Portal 05-61, service/renderer 05-59) treated every hook call as a crash of its own: the Portal logged a second ERROR 'panicked' (its HANDED_OVER guard already prevented a second dialog); the service/renderer hook logged twice and wrote a second crash report."
fix: "89f7b8ab: sucrose_core::crash_report::panic_kind(message, earlier_panic) -> PanicKind::{Crash, UnwindAbort} (UnwindAbort only for Rust's two fixed abort texts after the hook already saw a panic in the process). Both hooks keep a PANICKED flag, take the message first (message_of) and, for UnwindAbort, log one INFO 'the panic cannot unwind further, the process ends' with note=<Rust's text> and return before logging panicked, reporting or handing over. docs/FEATURES.md crash row: the 'Also open: logged twice' sentence replaced by the new log contract."
verification:
  target_test: { result: pass, tests: ["apps/sucrose-portal/src/crash.rs crash::tests::a_panic_that_cannot_unwind_out_of_a_callback_is_logged_once", "apps/sucrose/src/crash.rs crash::tests::a_panic_that_cannot_unwind_out_of_a_callback_is_logged_and_reported_once", "crates/sucrose-core/src/crash_report.rs crash_report::tests::only_rusts_abort_text_after_a_panic_is_the_unwind_abort"] }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; three hand mutants at the fix site instead", mutant_killed: "M1 no earlier-panic check, M2 changed abort text, M3 flag never set" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "the fix adds an early return only for Rust's own follow-up abort of an already logged panic (RCA: it is not a crash); it still logs one INFO line, and every other panic keeps the full path" }
  adjacent_tests: { result: pass, suites_run: ["cargo xtask ci (fmt --check, clippy --workspace --all-targets -D warnings, test --workspace)", "cargo test --workspace: 3891 passed"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  real_run: "crash-test Portal on scratch: one ERROR panicked (note=crash test), one INFO abort line, one crash process, crash dialog shown"
  guardrail_verdict: accepted
proves: "the 05-75 G1 finding (crash-test panic logged twice) is fixed: one Portal panic is one ERROR panicked line, the dialog opens once, the report path is unchanged and written once. No requirement status changed (SVC-05 stays for /gsd-verify-work)."
service_and_renderer: "Can hit it: the service main loop only queues inside its window procedure (sucrose-platform event_loop), but platform callbacks (WinEvent hooks in app.rs, surface.rs window procedures) and every engine callback in the renderers (gif/MF window procedures, MF COM notify callbacks, mpv/vlc/CEF C callbacks, WebView2 COM handlers) are nounwind frames without catch_unwind; before the fix such a panic gave two panicked lines and two reports. Fixed by the same change."
oracle_type: specified (the log contract: one panicked line per crash, one report; Rust's fixed abort text)
files_changed: [crates/sucrose-core/src/crash_report.rs, apps/sucrose-portal/src/crash.rs, apps/sucrose/src/crash.rs, apps/sucrose/Cargo.toml, Cargo.lock, docs/FEATURES.md]

## Prevention

five_whys:
  - "Why two lines? The hook ran twice for one crash. Why? Rust calls the hook for its own non-unwinding follow-up panic. Why did the panic reach a nounwind frame? GPUI (pinned dependency) runs tasks inside an extern \"system\" window procedure without catch_unwind in release. Why did the hook count it? It had no notion of a follow-up: every call was a crash."
  - "Branch (environment): debug builds of gpui wrap handle_msg in catch_unwind + process::abort, so debug runs and the 05-61 unit tests never saw the second call; only a release crash-test run (05-75) did."
why_not_caught: "no gate existed for this class: the 05-59/05-61 tests panicked on plain threads (which unwind normally) or called record_panic/encode directly; no test panicked inside a nounwind frame, and the only release run with a real panic was the 05-75 maintainer checkpoint, whose log check G1 found it"
recurrence_guard: "the two child-process tests (panic inside an extern \"C\" fn under the real hook) in apps/sucrose-portal/src/crash.rs and apps/sucrose/src/crash.rs, and crate sucrose-core crash_report::tests::only_rusts_abort_text_after_a_panic_is_the_unwind_abort (fails if Rust's texts or the earlier-panic rule change); KB pattern below"

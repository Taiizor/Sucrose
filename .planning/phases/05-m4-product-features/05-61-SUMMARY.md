---
phase: 05-m4-product-features
plan: 61
subsystem: portal-crash-dialog
tags: [crash-dialog, panic-hook, watchdog, native-fallback, crash-test, svc-05, d-31]
requires:
  - phase: 05-m4-product-features
    provides: "05-59: sucrose_core::crash_report (CrashReport, AppKind::Portal, write_report, exception_object, scrub_home) and the installation ID in the Welcome; 05-56: ConsentAnswered, ExceptionData and the installation ID in PortalSettings"
provides:
  - "apps/sucrose-portal/src/crash.rs: install, update_context, CrashPayload, MAX_PAYLOAD_BYTES, encode, read_payload, save_report, Outcome, ReportEnvironment, restart_command, CRASH_TEST_VARIABLE, CRASH_TEST_MESSAGE"
  - "apps/sucrose-portal/src/crash_window.rs: CrashDialog, DialogContent, Actions, open_crash_window, native_fallback, run, DIALOG_WIDTH, DETAILS_MAX_HEIGHT"
  - "Portal argument --crash (alone or with --no-focus); Args.crash"
  - "sucrose_platform::{show_error_box, error_sound}"
  - "crash-test Cargo feature of sucrose-portal and the variable SUCROSE_CRASH_TEST=portal"
  - "localize: PORTAL root Locales/Watchdog and prefix Watchdog.; keys Portal.Crash.*"
affects: [05-62, 05-71, 05-72, 05-73, 05-74, 05-75]
plan_head_before: 04b82919f0cbe9cd812ca8a60dc3f99e073aa7d5
plan_head_after: dfdf858dfaee5118bcddacc79cb7f401162e601e
actuals:
  tokens: 32000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A crash dialog from a separate process of the same executable (--crash) that gets the panic and the last service view on stdin, so the crashed process is never asked to draw anything and the crash process never reads the settings file (D-11)"
    - "Everything the dialog does outside its window (clipboard, browser, restart) and the native fallback go through seams (Actions, native_fallback), so no test writes the clipboard, opens a browser or shows a message box"
key-files:
  created:
    - apps/sucrose-portal/src/crash.rs
    - apps/sucrose-portal/src/crash_window.rs
    - crates/sucrose-platform/src/os_windows/message_box.rs
  modified:
    - apps/sucrose-portal/Cargo.toml
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - Cargo.lock
key-decisions:
  - "The reporting line of the dialog says what happened: the 'saved' line only when the crash process wrote a valid report; allowed but not written (no data folder, a refused field, a write error) shows the 'nothing was saved' line"
  - "The panic hook is installed by main() at the normal start, not by PortalApp::new, so no GPUI test that panics can start a crash process"
  - "The log line 'panicked' repeats the message only for the deliberate crash-test message (note=crash test); every other panic logs its location only, because a message can hold a path"
requirements-completed: []
coverage:
  - id: D1
    description: "A panic in the Portal logs panicked and starts sucrose-portal.exe --crash, handing it the message, location, backtrace and the last service view on stdin, once per process"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/crash.rs#crash_payload_holds_the_message_location_trace_and_the_last_settings"
        status: pass
      - kind: e2e
        ref: "crash-test build run on scratch data: panicked note=crash test, crash process started, crash dialog shown reporting=off"
        status: pass
    human_judgment: false
  - id: D2
    description: "The crash process writes one Sucrose.Portal report (UserName -, Sid the installation ID) only when reporting is allowed, and nothing when off or unanswered"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/crash.rs#crash_no_report_is_written_when_reporting_is_off_or_unanswered"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/crash.rs#crash_a_report_is_written_once_with_the_portal_app_id_when_allowed"
        status: pass
      - kind: e2e
        ref: "target/debug/sucrose-portal.exe --crash --no-focus with payload-off and payload-on on scratch data"
        status: pass
    human_judgment: false
  - id: D3
    description: "The 520 px Watchdog dialog: icon, heading, body, reporting line, details panel (160 px, scrolls, selectable), Copy Details, Get Help, Restart Sucrose, Close"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/crash_window.rs#crash_dialog_shows_the_reporting_line_for_on_and_off"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/crash_window.rs#crash_dialog_details_toggle_copy_and_the_empty_text"
        status: pass
    human_judgment: true
    rationale: "The look of the dialog was read from PrintWindow captures of its own window by the executor; the maintainer has not looked at it, and the dialog at 100 % and 150 % scaling and on the mixed-DPI pair was not checked"
  - id: D4
    description: "Native message box fallback with the UI-SPEC text, system error sound on open"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/crash_window.rs#crash_the_native_fallback_shows_the_ui_spec_text_only_when_the_window_did_not_open"
        status: pass
    human_judgment: true
    rationale: "show_error_box (MessageBoxW) and error_sound (MessageBeep) were never called in a test or run, by the desktop-safety rule; only the decision and the text handed to them are proven"
  - id: D5
    description: "The crash-test feature is off by default, absent from CI and xtask, and arms one panic 5 s after the window opened"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/crash.rs#crash_test_feature_is_off_in_a_default_build"
        status: pass
      - kind: e2e
        ref: "target/crash-test build, SUCROSE_CRASH_TEST=portal, scratch data with both switches off"
        status: pass
    human_judgment: false
  - id: D6
    description: "The dialog mirrors in Arabic and Hebrew"
    requirement: SVC-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/crash_window.rs#rtl_crash_dialog_mirrors"
        status: pass
    human_judgment: true
    rationale: "Proven by layout bounds in the test platform; the dialog was not looked at in Arabic or Hebrew on screen in Round D (backstop of the plan)"
duration: 39 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 61: The Portal crash dialog Summary

**A Portal panic starts `sucrose-portal.exe --crash`, a separate process that gets the panic and the last service view on stdin, writes a legacy Sucrose.Portal report only when reporting was allowed, and shows the 520 px Watchdog dialog (details, Copy Details, Get Help, Restart, Close) with a native message-box fallback, and a build-only `crash-test` feature proves it end to end.**

## Performance

- **Duration:** 39 min
- **Started:** 2026-12-09T19:24:00Z
- **Completed:** 2026-12-09T20:03:00Z
- **Tasks:** 2
- **Files modified:** 43 (25 of them the regenerated legacy locale files and 2 new Rust modules plus one platform module)

## Accomplishments

- The hook (`crash::install`) logs `panicked` with the location, hands one JSON payload (at most 256 KiB, cut by halving the longest text) to the same executable started with `--crash`, once per process, with a 15 s wait so a slow start cannot hold the crashed Portal for ever. The context (language, theme mode, consent answered and ExceptionData, installation ID) follows every Welcome and Changed (`crash::update_context`).
- The crash process reads stdin with a hard cap, saves the report only when the payload allows it and the report validates, opens the dialog, plays the error sound, and falls back to `show_error_box` when the window did not open (a `catch_unwind` around the GPUI run covers a failing window system). It never reads `Sucrose.json`, never starts the service and installs no hook.
- `crash_window.rs` is the dialog of D-31 with the UI-SPEC layout, mirrored through `theme::row` and the logical-edge helpers; the details are one selectable markdown fence whose backtick fence is longer than any backtick run in the text.
- `sucrose_platform::{show_error_box, error_sound}` (MessageBoxW with MB_OK, MB_ICONERROR and MB_SYSTEMMODAL; MessageBeep with MB_ICONHAND) with stubs on the other OSes.
- The legacy `Watchdog.*` texts come translated into all 25 languages (PORTAL root and prefix added, `cargo xtask localize` regenerated the 25 legacy files); the 12 new `Portal.Crash.*` keys are English until 05-71..74.
- `crash-test` feature: with `SUCROSE_CRASH_TEST=portal` a crash-test build panics once 5 s after its window opened.

## What was run and what was only read

Run: the 7 plan tests of Task 1 and the 2 of Task 2 by exact name ("... ok" lines in `target/vlog/61-1.log`, `61-2.log`); 11 more tests of mine; the portal crash tests 60 times and the sucrose-platform lib test binary 20 times (0 failures, note 4); `cargo xtask ci` (fmt, clippy, tests: 3765 passed, 0 failed; the sucrose-config migrate test did not fail this time); `cargo clippy -p sucrose-portal --features crash-test -D warnings`; `cargo xtask localize --check` (`legacy.en.yml is current`, 0 stale; it exits 1 on the expected missing translations of earlier Round D keys and the new ones); the `--crash --no-focus` process on scratch data with a reporting-off and a reporting-on payload (no `Cache/Report` after the first, exactly one report with `UserName` `-` and the given `Sid` after the second, `crash dialog shown reporting=off` and `=on` in the Portal log); the crash-test build in `target/crash-test` run once on scratch data with both switches off (`panicked` with `note=crash test`, `crash process started`, `crash dialog shown reporting=off`, no `Cache` folder). Two PrintWindow captures of the dialog's own window were read (closed, and with the details panel temporarily forced open by an uncommitted edit that was reverted). Every process I started was killed (`tasklist` shows no sucrose process); the real %APPDATA%\Sucrose was not touched, no desktop capture, no input, no clipboard write, no browser, and the native message box was never shown (the fallback is proven through its seam).

Only read, not run: the macOS and Linux stubs of the two new platform functions (not compiled here, they mirror `pick_save_path`'s); `MessageBoxW` and `MessageBeep` themselves; Restart Sucrose starting a real Portal (proven through `restart_command`, never spawned); Get Help opening the browser (recorded through `Actions`).

## Task Commits

1. **Task 1: panic hook, --crash window, report, platform box and sound** - `87725363` (feat)
2. **Task 2: crash-test feature, FEATURES and ARCHITECTURE notes** - `dfdf858d` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

- `apps/sucrose-portal/src/crash.rs` - the panic hook, the payload, the report of the crash process, the restart command, the crash-test arming
- `apps/sucrose-portal/src/crash_window.rs` - the dialog, its actions, the native fallback, the crash process entry `run`
- `crates/sucrose-platform/src/os_windows/message_box.rs` - `show_error_box` and `error_sound`
- `apps/sucrose-portal/src/main.rs` - `--crash`, the hook install, the crash-test arming (feature only)
- `apps/sucrose-portal/src/app.rs` - `update_context` on every Welcome and Changed
- `docs/FEATURES.md`, `docs/ARCHITECTURE.md` - the crash dialog row and the crash process

## Decisions Made

See key-decisions. Further: the details panel text is one selectable text view (`TextView::markdown` over a fenced block) because the pinned gpui-kit has no plain selectable text; each line is wrapped in the run of its own first strong letter.

## Names later plans rely on

New public names: `crash::{install(no_focus), update_context(&PortalSettings), CrashPayload, MAX_PAYLOAD_BYTES, encode, read_payload, save_report, Outcome, ReportEnvironment, restart_command, CRASH_TEST_VARIABLE, CRASH_TEST_MESSAGE}`, `crash_window::{CrashDialog, DialogContent, Actions, CopySink, LinkOpener, open_crash_window, native_fallback, run, DIALOG_WIDTH, DETAILS_MAX_HEIGHT}`, `Args.crash`, `sucrose_platform::{show_error_box, error_sound}`, `SUCROSE_CRASH_TEST`, the keys `Portal.Crash.{Title,Body,ReportOn,ReportOff,Restart,Details,HideDetails,CopyDetails,Copied,Help,Fallback,Empty}` (and the legacy `Watchdog.{WindowTitle,ErrorMessage,StackTrace,CloseButton}` now in REQUIRED_KEYS), the log lines `panicked`, `crash process started`, `crash dialog shown reporting=<on|off>`, `crash report saved`, `crash report not saved reporting=off`.
New tests a later plan may run: `crash_payload_holds_the_message_location_trace_and_the_last_settings`, `crash_mode_takes_only_no_focus_beside_it`, `crash_no_report_is_written_when_reporting_is_off_or_unanswered`, `crash_a_report_is_written_once_with_the_portal_app_id_when_allowed`, `crash_dialog_shows_the_reporting_line_for_on_and_off`, `crash_dialog_details_toggle_copy_and_the_empty_text`, `crash_restart_starts_the_portal_without_the_crash_test_variable`, `rtl_crash_dialog_mirrors`, `crash_test_feature_is_off_in_a_default_build`, `crash_the_native_fallback_shows_the_ui_spec_text_only_when_the_window_did_not_open`. Nothing was renamed or moved. The PORTAL localize target now also has the root `Locales/Watchdog` and the prefix `Watchdog.`; `AWAITING_TRANSLATION` has `Portal.Crash.` (05-74 removes the list).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The localize change landed in Task 1's commit**
- **Found during:** Task 1 (the window title and the Close button are legacy `Watchdog.*` keys, and `REQUIRED_KEYS` must resolve them)
- **Fix:** the PORTAL root, the `Watchdog.` prefix and the regenerated 25 `legacy.*.yml` files are in `87725363`; Task 2 keeps the feature, the feature test and the docs. `rtl_crash_dialog_mirrors` is in Task 1's commit for the same reason (it needs the new view); Task 2's verify runs it as written.
- **Commit:** 87725363

**2. [Rule 3 - Blocking] The hook is installed by `main()`, not in app.rs**
- **Issue:** the plan names app.rs for `crash::install()`; `PortalApp::new` also runs in dozens of GPUI tests, where a panic would start a crash process (a window on the maintainer's desktop). app.rs only calls `update_context`.
- **Files modified:** apps/sucrose-portal/src/main.rs

**3. [Rule 3 - Blocking] A new platform file and one windows crate feature**
- **Issue:** `MessageBeep` lives in `Win32::System::Diagnostics::Debug` in windows 0.62; I added the feature `Win32_System_Diagnostics_Debug` to `crates/sucrose-platform/Cargo.toml` (no new package) and put the two functions in `os_windows/message_box.rs` (like `save_dialog.rs`) instead of in os_windows.rs.

**4. [Rule 3 - Blocking] serde and serde_json became normal dependencies of sucrose-portal**
- Both are workspace dependencies already used by other members; `serde_json` moved from dev-dependencies. Cargo.lock gains the one line `"serde"` in the portal's list; no package was added.

**5. [Rule 2 - Missing critical] The reporting line follows what was saved, not what was allowed**
- A report that was allowed but could not be written (no data folder, a field the server would refuse, a write error) would otherwise be announced as saved, which T-05-128 forbids.

**6. [Orchestrator note 15] `Portal.Crash.` appended to `AWAITING_TRANSLATION` in xtask/src/localize.rs** (not in the plan's files for that purpose).

**7. [Duplication, noted] The report helpers of the Portal copy five small functions of apps/sucrose/src/analytic.rs** (`cut`, `name_or_default`, `architectures`, `operating_system`, `operating_system_build`) and the GUID maker of `privacy.rs`, because a binary crate cannot be imported and the plan does not list sucrose-core. A later plan can move them into sucrose-core.

**8. [Plan wording] `Portal.Crash.Empty`** repeats the text of the legacy `Watchdog.ErrorEmpty` as the plan's key list asks; the legacy key is unused.

**9. [Extra doc] docs/ARCHITECTURE.md** got the paragraph on the crash process (notes 13), and the `panicked` log line repeats the message only for the crash-test message so the verify can find it.

---

**Total deviations:** 9 (4 blocking, 1 missing critical, 4 notes). **Impact:** none on the plan's goal; no scope creep.

## Issues Encountered

- `#[test]` in the new window module resolved to GPUI's test macro through `use super::*` and recursed forever; the test module imports its names explicitly (the same rule as main.rs's tests).
- clippy's `type_complexity` and `assertions_on_constants` needed `CopySink`/`LinkOpener` aliases and a `let` before the feature assert.
- The first crash-test build into `target/crash-test` took about 6 minutes (E: had 78 GB free afterwards).

## Known Stubs

None.

## Observations for /gsd-verify-work and later plans

- The crash dialog's title bar still draws minimize and maximize buttons (the window is not resizable; the TitleBar component draws them).
- With the OS language Turkish and no stored language, the dialog showed the legacy Turkish Close (`Çıkış`) next to English `Portal.Crash.*` texts: expected until 05-71..74 translate the 12 new keys.
- Not checked in Round D (plan backstops): the dialog at 100 % and 150 % scaling and on DISPLAY1 plus DISPLAY9; the dialog in Arabic and Hebrew on screen; Restart Sucrose and Get Help clicked by a person.
- SVC-05 is not marked Complete here (the service and renderer notices and the real-server acceptance follow, case 2 in 05-75).

## Threat Flags

None beyond the plan's register (T-05-128..130 mitigated: written only when allowed and saved, no hook in the crash process, a 256 KiB cap and a once-per-process hand-over, the feature off by default and scanned).

## Next Phase Readiness

The Portal's crash path is complete; 05-62 and the later Round D plans can build the service and renderer notices on the same `Portal.Crash`/`Watchdog` strings.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*

## Self-Check: PASSED

Found: crash.rs, crash_window.rs, message_box.rs; commits 87725363 and dfdf858d are ancestors of HEAD.

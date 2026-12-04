---
phase: 05-m4-product-features
plan: 10
subsystem: ui
tags: [portal, startup, priority, uac, dialog, gpui, i18n, tray-04, ui-04]

requires:
  - phase: 05-m4-product-features
    provides: "05-08 Scheduler in the Portal (startup_answer_toast, StartupRefusal toasts), 05-09 Priority in the service (Capabilities.priority_startup, SetStartup(Priority) on the startup-change worker, UacRefused and EntryNotKept answers)"
provides:
  - "dialogs::priority::PriorityDialog::open(window, cx, on_confirm, on_keep): the Priority confirmation"
  - "The Startup select can choose Priority (through the dialog); it rests while a change is open and recovers when the connection ends without an answer"
  - "ServiceLink::grant_service_foreground and sucrose_ipc::Connection::peer_pid: the service process is handed the right to take the foreground right before SetStartup(Priority)"
  - "Keys ApplicationStartup.{PriorityConfirmTitle, PriorityConfirmBody, PriorityConfirm, PriorityNote}; the legacy key ApplicationStartup.Warning.Close reworded to Keep Current Startup (REPLACED_KEYS, sucrose.en.yml, REQUIRED_KEYS); LaterTip and NotYet removed"
affects: [05-11, 05-14, 05-15, 05-16, 05-17, 05-18]

actuals:
  tokens: 14000
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 62347964e09af4af657ae080d8ce345f96cb4dc3
plan_head_after: 68e5c36af18ed1217ff0b4327acb6c624c2a3d22

tech-stack:
  added: []
  patterns:
    - "A confirmation dialog whose Enter is the dialog's own Confirm action: the on_ok handler activates the focused button and keeps in every other case, so an unaimed Enter never confirms"
    - "A select that rests while its request is open (pending flag), is put back on the stored value when the connection ends, and sends no read meanwhile"
    - "Dialog focus moves to a button in the frame after the dialog is drawn (on_next_frame); GPUI tests drive it with draw plus simulate_next_frame. Focusing the handle right after open_dialog, the recipe of docs/GPUI.md, gives the same start in the view tests (post-execution review, MH-4)"

key-files:
  created:
    - apps/sucrose-portal/src/dialogs/priority.rs
  modified:
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/ipc.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - crates/sucrose-ipc/src/lib.rs
    - crates/sucrose-ipc/tests/socket.rs
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - .planning/phases/05-m4-product-features/05-UI-SPEC.md
    - docs/GPUI.md  # post-execution review
    - apps/sucrose/tests/portal.rs  # post-execution review

key-decisions:
  - "The Priority note is the Info alert in the row footer (UI-SPEC), not a sentence in the description: startup_note returns no sentence for a present Priority, priority_note_shown decides the alert"
  - "The Startup select rests for every mode while its request is open, not only for Priority: the service answers a second SetStartup at once with the stored mode"
  - "The service's process id comes from the pipe (Connection::peer_pid through interprocess peer_creds), so the Portal needs no protocol change"

requirements-completed: []

coverage:
  - id: D1
    description: "Choosing Priority opens the confirmation and sends nothing; only Turn On Priority Startup sends one SetStartup(Priority); Keep, Escape and a click outside send nothing and put the select back"
    requirement: TRAY-04
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_needs_the_confirmation"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_dialog_keyboard"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_dialog_buttons_by_click"
        status: pass
    human_judgment: false
  - id: D2
    description: "UacRefused and EntryNotKept answers show their toast and put the select back on the stored mode; a prompt refused on a request that leaves Priority has a toast of its own (post-execution review, RP-1)"
    requirement: TRAY-04
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_refused_reverts_the_select"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_entry_not_kept_reverts_with_its_toast"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#settings_startup_a_refused_prompt_has_the_text_of_the_direction_asked_for"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_left_refused_keeps_priority_with_the_toast_of_leaving"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Priority Info alert in the row footer and the NoEntry note for a stored Priority without its token"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_without_its_entry_notes_no_entry"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_with_its_entry_shows_its_info_note_in_the_footer_and_no_sentence"
        status: pass
    human_judgment: true
    rationale: "The alert's look in the footer was not captured or looked at; only that it is built from the stored mode and the token is tested"
  - id: D4
    description: "The Startup select rests until the answer of the open request and recovers when the connection ends without one"
    requirement: TRAY-04
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_select_rests_until_the_answer_of_the_open_request"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_select_recovers_when_the_service_goes_without_an_answer"
        status: pass
    human_judgment: false
  - id: D5
    description: "The service process is handed the foreground right before SetStartup(Priority); the real UAC prompt coming to the front"
    requirement: TRAY-04
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc/tests/socket.rs#each_end_names_the_process_of_the_other"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#the_connecting_end_of_the_pipe_names_the_service_process"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/general.rs#priority_needs_the_confirmation"
        status: pass
    human_judgment: true
    rationale: "Windows may still show the prompt as a flashing taskbar button; this needs the maintainer's real prompt at the 05-18 checkpoint. No step of 05-18-PLAN asks where the prompt appeared (S4 and S3 ask for the toast, the select and the note under the row), so the orchestrator of the review carries that question to the checkpoint (post-execution review, MH-3)"
  - id: D6
    description: "The Keep button reads Keep Current Startup and the 25 legacy files no longer define the key"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/i18n.rs#keep_button_reads_keep_current_startup"
        status: pass
      - kind: unit
        ref: "xtask/src/localize.rs#keep_key_drops_the_startup_warning_close_label_phase_5_rewords"
        status: pass
    human_judgment: false

duration: 23min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 10: Priority startup in the Portal Summary

**Priority startup is chosen in the Portal through a confirmation dialog (Keep Current Startup holds the focus), with the Info alert, the resting Startup select, the foreground handoff to the service and the reworded Keep label.**

## Performance

- **Duration:** 23 min
- **Started:** 2026-12-04T06:19:00Z
- **Completed:** 2026-12-04T06:42:00Z
- **Tasks:** 2
- **Files modified:** 37 in all: 25 generated `legacy.*.yml` plus 12 written by hand (7 of the plan's list: general.rs, priority.rs, dialogs/mod.rs, sucrose.en.yml, i18n.rs, localize.rs, FEATURES.md; 5 beyond it, see Deviations: app.rs, ipc.rs, sucrose-ipc lib.rs, sucrose-ipc tests/socket.rs, 05-UI-SPEC.md). Counting the generated files as one entry, 13 of the 14 allowed.

## Accomplishments

- `PriorityDialog`: title, body and buttons from the UI-SPEC keys; Turn On Priority Startup is the only way to the request; Keep, Escape and a click outside put the select back on the stored mode; the focus starts on Keep.
- The Startup select takes Priority where `Capabilities.priority_startup` is true (the "Not available on {OS}" reason stays where it is false, and such an option opens no dialog); `LaterTip` and `NotYet` are gone.
- Footer: the Info alert while Priority is stored with its token; the NoEntry note (names Normal) while its token is missing.
- The select rests while a request is open (no second request, no read, a pick is put back) and shows the stored mode again when the connection ends without an answer.
- Right before the request the Portal hands the service the right to take the foreground (`allow_set_foreground` with the pid read from the pipe).
- `ApplicationStartup.Warning.Close` is reworded in `REPLACED_KEYS`, `sucrose.en.yml` and `REQUIRED_KEYS`; the 25 legacy files lost the key through `cargo xtask localize`.
- FEATURES startup row and the UI-SPEC copy table are updated.

## Task Commits

1. **Task 1: Priority is chosen through its confirmation** - `cd46cca8` (feat)
2. **Task 2: The reworded legacy key and the FEATURES row** - `68e5c36a` (feat)

**Plan metadata:** the docs commit that holds this file.

## Files Created/Modified

- `apps/sucrose-portal/src/dialogs/priority.rs` - the confirmation dialog.
- `apps/sucrose-portal/src/settings/general.rs` - options, notes, `choose_startup`, `confirm_priority`, the resting select, the GPUI and unit tests.
- `apps/sucrose-portal/src/ipc.rs` - the service pid slot and `grant_service_foreground`.
- `crates/sucrose-ipc/src/lib.rs` - `Connection::peer_pid`.
- `apps/sucrose-portal/src/app.rs` - passes the window to `GeneralPage::set_connected`.
- `apps/sucrose-portal/locales/*`, `i18n.rs`, `xtask/src/localize.rs` - keys, the replaced key, tests.
- `docs/FEATURES.md`, `05-UI-SPEC.md` - the startup row and two copy rows.

## Decisions Made

See key-decisions. No new D-id: D-36 and D-053 apply.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The orchestrator's foreground handoff needs the service's pid, which the Portal did not have**
- **Found during:** Task 1
- **Issue:** `allow_set_foreground(pid)` needs the service's process id; neither `Welcome` nor the link carried it.
- **Fix:** `Connection::peer_pid` (interprocess `peer_creds`, no protocol change), kept by the supervisor in an atomic that `ServiceLink::grant_service_foreground` reads; a test-only grant counter proves the grant comes with the confirmed request and not before.
- **Files modified:** crates/sucrose-ipc/src/lib.rs, crates/sucrose-ipc/tests/socket.rs, apps/sucrose-portal/src/ipc.rs
- **Verification:** `each_end_names_the_process_of_the_other` (passes on Windows; on other OSes the assertion is skipped, not compiled here; both ends are the test process, so it shows that an id is reported, not whose), `the_connecting_end_of_the_pipe_names_the_service_process` (post-execution review, CO-2: a started service, whose id the connecting end reports), `priority_needs_the_confirmation` (the grant comes with the confirmed request and not before).
- **Committed in:** cd46cca8

**2. [Rule 1 - Bug] Enter in the dialog never reached the focused button**
- **Found during:** Task 1 (the keyboard test)
- **Issue:** the dialog binds Enter to its own Confirm action, so a focused button gets no key down and no click; with the default handler Enter would have closed the dialog as a confirm.
- **Fix:** `on_ok` activates the focused button: Turn On Priority Startup only when it holds the focus, Keep Current Startup in every other case.
- **Files modified:** apps/sucrose-portal/src/dialogs/priority.rs
- **Verification:** `priority_dialog_keyboard`, `priority_needs_the_confirmation`.
- **Committed in:** cd46cca8

**3. [Rule 2 - Missing critical] A read while a change is open, and a select left on a pick when the connection ends**
- **Found during:** Task 1 (orchestrator note on the 20 s exit bound)
- **Issue:** `RefreshStartup` on re-opening the page would be answered with the stored mode and clear the pending request while the prompt is open; a lost connection left the select on the pick.
- **Fix:** `on_opened` sends no read while pending; `GeneralPage::set_connected(connected, window, cx)` (new `window` parameter, one caller in app.rs) shows the stored mode again.
- **Files modified:** general.rs, app.rs
- **Verification:** `priority_select_rests_until_the_answer_of_the_open_request`, `priority_select_recovers_when_the_service_goes_without_an_answer`.
- **Committed in:** cd46cca8

**4. [Rule 3 - Blocking] `PriorityDialog::open` takes a fourth argument**
- The plan names `open(window, cx, on_confirm)`; Escape and a click outside must put the select back, so `on_keep` is the fourth argument (it runs for every close except Turn On Priority Startup).

**5. [Docs] 05-UI-SPEC.md gets two rows** (the orchestrator asked for the turned-off Priority option; the stored Priority without its token is the second), and the FEATURES row says how the elevated verb refuses a malformed Userinit value (05-09 CO-5) and how an unreadable one is treated (MH-5), as the orchestrator asked.

---

**Total deviations:** 5 (1 bug, 1 missing critical, 2 blocking, 1 docs). **Impact:** all inside the plan's slice; 5 hand-written files beyond the plan's list, 13 entries of the 14 allowed.

## Issues Encountered

- GPUI tests do not run next-frame callbacks by themselves: the focus-on-Keep step needed `draw` plus `simulate_next_frame` in the test helper. The real window draws continuously.
- Space on a focused button did not activate it in the GPUI test (observed while debugging, not tested or fixed); Enter and Tab are covered.

## Verification (what ran, what was only read)

Ran: `cargo test -p sucrose-portal priority_` (12 passed), `general` (58), `i18n` (20); `cargo test -p xtask localize` (29); `cargo xtask localize --check` (current); `cargo test -p sucrose-ipc each_end_names_the_process_of_the_other`; the priority_ binary looped 70 times with 0 failures; `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast`: 2971 passed, 0 failed, 77 suites (2960 before). No process of mine is left running.

Not run: no Linux or macOS build (the `peer_creds` Pid is an i32 there; the conversion is a `try_from` under two allows); no real service, no real UAC prompt, no HKLM or Userinit write (machine safety); no capture of the dialog or the footer alert. The FEATURES sentences about 05-09's CO-5 and MH-5 were written from the 05-09 SUMMARY, not from the code; the MH-5 sentence was since checked against the code and scoped to a change of mode (post-execution review, MH-2).

## Names later plans rely on

- New: `dialogs::priority::PriorityDialog::open(window, cx, on_confirm, on_keep)`; `general::priority_note_shown(mode, entry_present, priority_startup)`; `GeneralPage::{choose_startup, confirm_priority, show_stored_startup, stored_startup, startup_rests}` (private); `ServiceLink::grant_service_foreground`; `sucrose_ipc::Connection::peer_pid`; keys `ApplicationStartup.{PriorityConfirmTitle, PriorityConfirmBody, PriorityConfirm, PriorityNote}` and `Warning.Close` in `sucrose.en.yml` and `REPLACED_KEYS`.
- Changed: `GeneralPage::set_connected(connected, window, cx)` (was `(connected, cx)`); `startup_note` returns no sentence for a present Priority and the NoEntry sentence for a stored Priority without its token; `startup_refusal_text(refusal, asked, stored)` (was `(refusal, stored)`; post-execution review, RP-1).
- Added by the post-execution review: the key `ApplicationStartup.UacRefusedLeave` (`sucrose.en.yml`, `REQUIRED_KEYS`); the test marks `priority-keep` and `priority-confirm` on the dialog's buttons.
- Kept: `startup_options(scheduler_startup, priority_startup)`, `startup_note(mode, entry_present, legacy, disabled, scheduler_startup, priority_startup)`, `GeneralPage::new(link, window_backdrop, scheduler_startup, priority_startup, background, window, cx)`, `startup_answer_toast`, `send_startup`, `on_startup`.
- Removed: keys `ApplicationStartup.LaterTip` and `ApplicationStartup.NotYet`.

## Threat Flags

| Flag | File | Description |
|------|------|-------------|
| threat_flag: process-handoff | apps/sucrose-portal/src/ipc.rs | The Portal reads the pid of the other end of its own per-user pipe and lets that process take the foreground once. It sends nothing new and widens no endpoint; the effect on the UAC prompt is unverified: no step of 05-18-PLAN asks where the prompt appears, and the orchestrator of the review carries the question to the 05-18 checkpoint (post-execution review, MH-3). |

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- What 05-18 holds for this plan, as planned: S4 (the Windows permission window refused), S3 (allowed) and S5 (None, allowed) are the real-machine run of Priority through the maintainer's own UAC prompt. S4 asks that the error toast appears and the select returns to Normal, S3 that the select stays on Priority and the note appears under the row, S5 names no expectation. Where the Windows permission window appears is asked in no step, and neither is the look of the confirmation. This summary first said that S3 includes whether the prompt comes to the front after the foreground grant and whether the dialog and the footer alert look right; that was wrong (post-execution review, MH-3).
- For the checkpoint, carried there by the orchestrator of the review (05-18-PLAN.md is not edited by this plan): at S4, the first real prompt of the run, and at S3, whether the Windows permission window opened in front of the Portal or stayed a flashing taskbar button. The answer goes into the 05-18 SUMMARY and into the Priority sentence of the FEATURES startup row, which until then says that the effect of the foreground grant is unverified.
- 05-14..05-17 bring back the translations of the Keep button.

## Post-execution review

Run on 2026-12-04 by the orchestrator's reviewers. All seven findings were re-checked against the code at HEAD, the plan, 05-18-PLAN.md and the legacy sources (`src/`, read-only), found true and fixed, one commit each, in this order. For MH-4 the half about the focus recipe was settled by a run, and it went the other way than the finding's title: the recipe of docs/GPUI.md works.

- **RP-1: A refused prompt while leaving Priority shows the toast that tells the user to choose Priority again** (`fa6cdb9d`). `startup_refusal_text(refusal, asked, stored)` takes the mode asked for: a refused prompt on a request for None, Normal or Scheduler was the removal of Priority's entry and gets the new key `ApplicationStartup.UacRefusedLeave` ("Turning off Priority startup needs administrator permission, so startup stays {mode}. Choose the startup mode again and allow the Windows prompt."), also when that entry was left next to another stored mode; a request for Priority keeps the UI-SPEC text. The key is in `sucrose.en.yml` and `REQUIRED_KEYS`, with a row in the 05-UI-SPEC copy table and a clause in the FEATURES startup row; no translation was written. The wording is new copy: it is to be confirmed by the maintainer at the 05-18 checkpoint.
- **CO-1: No test runs the dialog's two button click handlers; the prohibition is test-proven for the Enter path only** (`74902ac6`). The two footer buttons carry the test marks `priority-keep` and `priority-confirm` (`debug_selector` on the `Button` itself, nothing changes in a release build), and the view test `priority_dialog_buttons_by_click` presses Keep Current Startup, the backdrop beside the dialog and Turn On Priority Startup with the pointer of the GPUI test window: the first two send nothing, hand over no foreground right, close the dialog and put the select back; the third sends the one `SetStartup(Priority)`.
- **CO-2: each_end_names_the_process_of_the_other cannot tell the peer's process id from the caller's own** (`6ef1c5e8`). `the_connecting_end_of_the_pipe_names_the_service_process` in `apps/sucrose/tests/portal.rs` starts a service on its scratch folder, connects as the Portal does and asserts that `peer_pid` is the id of the service process and not the test's own; it sends no request. The comment of the in-process test says what that test shows.
- **MH-4: docs/GPUI.md still gives the dialog-focus recipe this plan found not to work for its dialog; the new lesson is recorded only in the SUMMARY** (`d706d909`). docs/GPUI.md no longer says that `on_ok` is not needed with a custom footer: Enter is the dialog's own `Confirm` and never reaches a footer button, so a dialog whose buttons must act on Enter sets `on_ok` as `priority.rs` does. The focus recipe stays and names both forms that were run; the entry on view tests gets the `on_next_frame` recipe and the pointer recipe. The comments in `priority.rs` and in the test helper no longer give the reason that was not proven (the code is unchanged).
- **MH-2: FEATURES startup row says a stored Priority "reads as present" when Userinit cannot be read; the read that feeds the Portal row treats it as absent** (`f58c532c`). The row scopes the rule to a change of mode (a request that leaves a stored Priority counts the token as there, and `remove_all_startup_entries` tries once) and says that the read behind the Portal's row counts an unreadable value as absent, so the row then shows the NoEntry note, not the Info alert. No code changed: what the row should show for "cannot tell" is the maintainer's to decide.
- **RP-4: FEATURES does not record that the legacy "Administrator Rights Warning" dialog is replaced and that the confirmation is new** (`6bcdc73a`). The row records as changed behavior that the C# Portal asked nothing before the elevation and answered a failed or refused one with the modal message box, that the Rust Portal asks first and answers with a toast, and that `Warning.Title` and `Warning.Message` are no longer shown.
- **MH-3: The foreground grant's check is deferred to the 05-18 checkpoint, but 05-18-PLAN.md has no step that asks for or records it** (`96ea936e`). The D5 rationale, the threat flag and "Next Phase Readiness" of this summary say what S4, S3 and S5 ask as planned and that the orchestrator of the review carries the question where the Windows permission window appears to the checkpoint; 05-18-PLAN.md is not edited by this plan.

Other statements of this summary corrected in place with it: the D1, D2 and D5 proofs name the tests the review added, the dialog-focus line under patterns-established, the verification line of deviation 1, the sentence on the MH-5 text under "Not run", the names under "Names later plans rely on", and the two files only the review touched in key-files.

What the run for MH-4 showed (`cargo test -p sucrose-portal priority_`, GPUI test platform, no window on the desktop; `priority.rs` and the test helper were restored after each run):
- `window.focus(&handle, cx)` right after `open_dialog`, the recipe of docs/GPUI.md, in place of the `on_next_frame` block: 14 of 14 pass, also with the two frame calls taken out of the test helper.
- No focus call at all: 6 fail at their first "tab enter" (no request), so the tests do tell where the focus started.
- The `on_next_frame` block as committed, with the two frame calls taken out of the helper: the same 6 fail; with one round of them instead of two, 14 pass.
- `on_ok` taken out: the same 6 fail, because Tab and then Enter on Turn On Priority Startup closes the dialog and sends nothing.
The committed code keeps `on_next_frame`, which works; nothing was compared on a real window.

Seen on the way, outside this plan and not changed: the restart prompt (`dialogs/restart.rs`, Phase 4) focuses Restart now and sets no `on_ok`. A throwaway view test (removed again) pressed Enter on the open prompt: the dialog closed and no `RestartWallpapers` was sent, so Enter there acts as Later. It is left to the maintainer.

Left to the maintainer, nothing of it decided here: the wording of `UacRefusedLeave` (05-18 checkpoint); where the Windows permission window appears after the foreground grant (carried to the 05-18 checkpoint by the orchestrator); what the Portal's row should show when the Userinit value cannot be read (MH-2); Enter on the restart prompt.

What ran for the review (Windows toolchain, this machine; logs under `target/vlog/fix10-*.log`):
- `cargo fmt --all` (no change, `--check` exit 0), `cargo clippy --workspace --all-targets -- -D warnings` (exit 0), `cargo test -p sucrose-portal` (547 passed, 544 before the review), `cargo test -p sucrose-ipc` (88, 1 and 10 passed), `cargo test -p xtask` (180 passed, 1 ignored), `cargo xtask localize --check` (current), `cargo test -p sucrose --test portal the_connecting_end_of_the_pipe_names_the_service_process` (1 passed, and 10 of 10 in a loop); 0 failed everywhere. No ignored test was run, and the full suites of `apps/sucrose` were left to the orchestrator's workspace gate.
- Mutation checks, the source restored after each: with the two click handlers of `priority.rs` swapped, with `close_dialog` taken out of either, and with `on_close` taken out, `priority_dialog_buttons_by_click` fails; with `Connection::peer_pid` answering the caller's own id, the cross-process test fails while the in-process test still passes.
- Machine safety: no elevation prompt was raised, `run_elevated` and `sucrose.exe --elevated` were never started, no `SetStartup` of any mode was sent to a real service, no ignored test was run, nothing was written to HKLM, the Run value, the task or the C# entries, nothing was clicked or captured on the desktop, and no Sucrose process is left running.
- Not compiled here (no Linux or macOS toolchain): the cross-process test returns early on those systems (`service_runs`), and `debug_selector` on the two buttons is the call the Portal already uses elsewhere.

## Self-Check: PASSED

- priority.rs, SUMMARY and the commits `cd46cca8` and `68e5c36a` exist in HEAD; the workspace gate above passed.

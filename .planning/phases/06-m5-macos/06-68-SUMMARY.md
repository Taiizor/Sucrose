---
phase: 06-m5-macos
plan: 68
subsystem: platform
tags: [macos, rust, permissions, input-monitoring, accessibility, finder, desktop-focus, portal-protocol, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-61's Permission, AudioGate, PermissionBoard and PortalEvent::Permissions, 06-62's note and banner, 06-67's request for Input Monitoring and the input step with row and run_tests, 06-12's window in front, 06-54's d_focus_desktop, d_focus_window, d_keys_live and d_reveal"
provides:
  - "KeyboardAsk: Input Monitoring is asked for when the keyboard is turned on or when a page that takes input starts with it on, once in a run; a grant starts the Web and Url wallpapers again"
  - "Permission::Accessibility, Platform::click_reveals_desktop and the panes InputMonitoring, Accessibility and DesktopAndDock"
  - "Five causes and PortalRequest::AskAccessibility, Portal protocol 22"
  - "The Finder's own answer about the desktop's focus behind Platform::foreground_window"
  - "Two runner tests of the focus and the matrix flag focus_exact (not run yet)"
affects: [06-69, 06-70, 06-72, 06-75]

actuals:
  # chars/4 over the diff of this plan's commits; the files read and the output are not counted.
  tokens: 56000
  tasks: 2
  commits: 5

plan_head_before: c5867d0ce7e02539bfe049e1b2b6d66b19bd8ea9
plan_head_after: 5b825456f21b2af7b940847b767406e3555ca719
commits: 5

tech-stack:
  added: []
  patterns:
    - "A permission is read on a short thread of its own, one look at a time (Looks), and every state goes through one function, whoever asked for the look"
    - "A call into another program has a budget for the whole look, and one watch for the process limits how often it is made"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/accessibility.rs
  modified:
    - crates/sucrose-platform/src/foreground_mac.rs
    - crates/sucrose-platform/src/os_macos/foreground.rs
    - crates/sucrose-platform/src/os_macos/permission.rs
    - crates/sucrose-platform/src/os_macos/desktop_icons.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/permission.rs
    - crates/sucrose-platform/src/lib.rs
    - apps/sucrose/src/permissions.rs
    - apps/sucrose/src/service.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose-portal/src/banner.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/macos_engines.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "The keys start Web and Url wallpapers again on CEF and on WKWebView only; Sucrose's own Gif, Video and YouTube pages take no keys"
  - "Only an AXScrollArea is the desktop and only an AXWindow is a window; any other role and every error leave the guess"
  - "A Finder window that has the focus and is not in the list is still not the desktop"
  - "The focus tests give the desktop the focus with a short drag, because a posted click does not on the runner images (06-PROBE.md)"

requirements-completed: []

coverage:
  - id: D1
    description: "The keyboard is asked for at its two moments, once in a run, and a grant read by any look starts the Web and Url pages again, not during a library move"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/permissions.rs: the_keyboard_is_asked_for_when_its_method_is_chosen_and_once, a_stored_keyboard_method_asks_with_the_first_page_that_takes_input, an_allowed_keyboard_restarts_the_pages_that_want_keys, a_permission_given_later_restarts_the_pages_whoever_read_it, a_look_asked_for_while_one_is_out_is_done_after_it (Linux)"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#a_restart_after_a_permission_takes_web_and_url_pages_and_leaves_a_library_move_alone (Linux)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Five causes in the order of the table, each only while its condition holds, on Portal protocol 22; only the refused sound has a banner"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/permissions.rs: the_causes_of_input_and_focus_follow_their_states_in_the_order_of_the_table, no_cause_exists_where_the_os_asks_nothing; crates/sucrose-ipc/src/portal.rs#the_portal_protocol_version_is_22_because_input_and_focus_have_causes_and_the_portal_can_ask; apps/sucrose-portal/src/banner.rs#only_the_refused_sound_has_a_banner (Linux)"
        status: pass
    human_judgment: false
  - id: D3
    description: "With Accessibility the Finder says whether the desktop has the focus, for the rules and the renderer; without it the guess stays"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/foreground_mac.rs: finder_says_itself_whether_the_desktop_has_the_focus, without_finders_answer_the_close_guess_stays, the_finders_answers_are_read_as_the_probe_saw_them, the_calls_of_one_look_share_a_quarter_second, a_finder_that_does_not_answer_is_left_alone_for_ten_seconds, three_readers_share_one_question_a_second_and_one_rest (Linux)"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_refused_focus_is_the_close_guess, perm_allowed_focus_tells_the_desktop_from_a_finder_window"
        status: unknown
    human_judgment: true
    rationale: "The Accessibility calls are compiled by the lint alone until push 5 (06-69); a person's plain click on the desktop needs a real Mac"
  - id: D4
    description: "macOS's two questions, the reading of the reveal setting and the panes"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "clippy of the workspace for aarch64-apple-darwin and x86_64-apple-darwin; the unit tests a_missing_reveal_setting_counts_as_always and the_input_panes_have_addresses_and_a_fallback"
        status: pass
    human_judgment: true
    rationale: "Nobody answers a dialog on a hosted image: the rows of 06-69 in 06-REAL-MAC.md (backstop)"
  - id: D5
    description: "The input step refuses Accessibility, runs one focus test, allows it again and runs the other, with the left-out lines of a leg"
    verification:
      - kind: other
        ref: "the plan's verify of Task 2; bash -n of the changed step; a local run of the step with stand-ins for cargo, sqlite3, sudo and sleep (full, short, focus_exact false, shell_rows false, a failing test)"
        status: pass
    human_judgment: true
    rationale: "The workflow has not run"

duration: 30min
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 68: Asking for the keyboard and the desktop's focus Summary

**macOS is now asked for Input Monitoring when the keyboard is turned on, the keys start the Web and Url wallpapers again when a look finds the grant, and with Accessibility the Finder itself says whether the desktop has the focus. No Mac has run any of it.**

## Performance

- **Duration:** about 30 min
- **Started:** 2027-01-01T12:23Z
- **Completed:** 2027-01-01
- **Tasks:** 2 of 2
- **Files:** 17 (1 new)

## Accomplishments

- `KeyboardAsk` asks after the person's own change of the Interaction Method (select, restore or reset), or when a Web or Url page starts with the keyboard on. A start of Sucrose asks nothing by itself.
- The thread `permission-read` reads Input Monitoring, Accessibility and "Click wallpaper to reveal desktop" and ends. The service's main thread reads none of them.
- Five new causes and `AskAccessibility` are on the wire (protocol 22). Of them the Portal shows nothing yet (06-69).
- `accessibility.rs` declares the five functions of D-65 (10) and reads the role and subrole of the Finder's focused window, nothing else.
- One `FinderWatch` per process: a question a second at the most, 0.25 s for a whole look, 10 s of rest after a missed one.
- Two runner tests, their runs in the input step, and the flag `focus_exact` (true on the three legs).

## Task Commits

1. **Task 1** (tracer, TDD): `8374a19f` (test), `d6fb127b` (feat)
2. **Task 2** (TDD): `8cf04b40` (test), `6f3caf26` (feat)
3. **Docs:** `5b825456`

**RED:** against stubs, 10 tests of Task 1 failed at their assertions (7 in `sucrose`, 1 in `sucrose-ipc`, 2 in `sucrose-platform`) and 5 of Task 2. `only_the_refused_sound_has_a_banner` and `without_finders_answer_the_close_guess_stays` passed at once: they guard what already held. The GSD RED classifier reads no `cargo test` output and was not run.

Tracer: `human_verify_mode` is `end-of-phase` and the verify is automated only. It was run again on `d6fb127b` (exit 0) before Task 2.

## What was run

- **Linux (this container):**
  - `cargo test --workspace --locked` on the code of `6f3caf26`: 4884 passed, 0 failed, 97 ignored.
  - The plan's verify of Task 1 and of Task 2 as written: exit 0.
  - The cargo calls of the plan's two Docker checks, run natively with stand-ins for the Apple C compilers: 4 and 3 `Finished` lines, rustc 1.100.1.
  - Lint of all systems (rustfmt, clippy for Linux, both Apple targets and Windows): clean on `5b825456`.
  - Each package by itself for macOS (`single.sh`): no error.
  - `bash -n` of the changed step of rust.yml, and the step with stand-ins.
  - `Cargo.lock` and every `Cargo.toml` unchanged.
- **Not run:** anything on a Mac or on Windows. No RAM or CPU figure was measured; the runner prints `focus measurement look_ms`.

## Which tests could raise a question of macOS

None, as read from the test sources.

- **Input Monitoring:** the services that end with the keyboard in the method are those of the two `perm_keys_` tests (row allows), of `perm_refused_keys_stay_out_of_every_page` (row refuses), and of `a_migrated_start_starts_no_update_check_telemetry_or_discord`, which has no theme selected, so no page starts and the method never changes. The two restore tests keep to the mouse (06-67), and a reset gives Mouse Only on macOS. The installed Sucrose.app of the app tests keeps Mouse Only. A state read as granted or denied asks nothing.
- **Accessibility:** no test sends `AskAccessibility`. The focus tests only read what their row says.
- **Unit tests:** each hands in a fake or a value; none starts `permission-read`.

## What push 5 (06-69) has to show

- The macOS code compiles and the unit tests pass on the three Macs (the new service test builds real jobs from scratch themes).
- **`perm_refused_focus_is_the_close_guess`:** `permission accessibility state=denied`, `input access=true`, `listed=<x> muted=<x>` with the same word twice, no line `the Finder says`.
- **`perm_allowed_focus_tells_the_desktop_from_a_finder_window`:** `state=granted`, `the Finder says window`, after the drag `the Finder says desktop` and `listed=yes muted=no`, `window` again after the second `open`, `macos engines: focus measurement look_ms=<n>`.
- The app tests stay green with `AccessibilityMissing` in every view of Sucrose.app (they look for the sound's cause only).

## What to suspect first if it does not

1. **`input access=false` in the refusing focus test** (PostEvent does not count while Accessibility is refused). The plan's fallback then: keep the part before the click, print `no click, posting is refused`, and send the desktop beside a Finder window to the real Mac. The refused keys test of 06-67 has the same risk.
2. **`the Finder did not answer in time`, again and again.** The probe saw 4 to 18 ms for one read and once 2022 ms (macos-26-intel). A look that takes more than 0.25 s rests 10 s, and the test waits 60 s and 30 s.
3. **`the Finder says nothing`** with `role="error -25211"`: the row does not count for the service.
4. **The drag does not move the Finder's focus** (60 by 30 points; the probe dragged 60), or meets the tip "Click Wallpaper to Show Desktop Items" or a desktop icon. The picture `<test>.png` after the drag is in the evidence.
5. **`no free place on the desktop`**, or a window of the Finder that never leaves the list after Command with W. The failure prints the list.
6. **A test of an earlier Round D step behaves differently:** those steps have Accessibility granted, so their services now get the Finder's answer. None found that reads the focus there.

## For 06-69

- **A grant may not be seen by a running Sucrose.** `d_keys_live: stale`: the process that asked kept being told the old answer after a row was written. Then no restart comes until Sucrose is started again, and the refusal's note keeps its last sentence. `d_focus_live: yes` rests on a posted notification.
- The Portal gets the causes but shows only the audio one. `PortalRequest::AskAccessibility` has no sender yet.
- After a question is asked the state stays as read until the next look; if macOS says refused while its question is open, the note says so until then.
- **Rows for 06-REAL-MAC.md (next free id RM-144):**
  - Turn the keyboard on: does macOS ask once, and do keys reach a running Url wallpaper after the answer, without starting Sucrose again?
  - Answer the question more than two minutes late, and refuse it then allow it in System Settings.
  - What the switch of Input Monitoring in System Settings does to a running Sucrose (does macOS offer to quit it?).
  - The second press of the Accessibility button after a restart: does a question still come?
  - Give and take back Accessibility while a Focus rule runs: does the change show without a restart?
  - A plain click on the desktop beside an open Finder window: does the sound rule see the desktop?
  - A minimized or hidden Finder window, and a Finder window on another Space: is the desktop still told as focused?
  - The three panes open at their lists (`d_panes` saw no window at all on macos-26-intel).

## Deviations from Plan

**1. [Rule 1] The focus tests drag where the plan says click** (`macos_engines.rs`). 06-PROBE.md `d_focus_desktop` measured that a short posted click does not move the Finder's focus to the desktop and a drag does. Both tests use the same drag. `6f3caf26`.

**2. [Rule 1] "No listed window covers the place" leaves out full-display windows of Dock, Window Server and WindowManager.** The Dock keeps one above level 0 that takes no press (06-65), so no place would ever be free. `6f3caf26`.

**3. [Rule 1] A Finder window smaller than 100 by 100 points is not counted** in the tests: the fixture's list gives no opacity. `6f3caf26`.

**4. [Rule 3] Beside the plan's names:** in `permissions.rs` `takes_keys`, `has_keyboard`, `PermissionReading`, `Looks`, `follow_method`, `spawn_look`, with a test of the queue; `method_changed` takes `Option<InputType>` for "before", so that the first pass is testable; `finder_to_ask` in `foreground_mac.rs`.

**5. [Rule 2] The focus tests also require the log's `permission accessibility state=` line** and take a picture after the drag, so a row that did not count is told from a wrong answer.

**6. [Rule 3] Files beside the plan's list:** `os_macos/desktop_icons.rs` (its reader of a preference is shared), `permission.rs` of the platform (listed), `docs/ARCHITECTURE.md`, `docs/FEATURES.md` (CLAUDE.md). `settings/general.rs` of the Portal needed no change.

**7. The input step's limit went from 20 to 25 minutes.**

**Total deviations:** 3 test fixes, 1 added check, 2 groups of names and files, 1 limit. No product behavior beyond the plan.

## Issues Encountered

None that stayed.

## Known Stubs

None. The five new causes have no note until 06-69, as the plan says; `permission_text` gives an empty text for them and nothing shows it.

## User Setup Required

None.

## Names later plans rely on

- `sucrose-platform`: `Permission::Accessibility`, `Platform::click_reveals_desktop`, `SettingsPane::{InputMonitoring, Accessibility, DesktopAndDock}`
- `sucrose-ipc`: `PermissionCause::{InputMonitoringNotAsked, InputMonitoringDenied, AccessibilityMissing, AccessibilityGranted, RevealDesktop}`, `PortalRequest::AskAccessibility`, `PORTAL_PROTOCOL_VERSION` 22
- Log lines: `permission input-monitoring state=…`, `permission accessibility state=…`, `a permission started wallpapers again renderers=…`, `the Finder says desktop|window|nothing after <n> ms`, `the Finder did not answer in time, it is not asked for ten seconds`
- `macos_engines.rs`: `FocusScene`, `screen_windows`, `free_place`; `PortalClient::next_event` skips `Permissions` on macOS
- rust.yml: `focus_exact`

## Next

06-69 (the notes, the rows of the real Mac and push 5). MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: `os_macos/accessibility.rs` and this summary found.
- Commits: `8374a19f`, `d6fb127b`, `8cf04b40`, `6f3caf26`, `5b825456` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` gives no errors (5 deliverables).
- `requirements-completed` stays empty and `REQUIREMENTS.md` is unchanged.

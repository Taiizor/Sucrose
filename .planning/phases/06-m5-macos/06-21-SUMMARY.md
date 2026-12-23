---
phase: 06-m5-macos
plan: 21
subsystem: ui
tags: [macos, gpui, portal, permission-note, menu-bar, login-items, low-power-mode, localization]

requires:
  - phase: 06-15
    provides: "Low Power Mode drives the Battery Saver rule on macOS"
  - phase: 06-16
    provides: "SettingsPane::LoginItems, Platform::open_settings_pane, the macOS known folders of the folder guard"
  - phase: 06-20
    provides: "the AWAITING_TRANSLATION filter in xtask/src/localize.rs"
provides:
  - "row::permission_note (Warning look), its first cause on the General page: Allow in the Background off, with Open System Settings and a reread on window activation"
  - "macOS texts for the menu bar row, the closing hint, the Battery Saver line and two folder guard reasons"
  - "13 English keys, listed in AWAITING_TRANSLATION (32 in total)"
affects: [06-23, 06-25, 06-27, 06-28, 06-29, Round D permission notes, Round F captures, real-Mac session]

actuals:
  tokens: 18457
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 5b814d5e3d85791583661b2062bb02b7a3a9ae17
plan_head_after: c81957d60681151f0f819c11cca17ddd26ea975e

tech-stack:
  added: []
  patterns:
    - "A macOS wording is chosen by a small pure function with the OS name as a parameter, so both variants are tested on every runner"
    - "A permission note is drawn only from a state the service read, and that state is read again at window activation only while the note shows"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/performance.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/dialogs/tray_hint.rs
    - apps/sucrose-portal/src/dialogs/create.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "On macOS the turned-off login item is told by the note alone: startup_note adds no sentence there, Windows and Linux keep theirs"
  - "The activation reread needs the General page on screen and the note showing; every other activation sends nothing"

requirements-completed: []

coverage:
  - id: D1
    description: "The Startup row's note about Allow in the Background: only for Normal startup turned off on macOS, button opens the login items pane and sends nothing, state reread at activation, button below a narrow text, mirrored in Arabic"
    requirement: "MAC-04"
    verification:
      - kind: automated_ui
        ref: "cargo test -p sucrose-portal -- general row app i18n (the_background_note_shows_only_for_normal_startup_turned_off_on_macos, the_task_manager_sentence_stays_on_windows, the_note_button_opens_the_login_items_pane_and_sends_nothing, the_startup_state_is_read_again_when_the_window_becomes_active, the_note_puts_its_button_below_a_narrow_text)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The menu bar row and its Invisible line, the closing hint with its countdown, the Low Power Mode line and the two folder reasons on macOS; Windows texts unchanged"
    requirement: "MAC-04"
    verification:
      - kind: automated_ui
        ref: "cargo test -p sucrose-portal (the_menu_bar_row_has_its_macos_texts_and_windows_keeps_the_legacy_ones, the_invisible_line_shows_on_macos_only, the_closing_hint_names_the_menu_bar_on_macos, the_countdown_label_names_the_window_on_macos, the_battery_saver_hint_names_low_power_mode_on_macos_only, the_guard_names_the_macos_folders)"
        status: pass
    human_judgment: false
  - id: D3
    description: "How the note and the macOS texts look on a Mac, the pane the button lands on and what VoiceOver says"
    requirement: "MAC-04"
    verification: []
    human_judgment: true
    rationale: "Nothing of this plan has run on macOS. The look is captured in Round F (V3, V6, V12); the pane and VoiceOver need a real Mac (RM-31, RM-32)."

duration: 24min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 21: macOS texts of the General and Performance pages and the first permission note Summary

**On macOS the Portal now speaks of the menu bar and Low Power Mode, names the macOS system folders, and has a note under Startup for a login item turned off under Allow in the Background, with a button that opens System Settings; Windows texts are unchanged.**

## Performance

- **Duration:** about 24 min
- **Started:** 2026-12-23T11:42:29Z
- **Completed:** 2026-12-23T12:06:15Z
- **Tasks:** 2
- **Files modified:** 12

## Accomplishments

- `row::permission_note`: the reusable Warning note (icon, wrapping text, one outline button that moves below the text under 240 px).
- The General page shows it while Normal startup is stored and the service reports the login item as turned off; the button opens the login items pane, works without the service and changes nothing.
- Coming back to the window reads the startup state again, only while the note shows.
- Menu bar texts for the icon row and the closing hint, the Low Power Mode line, the Applications and macOS system folder reasons.

## Task Commits

1. **Task 1 (tracer): the Allow in the Background note** - `633c1527` (feat)
2. **Task 2: menu bar, closing hint, Low Power Mode and folder texts** - `c81957d6` (feat)

The tracer's verify command was run again after its commit and passed.

## What was run

- Both verify commands of the plan, exit 0.
- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` on Windows, exit 0.
- `cargo test -p sucrose-portal -p xtask --no-fail-fast` on Windows: 989 and 278 passed, 0 failed.
- In the Linux container (rustc 1.100.1): workspace clippy with `-D warnings` passed; `cargo test -p xtask` 278 passed; `cargo test -p sucrose-portal` 975 passed, 5 failed. The five are `dialogs::create` tests that also fail on the pre-plan commit `5b814d5e` (run there too: 23 passed, the same 5 failed). All tests added by this plan pass there.
- `cargo xtask localize --check` exits 1 with 768 missing texts (32 keys in 24 languages). Expected until 06-28.
- Not run: `cargo test --workspace` (the orchestrator's gate) and anything on macOS. No Sucrose app was started outside the test processes. Cargo.lock is unchanged at 976 packages.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The completeness test of the General page would have failed on the macOS runner**
- **Found during:** Task 1
- **Issue:** `settings/rows.rs` checks the legacy (Windows) keys against the page as the test machine draws it; macOS now draws other keys for the icon row.
- **Fix:** the test puts the page on Windows with `as_on`.
- **Committed in:** `633c1527`

**2. [CLAUDE.md - docs kept true] docs/FEATURES.md records the two behavior differences**
- One sentence each in the tray hint row and the Startup row; the status cells stay for 06-25.
- **Committed in:** `c81957d6`

Two rows, RM-31 (the login items pane) and RM-32 (VoiceOver on the note), were added to 06-REAL-MAC.md, as the plan's backstop truths say.

**Total deviations:** 2 (1 blocking, 1 documentation).

## Issues Encountered

- Cargo warns "unused dependency `tracing`" for `sucrose-platform` on Linux (pre-existing, also reported by 06-20).

## Names later plans rely on

- `row::permission_note(id, text, button, on_click, window, cx)`; debug selectors `<id>`, `<id>-icon`, `<id>-text`, `<id>-button`. `NoteLook` is not added: Round D adds the Info look. `window` is not used yet.
- `general::{background_note_shown, notify_keys, NotifyKeys}`, `GeneralPage::{as_on (test only), on_window_active}`, fields `os` and `open_pane`; `startup_note` takes a last argument `os`; marks `startup-background-note`, `notify-hidden-line`.
- `tray_hint::{hint_keys, HintKeys}`, `countdown_label(remaining, os)`; `performance::rule_hint_key(condition, os)`; `create::{guard_reason_key(refusal, os), guard_refused_text(refusal, folder, os)}`.
- Tests named by the plan keep their names; the General page ones live in `settings::general::sound_tests`.
- `AWAITING_TRANSLATION`: 32 keys. 06-REAL-MAC.md: RM-31, RM-32.

## Known Stubs

None.

## Next: what is not proven yet

| Unproven | Line or place that proves it |
|---|---|
| macOS reports the turned-off login item as `disabled_by_os`; until 06-23 does, the note cannot appear on a Mac | 06-23 (state table), then 06-25's runner line `macos app: login item ... disabled_by_os=<bool>` |
| the Portal tests of the new texts and note on the macOS runners | Round B push 4 (06-25), the `check (macos...)` jobs |
| window activation fires when the person returns from System Settings; the button lands on Login Items | real Mac, RM-31 |
| VoiceOver reads the note | real Mac, RM-32 |
| the look of the note, the menu bar row and the hint on macOS, mirrored in Arabic | Round F captures (V3, V6, V12) |

## Threat Flags

None.

## User Setup Required

None.

## Next Phase Readiness

06-22 and 06-23 can go on. MAC-01 and MAC-04 stay Pending: only 06-29 decides them.

## Self-Check: PASSED

The summary and the new composition exist; both task commits are on `develop-rust`.

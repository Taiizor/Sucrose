---
phase: 05-m4-product-features
plan: 56
subsystem: portal-privacy-ui
tags: [consent, installation-id, other-page, privacy-policy, gpui, d-42, d-43, d-44, d-45, d-062]
requires:
  - phase: 05-m4-product-features
    provides: "05-55: PortalSettings.{telemetry_data, exception_data, consent_answered, installation_id}, SettingChange::DataConsent, PortalRequest::NewInstallationId, PortalEvent::Settings"
provides:
  - "The consent window (dialogs/consent.rs): opens once after the Welcome when the service has no answer, Save My Choice is the only way to an answer"
  - "The Other page Data group (Automatic Error Reporting, Share Usage Statistics) and the Installation ID row with Copy ID and Make New ID"
  - "A Library search sends no Searched request; only a store search does"
  - "docs/DECISIONS.md D-062 and the Rust section of .github/PRIVACY_POLICY.md with two maintainer placeholders"
affects: [05-57, 05-58, 05-59, 05-61, 05-67, 05-71, 05-75]
plan_head_before: 4c04c3603af705f2bd084c4fd1e10679c5586f75
plan_head_after: 28468ee774de5621ba2a47e30047594ac97103db
actuals:
  tokens: 60000
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A dialog guarded by a Global open mark (Open(Option<DialogId>)) so a second Welcome never opens a second window; closed by id when the service broadcasts the answer"
    - "A clipboard seam on the page (ClipboardSink) so no test writes the system clipboard"
key-files:
  created:
    - apps/sucrose-portal/src/dialogs/consent.rs
  modified:
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - .github/PRIVACY_POLICY.md
key-decisions:
  - "D-062 written as the next free id (D-061 was the last entry)"
requirements-completed: []
coverage:
  - id: D1
    description: "The consent window opens once when the service has no answer, and only Save My Choice sends DataConsent"
    requirement: "SVC-06"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs#consent_save_sends_both_switches_as_shown_off_by_default"
        status: pass
    human_judgment: true
    rationale: "Not looked at on screen in Round D (GPUI view tests only); the maintainer's eye check and the real-server acceptance are 05-75"
  - id: D2
    description: "The Other page Data rows and the Installation ID row"
    requirement: "UI-04"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/other.rs#other_data_rows_show_off_until_answered_and_a_toggle_answers"
        status: pass
    human_judgment: true
    rationale: "UI-04 stays partial until Round E; not looked at on screen"
  - id: D3
    description: "D-062, the FEATURES rows and the privacy policy section with two placeholders"
    verification: []
    human_judgment: true
    rationale: "The retention period and the deletion procedure are the maintainer's to write (05-75)"
duration: 23 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 56: Consent window, Data rows and privacy texts Summary

**A Portal whose service has no answer asks the data question once in a consent window (both switches off, only Save My Choice answers), the Other page gets the Data rows and an Installation ID row with Copy ID and an asking Make New ID, a Library search is never reported, and D-062 plus the Rust section of the privacy policy say what is sent.**

## Performance

- **Duration:** 23 min
- **Tasks:** 3
- **Files modified:** 12 (one created)

## Accomplishments

- `dialogs/consent.rs`: `should_ask`, `open_consent`, `close`, `is_open`, `ConsentForm`, `open_new_id_question`. The Welcome opens the window after a deferred step (the Root may not exist yet); a window the user cannot see (`--editor-only`, hidden) asks when it is shown; a broadcast `Changed(DataConsent)` closes an open window. Ask Me Later, Escape, the close mark and a click outside send nothing.
- Other page: `data_group` first (the Data group), then Priority and Developer. Both switches show off until `consent_answered`, a toggle sends `DataConsent` with the values shown; the ID row has a read-only field, Copy ID (info toast) and Make New ID (asks, Keep Current ID is the focused button). `PortalEvent::Settings` now reaches the page (`replace_settings`), so a new ID shows at once.
- Header: `Searched` is sent on the Store page only (D-44).
- Docs: D-062 (supersedes parts of D-018 and D-024), the telemetry, install and Sorting rows of FEATURES.md and a new FEATURES row for the window and the ID row, and the privacy policy section with exactly two placeholders for the maintainer.

## Task Commits

1. **Task 1: consent window (tracer)** - `615a4100` (feat)
2. **Task 2: Data rows, Installation ID row, local Library search** - `d6977704` (feat)
3. **Task 3: D-062, FEATURES, privacy policy** - `28468ee7` (docs)

## Names later plans rely on

New public or crate-visible names: `dialogs::consent::{should_ask(&PortalSettings, hidden: bool), open_consent(ServiceLink, &mut Window, &mut App), close(&mut Window, &mut App), is_open(&App), ConsentForm::values, open_new_id_question(ServiceLink, &mut Window, &mut App)}`; `settings::other::{shown_data, data_change, ClipboardSink, OtherPage::{replace_settings, set_clipboard (test), installation_field (test)}}`; `PortalApp::ask_for_consent` (private). Debug selectors: `consent-report`, `consent-statistics`, `consent-policy`, `consent-later`, `consent-save`, `data-report`, `data-statistics`, `installation-id-copy`, `installation-id-new`, `new-id-keep`, `new-id-confirm`. Keys: `Portal.Consent.{Title,Body,Note,SearchText,Policy,Later,Save}`, `Portal.OtherSettingPage.{ReportData.Hint,StatisticsData.Hint}`, `Portal.OtherSettingPage.InstallationId` with `.Description`, `.Copy`, `.Copied`, `.New`, `.NewTitle`, `.NewBody`, `.Keep`; SETTING_ROWS row `Portal.OtherSettingPage.InstallationId`. 05-66's Hook rows go after the Data group and before Agent in KEYS and in the table (DiscordHook rows already sit between StatisticsData/InstallationId and Agent in the table). New tests: `app::tests::{consent_window_opens_when_the_answer_is_missing, consent_save_sends_both_switches_as_shown_off_by_default, consent_ask_me_later_sends_nothing_and_the_window_returns_at_the_next_start, consent_window_is_not_shown_once_answered_or_editor_only, a_rejected_data_consent_says_so_once_and_keeps_the_broadcast_answer}`, `settings::other::tests::{other_data_rows_show_off_until_answered_and_a_toggle_answers, other_installation_id_copies_and_a_new_id_asks_first}`, `header::tests::header_a_library_search_sends_no_searched_request` (the old `header_a_settled_search_sends_one_searched_request_per_page` now runs on the Store page), `dialogs::consent::tests::rtl_consent_window_and_data_rows_mirror`, `settings::rows::tests::setting_rows_the_installation_id_row_is_a_round_d_rust_addition`. The app test helper `welcome()` now carries `consent_answered: true`; `welcome_unanswered()` is the unanswered one. A later test that sends a Welcome with `PortalSettings::default()` opens the consent window and must set `consent_answered: true`.

## Deviations from Plan

**1. [Rule 3 - Blocking] app test helper `welcome()` and the later-round table test**
- **Found during:** Task 1 and Task 2 (full `cargo test -p sucrose-portal`).
- **Issue:** ten existing app tests sent a Welcome with the default settings (`consent_answered: false`), so the new window covered their page; and `setting_rows_a_later_round_registers_its_rows_one_plan_at_a_time` picked the first not-yet-built row, which is now registered (ReportData) and added it twice.
- **Fix:** `welcome()` sets `consent_answered: true`; the table test picks the first later-round row no page registers yet. Neither is in the plan's files_modified for app.rs tests / rows.rs tests beyond what the plan lists (both files are listed).
- **Commits:** `615a4100`, `d6977704`.

**2. [Rule 2 - Missing] xtask/src/localize.rs `AWAITING_TRANSLATION`** (orchestrator note 15): appended `Portal.Consent.`, `Portal.OtherSettingPage.ReportData.Hint`, `Portal.OtherSettingPage.StatisticsData.Hint` and `Portal.OtherSettingPage.InstallationId` (a prefix only my new keys share).

**3. Plan text versus the footer.** The plan says the footer order mirrors in Arabic and Hebrew; the Portal's `footer()` keeps the primary action flush right in both directions (UI-SPEC Dialogs, tested by `rtl_dialog_footer_puts_primary_at_start`), so `rtl_consent_window_and_data_rows_mirror` asserts the switches flip sides and the footer order is Ask Me Later, then Save My Choice at the right edge in all four languages tested.

**4. TDD.** The tasks are not a `type: tdd` plan; tests and code were committed together per task. RED was shown by mutation instead of a separate commit: with `should_ask` forced false the four consent tests failed, and with the two answer values swapped the save test failed.

**Total deviations:** 2 auto-fixed (Rule 3 and Rule 2), 2 notes.

## Issues Encountered

None that stayed open. The first RTL test run left the Open mark of the previous language's window set, so the next window did not open; the test clears it (`Open(None)`).

## Verification (what ran and what was only read)

Ran: the Task 1 verify (four named tests, each "... ok"), the Task 2 verify (eleven named tests), the Task 3 verify command (D-062 once, two placeholders, the three FEATURES sentences, LF); `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test -p sucrose-portal --no-fail-fast` (833 passed, 0 failed, tooltip scan tests included); `cargo test -p xtask` (190 passed); `cargo xtask ci` exit 0 (fmt, clippy and the workspace tests, 0 failed); `rtl_consent_window_and_data_rows_mirror` also under `--features pseudo-locale` (+40 % text: the body scrolls, the footer stays inside the dialog); `cargo xtask localize --check` still reports the awaited keys of the 24 languages, as expected until 05-71..05-74. Only read: the legacy C# strings and the 05-58 and 05-59 plans (the fields the policy lists). No Portal or service was started; no screenshot was taken; nothing was sent to any server; the system clipboard was not written (Copy ID goes through a recording seam in tests); no FFI, COM or pipe code was added, so no 20-times loop was run.

## Maintainer follow-ups

- Fill the two placeholders of `.github/PRIVACY_POLICY.md` (retention period, deletion procedure) at 05-75.
- The window and the ID row were not looked at on screen (05-75 eye check).
- Requirements SVC-05, SVC-06 and UI-04 are listed by the plan and marked by 05-75 (`requirements-completed: []` here).

## Known Stubs

None.

## Threat Flags

None new: T-05-117 (only Save My Choice and a Data toggle send DataConsent, tested per path) and T-05-118 (policy lists the fields from the 05-55..05-59 payloads, the two gaps are marked) are mitigated.

## Next Phase Readiness

05-57 onward can rely on the consent window and the Data rows; the Hook rows of 05-66 go between the Data group and Priority.

## Self-Check: PASSED

- FOUND: apps/sucrose-portal/src/dialogs/consent.rs
- FOUND commits: 615a4100, d6977704, 28468ee7

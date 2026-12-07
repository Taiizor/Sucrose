---
phase: 05-m4-product-features
plan: 29
subsystem: store
tags: [report, soferity, ipc, dialog, gpui, i18n]

requires:
  - phase: 05-m4-product-features
    provides: "05-27 Client::post_json_with_status, soferity identity and post helpers, the cached machine_guid; 05-26 the store card menu; 05-28 the SystemStore post pattern"
provides:
  - "soferity::{ReportPayload (validate), ReportPostError, check_report, post_report}: the legacy check-then-send report with the eight legacy fields"
  - "PortalRequest::ReportTheme { card, reason, email, notes }, PortalEvent::Report(ReportStateView), ReportReasonView (ALL, tag), ReportStateView (appended, protocol 15)"
  - "StoreWorker::report, StoreFetch::{check_report, post_report}: one report at a time, a report the server would refuse makes no request"
  - "dialogs::report (open_report, on_state, ReportForm, ReportFooter, Phase, is_mail, can_send): the Theme Reporting dialog"
  - "the Report Theme item of the store card menu (Portal.StorePage.MenuReport), enabled once the card's details are loaded"
affects: [05-31, 05-32, 05-33]

actuals:
  tokens: 39000
  tasks: 2
  commits: 2
commits: 2
plan_head_before: f9c521f9135bc42b551a6124bb1091780952edc4
plan_head_after: 16278568e58c1b5cc51f45f9b4cd961206a171ce

tech-stack:
  added: []
  patterns: ["a form dialog is two entities (body and footer) so the footer follows the fields; on_cancel returning false blocks Escape while a request is in flight", "the person's own words (email, notes) travel in one request and are kept out of Debug output and logs"]

key-files:
  created:
    - apps/sucrose-portal/src/dialogs/report.rs
  modified:
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose-portal/src/dialogs/mod.rs
    - apps/sucrose-portal/src/store/card.rs
    - apps/sucrose-portal/src/store/mod.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "The Report Theme menu item uses the new key Portal.StorePage.MenuReport (as 05-26 did for Install Theme), not a REPLACED legacy Portal.StoreCard.MenuReport"
  - "A report that the server's limits would refuse (empty versions because the card has no cached info, notes over 2500, an empty email) ends Failed without making the check, so no user record is created for it"
  - "The Reason select is labelled with the legacy Reporter.Description line (Specify your reasons for reporting the theme.) because the UI-SPEC lists no new key for a Reason label"

requirements-completed: []

coverage:
  - id: D1
    description: "Report Theme in the card menu opens the Theme Reporting dialog (thumbnail, title, Reason with Other default, email, notes with counter, consequence line, Send Report, Close)"
    requirement: STOR-05
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/store/mod.rs#store_card_menu_report_theme_opens_the_report_dialog_and_sends_nothing"
        status: pass
      - kind: integration
        ref: "apps/sucrose-portal/src/dialogs/report.rs#report_send_sends_one_request_only_for_a_valid_form"
        status: pass
    human_judgment: true
    rationale: "How the dialog looks on a real window (spacing, the Select list, the spinner) is 05-33's eye check; no window was captured here"
  - id: D2
    description: "Check then post with the eight legacy fields to the server rules, never with the zero GUID, over a limit or empty"
    requirement: STOR-01
    verification:
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#report_check_then_post_follow_the_controller_rules"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#a_report_over_a_limit_is_not_sent"
        status: pass
    human_judgment: false
  - id: D3
    description: "The service reports Checking, Sending and the end state; one report at a time; the email and notes are not logged"
    requirement: STOR-05
    verification:
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_report_states_follow_the_check_and_the_post"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_a_second_report_while_one_runs_is_refused"
        status: pass
    human_judgment: false
  - id: D4
    description: "The dialog mirrors in Arabic and Hebrew and keeps the footer at the right edge; every text resolves"
    requirement: UI-06
    verification:
      - kind: integration
        ref: "apps/sucrose-portal/src/dialogs/report.rs#report_rtl_mirrors_and_keeps_the_footer"
        status: pass
    human_judgment: true
    rationale: "Glyph order and the look of the dialog in Arabic and Hebrew are the A2 capture and the eye checks of 05-33"

duration: 24min
completed: 2026-12-07
status: complete
---

# Phase 5 Plan 29: Report a store theme Summary

**A store theme can be reported to Soferity from its card menu: the legacy check-then-send flow with the eight legacy fields runs in the service, and a Theme Reporting dialog follows each step (Checking, Sending, Sent, Limit reached, Check failed, Failed, Offline).**

## Performance

- **Duration:** about 24 min
- **Tasks:** 2 (the tracer slice and the strings, RTL and docs task)
- **Files modified:** 15 files plus the 25 generated `legacy.*.yml`

## Accomplishments

- `soferity::ReportPayload` serializes the eight fields in the legacy order; `validate` applies the server's limits (15, 250, 100, 100, 15, 200, 2500, 15, UTF-16 units); `check_report` and `post_report` never send the all-zero GUID or an identity that is not a GUID, and a post is made once. `Debug` of the payload leaves out the email and the notes.
- IPC (appended, protocol 15): `PortalRequest::ReportTheme`, `PortalEvent::Report`, `ReportReasonView` (legacy order, `tag()` is the `ReportThemeType` name the server stores as `RelatedCategory`) and `ReportStateView`.
- `StoreWorker::report` queues one report; a second while one is queued or running is refused and logged (`report refused reason=another report is on its way`). `run_report` loads the card's cached info, validates first (a refused report makes no request and ends Failed), tells Checking, makes the check (400 or above is Limit reached, an unreachable host Offline, anything else Check failed), tells Sending, posts, and the end state is sent after the next report is accepted. Log lines: `report check status=`, `report sent status=`, `report refused reason=<field>`; never the email, the notes or the identity.
- The dialog (`dialogs/report.rs`): 480 px, thumbnail 56 x 36 and title, Reason select (default Other), email field, 112 px notes field with the `{n}/2500` counter, field error lines, consequence line, status line with a 16 px spinner while in flight, footer Close then Send Report through `dialogs::footer()`; after Sent only Close. Escape and Close are blocked only while a request is in flight; Enter sends a valid form and never closes it.
- The card menu has Report Theme next to Install Theme, enabled once the card's details are loaded; the page opens the dialog with the cover it already decoded.
- `Portal.ThemeReport.` is imported for the 25 languages; the reworded states and the new keys are in `sucrose.en.yml`, `REQUIRED_KEYS` and (through the existing prefix) `AWAITING_TRANSLATION`.

## Task Commits

1. **Task 1: a report reaches the fake server through the dialog** - `d73bf260` (feat)
2. **Task 2: strings, RTL layout and the Report row of FEATURES** - `16278568` (docs); the strings and the two Task 2 tests (`report_every_text_resolves`, `report_rtl_mirrors_and_keeps_the_footer`) were written with Task 1 because the dialog needs its texts to compile and run; Task 2 carried FEATURES and the GPUI.md note.

## Decisions Made

See key-decisions. No D-id was needed (the plan reserves none).

## Deviations from Plan

None - plan executed exactly as written. (Choices where the plan left room are the key-decisions above; the legacy `Reporter.Description` line is the Reason label, the legacy `Reporter.Description.Text` ("Additional Notes:") is the notes label, and the email field has only its placeholder.)

## Issues Encountered

- `cargo xtask ci` stopped once at the known load-sensitive WebView2 test `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`; alone it passed, and `cargo test --workspace --no-fail-fast` then passed in full.

## What was run and what was only read

- Run: `cargo test -p sucrose-http --test posts` (18 passed), `cargo test -p sucrose store_ops` (53 passed, 1 ignored), `cargo test -p sucrose-portal report` (29 passed, among them the nine dialog tests and the card menu test), `cargo test -p sucrose-portal i18n` (38), `cargo test -p xtask localize` (33), `cargo test -p sucrose-ipc` (95 plus the rest), both `<automated>` verifies of the plan (exit 0; the localize check showed only the expected missing Round B keys in the Rust-only language files), `cargo clippy` on the five touched packages with `-D warnings`, `cargo fmt --all`, `cargo test --workspace --no-fail-fast`: 3357 passed, 0 failed, 136 ignored, 84 binaries. All touched files show `i/lf w/lf`.
- Not run: no app was started and no window was captured. No request left the machine: the report was exercised only against the local fixture server (the `posts` tests) and the fake poster (`store_ops` tests); the real server's answer to the check and the report, the real identity read for a report, and the look of the dialog on a real window (including Arabic and Hebrew glyph order) are 05-33's.
- Linux and macOS arms: no `cfg` code was added.

## Known Stubs

None.

## Threat Flags

None: the one new write is T-05-63 to T-05-65 of the plan's register, mitigated as written (sent only on the click with the consequence line above the button, serde JSON with every field checked against the server's limits first, check first, one report at a time, Send disabled in flight and gone after Sent, tests only against the fixture server).

## Names later plans rely on

New public names: `sucrose_http::soferity::{ReportPayload, ReportPostError, check_report, post_report}`; `sucrose_ipc::portal::{PortalRequest::ReportTheme, PortalEvent::Report, ReportReasonView, ReportStateView}`; `store_ops::StoreWorker::report`, `StoreFetch::{check_report, post_report}`; `dialogs::report::{open_report, on_state, Phase, ReportForm, is_mail, can_send}`; `store::card::{ReportHandler, StoreCardData::on_report}`; keys `Portal.StorePage.MenuReport`, `Portal.ThemeReport.{Consequence, Error.Email, Error.Notes, Sent}` and the reworded `Portal.ThemeReport.Reporter.{Report, Checking, Checking.Status, Checking.Error, Sending, Sending.Error, Sending.Errored, Network}` (REPLACED_KEYS, texts in `sucrose.en.yml`; `Sending.Errored` takes `%{reason}`). 05-31 and 05-32 translate every `Portal.ThemeReport.` key listed in `AWAITING_TRANSLATION` plus `Portal.StorePage.MenuReport`. `machine_guid` stays private. Unchanged: `DownloadPostError`, `post_download`, `post_search`.

## Next Phase Readiness

Ready for 05-30. STOR-05 and the report part of STOR-01 are not marked Complete here (`requirements-completed: []`); 05-33 marks them from these tests and its own re-run, and owns the one real report with the maintainer's approval.

## Self-Check: PASSED

- Files exist: `apps/sucrose-portal/src/dialogs/report.rs` and the 14 other files above.
- Commits exist: d73bf260, 16278568 (ancestors of HEAD).
- Acceptance: `ReportTheme {` is in portal.rs, `Portal.ThemeReport.` is in localize.rs, `cargo test -p sucrose-portal report` lists `report_send_is_disabled_until_email_and_notes_are_valid`, `report_close_is_blocked_while_sending`, `report_sent_leaves_only_close` and `report_dialog_focuses_the_reason_first`; `grep -c 'Portal.ThemeReport' sucrose.en.yml` is 12.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

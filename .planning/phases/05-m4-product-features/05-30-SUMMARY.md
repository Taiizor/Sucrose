---
phase: 05-m4-product-features
plan: 30
subsystem: portal-settings
tags: [settings, personal-page, store, ipc, gpui]

requires:
  - phase: 05-m4-product-features
    provides: "05-23 StoreView::update_settings and PortalSettings.store_adult/store_pagination; 05-24 store_preview/store_preview_hide; 05-25/05-26 the service reads StoreStart; 05-22 the service reads StoreDuration at each fetch"
provides:
  - "SettingChange::{StoreDuration, StoreStart, StoreAdult, StorePreview, StorePreviewHide, StorePagination} (appended), PortalSettings.store_duration and store_start (appended)"
  - "the six store rows of the Personal page in the legacy order, CURRENT_ROUND = Round B"
affects: [05-31, 05-32, 05-33]

actuals:
  tokens: 17000
  tasks: 2
  commits: 2
commits: 2
plan_head_before: d8ae937d899184a43e4b2460a59726433bff9905
plan_head_after: ddf636d999b55baf95528a8e8fccf95f208a500d

tech-stack:
  added: []
  patterns: ["a settings switch is wrapped in a div that carries its id as a debug selector so a view test can press it", "two row keys with one English text are told apart in the drawn-rows test by the order the page asks for them"]

key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose-portal/src/settings/personal.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/store/mod.rs
    - docs/FEATURES.md

key-decisions:
  - "The Store group title reuses the legacy key Portal.Area.Store (already translated in all 25 languages), so no new locale key was added and AWAITING_TRANSLATION did not change"
  - "A pagination change keeps the 05-23 behaviour (the store goes back to page 1), which satisfies 'back to page 1 when the page no longer exists'"

patterns-established:
  - "All four Theme Preview switches are footer lines, as in the legacy expander"

requirements-completed: []

coverage:
  - id: D1
    description: "Unsafe Content switch sends SettingChange::StoreAdult, shows only the broadcast value, and the store page re-filters from the broadcast"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/store/mod.rs#personal_unsafe_content_refilters_the_store"
        status: pass
    human_judgment: false
  - id: D2
    description: "The service clamps StoreDuration to 1..24 and StorePagination to 1..100, stores each under its legacy key and broadcasts it"
    requirement: UI-04
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#store_settings_round_trip_through_the_service"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/settings_host.rs#the_store_changes_are_stored_under_their_legacy_keys_and_the_view_reports_them"
        status: pass
    human_judgment: false
  - id: D3
    description: "The six Round B rows are on the Personal page in table order and the completeness test requires them"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_the_personal_page_draws_its_keys_in_the_table_order"
        status: pass
    human_judgment: false
  - id: D4
    description: "How the new rows look in a real window (spacing, the four footer switches, RTL)"
    verification: []
    human_judgment: true
    rationale: "No real-window capture was taken in this plan; the eye checks of the store settings are 05-33's"

duration: 13min
completed: 2026-12-07
status: complete
---

# Phase 05 Plan 30: Personal page store rows Summary

**Six store settings (Store Refresh, Auto Start, Unsafe Content, Store Preview with Hide Details, Store Pagination) are shown and changed on the Personal page through new SettingChange variants; the service clamps and broadcasts them and the store page follows at once.**

## Performance

- **Duration:** 13 min
- **Tasks:** 2 (a tracer task and an auto task)
- **Files modified:** 7

## Accomplishments

- Six `SettingChange` variants and two `PortalSettings` fields were appended (protocol 15 unchanged in number). The service (`settings_host`) clamps StoreDuration to 1..24 and StorePagination to 1..100, writes `Portal.StoreDuration`, `Engine.StoreStart`, `Portal.StoreAdult`, `Portal.StorePreview`, `Portal.StorePreviewHide`, `Portal.StorePagination` and broadcasts the stored value.
- Tracer slice (Task 1): the Unsafe Content switch in a new Store group; the test presses it in a GPUI test window, reads the request, checks the switch keeps the broadcast value until the service answers, then shows the broadcast to a store view over the 05-22 fixture and sees Tavern and its 3 adult cards go without a reload.
- Task 2: Store Refresh and Store Pagination number fields (empty commit reverts, over-range clamps), Auto Start switch, Theme Preview with the four footer switches in legacy order (store's two first; each Hide Details disabled while its preview is off), `CURRENT_ROUND = Owner::RoundB`, docs/FEATURES.md.
- Tracer gate: after Task 1 the verify commands were run again end to end and passed (interactive, `end-of-phase`, automated-only verify), so expansion continued.

## Task Commits

1. **Task 1: Unsafe Content changes the store page at once** - `b48bdfde` (feat)
2. **Task 2: the other five rows, CURRENT_ROUND = Round B, FEATURES** - `ddf636d9` (feat)

**Plan metadata:** the docs commit that follows this SUMMARY.

## Files Created/Modified

- `crates/sucrose-ipc/src/portal.rs` - the variants, fields, defaults (3, true), `apply` arms, wire-index and round-trip tests
- `apps/sucrose/src/settings_host.rs` - `validate` clamps, `write` keys, `view_of`, three unit tests
- `apps/sucrose/tests/portal.rs` - `store_settings_round_trip_through_the_service`
- `apps/sucrose-portal/src/settings/personal.rs` - Store group, five-field `Number`, Theme Preview footer switches, tests
- `apps/sucrose-portal/src/settings/rows.rs` - `CURRENT_ROUND`, the pin test, the Library Preview note, `drawn` and its test
- `apps/sucrose-portal/src/store/mod.rs` - `personal_unsafe_content_refilters_the_store`, `store_pagination_change_repages`
- `docs/FEATURES.md` - the settings pages row lists the Round B rows

## Decisions Made

See key-decisions. No D-id was needed (the plan reserves none).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The drawn-rows test could not tell two keys with one text apart**
- **Found during:** Task 2
- **Issue:** Store Hide Details and Library Hide Details both read "Hide Details"; `rows::drawn` panicked on a text given by several keys.
- **Fix:** `drawn` now gives the nth drawing of a shared text to the nth key that asked for it (the page builds rows in the order it draws them); a unit test covers it.
- **Files modified:** apps/sucrose-portal/src/settings/rows.rs
- **Committed in:** ddf636d9

**2. [Rule 3 - Blocking] Library Preview moved from the row's end control to the footer**
- **Found during:** Task 2
- **Issue:** the table order (Store Preview, Store Hide Details, Library Preview, Library Hide Details) cannot be drawn while Library Preview is the row's end control, which is laid out before any footer line. The legacy expander also has all four as footer switches.
- **Fix:** all four are footer lines; the table note of Library Preview now says so.
- **Committed in:** ddf636d9

**3. [Plan text vs legacy] No "hours" text on Store Refresh**
- The plan says the footer carries "hours as the legacy page has it"; the legacy NumberBox (PersonalSettingViewModel.cs) has a clock icon and no unit text, and no legacy key for it exists. A new key would need translations, so the field has none; FEATURES says so. The description already says how often the store refreshes.

**4. [Test seam] `switch()` returns a div**
- To press a switch in a view test it is wrapped in a div with the id as debug selector; a cfg(test) accessor `PersonalPage::shown_settings` was added for the test.

---

**Total deviations:** 4 (2 blocking fixes, 1 plan-versus-legacy correction, 1 test seam). **Impact:** none on scope.

## Issues Encountered

None. The tests of Task 2 were written together with the code, not run red first, so there is no RED commit (cargo output is not a report format `check tdd-red-evidence` reads either).

## What was run and what was only read

- Run: `cargo test -p sucrose settings_host`, `cargo test -p sucrose --test portal store_settings_round_trip`, `cargo test -p sucrose-ipc`, `cargo test -p sucrose-portal personal|setting_rows|store`, `cargo clippy -p sucrose-ipc -p sucrose -p sucrose-portal --all-targets -- -D warnings`, and `cargo xtask ci` (fmt, clippy, workspace tests: 3367 passed, 0 failed, 136 ignored, 84 binaries).
- Not run: no app was started and no window was captured (the plan asks for none); Linux and macOS clippy were not run here (no new cfg code).
- `cargo deny` advisories (serde_json, pin-project-lite) left alone as instructed.

## Names later plans rely on

- `SettingChange::{StoreDuration(u8), StoreStart(bool), StoreAdult(bool), StorePreview(bool), StorePreviewHide(bool), StorePagination(u8)}`; `PortalSettings.store_duration`, `store_start`.
- `personal::Number::{StoreDuration, StorePagination}`; switch ids `store-adult`, `store-start`, `store-preview`, `store-preview-hide`, `library-preview`, `library-preview-hide` (debug selectors); `PersonalPage::shown_settings` (cfg(test)).
- `rows::CURRENT_ROUND = Owner::RoundB`; `rows::drawn` handles shared texts by order. Round C rows (Deletion Confirmation, Auto Start of a created theme) go on the Personal page at their table places and move `CURRENT_ROUND` when the round's last row lands.
- Store group title uses `Portal.Area.Store`; no locale key was added.

## Complete rule

`requirements-completed: []`: this plan builds its part and marks nothing. UI-04 stays partial until Round E; STOR-02, STOR-03 and STOR-04 are marked by 05-33 from these tests and its re-run. The real-window look of the rows is not checked here (05-33).

## Next Phase Readiness

Ready for 05-31 (translations). No new Round B English key was added by this plan.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

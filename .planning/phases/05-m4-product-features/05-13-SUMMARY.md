---
phase: 05-m4-product-features
plan: 13
subsystem: ui
tags: [portal, settings, other-page, internet-agent, setting-rows, ui-04, localize]
requires:
  - phase: 05-m4-product-features
    provides: "05-05 shared HTTP client (is_valid_user_agent, DEFAULT_USER_AGENT); 05-07 to 05-12 Round A rows on General and Wallpaper"
provides:
  - "PortalSettings.user_agent (appended last): the User-Agent of Sucrose's own HTTP requests, filled by the service"
  - "Other page Priority group with the read-only, selectable Internet Agent row"
  - "settings/rows.rs: SETTING_ROWS, Owner, Page, SettingRowSpec, CURRENT_ROUND and the completeness tests; KEYS in each page module"
  - "PREFIXES widened to Portal.OtherSettingPage.; the 25 legacy locale files regenerated"
affects: [05-14, 05-15, 05-16, 05-17, 05-18, Round B, Round C, Round D, Round E]
actuals:
  tokens: 45000
  tasks: 2
  commits: 3
plan_head_before: 1981e7fca1aa8ae770f8e07a0bd3e18c91104583
plan_head_after: 016f8f0864f31f701244766cbd56e2c08458ddfe
tech-stack:
  added: []
  patterns:
    - "A settings completeness table (page, legacy key, owning round, note) checked by tests against a cfg(test) KEYS list in each page and against the row keys each page draws in a test window (row::named, rows::assert_drawn)"
    - "A display rule in the Portal (internet_agent_display) over a service-decided value; the field is a readonly gpui-kit Input"
key-files:
  created:
    - apps/sucrose-portal/src/settings/rows.rs
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/tests/foundation.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/personal.rs
    - apps/sucrose-portal/src/settings/performance.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/settings/mod.rs
    - apps/sucrose-portal/src/i18n.rs
    - xtask/src/localize.rs
    - apps/sucrose-portal/locales/legacy.*.yml
    - docs/FEATURES.md
key-decisions:
  - "The table's key is the legacy localization key of a row's own text (a title, or the label of a footer control); two controls never share one"
  - "The table and each KEYS list are cfg(test) items, so the binary carries no dead code"
  - "The Internet Agent row shows the User-Agent of Sucrose's own HTTP requests (stored value when it matches the server pattern, else the legacy default), not the raw stored text; web wallpapers get the stored General.UserAgent as it is, so a hand-edited value outside the pattern differs from what they send"
requirements-completed: []
coverage:
  - id: D1
    description: "The Other page shows the Internet Agent as a read-only, selectable text field in a Priority group, cut to 100 characters with the whole value as tooltip, filled from PortalSettings.user_agent"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/other.rs#other_internet_agent_display_cuts_at_100_characters"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/other.rs#other_internet_agent_is_selectable"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/other.rs#other_internet_agent_is_read_only"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/settings_host.rs#the_view_shows_the_user_agent_sucrose_sends"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/foundation.rs#welcome_carries_the_user_agent"
        status: pass
    human_judgment: true
    rationale: "No window was captured in this plan: how the row looks (spacing, width of the field, tooltip) is not proven by the test window draw; the Round A checkpoint (05-18) or the maintainer's eye check covers it"
  - id: D2
    description: "SETTING_ROWS lists every portal.md section 4 row with its owning round and a test fails when a promised row is missing, a key is unlisted, or the order differs, in the KEYS lists and in the rows each page draws"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_the_wallpaper_page_draws_its_keys_in_the_table_order"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_a_later_round_registers_its_rows_one_plan_at_a_time"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_up_to_the_current_round_have_rows"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_a_page_registers_its_keys_in_the_table_order"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/rows.rs#setting_rows_a_page_registers_no_key_the_table_does_not_list"
        status: pass
    human_judgment: false
duration: 17min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 13: The settings completeness table and the Internet Agent row Summary

**SETTING_ROWS (113 entries from portal.md section 4, each with its owning round) checked by tests against what the five settings pages register and draw, plus the read-only, selectable Internet Agent row fed by a new PortalSettings.user_agent.**

## Performance

- **Duration:** 17 min
- **Started:** 2026-12-04T12:40:19Z
- **Completed:** 2026-12-04T12:57:00Z
- **Tasks:** 2 (Task 1 tracer, Task 2 TDD)
- **Files modified:** 38 (25 are the regenerated legacy locale files)

## Accomplishments

- `PortalSettings.user_agent` is appended last under protocol 14. `view_of` fills it with `shown_user_agent`: the stored `General.UserAgent` when `sucrose_http::is_valid_user_agent` accepts it, else `DEFAULT_USER_AGENT`. No `SettingChange` names it.
- The Other page has a Priority group (`Portal.Area.Priority`) before Developer with the Internet Agent row (`.Agent`, `.Agent.Description`): a `readonly` gpui-kit input, loaded on Welcome. `internet_agent_display` shows up to 100 characters unchanged and cuts a longer value to 99 characters plus an ellipsis (counted by characters); the tooltip holds the whole value only when it was cut.
- `PREFIXES` is widened to `Portal.OtherSettingPage.` and the 25 legacy files are regenerated (LF); the launcher files did not change. The other Other page keys (data, hook, update, token) are now in the legacy files for later rounds.
- `settings/rows.rs`: `Page`, `Owner` (Phase3, Phase4, RoundA..RoundE, NotPorted), `SettingRowSpec`, `SETTING_ROWS`, `CURRENT_ROUND = RoundA`, and 10 tests. Each page module has a `cfg(test)` `KEYS` list.
- docs/FEATURES.md: the Settings pages row records the table check, the Round A rows, the Internet Agent behavior, the later rounds' rows and the not-ported rows with reasons; the Donate row says it is not ported.

## Task Commits

1. **Task 1: Internet Agent row (tracer)** - `8ab5c854` (feat)
2. **Task 2 RED: table and completeness tests, failing on empty KEYS** - `b0a2d304` (test)
3. **Task 2 GREEN: KEYS in every page and FEATURES** - `016f8f08` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

RED evidence: with empty `KEYS`, `setting_rows_up_to_the_current_round_have_rows`, `setting_rows_a_page_registers_its_keys_in_the_table_order` and `setting_rows_a_footer_control_has_its_own_key` failed on their assertions (3 failed, 7 passed, log `target/vlog/13-red.log`); the failure was an assertion about the planned behavior, not a build or discovery fault. Semantic assessment: the three failing tests are the ones that name a promised row a page does not register.

## Files Created/Modified

- `apps/sucrose-portal/src/settings/rows.rs` - the table and its tests
- `apps/sucrose-portal/src/settings/other.rs` - Priority group, `internet_agent_display`, `AGENT_MAX_CHARS`, three tests
- `apps/sucrose-portal/src/settings/{general,personal,performance,wallpaper}.rs` - `KEYS`
- `crates/sucrose-ipc/src/portal.rs`, `apps/sucrose/src/settings_host.rs` - the field and its view
- `apps/sucrose/tests/foundation.rs` - `welcome_carries_the_user_agent`
- `apps/sucrose-portal/src/i18n.rs` - three keys in `REQUIRED_KEYS`
- `xtask/src/localize.rs`, `apps/sucrose-portal/locales/legacy.*.yml`, `docs/FEATURES.md`

## Decisions Made

- The key of an entry is the legacy localization key of the row's own text. A footer control or sub-field of a row (Hide desktop icons, Disable Windows slideshow, the Network sub-fields, the Developer mode switch) is its own entry. The Preview row of Personal registers `Preview`, `Preview.LibraryPreview` and `Preview.LibraryPreviewHide`; the two store switches are Round B entries.
- A test also checks that every registered key literal is used by its page's production code (outside `KEYS` and outside the tests) and that every key has English text in `legacy.en.yml` or `sucrose.en.yml` (System and Donate keys excluded: those strings are not in the Portal's locale files).
- The value is clipped by the service with the existing `clip` (frame bound) only; the 100-character rule is a Portal display rule, so what Sucrose sends is untouched.

## Table against the pages (orchestrator note 11)

The table was built from portal.md section 4 and the legacy EN strings, then checked against what each page registers at HEAD (the literals of each page's code, after the 05-08 to 05-12 reviews). Where they disagree:

- General, **Application Theme** (`Portal.GeneralSettingPage.ThemeMode`): the page shows it, portal.md section 4 has no such row, and the legacy source (`GeneralSettingViewModel.cs`) has none: the legacy window flips the theme from its title bar (portal.md section 1). The page is right as a Rust addition; the table lists it as Phase 3 with the note.
- Performance, **Affects** on Full Screen Mode (`FullScreen.Scope`): not in the legacy page either; a Phase 4 addition, listed with the note.
- Wallpaper, the Web Engine Settings group (Allow invalid certificates, the WebView2 and CEF rows, the SmartScreen switch): Rust additions of Phase 4, listed with notes. The WebView2 and CEF rows are keyed by their engine labels (`Portal.Enum.EngineType.WebView2` and `.Cef`) because those rows have no title key of their own.
- Crash Mode and Communication Type are listed as not ported (the pages have no such row); every other legacy row is present or owned by a later round. Library Pagination was already registered (key `Portal.PersonalSettingPage.Library`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The table and KEYS are cfg(test)**
- **Found during:** Task 2
- **Issue:** the plan names `pub const KEYS` and `pub mod rows`; in a binary crate nothing outside the tests uses them, so `cargo clippy -D warnings` would flag dead code (the same reason `row_keys()` in performance.rs is `cfg(test)`).
- **Fix:** `#[cfg(test)] pub mod rows;` and `#[cfg(test)] pub const KEYS`. The acceptance greps (`pub mod rows`, `SETTING_ROWS`) still match.
- **Files modified:** apps/sucrose-portal/src/settings/mod.rs and the five page modules
- **Verification:** clippy over the workspace with `-D warnings` is clean
- **Committed in:** b0a2d304, 016f8f08

---

**Total deviations:** 1 auto-fixed (1 blocking). **Impact:** none on behavior.

## Issues Encountered

- A first full workspace run showed the two known load-sensitive WebView2 tests of `apps/sucrose/tests/portal.rs` failing (`a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`, `switching_web_themes_on_webview2_closes_each_renderer_cleanly`); they passed on a rerun alone (3 passed). They are not part of this plan.
- Scratch folders: `welcome_carries_the_user_agent` uses `TestService::start("user-agent", ...)`, the harness's own fixed-name scratch folder under the target tmp dir that it removes before each start; no new scratch helper was added.

## What ran and what was only read

Ran (Windows toolchain, from WSL): `cargo test -p xtask localize`, `cargo xtask localize --check`, `cargo test -p sucrose-ipc`, `cargo test -p sucrose-portal other_` (24 passed, the three named tests ok), `cargo build -p sucrose`, `cargo test -p sucrose --test foundation welcome_carries_the_user_agent` (the real service binary, scratch folder, ok), the settings_host view test, `cargo test -p sucrose-portal` (565 passed), `cargo test -p xtask` (180 passed, 1 ignored), `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` (clean), `cargo test --workspace --no-fail-fast` (3076 passed, 2 failed, both the WebView2 tests above, then 3 passed alone). A mutation check removed `.readonly(true)` and `other_internet_agent_is_read_only` failed, then the change was put back. `cargo xtask ci` itself was not run as one command: its three parts (fmt, clippy, test) were run separately as listed.

Only read, not run: no window of the Portal was started or captured, so the look of the Priority group and of the field (spacing, width, tooltip) is not checked beyond the test window draw; the maintainer's real settings were not read (tests use sample agents). The Linux and macOS arms were not compiled here (no platform code was added; the new code is portable).

## Known Stubs

None.

## Threat Flags

None. T-05-27 is mitigated as planned: the field is read-only, no `SettingChange` names `UserAgent`, and the value shown is the one the HTTP client accepts.

## Names later plans rely on

- New: `PortalSettings.user_agent`; `apps/sucrose/src/settings_host.rs` `shown_user_agent`; `settings::other::{internet_agent_display, AGENT_MAX_CHARS}`; `OtherPage::priority_group`; `settings::rows::{Page, Owner, SettingRowSpec, SETTING_ROWS, CURRENT_ROUND}` and `Owner::is_built`; `KEYS` in `settings::{general, personal, performance, wallpaper, other}`; keys `Portal.Area.Priority`, `Portal.OtherSettingPage.Agent`, `.Agent.Description` (legacy files); the test names above.
- Later rounds: a plan that adds a settings row draws it (a row title, a footer line label, or a control wrapped in `row::named`) and adds its entry's page KEYS item in table order and moves nothing else: a registered row of any round passes the tests. The plan that lands the last row of a round moves `CURRENT_ROUND` to that round, and the pin in `setting_rows_only_the_rounds_up_to_the_current_one_are_required` with it; Round E's last row moves it to `RoundE` and completes UI-04. A round that gives the System page its tab adds `system::KEYS`, the `registered` arm in rows.rs and the `source` arm in its tests, a `setting_rows_the_system_page_draws_its_keys_in_the_table_order` test, changes the System pin of `setting_rows_a_page_without_built_rows_is_not_shown`, and adds `Portal.SystemSettingPage.` to PREFIXES.
- Changed: `PREFIXES` in xtask/src/localize.rs (`Portal.OtherSettingPage.Developer` to `Portal.OtherSettingPage.`). Renamed or removed: none.

## Next Phase Readiness

- 05-14 to 05-17 translate the Rust-only keys (this plan added none; the Agent keys are legacy keys with human translations in the 25 files).
- UI-04 stays partial: marked nothing here, completes in Round E. 05-18 is the Round A checkpoint.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-04*

## Post-execution review

Five findings of the post-execution review were fixed, one commit each (RP-1 also covers MH-1 and CO-1, CO-3 covers RP-4, MH-4 covers CO-4 and RP-3, CO-2 covers RP-2 and MH-3).

- **RP-1** (The completeness check reads a test-only KEYS mirror, not the rendered page, so render drift and render order are not checked), `66a42100`: a test per page (`setting_rows_the_<page>_page_draws_its_keys_in_the_table_order`, five) draws the page in a test window on a recording link with the default settings and asserts that the keys of the rows it lays out, in order, equal its `KEYS` and its `SETTING_ROWS` entries in the table order. A test build notes a row's title (`SettingRow`), a footer line's label (`footer_line`) and a `row::named` control (the General checkboxes and the Select button, the Personal Library Preview switch, the Wallpaper Input Desktop, Hide desktop icons and Disable Windows slideshow checkboxes) when the page lays it out, and `rows::drawn` reads each text back to its key; this restores the T2 link from the table to the row builders that the first version dropped. The rows.rs module doc and the FEATURES Settings pages row now say what is checked (a test fails, against the drawn page). Every Round A row is drawn whatever the OS offers (an OS without the capability shows the row with its not-available line), so no fake capability was needed; nothing is written. Mutation, not committed: moving `stay_awake` before `screen_layout` in `wallpaper_group` failed `setting_rows_the_wallpaper_page_draws_its_keys_in_the_table_order` with "assertion `left == right` failed: Wallpaper: the rows the page draws, in order, against the table" (left `… InputMode.DesktopIcon, StayAwake, ScreenLayout, StretchMode, LoopMode …`, right `… InputMode.DesktopIcon, ScreenLayout, StretchMode, StayAwake, LoopMode …`).
- **CO-3** (CURRENT_ROUND guidance says only Round E moves it, but the tests force every round to move it), `74906ab0`: the unknown-key test accepts a registered row of any round and still refuses a row that is not ported or not listed; the order test compares `KEYS` with the page's entries that are built by `CURRENT_ROUND` or registered, in table order; the `CURRENT_ROUND` doc comment, the pin's message and the Later rounds line above say that a later round's rows are registered one plan at a time and the plan that lands a round's last row moves `CURRENT_ROUND` (Round E completes UI-04). The new test `setting_rows_a_later_round_registers_its_rows_one_plan_at_a_time` passes a Round B key in table order with `CURRENT_ROUND = RoundA` and fails it out of order, a not-ported key and an unlisted key; with the old rule put back it failed (not committed).
- **MH-2** (Escape in the focused Internet Agent field leaves the settings page), `71793aac`: `OtherPage::field_focused` includes the Internet Agent field; the app-level test `escape_in_the_internet_agent_field_keeps_the_other_page` (Escape with the field focused keeps Settings(Other), with the field left it returns to the Library) failed without the fix (left: Library, right: Settings(Other)).
- **MH-4** (Crash Mode 'not ported' reason cites the wrong decision (Phase 4 D-11 instead of Phase 2 D-11)), `eb09bea0`: the Crash Mode note cites Phase 2 D-11, and `setting_rows_a_row_that_is_not_ported_says_why` asserts it.
- **CO-2** (Internet Agent shows the HTTP client's agent; web wallpapers send the stored value, so the 'actually sends' claim is false), `6d071c00`: reworded without a behavior change in `shown_user_agent` (settings_host.rs), the IPC doc of `PortalSettings.user_agent`, the other.rs doc comments and FEATURES: the row shows the `User-Agent` of Sucrose's own HTTP requests, validated against the server pattern, while web wallpapers get the stored `General.UserAgent` as it is, so a hand-edited value outside the pattern differs between them. `web_user_agent` is unchanged (one rule for both channels is a maintainer decision); the provides and key-decisions lines of this SUMMARY are corrected in place.

New names: `settings::row::named` and the test-only `row::SHOWN_NOTE`; `settings::rows::{registered, expected, drawn, assert_drawn}` (the module is test-only); `OtherPage::agent_field` (test-only).

Checks after the fixes (Windows toolchain, from WSL): `cargo fmt --all` (clean), `cargo clippy --workspace --all-targets -- -D warnings` (clean), `cargo test -p sucrose-portal` (572 passed, 0 failed), `cargo test -p sucrose-ipc` (102 passed, 0 failed), `cargo test -p xtask` (180 passed, 0 failed), `cargo test -p sucrose` (931 passed, 0 failed). The Linux and macOS arms were not compiled here; the fixes add no OS-specific code. In a test build a `row::named` control sits inside a component, which adds one segment to the element ids under it; layout and behavior are the same, and outside the tests `named` returns the element itself.

## Self-Check: PASSED

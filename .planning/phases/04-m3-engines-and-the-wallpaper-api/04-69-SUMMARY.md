---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 69
subsystem: portal-performance-page
tags: [portal, settings, performance, perf-01, gpui, round-d, localization]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "PortalSettings.performance, the performance SettingChange variants and PortalRequest::GetAdapters / PortalEvent::Adapters (04-58, 04-63), the settings row, select and number field helpers (Phase 3)"
provides:
  - "The Performance tab of Settings between Personal and Wallpaper (SettingsTab::Performance, PortalPage::Performance appended at wire index 5, the PerformanceSetting argument both ways)"
  - "apps/sucrose-portal/src/settings/performance.rs: every rule of the legacy page in its groups, adapter selects over the service lists, size and ping fields with unit and host selects, the Full Screen Affects select, the battery icon"
  - "xtask localize reads Portal.PerformanceSettingPage. (48 legacy keys); the counter hint is hand-written in sucrose.en.yml; Portal.Enum.StorageType.* and the Full Screen scope keys are new"
  - "NumberField takes u32 ranges (sizes up to 99999999)"
affects: [04-70, 04-71]
requirements-completed: []
commits: 3
plan_head_before: 4ce40457429c3abb0eec08fff0d3e7c2ff75b89a
plan_head_after: 4dd3fcd3950bd8b596d858ec535b5a01da3b9a23
actuals:
  tokens: 24600
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns: ["a settings page driven by constants (GROUPS, RULES, Field::ALL) so one test pins the legacy row order", "adapter select: stored adapter, else the service's measured one, else the first; an empty list is one disabled placeholder choice with the legacy empty text"]
key-files:
  created:
    - apps/sucrose-portal/src/settings/performance.rs
  modified:
    - apps/sucrose-portal/src/settings/mod.rs
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/settings/personal.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/legacy.en.yml
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/portal_link.rs
    - docs/FEATURES.md
key-decisions:
  - "The page sends the plain SettingChange and shows only the broadcast value; a Rejected change goes through the same on_setting path and puts the broadcast value back"
  - "The battery icon follows the broadcast threshold in four Lucide steps (empty at 0, low to 20, medium to 60, full above) instead of the legacy eleven Fluent glyphs"
  - "Adapter selects open a 420 px popup so a long name shows whole while the closed 200 px select truncates with an ellipsis"
  - "Hosts of the ping select are not translated (service names); storage units are Portal.Enum.StorageType.* keys with the legacy enum names as English text"
duration: 20 min
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "Settings has a Performance tab between Personal and Wallpaper and the Portal opens on it with the PerformanceSetting argument"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/mod.rs#settings_tabs_follow_the_legacy_order_with_performance_between_personal_and_wallpaper"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/main.rs#performance_setting_opens_the_performance_page"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/portal_link.rs#the_portal_argument_comes_from_the_page_enum"
        status: pass
    human_judgment: false
  - id: D2
    description: "Every rule row (legacy order and groups) sends its SettingChange and shows what the service stored; numbers clamp to their legacy ranges; the Full Screen Affects select sends FullScreenScope"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/performance.rs#performance_rows_follow_the_legacy_order_in_their_groups"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/performance.rs#performance_sizes_take_zero_to_99999999_ping_zero_to_1000_and_usages_zero_to_100"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/performance.rs#performance_the_units_the_hosts_and_the_scope_come_from_the_service_lists"
        status: pass
    human_judgment: false
  - id: D3
    description: "An empty adapter list shows the legacy empty text in a disabled select; the adapter shown is the stored one, then the measured one, then the first"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/performance.rs#performance_an_empty_adapter_list_shows_the_legacy_empty_text_in_a_disabled_select"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/performance.rs#performance_the_adapter_shown_is_the_stored_one_then_the_services_choice_then_the_first"
        status: pass
    human_judgment: false
  - id: D4
    description: "The page looks as specified: groups in order, hints, footers, truncated adapter names, battery icon and Full Screen scope rows below the first screen"
    requirement: PERF-01
    verification:
      - kind: manual_procedural
        ref: "target/perf-page.png and target/perf-page-tall.png (PrintWindow captures of the release Portal)"
        status: unknown
    human_judgment: true
    rationale: "Only the first 1100 px of the page could be captured (the window cannot grow taller than the screen and no input is synthesized to scroll), so the rows from Network Usage downward, the adapter popup and a long-name look were not seen"
---

# Phase 4 Plan 69: The Performance page Summary

**The Portal gets a Performance tab between Personal and Wallpaper that sets every performance rule in the legacy order: counters, pause rule, system resources with adapters, sizes and ping, operating system, laptop and system rows, with the new Full Screen scope select, over the 04-58 IPC.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-11-29T17:00:51Z
- **Completed:** 2026-11-29T17:21:00Z
- **Tasks:** 3 (1 tracer, 2 auto)
- **Files modified:** 15 (1 created)

## Accomplishments

- Task 1 (tracer): `PortalPage::Performance` (appended, wire index 5), `SettingsTab::Performance`, the `PerformanceSetting` argument in the Portal and in `portal_args`, the localize prefix and the counter hint wording, and a page with Performance Counters, Pause Rule and the Processor Usage row. Tracer verified end-to-end (`localize --check`, the portal, portal_link and ipc tests) and expanded.
- Task 2: every other row. Rules are table-driven (`GROUPS`, `RULES`, `Field::ALL`), the adapter selects follow `GetAdapters` (sent when the tab opens and after a Welcome that finds the Portal on this tab), sizes take 0..99999999 with a unit select, ping 0..1000 with a host select, the battery row has an icon that follows the value, and the Full Screen row has the Affects select (Only that screen, All screens).
- Task 3: release build, scratch library, a captured look at the page, and the FEATURES rows.

## What the capture shows

Release build, scratch library `target/perf-page-lib` (data folder confirmed by the service log files landing there), service `--no-portal`, Portal `--no-focus PerformanceSetting`, PrintWindow captures `target/perf-page.png` (916 x 608) and `target/perf-page-tall.png` (960 x 1100; the window was widened and heightened with an ad-hoc SetWindowPos of the Portal's own window, nothing committed). The service played the `gif-anim` theme on engine Mpv during the run; both apps were stopped and `tasklist.exe` shows no Sucrose process.

- Header: General, Personal, **Performance** (selected, underlined), Wallpaper, Other.
- Group "Performance": Performance Counters row with its switch on and the info note "Note: None of the performance rules below will work."; Pause Rule row with the Light select and the sentence "Light pauses playback and resumes at once. Heavy also frees memory and graphics resources, so resuming can take a moment."
- Group "System Resources": Processor Usage (Resume, footer "Processor Usage (%)" 70); Graphics Usage (Resume, footer "Graphics Processing Unit" showing "NVIDIA GeForce RTX 3050 L..." cut with an ellipsis, "Graphics Usage (%)" 70); Memory Usage (Resume, "Memory Usage (%)" 80); Network Usage (Resume, footer "Network Adapter" showing "Realtek Gaming 2.5GbE Fa..." cut with an ellipsis, Upload Size 800 Kilobyte, Download Size 10 Megabyte, Ping Value (MS) 100 Bing).
- Not seen: Network Usage's bottom edge, and the Operating System, Laptop and System groups (battery icon, Full Screen Affects select) below it; the adapter popup. Their order, keys and ranges are pinned by unit tests, their look is not checked. This is why coverage D4 is `human_judgment: true` and `status: unknown`.

## Task Commits

1. **Task 1: the Performance tab and the Processor row (tracer)** - `316d955f` (feat)
2. **Task 2: every other row, adapters, sizes and the Full Screen scope** - `134df7fc` (feat)
3. **Task 3: FEATURES rows (the capture is an unattended check, nothing to commit)** - `4dd3fcd3` (docs)

**Plan metadata:** the docs commit that follows this SUMMARY.

## Files Created/Modified

- `apps/sucrose-portal/src/settings/performance.rs` - the page, its pure helpers and 17 unit tests
- `apps/sucrose-portal/src/settings/{mod,row,personal}.rs` - the tab, the u32 NumberField and its callers
- `apps/sucrose-portal/src/{app,header,main,assets,i18n}.rs` - wiring, the tab, the argument, the four battery icons, the required keys
- `apps/sucrose-portal/locales/{legacy,sucrose}.en.yml` - 48 generated legacy keys; the counter hint, the pause hint, the scope and the storage unit keys
- `xtask/src/localize.rs`, `crates/sucrose-ipc/src/portal.rs`, `apps/sucrose/src/portal_link.rs`, `docs/FEATURES.md`

## Decisions Made

See `key-decisions`. The legacy Communication Type keys are generated into legacy.en.yml with the rest of the prefix but have no row (D-26).

## Deviations from Plan

**1. [Rule 3 - Process] Rust TDD without separate RED commits**
- **Found during:** Tasks 1 and 2 (`tdd="true"`)
- **Issue:** A failing-to-compile test commit cannot pass the hooks and `cargo clippy`, and the Rust test and its code live in one file.
- **Fix:** The tests were written first and the RED state was observed locally each time (Task 1: `no variant named Performance` in the ipc test; Task 2: 11 unresolved items in the performance tests), then the code was written; each task is one commit holding tests and code.
- **Commits:** `316d955f`, `134df7fc`

**2. [Rule 1 - Bug] `row_keys` was dead code outside tests**
- **Found during:** Task 2 clippy
- **Fix:** it is `#[cfg(test)]`; the page draws from the same `GROUPS` constant the test reads.
- **Commit:** `134df7fc`

**3. [Rule 3 - Blocking] Capture window height**
- **Found during:** Task 3
- **Issue:** the page is taller than the screen; the window cannot be resized past 1100 px and scrolling needs input.
- **Fix:** none possible within the desktop-safety rules; recorded above as not checked.

---

**Total deviations:** 3 (1 process, 1 bug, 1 blocking). **Impact on plan:** none on the code; the lower groups' look is left for /gsd-verify-work or the 04-71 checkpoint.

## Issues Encountered

- The REPL file reader strips CRLF; the helper that edited files restored CRLF from `git ls-files --eol` (xtask/src/localize.rs and docs/FEATURES.md stayed CRLF, FEATURES keeps no final newline). `git status` shows no stray line-ending changes.
- The rust-i18n-driven row titles use the generated legacy keys; the legacy Counter hint is replaced by sucrose.en.yml (REPLACED_KEYS).

## Known Stubs

None. (The popup of the adapter selects, the long-name look and the groups below Network were not seen; see the capture section.)

## Threat Flags

None. The page adds no endpoint or trust boundary: it only sends the existing `PortalRequest::Change` and `GetAdapters` (T-04-150: the service clamps and validates, the page clamps for display).

## Next Phase Readiness

- 04-70 and 04-71 can rely on every rule being settable from the Portal; 04-71 marks PERF-01 under the Round D complete rule (this plan marks nothing: `requirements-completed: []`).
- Open for /gsd-verify-work: the look of the Operating System, Laptop and System groups and the adapter popup (see D4).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*

## Self-Check: PASSED

- Created: `apps/sucrose-portal/src/settings/performance.rs` found.
- Commits `316d955f`, `134df7fc`, `4dd3fcd3` are ancestors of HEAD.
- Acceptance: legacy.en.yml has 48 `Portal.PerformanceSettingPage` keys (at least 30); settings/mod.rs has 8 `Performance` matches (at least 2); a test lists the row keys in the legacy order.
- `cargo xtask ci` passed (fmt, clippy, 2315 tests, 0 failed); no Sucrose process is left running.

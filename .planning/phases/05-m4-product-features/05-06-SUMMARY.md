---
phase: 05-m4-product-features
plan: 06
subsystem: ui
tags: [tray, i18n, rust-i18n, muda, tray-icon, tray-02, ui-06]

requires:
  - phase: 05-m4-product-features
    provides: "05-02 foundation test file and Culture setting change, 05-05 the shared HTTP client (no code dependency)"
provides:
  - "apps/sucrose/locales: launcher.<xx>.yml x25 (generated from the legacy Launcher locale files), service.en.yml (service-only keys); cargo xtask localize target 'service'"
  - "apps/sucrose/src/i18n.rs: locale, effective, language_changed, apply, tr, tr_with (and a test-only english)"
  - "apps/sucrose/src/tray_menu.rs: TrayState, RunningWallpaper, RuleState (re-export), MenuChange, TrayCommand, REPORT_ISSUE_URL, build, actions, changes, route"
  - "Platform: TrayAction::{Open, CloseWallpapers, ReloadWallpapers, OpenWallpaper, Settings, ReportIssue, Exit}, TrayEntry, Tray::apply, Platform::open_url, is_https_url"
  - "Log lines: tray menu built, tray menu updated, service language applied"
affects: [05-07, 05-14, 05-17, 05-18]

actuals:
  tokens: 37600
  tasks: 3
  commits: 3

commits: 3
plan_head_before: fec0eafd4a5957fc9236db4b0c6033acf7d43f35
plan_head_after: 7fe40de5bc04bcad8b316a7019372b7ed800e895

tech-stack:
  added: ["rust-i18n (already a workspace dependency, now also used by apps/sucrose)"]
  patterns:
    - "The tray menu is a pure function of TrayState (build), compared with the entries shown (changes) and applied in place or rebuilt (Tray::apply); one refresh_tray runs after every event on the loop thread"
    - "The service keeps its own locale set, separate from the Portal's strings; in a test build the applied locale is per thread so parallel tests do not share it"

key-files:
  created:
    - apps/sucrose/src/i18n.rs
    - apps/sucrose/src/tray_menu.rs
    - apps/sucrose/locales/service.en.yml
    - apps/sucrose/locales/launcher.<xx>.yml (25 files)
    - crates/sucrose-platform/src/os_windows/url.rs
  modified:
    - xtask/src/localize.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/lifecycle.rs
    - apps/sucrose/tests/foundation.rs
    - apps/sucrose/Cargo.toml
    - Cargo.lock
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/tray.rs
    - crates/sucrose-platform/src/unsupported.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "A tray Close goes through the Remove Wallpaper path (handle_remove) and the service remembers the closed theme (TrayMemo.closed_theme) so Open Wallpaper still appears after Span or Duplicate cleared Library.Selected"
  - "Tray::apply changes items in place when only text or enabled flags differ and builds a new menu (replacing the id wiring, T-05-11) when the item sequence differs"
  - "Platform::open_url takes only https addresses (is_https_url) and the one caller passes the fixed issue address"

patterns-established:
  - "Names later plans rely on: see the section of that name below"

requirements-completed: []

coverage:
  - id: D1
    description: "The service has its own locale set (25 launcher files generated from the legacy Launcher locales, service.en.yml for service-only keys) and labels the tray and tooltip from it; the locale follows General.Culture, then the OS language"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "cargo test -p sucrose i18n (8 tests: every language resolves every key, English fallback, placeholders, effective language, language_changed, folder content)"
        status: pass
      - kind: other
        ref: "cargo xtask localize --check"
        status: pass
    human_judgment: false
  - id: D2
    description: "The menu is built from the service state with every Round A item (Open, Close, Reload, Open Wallpaper, Settings, Report Issue, exit item), the All wording for more than one monitor, Paused and Closed suffixes, and each item has a command"
    requirement: TRAY-02
    verification:
      - kind: unit
        ref: "cargo test -p sucrose tray_menu (18 tests, incl. report_issue_opens_the_fixed_https_issue_address, settings_opens_the_portal_at_general, close_and_reload_name_every_running_monitor)"
        status: pass
      - kind: other
        ref: "scratch run target/tray-a, tone-video, Culture TR: wallpaper placed, last tray menu built line has locale=tr and CloseWallpapers"
        status: pass
    human_judgment: false
  - id: D3
    description: "A language change relabels the tray menu and the tooltip in the same loop turn, within a second"
    requirement: UI-06
    verification:
      - kind: integration
        ref: "cargo test -p sucrose --test foundation a_culture_change_relabels_the_tray_within_a_second"
        status: pass
    human_judgment: false
  - id: D4
    description: "Platform::open_url opens only https addresses; Tray::apply replaces the id wiring so only ids of the current menu map to actions"
    requirement: TRAY-02
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform (is_https_url and same_structure tests)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Choosing Close, Reload, Open Wallpaper, Settings or Report Issue in the real native menu does what the command says"
    requirement: TRAY-02
    verification: []
    human_judgment: true
    rationale: "No input is synthesized on the maintainer's desktop; the routing is unit tested and the handlers compile and reuse the existing paths, but no menu item was clicked"

duration: 32 min
completed: 2026-12-03
status: complete
---

# Phase 05 Plan 06: Tray menu with every Round A item in the service's language Summary

**The service labels its tray from a locale set of its own (25 legacy Launcher languages plus service-only keys) and builds the native menu from its state, with Close and Reload for every monitor, Open Wallpaper, Settings and Report Issue, following every state change and a language change within a second**

## Performance

- **Duration:** 32 min
- **Started:** 2026-12-03T22:37:00Z
- **Completed:** 2026-12-03T23:09:00Z
- **Tasks:** 3 (task 1 is the tracer)
- **Files modified:** 42 in three commits (about 30 of them generated locale files)

## Accomplishments

- `cargo xtask localize` has a second target, `service`, that generates `apps/sucrose/locales/launcher.<xx>.yml` (26 keys each) from the legacy Launcher locale files; `service.en.yml` holds the keys the legacy files do not have (the plural Close and Reload labels, the tooltip sentences). The locale of a key falls back to English.
- `i18n.rs` applies the language from `General.Culture`, else the OS UI language, and logs it; the old English label constants of lifecycle.rs are gone (`exit_key` names the key instead).
- The platform tray takes `TrayEntry` lists: `Tray::apply` updates text and enabled flags in place when the structure is unchanged and builds a new menu (with a new id wiring) otherwise. `Platform::open_url` opens https addresses only.
- `tray_menu.rs` is pure: `build(&TrayState)`, `changes(old, new)`, `route(action, &TrayState)`. The service rebuilds the state after every event (`refresh_tray`) and runs the command of each item: Close and Reload for every running monitor, Open Wallpaper through the Use path, Settings opens the Portal at General (or brings an open one to that page), Report Issue opens the issue page.
- A Culture change applies the language, relabels the menu and sets the tooltip in the same loop turn.

## Task Commits

1. **Task 1: the service labels its tray from a locale set of its own (tracer)** - `4a90abfc` (feat)
2. **Task 2: the tray menu is built from the service state with every Round A item and a command for each** - `2de8d50b` (feat)
3. **Task 3: the tray menu follows every state change and the language within a second** - `7fe40de5` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md (after this file).

## Tracer feedback gate

Task 1 was the tracer. Its verify chain (localize --check, the i18n and lifecycle tests, the build, the scratch run) passed before Task 2 started: tracer verified end-to-end, expanded. Task 1's own log lines had `items=[Open, Exit]`; the lines below are from the Task 2 run, which is the same service with the full menu.

## What ran and what was only read

Ran, all passing:
- `cargo xtask localize --check`; `cargo test -p sucrose i18n` and `lifecycle` (Task 1); `cargo test -p sucrose tray_menu`: 18 passed, with `report_issue_opens_the_fixed_https_issue_address` and `settings_opens_the_portal_at_general` listed ok; `cargo test -p sucrose-platform`: all suites pass (for example 200 passed, 18 passed).
- The scratch run of Task 2: `cargo xtask synth-library --out target/tray-a --count 2 --media-fixtures --select tone-video --force --set 'General.Culture="TR"' --set 'General.AppVisible=true'`, service started with `--no-portal` for 14 s (the plan says 12 s; 14 gives the first start more room), stopped with `taskkill.exe /IM sucrose.exe /F`, `remaining=0`. Lines from the Service log:
  - `2026-12-03T23:00:33.443181Z  INFO sucrose::i18n: service language applied code="tr" source=settings`
  - `2026-12-03T23:00:33.447077Z  INFO sucrose::service: wallpaper placed monitor=\\.\DISPLAY1 ... theme="tone-video" rect=[0, 0, 1920, 1080]`
  - the last (current) menu: `2026-12-03T23:00:33.477716Z  INFO sucrose::service: tray menu built locale="tr" items=[Open, CloseWallpapers, ReloadWallpapers, Settings, ReportIssue, Exit]`
- The foundation test of Task 3 (`cargo test -p sucrose --test foundation -- --test-threads=1 --nocapture`), lines it printed:
  - `2026-12-03T23:03:20.549442Z  INFO sucrose::i18n: service language applied code="de" source=settings`
  - `2026-12-03T23:03:20.550568Z  INFO sucrose::service: tray menu updated locale="de" items=[Open, Settings, ReportIssue, Exit]`
  (1.1 ms apart; the test asserts under one second.)
- `cargo test -p sucrose --bin sucrose`: 728 passed, 2 ignored; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo fmt --all`; `cargo xtask ci` (fmt, clippy, test of the workspace): exit 0.
- `git ls-files --eol` for tray_menu.rs, i18n.rs, service.en.yml, launcher.tr.yml and url.rs: `i/lf w/lf`. No Rust Sucrose process was left (`tasklist.exe` count 0 after `cargo xtask ci`).

Only read, not run:
- No menu item was clicked (no input is synthesized on the maintainer's desktop). Routing of each item is unit tested through `route`; the handlers in service.rs for Close, Reload, Open Wallpaper, Settings and Report Issue compile and reuse the Remove, restart, Use and `open_portal` paths, but were not driven end to end. `ShellExecuteExW` in `open_url` was not called against a real browser. D5 in the coverage block says so and is flagged for /gsd-verify-work.
- The Linux and macOS arms: `unsupported.rs` and the default `Platform::open_url` were written to compile warning-free there, but only the Windows target was built here; CI and 05-18's Docker check cover the others.
- The RED step of the TDD tasks was not passed through `gsd_run check tdd-red-evidence` (no adapter for cargo test output).

## Names later plans rely on

New, kept exactly: `i18n::{locale, effective, language_changed, apply, tr, tr_with}`; `lifecycle::exit_key(app_exit) -> &'static str` (replaces `exit_label`); `tray_menu::{TrayState { running, rule, portal_running, startable_selected, app_exit }, RunningWallpaper { monitor_id }, MenuChange { Same, Relabel, Rebuild }, TrayCommand, REPORT_ISSUE_URL, build, actions, changes, route}`; `sucrose_platform::{TrayAction, TrayEntry, TrayEntry::same_structure, Tray::apply, Platform::open_url, is_https_url}`; service.rs `TrayMemo`, `refresh_tray`, `tray_state`, `close_wallpapers`, `reload_wallpapers`; the xtask `Target` fields `neutral` and `generated`; the keys `Launcher.WallCloseAll`, `Launcher.WallReloadAll`, `Service.Tooltip.*`.

Changed against the plan's text: `RunningWallpaper` has only `monitor_id` (no `title`, no `customizable`); 05-07 adds `customizable` when it adds Customize. `TrayLabels`, `set_open_enabled` and `set_exit_label` no longer exist.

## Decisions Made

No D-id was reserved or added by this plan. The three choices under key-decisions are implementation choices inside the plan's freedom.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The plan's scratch commands never show a tray**
- **Found during:** Task 1 and Task 2 scratch runs
- **Issue:** the verify commands start the service on a synthesized library without `General.AppVisible`, so the tray is not built and `tray menu built` never appears
- **Fix:** both runs add `--set 'General.AppVisible=true'`
- **Files modified:** none (a command change)
- **Committed in:** not applicable

**2. [Rule 1 - Bug] unresolved import in the first i18n module**
- **Found during:** Task 1 build
- **Issue:** `Settings` was imported from `sucrose_core::settings`; it lives in `sucrose_config::model`
- **Fix:** import corrected
- **Files modified:** apps/sucrose/src/i18n.rs
- **Committed in:** 4a90abfc

**3. [Rule 1 - Bug] A tooltip test expected the status sentence to change with the language**
- **Found during:** Task 3 test run
- **Issue:** the status sentences are in service.en.yml only and `Launcher.TrayText` is the product name in every language, so the test's assertion was wrong; only the legacy words inside the rule sentence (Paused, Closed) follow the language
- **Fix:** the test asserts that the status line reads in English and the rule line changes
- **Files modified:** apps/sucrose/src/service.rs (test)
- **Committed in:** 7fe40de5

### Choices inside the plan's freedom

- `apps/sucrose/translation-review.yml` is not created: the plan says it arrives with 05-14; the `service` target only names its path.
- `RunningWallpaper` carries no `title` and no `customizable` (see above).
- Close memorises the closed theme in the service (`TrayMemo.closed_theme`) so Open Wallpaper is offered after a Span or Duplicate Close, which clears `Library.Selected`; the legacy tray starts the selected theme after Close.
- The startable check for Open Wallpaper is cached for 5 s so the menu rebuild after every event does not read the theme folder each time.
- The foundation test parses the log time itself (microseconds) next to common's `log_instant`, which has a midnight handling of its own; both are tested.
- docs/FEATURES.md (tray row) and docs/ARCHITECTURE.md (platform crate entry) were corrected in the Task 3 commit because the old text said the labels are English and the full menu is later.

**Total deviations:** 3 auto-fixed (1 blocking command, 2 bugs). **Impact on plan:** none on scope.

## Known Stubs

None. The service's own tooltip sentences read in English in every language until the translations of 05-14 arrive; this is recorded in docs/FEATURES.md and is not a stub.

## Threat Flags

None. T-05-11 (id wiring replaced with the menu), T-05-12 (https only, fixed address) and T-05-13 (Close and Reload reuse the Remove and restart paths, no C# process touched) are mitigated as planned; no new dependency was added.

## Self-Check: PASSED

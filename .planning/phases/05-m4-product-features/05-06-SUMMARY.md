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
  - "apps/sucrose/src/i18n.rs: locale, effective, language_changed, apply, tr, tr_with, condition_key (and a test-only english)"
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
    - "The tray menu is a pure function of TrayState (build), compared with the entries shown (changes) and applied in place or filled again in the new order with the item each action keeps (Tray::apply); one refresh_tray runs after every event on the loop thread"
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
  - "A tray Close is a stop for this run (Fleet.closed_by_user): the renderer of every monitor closes and no setting is written; Open Wallpaper applies the stored placement again, every monitor with its own theme (corrected by the post-execution review, CO-1: the first version went through the Remove Wallpaper path and wrote the settings)"
  - "Tray::apply changes items in place when only text or enabled flags differ and fills the same menu again in the new order when the item sequence differs; an action keeps its menu item, and the id wiring holds only the items the menu holds (T-05-11; corrected by the post-execution review, CO-3: the first version built a new menu with new ids)"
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
        ref: "cargo test -p sucrose tray_menu (17 tests since the post-execution review, incl. report_issue_opens_the_fixed_https_issue_address, settings_opens_the_portal_at_general, close_and_reload_name_every_running_monitor; the count of running monitors and the Close, Open Wallpaper and Reload handlers are tested on a fleet in service.rs)"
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
    description: "Platform::open_url opens only https addresses; Tray::apply keeps the id wiring to the items the menu holds, so only ids of the current menu map to actions"
    requirement: TRAY-02
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform (is_https_url and same_structure tests; os_windows::tray tests since the post-execution review)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Choosing Close, Reload, Open Wallpaper, Settings or Report Issue in the real native menu does what the command says"
    requirement: TRAY-02
    verification: []
    human_judgment: true
    rationale: "No input is synthesized on the maintainer's desktop; the routing is unit tested and, since the post-execution review, so are the Close, Open Wallpaper and Reload handlers on a fleet, but no menu item was clicked"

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
- The platform tray takes `TrayEntry` lists: `Tray::apply` updates text and enabled flags in place when the structure is unchanged and fills the same menu again in the new order otherwise; an action keeps its menu item, and Open Sucrose is the menu's default item (post-execution review, CO-3 and RP-5; the first version built a new menu with a new id wiring). `Platform::open_url` opens https addresses only.
- `tray_menu.rs` is pure: `build(&TrayState)`, `changes(old, new)`, `route(action, &TrayState)`. The service rebuilds the state after every event (`refresh_tray`) and runs the command of each item: Close (a stop for this run that writes no setting) and Reload for every running monitor, Open Wallpaper from the stored placement after a Close and through the Use path otherwise (post-execution review, CO-1), Settings opens the Portal at General (or brings an open one to that page), Report Issue opens the issue page.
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
- No menu item was clicked (no input is synthesized on the maintainer's desktop). Routing of each item is unit tested through `route`; the handlers in service.rs for Close, Reload, Open Wallpaper, Settings and Report Issue compile and reuse the monitor close, restart, Use and `open_portal` paths (Close, Open Wallpaper and Reload are unit tested on a fleet since the post-execution review), but were not driven end to end. `ShellExecuteExW` in `open_url` was not called against a real browser. D5 in the coverage block says so and is flagged for /gsd-verify-work.
- The Linux and macOS arms: `unsupported.rs` and the default `Platform::open_url` were written to compile warning-free there, but only the Windows target was built here; CI and 05-18's Docker check cover the others.
- The RED step of the TDD tasks was not passed through `gsd_run check tdd-red-evidence` (no adapter for cargo test output).

## Names later plans rely on

New, kept exactly: `i18n::{locale, effective, language_changed, apply, tr, tr_with}`; `lifecycle::exit_key(app_exit) -> &'static str` (replaces `exit_label`); `tray_menu::{TrayState { running, rule, portal_running, startable_selected, app_exit }, RunningWallpaper { monitor_id }, MenuChange { Same, Relabel, Rebuild }, TrayCommand, REPORT_ISSUE_URL, build, actions, changes, route}`; `sucrose_platform::{TrayAction, TrayEntry, TrayEntry::same_structure, Tray::apply, Platform::open_url, is_https_url}`; service.rs `TrayMemo`, `refresh_tray`, `tray_state`, `close_wallpapers`, `reload_wallpapers`; the xtask `Target` fields `neutral` and `generated`; the keys `Launcher.WallCloseAll`, `Launcher.WallReloadAll`, `Service.Tooltip.*`.

Changed against the plan's text: `RunningWallpaper` has only `monitor_id` (no `title`, no `customizable`); 05-07 adds `customizable` when it adds Customize. `TrayLabels`, `set_open_enabled` and `set_exit_label` no longer exist.

Changed by the post-execution review (see that section): `Tray::apply`, `TrayAction`, `TrayEntry` and `tray_menu::build` are as before. In service.rs `close_wallpapers(monitors, fleet, ctx)` takes no settings host and returns the new status, and `running_wallpapers(fleet, running_slots)` takes the slots that have a renderer process; `TrayMemo.closed_theme`, `TrayMemo::candidate`, `ClosedByTray` and `STARTABLE_TTL` are gone. New in service.rs: `Fleet.closed_by_user`, `Fleet::{close_by_user, open_by_user}`, `open_wallpapers`, `rebuild_jobs`, `open_candidates`, `TrayMemo::{invalidate, startable_by}`, `RuleClosed::coming_back`, `tooltip_text`, `FIXED_TEXTS`, `NO_RENDERER_STARTED`, `WALLPAPER_CLOSED`. New in i18n.rs: `condition_key`. In the platform tray `build_menu` and the fields `Tray.shown` and `Tray.items` are replaced by the private `MenuBook` (`apply`, `item`, `line`, `wired`, `mark_default`), the place where 05-07 adds its entries. New keys: `Service.Condition.<Variant>` (15), `Service.Reason.{NoMonitor, NothingPlaced, WallpaperRemoved, WallpaperClosed, NoRendererStarted}`, `Service.Hint.CheckTheLog`. A later plan that adds another way to change theme files (delete, import, edit) calls `TrayMemo::invalidate` there.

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
- **Fix:** the test asserts that the status line reads in English and the rule line changes (the post-execution review, MH-3, replaced this: the test now compares both lines with the texts of their keys in the applied language and asserts no English)
- **Files modified:** apps/sucrose/src/service.rs (test)
- **Committed in:** 7fe40de5

### Choices inside the plan's freedom

- `apps/sucrose/translation-review.yml` is not created: the plan says it arrives with 05-14; the `service` target only names its path.
- `RunningWallpaper` carries no `title` and no `customizable` (see above).
- Close is a stop for this run and writes no setting: the fleet remembers that the user closed the wallpaper (`Fleet.closed_by_user`) and Open Wallpaper applies the stored placement again, as the legacy tray stops the engine on Close and starts the stored selection on Open Wallpaper. (Corrected by the post-execution review, CO-1: the first version went through Remove Wallpaper, which clears `Library.Selected` or the assignments, and kept the closed theme in `TrayMemo.closed_theme`.)
- The startable check for Open Wallpaper is kept until an event can change its answer (`TrayMemo::invalidate`) or another library location or theme is asked about, so the menu state built after every event does not read the theme folder each time. (Corrected by the post-execution review, RP-4: the first version asked again every 5 s.)
- A wallpaper that restarts keeps counting as running, so the menu keeps Close and Reload through a restart (post-execution review, CO-3; recorded in docs/FEATURES.md).
- The foundation test parses the log time itself (microseconds) next to common's `log_instant`, which has a midnight handling of its own; both are tested.
- docs/FEATURES.md (tray row) and docs/ARCHITECTURE.md (platform crate entry) were corrected in the Task 3 commit because the old text said the labels are English and the full menu is later.

**Total deviations:** 3 auto-fixed (1 blocking command, 2 bugs). **Impact on plan:** none on scope.

## Known Stubs

None. The service's own tooltip sentences read in English in every language until the translations of 05-14 arrive, and so do the names of the rule conditions and the reasons and hints the service words itself, which have keys since the post-execution review (MH-3); the reasons of the theme gate, of a renderer and of a spent restart budget have no key and stay English. This is recorded in docs/FEATURES.md and is not a stub.

## Threat Flags

None. T-05-11 (the id wiring holds only the items the menu holds, so the id of an item that left the menu or of another menu is ignored), T-05-12 (https only, fixed address) and T-05-13 (Close reuses the close path of a monitor that lost its wallpaper and Reload the restart path; no setting, theme or file is written or deleted and no C# process is touched) are mitigated; no new dependency was added.

## Post-execution review

The review of this plan found eight things to fix; each is one commit after the plan's own.

- **CO-1: Tray Close Wallpaper is a persistent Remove: it clears Library.Selected or deletes the DisplayAssignments entries, and Open Wallpaper cannot restore what was closed** (`6643c023`). Close Wallpaper is a stop for this run: the renderer of every monitor closes, the fleet remembers that the user closed the wallpaper (`Fleet.closed_by_user`) and places nothing on a monitor change, and no setting is written; Open Wallpaper builds the jobs again and applies the stored placement, so every monitor gets its own theme back, a Use opens the whole wallpaper again, and the next start of Sucrose plays it again (the legacy tray stops the engine on Close and starts the stored selection on Open Wallpaper).
- **MH-2: Truth 9 is asserted by a test that restates its input; the code that derives the running monitors and runs Close, Reload and Open Wallpaper has no test, and a Span counts as one** (`3c6e7b8f`). The test that restated its input is replaced by service tests on a fleet: two monitors with one theme count as two in Per display and in Duplicate, a Span is one wallpaper with the singular labels (recorded in the UI-SPEC tray row 3 and in docs/FEATURES.md), a renderer the service closed is left out, the tray state offers Open Wallpaper after a Close, and Reload restarts the renderer of every monitor.
- **RP-4: While no wallpaper runs the service checks the theme's files on its loop thread every 5 seconds** (`56c7a79a`). The answer about the themes Open Wallpaper would start is kept until `TrayMemo::invalidate` (a Use, a Remove, a tray Close or Open Wallpaper, a finished library maintenance or move) or until another library location or theme is asked about; no clock reads the theme files again.
- **CO-3: A menu rebuild that lands while the tray menu is open drops the user's click; every Reload or restart causes two such rebuilds and shows an enabled Open Wallpaper in between** (`a9d89c44`). The platform tray keeps one menu and one item per action for its life and fills the same menu again in the new order when the items change, so an action that stays keeps its command id and a click that was on its way still reaches it; a wallpaper that restarts keeps counting as running, so a restart no longer changes the menu twice and never offers Open Wallpaper in between (recorded in docs/FEATURES.md).
- **RP-5: UI-SPEC focal point for the tray (Open Sucrose as the bold default item) is neither built nor recorded** (`f2de193f`). Open Sucrose is made the default item of the menu after every refill (`SetMenuDefaultItem` on the popup menu), which Windows draws bold; a failure is logged and costs the bold text only.
- **MH-3: English texts still reach the tray tooltip without a locale key (rule condition names, no-wallpaper reasons), and a new test pins the mixed-language result** (`e98d4500`). The 15 rule condition names (`Service.Condition.*`, through `i18n::condition_key`) and the reasons and hints the service words itself (`Service.Reason.*`, `Service.Hint.CheckTheLog`) have keys in service.en.yml and reach the tooltip through them, while the log and the comparisons in the code keep the English constants; the tooltip test compares with the texts of the keys and asserts no English any more.
- **CO-2: Service texts now follow the OS language, which breaks an existing desktop test on the maintainer's Turkish Windows and makes the new foundation test vacuous on a German one** (`0c5f0366`). The ignored memory rule test and the tray relabel test store `General.Culture` EN, and the relabel test looks for the `code="de" source=settings` line that only the change can write.
- **CO-5: Nothing in the test gate checks that the 25 generated launcher.<xx>.yml files are current: the xtask staleness tests are hard-wired to the Portal target** (`7e8f6592`). The two xtask tests that compare the generated locale files with their source loop over every target, so a stale or hand-edited `launcher.<xx>.yml` of the service fails `cargo test`; the usage text names `--target portal|service`.

The checker of the first round found two more points in its fix commits; a second, small round fixed them, each in one commit.

- **N-1: A display mode change kept for a rule is retried on every governor evaluation while the wallpaper is closed from the tray** (`58a23246`). A snapshot applied while the user has the wallpaper closed from the tray drops the display mode change the fleet kept for a rule (`Fleet.replan_pending`), so the evaluation in which the rule lets go reads the monitors once and no later one does, and Open Wallpaper or a Use places every monitor by the mode as saved; a Fleet test covers both orders, the tray Close before the rule and the mode change and after them.
- **N-2: FEATURES tray row now attributes the item-keeping claim to the culture relabel test** (`89e5c9a2`). The tray row of docs/FEATURES.md names `a_culture_change_relabels_the_tray_within_a_second` directly after "within a second" again and the platform test `an_action_that_stays_in_the_menu_keeps_its_command_when_the_items_change` for the clause about an action that keeps its menu item.

What ran after the fixes, all passing: `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test -p sucrose` (740 unit tests passed and 2 ignored; the integration suites: engines 3 passed and 26 ignored, foundation 5 passed, manifest 1 passed, portal 41 passed and 40 ignored); `cargo test -p sucrose-platform` (203 unit tests passed, 2 ignored; the other suites pass); `cargo test -p xtask` (179 passed, 1 ignored); `cargo test -p sucrose --test foundation a_culture_change_relabels_the_tray_within_a_second -- --test-threads=1 --nocapture` ten times in a row, ten passes, each printing a `service language applied code="de" source=settings` line. With one text changed by hand in `apps/sucrose/locales/launcher.tr.yml` the xtask test failed with "the service target, TR"; the file was restored and the test passes.

What ran after the second round, all passing: `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test -p sucrose` (741 unit tests passed and 2 ignored; the integration suites: engines 3 passed and 26 ignored, foundation 5 passed, manifest 1 passed, portal 41 passed and 40 ignored). Without the fix the new test `a_kept_display_mode_change_is_tried_once_while_the_wallpaper_is_closed_from_the_tray_and_open_applies_it` failed in both orders: the monitors were read in 8 of 10 evaluations instead of once. The sequence was not run in the real service: it is proven on a fleet in that unit test.

Still only read, not run: no tray item was clicked and no input was synthesized, so Close, Open Wallpaper and Reload are proven on a fleet in unit tests and not in the native menu; the bold Open Sucrose item is asserted through `GetMenuDefaultItem` and was not looked at; the ignored `a_memory_rule_pauses_the_wallpaper` plays a GIF on the desktop and is a maintainer run; the Linux and macOS arms were not built here.

## Self-Check: PASSED

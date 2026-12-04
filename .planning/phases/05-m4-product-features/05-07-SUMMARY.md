---
phase: 05-m4-product-features
plan: 07
subsystem: ui
tags: [tray, customize, muda, tray-icon, rtl, tray-02, ui-06]

requires:
  - phase: 05-m4-product-features
    provides: "05-06 tray menu built from TrayState, Tray::apply with one item per action, the service's own locale set"
provides:
  - "tray_menu: Customize Wallpaper as a direct item (one theme) or a 'Monitor {n}: {title}' submenu (several), customize_target, TrayCommand::Customize, RunningWallpaper { monitor_id, slot, number, theme, title, customizable }"
  - "Platform: TrayAction::Customize(u32), TrayEntry::Submenu, Tray::set_rtl (WS_EX_LAYOUTRTL on the tray window)"
  - "IPC: PortalEvent::OpenEditor { monitor_id } (appended; PORTAL_PROTOCOL_VERSION stays 14)"
  - "Service: PortalRegistry::hold, deliver_held, drop_held (an event for a Portal that is starting is sent after its Welcome); i18n::direction; placement::ordered_monitors; key Launcher.CustomizeMonitor"
  - "Log lines: tray customize monitor_id=..., tray direction rtl=..."
affects: [05-14, 05-17, 05-18]

actuals:
  tokens: 40000
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 5c24d52569298bd9143c13901e2f59619b7240c3
plan_head_after: 9af901c386f112e5681e25652d0aa3c4eb4494e2

tech-stack:
  added: []
  patterns:
    - "A tray entry can be a submenu; the platform fills the n-th submenu from a list it keeps, clears it before each refill, and answers for the items of the submenus the menu holds (wired)"
    - "An event for a Portal that was started for it is held by the registry and sent right after the Welcome, dropped when older than the spawn window"

key-files:
  created: []
  modified:
    - apps/sucrose/src/tray_menu.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/portal_link.rs
    - apps/sucrose/src/placement.rs
    - apps/sucrose/src/i18n.rs
    - apps/sucrose/locales/service.en.yml
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows/tray.rs
    - crates/sucrose-platform/src/unsupported.rs
    - docs/FEATURES.md
    - docs/GPUI.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "One theme means one distinct theme folder: two monitors with the same theme (Duplicate, or Per display with one theme) get the direct item, several different themes get the submenu with one entry per monitor"
  - "The submenu's number is the number the monitor shows (placement::display_number: the trailing number of the device name, else the position from the left), the same as Display Preferences and the editor's live badge, not the bare position among the running wallpapers"
  - "Customizable comes from Job.properties_kind of the monitor's theme, so the menu state reads no file after an event (D-012)"

patterns-established:
  - "OpenEditor carries only the monitor's device name, in Span the primary connected monitor's instead of the span surface's id (post-execution review, CO-1); the Portal looks the theme up in its own runtime view (T-05-14)"

requirements-completed: []

coverage:
  - id: D1
    description: "Customize Wallpaper in the tray menu: absent without a customizable running theme, a direct item for one theme, a monitor submenu for several (title cut at 32 characters, disabled entry for a theme without properties), disabled with (Paused) under a pausing rule"
    requirement: TRAY-02
    verification:
      - kind: unit
        ref: "cargo test -p sucrose tray_menu (customize_* and the title, pause, structure and language tests); a_running_wallpaper_carries_what_customize_needs_from_the_job_of_its_theme in service.rs"
        status: pass
      - kind: other
        ref: "scratch run target/tray-b (tone-video, AppVisible on): last 'tray menu built' line has items=[Open, CloseWallpapers, ReloadWallpapers, Customize(0), Settings, ReportIssue, Exit]"
        status: pass
    human_judgment: false
  - id: D2
    description: "The platform menu draws a submenu, keeps the commands of its items through relabels and refills, and answers only for what the menu holds"
    requirement: TRAY-02
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform (a_submenu_holds_one_item_per_entry_and_its_items_are_answered_for, a_new_text_or_flag_changes_the_submenu_and_its_items_in_place, a_submenu_turns_into_a_direct_item_and_back_without_leaving_a_row_behind, a_submenu_inside_a_submenu_is_refused, the same_structure submenu tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "PortalEvent::OpenEditor reaches the Portal, which opens the editor for the monitor's theme or shows the no-settings toast; a Portal that has to be started gets the event right after its Welcome"
    requirement: TRAY-02
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-ipc (portal_event_variants_keep_their_wire_index), cargo test -p sucrose portal_link (an_event_held_for_a_starting_portal_is_sent_right_after_its_welcome, an_event_held_for_a_portal_that_never_started_is_not_sent_to_a_later_one), cargo test -p sucrose-portal (the_tray_names_a_monitor_and_the_portal_finds_its_theme_from_its_own_view); added by the post-execution review: cargo test -p sucrose-portal app::tests (the a_tray_customize_* tests run the Portal's handling of the event, also when it arrives with the Welcome; a_span_theme_is_found_through_a_connected_monitor_and_not_through_the_span_surface), cargo test -p sucrose tray_customize (the service's send-or-hold decision and the monitor it names in Span)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The tray window carries WS_EX_LAYOUTRTL for Arabic and Hebrew; the service logs the direction at start and after a language change"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "with_layout_rtl test (the style bit), i18n direction test (only ar and he are RTL)"
        status: pass
      - kind: other
        ref: "scratch run target/tray-c, Culture AR: 'tray direction rtl=true' after 'tray menu built locale=ar'"
        status: pass
    human_judgment: false
  - id: D5
    description: "Choosing Customize in the real native menu starts the Portal if needed and opens the editor; the native menu opens mirrored in Arabic and Hebrew"
    requirement: TRAY-02
    verification: []
    human_judgment: true
    rationale: "No input is synthesized on the maintainer's desktop and the menu opens on a right click, so no item was clicked and no menu was opened. Tested instead: the routing, the service's hold-or-send decision (customize_from_tray, added by the post-execution review), the held-event delivery, and the Portal's handling of the event, also when it arrives with the Welcome (gpui tests of app.rs, added by the review). The mirroring is assumption A4. 05-18 as planned holds this: T2 judges the mirroring of the Arabic menu only, and T1 (recorded, marks no requirement) chooses one row of the submenu while the Portal is open. The direct item, the Hebrew menu and a Customize chosen while the Portal is closed are in no step of 05-18; the orchestrator of the review carries the last one to the checkpoint"

duration: 19 min
completed: 2026-12-04
status: complete
---

# Phase 05 Plan 07: Tray Customize for one or several monitors and the RTL tray menu Summary

**Customize Wallpaper joins the tray as a direct item for one theme or a "Monitor {n}: {title}" submenu for several, opens the properties editor through a new PortalEvent::OpenEditor (starting the Portal and sending the event after its Welcome when needed), and the tray window is marked WS_EX_LAYOUTRTL for Arabic and Hebrew**

## Performance

- **Duration:** 19 min
- **Started:** 2026-12-04T00:44:00Z
- **Completed:** 2026-12-04T01:03:00Z
- **Tasks:** 2 (task 1 is the tracer)
- **Files modified:** 13

## Accomplishments

- The menu rule of UI-SPEC row 6 / D-33 as a pure function of the tray state, with 11 new unit tests, and a service test on a fleet that the running wallpapers carry slot, number, theme, title and the properties flag from the jobs.
- The platform tray draws submenus (muda `Submenu`) and keeps the "an action keeps its item" rule for them.
- `PortalEvent::OpenEditor { monitor_id }` appended (wire index 23 after Adapters); the Portal resolves the theme itself.
- `Tray::set_rtl` and `i18n::direction`; FEATURES row and GPUI limit 4 updated.

## Task Commits

1. **Task 1: Customize from the tray opens the editor** - `b02d9d02` (feat)
2. **Task 2: RTL tray and the Round A tray written down** - `9af901c3` (docs)

The code of task 2 (Tray::set_rtl, i18n::direction, the "tray direction" log) is in the first commit, because it shares tray.rs, service.rs, i18n.rs and unsupported.rs with task 1 and the commits are not split by hunk; the second commit holds the docs.

## What ran and what was only read

Ran, all passing: `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` (Windows target only); `cargo test -p sucrose --bin sucrose` (758 passed, 2 ignored); `cargo test -p sucrose-platform` (210 unit tests passed); `cargo test -p sucrose-ipc`; `cargo test -p sucrose-portal` (509 passed); `cargo test -p xtask` (179 passed); `cargo test -p sucrose --test foundation` (5 passed). The tracer's scratch run (the plan's verify with the `--set` keys below) passed: `wallpaper placed ... theme="tone-video"` and the last `tray menu built` line holds `Customize(0)`; a second run with Culture AR logged `tray direction rtl=true`. No Rust Sucrose process was left running (checked with tasklist).
Not run: the Linux and macOS builds (only the Windows toolchain exists here; the new code outside `os_windows` is platform-neutral and `Tray::set_rtl` has a stub in unsupported.rs, but that was not compiled); any click on a menu item; opening the native menu in Arabic or Hebrew (05-18 T2 opens the Arabic one; the Hebrew one is in no step); the editor opening from a real tray click (05-18 T1 chooses one submenu row with the Portal open; see Next Phase Readiness for what no step holds).

## Files Created/Modified

See the front matter; no file was created.

## Decisions Made

See key-decisions. The two that differ from a literal reading of the plan are under Deviations.

## Deviations from Plan

**1. [Rule 3 - Blocking] The tracer's verify run needs the tray switched on**
- **Found during:** Task 1 (verify)
- **Issue:** `synth-library` writes `General.AppVisible=false` into the scratch settings, so the service starts no tray (`module off name="tray"`) and the plan's command finds no `tray menu built` line.
- **Fix:** the scratch library is made with `--set 'General.AppVisible=true' --set 'General.Culture="EN"'` (and `"AR"` for the direction run); nothing in the repository changed for it.
- **Committed in:** no commit (verification only)

**2. [Rule 1 - Consistency] The submenu number is the number the monitor shows, not its bare position**
- **Found during:** Task 1
- **Issue:** the plan says `number` is the monitor's 1-based position; the Portal's Display Preferences and the editor's live badge show `placement::display_number` (the trailing number of the device name, so DISPLAY9 is 9). A tray that said "Monitor 2" for the monitor the Portal calls 9 would mislead.
- **Fix:** `RunningWallpaper.number` is `display_number(device name, position from the left)`; for DISPLAY1 it is 1 as the plan has it. The shared ordering is `placement::ordered_monitors` (display_views uses it too).
- **Committed in:** b02d9d02

**3. [Interpretation] "One theme" is one distinct theme folder**
- Two monitors playing the same theme (Duplicate) get the direct item rather than a submenu of two equal entries; several different themes get the submenu with one entry for every monitor that runs a theme. Pinned by tests.

**Total deviations:** 3 (1 blocking verify setup, 1 consistency, 1 interpretation). **Impact:** none on scope.

## Issues Encountered

- A Customize chosen while the Portal is starting is held in `PortalRegistry` (the plan's "offer the event" cannot reach a Portal that has not registered, because `send` only addresses the registered one); the held event is dropped after the 10 s spawn window so a Portal that opens much later does not act on an old click.
- As executed, the editor opened without keyboard focus when the Portal window was not active (`open_editor` took focus only from an active Portal window, as for a card click), so a tray choice, made while the tray's own window is the active one, never brought it forward. The post-execution review changed that (CO-4): a tray choice activates the editor, and the card and Display Preferences keep the old rule. That it comes to the front on the desktop is for the 05-18 checkpoint to show.
- Titles with `&` are doubled for the menu (muda's mnemonic escape) and control characters become spaces.

## Known Stubs

None. The service text `Launcher.CustomizeMonitor` reads in English in every language until the translations of 05-14 (like `Launcher.WallCloseAll`).

## Threat Flags

None beyond T-05-14: the event carries a monitor device name from the service's own state and the Portal resolves the theme from its own view; an unknown monitor shows a toast. As executed two things were not so, both fixed by the post-execution review: in Span the event carried the id of the span surface, which is no monitor of the Portal (CO-1), and the toast for an unknown monitor ended a Portal that got the event with its Welcome (CO-2).

## Names later plans rely on

No name was renamed or moved. Added: `TrayAction::Customize(u32)`, `TrayEntry::Submenu { text, enabled, items }`, `TrayCommand::Customize(Option<String>)`, `tray_menu::customize_target`, `RunningWallpaper` now has `slot`, `number`, `theme`, `title`, `customizable` besides `monitor_id` (05-06's constructor sites in tests were updated), `Tray::set_rtl`, `PortalEvent::OpenEditor`, `PortalRegistry::{hold, deliver_held, drop_held}`, `i18n::direction`, `placement::ordered_monitors`. `tray_menu::actions` now lists the items of a submenu at the submenu's place. `TrayMemo::invalidate` needed no new call: the Customize state reads only the jobs the service holds. Changed by the post-execution review: `editor::open_editor(folder, title, link, raise, portal, cx)` and `PortalApp::open_editor(folder, raise, window, cx)` take `raise` (true only for a choice made outside the Portal, the tray). Added by it: `library::ScanFinished` (emitted by `LibraryView` when a scan ends, read or not), `LibraryView::scanned`, `PortalApp::on_tray_customize`, and in service.rs `editor_monitor` and `customize_from_tray`.

## Post-execution review

The review of this plan found eight things to fix. Each is one commit after the plan's own; the two about limit 4 of docs/GPUI.md are in one commit, because they are about the same paragraph.

- **CO-2: OpenEditor that arrives with the Welcome is handled inside PortalApp::new, before the Root exists: the no-theme branch panics (ROOT_MISSING) and the Portal dies at start** (`af2c6296`). The OpenEditor arm runs through `cx.defer_in`, so no part of it runs inside the constructor: a tray Customize that arrives with the Welcome for a monitor without a theme gives the "no settings" toast instead of ending the Portal, and one for a monitor with a theme opens the editor. The adjacent case was real too and is closed in the same commit: an engine report (`PortalEvent::Engines`) that arrives with the Welcome raised its fallback toast before the Root existed and panicked the same way (a test at the plan's HEAD showed both panics), so that toast is deferred as well.
- **CO-3: On a cold start from the tray the editor shows the theme's folder name instead of its title** (`5451996f`). A tray Customize that arrives before the first library scan has ended is kept (`PortalApp.pending_editor`) and the editor opens when the scan ends (`library::ScanFinished`), headed by the theme's title; a library that cannot be read ends its scan too, and the editor then opens with the folder name.
- **CO-4: With the Portal already running, a tray Customize never activates the editor; an editor that is already open is not brought to the front or restored** (`3dd0b34d`). `editor::open_editor` and `PortalApp::open_editor` take `raise`: a tray choice activates the editor, a new one and one that is already open, whichever window is active, also when the choice waited for the library scan; a card's Customize, Display Preferences and the measurement switch pass `false` and keep the rule that the editor takes the keyboard only from an active Portal window.
- **RP-3: The legacy rule "Customize is disabled while Property runs" is dropped without a record, and from the tray an open editor is not brought forward although FEATURES says it is** (`492631b7`). The tray row of docs/FEATURES.md records as changed behavior that Customize stays enabled while the editor is open (the legacy tray disabled it) and that a tray choice brings the editor forward; the properties editor row of FEATURES and docs/ARCHITECTURE.md name the tray among the editor's entry points.
- **CO-1: Tray Customize never opens the editor in Span mode: the service sends the pseudo monitor id "span:all", which the Portal cannot resolve** (`def25dd6`). The service resolves the id before it crosses to the Portal (`editor_monitor`): for the span surface it names the primary connected monitor, else the one with the lowest device name, on which the Portal shows the span theme; with no monitor connected the id is kept and the Portal answers with its toast; Close and Reload keep `SPAN_TARGET`.
- **RP-4: docs/GPUI.md limit 4 states as fact that the backwards-text limit does not apply to the tray menu; nobody has looked at an Arabic or Hebrew tray menu** (`8beba18d`). Limit 4 says that the item text is drawn by Windows (muda adds plain string items and does not owner-draw them) and is expected in reading order, marked as read in the sources of muda and tray-icon and not seen, and that the question is put to the maintainer at the 05-18 checkpoint.
- **RP-5: docs/GPUI.md limit 4 names the wrong crate and flags for the call that opens the tray menu** (`8beba18d`). Limit 4 names the call that opens the menu: `show_tray_menu` of tray-icon 0.26.1 (`src/platform_impl/windows/mod.rs`), `TrackPopupMenu` with `TPM_BOTTOMALIGN | TPM_LEFTALIGN` from the procedure of the tray icon's own window; a menu that stays left-aligned is a limitation of that call, and muda's `show_context_menu` is not used by Sucrose.
- **MH-4: Truth 2 has no proof and none is planned: the SUMMARY points at a 05-18 step that does not check it** (`ee928a6d`). The service's part of the Customize arm is the function `customize_from_tray` with three service tests (an open Portal gets the event at once, without one the event is held and one start is asked for, a Portal that never came is started again), the Portal's part is run by the gpui tests of CO-2, CO-3 and CO-4, and the D5 rationale, "What ran and what was only read" and "Next Phase Readiness" of this summary now say what 05-18 really holds.

Other statements of this summary corrected in place with it: the D3 proof names the tests the review added, the focus note under "Issues Encountered", the device name under "Threat Flags" and in patterns-established (it was the span surface's id in Span until CO-1), the names under "Names later plans rely on", and the four files only the review touched in key-files.

Established by code and unit test only: that the editor comes to the front on a tray choice (CO-4, RP-3). The tests run on GPUI's test platform, which records which window was activated; the Windows calls behind the activation (the pinned gpui-pre-windows restores a minimized window and asks for the foreground) were not run, no tray item was clicked and nothing was captured. No foreground grant from the service to the Portal was added (the review names `sucrose_platform::allow_set_foreground` before the event is sent as an optional hardening): the activation relies on what GPUI's own `activate` does, as the tray's Settings choice for an open Portal (`PortalEvent::Focus`) already does. The maintainer sees it at the 05-18 checkpoint.

For the 05-18 checkpoint, carried there by the orchestrator of the review (this plan does not edit 05-18-PLAN.md): Customize Wallpaper from the tray with the Portal closed (expect the Portal and the editor headed by the theme's title, on a theme whose folder name differs from its title); whether the editor comes to the front on a tray choice while another window is active and when it was minimized; with T2, whether the Arabic text of the tray menu reads in order (docs/GPUI.md limit 4). Not asked anywhere and still open: the Hebrew menu, the direct item, and Customize in Span on the desktop (CO-1 is proven by tests on a fleet and on the Portal's lookup, not by a run).

What ran after the fixes, all passing: `cargo fmt --all` (no file changed); `cargo clippy --workspace --all-targets -- -D warnings` (Windows target only); `cargo test -p sucrose` (762 unit tests passed and 2 ignored; the integration suites: engines 3 passed and 26 ignored, foundation 5 passed, manifest 1 passed, portal 41 passed and 40 ignored); `cargo test -p sucrose-portal` (519 passed); `cargo test -p sucrose-platform` (210 unit tests passed and 2 ignored; the integration suites: autostart 18 passed and 3 ignored, display 1 ignored, dpi 1 passed, layout 15 passed, trust 4 passed); `cargo test -p sucrose-ipc` (87 unit tests passed; its two integration suites passed, 1 and 9 tests). Run against the code before each fix, the new gpui tests failed as the findings say: the Customize for an unknown monitor and the engine report that arrive with the Welcome panicked (CO-2), the editor of a Customize that arrives with the Welcome or right after a late one was headed by the folder name (CO-3), and no window was active after a tray Customize with an inactive Portal window (CO-4). Not run: the Linux and macOS builds; the apps themselves (no Sucrose process was started outside the test suites, and none was left running).

## Next Phase Readiness

- What 05-18 holds for this plan, as planned: T2 asks only whether the tray menu is mirrored and right-aligned in Arabic (no click, no Hebrew); T1, which is recorded and marks no requirement, chooses one row of the Customize submenu while the Portal is open (the editor may still be open from L1). The direct item (one theme), the Hebrew menu and a Customize chosen while the Portal is closed are judged in no step. This summary first said that T2 judges both languages and a click on the direct item and on the submenu; that was wrong (post-execution review, MH-4).
- For the checkpoint, carried there by the orchestrator of the review (05-18-PLAN.md is not edited by this plan): with the Portal closed, choose Customize Wallpaper from the tray and expect the Portal and the editor, headed by the theme's title, on a theme whose folder name differs from its title; whether the editor comes to the front on a tray choice while another window is active; and, with T2, whether the Arabic text of the menu reads in order (docs/GPUI.md limit 4). The results go into docs/FEATURES.md and docs/GPUI.md.
- TRAY-02 stays partial (Round E completes it); UI-06 completes in 05-18.

## Self-Check: PASSED

Both commits are in HEAD (`b02d9d02`, `9af901c3`); the files named in the front matter exist; LF checked with `git ls-files --eol` for tray.rs, tray_menu.rs, FEATURES.md and GPUI.md.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-04*

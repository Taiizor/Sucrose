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
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows/tray.rs
    - crates/sucrose-platform/src/unsupported.rs
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "One theme means one distinct theme folder: two monitors with the same theme (Duplicate, or Per display with one theme) get the direct item, several different themes get the submenu with one entry per monitor"
  - "The submenu's number is the number the monitor shows (placement::display_number: the trailing number of the device name, else the position from the left), the same as Display Preferences and the editor's live badge, not the bare position among the running wallpapers"
  - "Customizable comes from Job.properties_kind of the monitor's theme, so the menu state reads no file after an event (D-012)"

patterns-established:
  - "OpenEditor carries only the monitor's device name; the Portal looks the theme up in its own runtime view (T-05-14)"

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
        ref: "cargo test -p sucrose-ipc (portal_event_variants_keep_their_wire_index), cargo test -p sucrose portal_link (an_event_held_for_a_starting_portal_is_sent_right_after_its_welcome, an_event_held_for_a_portal_that_never_started_is_not_sent_to_a_later_one), cargo test -p sucrose-portal (the_tray_names_a_monitor_and_the_portal_finds_its_theme_from_its_own_view)"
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
- The editor opens without keyboard focus when the Portal window is not active (`open_editor` takes focus only from an active Portal window, as for a card click); whether the editor comes to the front after a tray click while the Portal is in the background is for the 05-18 checkpoint to judge.
- Titles with `&` are doubled for the menu (muda's mnemonic escape) and control characters become spaces.

## Known Stubs

None. The service text `Launcher.CustomizeMonitor` reads in English in every language until the translations of 05-14 (like `Launcher.WallCloseAll`).

## Threat Flags

None beyond T-05-14: the event carries a monitor device name from the service's own state and the Portal resolves the theme from its own view; an unknown monitor shows a toast.

## Names later plans rely on

No name was renamed or moved. Added: `TrayAction::Customize(u32)`, `TrayEntry::Submenu { text, enabled, items }`, `TrayCommand::Customize(Option<String>)`, `tray_menu::customize_target`, `RunningWallpaper` now has `slot`, `number`, `theme`, `title`, `customizable` besides `monitor_id` (05-06's constructor sites in tests were updated), `Tray::set_rtl`, `PortalEvent::OpenEditor`, `PortalRegistry::{hold, deliver_held, drop_held}`, `i18n::direction`, `placement::ordered_monitors`. `tray_menu::actions` now lists the items of a submenu at the submenu's place. `TrayMemo::invalidate` needed no new call: the Customize state reads only the jobs the service holds.

## Post-execution review

Not yet reviewed.

## Next Phase Readiness

- What 05-18 holds for this plan, as planned: T2 asks only whether the tray menu is mirrored and right-aligned in Arabic (no click, no Hebrew); T1, which is recorded and marks no requirement, chooses one row of the Customize submenu while the Portal is open (the editor may still be open from L1). The direct item (one theme), the Hebrew menu and a Customize chosen while the Portal is closed are judged in no step. This summary first said that T2 judges both languages and a click on the direct item and on the submenu; that was wrong (post-execution review, MH-4).
- For the checkpoint, carried there by the orchestrator of the review (05-18-PLAN.md is not edited by this plan): with the Portal closed, choose Customize Wallpaper from the tray and expect the Portal and the editor, headed by the theme's title, on a theme whose folder name differs from its title; whether the editor comes to the front on a tray choice while another window is active; and, with T2, whether the Arabic text of the menu reads in order (docs/GPUI.md limit 4). The results go into docs/FEATURES.md and docs/GPUI.md.
- TRAY-02 stays partial (Round E completes it); UI-06 completes in 05-18.

## Self-Check: PASSED

Both commits are in HEAD (`b02d9d02`, `9af901c3`); the files named in the front matter exist; LF checked with `git ls-files --eol` for tray.rs, tray_menu.rs, FEATURES.md and GPUI.md.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-04*

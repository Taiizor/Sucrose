---
phase: 05-m4-product-features
plan: 26
subsystem: store
tags: [store, install, auto-start, queue, card-menu, gpui]

requires:
  - phase: 05-m4-product-features
    provides: "05-25 install path (install_theme, StoreInstallView, the card's install control), 05-23 store page, 05-24 previews"
provides:
  - "StoreInstallView::Started and the service's store auto start through the Use path"
  - "store_ops MAX_INSTALLS = 3, MAX_WAITING_INSTALLS = 100, clean_leftovers, StoreFetch::recycle"
  - "the store card menu (Install Theme), the More button, the incompatible pill, failure toasts by cause"
affects: [05-27, 05-28, 05-29, 05-33]

actuals:
  tokens: 15900
  tasks: 2
  commits: 2
plan_head_before: f18df6f271074080e3cefc29da51a517294c9376
plan_head_after: 7b50521e228d94c0a7934b47e0c10d3cd4e6812a

tech-stack:
  added: []
  patterns:
    - "the service loop folds a store worker answer into the Use path (store_auto_start) before it reaches the Portal"
    - "a card menu through ContextMenuExt::context_menu plus a dropdown on the More button, one builder"

key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/tests/store.rs
    - apps/sucrose-portal/src/store/card.rs
    - apps/sucrose-portal/src/store/mod.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "Auto Start runs handle_use on the service loop (store_auto_start in the Event::Store arm), not on the store worker; a refused or failed Use leaves the answer Done and logs store auto start skipped reason=<outcome>"
  - "The leftover cleanup runs on the worker thread before it starts an install, and only when no other install runs (the flag is decided in the locked step that takes the request), because a running install's staging folders are named like leftovers"
  - "More sits at the end edge; the install control, the warning glyph and the incompatible pill moved 32 px inward (INSTALL_END = 40 px), as UI-SPEC orders them from the end inward"

patterns-established:
  - "A queue bound answers the 101st waiting request with Failed at once and a log line; the install memory of the service stays bounded"

requirements-completed: []

coverage:
  - id: D1
    description: "A finished store install is applied where Use would put it when Engine.StoreStart is on, for every theme type; a refused Use leaves it installed only"
    requirement: STOR-04
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#store_ops_a_finished_install_runs_use_only_with_store_start"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#store_ops_auto_start_is_refused_while_a_rule_pauses_the_wallpaper"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/store.rs#live_store_install_auto_starts_where_use_would"
        status: pass
    human_judgment: false
  - id: D2
    description: "Three installs at a time, 100 waiting at most, a click on a card that installs or waits is ignored"
    requirement: STOR-04
    verification:
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_runs_three_installs_and_queues_the_fourth"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_waiting_installs_are_bounded"
        status: pass
    human_judgment: false
  - id: D3
    description: "Leftovers of interrupted installs are cleared before an install starts, only names that match an install key, and never while another install runs"
    requirement: STOR-04
    verification:
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_cleans_only_leftovers_named_like_an_install"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_leftovers_are_cleared_before_an_install_starts_and_not_while_another_runs"
        status: pass
    human_judgment: false
  - id: D4
    description: "The card menu opens on a right click, the More button, Shift+F10 and the Menu key; Install Theme is disabled while installing, without details and for an incompatible theme; the incompatible pill; the three failure toasts"
    requirement: STOR-04
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/store/mod.rs#store_card_menu_opens_with_shift_f10_and_the_menu_key"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/store/mod.rs#store_incompatible_card_has_the_pill_and_no_install"
        status: pass
    human_judgment: true
    rationale: "The tests prove which controls exist and what they do; how the More circle, the pill and the menu look in the real window is 05-33's visual check, not run here"

duration: 21 min
completed: 2026-12-07
status: complete
---

# Phase 5 Plan 26: Store install behaviour Summary

**A finished store install is applied through the Use path when Auto Start is on, installs run three at a time with interrupted-install leftovers cleared first, failures name their cause, a theme for a newer Sucrose shows the red pill, and the store card has an Install Theme menu (right click, More, Shift+F10, Menu key).**

## Performance

- **Duration:** 21 min
- **Started:** 2026-12-07T18:56:00Z
- **Completed:** 2026-12-07T19:20Z
- **Tasks:** 2
- **Files modified:** 11 (none new)

## Accomplishments

- `StoreInstallView::Started { folder }` is appended under protocol 15 (wire index 3, tested). The service loop's `Event::Store` arm calls `store_auto_start`: for a `Done` with `Engine.StoreStart` on it runs `handle_use` for the new folder (every type, Application included), folds the tray status like the Use arm, and answers Started when the Use was applied, else Done with `store auto start skipped reason=...` logged. The Portal shows the InstalledStarted toast only for Started.
- `store_ops`: `MAX_INSTALLS = 3`, `MAX_WAITING_INSTALLS = 100`, the running list `installing: Vec`, `InstallMark` per card. `clean_leftovers(library, temporary, recycle)` deletes `Temporary/<25 of A-Za-z0-9>` folders and recycles `<library>/<25 of A-Za-z0-9>.tmp` folders; `StoreFetch` gained `recycle` (SystemStore uses `sucrose_platform::move_to_trash`).
- Portal: `failure_toast` (Offline, Download or Integrity or Incompatible, Library each their own text), `Details.incompatible` from the cached `AppVersion`, the red `PackageX` pill with the VersionTip tooltip and no install control, the card menu (`MenuInstall`: Install Theme, Install Theme (Incompatible), disabled states), the More button, per-card focus handles, `store::init` binding the Menu key.
- docs/FEATURES.md Store rows (D-37, D-38, D-39) and the legacy-problems line; docs/GPUI.md card menu pattern.

## Live auto-start (quoted)

`live_store_install_auto_starts_where_use_would` (scratch folder `target/tmp/portal/live_store_install_auto_starts_where_use_would`, own Library, telemetry off, Background Image, both slideshow keys, Stay Awake and the tray off, Per display, first monitor): the smallest Video or Gif theme was `Workshop` / `MT Ebot-1` (293450 bytes, a Gif). Started arrived; the Service log:

- `INFO sucrose::service: theme used kind=Some(Gif) started=1 failed=0`
- `INFO sucrose::service: Hello answered with an Assign slot=0 monitor=\\.\DISPLAY1 rect=[0, 0, 1920, 1080]`

The settings file named the new folder in `Library.Selected` and in the single `Engine.DisplayAssignments` entry. After the service was dropped the renderer process (`renderer spawned pid=...`) was gone within 5 s (`live auto start: renderer 10384 is gone`), and no Rust Sucrose process remained (`tasklist.exe`, count 0). The run before the final one failed on the plan's own proof line, see Deviation 1.

## Edge: the same theme installed again

Installing the same store theme again after it finished makes a second library folder with a new key, as the legacy app did (`store_ops_install_two_themes_get_two_keys` installs one card twice and gets two folders).

## Task Commits

1. **Task 1 (tracer): a finished install becomes the wallpaper where Use would put it** - `7538adba` (feat)
2. **Task 2: three installs at a time, cleanup, failure toasts, incompatible card, card menu, FEATURES** - `7b50521e` (feat)

**Plan metadata:** the docs commit that holds this file.

## What was run and what was only read

- Run: `cargo test -p sucrose store_ops_` (40 passed; the six new queue and cleanup tests also 60 times in a loop on their own binary, 0 failures), `cargo test -p sucrose-ipc` (94 passed in the lib), `cargo test -p sucrose-portal store_` (65 passed; the nine new card tests 60 times in a loop, 0 failures), the live test (1 passed, against the real server), `cargo clippy -p sucrose -p sucrose-portal -p sucrose-ipc --all-targets -- -D warnings` (clean), `cargo fmt --all`, and `cargo xtask ci` (exit 0; 3310 passed, 0 failed, 135 ignored, 83 binaries). `cargo xtask fetch-engines` was run first (libmpv and libVLC copies beside target/debug).
- Only read, not run: the card menu, More circle and red pill in a real Portal window (no capture, no input; 05-33 owns the visual checks), the macOS and Linux builds (no non-Windows cfg added; `sucrose_platform::move_to_trash` is the call the library maintenance already makes on every OS; CI runs those), `cargo deny` (no dependency added). The Menu key name `menu` was read in gpui-pre-windows (`VK_APPS => "menu"`) and the test sends it through GPUI's keystroke path, not a real keyboard.

## Deviations from Plan

**1. [Rule 1 - Plan text predates the code] The live test's "wallpaper placed" proof**
- **Found during:** Task 1
- **Issue:** the plan names a `wallpaper placed` Service log line for the new folder. In Per display the Use path starts the target monitor's renderer through `start_target`, which does not log that line (it is written by the whole-snapshot placement used in Span and Duplicate). The first live run applied the theme but failed on that assertion.
- **Fix:** the test proves the same fact with the `theme used ... started=1 failed=0` line, the `Hello answered with an Assign` line for the target monitor, `Library.Selected` and the single stored `DisplayAssignments` entry naming the folder. Per display (one renderer window) was kept so the desktop change stays one window.
- **Files modified:** apps/sucrose/tests/store.rs
- **Committed in:** 7538adba

**2. [Rule 3 - Blocking] `StoreFetch` gained `recycle`**
- The cleanup needs the recycle bin through the same seam the fake fetchers use, so `StoreFetch::recycle` was added (SystemStore, the two test fakes). Not in the plan's file list beyond store_ops.rs, which holds all three.

**3. [Rule 3 - Blocking] The More button and the Menu key binding belong to this plan**
- The 05-25 SUMMARY expected the More button in 05-28, but this plan's card menu opens from it. It is built here (hover or focus only, `Button` with a dropdown on the same builder) and the install control, the warning glyph and the pill moved 32 px inward. The Menu key needs its own binding (`store::init`, called from main.rs and the view tests); Shift+F10 is gpui-kit's own.

**4. [Rule 1 - Bug] A stray backslash-backtick pair in a test doc comment of store_ops.rs** (left by 05-25) was corrected.

### Other differences

5. The renderer-gone check uses the existing `process_alive` and `wait_until_gone` helpers of the test fixture (`tasklist`) instead of `sysinfo`; the fact checked is the same.
6. The plan's test name `store_install_ring_resumes_on_a_recreated_card` is covered by the existing 05-25 test `store_the_ring_is_found_again_when_the_page_is_built_again`; a waiting install shows the ring at 0 % because the click already put it there.
7. An `Incompatible` failure that arrives from the service uses the same toast as Download and Integrity (`InstallFailedToast`); the card itself prevents the request.
8. The `Check for Updates` item does not exist (Round E).
9. The 101st waiting request ends `Failed(Download)` (the plan names no cause).

**Total deviations:** 4 auto-fixed (1 Rule 1 plan text, 1 Rule 1 comment, 2 Rule 3) plus 5 notes. **Impact:** no scope beyond the plan's slice.

## Issues Encountered

- The first live run failed on the `wallpaper placed` assertion (Deviation 1); nothing else failed. `cargo deny` findings named in the orchestrator notes were not touched.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register. T-05-56 (leftover cleanup): only exact key names; tests prove a real theme folder, a 24- and a 26-character name, another character, another suffix case, files and preview files survive, and that no cleanup runs while another install runs.

## Names later plans rely on

- IPC under protocol 15: `StoreInstallView::Started { folder }`.
- `apps/sucrose/src/store_ops.rs`: `MAX_INSTALLS`, `MAX_WAITING_INSTALLS`, `clean_leftovers(library, temporary, recycle) -> usize`, `StoreFetch::recycle`, `Job::Install { request, shown, clean }`, `State.installing: Vec<StoreCardRef>`.
- `apps/sucrose/src/service.rs`: `store_auto_start`, `store_start_folder`, `store_start_answer`; log `store auto start skipped reason=<outcome>`.
- Portal: `store::init`, `store::card::{MenuInstall, init}`, `StoreCardData.incompatible` and `.focus`, `Details.incompatible`, `failure_toast`, `StoreView.card_focus`, `INSTALL_END` (40 px), debug selectors `store-more-<n>`, `store-menu-install-<n>`, `store-incompatible-<n>`; the menu builder `card_menu` is where 05-29 adds Report Theme. English keys `Portal.StorePage.MenuInstall` and `Portal.StorePage.MenuInstallIncompatible`; `Portal.StoreCard.VersionTip` is now in REQUIRED_KEYS.
- Test: `live_store_install_auto_starts_where_use_would` (ignored).

## Next Phase Readiness

05-27 can post the Download telemetry from the install path (`install_theme` and the thread of `start_install`); 05-29 adds Report Theme to `card_menu`. STOR-04 is not marked Complete here (05-33 marks it).

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

## Self-Check: PASSED

Both commits (`7538adba`, `7b50521e`) and the files named above exist.

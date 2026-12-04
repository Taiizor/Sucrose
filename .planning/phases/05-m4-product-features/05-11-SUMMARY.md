---
phase: 05-m4-product-features
plan: 11
subsystem: platform
tags: [stay-awake, desktop-icons, execution-state, shell, portal, wallpaper-page, desk-08, desk-11, ui-04]

requires:
  - phase: 05-m4-product-features
    provides: "05-10 the Startup select and Capabilities-driven rows on the General page (startup_options, the Not-available sentence of the backdrop), the Portal Rejected and SaveFailed toast path"
provides:
  - "Stay Awake (DESK-11): Engine.StayAwake, a service thread that holds SetThreadExecutionState while at least one wallpaper plays unpaused, and the switch after Stretch Mode on the Wallpaper page"
  - "Hide desktop icons (DESK-08): the live desktop state read through SHGetSetSettings, the toggle through the SHELLDLL_DefView found at toggle time, the checkbox in the Interaction Method footer"
  - "The shared key Portal.WallpaperSettingPage.NotSupported (Not available on {OS}) that the Wallpaper rows and the Scheduler and Priority options use"
affects: [05-12, 05-13, 05-14, 05-15, 05-16, 05-17, 05-18]

actuals:
  tokens: 16400
  tasks: 2
  commits: 2

commits: 2
plan_head_before: 559c00a67da5210591201f939a9ecb107dd91ec6
plan_head_after: 8b4b60c178018ab789696c6f061dac03fff08eab

tech-stack:
  added: []
  patterns:
    - "A per-thread OS request (SetThreadExecutionState) owned by one module thread behind a channel: the thread exists only while the setting is on (D-008), holds only while wanted() is true, and releases on drop"
    - "A shell action decided by pure functions over a recorded ShellSnapshot tree and carried out through an IconShell trait, so the toggle plan is tested with a fake and no test touches the real desktop"
    - "A control drawn only from the state the service reported (the checkbox is not flipped by the click): a failed change needs no revert code, the answer carries the real state"

key-files:
  created:
    - apps/sucrose/src/keep_awake.rs
    - crates/sucrose-platform/src/os_windows/awake.rs
    - crates/sucrose-platform/src/os_windows/desktop_icons.rs
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/surface.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/tests/foundation.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - .planning/phases/05-m4-product-features/05-UI-SPEC.md

key-decisions:
  - "Stay Awake uses the unelevated per-thread execution state only; the legacy elevated powercfg /requestsoverride is not carried over until the 05-18 K1 measurement shows a Rust engine that keeps the display on by itself"
  - "With no wallpaper playing a running service holds nothing even with the setting on (flagged assumption of the plan, test keep_awake_wanted_only_while_a_wallpaper_plays_unpaused)"
  - "The checkbox shows the state the service read and is disabled while that state is unknown (no read, or the OS has no such state), so a click is never sent for a state nobody knows"
  - "NotSupported is one shared key with the same text as the backdrop sentence; the backdrop key stays, so the backdrop row is untouched"

requirements-completed: []

coverage:
  - id: A1
    description: "Stay Awake holds the system and the display while a wallpaper plays and releases when the setting goes off"
    requirement: DESK-11
    verification:
      - kind: unit
        ref: "apps/sucrose/src/keep_awake.rs#keep_awake_follows_the_setting_and_the_wallpapers"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/keep_awake.rs#keep_awake_does_not_exist_while_the_setting_is_off"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/foundation.rs#stay_awake_holds_while_a_wallpaper_plays"
        status: pass
    human_judgment: false
  - id: A2
    description: "The hide toggle sends the command only when the state differs, finds the DefView at toggle time and answers failed with the live state when there is none"
    requirement: DESK-08
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/desktop_icons.rs#desktop_icons_command_sends_only_when_the_state_differs"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#a_change_of_the_desktop_icons_that_fails_answers_the_live_state_and_failed"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/foundation.rs#desktop_icons_state_is_reported_without_a_change"
        status: pass
    human_judgment: true
    rationale: "The toggle itself on the real desktop is the maintainer's step D1 of 05-18; nothing here sent WM_COMMAND to the real DefView"
  - id: A3
    description: "The Portal rows: the Stay Awake switch, the Hide desktop icons checkbox, a failed change shows the real state with the SaveFailed toast, the shared Not available sentence"
    requirement: UI-04
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#desktop_icons_failure_reverts_with_toast"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#startup_options (the two Not-available tests of Scheduler and Priority)"
        status: pass
    human_judgment: true
    rationale: "No window of the Wallpaper page was captured or looked at"

duration: 85min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 11: Stay Awake and Hide desktop icons Summary

**Stay Awake holds the system and the display awake from one service thread while a wallpaper plays, and the Hide desktop icons checkbox reads the live desktop state and toggles it through the SHELLDLL_DefView found at toggle time; both live on the Wallpaper page.**

## Performance

- Duration: about 85 minutes; 2 task commits; 19 files (3 new).
- Tasks: 2 (Task 1 tracer "Stay Awake end to end", Task 2 "Hide desktop icons with the live state").

## Accomplishments

- Platform: `Capabilities::{desktop_icons, keep_awake}` (true on Windows, false elsewhere), `Platform::{desktop_icons_visible, set_desktop_icons_visible, set_thread_awake, system_execution_state}` with unsupported defaults; the Windows code in `awake.rs` and `desktop_icons.rs`. `desktop_icons.rs` holds pure decision functions and an `IconShell` trait; ten tests named `desktop_icons_*`.
- IPC (append-only, protocol version stays 14): `PortalRequest::{GetDesktopIcons, SetDesktopIcons(bool)}`, `PortalEvent::DesktopIcons { visible: Option<bool>, failed }`, `SettingChange::StayAwake(bool)`, `PortalSettings.stay_awake`; the wire indexes are pinned by the existing tests.
- Service: the `keep awake` module (D-008: it starts only while `Engine.StayAwake` is on), the settings write arm, the answers to the two icon requests, and the log lines `keep awake held`, `keep awake released`, `module started name="keep awake"`, `module off name="keep awake"`, `desktop icons set visible=<bool>` and `desktop icons not changed reason=<..>`. A service never toggles on its own: the only caller of `set_desktop_icons_visible` is the `SetDesktopIcons` arm.
- Portal: the Stay Awake switch after Stretch Mode; the Hide desktop icons checkbox after the desktop-focus checkbox with the hint line; the state is asked when the page opens (also when the Portal opens on that page); a failed answer shows the real state and the toast `Portal.Setting.SaveFailed`.
- Where the OS lacks a capability the rows say "Not available on {OS}" through one shared key, also used now by the Scheduler and Priority options.

## Stay Awake execution state (acceptance criterion)

Measured on this Windows machine with the real service on a scratch data folder (`cargo test -p sucrose --test foundation stay_awake -- --ignored --nocapture`, tone-video fixture, libmpv, `Engine.StayAwake: true`), read through `CallNtPowerInformation(SystemExecutionState)`:

| Setting | Wallpaper | System execution state |
|---|---|---|
| on | video playing | `0x3` (system required and display required) |
| off (after `Change(StayAwake(false))`) | video still playing | `0x0` |

The test asserts the on value; it prints the off value without asserting it, because another program on a machine can hold the same bits. The service log held `module started name="keep awake"` before the theme was used, no `keep awake held` before it, then `keep awake held`, and after the change `module off name="keep awake"` and `keep awake released`.

## Task Commits

1. Task 1 (tracer): `8ab4e710` feat(05-11): Stay Awake holds the system awake while a wallpaper plays
2. Task 2: `8b4b60c1` feat(05-11): Hide desktop icons shows the live state and toggles it

## Decisions Made

See key-decisions. The legacy elevated `powercfg /requestsoverride` (WebView2 and CefSharp processes when Stay Awake is off) is recorded in docs/FEATURES.md as not carried over, with the measurement that would have to show a need (05-18 K1, optional).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A hunk in surface.rs, outside the plan's file list**
- **Found during:** Task 2
- **Issue:** The window-tree classification (`ShellSnapshot`, `classify`) that finds the DefView lives in `os_windows/surface.rs`; the toggle has to look the DefView up at toggle time.
- **Fix:** `pub(super) struct IconWindows` with `capture()` and `defview(site)`, built on the existing snapshot code, and the import of `desktop_icons::DefViewSite`. No existing function changed.
- **Files modified:** crates/sucrose-platform/src/os_windows/surface.rs
- **Commit:** 8b4b60c1

**2. [Rule 3 - Blocking] Files outside the plan's list for the shared key and the event routing**
- **Found during:** Tasks 1 and 2
- **Issue:** The orchestrator's note asked for Scheduler and Priority to use the new "Not available on {OS}" key; the Portal needs the `DesktopIcons` event routed; the new module needs its `mod` line.
- **Fix:** `general.rs` (`startup_options` uses `not_supported_text`, `os_display` is `pub(super)`), `row.rs` (`not_supported_text`), `app.rs` (event arm, and `on_opened` of the Wallpaper page after a Welcome when the Portal was opened on that page), `main.rs` (`mod keep_awake`), 05-UI-SPEC.md (two sentences said the shared key would come with 05-11). The backdrop key and its tests are unchanged; the Not-available texts of Scheduler and Priority read the same as before.
- **Commit:** 8ab4e710, 8b4b60c1

**3. [Rule 1 - Bug] Three test-code errors found by the compiler**
- **Found during:** Task 1
- **Issue:** a closure mutating a captured counter in an `Fn` (E0594), the deprecated `fetch_update`, and an `unsafe impl Sync` in a service test fake (unsafe is not allowed there).
- **Fix:** `AtomicUsize::try_update`; `Mutex` fields in the fake.
- **Commit:** 8ab4e710, 8b4b60c1

### Planned-order note

Both tasks changed the same files, so the two commits were cut at the hunk level: Task 1 holds the Stay Awake code and the shared pieces, Task 2 the rest. The index of the Task 1 commit was exported to a scratch folder and checked with `cargo check` on sucrose-platform, sucrose-ipc, sucrose and sucrose-portal with all targets (clean, no warning), so that commit builds on its own. The scratch folder was removed. The full verification below ran on the final tree only.

The Stay Awake foundation test is `#[ignore]` (it plays a video on the desktop), like the other desktop tests of the suite; it was run once, by me, on a scratch folder.

## Issues Encountered

- A first attempt at the hunk split inserted two blocks four lines too low (the new-file line numbers of the filtered hunks were wrong); the `cargo check` of the exported index caught it before any commit. The numbers are now recomputed from the lines that are kept.

## Verification (what ran, what was only read)

Ran (Windows toolchain, logs under `target/vlog/11-*.log`): `cargo test -p sucrose-platform desktop_icons` (10) and `awake` (2); `cargo test -p sucrose-ipc`; `cargo test -p sucrose settings_host` (47) and `keep_awake` (7); the four service desktop-icon tests; `cargo test -p sucrose-portal` (549, including `desktop_icons_failure_reverts_with_toast`, the `wallpaper_group_*` tests and the i18n tests); `cargo test -p sucrose --test foundation` (6 passed, the Stay Awake test ignored) and the Stay Awake test with `--ignored` (passed, the table above); `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo xtask ci`: exit 0, 3004 passed, 0 failed, 126 ignored, 77 suites. `git ls-files --eol` shows i/lf w/lf for the three new files and FEATURES.md.

Not run: no Linux or macOS build (the new code outside `os_windows` is cfg-free, the Windows items are under `os_windows`); the real toggle of the desktop icons (05-18 step D1); no `powercfg` (K1 stays optional); no window of the Wallpaper page was captured or looked at; the ignored desktop tests of other plans were not run. FEATURES says that mpv keeps stop-screensaver=no because the service holds the request: that is read from the design, not measured.

Machine safety: no `WM_COMMAND 0x7402` and no call of `set_desktop_icons_visible` was made against the real desktop (the toggle tests use a fake shell, the foundation test never sends `SetDesktopIcons` and asserts that the log holds neither `desktop icons set` nor `desktop icons not changed`); the live read was allowed and the state it returned was the same before and after. Nothing was captured, clicked or typed; no power setting, UAC, sleep or HKLM write. `taskkill` found no `sucrose.exe` or `sucrose-portal.exe` left after the run.

## Names later plans rely on

- New: `Capabilities::{desktop_icons, keep_awake}`; `Platform::{desktop_icons_visible, set_desktop_icons_visible, set_thread_awake, system_execution_state}`; `os_windows::awake::{set_thread_awake, system_execution_state}`; `os_windows::desktop_icons::{visible, set_visible}`; `surface::IconWindows`; `PortalRequest::{GetDesktopIcons, SetDesktopIcons(bool)}`; `PortalEvent::DesktopIcons { visible: Option<bool>, failed: bool }`; `SettingChange::StayAwake(bool)`; `PortalSettings.stay_awake`; settings key `Engine.StayAwake`; `keep_awake::{KeepAwake, MODULE, wanted, follow}`; `service::{refresh_keep_awake, desktop_icons_answer}`; `wallpaper::DesktopIcons` and `WallpaperPage::on_desktop_icons`; `row::not_supported_text`; keys `Portal.WallpaperSettingPage.NotSupported` and `Portal.WallpaperSettingPage.DesktopIcons.Hint` (`sucrose.en.yml` and `REQUIRED_KEYS`); foundation tests `stay_awake_holds_while_a_wallpaper_plays` and `desktop_icons_state_is_reported_without_a_change`.
- Changed: `general::os_display` is `pub(super)`; `startup_options(scheduler_startup, priority_startup)` keeps its signature and now reads the shared key; `WallpaperPage::new` reads `sucrose_platform::current().capabilities()` itself (signature unchanged); the Wallpaper page's `on_opened` also sends `GetDesktopIcons`, and the app calls it after a Welcome when the Portal opened on that page.
- Kept: `Flag::ALL` (the Stay Awake row is its own row, not a Flag), `PORTAL_PROTOCOL_VERSION` 14, the backdrop key `WindowBackdrop.Unavailable`.
- Removed: none.

## Threat Flags

| Flag | File | Description |
|------|------|-------------|
| threat_flag: shell-message | crates/sucrose-platform/src/os_windows/desktop_icons.rs | Sends `WM_COMMAND 0x7402` to a window of another process (the shell's DefView) found by class name at call time; it sends it only on a Portal request, only when the state differs, and never at service start. Not in the plan's threat model; the plan names the toggle as the maintainer's check in 05-18 D1. |

## Known Stubs

None. macOS and Linux report `keep_awake` and `desktop_icons` as false on purpose (Phases 6 and 7), and the rows say so.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 05-18 marks DESK-08 and DESK-11 (this plan marks none: `requirements-completed` is empty). What it holds for this plan: step D1 (the real toggle of the icons on the maintainer's desktop, with the checkbox showing the live state when the page opens, hide, show and hide again from outside Sucrose), and the optional K1 powercfg measurement that decides whether any override is ever offered.
- The Round E uninstaller must show the desktop icons again (D-10 list); FEATURES records it.
- UI-04 is partial in Round A and completes in Round E.

## Post-execution review

None yet: the orchestrator's reviewers have not run on this plan. My own look at the diff before the commits found and fixed the hunk-split offsets (Issues Encountered) and aligned two docs sentences that the shared key made false (UI-SPEC lines 271 and 272).

## Self-Check: PASSED

- awake.rs, keep_awake.rs, desktop_icons.rs exist; commits `8ab4e710` and `8b4b60c1` are in HEAD; the workspace gate above passed.

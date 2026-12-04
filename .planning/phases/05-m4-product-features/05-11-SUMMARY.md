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
  - "The shared key Portal.WallpaperSettingPage.NotSupported (Not available on {OS}. with the final period since the post-execution review) that the Wallpaper rows and the Scheduler and Priority options use"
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
  - "Stay Awake uses the unelevated per-thread execution state only; the legacy elevated powercfg /requestsoverride is not carried over unless a measurement shows that the Rust CEF or WebView2 engines keep the display on by themselves while Stay Awake is off (05-RESEARCH A10). No Round A plan schedules that measurement: 05-18 K1 is the proof of DESK-11 on libmpv, not it (corrected by the post-execution review, RP-2)"
  - "With no wallpaper playing a running service holds nothing even with the setting on (flagged assumption of the plan, test keep_awake_wanted_only_while_a_wallpaper_plays_unpaused)"
  - "The checkbox shows the state the service read and is disabled while that state is unknown (no read, or the OS has no such state), so a click is never sent for a state nobody knows"
  - "NotSupported is one shared key with the UI-SPEC copy, Not available on {OS}. with its final period (corrected by the post-execution review, CO-7: the executor had taken the backdrop text without the period); the backdrop key stays with its Phase 3 text, so the backdrop row is untouched"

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
      - kind: unit
        ref: "apps/sucrose/src/service.rs#stay_awake_holds_for_the_wallpaper_a_rule_of_one_monitor_leaves_playing"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#stay_awake_starts_no_module_where_the_os_cannot_keep_the_system_awake"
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
        ref: "apps/sucrose-portal/src/app.rs#a_failed_change_of_the_desktop_icons_shows_the_live_state_and_one_save_failed_toast"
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
- Service: the `keep awake` module (D-008: it starts only while `Engine.StayAwake` is on and, since the post-execution review, only where `Capabilities.keep_awake` is true), the settings write arm, the answers to the two icon requests, and the log lines `keep awake held`, `keep awake released`, `module started name="keep awake"`, `module off name="keep awake"`, `desktop icons set visible=<bool>` and `desktop icons not changed reason=<..>`. A service never toggles on its own: the only caller of `set_desktop_icons_visible` is the `SetDesktopIcons` arm.
- Portal: the Stay Awake switch after Stretch Mode; the Hide desktop icons checkbox after the desktop-focus checkbox with the hint line; the state is asked when the page opens (also when the Portal opens on that page); a failed answer shows the real state and the toast `Portal.Setting.SaveFailed`.
- Where the OS lacks a capability the rows say "Not available on {OS}." through one shared key (with the final period since the post-execution review), as a muted line under the row; the Scheduler and Priority options use the same key as the tooltip of the turned-off option.

## Stay Awake execution state (acceptance criterion)

Measured on this Windows machine with the real service on a scratch data folder (`cargo test -p sucrose --test foundation stay_awake -- --ignored --nocapture`, tone-video fixture, libmpv, `Engine.StayAwake: true`), read through `CallNtPowerInformation(SystemExecutionState)`:

| Setting | Wallpaper | System execution state |
|---|---|---|
| on | video playing | `0x3` (system required and display required) |
| off (after `Change(StayAwake(false))`) | video still playing | `0x0` |

As executed, the test asserted the on value and only printed the off value, and the service log held `module started name="keep awake"` before the theme was used, no `keep awake held` before it, then `keep awake held`, and after the change `module off name="keep awake"` and `keep awake released`.

Since the post-execution review (CO-4) the state is the sum of every program's request and the test treats it so: it reads a baseline after `module started name="keep awake"` and before the theme is used, fails when another program already holds the system or the display awake (it could not tell that request from the service's), asserts both bits while the wallpaper plays, and asserts that both are clear again after `keep awake released`. The run of the review (2026-12-04, this test alone with `--ignored --exact`, the same fixture and engine) printed three states and passed with no `skipped` line:

| Setting | Wallpaper | System execution state |
|---|---|---|
| on | nothing playing yet (the baseline) | `0x0` |
| on | video playing | `0x3` |
| off | video still playing | `0x0` |

The service log of that run held both state lines: `keep awake held` about 2.6 s after `module started name="keep awake"` (the first frame of the video), and `keep awake released` 40 ms after it (the change of the setting), followed by `module off name="keep awake"`.

## Task Commits

1. Task 1 (tracer): `8ab4e710` feat(05-11): Stay Awake holds the system awake while a wallpaper plays
2. Task 2: `8b4b60c1` feat(05-11): Hide desktop icons shows the live state and toggles it

## Decisions Made

See key-decisions. The legacy elevated `powercfg /requestsoverride` (WebView2 and CefSharp processes when Stay Awake is off) is recorded in docs/FEATURES.md as not carried over, with the measurement that would have to show a need: the Rust CEF or WebView2 engines keeping the display on by themselves while a page plays a video and Stay Awake is off (05-RESEARCH A10, read with `powercfg /requests` from an administrator terminal). As executed this line named "05-18 K1, optional" as that measurement, which is wrong twice (post-execution review, RP-2): K1 is DESK-11's real-machine proof and not optional (declined or not run, DESK-11 is case 2 of the Complete rule), and it plays tone-video on libmpv, so it says nothing about the web engines. No Round A plan schedules the A10 measurement; it stays open, and the orchestrator asks the maintainer at the 05-18 checkpoint whether to add that one reading to K1.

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
- **Fix:** `general.rs` (`startup_options` uses `not_supported_text`, `os_display` is `pub(super)`), `row.rs` (`not_supported_text`), `app.rs` (event arm, and `on_opened` of the Wallpaper page after a Welcome when the Portal was opened on that page), `main.rs` (`mod keep_awake`), 05-UI-SPEC.md (two sentences said the shared key would come with 05-11). The backdrop key and its tests are unchanged; the Not-available texts of Scheduler and Priority read the same as before (since the post-execution review they end with a period, deviation 4).
- **Commit:** 8ab4e710, 8b4b60c1

**3. [Rule 1 - Bug] Three test-code errors found by the compiler**
- **Found during:** Task 1
- **Issue:** a closure mutating a captured counter in an `Fn` (E0594), the deprecated `fetch_update`, and an `unsafe impl Sync` in a service test fake (unsafe is not allowed there).
- **Fix:** `AtomicUsize::try_update`; `Mutex` fields in the fake.
- **Commit:** 8ab4e710, 8b4b60c1

### Deviations from the UI-SPEC named by the post-execution review (CO-7)

Neither was listed here as executed. 05-12 and 05-13 follow the same two rules for their rows.

**4. The Not-available sentence of the shared key ends with a period**
- **Was:** the key was added as "Not available on {OS}", the text of the Phase 3 backdrop key, although the UI-SPEC copy and the plan give "Not available on {OS}.".
- **Now:** `Portal.WallpaperSettingPage.NotSupported` reads "Not available on {OS}." (the UI-SPEC copy). The backdrop key `Portal.GeneralSettingPage.WindowBackdrop.Unavailable` keeps its Phase 3 text without the period (03-UI-SPEC). A row or option that is turned off for a missing capability takes the sentence from `row::not_supported_text()` and writes no copy of its own.
- **Commit:** 383e7fa9

**5. The sentence is a visible muted line under the row, not a tooltip**
- **Was:** 05-UI-SPEC said "tooltip on a disabled row"; the page draws the sentence as a muted line (the status line under Stay Awake, and in place of the hint under the Hide desktop icons checkbox).
- **Now:** the line stays, because a visible line also reaches keyboard users, and the UI-SPEC row says so, marked "changed by the 05-11 review, to be confirmed by the maintainer at the 05-18 checkpoint". The Scheduler and Priority options keep the tooltip of the turned-off option, as their own UI-SPEC rows say.
- **Commit:** 383e7fa9

### Deviation from Task 1's verify named by the post-execution review (MH-2)

As executed it was mentioned only in the Planned-order note below, not as a deviation.

**6. The foundation step of Task 1's verify was run with `--ignored`**
- **Planned:** a test "guarded by `service_runs` and a played fixture", run by the last step of Task 1's verify: `cargo test -p sucrose --test foundation stay_awake_holds_while_a_wallpaper_plays -- --test-threads=1 --nocapture > target/vlog/11-4.log`, then `grep -qE ' [1-9][0-9]* passed'` on that log.
- **As executed:** the test is `#[ignore]` (it plays a video on the desktop, like the other desktop tests of the suite), so that command as written selects a test that libtest does not run (it reports `0 passed` and `1 ignored`) and its `grep` fails: the step cannot pass as written, and no `target/vlog/11-4.log` was written. The test was run once with `cargo test -p sucrose --test foundation stay_awake -- --ignored --nocapture` instead (log `target/vlog/11-stay-awake.log`: the states `0x3` and `0x0`, then `1 passed; 0 failed; 0 ignored`). The plain run of the foundation suite and `cargo xtask ci` list it as `ignored`.
- **Since the review:** the code round strengthened the test (CO-4, `d645475b`) and ran it again, alone, with `--ignored --exact` (log `target/vlog/fix-co4-stay-awake.log`): the three states `0x0`, `0x3` and `0x0`, the test `ok`, `1 passed; 0 failed; 0 ignored`, and no `skipped` line. The `#[ignore]` stays.
- **For 05-18:** its step U4 names this test in a command without `--ignored`; see Next Phase Readiness.

### Planned-order note

Both tasks changed the same files, so the two commits were cut at the hunk level: Task 1 holds the Stay Awake code and the shared pieces, Task 2 the rest. The index of the Task 1 commit was exported to a scratch folder and checked with `cargo check` on sucrose-platform, sucrose-ipc, sucrose and sucrose-portal with all targets (clean, no warning), so that commit builds on its own. The scratch folder was removed. The full verification below ran on the final tree only.

The Stay Awake foundation test is `#[ignore]` (it plays a video on the desktop), like the other desktop tests of the suite; it was run once by the executor, on a scratch folder, with `--ignored`. What that means for Task 1's verify is deviation 6.

## Issues Encountered

- A first attempt at the hunk split inserted two blocks four lines too low (the new-file line numbers of the filtered hunks were wrong); the `cargo check` of the exported index caught it before any commit. The numbers are now recomputed from the lines that are kept.

## Verification (what ran, what was only read)

Ran (Windows toolchain, logs under `target/vlog/11-*.log`): `cargo test -p sucrose-platform desktop_icons` (10) and `awake` (2); `cargo test -p sucrose-ipc`; `cargo test -p sucrose settings_host` (47) and `keep_awake` (7); the four service desktop-icon tests; `cargo test -p sucrose-portal` (549, including `desktop_icons_failure_reverts_with_toast`, the `wallpaper_group_*` tests and the i18n tests); `cargo test -p sucrose --test foundation` (6 passed, the Stay Awake test ignored) and the Stay Awake test with `--ignored` (passed, the table above); `cargo fmt --all`; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo xtask ci`: exit 0, 3004 passed, 0 failed, 126 ignored, 77 suites. `git ls-files --eol` shows i/lf w/lf for the three new files and FEATURES.md.

Not run: no Linux or macOS build (the new code outside `os_windows` is cfg-free, the Windows items are under `os_windows`); the real toggle of the desktop icons (05-18 step D1); no `powercfg` (it needs an administrator terminal: K1 of 05-18 is the maintainer's step); no window of the Wallpaper page was captured or looked at; the ignored desktop tests of other plans were not run. FEATURES says that mpv keeps stop-screensaver=no because the service holds the request: that is read from the design, not measured.

Machine safety: no `WM_COMMAND 0x7402` and no call of `set_desktop_icons_visible` was made against the real desktop (the toggle tests use a fake shell, the foundation test never sends `SetDesktopIcons` and asserts that the log holds neither `desktop icons set` nor `desktop icons not changed`); the live read was allowed and the state it returned was the same before and after. Nothing was captured, clicked or typed; no power setting, UAC, sleep or HKLM write. `taskkill` found no `sucrose.exe` or `sucrose-portal.exe` left after the run.

## Names later plans rely on

- New: `Capabilities::{desktop_icons, keep_awake}`; `Platform::{desktop_icons_visible, set_desktop_icons_visible, set_thread_awake, system_execution_state}`; `os_windows::awake::{set_thread_awake, system_execution_state}`; `os_windows::desktop_icons::{visible, set_visible}`; `surface::IconWindows`; `PortalRequest::{GetDesktopIcons, SetDesktopIcons(bool)}`; `PortalEvent::DesktopIcons { visible: Option<bool>, failed: bool }`; `SettingChange::StayAwake(bool)`; `PortalSettings.stay_awake`; settings key `Engine.StayAwake`; `keep_awake::{KeepAwake, MODULE, wanted, follow}`; `service::{refresh_keep_awake, desktop_icons_answer}`; `wallpaper::DesktopIcons` and `WallpaperPage::on_desktop_icons`; `row::not_supported_text`; keys `Portal.WallpaperSettingPage.NotSupported` and `Portal.WallpaperSettingPage.DesktopIcons.Hint` (`sucrose.en.yml` and `REQUIRED_KEYS`); foundation tests `stay_awake_holds_while_a_wallpaper_plays` and `desktop_icons_state_is_reported_without_a_change`.
- Changed: `general::os_display` is `pub(super)`; `startup_options(scheduler_startup, priority_startup)` keeps its signature and now reads the shared key; `WallpaperPage::new` reads `sucrose_platform::current().capabilities()` itself (signature unchanged); the Wallpaper page's `on_opened` also sends `GetDesktopIcons`, and the app calls it after a Welcome when the Portal opened on that page.
- Added or changed by the post-execution review: `Fleet::awake_inputs` (what Stay Awake is told: the wallpapers that play with no rule on their own monitor, and the rule state); `service::start_keep_awake(host, platform, fleet)`; `refresh_keep_awake(module, host, platform, fleet, quitting)` takes the platform; `WallpaperPage::desktop_icons` (test builds only); the text of `Portal.WallpaperSettingPage.NotSupported` ends with a period.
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

- 05-18 marks DESK-08 and DESK-11 (this plan marks none: `requirements-completed` is empty). What it holds for this plan: step D1 (the real toggle of the icons on the maintainer's desktop, with the checkbox showing the live state when the page opens, hide, show and hide again from outside Sucrose), and step K1, DESK-11's real-machine proof (the maintainer's two `powercfg /requests` outputs, with Stay Awake on and then off while tone-video plays; not optional: declined or not run, DESK-11 is case 2 of the Complete rule).
- K1 is not the measurement that decides whether a power override is ever offered (05-RESEARCH A10: a page that plays a video on CEF and on WebView2 with Stay Awake off, `powercfg /requests` read for a DISPLAY entry of the renderer or of `msedgewebview2.exe`): tone-video plays on libmpv. No Round A plan schedules that measurement and it stays open; the orchestrator asks the maintainer at the 05-18 checkpoint whether to add that one reading to K1 (post-execution review, RP-2; the plan's flagged assumption and Task 2 named K1 for it).
- 05-18 step U4 as written (`cargo test -p sucrose --test foundation -- stay_awake_holds_while_a_wallpaper_plays desktop_icons_state_is_reported_without_a_change --test-threads=1 --nocapture`) passes no `--ignored`, so it does not run the Stay Awake test: its log would list the test as `ignored` next to the `1 passed` of the desktop-icons test, and the proof rule of U1..U4 (a ` [1-9][0-9]* passed` line and no `FAILED`) would accept that log. The test runs only with `--ignored` (alone: `cargo test -p sucrose --test foundation -- --ignored --exact stay_awake_holds_while_a_wallpaper_plays --test-threads=1 --nocapture`). It needs the tone-video fixture under `target/tone-video` (`cargo xtask synth-library --out target/tone-video --count 2 --media-fixtures --select tone-video --force`; U7 of 05-18 writes `target/round-a`, not that folder), and without the fixture it prints `skipped` and ends as ok. A run counts only when its log holds `1 passed` with `0 ignored`, the three `system execution state` lines and no `skipped` line. The orchestrator carries the changed U4 command to the 05-18 checkpoint; 05-18-PLAN.md is not edited by this review (MH-2, deviation 6).
- The Round E uninstaller must show the desktop icons again: the hint this plan shipped already promises it. As executed this line and FEATURES pointed at the "D-10 list" for that step, as the plan does, but 05-CONTEXT D-10 does not list it, and neither does the text of SVC-04 (post-execution review, RP-5). It is legacy Undo step 3 (`docs/legacy/services.md` section 7, "Re-show desktop icons if hidden; refresh the desktop"); FEATURES now records it in the Hide desktop icons row and in the Installer and uninstaller row, and the Round E discussion adds it to D-10.
- UI-04 is partial in Round A and completes in Round E.

## Post-execution review

Run on 2026-12-04 by the orchestrator's reviewers (the code round; the docs round is recorded under "Docs round" below). All five findings were re-checked against the code at HEAD and the plan, found true and fixed, one commit each, in this order (MH-3, MH-5, RP-6 and CO-5 are the same defects as CO-1, CO-4, CO-7 and MH-4). Before the two task commits the executor's own look at the diff had found and fixed the hunk-split offsets (Issues Encountered) and aligned two sentences of the UI-SPEC with the shared key (lines 271 and 272; CO-7 corrects them again).

- **CO-1: Stay Awake lets go while a wallpaper still plays on another monitor (fullscreen rule with scope "Only that screen")** (`a146ef92`). `Fleet::awake_inputs` counts the playing renderers whose own monitor no rule pauses or closes, and `refresh_keep_awake` hands that count (with the rule state `None` while it is above 0) to the unchanged `keep_awake::wanted`: the request stays held while one wallpaper plays freely in Per display and Duplicate, a fullscreen window on any monitor of a Span releases it, and a renderer whose monitor lost its wallpaper (the tray Close included) counts no more, also before its exit is seen. Tests in service.rs: `stay_awake_holds_for_the_wallpaper_a_rule_of_one_monitor_leaves_playing`, `stay_awake_holds_nothing_while_a_fullscreen_window_covers_a_part_of_a_span` and `stay_awake_holds_nothing_after_the_wallpaper_was_closed_from_the_tray`; all three fail on the old count (`playing.len()` with the global rule state).
- **CO-6: The service starts the keep-awake module where the OS has no keep-awake capability** (`6aabe93a`). `refresh_keep_awake` takes the platform and wants the module only where `Capabilities.keep_awake` is true, at both call sites; the start of the service goes through `start_keep_awake`, which warns once (`this OS cannot keep the system awake: Stay Awake stays off`) when the setting is stored as on for such an OS, creates no thread and logs `module off name="keep awake"`. Tests in service.rs: `stay_awake_starts_no_module_where_the_os_cannot_keep_the_system_awake` and `stay_awake_starts_its_module_where_the_os_can_keep_the_system_awake`.
- **CO-4: The Stay Awake integration test cannot tell the service's request from another program's, never asserts the release, and passes when it skips** (`d645475b`). `stay_awake_holds_while_a_wallpaper_plays` reads the execution state before the theme is used and fails with a message that names the cause when another program already holds the system or the display awake, keeps the assertion of the two bits while the wallpaper plays, and asserts that both are clear again after `keep awake released`. The early returns still print `skipped` and end as ok (the suite's convention): a run of this test counts only when its output has no `skipped` line. The run is in "Stay Awake execution state" above.
- **CO-7: The NotSupported copy lacks the final period of the UI-SPEC and is drawn as an inline line, not a tooltip** (`383e7fa9`). The shared key reads "Not available on {OS}." as the UI-SPEC copy does (the two startup option tests expect the period; the backdrop key keeps its Phase 3 text without it), and the visible muted line stays: the UI-SPEC row of the Wallpaper page now describes it, marked as changed by this review and to be confirmed by the maintainer at the 05-18 checkpoint, and the "same text" sentence in the UI-SPEC rows of the Scheduler and Priority options is corrected. Both points are deviations 4 and 5 above.
- **MH-4: desktop_icons_failure_reverts_with_toast proves neither the toast nor a state that differs from the one before** (`f17c04f5`). The failure step of the model test now reports a state other than the one held (held hidden, the failed answer says shown), and the new GPUI test `a_failed_change_of_the_desktop_icons_shows_the_live_state_and_one_save_failed_toast` in app.rs sends `PortalEvent::DesktopIcons` through the channel the Portal reads its events from: an answer without a failure raises no toast, a failed one shows the state it carries (not the one asked for) with exactly one toast whose text was asked for under `Portal.Setting.SaveFailed`, and a failed answer with another state than the box holds is shown too. The page got the test-only reader `WallpaperPage::desktop_icons`. No product code changed.

Other statements of this summary corrected in place with it: the copy of the shared key in `provides`, `key-decisions`, Accomplishments and deviation 2 (the final period); the service line of Accomplishments (the capability); the paragraph under the execution state table (what the test asserts now, and the run of the review); the `coverage` entries A1 and A3 (the new tests); "Names later plans rely on" (the names the review added or changed).

Verification after the fixes (Windows toolchain, logs under `target/vlog/fix-*.log`): `cargo fmt --all` changed nothing; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test -p sucrose` 883 passed, 0 failed, 70 ignored; `cargo test -p sucrose-portal` 550 passed, 0 failed; `cargo test -p sucrose-platform` 298 passed, 0 failed, 8 ignored (first written here as 7; `target/vlog/fix-platform.log` lists eight ignored tests and its result lines add up to 8; corrected by the docs round, N-2); `cargo test -p xtask` 180 passed, 0 failed, 1 ignored. The new tests were also run against the old behaviour put back by hand, and failed there as they should: the three CO-1 tests on the old count, the capability-false test of CO-6 without the capability check, the model test and the GPUI test of MH-4 on a failed answer that keeps the held state, and the GPUI test also with no toast and with another toast key. The sources were restored before each commit. Not run: a Linux or macOS build (what the fixes touch outside the tests is cfg-free), the full workspace gate (the orchestrator runs it), and nothing on the real desktop icons, no `powercfg`, no UAC, no sleep or lock. The one desktop run was the ignored Stay Awake test, alone, on its scratch data folder; `tasklist` showed no `sucrose.exe` afterwards.

### Docs round

Run on 2026-12-04 after the code round. All eight findings were re-checked against the code at HEAD, the plan, 05-18-PLAN.md and the legacy sources (`src/`, read-only), found true and fixed, one commit each, in this order (CO-3 and RP-1 are the same defect as MH-1, MH-7 as RP-4, CO-2 as MH-2). No behaviour changed and no source file was edited, not even a comment: every commit is docs only.

- **MH-1: FEATURES.md states the powercfg override condition inverted (must-have truth 2)** (`c76fa7fa`). The Stay awake row now says that the legacy elevated `powercfg /requestsoverride` is not carried over unless a measurement shows that the Rust CEF or WebView2 engines keep the display on by themselves while Stay Awake is off; it said "until a measurement shows that the Rust engines do not keep the display on", the opposite of the plan, 05-RESEARCH and the legacy `Power.cs`.
- **RP-2: The measurement FEATURES names (05-18 K1) does not measure the Chromium engines; nothing in Round A measures A10** (`4c82d70e`). FEATURES, this summary (key-decisions, Decisions Made, Not run, Next Phase Readiness), the Round A COVERAGE row and the one 05-11 decision line of STATE.md no longer name 05-18 K1 as the A10 measurement: K1 is DESK-11's proof on libmpv and is not optional; the A10 measurement (a page that plays a video on CEF and on WebView2 with Stay Awake off, `powercfg /requests` read for a DISPLAY entry of the renderer or of `msedgewebview2.exe`) is not scheduled in Round A and stays open; and the orchestrator asks the maintainer at the 05-18 checkpoint whether to add that one reading to K1. 05-18-PLAN.md is unchanged, and so is the text of 05-11-PLAN.md, whose flagged assumption and Task 2 name K1.
- **RP-3: Stay Awake now releases while a rule pauses the wallpaper; FEATURES does not mark this as a change from legacy** (`908523e9`). The Stay awake row has a "Behavior change:" note: the legacy engines set the request from a 30 s timer for as long as their process ran, with no look at a pause (the default legacy mpv config also got stop-screensaver=always), while Rust, as it is after CO-1, releases it while a rule pauses every wallpaper that plays and takes it again when the rule lets go; a rule that closes the wallpaper ends the request in both apps.
- **RP-4: docs/ARCHITECTURE.md not updated for the new optional module and the two platform capabilities** (`8f8cbd1a`). The optional-modules paragraph describes the keep-awake module (`apps/sucrose/src/keep_awake.rs`: when it exists, the thread that owns the request, when it holds and when it releases), and the sucrose-platform list of the status paragraph names `Platform::{set_thread_awake, system_execution_state, desktop_icons_visible, set_desktop_icons_visible}` with the `keep_awake` and `desktop_icons` capabilities.
- **RP-5: FEATURES cites a 'D-10 list' entry for the uninstaller's icon restore that D-10 does not contain** (`15aa35d5`). The Hide desktop icons row points at legacy Undo step 3 (`docs/legacy/services.md` section 7) and says that neither 05-CONTEXT D-10 nor the text of SVC-04 names the step yet; the Installer and uninstaller row now carries it for Round E, and Next Phase Readiness says the same. 05-CONTEXT.md is unchanged (D-10 is a locked decision: the Round E discussion adds the step).
- **MH-2: stay_awake_holds_while_a_wallpaper_plays is #[ignore]: the plan's verify cannot pass and 05-18 U4 will skip it silently** (`9ebd63f6`). The `#[ignore]` stays. Deviation 6 above records that the foundation step of Task 1's verify cannot pass as written and was run with `--ignored`, with the log of that run and of the run of the code round, and Next Phase Readiness says that 05-18 step U4 as written does not run the test, which command does, the fixture it needs and when a run counts. The orchestrator carries the changed U4 command to the checkpoint.
- **N-1: FEATURES quotes the shared sentence without its final period** (`eb5b84da`). The four quotes of "Not available on {OS}." in the Hide desktop icons, Stay awake and Startup rows carry the period of the key.
- **N-2: SUMMARY verification line says 7 ignored for sucrose-platform; the log has 8** (`1c5d4fdf`). The verification line of the code round above gives 8 ignored, read from `target/vlog/fix-platform.log` (not run again).

Statements of this summary corrected in place by the docs round: the key-decision on the power override, Decisions Made, the `powercfg` clause under "Not run", Next Phase Readiness (K1, the A10 measurement, the U4 command, the uninstaller step), deviation 6 with the Planned-order note, and the ignored count in the verification line of the code round. Other files touched: docs/FEATURES.md, docs/ARCHITECTURE.md, the phase's COVERAGE.md and one line of .planning/STATE.md (RP-2 only).

Verification of the docs round: nothing was built, run or tested, because no source file changed. Checked by reading and with `grep`: FEATURES holds `do not keep the display on` 0 times, `keep the display on by themselves while Stay Awake is off` once and `D-10 list` 0 times, and its line 155 names the icons; ARCHITECTURE holds `keep_awake.rs` and `desktop_icons`; `git ls-files --eol` shows `i/lf w/lf` for every file touched, and FEATURES still has no final newline. Left open, each carried to its place by the orchestrator or the next discussion: whether the A10 reading is added to K1 (RP-2) and the changed U4 command (MH-2) at the 05-18 checkpoint, and the uninstaller's icon step in D-10 (RP-5) in the Round E discussion.

## Self-Check: PASSED

- awake.rs, keep_awake.rs, desktop_icons.rs exist; commits `8ab4e710` and `8b4b60c1` are in HEAD; the workspace gate above passed.

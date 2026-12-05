---
phase: quick-261205-f1y
plan: 01
subsystem: tray, portal, service
tags: [tray, portal, editor-only, hidden-window, gpui, logging, TRAY-02]
requires:
  - phase: 05
    provides: tray Customize Wallpaper (05-07) and the 05-18 findings F3 and F4
provides:
  - "Tray Customize Wallpaper starts the Portal with --editor-only: on Windows only the properties editor shows, the Portal window stays hidden"
  - "Capabilities::hidden_window_start (true on Windows only)"
  - "Per-slot close log lines by cause (tray Close, Remove Wallpaper, monitor removal)"
affects: [TRAY-02, docs/FEATURES.md, docs/GPUI.md]
tech-stack:
  added: []
  patterns:
    - "A GPUI Global (UnseenWindow) carries the hidden-window state to the app-level close handler"
    - "The service infers the hidden main window from its own spawn (registry bookkeeping); no new IPC message, PORTAL_PROTOCOL_VERSION unchanged"
key-files:
  created: []
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - apps/sucrose/src/portal_link.rs
    - apps/sucrose/src/service.rs
    - docs/FEATURES.md
    - docs/GPUI.md
key-decisions:
  - "--editor-only is a constant argument chosen by the service (T-03-34); parse_args refuses it twice, with a page and with --no-focus"
  - "hidden_window_start is true only on Windows; macOS and Linux open the Portal as before and log why (D-002, never faked)"
  - "While only the editor shows, tray Open Sucrose and Settings stay enabled (recorded in FEATURES as a changed behavior)"
  - "TRAY-02 stays recorded, not marked: this quick task changes no requirement status"
status: complete
completed: 2026-12-05
commits: 2
plan_head_before: ad2686ce81a1949d01ffdc35614eff88652203c2
plan_head_after: 2ebf5b4732e143c1c62566588a7187b34c5115ea
estimate:
  tokens: 150000
  tasks: 3
  confidence: low
actuals:
  tokens: 14400
  tasks: 3
  commits: 2
---

# Phase quick-261205-f1y Plan 01: Editor-only tray Customize and per-slot close lines Summary

Tray Customize Wallpaper now starts the Portal with `--editor-only`, which opens the main window hidden and shows only the properties editor on Windows (F3, TRAY-02 parity); a tray Close Wallpaper and a Remove Wallpaper log their own cause per slot instead of "the monitor is gone" (F4).

## What was built

**Task 1 (`a1c2f6f5`), the Portal process.**
- `Capabilities::hidden_window_start` is true on Windows and false by default.
- `parse_args` accepts `--editor-only` once and alone.
- `main` opens the main window with `show: false` and `focus: false` when the capability holds. Elsewhere it logs "this OS cannot open the Portal window hidden, it opens as usual".
- `PortalApp::new` takes a `hidden` flag. A Focus, a tray request for a monitor without a theme, or no editor request within `EDITOR_REQUEST_WAIT` (5 s) shows the main window (`activate_window`), after which the Portal is a normal one.
- `app::should_quit` ends a Portal whose window was never shown once its editor closes, without opening the tray hint (UI-05).
- The editor is anchored on the primary monitor while the Portal window is hidden (`editor::anchor_monitor`).

**Task 2 (`2ebf5b47`), the service, F4 and docs.**
- `portal_link.rs` holds the constant `--editor-only` argument vector and the registry bookkeeping: the editor-only expectation, a main-hidden flag, `main_window_open`, and a Focus held while an editor-only Portal starts and sent right after the held editor request.
- `service.rs` starts the Portal editor-only for tray Customize and logs `editor_only` in "started the Portal". Tray Open, Settings and a launcher start hold their Focus while that Portal starts. `tray_state` gets the registry's main-window answer, so Open Sucrose and Settings stay enabled while only the editor shows.
- `CloseCause` (monitor removal, tray Close, Remove Wallpaper) names the cause on each per-slot close line.
- docs/FEATURES.md (tray row, properties editor row) and docs/GPUI.md (hidden-window gotcha) are updated.

## Verification

- Gates after Task 2: `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `cargo test --workspace --no-fail-fast` (output in `target/f1y-test.txt`): 3131 passed, 0 failed, 129 ignored, 78 binaries. No flaky test needed a rerun.
- Release build `cargo build --release -p sucrose -p sucrose-portal` exited 0 and both executables are newer than the Task 2 commit.
- New tests: 10 named `editor_only` in sucrose-portal, 5 named `editor_only` and 3 named `close_line` in sucrose, plus the capability tests in sucrose-platform.
- `Cargo.toml`, `Cargo.lock`, the member manifests, `.planning/REQUIREMENTS.md` and `.planning/STATE.md` are identical to `ad2686ce`. All touched files are LF.

## Task 3 run_record: real-desktop check (checkpoint:human-verify)

**Verdict: PASS (C1, C2, C3 and G hold).** The orchestrator ran it on the maintainer's desktop on 2026-12-05 with the release build of `2ebf5b47`, and I re-ran the log greps on `target/f1y-check/` (`logs/`, `logs-run1/`, `portal-m1.txt`) before writing this.

### Setup (O0) and deviations from the plan's steps

- `tasklist` before: no `sucrose.exe`, `sucrose-portal.exe` or C# Sucrose process.
- `target/f1y-verify` was copied from `target/desk09-verify` and its Log emptied. `AppVisible` true, `BackgroundImage` false and `HintTrayIcon` false were already set. `DisableSlideshowLive` was changed true to false (exact replacement, grep-checked).
- **Deviation 1.** The copy's `Engine.DisplayAssignments` gave DISPLAY9 the theme `video-clip`, a 16-byte placeholder `clip.mp4` ("unrecognized file format"), which put slot 1 in a renderer restart loop. The first service start (08:25:43Z) was stopped with `taskkill`. DISPLAY9's Theme was set to `tone-video`, and `Library.Location` was changed from `target\desk09-verify\Library` to `target\f1y-verify\Library` (the copy pointed at the original scratch library). The Log was emptied again.
- Warm-up: `sucrose-portal.exe --warm-up` and `sucrose.exe --warm-up` each exited 64 and opened nothing.
- **T0 = 2026-12-05T08:26:09.607Z**, when `sucrose.exe --no-portal` was started. Both monitors were placed with `theme="tone-video"` (DISPLAY1 rect [0,0,1920,1080], DISPLAY9 rect [1920,0,3840,1080]) and the renderers connected on slot 0 and slot 1. The tray menu items were `[Open, CloseWallpapers, ReloadWallpapers, Customize(0), Settings, ReportIssue, Exit]`. One theme on both monitors makes Customize a direct item.

### Steps and maintainer replies

- **M1** (asked about 08:26:50Z, answered 08:27:37Z). Chosen option, verbatim: "Yalnızca Property" (translation: only Sucrose Property opened, and nothing of Sucrose was left after closing it). The logs show the maintainer used Customize twice (08:27:09 and 08:27:32), both clean.
- **O1** (08:27:45Z): `tasklist` had no `sucrose-portal.exe` and 3 `sucrose.exe` (service plus two renderers). The Portal log had 28 lines at that point, and `portal-m1.txt` holds those lines.
- **M2** (answered 08:29:29Z). Chosen option, verbatim: "Hepsi beklendiği gibi" (translation: everything as expected). Open Sucrose was enabled while only the editor showed, the main window opened and drew properly, it stayed open after the editor was closed, and Close Wallpaper was done.
- **Deviation 2.** For step 5 the maintainer chose the tray Exit item "Close Applications" (08:29:25.179Z "Close Applications chosen, closing the renderers and the Portal"; the service exited normally). The question had said "Close Wallpaper" and did not name the two-monitor label "Close All Wallpapers". C3 was therefore repeated. The logs were copied to `target/f1y-check/logs-run1/`, and the service was restarted at **T1 = 2026-12-05T08:29:55.509Z** (the Service log had 75 lines before it). Both monitors were placed with `tone-video` again.
- **M3** (answered 08:31:22Z). The maintainer was asked to choose only "Close All Wallpapers" (or "Close Wallpaper"), not "Close Applications". Chosen option, verbatim: "Kapandı" (translation: chosen, and the wallpapers closed).
- **O2** (about 08:31:30Z): `taskkill.exe /IM sucrose.exe /F`. `tasklist` then showed no `sucrose.exe` or `sucrose-portal.exe`, and the logs were copied to `target/f1y-check/logs/`.

### Checks

**C1: PASS.** Service log:

```
2026-12-05T08:27:09.933170Z  INFO sucrose::service: tray customize monitor_id=\\.\DISPLAY1
2026-12-05T08:27:09.942862Z  INFO sucrose::service: started the Portal path=E:\MyProject\Sucrose\Pro\Sucrose\target\release\sucrose-portal.exe page=None editor_only=true
2026-12-05T08:27:24.046757Z  INFO sucrose::service: the portal disconnected
2026-12-05T08:27:32.608049Z  INFO sucrose::service: tray customize monitor_id=\\.\DISPLAY1
2026-12-05T08:27:32.617459Z  INFO sucrose::service: started the Portal path=E:\MyProject\Sucrose\Pro\Sucrose\target\release\sucrose-portal.exe page=None editor_only=true
2026-12-05T08:27:36.431704Z  INFO sucrose::service: the portal disconnected
```

Portal log P1 (`portal-m1.txt`):

```
2026-12-05T08:27:09.977774Z  INFO sucrose_portal: editor only: the Portal window stays hidden
2026-12-05T08:27:10.246572Z  INFO sucrose_portal::app: the tray asked for the properties editor, it opens when the library is scanned
2026-12-05T08:27:24.016936Z  INFO sucrose_portal::app: the editor closed and the Portal window was never shown, ending the Portal
2026-12-05T08:27:32.637614Z  INFO sucrose_portal: editor only: the Portal window stays hidden
2026-12-05T08:27:32.876175Z  INFO sucrose_portal::app: the tray asked for the properties editor, it opens when the library is scanned
2026-12-05T08:27:36.401987Z  INFO sucrose_portal::app: the editor closed and the Portal window was never shown, ending the Portal
```

There is no "the Portal window is shown" line in P1 (grep count 0), and no `sucrose-portal.exe` was left (O1).

**C2: PASS.** Service log:

```
2026-12-05T08:29:00.191253Z  INFO sucrose::service: tray customize monitor_id=\\.\DISPLAY1
2026-12-05T08:29:00.205587Z  INFO sucrose::service: started the Portal path=E:\MyProject\Sucrose\Pro\Sucrose\target\release\sucrose-portal.exe page=None editor_only=true
2026-12-05T08:29:23.201581Z  INFO sucrose::service: the portal disconnected
2026-12-05T08:29:25.179612Z  INFO sucrose::service: Close Applications chosen, closing the renderers and the Portal
```

Portal log P2 (the lines after line 28):

```
2026-12-05T08:29:00.246002Z  INFO sucrose_portal: editor only: the Portal window stays hidden
2026-12-05T08:29:00.965970Z  INFO sucrose_portal::app::editor: editor placed origin=(1504, 536) size=(400, 480) bounds=((1504, 536), 400, 480) edge=Bottom scale=1.0 monitor=\\.\DISPLAY1 agree=true
2026-12-05T08:29:04.420029Z  INFO sucrose_portal::app: the Portal window is shown reason="focus"
```

There is no "the editor closed and the Portal window was never shown" line in P2 (grep count 0). The tray menu was updated at 08:29:04.420036Z (the Focus) and 08:29:23.201701Z (the Portal disconnected). The maintainer found Open Sucrose enabled, and the main window opened, drew properly and stayed open after the editor closed.

**C3: PASS** (run after T1). Service log:

```
2026-12-05T08:31:09.299572Z  INFO sucrose::service: Close Wallpaper chosen from the tray monitors=2
2026-12-05T08:31:09.299614Z  INFO sucrose::service: the wallpaper was closed from the tray, closing its renderer slot=0 monitor=\\.\DISPLAY1 told=true
2026-12-05T08:31:09.299629Z  INFO sucrose::service: the wallpaper was closed from the tray, closing its renderer slot=1 monitor=\\.\DISPLAY9 told=true
2026-12-05T08:31:09.299637Z  INFO sucrose::service: the wallpaper was closed from the tray, the settings stay as they are monitors=2
```

Order note: the two per-slot lines come between "Close Wallpaper chosen from the tray monitors=2" and the summary line "the wallpaper was closed from the tray, the settings stay as they are monitors=2", not after the summary line as the plan's C3 text said. The count holds (N=2, one line per slot with `slot=` and `monitor=`). The whole Service log of both runs has no "the monitor is gone" line (grep count 0).

**G: PASS.** There is no "panicked" in any log under `target/f1y-check/logs/` or `logs-run1/` (count 0), and no ERROR line in `logs/` (count 0).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `dialogs/display.rs` also changed**
- **Found during:** Task 1
- **Issue:** The Display Preferences dialog calls `editor::open_editor` directly, which gained a `portal_shown` argument.
- **Fix:** It passes `true`. That dialog only exists on a shown Portal window.
- **Files modified:** `apps/sucrose-portal/src/dialogs/display.rs`
- **Commit:** `a1c2f6f5`

### Design choices within the plan's discretion

- `PortalRegistry::admit_at(.., now, ..)` was added, and `admit` delegates to it with `Instant::now()`. This leaves the 20 existing `admit` call sites unchanged and lets tests inject time.
- `PortalApp::new` now has 8 arguments, so it carries `#[allow(clippy::too_many_arguments, reason = ...)]`.
- The unseen-window state is a GPUI global (`UnseenWindow` holding the window handle) that `PortalApp::new` installs itself.
- A held Focus keeps the earlier page when a later request names none, and a later page replaces an earlier one.

### Task 3 run deviations

See Deviation 1 (DISPLAY9 theme and library location in the scratch copy) and Deviation 2 (the maintainer chose Close Applications, so C3 was repeated) in the run_record above.

## Notes

- **Placement-change closes unchanged.** `PlacementAction::Close` (carried out by `Fleet::apply`, for example after a display mode change drops a surface) still logs the existing "the monitor is gone, closing its renderer" line. Only a tray Close and a Remove Wallpaper have their own lines. The monitor-removal text is unchanged byte for byte, because earlier planning history and UAT records quote it.
- TRAY-02 stays recorded, not marked. No requirement status changed.
- `docs/MEASUREMENTS.md` is unchanged: the change draws one window fewer for an editor-only Portal and adds none.

## Known Stubs

None.

## Threat Flags

None. The only new process-start surface is the constant `--editor-only` vector, which the plan's threat model covers (T-261205-f1y-01).

## Self-Check: PASSED

- Commits `a1c2f6f5` and `2ebf5b47` exist on `develop-rust` (`git rev-list --count ad2686ce..HEAD` is 2).
- The ten modified files exist and the working tree is clean apart from the untracked quick-task folder.
- C1, C2, C3 and G re-checked by grep on the copied logs under `target/f1y-check/`.

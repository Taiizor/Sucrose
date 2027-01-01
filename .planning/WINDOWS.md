---
schema_version: 1
open_count: 13
waived_count: 0
fixed_count: 6
total_count: 19
last_updated: 2027-01-01T11:43:17.650Z
---

# Broken Windows Ledger

> Cross-phase defect register. With `workflow.windows_enforce` enabled, `/gsd-ship` blocks while `open_count > 0`.
> Waive with `gsd-tools windows waive <id> "<reason>"` (reason required).
> Mark fixed with `gsd-tools windows fixed <id>`.

| id | phase | kind | file | line | description | status | reason | recorded_at | resolved_at |
|----|-------|------|------|------|-------------|--------|--------|-------------|-------------|
| 1 | 2 | unrun-verify | crates/sucrose-platform/src/os_windows/surface.rs |  | Plan 02-06 Task 2 human check: surface fills the monitor at 150 % display scale (DESK-06) not yet run | open |  | 2026-11-22T14:30:11.335Z |  |
| 2 | 03 | unrun-verify | apps/sucrose-portal/src/dialogs/move_library.rs |  | Plan 22 human-check: move a synthetic library from the release Portal (confirmation, progress text, reload, non-empty refusal) is left for the end of the phase | open |  | 2026-11-24T11:28:21.457Z |  |
| 3 | 04 | unrun-verify | crates/sucrose-engine-cef/src/browser.rs |  | DevTools window from Inspect, F12, Ctrl+Shift+I and OpenDevTools not seen live (needs input or the 04-17 Portal button); covered by key_action and queue tests | open |  | 2026-11-26T03:43:51.646Z |  |
| 4 | 04 | deviation | crates/sucrose-engine-web/src/js.rs |  | Compatible calls follow the legacy code run order, not CompatibleKey::ALL; ThemeType System is sent as Dark until the OS theme is read | open |  | 2026-11-26T04:16:32.376Z |  |
| 5 | 4 | stub | crates/sucrose-engine-webview2/src/engine.rs |  | WebView2 pump only logs pause, volume, loop, shuffle and stretch commands until 04-24 applies them | open |  | 2026-11-26T22:42:40.983Z |  |
| 6 | 4 | stub | crates/sucrose-engine-webview2/src/host.rs |  | WebView2 answers a Range request with the whole file and 200 until 04-23 adds partial replies | open |  | 2026-11-26T22:42:41.123Z |  |
| 7 | 04 | stub | apps/sucrose-portal/src/app/editor/controls.rs |  | The filedropdown's FolderOpen and Trash buttons are drawn disabled until plan 04-53 wires them | fixed |  | 2026-11-28T21:10:13.506Z | 2026-11-28T21:27:48.821Z |
| 8 | 4 | stub | crates/sucrose-engine-vlc/src/engine.rs |  | VlcEngine set_loop, set_stretch and load_source answer Unsupported, Heavy pause is Light, frame_period is the default: resolved by plan 04-74 | open |  | 2026-11-30T14:58:51.817Z |  |
| 9 | 05 | unrun-verify | .github/workflows/release.yml |  | release.yml has not run: its first run is the 05-98 step after the maintainer's push | open |  | 2026-12-15T09:55:42.674Z |  |
| 10 | 06 | unmet-truth | apps/sucrose/tests/macos_app.rs |  | 06-25: on the hosted Intel images (macOS 15.8.3 and 26.7.3) launchd does not start the login item inside Sucrose.app (EX_CONFIG) | open |  | 2026-12-23T18:12:10.064Z |  |
| 11 | 06 | unmet-truth | crates/sucrose-platform/src/login_mac.rs |  | 06-25: after the fallback to the LaunchAgent file the next service removes the file, so start at login is lost on the hosted Intel images | fixed |  | 2026-12-23T18:12:10.162Z | 2026-12-23T21:57:11.996Z |
| 12 | 06 | skipped-test | apps/sucrose/tests/macos_app.rs |  | 06-25: the desktop picture app test is not proven on macos-26-intel, the image takes no desktop picture | open |  | 2026-12-23T18:12:10.266Z |  |
| 13 | 06 | unrun-verify | crates/sucrose-engine-webkit/tests/macos_page.rs |  | 06-39: the teardown, settings, store, refusal, certificate, crash, pause and volume checks have not run; they run on the macOS runners at push 3 (06-41) | fixed |  | 2026-12-25T03:50:55.174Z | 2026-12-25T08:18:52.947Z |
| 14 | 06 | deviation | CLAUDE.md |  | 06-39: the crate list of CLAUDE.md does not name sucrose-engine-webkit; an executor does not edit CLAUDE.md on an agent plan, it needs the maintainer | fixed |  | 2026-12-25T03:50:55.676Z | 2026-12-25T08:18:52.481Z |
| 15 | 06 | unrun-verify | crates/sucrose-engine-avf/tests/macos_player.rs |  | 06-42: the AVFoundation player and its test program have not run; its CI step is 06-46's (push 4) | open |  | 2026-12-25T09:07:04.802Z |  |
| 16 | 06 | unrun-verify | crates/sucrose-engine-gif/tests/macos_present.rs |  | 06-45: the Core Animation presenter and its test program have not run; its CI step is 06-46's (push 4) | open |  | 2026-12-25T11:33:46.933Z |  |
| 17 | 06 | unrun-verify | apps/sucrose/tests/macos_engines.rs |  | 06-47: the cover, sync and pause tests of the six engines, the activity checks of macos_main_thread.rs and steps.mp4 are macOS only and were not run; push 5 (06-48) runs them | open |  | 2026-12-25T18:22:07.041Z |  |
| 18 | 06 | unrun-verify | crates/sucrose-sysinfo/tests/macos_media.rs |  | 06-64: the two reader tests, the player of macos_fixture, now_playing_reaches_a_web_theme and the step macOS media session (Round D) are macOS only and were not run; push 4 (06-66) runs them | fixed |  | 2027-01-01T04:55:22.868Z | 2027-01-01T11:43:17.577Z |
| 19 | 06 | unrun-verify | apps/sucrose/tests/macos_engines.rs |  | 06-65: the mouse monitors, the CEF mouse calls, cef_feels_the_mouse_behind_the_desktop, a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option and the raw input checks of macos_main_thread are macOS only and were not run; push 4 (06-66) runs them | fixed |  | 2027-01-01T05:15:08.958Z | 2027-01-01T11:43:17.650Z |

````json
[
  {
    "id": 1,
    "kind": "unrun-verify",
    "phase": "2",
    "file": "crates/sucrose-platform/src/os_windows/surface.rs",
    "line": null,
    "description": "Plan 02-06 Task 2 human check: surface fills the monitor at 150 % display scale (DESK-06) not yet run",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-22T14:30:11.335Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 2,
    "kind": "unrun-verify",
    "phase": "03",
    "file": "apps/sucrose-portal/src/dialogs/move_library.rs",
    "line": null,
    "description": "Plan 22 human-check: move a synthetic library from the release Portal (confirmation, progress text, reload, non-empty refusal) is left for the end of the phase",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-24T11:28:21.457Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 3,
    "kind": "unrun-verify",
    "phase": "04",
    "file": "crates/sucrose-engine-cef/src/browser.rs",
    "line": null,
    "description": "DevTools window from Inspect, F12, Ctrl+Shift+I and OpenDevTools not seen live (needs input or the 04-17 Portal button); covered by key_action and queue tests",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-26T03:43:51.646Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 4,
    "kind": "deviation",
    "phase": "04",
    "file": "crates/sucrose-engine-web/src/js.rs",
    "line": null,
    "description": "Compatible calls follow the legacy code run order, not CompatibleKey::ALL; ThemeType System is sent as Dark until the OS theme is read",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-26T04:16:32.376Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 5,
    "kind": "stub",
    "phase": "4",
    "file": "crates/sucrose-engine-webview2/src/engine.rs",
    "line": null,
    "description": "WebView2 pump only logs pause, volume, loop, shuffle and stretch commands until 04-24 applies them",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-26T22:42:40.983Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 6,
    "kind": "stub",
    "phase": "4",
    "file": "crates/sucrose-engine-webview2/src/host.rs",
    "line": null,
    "description": "WebView2 answers a Range request with the whole file and 200 until 04-23 adds partial replies",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-26T22:42:41.123Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 7,
    "kind": "stub",
    "phase": "04",
    "file": "apps/sucrose-portal/src/app/editor/controls.rs",
    "line": null,
    "description": "The filedropdown's FolderOpen and Trash buttons are drawn disabled until plan 04-53 wires them",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-28T21:10:13.506Z",
    "resolved_at": "2026-11-28T21:27:48.821Z",
    "milestone": null
  },
  {
    "id": 8,
    "kind": "stub",
    "phase": "4",
    "file": "crates/sucrose-engine-vlc/src/engine.rs",
    "line": null,
    "description": "VlcEngine set_loop, set_stretch and load_source answer Unsupported, Heavy pause is Light, frame_period is the default: resolved by plan 04-74",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-30T14:58:51.817Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 9,
    "kind": "unrun-verify",
    "phase": "05",
    "file": ".github/workflows/release.yml",
    "line": null,
    "description": "release.yml has not run: its first run is the 05-98 step after the maintainer's push",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-15T09:55:42.674Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 10,
    "kind": "unmet-truth",
    "phase": "06",
    "file": "apps/sucrose/tests/macos_app.rs",
    "line": null,
    "description": "06-25: on the hosted Intel images (macOS 15.8.3 and 26.7.3) launchd does not start the login item inside Sucrose.app (EX_CONFIG)",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-23T18:12:10.064Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 11,
    "kind": "unmet-truth",
    "phase": "06",
    "file": "crates/sucrose-platform/src/login_mac.rs",
    "line": null,
    "description": "06-25: after the fallback to the LaunchAgent file the next service removes the file, so start at login is lost on the hosted Intel images",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-12-23T18:12:10.162Z",
    "resolved_at": "2026-12-23T21:57:11.996Z",
    "milestone": null
  },
  {
    "id": 12,
    "kind": "skipped-test",
    "phase": "06",
    "file": "apps/sucrose/tests/macos_app.rs",
    "line": null,
    "description": "06-25: the desktop picture app test is not proven on macos-26-intel, the image takes no desktop picture",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-23T18:12:10.266Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 13,
    "kind": "unrun-verify",
    "phase": "06",
    "file": "crates/sucrose-engine-webkit/tests/macos_page.rs",
    "line": null,
    "description": "06-39: the teardown, settings, store, refusal, certificate, crash, pause and volume checks have not run; they run on the macOS runners at push 3 (06-41)",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-12-25T03:50:55.174Z",
    "resolved_at": "2026-12-25T08:18:52.947Z",
    "milestone": null
  },
  {
    "id": 14,
    "kind": "deviation",
    "phase": "06",
    "file": "CLAUDE.md",
    "line": null,
    "description": "06-39: the crate list of CLAUDE.md does not name sucrose-engine-webkit; an executor does not edit CLAUDE.md on an agent plan, it needs the maintainer",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-12-25T03:50:55.676Z",
    "resolved_at": "2026-12-25T08:18:52.481Z",
    "milestone": null
  },
  {
    "id": 15,
    "kind": "unrun-verify",
    "phase": "06",
    "file": "crates/sucrose-engine-avf/tests/macos_player.rs",
    "line": null,
    "description": "06-42: the AVFoundation player and its test program have not run; its CI step is 06-46's (push 4)",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-25T09:07:04.802Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 16,
    "kind": "unrun-verify",
    "phase": "06",
    "file": "crates/sucrose-engine-gif/tests/macos_present.rs",
    "line": null,
    "description": "06-45: the Core Animation presenter and its test program have not run; its CI step is 06-46's (push 4)",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-25T11:33:46.933Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 17,
    "kind": "unrun-verify",
    "phase": "06",
    "file": "apps/sucrose/tests/macos_engines.rs",
    "line": null,
    "description": "06-47: the cover, sync and pause tests of the six engines, the activity checks of macos_main_thread.rs and steps.mp4 are macOS only and were not run; push 5 (06-48) runs them",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-25T18:22:07.041Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 18,
    "kind": "unrun-verify",
    "phase": "06",
    "file": "crates/sucrose-sysinfo/tests/macos_media.rs",
    "line": null,
    "description": "06-64: the two reader tests, the player of macos_fixture, now_playing_reaches_a_web_theme and the step macOS media session (Round D) are macOS only and were not run; push 4 (06-66) runs them",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2027-01-01T04:55:22.868Z",
    "resolved_at": "2027-01-01T11:43:17.577Z",
    "milestone": null
  },
  {
    "id": 19,
    "kind": "unrun-verify",
    "phase": "06",
    "file": "apps/sucrose/tests/macos_engines.rs",
    "line": null,
    "description": "06-65: the mouse monitors, the CEF mouse calls, cef_feels_the_mouse_behind_the_desktop, a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option and the raw input checks of macos_main_thread are macOS only and were not run; push 4 (06-66) runs them",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2027-01-01T05:15:08.958Z",
    "resolved_at": "2027-01-01T11:43:17.650Z",
    "milestone": null
  }
]
````

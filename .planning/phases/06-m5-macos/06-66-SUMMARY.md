---
phase: 06-m5-macos
plan: 66
subsystem: platform
tags: [macos, rust, mouse, wkwebview, cef, input-forwarding, settings-default, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-63's media reader, 06-64's now playing, 06-65's mouse monitors and the mouse of a CEF page; 06-54's d_mouse_free"
provides:
  - "Host::send_input of the WebKit engine on macOS, and DesktopSurface::count_as_key"
  - "default_input_type: Mouse Only on a new macOS installation"
  - "sucrose_platform::macos::{wheel_event, unwindowed}: the wheel as one event both web engines take"
  - "Push 4 of Round D: the media reader, now playing and the mouse of both web engines ran on the three hosted Macs"
affects: [06-67, 06-68, 06-69, 06-75]

actuals:
  # chars/4 over the patches of this plan's commits; the files read and the output are not counted.
  tokens: 40300
  tasks: 3
  commits: 12

plan_head_before: 8a7a571ed302cc80c5e94563ce7d86a70093e6e6
plan_head_after: fdaec3cfc0e04fc1f9fb24592ee68b161a201e17

tech-stack:
  added: []
  patterns:
    - "Each package is checked by itself for macOS before a push: a dependency feature that another package turns on hides the missing one"

key-files:
  created: []
  modified:
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/src/os_macos/input.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/examples/macos_fixture.rs
    - crates/sucrose-engine-webkit/Cargo.toml
    - crates/sucrose-engine-webkit/src/host/macos.rs
    - crates/sucrose-engine-webkit/tests/macos_page.rs
    - crates/sucrose-engine-cef/src/browser/window_mac.rs
    - crates/sucrose-config/src/model.rs
    - crates/sucrose-config/src/migrate.rs
    - crates/sucrose-config/tests/migrate.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/macos_engines.rs
    - apps/sucrose/tests/engines.rs
    - crates/sucrose-http/tests/client.rs
    - crates/sucrose-store/tests/reads.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "The wheel of a CEF page on macOS goes through the page's own view as an NSEvent: the pinned CEF loses what its browser host is given"
  - "The 2x test uses Same Duplicate, because Per Display gives a theme to one display only"

requirements-completed: []

coverage:
  - id: D1
    description: "A page in WKWebView feels moves, clicks, a double click, a drag, the right and middle button and the wheel as real events, and no menu of WebKit opens"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "crates/sucrose-engine-webkit/tests/macos_page.rs input checks; apps/sucrose/tests/macos_engines.rs#wkwebview_feels_the_mouse_behind_the_desktop (run 53119116036, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "A hand, a trackpad and Finder's menu: RM-138, RM-140"
  - id: D2
    description: "A CEF page feels the same, the wheel too"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#cef_feels_the_mouse_behind_the_desktop (run 53119116036, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "RM-138"
  - id: D3
    description: "With the desktop option on, a press over a window stays out of the page"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option; macos_main_thread press lands on the desktop (run 53119116036, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "Real programs and the Dock: RM-142"
  - id: D4
    description: "On a 2x display and in one display's part of a Span both engines put the pointer where the person sees it; a release on the other display comes once with the return"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#the_mouse_finds_its_place_on_a_2x_display_and_in_a_span (run 53119116036, macos-latest and macos-15-intel)"
        status: pass
    human_judgment: true
    rationale: "Two real displays: RM-141"
  - id: D5
    description: "A new macOS installation forwards the mouse only; a stored value and a legacy folder keep their meaning"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-config/src/model.rs and tests/migrate.rs, apps/sucrose/src/service.rs (Linux, Windows and the three hosted Macs)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The media reader is built and signed in the app, and now playing reaches a page"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "the_reader_follows_a_player_and_ends_with_the_session, an_unusable_reader_is_reported_once_and_the_page_keeps_its_defaults, now_playing_reaches_a_web_theme (run 53119116036, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "Players of a person: RM-134 to RM-137"
  - id: D7
    description: "The three macOS legs are green in one run"
    verification:
      - kind: other
        ref: "run 53119116036: macos-15-intel success; macos-latest and macos-26-intel failure, see Remaining failures"
        status: fail
    human_judgment: true
    rationale: "Three failures outside this plan's subject remained after the last allowed run"

completed: 2027-01-01
status: complete
---

# Phase 6 Plan 66: The mouse in a WKWebView page, and push 4 on the hosted Macs Summary

**Both web engines feel the mouse behind the desktop on all three hosted Macs, and a page shows what plays there. The third and last allowed run (53119116036) is still red on two legs for three failures outside this plan's subject; they are written down below and flagged for /gsd-debug (Complete rule case 2).**

## Performance

- **Started:** about 2027-01-01T05:23Z
- **Completed:** 2027-01-01, after three CI runs
- **Tasks:** 3 of 3, Task 3 with the gap below
- **Files modified:** 21

## Accomplishments

- A page in WKWebView gets moves, clicks, double clicks, drags, the right and middle button and the wheel as WebKit's own events, without a permission. The surface's window says it is the key window and still cannot become it.
- The wheel works in a CEF page on a Mac. It never arrived there before this plan: the pinned CEF loses it.
- A new Mac installation forwards the mouse only (D-65 (3)).
- On a 2x display and in a Span the pointer is where the person sees it, 0 points off in every check.
- Now playing (06-64) and the built reader (06-63) have their recorded run.

## Task Commits

1. **Task 1** (TDD): `bb598a52` (test), `b7561337` (feat)
2. **Task 2:** `e4a1880c` (test)
- `82273c63` (docs), `4da2966f` (test, from the review)
3. **Task 3, fixes after run 53096052018:** `aace1f40` (fix), `331794b2` (test), `68f119f3` (fix), `1bb47ec1` (fix), `76523e4b` (test), `c26055bb` (test); **after run 53109695936:** `fdaec3cf` (fix)

## Push 4

Three runs, as many as the plan allows:

| Job | 53096052018 (`4da2966f`) | 53109695936 (`c26055bb`) | 53119116036 (`fdaec3cf`) |
|---|---|---|---|
| check (macos-latest, aarch64) | failure, 89 min | failure, 3 min | failure, 103 min |
| check (macos-15-intel, x86_64) | failure, 129 min | failure, 85 min | success, 132 min |
| check (macos-26-intel, x86_64) | failure, 119 min | failure, 68 min | failure, 97 min |
| check (windows-latest, x86_64) | success, 12 min | success, 17 min | success, 10 min |
| check (windows-latest, i686) | success, 11 min | success, 11 min | success, 9 min |
| check (windows-11-arm, aarch64) | success, 11 min | success, 16 min | success, 9 min |
| check (ubuntu-latest, x86_64) | failure, 6 min | success, 16 min | success, 5 min |
| check (ubuntu-24.04-arm, aarch64) | success, 5 min | success, 13 min | success, 5 min |
| deny | success, 2 min | success, 1 min | success, 1 min |
| fmt | success | success | success |

- **53096052018:** the wheel never reached a CEF page (three legs); the 2x test waited for a second renderer that Per Display does not start; on macos-26-intel the tests' player did not answer `player play`; libVLC was silent once at volume 30 on macos-15-intel; on Ubuntu another test took the port that `client.rs` had freed.
- **53109695936:** wasted. The wheel code had moved to sucrose-platform without the AppKit feature `objc2-core-graphics` it needs, so `cargo xtask` did not build, no engine was fetched and everything after failed. The workspace build hides such a gap, because another package turns the feature on.
- **53119116036:** every line this plan names is there on all three legs, and three other tests failed (below).

### What the last run said

| | macos-latest | macos-15-intel | macos-26-intel |
|---|---|---|---|
| `macos_page: input checks passed` | yes | yes | yes |
| `press lands on the desktop` | middle true, menu bar false | the same | the same |
| cef_feels_the_mouse_behind_the_desktop | passed | passed | passed |
| wkwebview_feels_the_mouse_behind_the_desktop | passed | passed | passed |
| a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option | passed | passed | passed |
| the_mouse_finds_its_place_on_a_2x_display_and_in_a_span | passed | passed | not tested on this leg (short set) |
| `input measurement engine=cef` still / moving / MB | 0.8 / 13.4 / 505 | 2.9 / 20.7 / 340 | 1.6 / 14.4 / 337 |
| `input measurement engine=wkwebview` still / moving / MB | 0.0 / 12.2 / 151 | 0.0 / 25.8 / 92 | 0.0 / 22.8 / 85 |
| wheel heard after (CEF / WKWebView) | 2 to 31 ms / 0 to 9 ms | 14 to 39 ms / 1 to 4 ms | 2 to 40 ms / 0 to 4 ms |
| `macos media session (Round D)` | 3 of 3 | 3 of 3 | 3 of 3 |
| `macos media: playing ... ms=` | 121 | 50 | 67 |
| Build the pinned media reader, Build Sucrose.app | success | success | success |
| `macos engine tests (Round C)` | 26 passed, 2 real Mac only, of 28 | the same | 19 passed, 7 not on this leg, 2 real Mac only, of 28 |
| `macos service tests (Round C)` | 22 of 22 | 22 of 22 | 1 failed |
| `macos service tests (Round D, system data)` | 16 of 16 | 16 of 16 | 13 of 13 |
| `macos audio tests (Round D)` | 9 of 9 | 9 of 9 | 7 of 7 |

On each leg both engines heard `{"click": 4, "contextmenu": 1, "dblclick": 1, "mousedown": 5, "mousemove": 17, "mouseup": 5, "wheel": 4}`, `the largest distance 0 points`. The full record is `target/vlog/06-66-ci.txt` (the same as `06-66-ci-53119116036.txt`), not committed.

No leg's flag `mouse_events`, `media_session` or `audio_tap` is closed, so no mouse or media test was left out for the probe's sake. The one part not run on a leg is the 2x and Span test on macos-26-intel (the short set for its minutes).

## Remaining failures (flagged for /gsd-debug)

No further push was made for them in this plan. None is in a test or in code of this plan.

**Settled afterwards (not in this plan's three runs):** `e6a7518e` and `05685c2f`, run 53134326449 (`1161f1a3`): all ten jobs green. The records are `devtools-window-outlives-its-page.md` and `afplay-opens-no-output.md` in `.planning/debug/resolved/`.

**1. macos-26-intel, "macOS service tests on the new engines (Round C)" and "No crash report of Sucrose (macOS)": a CEF renderer with DevTools open crashed while it ended**

```
thread 'open_devtools_reaches_the_web_renderer' panicked at apps/sucrose/tests/portal.rs:2833:9:
the steps ["DevTools closed", "the CEF browser closed", "the renderer stopped"] did not come in this order ([Some(4019), Some(4118), None])
INFO sucrose::supervisor: a renderer exited pid=60031 slot=0 status=signal: 11 (SIGSEGV)
##[error]a crash report of this job: sucrose-2027-01-01-104111.ips
```

A defect of the product, known from run 51877372415 and not wholly fixed by 06-48. With CEF's published symbols the report reads `CefShutdown`, `BrowserManagerService::Shutdown`, `Browser::~Browser`, `TabDragServiceImpl::~TabDragServiceImpl`, a use of freed memory: Chromium's `Browser` of the DevTools window was still there. CEF tells `OnBeforeClose` when the window's page is gone, and the window itself closes in a task of its own afterwards. The other 13 closes with DevTools open in the runs at hand went well.

**2. macos-26-intel, "Test": a player of macOS was not heard**

```
thread 'the_sounding_processes_of_this_mac_are_read_without_a_permission' panicked at crates/sucrose-platform/tests/macos_reads.rs:371:13:
afplay (pid 51073, ended: Ok(None)) has no running output after 10 s; processes and running: Ok((12, 0))
```

**3. macos-latest, "macOS app and system audio (Round D)"**

```
system_audio_allowed_moves_the_page_with_the_sound_of_the_mac: 1 proofs did not hold: [
    "no a band above 0 after the kill within 120 s; last seen: the page holds {\"calls\":1205,...\"highest\":0,...
##[error]macos app and system audio (Round D): the allowed test has 0 passed, not 1
```

2 and 3 look like one thing: `/usr/bin/afplay` started and opened no output. In 3 the service's log shows one tap and no second one in the 120 s; a tap that hears zeros while a program plays is built again within seconds, so Core Audio named no playing program. Likely, not proven: nothing looked at afplay itself in 3. The same test passed in the 13 other readings at hand, on the same image too.

## What was run and what was only read

- **Run on the hosted Macs:** everything of "Push 4".
- **Run in the cloud container (Linux)** on the code of the last commit: rustfmt and clippy for Linux, both Apple targets and Windows, and each package by itself for both Apple targets (50 of 50).
- **The plan's verify of Task 3 as written: exit 1**, at the line that wants the three macOS legs green. The same command without that line exits 0.

## Deviations from Plan

**1. [Rule 1 - Bug] The wheel of a CEF page (`aace1f40`, `1bb47ec1`, files of 06-65).** The pinned CEF cuts the event it is given on a Mac (fixed on CEF's main branch), so the page's own view gets an NSEvent, the same one WKWebView gets. Chosen over an update of CEF, which would be another engine for every OS.

**2. [Rule 1 - Bug] The 2x test shows its page with Same Duplicate instead of per display (`331794b2`).** Per Display gives a theme to one display only.

**3. [Rule 1 - Bug] Files outside this plan:** `crates/sucrose-http/tests/client.rs` and `crates/sucrose-store/tests/reads.rs` (`68f119f3`, a port another test could take), `apps/sucrose/tests/engines.rs` (`c26055bb`, the libVLC volume test waits for the quieter tone as the others do).

**4. The tests' player has a cover of its own (`76523e4b`)** instead of macOS's picture of an app, and shows where it hangs when a command takes more than 12 s. Whether that picture was the cause in the first run is not proven; the player answered on all three legs of the last run.

**5. One more row than the plan names:** RM-143, a picture or a link dragged in a page of WKWebView, from the review.

**6. The record was written by the orchestrator,** as in 06-62.

## For 06-67

- Once the web view takes keys, a focused password field would make WebKit turn on macOS's secure input for the whole Mac, because the surface's window says it is the key window (`updateSecureInputState` in WebKit's `WebViewImpl.mm`).
- Check CEF's own source for the way of a key on a Mac before relying on it: its wheel was broken there.
- The `NO_RAW_INPUT` comment in `apps/sucrose/tests/portal.rs` is out of date since 06-65.

## Known Stubs

None. Keys are not read yet (06-67).

## User Setup Required

None.

## Names later plans rely on

- `sucrose-platform`: `macos::{wheel_event, unwindowed}`, `DesktopSurface::count_as_key`
- `sucrose-engine-webkit`: `Host::send_input`, `PageView`; `sucrose-config`: `default_input_type`
- `macos_fixture`: `input sweep`; `macos_engines.rs`: `feels_the_mouse`, `measure_input`, `hears_of`; rust.yml: the flag `mouse_events` as `SUCROSE_TEST_MOUSE`

## Next

The three failures, before the next push that needs the hosted Macs (06-69, push 5). Real Mac: RM-138 to RM-143. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- The record files and the artifacts under `target/macos-ci/53119116036/` exist; the twelve commits are ancestors of HEAD.
- `requirements-completed` stays empty and `REQUIREMENTS.md` is unchanged.

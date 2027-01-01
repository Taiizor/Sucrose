---
phase: 06-m5-macos
plan: 70
subsystem: platform
tags: [macos, rust, microphone, camera, screen-capture, permissions, cef, wkwebview, tcc, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-61's Permission and PermissionState, 06-67's input step with row, run_tests and shell-clients.txt and the flag shell_rows, 06-69's 35 minute limit of that step, 06-54's d_cef_media, d_wk_media, d_wk_screen and d_tcc_client"
provides:
  - "Permission::{Microphone, Camera} over AVCaptureDevice, may_ask, and no question without a usage text"
  - "media_answer, MediaAnswer, CaptureRequests, MediaReply and the four bits of CEF"
  - "capture_switch, CaptureSwitch, NO_SCREEN_CAPTURE for the screen alone, WebKit's display capture delegate"
  - "The page check capture, one refused and two allowed tests of both engines, and their runs in the input step (not run on a Mac)"
  - "D-093"
affects: [06-71, 06-72, 06-75]

actuals:
  # chars/4 over the diff of this plan's commits; the files read and the output are not counted.
  tokens: 49000
  tasks: 2
  commits: 4

plan_head_before: e55059f864dd985ef7fbfafaaff1ef4a3de89dd1
plan_head_after: 7aa62780e45a3947dad7a8fc881680343f87dd3a
commits: 4

tech-stack:
  added: []
  patterns:
    - "An answer the OS gives on another thread is one atomic value and a wake; the pump reads the state again and answers what waits"
    - "Replies to an engine are taken out of the list under the lock and sent after it is free"

key-files:
  created: []
  modified:
    - Cargo.lock
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/permission.rs
    - crates/sucrose-platform/src/os_macos/permission.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-webkit/src/host.rs
    - crates/sucrose-engine-webkit/src/host/macos.rs
    - crates/sucrose-engine-webkit/tests/macos_page.rs
    - apps/sucrose/tests/macos_engines.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md

key-decisions:
  - "The made-up device switch is handed to CEF without a value; with the value 1 Chromium makes no fake camera"
  - "The input step keeps its 35 minutes; with the three tests it is estimated at under 25, not measured"
  - "D-093: every page may ask for the microphone and the camera; the screen stays refused"

requirements-completed: []

coverage:
  - id: D1
    description: "A media request of CEF is answered by its bits and the two states, macOS is asked once per device, a closed browser leaves nothing waiting, and nothing is asked without a usage text"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/browser.rs: a_media_request_is_answered_by_its_bits_and_the_permissions, two_requests_before_the_answer_ask_once_and_both_are_answered, a_closed_page_leaves_no_request_waiting; crates/sucrose-platform/src/permission.rs#a_program_without_the_usage_text_is_refused_and_not_asked (Linux)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The page script takes the screen alone, and the best switch WebKit has closes it"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-webkit/src/host.rs: the_first_script_takes_the_screen_away_and_leaves_the_devices, the_best_switch_there_is_closes_the_screen (Linux)"
        status: pass
    human_judgment: false
  - id: D3
    description: "A page of CEF gets the microphone or the camera when macOS says yes, and never the screen"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_refused_capture_leaves_the_wallpaper_running, perm_allowed_capture_reaches_a_page_on_cef, cef_asks_the_person_nothing"
        status: unknown
    human_judgment: true
    rationale: "Not run: the macOS code is compiled by the lint alone until push 6 (06-72)"
  - id: D4
    description: "The same in WKWebView, with the screen closed by a switch, a delegate and a script"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "crates/sucrose-engine-webkit/tests/macos_page.rs (part capture); apps/sucrose/tests/macos_engines.rs#perm_allowed_capture_reaches_a_page_on_wkwebview"
        status: unknown
    human_judgment: true
    rationale: "Not run before push 6; WebKit's private names were read in its sources, not called"
  - id: D5
    description: "The input step refuses, runs one test, allows and runs the others, with the lines of a short leg and of an image without rows"
    verification:
      - kind: other
        ref: "bash -n of the two changed steps; the input step run with stand-ins for cargo, sqlite3, sudo and sleep (full, short, no rows, no device, a failing test)"
        status: pass
    human_judgment: true
    rationale: "The workflow has not run"
  - id: D6
    description: "D-093, the addenda of D-083 and D-084 and the five FEATURES rows"
    verification:
      - kind: other
        ref: "the static part of the plan's verify of Task 2 (without the time limit)"
        status: pass
    human_judgment: true
    rationale: "Only that the texts are there was checked by a program"
  - id: D7
    description: "A real microphone and camera, macOS's question, its marks and a refusal by a person"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Nobody answers a dialog on a hosted image: the rows of 06-72 in 06-REAL-MAC.md (backstop)"

duration: 25min
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 70: Microphone, camera and the screen in web pages Summary

**On macOS every page of CEF and of WKWebView may now ask for the microphone and the camera, and the screen stays refused in both. No Mac has run any of it.**

## Performance

- **Duration:** about 25 min
- **Started:** 2027-01-01T13:45Z
- **Completed:** 2027-01-01
- **Tasks:** 2 of 2
- **Files:** 12 modified

## Accomplishments

- CEF: the handler answers by `media_answer`. A granted request is continued with its own bits, a refused one cancelled. While macOS's question is open the request waits in `CaptureRequests`; `do_work` answers it; `close` refuses what is left.
- macOS: `authorizationStatusForMediaType` and `requestAccessForMediaType` for the two devices. A program without the usage text refuses and asks nobody.
- WKWebView: the delegate grants both devices. The screen capture switch is set off, else the switch of all media devices, each looked up first. The private display capture method answers deny. The script replaces `getDisplayMedia` only.
- The page check `capture`, three runner tests, their rows in the input step, D-093 and the FEATURES rows.

## Task Commits

1. **Task 1** (tracer, TDD): `b61a09e5` (test), `cd96e28d` (feat)
2. **Task 2** (TDD): `919a2a5b` (test), `7aa62780` (feat)

**RED:** against stubs, the four new tests of Task 1 and the two of Task 2 failed at their assertions. `the_media_bits_are_the_ones_of_cef` needs CEF, so it was not seen failing; it was first compiled by the lint. The GSD RED classifier reads no `cargo test` output and was not run.

Stop S was not met (d_wk_screen `gone`, d_cef_media `screen:refused`), and d_cef_media has no `no-call` or `open`, so both engines were built.

## What was run

All on Linux (this container). Nothing ran on a Mac or on Windows.

- `cargo test --workspace --locked` on `7aa62780`: 4897 passed, 0 failed, 97 ignored.
- Lint of all systems (rustfmt, clippy for Linux, both Apple targets and Windows) on `7aa62780`: all `ok`.
- `single.sh`, every package by itself for macOS: 50 of 50 `ok`.
- `Cargo.lock`: 988 packages, as before; only the list of `sucrose-platform` grew (`objc2-av-foundation`).
- `bash -n` of the changed steps of rust.yml, and the input step with stand-ins.

### The plan's verify commands

- **Task 1, as written:** exit 1. It ends at the ok line of `the_media_bits_are_the_ones_of_cef`, which Linux cannot have, because the crate builds no CEF there. The lint compiles that test for Windows and macOS.
- **Task 1 without that name:** exit 1 at the package count 985 (there are 988 since quick task 261231-xbv). With 988: exit 0.
- **Task 2, first command as written:** exit 1 at the assertion `the ending without a device, or the limit`, because the step has 35 minutes (06-69). With that one assertion reduced to the ending: exit 0.
- **Task 2, the Docker check:** its cargo commands run natively with stand-ins for the Apple C compilers: exit 0, 7 `Finished` lines, rustc 1.100.1.
- The three greps of each task's acceptance criteria: all at least 1.

## What push 6 (06-72) has to show

- **Page test, three images:** `capture screen page=refusing frame=gone mediaDevices=there`, `capture made-up devices audio=live video=live delegate=asked`, `capture checks passed`.
- **`cef_asks_the_person_nothing`:** the screen `NotAllowedError`, the three dialogs as before.
- **`perm_refused_capture_…`:** CEF `NotAllowedError` for both. WKWebView `no mediaDevices` or `NotAllowedError` on the full legs; macos-26-intel says `not asked on this leg (short set)`. No question window.
- **`perm_allowed_capture_…_cef`:** first `microphone device=real`, `camera device=none` (expected from d_cef_media). With made-up devices `audio-live`, `video-live`, both, two and the same-origin frame live; the other origin `NotAllowedError`, then live with `allow`; the screen refused twice; the Gif page `audio-live+video-live`.
- **`perm_allowed_capture_…_wkwebview`** (full legs): `microphone device=real`, which d_wk_media says both images have; `camera device=none`; the screen line `NotAllowedError devices undefined`.

## What to suspect first if it does not

1. **`capture` in the page test shows `devices=missing`.** The switches set on `webView.configuration().preferences()` do not reach the live view. Apple shares the preferences object with the copy, but this was not seen here.
2. **CEF answers `NotFoundError` for the made-up camera.** The switch did not reach Chromium's capture process. Look at the `chromium switches` line of the renderer's log.
3. **CEF's real microphone is `NotReadableError` or `NotAllowedError`.** CEF's helper opens the device as a client of its own; then its path joins `shell-clients.txt`.
4. **The log says `the program has no usage text for this device`** in an allowed test. The row of the runner agent did not count for `AVCaptureDevice` in the renderer.
5. **The empty frame answers something else than `NotAllowedError` or `InvalidStateError`.** The test accepts both: Chromium wants a gesture in the frame before it asks the handler. Which one came is printed; only `NotAllowedError` shows that the handler refused the frame's request.
6. **WKWebView says `no answer`.** WebKit holds the request of a page it counts as hidden.
7. **The Gif part finds no page on the developer port.** A new renderer plays it; the old one has to be gone first.
8. **A renderer of WKWebView ends at its start** in a debug build: an argument type of `display_capture` or of a `msg_send!`. Read against `WKPreferencesPrivate.h` and `WKUIDelegatePrivate.h` of safari-7621 and safari-7624.

## For 06-72

- The usage texts are still missing from `Sucrose.app`; until then the app refuses. The deferred entry about the usage text is closed with push 6.
- **Rows for 06-REAL-MAC.md:**
  - A voice-reactive Web theme on each engine: does the question come only when the page asks, in Sucrose's name, once? Does the theme then react?
  - The same for a camera, with the green and orange marks.
  - Refuse: the wallpaper runs, no note. Then allow in System Settings: does it work without starting Sucrose again?
  - Change the wallpaper while the question is open, then answer.
  - A WKWebView wallpaper covered by windows asks: does the request wait and go on once uncovered?
  - A page that asks for the screen: refused, and no Screen Recording question of macOS.
  - CEF in `Sucrose.app`: does its helper need a permission or a usage text of its own?
  - The log holds none of the two `this WebKit has no switch` warnings.

## Deviations from Plan

**1. [Rule 1] The made-up device switch has an empty value, not `1`** (`macos_engines.rs`). Chromium 156 reads the value as the configuration of its fake video devices (`ParseFakeDevicesConfigFromOptionsString`); `1` returns early with an empty list, so no camera. The probe passed the switch bare. Read in the source, not run. `7aa62780`.

**2. [Rule 3] The download handler of CEF is made on demand** (`browser.rs`). The client needed the permission handler as a field, and an eighth argument fails clippy. The handler keeps nothing. `cd96e28d`.

**3. [Rule 3] Beside the plan's names:** `MediaReply`, `Answered`, `Taken`, `CaptureRequests::hearer`; `objc2-foundation` feature `NSBundle`.

**4. [Rule 1] Test details the plan did not name:** the CEF screen request of an empty frame accepts `InvalidStateError` too; after the Gif theme the new renderer is looked up; the page check decides its closed branch with `capture_switch`, so a WebKit without the screen switch is checked for missing devices (and then fails the step's list, which wants the two open lines).

**5. The input step keeps 35 minutes** (the orchestrator's decision), against the plan's verify line of 20.

**Total deviations:** 1 bug of the plan fixed, 1 blocking change, names, test details and the limit. No product behavior beyond the plan.

## Issues Encountered

None that stayed.

## Left open

- In a build folder where macOS granted one of the two devices only, WebKit may ask for the other without a usage text, which macOS answers by ending the program. Sucrose cannot stand between WebKit and that question without closing the granted device too. Not tried. `Sucrose.app` has both texts from 06-72.
- `sucrose-platform` now links AVFoundation, so every program that links it does on macOS, the Portal included. No memory figure was measured.

## Known Stubs

None.

## User Setup Required

None.

## Names later plans rely on

- `sucrose-platform`: `Permission::{Microphone, Camera}`
- `sucrose-engine-cef::browser`: `media_answer`, `MediaAnswer`, `CaptureRequests`, `MediaReply`, `DEVICE_AUDIO_CAPTURE`, `DEVICE_VIDEO_CAPTURE`, `DESKTOP_AUDIO_CAPTURE`, `DESKTOP_VIDEO_CAPTURE`
- `sucrose-engine-webkit::host`: `capture_switch`, `CaptureSwitch`
- Log lines: `a page gets the microphone or the camera requested=…`, `a page asked for the microphone, the camera or the screen, which is refused requested=…`, `a page gets the camera or the microphone kind=…`, `a page asked for the picture of the screen, refused`, `the program has no usage text for this device…`
- `macos_engines.rs`: `capture_stage`, `answered`, `counts_on`, `made_up_devices`
- D-093

## Next

06-71, then 06-72 with push 6. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: the 12 modified files and this summary are there.
- Commits: `b61a09e5`, `cd96e28d`, `919a2a5b`, `7aa62780` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` gives no errors (7 deliverables).
- `requirements-completed` stays empty; `STATE.md`, `ROADMAP.md` and `REQUIREMENTS.md` are unchanged.

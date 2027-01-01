---
phase: 06-m5-macos
plan: 67
subsystem: platform
tags: [macos, rust, keyboard, event-tap, input-monitoring, cef, wkwebview, input-forwarding, tcc, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-65's mouse monitors and register_raw_input, 06-66's mouse of both web engines and DesktopSurface::count_as_key, 06-61's Permission and PermissionState, 06-54's d_tcc_client and d_keys_newproc"
provides:
  - "input::{KeyStroke, KeyModifiers, StrokeKind, InputEvent::KeyStroke, InputEvent::is_key} and keys_mac.rs (the Mac's keys as values, tested on every OS)"
  - "KeyTap, a listen-only event tap made only while macOS grants Input Monitoring"
  - "Permission::InputMonitoring with its question, and wait_for_answer"
  - "Keys in CEF and in WKWebView pages on macOS, with the keyboard focus inside the engine"
  - "The step 'macOS input and capture tests (Round D)' with row and run_tests, shell-clients.txt, the flags shell_rows and key_events, three perm_ tests (none run yet)"
affects: [06-68, 06-69, 06-70, 06-72, 06-75]

actuals:
  # chars/4 over the diff of this plan's commits; the files read and the output are not counted.
  tokens: 43000
  tasks: 2
  commits: 4

plan_head_before: 1161f1a3fda485ac5c63717c15a1dc91d09cf0fd
plan_head_after: 6538f9ae066c430ea8394afc52c9a50053c73a64
commits: 4

tech-stack:
  added: []
  patterns:
    - "A key prints what it did and nothing of itself, so no log call or panic message can carry it"
    - "A test that types says which fields differ, never their values, and posts through Fixture::send_unprinted"

key-files:
  created:
    - crates/sucrose-platform/src/keys_mac.rs
  modified:
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/input.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/permission.rs
    - crates/sucrose-platform/src/os_macos/input.rs
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/src/os_macos/permission.rs
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/examples/macos_fixture.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-cef/src/browser/window_mac.rs
    - crates/sucrose-engine-webkit/src/host/macos.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/tests/macos_engines.rs
    - apps/sucrose/tests/common/macos.rs
    - apps/sucrose/tests/portal.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md

key-decisions:
  - "A held key arrives as repeated presses with event.repeat false on both engines, as on Windows: CEF never marks a repeat, so WebKit is not told either"
  - "The keyboard focus is given again whenever the page's view is no longer the first responder, checked at each key"
  - "The release of a dead key is left out with its press"
  - "The wait for macOS's answer about Input Monitoring ends early on a grant only"
  - "The surface window takes a key the page did not take, so WebKit's resend of it sounds no alert"

requirements-completed: []

coverage:
  - id: D1
    description: "The key codes, modifiers, characters and dead keys of macOS as values, the redacted Debug, the rules of a key and the wait for an answer"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/keys_mac.rs: the_keys_of_an_apple_keyboard_have_their_windows_codes, a_dead_key_is_skipped_and_a_modifier_is_not, a_key_with_more_than_one_unit_types_nothing, arrows_and_function_keys_keep_their_code_points (Linux)"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/input.rs: a_key_stroke_prints_whether_it_went_down_and_nothing_else, a_key_stroke_follows_the_rules_of_a_key; permission.rs: an_answer_is_waited_for_step_by_step_and_not_for_ever (Linux)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Keys are read only where macOS grants Input Monitoring, through a tap that only listens"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_refused_keys_stay_out_of_every_page"
        status: unknown
    human_judgment: true
    rationale: "Not run: the macOS code is compiled by the lint alone until push 5 (06-69)"
  - id: D3
    description: "Keys typed with the pointer over a wallpaper reach its page on CEF and on WKWebView, and nothing Sucrose writes holds them"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_keys_reach_a_page_on_cef, perm_keys_reach_a_page_on_wkwebview"
        status: unknown
    human_judgment: true
    rationale: "Not run before push 5; other layouts, an external keyboard, secure input and the switch in System Settings need a real Mac"
  - id: D4
    description: "The runner step refuses, runs one test, allows and runs the others, with tccd started anew after each change of a row"
    verification:
      - kind: other
        ref: "the plan's verify of Task 2; bash -n on the three changed steps; a local run of the new step with stand-ins for cargo, sqlite3 and sudo (full, short, closed keys, no rows, a failing test, a failing build)"
        status: pass
    human_judgment: true
    rationale: "The workflow has not run"
  - id: D5
    description: "The two restore tests keep their classic folders to the mouse, and the now playing test prints what the reader's perl costs"
    verification:
      - kind: other
        ref: "clippy of the sucrose test targets for the four systems"
        status: pass
    human_judgment: true
    rationale: "The restore tests skip themselves on Linux; the perl measurement exists on macOS only"

duration: 25min
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 67: The keyboard of the Mac in a page Summary

**A Web or Url wallpaper on macOS is now given the keys typed while the pointer is over it, on CEF and on WKWebView, through a listen-only event tap that exists only where macOS grants Input Monitoring. No Mac has run any of it.**

## Performance

- **Duration:** about 25 min
- **Started:** 2027-01-01T11:59Z
- **Completed:** 2027-01-01
- **Tasks:** 2 of 2
- **Files:** 19 (1 new)

## Accomplishments

- `keys_mac.rs`: Chromium's table of key codes, the modifiers, the stroke of one event and the reader that keeps a dead key out. `KeyStroke` prints its kind only.
- `KeyTap` on the main run loop, made by `register_raw_input` while `IOHIDCheckAccess` says granted, else one info line. It is turned on again when macOS turns it off.
- CEF gets `CefKeyEvent`s, WKWebView gets NSEvents; each page gets the keyboard focus inside its engine before its first key.
- `Permission::InputMonitoring`, asked by nobody yet (06-68).
- Two runner tests with the grant and one without, their step, and the matrix flags `shell_rows` and `key_events`.

## Task Commits

1. **Task 1** (tracer, TDD): `1dc791f9` (test), `7626a2b8` (feat)
2. **Task 2:** `651d01d0` (test), `6538f9ae` (test: one measured line)

**RED:** against stubs, the 7 new tests failed at their assertions (300 passed, 7 failed). **GREEN:** 307 passed. The GSD RED classifier reads no `cargo test` output and was not run.

Tracer: `human_verify_mode` is `end-of-phase` and the verify is automated only. It was run again on `7626a2b8` (exit 0) before Task 2.

## What was run

- **Linux (this container):**
  - `cargo test --workspace --locked` on `651d01d0`: 4867 passed, 0 failed, 97 ignored. `6538f9ae` changes macOS test code only.
  - The plan's verify of Task 1 and of Task 2 as written: exit 0, again on `6538f9ae`.
  - The cargo calls of the plan's Docker check, run natively with stand-ins for the Apple C compilers: 7 `Finished` lines, rustc 1.100.1.
  - Lint of all systems (rustfmt, clippy for Linux, both Apple targets and Windows): clean.
  - Each package by itself for macOS (`single.sh`), after the manifest change: 50 of 50.
  - `Cargo.lock` unchanged.
  - The new step's shell with stand-ins, and the script of the typing page in Node.
- **Not run:** anything on a Mac or on Windows. The two restore tests of `portal.rs` skip themselves on Linux.

## What push 5 (06-69) has to show

- **Refused** (`perm_refused_keys_stay_out_of_every_page`): on both engines `keys are not read ... state="denied"`, `keyboard=false`, mouse moves in the page, `keys=0 characters=0`, no question of macOS.
- **Granted** (the two `perm_keys_…` tests): `keyboard=true`, 33 keys in the page as listed in `everything_heard`, the field holding the word and then `hhhh`, `!` and `e`, `document.hasFocus()`, the word in no file, and with Keyboard Only the first key.
- **Printed, not asserted:** `the arrow moved the caret: <bool>` for each engine, `keys measurement engine=cef`, `macos media measurement perl`.

The tests collect every difference of a run before they fail, and name fields, never values.

## What to suspect first if it does not

1. **`input access=false` in the refusing test.** The row of PostEvent does not count for the fixture while Accessibility is refused. Then, as the plan says: Accessibility stays at 2 for the refusal, and the test has to accept a state `granted` (print `state=granted`, prove no refusal). The test wants `denied` today.
2. **No key at all with the grant.** The tap hears nothing or `IOHIDCheckAccess` says otherwise than the row: the renderer's log line says which.
3. **Wrong `key` for Shift with 1, or a `´` or `é`.** The fixture's event sets its flags after it is made, and NSEvent in the renderer may read other characters from a posted event than a keyboard's; the dead key rule relies on `characters` being empty.
4. **The field of WKWebView stays empty while the keys arrive.** WebKit asks the input context of the view for a focused text field, and the renderer is never the active app. The change: override `_web_superInputContext` in `PageView` to answer nil, so WebKit takes the keyboard layout's commands (`collectKeyboardLayoutCommandsForEvent`). That gives up input methods, which a wallpaper does not need. It is a private selector, present in the two WebKit sources at hand.
5. **CEF's arrow does not move the caret.** `SendKeyEvent` goes past AppKit's key bindings, so editing keys (arrows, Delete) may not edit a text field. Keys would then have to go to the page's view as NSEvents, as the wheel does.
6. **`hasFocus` false on CEF.** `set_focus(1)` did not make the page's view the first responder.

## Secure input, not solved (for 06-69's rows)

A focused password field inside a wallpaper page is expected to turn on macOS's secure event input for the whole session: Chromium does it for an active text input (`SetTextInputActive`), WebKit in `updateSecureInputState`, because the surface's window says it is the key window. The tap then hears nothing, and other programs' hot keys and text tools stop, for as long as the page holds the focus. Read in the sources, not seen.

No small and sure way was found. The renderer cannot answer "key window" to one caller and not to another. Giving the focus back when the pointer leaves does nothing on a Mac with one display, and giving it back after each key would blur the page between keys. A script that blurs password fields would change what pages do and is untested.

A page can get there only where Input Monitoring is granted and the keyboard is on, after a first key (that is when Sucrose gives the focus).

**What a real Mac row should look at (next free id RM-144):**
- A Url wallpaper with a password field: click it, type over it. Does `ioreg -l -w 0 | grep SecureInput` name a Sucrose process, do other programs' hot keys stop, and do they come back when the wallpaper is changed or closed?
- Typing into a wallpaper page that ignores the key makes no alert sound (WKWebView).
- Backspace and the arrows in a text field of a CEF and of a WKWebView wallpaper.
- Dead keys on another layout, an external keyboard, and what the switch in System Settings does to a running Sucrose.

## For 06-68

- `request_permission(InputMonitoring)` calls `done(true)` within about a second of a grant, and `done(false)` only after 120 s, also when the person refused at once.
- A renderer reads the answer once, in `register_raw_input`. A grant needs a new renderer, and by `d_keys_live: stale` in effect a new start of Sucrose.
- The step that allows writes Input Monitoring, Accessibility and PostEvent for the runner agent, so the Round D steps before the input step run with them granted. The input step leaves ListenEvent and Accessibility at 2.
- A new test of the input step goes in with `row` and `run_tests`; only a name beginning with `perm_keys_` may say `left out on this image`.

## Deviations from Plan

**1. [Rule 2] The surface window swallows `keyDown:`** (`os_macos/surface.rs`, not in the plan). WebKit sends a key the page did not take again through the application; at the end of the responder chain AppKit would sound its alert at every such key. Read in WebKit's source, not heard. `7626a2b8`.

**2. [Rule 1] A dead key's release is left out too** (`KeyReader`, beside `stroke`). Otherwise the page could get a release without its press, and Windows skips both. `7626a2b8`.

**3. [Rule 1] A released modifier's flag is not held in its stroke.** Both engines tell a release from a press by the flag; with both Shift keys down, releasing one would else read as a press. `7626a2b8`.

**4. [Rule 1] A key that types more than one unit** gets one of AppKit's function code points as its unmodified character for CEF (`engine_characters`), because CEF takes a key with neither character for a modifier. `7626a2b8`.

**5. [Rule 3] Files beside the plan's list:** `examples/macos_fixture.rs` (`input key … repeat`, modifiers as a change of the flags), `tests/common/macos.rs` (`send_unprinted`, so no test output names a key), a doc comment in `engine-cef/src/browser.rs`.

**6. [CLAUDE.md] `docs/FEATURES.md`** got its macOS sentences with the code.

**7. Small choices beyond the plan:** the step writes path rows for the tests' programs where they exist (they count on no image at hand), copies the scratch logs of the keyboard tests into the app evidence, and counts passes with `awk`, because a `grep` without a match would have ended the step before the rows that follow.

**Total deviations:** 4 auto-fixed (1 missing critical, 3 bugs), 1 blocking set of files, one doc and the small choices. No scope beyond the keyboard.

## Issues Encountered

None that stayed.

## Known Stubs

None.

## User Setup Required

None.

## Names later plans rely on

- `sucrose-platform`: `input::{KeyStroke, KeyModifiers, StrokeKind, InputEvent::KeyStroke, InputEvent::is_key}`, `KeyStroke::{typed, engine_characters}`, `Permission::InputMonitoring`
- Log lines: `keys are not read: macOS has not allowed Input Monitoring state=denied|not-asked`, `raw input registered mouse=… keyboard=…` (keyboard as read)
- `macos_fixture`: `input key <code> down|repeat|up <flags>`; `Fixture::send_unprinted`
- `macos_engines.rs`: `keys_open` (`SUCROSE_TEST_KEYS`), `post_key`, `tap_key`, `typing`, `typing_page`, `holds_no_word`, `Stage::launch_logging`
- rust.yml: `row`, `run_tests`, `$RUNNER_TEMP/shell-clients.txt`, `shell_rows`, `key_events`

## Next

06-68 (asking for the permission), then push 5 in 06-69. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: `keys_mac.rs` and this summary found.
- Commits: `1dc791f9`, `7626a2b8`, `651d01d0`, `6538f9ae` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` gives no errors (5 deliverables).
- `requirements-completed` stays empty and `REQUIREMENTS.md` is unchanged.

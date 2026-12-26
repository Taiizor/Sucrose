---
phase: 06-m5-macos
plan: 53
subsystem: testing
tags: [macos, ci, probe, nsevent, cgeventtap, accessibility, wkwebview, cef, tcc, system-settings, swift]

requires:
  - phase: 06-m5-macos
    provides: "06-52: the job round_d, its helpers in round-d.sh and the last check nobody was asked for; round-d-facts/d-input-permissions.md"
provides:
  - "xtask/data/macos-probe/RoundDInput.swift: mouse, post, keys, focus, page, capture, languages, pane"
  - "Check `media` of RoundCCef.mm: a CEF permission handler and a page that asks for the microphone, the camera and the screen"
  - "Steps of round_d that run them on the four hosted images"
affects: [06-54, 06-61, 06-62, 06-65, 06-66, 06-67, 06-68, 06-69, 06-70, 06-71]

actuals:
  tokens: 19800
  tasks: 3
  commits: 5
plan_head_before: 877921048145d1278abea60b29141fa697806ee4
plan_head_after: 856c505b54c7e082ba845d59bb6420fe9be7ed42
commits: 5

tech-stack:
  added: []
  patterns:
    - "One program per permission client: round-d-input is bundled as ProbeI.app and ProbeE.app, so their rows never reach ProbeD.app"

key-files:
  created:
    - xtask/data/macos-probe/RoundDInput.swift
  modified:
    - .github/workflows/macos-probe.yml
    - xtask/data/macos-probe/RoundCCef.mm

key-decisions:
  - "The key tap reads an event only when it carries the probe's mark; the posted mouse events carry it too"
  - "The CEF run with made-up devices stands after the rows are allowed again, so that it does not measure a refusal"
  - "ProbeE.app has en.lproj beside de, zh-Hans and nb and CFBundleDevelopmentRegion en, like the planned product bundle"

requirements-completed: []

coverage:
  - id: D1
    description: "Mouse monitor, keyboard taps around a grant and desktop focus around a grant"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "first <automated> command of 06-53-PLAN.md, exit 0; bash -n on every step script of round_d"
        status: pass
    human_judgment: true
    rationale: "The Swift program is not compiled and no step has run on a Mac; both happen first at push 1 (06-54)"
  - id: D2
    description: "A web view behind the desktop, its capture, the System Settings panes and the bundle languages"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "second <automated> command of 06-53-PLAN.md, exit 0"
        status: pass
    human_judgment: true
    rationale: "Not compiled and not run; first at push 1 (06-54)"
  - id: D3
    description: "A CEF page asks for the microphone, the camera and the screen"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "third <automated> command of 06-53-PLAN.md, exit 0"
        status: pass
    human_judgment: true
    rationale: "RoundCCef.mm is not compiled and not run; first at push 1 (06-54)"

duration: 8 min
completed: 2026-12-26
status: complete
---

# Phase 06 Plan 53: Probe of input, desktop focus, page capture, panes and languages Summary

**The job round_d now asks the four hosted Macs what a program gets of mouse, keyboard and desktop focus, what a WKWebView and a CEF page behind the desktop get and can capture, where the System Settings addresses lead and which language a bundle is shown in. None of it has been compiled or run on a Mac yet.**

## Performance

- **Duration:** about 8 min
- **Started:** 2026-12-26T17:28:25Z
- **Completed:** 2026-12-26T17:36:25Z
- **Tasks:** 3 of 3
- **Files:** 3

## Task Commits

1. **Task 1: mouse, keyboard and desktop focus** (tracer) - `d667a0ee` (feat)
2. **Task 2: the page behind the desktop, its capture, the panes and the languages** - `cf3bcd4b` (feat)
3. **Task 3: a CEF page that asks for a device and for the screen** - `e0e16b3e` (feat)

Also: `8f40a227` (docs, the workflow's header comment) and `856c505b` (fix, only the private setter the round names).

## What was run and what was not

Run on this machine:

- The three `<automated>` commands of the plan: exit 0, again after the last change of the file each one reads.
- `bash -n` on every step script of round_d.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -j 3 -- -D warnings`: exit 0.

Not run: the Swift and Objective-C++ programs (not even compiled), any macOS command, the step helpers, the Linux container's clippy and `cargo test` (no Rust changed). No app was started, no event was posted and no permission database of this machine was touched.

## Time limits

The step limits of round_d now add up to **89 minutes**: 44 of 06-52 and 45 of this plan (3, 1, 2, 3, 3, 2, 4, 4, 2, 8, 4, 2, 7). The job's limit stays 60, so **the ceilings do not fit under it** with the about 8 minutes of 06-54; the CEF build alone made that impossible. A step limit only bounds a hung step. My estimate of the real time of this plan's steps is 10 to 17 minutes (the waits written into the steps, and the 85 to 254 s Round C measured for the wrapper); nothing was measured. If a leg runs into 60 minutes, the steps at the end are lost first: CEF, then the tap nobody was asked for.

A push of these commits starts **macOS probe** and **Rust** (its filter holds `xtask/**`).

## Names later plans rely on

- Program `$RUNNER_TEMP/round-d-input`; ProbeI.app (`dev.sucrose.ProbeI`) and ProbeE.app (`dev.sucrose.ProbeE`).
- Checks `mouse <s>`, `post <words>`, `keys <s>`, `focus <s>`, `page plain|key`, `capture on|off`, `languages`, `pane <name>`. Words of `post`: `move`, `click`, `rightclick`, `drag`, `wheel`, `key <code> [shift|option|command|control]`, `wait`, `window <owner>`, `beside <owner>`, `list <owner>`; a coordinate is a number, `mid`, `end` (with +n or -n) or `here`.
- `round-c-cef media <side bundle> <page> [made-up]`, profile `cef-cache-media`; `$RUNNER_TEMP/round-d-cef.sh` with `SIDE`, `HELPER_APP`, `write_plist`, `lay_out_helper`, `end_helpers`.
- `check` of round-d.sh now also exports `ROUND_C_PARTIAL`.
- Steps: "Compile the input program", "Make ProbeI.app", "Check: the mouse without a permission", "Check: the keys around a grant", "Check: desktop focus around a grant", "Check: a page behind the desktop", "Check: what a page can capture", "Check: the panes of System Settings", "Check: the languages of a bundle", "Download CEF and build its wrapper", "Compile the CEF program", "Lay out the CEF side bundle", "Check: a CEF page asks for a device". The place for 06-54's steps is still the comment before the last check.
- Added by the review: helper `up <label> <key>` in round-d.sh (waits until a check in the background has written that fact); `front` per second in `mouse` and `keys`; `privacy_page_only` in `pane`; the words `dragmove` and `drag` in `trusted`, where `mousemove` is now a move without a button.
- **For 06-66:** WebKit fills `buttons` of a mouse event from the real mouse (`[NSEvent pressedMouseButtons]`), not from the event handed to the view. Its drag test expects `buttons` 1 while no real button is down: the page sees `buttons` 0 there, and `which` 1 from the event itself.
- Files of the artifact: `compile-round-d-input.log`, `devices.log`, `desktop-before-click.png`, `desktop-after-click.png`, `pane-<name>.png` (and `pane-start.png`).

## Where 06-54 reads each verdict

| Key | Objects in round-d.jsonl, lines in facts.log |
|---|---|
| d_mouse_free, d_mouse_where | check `mouse`: `moved`, `down`, `wheel`; `where` (desktop, window, dock, menubar, outside) |
| d_keys_live | first `keys` object: `rows` (`first` and `fresh` per second) beside the facts "keys: the Input Monitoring row is written from <epoch> on" and "keys: tccd answers again, with the row, at <epoch>"; `front`; `first_tap_made` |
| d_keys_newproc | second `keys` object: `first_total` |
| d_focus_desktop, d_focus_window, d_focus_live | first `focus` object: `rows` beside the "focus: ..." facts with their epochs |
| d_wk_input | the two `page` objects: `trusted`, where `mousemove` is a move and `dragmove` with `drag` a drag (also `page`, `context_menus_begun`, `has_focus`) |
| d_wk_screen | `capture off`: `page_types.getDisplayMedia` and `.frameGetDisplayMedia`; `screen_switch` |
| d_wk_media | `capture` objects: `page_audio`, `page_video`, under the two marks, where "no device (<name>)" is a missing device; `media_responds` must be true |
| d_cef_media | `media` objects: `audio`, `video`, `desktop`, `display`, each with `bits`, `answer`, `page` |
| d_panes | `pane` objects: `title` beside the one of `pane start`; `privacy_page_only` true means that the list did not open; the pictures |
| d_reveal | fact "reveal desktop: ..."; the `list Finder` windows before and after in the `post` object |
| d_lproj | `languages` objects: `preferred_localizations`, `further_names` |

## Deviations from Plan

**1. [Rule 3 - Blocking] More words for `post`**
- Key modifiers (shift with a digit and the dead key need them), and `window`, `beside`, `list`, `rightclick`, `mid`, `end`, `here`, because the job does not know the image's screen size or where windows stand. Command W closes the Finder window.

**2. [Rule 2 - Missing] So that a check cannot stay stuck or mislead**
- WebKit's context menu runs a loop of its own, so it is closed from a timer and the right click comes last.
- The third CEF run has the rows allowed again; with them refused it would have measured the refusal.
- `page` also sends a second mouse move; `capture` also prints the AVCaptureDevice states (read only) and whether WebKit sees the two delegate methods.

**3. [Rule 2 - Missing] The language bundle and the pane baseline**
- ProbeE.app also has en.lproj and CFBundleDevelopmentRegion en (06-UI-SPEC: English is the fallback), so "(ca)" shows what the product would.
- `pane start` opens System Settings with no address, to compare titles.

**4. [Rule 1 - Bug] An unnamed private function**
- The first version of `capture` read WebKit's `_screenCaptureEnabled`; 06-CONTEXT D-65 (2) names the setter only. Removed in `856c505b`.

**5. Docs kept true**
- The workflow's header comment now describes this plan's part of round_d (`8f40a227`).

**Total deviations:** 4 auto-fixed, 1 comment update. No file outside the plan's three.

## Post-execution review

Ten findings, all applied, one of them differently. The programs were type-checked and the steps, words and page scripts run on Linux against stand-ins, before and after. Nothing has run on a Mac.

- `0f61724f`: "rightclick here" lacked a coordinate, so no click, drag or wheel was ever posted; the desktop now comes first, with the Finder in front.
- `8b5bda53`: `buttons` is 0 for events handed to the view, so a drag never counted, and a press looked like a hover and a move. The review's hover rule still counted the `mouseover` that WebKit sends before the `mousedown`; hover counts only at a move without a button.
- `96b1ea13`: WebKit names a missing device OverconstrainedError. `f4065e17`: the keys start when the tap exists and with the Finder in front.
- `236c472f`: up to 8 s more for a pane, also for one that first shows Privacy & Security.
- `f6b66811`: 60 s instead of 40, because `grant` now waits for tccd (06-52). `7f987f26`: a step no longer ends red when there is no question to end.
- Third look (`c02a92f8`, runs at push 2): `focus` now also reads the main window, the front flag, the desktop, the focus of the whole system and the Finder's notifications, and its last process goes through two more states (a second click on the desktop, a rubber band); `here` takes +n or -n. Type-checked and run on Linux against stand-ins only.

## Next: what is not proven yet, and what will prove it

All at push 1 (06-54), on each image:

| Assumption | Line that proves it |
|---|---|
| RoundDInput.swift compiles | `compile-round-d-input.log` without errors, then objects with `"ok":true` |
| RoundCCef.mm still compiles with the permission handler | `compile-round-c-cef.log`, then three `media` objects |
| bash may post events | `post`: `post_access` true and `moves_missed` 0 |
| `IOKit.hidsystem` gives `IOHIDCheckAccess` to Swift | the compile log |
| The window names of System Settings are readable from bash | `pane`: `title` is not "not readable" |
| A scroll event made from a CGEvent lands on the page | `page`: `scroll_location` and `wheel` in `trusted` |
| WKUIDelegate's media method matches the SDK on all images | `capture`: `media_responds` true |
| A question of the keys or capture checks goes away with killall | `question` in the objects, the screenshots of later steps |

## What was checked for the APIs, and what could not be

- Apple's documentation (JSON): `keyboardGetUnicodeString`, the media delegate's signature, `NSEvent.mouseEvent` and `keyEvent`, `AXUIElementCopyAttributeValue` and `SetMessagingTimeout`, `tapCreate`, the scroll wheel initializer, `addGlobalMonitorForEvents`, `CGPreflightListenEventAccess`, `IOHIDCheckAccess`.
- macOS 15.5 SDK mirror (alexey-lysiuk/macos-sdk): IOKit's module map (`hidsystem` is its own explicit submodule) and `IOHIDLib.h`.
- WebKit's private headers on main: `_setScreenCaptureEnabled:`, the display capture delegate method, `_simulateMouseMove:`.
- CEF 156.0.31 headers from `target/engines/cef`: `cef_permission_handler.h`, `cef_types.h`, `cef_types_wrappers.h`, `cef_browser.h`, `cef_client.h`.
- **Not looked up, written from memory or from earlier probes:** the window level keys, `NSMenu`'s tracking notification and a timer in the common modes, `CGPreflightPostEventAccess`, the AVCaptureDevice calls, `Bundle.preferredLocalizations`, the `-AppleLanguages` argument of an opened app.

## Out of scope, noticed

- round_d's step limits (89 min) exceed its job limit (60). Splitting the CEF check into a job of its own would need another plan.

## Issues Encountered

None.

## User Setup Required

None.

## Self-Check: PASSED

- FOUND: the two probe programs, the workflow and this file
- FOUND: d667a0ee, cf3bcd4b, e0e16b3e, 8f40a227, 856c505b

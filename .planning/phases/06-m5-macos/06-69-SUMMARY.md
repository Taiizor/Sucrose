---
phase: 06-m5-macos
plan: 69
subsystem: ui
tags: [macos, rust, portal, permissions, input-monitoring, accessibility, cef, wkwebview, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-67's key tap and KeyStroke, 06-68's causes, AskAccessibility and the input step, 06-62's note and banner"
provides:
  - "The notes of Input Monitoring, Accessibility and the revealed desktop at their rows on the Wallpaper, General and Performance pages, with their buttons"
  - "D-092: mouse, keys and desktop focus on macOS"
  - "Keys reach a CEF page on macOS through the page's own view (sucrose_platform::macos::key_event)"
  - "Push 5 of Round D: keys, desktop focus and their notes ran on the three hosted Macs"
affects: [06-70, 06-71, 06-72, 06-73, 06-74, 06-75]

actuals:
  # chars/4 over the patches of this plan's commits; the files read and the output are not counted.
  tokens: 66700
  tasks: 3
  commits: 10

plan_head_before: 8fba3fbdc1f5164d9e00be200b63cb51a73fa8f3
plan_head_after: d3c947b7e8ef1f21c29cca51bb600d052f7cf64c

tech-stack:
  added: []
  patterns:
    - "A test that compares a color with the function that gives it proves nothing: compare it with the value of the theme file"
    - "A test that failed without a reason leaves a sample of the process and the place of its window the next time"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/banner.rs
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/performance.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose/tests/macos_app.rs
    - apps/sucrose/tests/macos_engines.rs
    - crates/sucrose-platform/src/os_macos/input.rs
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/src/keys_mac.rs
    - crates/sucrose-engine-cef/src/browser/window_mac.rs
    - crates/sucrose-engine-webkit/src/host.rs
    - crates/sucrose-engine-webkit/src/host/macos.rs
    - crates/sucrose-engine-webkit/tests/macos_page.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "Both web engines get a key as one NSEvent of their page's view: the pinned CEF loses a key that its browser host is given"
  - "The texts about typing speak of Sucrose itself, not of the wallpaper that gets the keys"

requirements-completed: []

coverage:
  - id: D1
    description: "What is typed over the wallpaper reaches a page's text field in both web engines, and nothing of it is in Sucrose's files"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_keys_reach_a_page_on_cef (runs 53161041161 and 53174266354, three hosted Macs), #perm_keys_reach_a_page_on_wkwebview (three runs, macos-latest and macos-15-intel)"
        status: pass
    human_judgment: true
    rationale: "A real keyboard, other layouts and secure fields: RM-144, RM-149, RM-150"
  - id: D2
    description: "Without Input Monitoring no key reaches a page, and the log says it once"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_refused_keys_stay_out_of_every_page (three runs, three hosted Macs)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The desktop's focus is the guess without Accessibility and the Finder's own answer with it"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_refused_focus_is_the_close_guess, #perm_allowed_focus_tells_the_desktop_from_a_finder_window (three runs, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "A person's click beside a Finder window: RM-152"
  - id: D4
    description: "The Portal says at its rows what macOS has not allowed, and shows the granted line"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_app.rs#input_and_focus_refused_are_explained_in_the_portal, #input_and_focus_allowed_show_the_granted_line (run 53161041161, three hosted Macs)"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs, general.rs, performance.rs, row.rs, banner.rs"
        status: pass
    human_judgment: true
    rationale: "The pictures are for the maintainer at the end of the round; VoiceOver is RM-155, the button RM-151"
  - id: D5
    description: "The three macOS legs are green in one run"
    verification:
      - kind: other
        ref: "runs 53146296465, 53161041161 and 53174266354: none, see Remaining failures"
        status: fail
    human_judgment: true
    rationale: "Two failures outside this plan's subject remained after the last allowed run; their fixes go with push 6"

completed: 2027-01-01
status: complete
---

# Phase 6 Plan 69: The notes of input and focus, and push 5 on the hosted Macs Summary

**Keys, the desktop's focus and their notes ran on the three hosted Macs, and each of their tests passed on every leg in run 53161041161. No single run has three green legs: the third and last allowed one (53174266354) is red on two Intel legs for two failures outside this plan's subject, written down below (Complete rule case 2). Their fixes go with push 6.**

## Performance

- **Completed:** 2027-01-01, after three CI runs
- **Tasks:** 3 of 3, Task 3 with the gap below
- **Files modified:** 33 with the planning files

## Accomplishments

- The Wallpaper page explains Input Monitoring before macOS asks, warns when it was refused and tells of "Click wallpaper to reveal desktop"; the three rows that ask for the desktop's focus offer Accessibility and say when it is there (Wallpaper, General, Performance).
- A CEF page gets its keys on a Mac. It never heard one before run 53161041161.
- D-092 holds what Sucrose does with the mouse, the keys and the desktop's focus on macOS.
- Two faults that were not looked for: WebKit leaves a looping sound standing now and then (fixed), and no warning note had a fill or a border on any OS (fixed on the branch of push 6, `f6aef56d`).

## Task Commits

1. **Task 1** (TDD): `26c73faa` (test), `ec3b279a` (feat)
2. **Task 2:** `e94ca736` (test), `39022435` (ci), `1ea17cfb` (fix), `de98cf1e` (fix)
3. **Task 3, fixes after run 53146296465:** `c6ffe812` (fix), `3965c283` (fix, WebKit's loop), `01a6693d` (test); **after run 53161041161:** `d3c947b7` (fix, WebKit's loop)

On the branch of push 6, after the last run: `214d909a` (the words about typing), `f6aef56d` (the box of a warning), `92cedc94` (the revealed desktop), `5153933e` (a renderer that does not end), `00e6ab1f` (WebKit's loop, more patient).

## Push 5

Three runs, as many as the plan allows:

| Job | 53146296465 (`de98cf1e`) | 53161041161 (`01a6693d`) | 53174266354 (`d3c947b7`) |
|---|---|---|---|
| check (macos-latest, aarch64) | failure, 95 min | success, 88 min | success, 91 min |
| check (macos-15-intel, x86_64) | failure, 127 min | failure, 104 min | failure, 110 min |
| check (macos-26-intel, x86_64) | failure, 107 min | failure, 101 min | failure, 83 min |
| check (windows-latest, x86_64) | success, 14 min | success, 15 min | success, 13 min |
| check (windows-latest, i686) | success, 18 min | success, 15 min | success, 41 min |
| check (windows-11-arm, aarch64) | success, 15 min | success, 13 min | success, 13 min |
| check (ubuntu-latest, x86_64) | success, 11 min | success, 4 min | success, 3 min |
| check (ubuntu-24.04-arm, aarch64) | success, 4 min | success, 12 min | success, 5 min |
| deny, fmt | success | success | success |

- **53146296465:** no key reached the page of CEF (three legs); on macos-26-intel also a silent WKWebView page (RM-130's), a signature that did not verify once, and a Portal whose page did not change in the pictures.
- **53161041161:** everything this plan is about passed on the three legs. The two Intel legs failed the new check of a looping sound in WKWebView alone: a tone stood at 0.000105 s, two at 0.000006 and 0 s.
- **53174266354:** that check passed on the three legs. Two other failures, below.

### What the runs said

| | macos-latest | macos-15-intel | macos-26-intel |
|---|---|---|---|
| perm_refused_keys_stay_out_of_every_page | passed | passed | passed |
| perm_keys_reach_a_page_on_cef | passed, 33 keys, the arrow moved the caret | the same | the same |
| perm_keys_reach_a_page_on_wkwebview | passed, 33 keys, the arrow moved the caret | the same | not tested on this leg (short set) |
| perm_refused_focus_is_the_close_guess | passed | passed | passed |
| perm_allowed_focus_tells_the_desktop_from_a_finder_window | passed | passed | passed |
| `macos app: input and focus refused keyboard=denied accessibility=denied causes=3` | yes | yes | yes |
| `macos app: input and focus allowed keyboard=granted accessibility=granted causes=2` | yes | yes | yes |
| `keys measurement engine=cef` idle / typing | 3.9 / 13.6 | 5.7 / 18.8 | 4.6 / 14.4 |
| `focus measurement look_ms` | 148 | 54 | 249 |
| `macos media measurement perl` cpu / rss | 0.0 / 25 | 0.0 / 10 | 0.0 / 11 |
| The step "macOS input and capture tests (Round D)" | 6 min | 6.5 min | 6 min |
| `macos engine tests (Round C)` | 26 passed, 2 real Mac only, of 28 | the same | 19 passed, 7 not on this leg, 2 real Mac only, of 28 |
| `macos service tests (Round C)` / system data / audio / media session | 22 / 16 / 9 / 3, all | the same | 19 / 13 / 7 / 3, all |

The table is of run 53161041161. In run 53174266354 the same lines are there, but for the two of `macos app:` on macos-26-intel. The records are `target/vlog/06-69-ci-<run>.txt`, `06-69-ci.txt` is the last run's; none is committed. No leg's flag closes a part, so nothing was left out for the probe's sake.

## Remaining failures after the last run

1. **macos-26-intel, "macOS input and capture tests (Round D)"**, both app tests:
   `input-focus-refused-general.png shows the page of input-focus-refused-wallpaper.png: 0.0000 changed`, the same for Performance, and both for `allowed`.
   Cause: macOS revealed the desktop. The focus tests drag on it, macOS takes that for a click on the wallpaper and moves the windows aside; the window server had the Portal's window at y = -558, and in the second test macOS counted it as hidden, so GPUI did not draw it. `92cedc94` turns the setting off while tests use the desktop. Not seen on a Mac yet: push 6. For a person: RM-154.
2. **macos-15-intel, "macOS screen saver test (Round B, last: it locks the session)"**:
   `renderers [92390] still ran 10 s after the service stopped`.
   libmpv's renderer hung while it let go; what hung is not known. `5153933e` ends such a renderer after eight seconds and makes the test print a sample. `.planning/debug/mpv-renderer-hangs-at-its-end.md`, for /gsd-debug when it comes back.

## Deviations from Plan

**1. [Rule 1] CEF's keys go through the page's view.** 06-67 gave them to `CefBrowserHost::SendKeyEvent`. The pinned CEF hands such a key to Chromium without the `BeginKeyboardEvent` that names its widget, and Chromium gives a page the focus only in a key window; no key arrived. The wallpaper's window counts as the key window for CEF too now, from the page's first key on. The Windows key codes of the Mac's keys had no other reader and are gone. `c6ffe812`.

**2. [Rule 1] The arrow has to move the caret in both engines.** 06-67 printed it; with the key in the view it holds, and the test asks for it. `c6ffe812`.

**3. A looping sound in WKWebView** (not in the plan): the diagnostics of 06-62 showed what the silent page of RM-130 is. `.planning/debug/webkit-loop-stands-still.md`, D-084. `3965c283`, `d3c947b7`.

**4. The step has 35 minutes, not 20, and the three macOS jobs 170, 200 and 180** (the orchestrator's decision): the plan's figure was made before the step held four pairs of tests. It took 6 to 8 minutes.

**5. The label of a note's button wraps** (`note_button`), because "Grant Accessibility for precise detection" is wider than a narrow window.

**6. The texts about typing.** The UI-SPEC said "Nothing you type is stored or sent." A web wallpaper that gets the keys can do both, so note and question now say "Sucrose itself doesn't store or send what you type." The maintainer was told. `214d909a`.

**7. Two diagnostics for failures nobody understood** (`01a6693d`): a second look at a signature (not needed since) and a sample of a Portal that is not drawn, which found failure 1's cause.

## What is not proven here

- No question of macOS was on a screen: the runners write the answers into its database.
- A real keyboard, another layout, a person's click, VoiceOver, password fields: RM-144 to RM-155.
- "System Audio Recording Only", "Input Monitoring" and the others are the names of macOS 15; Apple's page for macOS 26 calls "Click wallpaper to reveal desktop" "Show Desktop" (06-73). RM-154 looks at it.

## Next Phase Readiness

06-70 to 06-72 are on the branch of push 6, which also carries the fixes above. MAC-03 stays open; 06-75 decides it from its table.

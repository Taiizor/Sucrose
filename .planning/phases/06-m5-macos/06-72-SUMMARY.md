---
phase: 06-m5-macos
plan: 72
subsystem: infra
tags: [macos, rust, localization, info-plist, permissions, microphone, camera, cef, wkwebview, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-61's infoplist.yml and info_texts, 06-70's microphone and camera in both web engines, 06-71's checks of the local network and the folders, 06-68's input step"
provides:
  - "Ten usage texts in 25 languages in xtask/locales/infoplist.yml, in Info.plist and in the lproj folders of Sucrose.app"
  - "Two tests of the installed app with the microphone and the camera refused and allowed"
  - "D-67: the microphone stays, and its question says when else macOS asks"
  - "The Portal notices a window that stopped drawing (apps/sucrose-portal/src/drawing.rs, Platform::restart_drawing)"
  - "Push 6 of Round D: run 53229126560 is green on the three hosted Macs"
affects: [06-73, 06-74, 06-75]

actuals:
  # chars/4 over the patches of this plan's commits without the probe's own; the files read and the output are not counted.
  tokens: 113900
  tasks: 3
  commits: 14

plan_head_before: 062d0752c87d24b71aa3c91a650fe277a89c24aa
plan_head_after: 5f313abc00282eff610dd2c29f7b949b0c2a8094

tech-stack:
  added: []
  patterns:
    - "A question of macOS that no test expects can stop every sound of the Mac: answer it with a row before the first app test, and say in the log which row"
    - "A check that measures a workaround measures the engine without it beside it"

key-files:
  created:
    - apps/sucrose-portal/src/drawing.rs
  modified:
    - xtask/locales/infoplist.yml
    - xtask/src/localize.rs
    - xtask/src/app_bundle.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose/tests/common/macos.rs
    - apps/sucrose/tests/macos_app.rs
    - apps/sucrose/tests/macos_engines.rs
    - crates/sucrose-engine-webkit/src/host.rs
    - crates/sucrose-engine-webkit/tests/macos_page.rs
    - crates/sucrose-platform/src/os_macos/surface.rs
    - crates/sucrose-platform/src/os_macos/window.rs
    - .github/workflows/rust.yml
    - .github/workflows/macos-probe.yml
    - docs/ARCHITECTURE.md
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "D-67 (the maintainer): Sucrose.app may ask for the microphone, although macOS then also asks at the first sound on a Mac whose sound output has an input too; the text says so"
  - "The hosted Macs keep \"Click wallpaper to reveal desktop\" off from the start of the job"

requirements-completed: []

coverage:
  - id: D1
    description: "Whatever macOS asks in Sucrose's name, the reason stands in the bundle in 25 languages"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#the_info_texts_are_whole_in_every_language, #a_hole_in_the_info_texts_is_a_problem"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/macos_app.rs#the_bundle_says_why_it_listens_in_25_languages (run 53229126560, three hosted Macs: usage texts languages=25 keys=10)"
        status: pass
    human_judgment: true
    rationale: "That macOS shows the text of the Mac's language is RM-156 and RM-166; the Turkish words go to the maintainer"
  - id: D2
    description: "The installed app gives a page the microphone and the camera after macOS's answer, and neither after a refusal, and the wallpaper runs in both cases"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_app.rs#capture_refused_in_the_app_leaves_the_wallpaper_running, #capture_allowed_in_the_app_reaches_the_page (run 53229126560, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "A person's answer, a real camera, macOS's marks: RM-156 to RM-160, RM-167"
  - id: D3
    description: "No page of either engine gets the screen, also not from the empty document of a frame"
    requirement: MAC-03
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-webkit/tests/macos_page.rs: capture screen page=refusing frame=refusing mediaDevices=there, and by the switch alone page=gone frame=gone (run 53229126560, three hosted Macs)"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/macos_engines.rs#perm_allowed_capture_reaches_a_page_on_cef (the same run)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The number of macOS's reason is the SDK's, and neither a reachable nor a closed port counts as a block"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform: local_net::connection::tests::the_reason_number_is_the_one_of_the_sdk, ::a_reachable_and_a_closed_port_are_no_block (run 53229126560, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "No hosted Mac asks or refuses: RM-76, RM-161, RM-162"
  - id: D5
    description: "The three macOS legs are green in one run"
    verification:
      - kind: other
        ref: "run 53229126560 (5f313abc)"
        status: pass
    human_judgment: false

completed: 2027-01-02
status: complete
---

# Phase 6 Plan 72: The reasons in 25 languages, and push 6 on the hosted Macs Summary

**`Sucrose.app` says in 25 languages why macOS asks in its name, the installed app gives a wallpaper the microphone and the camera after macOS's answer and neither after a refusal, and run 53229126560 (`5f313abc`) is green on the three hosted Macs.**

## Performance

- **Completed:** 2027-01-02, after three CI runs and eleven probe runs
- **Tasks:** 3 of 3
- **Files modified:** 30 with the planning files

## Accomplishments

- Ten reasons in 25 languages in one file; `cargo xtask localize --check` finds a language or a key that is missing, empty, unknown, there twice or still English.
- The app tests switch one running Sucrose from one web engine to the other and ask the page for both devices, once refused and once allowed.
- The first run with a text for the microphone showed what that text does: on a Mac whose sound output has an input too, macOS asks for the microphone at the first sound of mpv, libVLC, the built-in player or CEF, and the sound of every program waits for the answer. Six probes found no way around it inside one app. The maintainer decided that the microphone stays (06-CONTEXT D-67), and the text says now when else macOS asks.
- Two faults that were not looked for: WebKit leaves a looping sound standing (the script of 06-69 is proven beside WebKit alone now), and a Portal window that stopped drawing starts again by itself.

## Task Commits

1. **Task 1** (TDD): `67fd3bfa` (test), `36552c11` (feat); `d91a8f77` (fix, the Turkish suffixes)
2. **Task 2:** `e2ebcb1e` (test), `b249e989` (docs), `16043e5d` (test, a strings file is read as UTF-8)
3. **Task 3, fixes after run 53189167584:** `6bdff2ca`, `6369d719`, `2f6f31c2`, `b64d95d0`, `327110ff`; **after run 53209680868:** `beb7b260`, `5f313abc`

The probe's commits (`46e8cd7f` to `3ad61f5d`, `89e634af` to `6826e82e`) changed `.github/workflows/macos-probe.yml` only; every job of it is off again.

## Push 6

Three runs, as many as the plan allows:

| Job | 53189167584 (`e3ba7d7e`) | 53209680868 (`2f6f31c2`) | 53229126560 (`5f313abc`) |
|---|---|---|---|
| check (macos-latest, aarch64) | failure, 93 min | failure, 81 min | success, 113 min |
| check (macos-15-intel, x86_64) | failure, 141 min | failure, 108 min | success, 115 min |
| check (macos-26-intel, x86_64) | failure, 108 min | failure, 159 min | success, 89 min |
| check (windows-latest, x86_64) | success, 38 min | success, 12 min | success, 11 min |
| check (windows-latest, i686) | success, 14 min | success, 10 min | success, 11 min |
| check (windows-11-arm, aarch64) | success, 11 min | success, 10 min | success, 7 min |
| check (ubuntu-latest, x86_64) | success, 16 min | success, 5 min | success, 5 min |
| check (ubuntu-24.04-arm, aarch64) | success, 6 min | success, 5 min | success, 5 min |
| deny, fmt | success | success | success |

- **53189167584:** the page test expected no screen function in an empty frame, and Sucrose's own refusing one is there (three legs). On both Intel legs macOS asked for the microphone at the first sound, and the sound of the whole Mac stood from there to the end of the job.
- **53209680868:** every line this plan names was there and right on the three legs. Red for the check of a looping sound (the script had been made slower, one tone stood 8 s), and on macos-26-intel for pictures that did not change: a white page in WKWebView and a Portal that drew no new page.
- **53229126560:** all green. 5093, 5093 and 5083 tests passed on macos-latest, macos-15-intel and macos-26-intel over all steps, none failed.

### What the last run said

| | macos-latest | macos-15-intel | macos-26-intel |
|---|---|---|---|
| `macos app: usage texts` | `languages=25 keys=10` | the same | the same |
| `macos app: capture refused` | `cef=NotAllowedError+NotAllowedError wkwebview=NotAllowedError+no-device page=runs questions=none` | the same | `cef=NotAllowedError+NotAllowedError page=runs questions=none` |
| `macos app: capture allowed` | `cef=track+track wkwebview=track+no-device screen=refused` | the same | `cef=track+track screen=refused` |
| `macos_page: capture screen` | `page=refusing frame=refusing mediaDevices=there` | the same | the same |
| `macos_page: capture screen by the switch alone` | `page=gone frame=gone mediaDevices=there` | the same | the same |
| `macos_page: capture made-up devices` | `audio=live video=live delegate=asked` | the same | the same |
| perm_refused_capture_leaves_the_wallpaper_running | passed | passed | passed (WKWebView not asked on this leg) |
| perm_allowed_capture_reaches_a_page_on_cef | passed | passed | passed |
| perm_allowed_capture_reaches_a_page_on_wkwebview | passed, the microphone real, no camera | the same | not tested on this leg (short set) |
| the two tests of the local network's connection | ok | ok | ok |
| Longest standstill of a looping tone, WebKit alone / with the script (one tone) / (twelve) | 443 / 813 / 1603 ms | 1427 / 3047 / 4252 ms | 4220 / 833 / 2660 ms |
| The step "macOS input and capture tests (Round D)" | 9 min | 10 min | 8 min |

The rows after each change are in the record: `auth_value` 0 and then 2 for `dev.sucrose.Sucrose`, for the program inside the app and for the two debug programs, both devices, on every leg. The record is `target/vlog/06-72-ci.txt`, not committed. The app's pictures were looked at: the wallpaper stands in its colors in all ten, and the notes of 06-62 and 06-69 are drawn on the three legs.

## Deviations from Plan

**1. The empty frame says `refusing`, not `gone`.** The plan's check asks for `screen page=refusing frame=gone`. WebKit runs Sucrose's script in the empty document of a frame too, so the frame holds its refusing function; the tests accept `refusing` or `gone` there and never WebKit's own function, and the page is loaded once more without the script to show that WebKit's switch closes the screen alone. Task 3's check was run with that one term changed and ends with 0.

**2. The step has 40 minutes, not 20** (Task 2's own check asks for 20 at most, and is red for that alone): it holds five pairs of tests since 06-68. It took 8 to 10 minutes.

**3. The microphone's text is another one than D-65 (7) approved**, after the maintainer's answer (D-67): it says that macOS also asks when a wallpaper plays sound on a headset. A row for `Sucrose.app`, refused, stands in the database before the first app test of the job.

**4. Three fixes outside this plan's files:** the looping sound back to its earlier pace (`crates/sucrose-engine-webkit/src/host.rs`), the watch over the Portal's window, and the setting "Click wallpaper to reveal desktop" off from the start of the macOS jobs. Each is in `.planning/debug/`.

**5. Eleven probe runs** (D-60), for the question of the microphone and for the revealed desktop; 06-PROBE.md has both.

**6. Smaller ones:** the capture page's script stands in `apps/sucrose/tests/common/macos.rs` for both test files; each app test switches the engine in one Sucrose through `SettingChange::UrlEngine`; there is no branch for an engine closed by stop S, because none was closed; `info_problems` also names a line it cannot read; ARCHITECTURE was corrected with the bundle's texts.

## What is not proven here

- **A real camera in WKWebView:** no hosted image has one (`no-device`); WebKit's made-up camera stands in for it in the page test. Flagged for /gsd-verify-work: RM-157.
- **A question on the screen and a person's answer**, macOS's own marks, and which headsets raise the question at a sound: RM-156 to RM-160, RM-167.
- **The text in the Mac's own language** in macOS's question: RM-166.
- **Why macos-26-intel stopped drawing** in runs 1 and 2 is not proven. That macOS counted windows in view as covered fits all that was seen; the probes did not reproduce it, and run 3 had the setting off. `.planning/debug/portal-window-stops-drawing.md` stays open until push 7.
- A looping tone still stands for up to some seconds with the script; it no longer stays silent. How that sounds: RM-130.
- While macOS's question about the microphone stands, the built-in player gives up after 8 s (deferred-items.md).

## Next Phase Readiness

06-75's documents are written; push 7 runs the round's last state on the hosted Macs and fills the run cells of its table. MAC-03 stays open; 06-75 decides it from that table.

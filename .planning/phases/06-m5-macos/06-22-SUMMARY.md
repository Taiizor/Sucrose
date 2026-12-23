---
phase: 06-m5-macos
plan: 22
subsystem: infra
tags: [macos, app-bundle, xtask, codesign, launchagent, reopen, appkit, gpui]

requires:
  - phase: 06-08
    provides: "the run path @executable_path/../Frameworks/mpv of the sucrose binary"
  - phase: 06-09
    provides: "06-PROBE b_reopen_target and b_login_arguments"
  - phase: 06-10
    provides: "the macOS event loop and its application delegate"
provides:
  - "cargo xtask app-bundle: a signed development Sucrose.app from built programs and the placed libmpv set"
  - "autostart::{BUNDLED_AGENT_FILE, LOGIN_FLAG, bundled_agent_plist}"
  - "LoopEvent::Reopen, handled by the service and the renderers; on_reopen in the Portal"
  - "D-078, the Sucrose.app section of ARCHITECTURE.md, the app icon, real-Mac row RM-33"
affects: [06-23, 06-25, 06-29, Round D permission texts, Round E package, real-Mac session]

actuals:
  tokens: 19208
  tasks: 2
  commits: 3

commits: 3
plan_head_before: 25ff94728f04120b06d0f7d8f8e56910ad7707fd
plan_head_after: e8ee4d7b03b4cce89101cff5e4054ea0a21e8e43

tech-stack:
  added: []
  patterns:
    - "A macOS-only xtask is gated with cfg!, not #[cfg], so its whole code is type-checked and tested on Windows"
    - "A reopen of the app is handled by every process of the bundle, and only the service starts or focuses a Portal for another process"

key-files:
  created:
    - xtask/src/app_bundle.rs
    - apps/sucrose/resources/macos/sucrose.icns
  modified:
    - xtask/src/main.rs
    - crates/sucrose-platform/src/autostart.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/app.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - docs/GPUI.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "D-078: one bundle and identifier; macOS's reopen is handled by all three processes, as a second sucrose would be"
  - "The service turns LoopEvent::Reopen into Event::Reopen for the next wake, so it shares the arm of Event::Launch (tray revival included) and both call launch_portal"
  - "On macOS the Portal also activates itself on a Focus from the service, except for the Update window"
  - "The bundle's licenses come from the repository (GPL-3.0, the libmpv source offer and license list), so they do not depend on the fetched architecture"

requirements-completed: []

coverage:
  - id: D1
    description: "The layout, Info.plist, the signing order, the identity check and the replace-only-Sucrose rule of app-bundle"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p xtask app_bundle (8 tests, the five named by the plan among them)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The bundled LaunchAgent text names the program inside the bundle and the --login flag"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-platform autostart (the_bundled_agent_names_the_program_inside_the_bundle_and_the_login_flag)"
        status: pass
    human_judgment: false
  - id: D3
    description: "On a Mac, cargo xtask app-bundle builds and signs a Sucrose.app that opens, shows the menu bar icon and the Portal, and plays a video from Frameworks/mpv"
    requirement: "MAC-04"
    verification: []
    human_judgment: true
    rationale: "Never run on macOS. Windows answers 'macOS only'; the first real build is on a hosted runner (06-25)."
  - id: D4
    description: "The service treats a reopen like a second start: starts the Portal, focuses an open one, ignores it while stopping"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose -- service:: (a_reopen_opens_the_portal_like_a_second_start, a_reopen_with_a_portal_open_focuses_it, a_reopen_while_closing_is_ignored)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Opening Sucrose.app while it runs reaches a process and brings the Portal forward, over other applications' windows"
    requirement: "MAC-04"
    verification: []
    human_judgment: true
    rationale: "The delegate, the renderer path, the Portal's on_reopen and the activation have not run on a Mac; macOS 14 limits activation (RM-33)."

duration: 16min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 22: the development Sucrose.app and the reopen path Summary

**`cargo xtask app-bundle` lays out and signs a development Sucrose.app, and opening the app again now reaches the Portal from whichever Sucrose process macOS tells; neither has run on a Mac yet.**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-23T12:19:15Z
- **Completed:** 2026-12-23T12:35:33Z
- **Tasks:** 2 of 2
- **Files:** 15 changed (2 new)

## Accomplishments

- `cargo xtask app-bundle`: programs, the libmpv set, `Info.plist`, the bundled LaunchAgent, the icon (sha256 checked against the plan's) and the licenses; signed inside out, ad hoc or by a SHA-1; only a bundle with Sucrose's identifier is ever replaced.
- `LoopEvent::Reopen`: the service starts or focuses the Portal as for a second `sucrose`, a renderer asks the service, the Portal raises its own window.
- D-078, the "Sucrose.app (macOS)" section of ARCHITECTURE.md, a GPUI note and row RM-33 of the real-Mac list.

## Task Commits

1. **Task 1 (tracer): cargo xtask app-bundle** - `4964de74` (feat)
2. **Task 2: reopen brings the Portal forward** - `479f9b61` (feat)
3. **GPUI note on reopen and activation** - `e8ee4d7b` (docs)

Tracer feedback gate: the Task 1 `<verify>` command was run again as written and exited 0 before Task 2 started.

## Verification

Run on Windows (through WSL):

- Both `<automated>` commands of the plan, as written: exit 0 (the second includes `cargo clippy --workspace --all-targets -- -D warnings` and the Linux container lint of `sucrose-platform`, natively and for both Apple targets).
- `cargo test -p xtask` 286 passed, `-p sucrose-portal` 989, `-p sucrose-platform` 479, `-p sucrose` 1381; no failure.
- `cargo fmt --all --check` clean. `Cargo.lock` stays at 976 packages.
- Not run: `cargo test --workspace` as one command (the orchestrator's gate).
- `cargo xtask localize --check` exits 1 for translations that are still missing from the Rust-only language files; this plan added no key.

Only type-checked (container, Apple targets): the delegate method and the new step of `macos_main_thread.rs`. The `sucrose`, `sucrose-portal` and `xtask` code was not compiled for macOS; its macOS branches use `cfg!`, so Windows type-checked them.

Only read, never run: how `codesign` treats the bundle (the order, the plain `mpv` folder under `Frameworks`), and gpui-pre-macos 0.3.16's reopen and activation code.

## Decisions Made

See `key-decisions`. `CFBundleVersion` has four numbers (`26.11.22.1`) as the plan says; Apple documents up to three, so Round E should decide before a package. The decision number taken is **D-078**.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] The Portal activates itself on a Focus on macOS**
- **Found during:** Task 2
- **Issue:** the service's `Focus` only ran `window.activate_window()`, which on macOS orders a window among its own application's windows. A reopen that reaches the service would have left the Portal behind other applications.
- **Fix:** `cx.activate(true)` on macOS for every Focus except the Update window's (which also comes up after an automatic check). Windows runs the same code as before.
- **Files modified:** `apps/sucrose-portal/src/app.rs` (not in `files_modified`)
- **Commit:** `479f9b61`

**2. [CLAUDE.md "Keeping the docs true"] GPUI note**
- A new GPUI lesson goes into `docs/GPUI.md` (not in `files_modified`). **Commit:** `e8ee4d7b`

Also beyond the plan's list: three more tests in `app_bundle.rs` (replacing only Sucrose's bundle, the options, a folder without libmpv).

**Total deviations:** 2 (1 missing functionality, 1 docs rule). No scope creep.

## Names later plans rely on

- `cargo xtask app-bundle [--profile debug|release] [--out <folder>] [--sign adhoc|identity]`; defaults `debug`, `target/app`, `adhoc`; output `<out>/Sucrose.app`. Before it: `cargo build -p sucrose -p sucrose-portal` and `cargo xtask fetch-engines --engine libmpv`.
- `SUCROSE_MAC_SIGN_IDENTITY` (40 hex digits), read only with `--sign identity`.
- `sucrose_platform::autostart::{BUNDLED_AGENT_FILE, LOGIN_FLAG, bundled_agent_plist}`; `LoopEvent::Reopen`.
- `service::{launch_portal, reopen_portal}`, `Event::Reopen`, `render::pass_reopen_on`.
- Log lines: service `reopen: the app was opened while Sucrose runs`; renderer `reopen: asked the service for the Portal`; Portal `reopen: the Portal comes forward`.
- Runner line of the new test step: `macos_main_thread: the app opened again: [Reopen] ...`.

## Known Stubs

- The bundled LaunchAgent starts `sucrose --login`, and the program does not parse that argument yet (it would end as a usage error). Nothing registers the agent until 06-23, which adds the argument (D-52 item 4).

## Issues Encountered

- None in the build or the tests. The Linux container's `unused dependency tracing` warning is the open item already in `deferred-items.md`.
- On macOS `allow_set_foreground` is unsupported, so a reopen handled by a renderer also logs the warning `cannot hand the foreground to the Portal` before the Focus is sent. Harmless; the text is the launcher's.

## User Setup Required

None.

## Next

Not proven yet, and what will prove it (06-25's push):

- The delegate delivers `Reopen`: the `macos_main_thread: the app opened again` line of the macOS legs.
- The bundle builds, signs and verifies (inside-out order, `Frameworks/mpv`, the LaunchAgent as a resource): the step "Build Sucrose.app (Round B)".
- `Contents/MacOS/sucrose` loads libmpv from `Frameworks/mpv`: the renderer log of the app test.
- Opening the app starts one service and the Portal, and a second open brings it back: `macos app: reopen handled by <...>`. If macOS tells the Portal while its window is visible, GPUI does not call back and no Portal line appears; the test should not require one then.
- Coming in front of other applications' windows: only the real Mac (RM-33).

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

- Found: `xtask/src/app_bundle.rs`, `apps/sucrose/resources/macos/sucrose.icns`, this SUMMARY.
- Commits `4964de74`, `479f9b61` and `e8ee4d7b` are in HEAD.

---
phase: 06-m5-macos
plan: 35
subsystem: infra
tags: [macos, cef, objc2, nsapplication, dlopen, build-script, cfg]

requires:
  - phase: 06-m5-macos
    provides: "06-31: c_cef_protocol: yes and c_cef_layout: copy (06-PROBE.md); 06-33: the pinned macOS dist and the side bundle; 06-34: CEF, CMake and Ninja on the macOS CI legs"
provides:
  - "sucrose-engine-cef builds on macOS x86_64 and aarch64; one cfg, has_cef; feature dox lints it without an Apple SDK"
  - "sucrose_engine_cef::loader: where the framework is, and loading it in a CEF helper process"
  - "SucroseApplication: the application object of the macOS service and renderers, which answers what CEF asks"
  - "A build without the fetched CEF dist fails and names cargo xtask fetch-engines --engine cef"
affects: [06-36, 06-37, 06-44, 06-51]

actuals:
  tokens: 22800
  tasks: 2
  commits: 3
commits: 3
plan_head_before: 7056ba591fa178cd5f029d39eab6082d8156514d
plan_head_after: 76cd3634c9271097484545b080fef94d7b9575d8

tech-stack:
  added: []
  patterns:
    - "A target list that several files share is one cfg of the crate's build script"
    - "A feature that exists for lints refuses to link: its build script names a library that does not exist"

key-files:
  created:
    - crates/sucrose-engine-cef/src/loader.rs
    - crates/sucrose-platform/src/os_macos/application.rs
  modified:
    - crates/sucrose-engine-cef/build.rs
    - crates/sucrose-engine-cef/src/lib.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-cef/src/scheme.rs
    - crates/sucrose-engine-cef/Cargo.toml
    - crates/sucrose-platform/src/os_macos/event_loop.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - .cargo/config.toml
    - Cargo.toml
    - Cargo.lock
    - docs/ARCHITECTURE.md

key-decisions:
  - "The application object is made as SucroseApplication by the message loop, with CEF's three protocols declared by name at run time; an object of another class is kept and reported once at error level"
  - "The CEF framework is looked for in two fixed places beside the program (one, three folders up, for a helper) and loaded once per process, by absolute path"
  - "CEF_DOWNLOAD_URL in .cargo/config.toml is no web address, so no build script downloads CEF and the error names the fetch command"

requirements-completed: []

coverage:
  - id: D1
    description: "sucrose-engine-cef builds on Windows as before and its macOS code lints for both Apple targets"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "cargo clippy -p sucrose-engine-cef --features dox --all-targets --locked --target aarch64-apple-darwin and x86_64-apple-darwin -- -D warnings (rust container)"
        status: pass
      - kind: other
        ref: "cargo tree -p sucrose-engine-cef --target x86_64-pc-windows-msvc before and after: no difference"
        status: pass
    human_judgment: false
  - id: D2
    description: "A build without the fetched dist stops, and both build scripts name the fetch command"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "CEF_PATH=target/no-cef-here cargo build -p sucrose-engine-cef --keep-going: both messages in target/vlog/06-35-1-nocef.log"
        status: pass
    human_judgment: false
  - id: D3
    description: "Where the framework is looked for, and when CEF counts as missing"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/loader.rs#the_framework_is_looked_for_in_the_bundle_then_in_the_side_bundle"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/loader.rs#a_helper_finds_the_framework_three_folders_up"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/loader.rs#a_missing_helper_app_makes_cef_missing"
        status: pass
    human_judgment: false
  - id: D4
    description: "A CEF helper process on macOS loads the framework before CefExecuteProcess; a missing or broken framework is an error value"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/loader.rs#a_missing_framework_and_one_that_does_not_load_are_errors (macOS only)"
        status: unknown
    human_judgment: true
    rationale: "Linted for both Apple targets, not compiled to a program and not run: the link and the load need a macOS runner (push 2)"
  - id: D5
    description: "The application object of the service and the renderers is one CEF accepts"
    requirement: "MAC-02"
    verification:
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs application_checks (macos_main_thread: application checks passed)"
        status: unknown
    human_judgment: true
    rationale: "The class, its protocols and the flag exist on a Mac only; the check runs first at push 2, and whether CEF accepts them is 06-36's and 06-37's"
  - id: D6
    description: "The feature dox never links"
    verification:
      - kind: other
        ref: "cargo test -p sucrose-engine-cef --features dox --no-run fails: could not open the_feature_dox_of_sucrose_engine_cef_is_for_lints_only.lib"
        status: pass
    human_judgment: false

duration: 28min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 35: CEF on macOS and its application class Summary

**`sucrose-engine-cef` now builds for macOS under one cfg (`has_cef`), a CEF helper process loads the framework before `CefExecuteProcess`, and the service and renderers make their application object as `SucroseApplication` with the three protocols CEF asks for; nothing of the macOS code has run on a Mac yet.**

## Performance

- **Duration:** 28 min
- **Started:** 2026-12-24T23:03:54Z
- **Completed:** 2026-12-24T23:31:30Z
- **Tasks:** 2
- **Files modified:** 14

## Accomplishments

- `cef` is a dependency on macOS x86_64 and aarch64. `has_cef` replaces the copies of the architecture list; what only Windows has is `all(windows, has_cef)`.
- `loader.rs`: `Contents/Frameworks` of Sucrose.app, else `cef/Sucrose CEF.app` beside a development program; a helper looks three folders up. `locate` answers by files only; `load` refuses a framework without code for this processor and returns errors, never panics. cef-rs's `LibraryLoader` is not used.
- A build without the dist fails from both build scripts with the fetch command. `CEF_DOWNLOAD_URL` is no web address.
- `SucroseApplication` answers `isHandlingSendEvent` and `setHandlingSendEvent:` and conforms to CrAppProtocol, CrAppControlProtocol and CefAppProtocol. All three places of `event_loop.rs` take the application from `application::shared`.
- `cargo tree` of the crate for Windows is unchanged; `Cargo.lock` keeps 977 packages (three dependency lines added to the crate).
- 06-PROBE.md `c_cef_protocol` is `yes` on all four images, so the class is made before the framework is loaded, as the plan's first case says. `apps/sucrose/src/render.rs` is untouched.

## Task Commits

1. **Task 1 (tracer): a helper process from main() to CefExecuteProcess, and a build that says what it needs** - `f987c7a3` (feat)
2. **Task 2: the application object CEF accepts** - `aea0b645` (feat)

Comment only, after the tasks: `76cd3634` (docs).

The tracer gate ran the Task 1 check again after its commit (exit 0) before Task 2.

## What was run and what was only read

Run here:
- both `<automated>` commands of the plan (exit 0): `cargo test -p sucrose-engine-cef` (55 passed) and `-p sucrose-platform`, the build without a dist, the package count, workspace clippy on Windows, and in the Linux container (rustc 1.100.1) clippy natively and for both Apple targets (`sucrose-engine-cef` with `dox`, `sucrose-platform` with its tests). The first command failed twice before it passed (a borrow error in `locate`; `eprintln!` in the macOS test).
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` on Windows after the last task.
- the test program of `sucrose-engine-cef` copied into a folder without `libcef.dll`: 55 passed, so none of these tests calls a CEF function. The scheme tests run on macOS too from now on, where a call before `cef_load_library` would crash.
- the `dox` link refusal (D6).

Only read, or not run at all:
- nothing ran on a Mac: the CEF wrapper was not linked, no framework was loaded, `SucroseApplication` was never made.
- the Windows i686 and aarch64 builds (only the x86_64 target is installed here); `build.rs` names their dist folders as `download-cef` does (read).
- the plan's commands ran before the comment commit `76cd3634`; after it only fmt.
- no Sucrose app was started.

## Decisions Made

- The framework folders are built from parents, so they are the plan's `../Frameworks` and `../../..` without `..` in the spelling. These paths are handed on to CEF in 06-36, and Chromium's file layer refuses paths with `..` (from knowledge of `base::File`, not checked in its source here).
- `load` makes the program's path absolute and does not resolve links.
- The message loop's `deliver` and `sendEvent:` each drain an autorelease pool of their own (CEF closes a browser only when its view is deallocated).
- The fetch message adds `(add --arch <arch> for this target)` when the target's processor is not the build machine's.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] A wrong order is reported at error level**
- **Found during:** Task 2
- **Issue:** the plan logs an application object of another class at debug; the orchestrator asked for a reported error. Only a process that runs `EventLoop` reaches `shared`, so there it always means a wrong order. No place asks AppKit for the application before the loop today (`surface.rs` and `save_dialog.rs` ask after it or in the Portal).
- **Fix:** `tracing::error!`, once per process; the existing object is still returned.
- **Committed in:** `aea0b645`

**2. [Rule 2 - Missing Critical] A helper with an argument that is not UTF-8 ends with an error**
- **Found during:** Task 1
- **Issue:** `cef::args::Args::new` reads `std::env::args()`, which panics on such an argument.
- **Fix:** the macOS helper checks `args_os` first and exits with 1.
- **Committed in:** `f987c7a3`

### Differences from the plan's text

- A fourth loader test, macOS only: `a_missing_framework_and_one_that_does_not_load_are_errors`. The case "no code for this processor" has no test of its own here; `lacks_code_for` is tested in `sucrose-engine`.
- The check of the flag stands in for `-[NSApplication sendEvent:]` while it sends one posted event, and sends a second event inside it, so that "a nested event does not clear the flag" is checked too.
- `docs/ARCHITECTURE.md` (not in the plan's file list) says what the crate and the application object do on macOS.
- The plan says the development helper is a link; since 06-33 it is a copy. No comment repeats the old reason.

**Total deviations:** 2 auto-fixed (2 missing critical).
**Impact on plan:** none on its scope.

## Issues Encountered

None.

## Names later plans rely on

No name was renamed.
- `sucrose_engine_cef::loader::{Place, CefFiles, framework_folders, locate, load}`. `Place::{Program, Helper}`; `CefFiles { framework, icu_data, resources, helper }`; `load(place) -> Result<PathBuf, CefError>` exists on macOS only and returns the library's path (errors are `CefError::Load`).
- For 06-36, from `CefFiles::framework` (`<bundle>/Contents/Frameworks/<name>.framework/<name>`): the framework folder is its parent, the bundle is `ancestors().nth(4)`; `browser_subprocess_path` is `CefFiles::helper`.
- cfg `has_cef`, feature `dox`, `CEF_DOWNLOAD_URL`; `build.rs` has its own `CEF_VERSION`, which changes with the pin.
- In `browser.rs` the host and its helpers are `all(windows, has_cef)` (with `test` where they were); 06-36 opens them to macOS. The macOS table of `sucrose-engine-cef` has `objc2`, `objc2-app-kit` (std, NSResponder, NSView, NSWindow) and `objc2-foundation` (std).
- `os_macos::application::shared` (crate-private), Objective-C class `SucroseApplication`. The host of 06-36 cannot see the module; a check of the class name is its way to refuse a wrong application object.
- `macos_main_thread.rs`: `application_checks`, line `macos_main_thread: application checks passed`.

## Next

Not proven yet, and what will prove it (push 2):
- the link of `cef_dll_wrapper` into the programs and the test programs: "Clippy" and "Build the tests" of the three macOS legs. `libcef_dll_dylib.cc` includes no C++ library header, so no `libc++` link line is expected (read, not linked). The arm64 leg's x86_64 check builds the wrapper for the other processor (`PROJECT_ARCH` sets `CMAKE_OSX_ARCHITECTURES`, read).
- the loader: `loader::macos::tests::a_missing_framework_and_one_that_does_not_load_are_errors` in "Test"; a real load in CEF's helper comes with 06-36 and 06-37.
- the application object: `macos_main_thread: application checks passed` in "Test".
- the backstop truth, that these three names are what the pinned CEF checks: the macOS engine test of 06-37.

Until 06-37 wires `locate` into `engines.rs`, a macOS service reports CEF as missing files (before this plan: not in this build), because `BUILT` is true there and `cef_state` still looks for the Windows files. Web themes do not play on macOS either way yet.

A limit: `CEF_DOWNLOAD_URL` is not forced, so a variable of that name in a developer's environment replaces it; the build still fails for the missing dist, but `cef-dll-sys` could then download from that address.

## Known Stubs

None new. The CEF host on macOS still answers `CefError::Unsupported` until 06-36, as the plan says.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

The created files and the three commits were found (checked after writing).

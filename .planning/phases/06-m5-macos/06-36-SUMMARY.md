---
phase: 06-m5-macos
plan: 36
subsystem: infra
tags: [macos, cef, nsview, external-message-pump, chromium-switches, permissions, volume, keychain]

requires:
  - phase: 06-m5-macos
    provides: "06-35: the CEF crate on macOS, its framework loader and SucroseApplication; 06-31: the Round C probe verdict (c_cef_starts yes on the four images, c_cef_keychain silent); 06-33: the side bundle and helper app"
provides:
  - "One CEF host for Windows and macOS; the browser's window or view is the module browser::window (window_win.rs, window_mac.rs)"
  - "macOS switch rules: use-mock-keychain, MediaRouter and AsyncDns off, disable-gpu-compositing and the four media switches dropped"
  - "Every media access request of a page refused on macOS"
  - "The wallpaper volume applied inside a theme's page where the OS has no volume per process"
affects: [06-37, 06-39, 06-47, 06-51]

actuals:
  tokens: 65600
  tasks: 2
  commits: 3
commits: 3
plan_head_before: 7209ac1a4809143ec5df0b5b8035783a8cace1cd
plan_head_after: 23d12d3a0b8821a76fec04cc7d663373ab602ac9

tech-stack:
  added: []
  patterns:
    - "Per-OS window code is one module with the same function names on both systems; the host has no cfg for it"
    - "A rule of one OS is a value of the switch inputs, so every host's tests run it"

key-files:
  created:
    - crates/sucrose-engine-cef/src/browser/window_win.rs
    - crates/sucrose-engine-cef/src/browser/window_mac.rs
  modified:
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-cef/src/engine.rs
    - crates/sucrose-engine-cef/Cargo.toml
    - crates/sucrose-engine-web/src/args.rs
    - crates/sucrose-engine-web/tests/args.rs
    - crates/sucrose-engine-webview2/src/engine.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/src/service.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "On macOS Sucrose turns MediaRouter and AsyncDns off and sets alternate_error_pages.enabled to false, so that CEF itself raises no local network question (most probable cause, not proven)"
  - "A user switch that Sucrose sets or drops on macOS is left out however it is written (case, leading dashes, =value)"
  - "The macOS start waits up to 30 s, pumping, for CEF's context before it makes the browser; Windows does not wait"

patterns-established:
  - "The external message pump is entered through PumpGuard only"

requirements-completed: []

coverage:
  - id: D1
    description: "The Windows window code moved into window_win.rs and the host stays as it was on Windows"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-engine-cef (59 passed), with the five tests the plan names"
        status: pass
      - kind: other
        ref: "the planned command line of CEF and WebView2 for 64 input combinations with the legacy defaults, before and after: identical (temporary test, not committed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The browser is a child view of the surface view on macOS: opens, follows its size, hides and closes"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "cargo clippy -p sucrose-engine-cef --features dox --all-targets for aarch64-apple-darwin and x86_64-apple-darwin -- -D warnings"
        status: pass
    human_judgment: true
    rationale: "Linted only: no macOS code of this plan has been linked or run; push 2 and 06-37 are the first run"
  - id: D3
    description: "The macOS switch rules: mock keychain, no local network discovery, dropped switches, shown in the arguments editor"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-web/tests/args.rs (the four macos_* tests; 23 passed)"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/settings_host.rs#the_cef_arguments_answer_names_the_mock_keychain_on_macos_only"
        status: pass
    human_judgment: false
  - id: D4
    description: "On macOS no keychain dialog and no local network question appear, and a page gets no microphone, camera or screen"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Only a Mac shows it: the permission test of 06-37 and the real Mac"
  - id: D5
    description: "A theme's page is heard at the wallpaper volume where the OS has no volume per process"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/browser.rs#the_document_script_is_the_page_volume_then_the_time_base"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/engine.rs#a_theme_page_applies_the_volume_itself_only_where_the_sessions_cannot_carry_it"
        status: pass
    human_judgment: true
    rationale: "The choice and the script are tested; that a page on a Mac is heard at that level is not"
  - id: D6
    description: "A Heavy pause hides the view, freezes the page and waits for its frames on resume"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Shared code with a macOS set_shown that has not run"

duration: 22min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 36: The CEF browser host on macOS Summary

**One CEF host now serves Windows and macOS, with the browser as a child view of the surface on a Mac, the mock keychain, no local network discovery, every media request refused and the volume set inside the page; the macOS code is linted for both Apple targets and has not run.**

## Performance

- **Duration:** about 22 min
- **Started:** 2026-12-24T23:43Z
- **Completed:** 2026-12-25T00:05Z
- **Tasks:** 2
- **Files modified:** 12

## Accomplishments

- `browser::window` holds what differs: `load_library`, `settings_paths`, `prepare_context`, `window_info`, `devtools_window_info`, `show`, `set_shown`, `resize`, `destroy`, `pooled`, `wait_step`, `OsEvent`, `Input`. Pump, handlers, scheme, settings, close loop and freeze are shared.
- On macOS the view is as large as the surface view and follows it by its autoresizing mask; the assignment's rectangle plays no part. The close removes it from its superview inside an autorelease pool, and nothing keeps a reference to it.
- The start on macOS loads the framework and finds the helper before any CEF call (`CefError::Load`, which the engine reports as `EngineError::Missing`), then waits for `OnContextInitialized`.
- The pump is never entered again while it runs (`PumpGuard`, as cefclient does it).
- `use-mock-keychain` is Sucrose's own switch on macOS, shown read-only in the editor.

## What this changes for a page on macOS

- No microphone, camera or screen: every request is refused (Round D adds the microphone and the camera with macOS's own one-time question).
- No Cast to a device (`MediaRouter` off). Names are resolved by macOS and not by Chromium's own DNS client (`AsyncDns` off). A page that failed to load shows the plain error page without Chromium's online lookup.
- A page that talks to a device of the home network or to a `.local` name still raises macOS's question about local network devices: the connection itself needs the permission. Round D words it.
- A sound the page volume script does not reach is not turned down; mute reaches everything.
- Keys and clicks do not reach a page yet (Round D).

## Task Commits

1. **Task 1 (tracer): the shared host and the macOS window module** - `a8e3b474` (feat)
2. **Task 2 RED: failing tests for the macOS switch rules** - `228ae3bb` (test)
3. **Task 2 GREEN: switches, permissions, volume and pauses** - `23d12d3a` (feat)

The tracer gate ran the Task 1 check again after its commit (exit 0) before Task 2.

**TDD:** in `228ae3bb` four tests of `tests/args.rs` and the new settings host test failed on their assertions (19 passed and 4 failed; 62 passed and 1 failed). That commit also carries the `mac` field and parameter without any behaviour, so the tests compile. The tests of the volume choice and of the document script came with their functions in the GREEN commit. `check tdd-red-evidence` was not run (no adapter for cargo's output).

## What was run and what was only read

Run here:
- both `<automated>` commands of the plan (final exit 0): `cargo test -p sucrose-engine-cef`, `-p sucrose-engine-webview2`, `-p sucrose-engine-web --test args`, `-p sucrose -- settings_host::`, workspace clippy on Windows, and in the Linux container (rustc 1.100.1) clippy natively for the workspace and for both Apple targets of `sucrose-engine-cef` with `dox`.
- the first run of the Task 2 command failed in the container: `rust_i18n` could not read a Portal locale file from the mounted checkout (`Cannot allocate memory (os error 12)`); the same command passed when run again.
- `cargo fmt --all --check` after the last task.
- the Windows switch lists before and after (D1).

Only read, or not run at all:
- nothing ran on a Mac: not `window_mac.rs`, not the context wait, not the preference, not the permission handler.
- `cargo test --workspace` was not run by this executor (the orchestrator's gate).
- the CEF facts used here come from the probe (`xtask/data/macos-probe/RoundCCef.mm`, 06-PROBE.md) and the locked crate sources.
- no Sucrose app was started.

## Decisions Made

- The three measures against the local network question follow the probe verdict's "What it means"; that they are enough is most probable, not proven. No entry in `docs/DECISIONS.md` was added.
- On macOS a feature list Sucrose appends is joined with one already on CEF's command line, so nothing CEF or a user disabled is dropped.
- `CefStart::subprocess_path` stays and is read by the Windows module only.
- The close loop keeps its limits (5 s from the start of the close, the view removed at `DoClose` or after 3 s).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] Local network discovery off on macOS**
- **Found during:** Task 2
- **Issue:** the plan's action does not name it; the probe saw macOS's local network question while CEF ran.
- **Fix:** `disable-features=MediaRouter,AsyncDns` among Sucrose's switches and `alternate_error_pages.enabled=false` on the global request context, with the test `macos_switches_off_what_searches_the_local_network_and_keeps_the_other_disabled_features`.
- **Committed in:** `23d12d3a`

**2. [Rule 2 - Missing Critical] The context wait and the pump guard**
- **Found during:** Task 1
- **Issue:** `CreateBrowserSync` gives nothing before the context is ready, and the external pump must not be entered twice.
- **Fix:** `wait_until` with `CONTEXT_TIMEOUT` (macOS only) and `PumpGuard` (shared; on Windows nothing changes unless a call is re-entered), each with a test.
- **Committed in:** `a8e3b474`

**3. [Rule 2 - Missing Critical] Other spellings of a user switch**
- **Found during:** Task 2
- **Issue:** a name in another case, with dashes or with `=value` would have stayed beside Sucrose's switch or been left only to the name check.
- **Fix:** `effective_switches` compares a reduced name for CEF on macOS; tested for the mock keychain and the four media switches.
- **Committed in:** `23d12d3a`

### Differences from the plan's text

- The Windows function that hides and shows the two windows is now `set_windows_shown`, because `set_shown(&Browser, bool)` is the module's name for both systems; the moved test calls it by the new name. No other test changed; the existing pump test is untouched.
- `window_info` returns a `Result` (macOS can lack the view).
- `docs/FEATURES.md` also got its sentence on the network discovery.

**Total deviations:** 3 auto-fixed (3 missing critical).
**Impact on plan:** none beyond its scope.

## Issues Encountered

None besides the container's read error above.

## Names later plans rely on

No public name was renamed.
- Module `browser::window`: `window_win.rs`, `window_mac.rs`.
- `SucroseInputs::mac`; `settings_host::arguments_answer(engine, settings, windows_build, mac)`; `args::{MOCK_KEYCHAIN_SWITCH, is_feature_list, join_feature_lists}`.
- `CefStart::page_volume`, `CefHost::set_page_volume`, `browser::document_script`.
- Log lines a runner test can look for: `page loaded`, `browser view shown`, `a page asked for the microphone, the camera or the screen, which is refused`, `page volume script registered at document start`, `page volume applied`, `heavy pause`, `the page produces frames again after the resume`, `the CEF browser closed`, `the CEF browser did not close in time, CEF shuts down anyway`.
- For 06-37: its permission test should also look for a window of `UserNotificationCenter` (the local network question), as the probe's word `notice` did.

## Next

Not proven yet, and what will prove it (push 2 and 06-37 unless said otherwise):
- `window_mac.rs` links and runs: "Build the tests" of the macOS legs, then the macOS engine test.
- the host tests of `browser.rs` now compile and run on macOS too (`the_life_span_handler_never_lets_cef_close_the_desktop_window` among them) without a loaded framework: "Test" of the macOS legs.
- the context gets ready inside 30 s when the renderer starts CEF before its loop runs (`render.rs` does so): `page loaded`.
- the close by deallocating the view: `the CEF browser closed` with its elapsed time.
- no keychain and no local network question, and no camera or microphone for a page: the permission test.
- the volume in the page, the Heavy pause with a hidden view, DevTools' window: the engine test and the real Mac.
- WebGL, a real theme's picture and CEF's codecs: `06-REAL-MAC.md` (06-37 writes the WebGL row).

## Threat Flags

None. No new endpoint, path or file access.

## Known Stubs

None. Input to a page on macOS answers `false` until Round D, as the plan says.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

The two created files, this SUMMARY and the three commits were found (checked after writing).

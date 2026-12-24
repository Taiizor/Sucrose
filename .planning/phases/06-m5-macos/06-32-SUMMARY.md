---
phase: 06-m5-macos
plan: 32
subsystem: engines
tags: [macos, mach-o, wkwebview, webview2, engine-detection, settings-compatibility]

requires:
  - phase: 06-m5-macos
    provides: "06-31: the Round C verdict in 06-PROBE.md and D-58 (read; nothing here depends on an engine starting)"
provides:
  - "EngineId::OsWebView: the stored name WebViewLive means the OS's own web view, named WKWebView on macOS and WebView2 elsewhere (D-081)"
  - "sucrose_engine::mach_o: the architectures of a Mach-O file from its header, without loading it"
  - "libmpv and libVLC without code for this processor are reported as having no build for it"
  - "no Visual C++ Redistributable or WebView2 Runtime line in the service log where neither exists"
affects: [06-33, 06-36, 06-37, 06-39, 06-40, 06-41, 06-44, 06-51]

actuals:
  tokens: 24000
  tasks: 2
  commits: 4
plan_head_before: 5167ce3d8e9ca63a0e8d76ba84dc41a5e319a061
plan_head_after: aa1bdf6baed2e3b5fd659d0cf1fb016dcc5fe300
commits: 4

tech-stack:
  added: []
  patterns:
    - "An engine library's architecture is read from its file header by a closure beside `exists`; the service loads nothing"
    - "A name that differs per OS comes from a public function over a private one that takes the OS as a parameter, so both answers are tested on every OS"

key-files:
  created:
    - crates/sucrose-engine/src/mach_o.rs
  modified:
    - crates/sucrose-engine/src/choice.rs
    - crates/sucrose-engine/src/lib.rs
    - apps/sucrose/src/engines.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/service/properties.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "D-081: WebViewLive means the OS web view on every OS (06-CONTEXT D-21)"
  - "An arm64 slice counts only with CPU subtype 0; an arm64e slice does not count; a header that is cut, oversized or no Mach-O is never 'lacks'"

requirements-completed: []

coverage:
  - id: D1
    description: "WebViewLive is one engine identity from the settings to the renderer, with the OS's name in logs, reasons and the tray tooltip"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine/src/choice.rs#the_os_web_view_has_its_name_per_os"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_tooltip_of_a_fallback_names_the_engine_that_plays_and_the_one_that_is_missing"
        status: pass
    human_judgment: false
  - id: D2
    description: "A settings file from Windows keeps its four engine names on a Mac-like report: CEF, mpv and mpv play, the application is refused"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#a_windows_settings_file_keeps_its_engine_names_and_plays_on_a_mac_or_is_refused"
        status: pass
    human_judgment: false
  - id: D3
    description: "A library without code for this processor is 'no build', read from the Mach-O header"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine/src/mach_o.rs (four tests, synthetic headers)"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#a_library_without_code_for_this_processor_has_no_build_for_it"
        status: pass
    human_judgment: false
  - id: D4
    description: "The macOS and Linux service logs have no Windows prerequisite line; Windows keeps both"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#the_windows_lines_are_written_where_windows_answers"
        status: pass
    human_judgment: true
    rationale: "The log of a service on a Mac has not been read yet; push 2 (06-37) gives it"
  - id: D5
    description: "An arm64 package copied to an Intel Mac says so in the Portal (backstop truth)"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "The alert is built in 06-40, and a real Mac of the other kind is real-Mac material"

duration: 14min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 32: The OS web view and Mach-O detection Summary

**WebViewLive is now the operating system's own web view (`EngineId::OsWebView`, "WKWebView" on macOS), and a libmpv or libVLC file without code for this processor is reported as having no build, read from its Mach-O header without loading it.**

## Performance

- **Duration:** 14 min
- **Started:** 2026-12-24T21:30:52Z
- **Completed:** 2026-12-24T21:44:40Z
- **Tasks:** 2
- **Files modified:** 11

## Accomplishments

- `EngineId::WebView2` renamed to `EngineId::OsWebView` in every caller. Stored names, IPC wire form (`crates/sucrose-ipc` unchanged), property sets and behavior on Windows and Linux are as before; `WebEngine::WebView2` keeps its name.
- `crates/sucrose-engine/src/mach_o.rs`: thin and fat headers, at most 32 slices, 4096 bytes read, no unsafe, no new package.
- The service writes the two prerequisite lines only where Windows answers, and the "engines detected" line has the field `os_web_view` instead of `webview2`.
- Decision number taken in `docs/DECISIONS.md`: **D-081**.

## Task Commits

1. **Task 1 (tracer): the OS web view from the settings to the renderer** - `d22f87eb` (test), `50b68282` (feat)
2. **Task 2: engine files without code for this Mac, a log without Windows lines** - `a0e8c1c0` (test), `aa1bdf6b` (feat)

The tracer gate ran the Task 1 check again after its commit (exit 0) before Task 2.

## TDD

Both RED runs used libtest's JUnit output of the built test binary (`RUSTC_BOOTSTRAP=1`, `-Z unstable-options --format junit`), because the plain cargo text is no format `check tdd-red-evidence` reads. The records are in the ignored folder `.gsd/tdd-evidence/06-32/`; all three returned `RED_EVIDENCE_OK`.

- RED 1: `the_os_web_view_has_its_name_per_os` failed on `left: "WebView2", right: "WKWebView"` (the stub answered WebView2 for both). Semantic assessment: the target ran and failed on the planned assertion.
- RED 2: `a_thin_header_has_one_architecture` (stub reader answers nothing) and `a_library_without_code_for_this_processor_has_no_build_for_it` (`Installed` where `Unsupported { Architecture }` was expected) failed on their assertions; `the_windows_lines_are_written_where_windows_answers` failed too (the redistributable line was written without an answer). Same assessment.
- At `a0e8c1c0` the build has one dead-code warning (`HEAD_LEN` in the stub), so `clippy -D warnings` is not clean at that one commit.
- `a_windows_settings_file_keeps_its_engine_names_and_plays_on_a_mac_or_is_refused` records behavior that already existed; it came with the GREEN commit and never failed.

## What was run and what was only read

Run here:
- the two `<automated>` commands of the plan (exit 0; the second one needed three tries, see Issues);
- `cargo test -p sucrose --bin sucrose`: 1316 passed, 0 failed; `cargo test -p sucrose-engine`; `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` on Windows (exit 0);
- in the Linux container (rustc 1.100.1): clippy of the whole workspace natively, and of `sucrose-engine` for `aarch64-apple-darwin` and `x86_64-apple-darwin`;
- 60 runs each of the app's `engines::` tests and of the `mach_o` tests: no failure.

Of the macOS side, what ran is the Apple-target clippy of `sucrose-engine` and the tests that take the OS or its answers as a parameter, on Windows. `apps/sucrose` was not linted for an Apple target; this plan adds no `cfg` arm there, and a search for `EngineId::WebView2` over `crates` and `apps` finds nothing.

Not run: nothing ran on a Mac, the header reader has read no real dylib, and no Sucrose app was started on this machine.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Two engine tests could share one scratch folder**
- **Found during:** Task 2
- **Issue:** `Folder::with` in the tests of `engines.rs` named its folder by the process id and the number of files. The new architecture test and `engines_next_to_the_executable_are_found_without_loading_anything` both have one file, run at once and each removes the folder.
- **Fix:** every call gets a folder of its own (a per-process counter).
- **Files modified:** apps/sucrose/src/engines.rs
- **Verification:** 60 runs of `engines::` without a failure
- **Committed in:** `aa1bdf6b`

**Total deviations:** 1 auto-fixed (1 bug, test code).
**Impact on plan:** none on the product.

## Issues Encountered

The `<automated>` command of Task 2 failed twice with all 34 tests passed: the log takes stdout and stderr together, and a "Running" line of cargo landed inside the line of `libvlc_is_installed_when_its_library_core_and_plugins_are_in_the_vlc_folder`, so `grep "... ok"` did not match. The third run exited 0.

## Names later plans rely on

- Renamed: `EngineId::WebView2` is now `EngineId::OsWebView`.
- New: `sucrose_engine::os_web_view_name()`; `sucrose_engine::mach_o::{code_in, lacks_code_for}`.
- New in the app (private to `engines.rs`): `library_state(found: Option<&Path>, lacks_code: &dyn Fn(&Path) -> bool)`, `log_windows_prerequisites(found, webview2_built, runtime)`.
- `detect_with` takes `lacks_code` after `exists`: `(exe_dir, path_var, exists, lacks_code, vc_missing, webview2_version)`. 06-37 adds CEF to the architecture question.
- Log field `os_web_view` (was `webview2`) in "engines detected".
- Tests: `the_os_web_view_has_its_name_per_os`, `a_windows_settings_file_keeps_its_engine_names_and_plays_on_a_mac_or_is_refused`, `a_library_without_code_for_this_processor_has_no_build_for_it`, `the_windows_lines_are_written_where_windows_answers`, and the four of `mach_o.rs`.

## Next

Not proven yet, and what will prove it:
- The new tests on macOS: the test step of the macOS legs at push 2 (06-37).
- The header reader on real files: the macOS service tests of the same run play with the fetched libmpv on arm64 and Intel; a reader that wrongly said "lacks" would report it as having no build and fail them. That a wrong-architecture package is named so is proven with synthetic headers only.
- The macOS log: the app test logs of push 2 should have no "Visual C++ Redistributable" and no "WebView2 Runtime" line. 06-37 adds the run id to `deferred-items.md`, whose entry now says "resolved in code (06-32); run evidence pending".
- The Portal still says "WebView2" on macOS: 06-40 builds the labels (planned, no change here).

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

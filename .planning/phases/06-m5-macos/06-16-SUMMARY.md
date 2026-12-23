---
phase: 06-m5-macos
plan: 16
subsystem: infra
tags: [macos, objc2, nsworkspace, nssavepanel, quicklook, cflocale, known-folders, monotonic-clock]

requires:
  - phase: 06-m5-macos
    provides: "06-10/06-15: os_macos.rs as the macOS Platform implementation, macos_reads.rs and macos_main_thread.rs as the runner tests"
provides:
  - "os_ui_language, open_url and open_settings_pane (SettingsPane::LoginItems) on macOS"
  - "known_folders of macOS for the folder guard, device_names (hw.model) and monotonic_ns (CLOCK_MONOTONIC_RAW)"
  - "pick_save_path (NSSavePanel) and shell_thumbnail (Quick Look) on macOS; capabilities known_folders, save_dialog and shell_thumbnail true"
affects: [06-17, 06-21, 06-25, 06-29, real-Mac session]

actuals:
  tokens: 26200
  tasks: 2
  commits: 2
commits: 2
plan_head_before: 94dea55a4ab56ffea41a988b72bc19c484e34160
plan_head_after: 579c5fa89f972c62585a1e35c09eed8837f66928

tech-stack:
  added: []
  patterns:
    - "A framework without a crate is bound through the Objective-C runtime with an empty #[link] block (QuickLookThumbnailing)"
    - "A call that needs the main thread refuses to be made on it and otherwise sends to the main queue and waits on a channel"

key-files:
  created:
    - crates/sucrose-platform/src/os_macos/shell.rs
    - crates/sucrose-platform/src/os_macos/save_dialog.rs
    - crates/sucrose-platform/src/os_macos/thumbnail.rs
    - crates/sucrose-platform/src/known_mac.rs
    - crates/sucrose-platform/src/save_name.rs
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/tests/macos_reads.rs
    - crates/sucrose-platform/tests/macos_main_thread.rs
    - crates/sucrose-core/src/language.rs
    - docs/FEATURES.md

key-decisions:
  - "The save panel also gets the filter's extensions as its allowed file types (deprecated setAllowedFileTypes), so its question before replacing a file is about the name that is written"
  - "The thumbnail's CGImage is turned into pixels inside Quick Look's completion handler; only the finished Thumbnail crosses to the waiting thread"

requirements-completed: []

coverage:
  - id: D1
    description: "Every one of the 25 languages is found from the identifier form macOS gives"
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/language.rs#every_language_is_found_from_the_form_macos_gives"
        status: pass
    human_judgment: false
  - id: D2
    description: "The settings pane has fixed targets and System Settings is asked only when the pane's address is refused"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/lib.rs#the_settings_pane_has_one_fixed_address, a_refused_pane_opens_system_settings_itself"
        status: pass
    human_judgment: false
  - id: D3
    description: "macOS lists the folders the guard refuses, its preferred language, its model and one clock for every process; open_url refuses what is not https"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/known_mac.rs#the_mac_folders_the_guard_refuses_are_listed_once, the_home_folder_is_the_profile"
        status: pass
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_reads.rs#the_language_the_device_and_the_folders_of_this_mac_are_read, the_shared_clock_never_goes_back, an_address_that_is_not_https_is_refused, system_settings_is_where_the_fallback_looks"
        status: unknown
    human_judgment: true
    rationale: "The macOS code has only been type-checked and linted for the two Apple targets; it first runs on a macOS runner at push 3 (06-17)"
  - id: D4
    description: "The save panel comes up for a thread that is not the main one, a cancel answers nothing, and the filter's extension is put on a name without it"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/save_name.rs#the_extensions_of_a_legacy_filter_are_read, a_name_without_the_extension_gets_the_first_one, a_name_with_an_allowed_extension_stays_as_it_is, a_filter_for_every_file_adds_nothing"
        status: pass
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_main_thread.rs#save_panel_checks"
        status: unknown
    human_judgment: true
    rationale: "Not run on a Mac yet; whether the panel comes in front and what macOS asks for the Desktop can only be seen on a real Mac, and no test chooses a path in the panel"
  - id: D5
    description: "A GIF gets an upright RGBA thumbnail from Quick Look and a missing file an OS error"
    requirement: "MAC-04"
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/lib.rs#a_picture_is_scaled_down_to_the_side_it_may_have, premultiplied_colors_become_straight"
        status: pass
      - kind: integration
        ref: "crates/sucrose-platform/tests/macos_reads.rs#a_gif_gets_a_thumbnail_and_a_missing_file_an_error, the_tone_video_thumbnail_is_reported"
        status: unknown
    human_judgment: true
    rationale: "Quick Look runs only on a macOS runner (push 3, 06-17), where the framework also has to link for the first time"

duration: 16min
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 16: Small OS services on macOS Summary

**The language, web addresses, one System Settings pane, the known folders, the save panel, Quick Look thumbnails, the model identifier and a shared monotonic clock now exist in the macOS platform layer. The macOS code is linted for both Apple targets and has not run on a Mac yet.**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-23T05:50:35Z
- **Completed:** 2026-12-23T06:07:15Z
- **Tasks:** 2
- **Files:** 13 (5 new, 8 modified)

## Accomplishments

- `os_macos/shell.rs`: the first preferred language (`CFLocaleCopyPreferredLanguages`), `open_url` through NSWorkspace after the https check, `open_settings_pane` from the enum `SettingsPane` with System Settings as the second target, the home folder, `hw.model` with "Apple Inc.", and `CLOCK_MONOTONIC_RAW`.
- `known_mac.rs`: home, Desktop, Documents, Downloads, /Applications, ~/Applications, /System and /Library for the folder guard, compared without regard to case.
- `os_macos/save_dialog.rs`: an `NSSavePanel` on the main thread for a caller on another thread, on the Desktop, with the given name.
- `os_macos/thumbnail.rs`: `QLThumbnailGenerator`, thumbnail representation only, at most 10 s, straight RGBA with the top row first.

## Threads

| Call | Thread | Wrong thread |
|---|---|---|
| `os_ui_language`, `known_folders`, `device_names`, `monotonic_ns` | any | none |
| `open_url`, `open_settings_pane` (NSWorkspace) | any | none |
| `pick_save_path` | not the main thread; the main run loop has to be running | from the main thread it returns `None` at once (checked by the runner test). From another thread of a process that runs no main loop it would wait for ever; the service always runs one |
| `shell_thumbnail` | a worker thread | on any thread it ends within 10 s |

## A quit while the save panel is open

Read from the code, not run: `open_log_file_dialog` in `apps/sucrose/src/service.rs` drops the thread's handle, nothing joins it, and the one-dialog flag is read only by the next click. The waiting thread and the panel therefore end with the process, so the quit does not hang and no panel stays. While the service is still shutting down after its loop ended, the panel may stay on screen without answering until the process ends.

## Task Commits

1. **Task 1: language, addresses, the settings pane, known folders, device name, clock** - `e387e945` (feat, tracer)
2. **Task 2: the save panel and the thumbnail** - `579c5fa8` (feat)

Tracer gate: the verify of Task 1 was run again after its commit and passed, then Task 2 started.

## What ran and what did not

Ran:

- The verify command of Task 1 (twice) and of Task 2, as written in the plan: the new tests by name, the Windows lints, and in the Linux container clippy for `aarch64-apple-darwin`, `x86_64-apple-darwin` and native Linux with rustc 1.100.1. All exit 0.
- `cargo test -p sucrose-platform` on Windows: 468 passed, 0 failed, 11 ignored. `cargo test -p sucrose-core language`: 13 passed.
- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` on Windows: exit 0.
- Cargo.lock is unchanged at 976 packages.

Not run: `cargo test --workspace` (the orchestrator's gate), and every line of the macOS code. No app was started on this machine.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] The panel knows the allowed extensions**

- **Found during:** Task 2
- **Issue:** With the extension added only after the panel closed, a typed name without it could become the name of a file that exists, and the panel would not have asked before it was replaced.
- **Fix:** The filter's extensions are set with `setAllowedFileTypes:`, so the panel adds the extension itself and asks about the final name. `with_filter_extension` still runs on the answer. The method is deprecated; its replacement takes `UTType` of a framework no crate of the workspace binds.
- **Files modified:** crates/sucrose-platform/src/os_macos/save_dialog.rs
- **Verification:** Lints only. The panel's behaviour is not proven on a Mac.
- **Committed in:** `579c5fa8`

**2. [Note 13 - Docs kept true] Two FEATURES rows corrected**

- **Found during:** Task 2
- **Issue:** "Create for all six types" said that macOS lists no known folders and has no shell thumbnail, "Tray icon and menu" that macOS has no save dialog.
- **Fix:** The three sentences were corrected, each marked "not yet run on a Mac". 06-17 writes these rows again from its CI record. The folder sentence belongs to Task 1 and went into the Task 2 commit.
- **Files modified:** docs/FEATURES.md
- **Committed in:** `579c5fa8`

### Smaller differences from the plan's wording

- The CGImage is drawn inside Quick Look's completion handler instead of being handed to the caller (CoreGraphics objects are not `Send` in the bindings). The caller still waits at most 10 s.
- Beside the planned names: `known_mac::without_home` (a user with no home folder still gets /Applications, /System and /Library) and two pure functions in lib.rs, `fit_within` and `un_premultiply`, with a test each.
- The save panel check also asserts that a call from the main thread answers `None` and that no panel is left on screen.

---

**Total deviations:** 2 auto-fixed (1 missing critical, 1 docs). **Impact:** no scope added beyond them.

## Issues Encountered

- The first Windows lint of Task 2 failed because `NSArray::iter` is not enabled for the test; the test now indexes the array. No other failure.
- The native Linux lint still prints Cargo's `unused dependency tracing` warning for `sucrose-platform`. It is older than this plan and already in `deferred-items.md`.

## Decisions Made

No entry was added to docs/DECISIONS.md (the last one stays D-075). The two choices of this plan are listed under `key-decisions`.

## Notes for later plans

- macOS now fills `device_names`, so analytics and crash reports carry the model identifier and "Apple Inc.", under the same consent as on Windows; the privacy policy already names device model and manufacturer.
- QuickLookThumbnailing is linked into every macOS binary that links `sucrose-platform`. Its memory cost has not been measured.
- No row was added to 06-REAL-MAC.md (this plan names none). For 06-25: the save panel of the accessory service in front of other windows, the question macOS may ask for the Desktop, choosing a name in the panel, and whether macOS accepts the Login Items pane address.

## Names later plans rely on

No plan name was renamed.

- Platform: `SettingsPane::{LoginItems, url, targets}`, `Platform::open_settings_pane`, lib.rs `open_first`, `fit_within`, `un_premultiply`
- Modules: `known_mac::{folders, without_home}`, `save_name::{filter_extensions, with_filter_extension}`, `os_macos/{shell, save_dialog, thumbnail}.rs`
- Tests: `macos_reads.rs` with `the_language_the_device_and_the_folders_of_this_mac_are_read`, `the_shared_clock_never_goes_back`, `an_address_that_is_not_https_is_refused`, `system_settings_is_where_the_fallback_looks`, `a_gif_gets_a_thumbnail_and_a_missing_file_an_error`, `the_tone_video_thumbnail_is_reported`; `save_panel_checks` in `macos_main_thread.rs`
- Runner lines: `macos_main_thread: save panel checks passed`, `macos_reads: tone video thumbnail ...`
- Variable read by a test only: `SUCROSE_TEST_CLOCK_CHILD`

## Requirements

MAC-01 and MAC-04 are not marked: only 06-29 decides them, from its table. `requirements-completed` is empty and REQUIREMENTS.md is unchanged.

## User Setup Required

None - no external service configuration required.

## Next: what is not proven yet

| Not proven | Where it will be |
|---|---|
| The language, model, folders and clock reads | push 3 (06-17): `macos_reads: preferred language`, `device`, `known folders`, `clock before` |
| `open_url` refusing, System Settings being at its place | push 3: `macos_reads: open_url(...)`, `... is a folder: true` |
| An https address opening in the browser; the Login Items pane opening | no runner line (the tests open nothing): real Mac, and the button of 06-21 |
| The save panel from another thread, the cancel, no panel left | push 3: `macos_main_thread: the save panel after`, `the save panel showed after` (it lists the windows), `save panel checks passed` |
| Choosing a name in the panel (the extension, the replace question) and the panel in front | no runner line: real Mac |
| QuickLookThumbnailing linking with minimum 14.2 on arm64 and x86_64 | push 3: the build of the three macOS legs. A universal package is linked from these two targets; its own link is not checked here |
| The GIF thumbnail (colors, row order) and the missing file's error | push 3: `macos_reads: GIF thumbnail`, `thumbnail of a missing file` |
| Whether Quick Look draws the tone AVI | push 3: `macos_reads: tone video thumbnail` |

## Next Phase Readiness

06-17 can go on: `pick_save_path` and the `save_dialog` capability are in place for the menu's Create Log File.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-23*

## Self-Check: PASSED

The two task commits are ancestors of HEAD and the five new files exist. This covers files and commits only; what has not run is listed under "Next".

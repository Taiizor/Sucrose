---
phase: 05-m4-product-features
plan: 116
subsystem: lock-screen
tags: [lock-screen, still-image, winrt, lockscreen-api, portal-protocol, capabilities, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-115 LockScreenWorker, Portal protocol 19, InstalledState, live_support; 05-12 thumbnail_file and wallpaper_file"
provides:
  - "sucrose_platform::lock_picture::{choose_previous, read_current, set_picture, file_uri_to_path, CurrentPicture, PictureSource} and Capabilities::lock_screen_picture"
  - "LockModeView::{Off, Live, Picture} and LockScreenView::{mode, previous_picture_kept} (still protocol 19)"
  - "apps/sucrose/src/lock_picture.rs: render_still, PictureState, PictureFiles, previous_extension"
  - "the picture mode of the lock screen worker: PictureOs, ApplyPlan::{Picture, Restore}, support_of, the previous picture saved once and restored on Off"
affects: [05-117, 05-118, 05-121, 05-122]
actuals:
  tokens: 60000
  tasks: 2
  commits: 3
tech-stack:
  added: []
  patterns: ["injected PictureOs: the real WinRT calls only in Deps::product, every test uses an in-memory fake", "pure choose_previous with counting readers"]
key-files:
  created:
    - apps/sucrose/src/lock_picture.rs
    - crates/sucrose-platform/src/lock_picture.rs
    - crates/sucrose-platform/src/os_windows/lock_picture.rs
  modified:
    - apps/sucrose/src/lock_screen.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "Live support offered to the Portal is support_of: Supported/NotChecked as 05-115 reported, StillImageOnly where the DLL cannot play (still-image-only build, or a WOW64 package) AND lock_screen_picture is true, Unsupported only when both capabilities are false"
  - "Mode precedence in the view: Live (registered and enabled) over Picture (Picture.json present) over Off; enabled is true for Live and Picture; previous_picture_kept is true only while a saved Previous.* file is held (so the dialog reads it together with mode)"
  - "The previous picture is saved only when no Picture.json and no Previous.* exist; a picture whose bytes are not jpg, png or bmp counts as unknown (not saved)"
  - "Off in picture mode follows the live rule of 05-115: it acts only when the resolved theme is the one in Picture.json"
requirements-completed: []
plan_head_before: a0e7017348016d342ef9458a3309cfbe02f162e4
plan_head_after: 5c1133850fb7ca4ab12bf4d784f684f46d3765c9
commits: 3
duration: 30min
completed: 2026-12-17
status: complete
---

# Phase 5 Plan 116: Still-image fallback with the previous picture kept Summary

**Where live lock screen playback cannot run, Apply draws the theme's thumbnail with the chosen Fit on the primary monitor's size and sets it through the WinRT lock screen API (no prompt), saves the person's own picture once (original file, else picture stream) and sets it back on Off; the capability rule reports Unsupported only when neither live playback nor the picture is available.**

## Performance

- **Duration:** about 30 min
- **Tasks:** 2 (Task 1 tracer, Task 2 TDD)
- **Files modified:** 15 (3 new)

## Accomplishments

- Platform: `lock_picture` (every OS): `choose_previous` (original file first, the stream only when the first gave nothing, empty bytes count as nothing), `file_uri_to_path`, `read_current`, `set_picture`. The Windows side (`os_windows/lock_picture.rs`) runs each call on a thread with its own multithreaded WinRT apartment (`RoInitialize`/`RoUninitialize`, SAFETY comments), reads `OriginalImageFile` then `GetImageStream`, sets through `StorageFile` and `SetImageFileAsync`. `Capabilities::lock_screen_picture` is true on Windows, false on macOS and Linux (stubs return Unsupported). No new package; the windows crate gained features only (`Foundation`, `Storage`, `Storage_Streams`, `System_UserProfile`, `Win32_System_WinRT`), `Cargo.lock` has no diff.
- ipc: `LockModeView`, `LockScreenView::{mode, previous_picture_kept}`, protocol still 19.
- Service: `render_still` (nearest neighbour, black bars for Fit, crop for Cover, stretch for Fill, 1:1 for Center, pixel and size caps), `PictureFiles` (`LockScreen/Picture.json`, `LockScreen/Previous.<ext>`, `Cache/LockScreen/Picture.png`, atomic writes), the worker's picture mode, Off restore, the registered-provider removal first, the unsupported rule.

## Task Commits

1. **Task 1 (tracer): the still Apply** - `da4e5f5d` (feat). Verify (named tests, platform test, build of sucrose and sucrose-portal, grep for GetImageStream) was re-run and passed before Task 2.
2. **Task 2 (tdd):**
   - RED - `dfde35f9` (test)
   - GREEN - `5c113385` (feat)

## TDD Gate Compliance (Task 2)

RED (`dfde35f9`): 4 of the 5 new tests failed on the planned assertion: `off_restores_the_saved_previous_picture_and_forgets_it` (1 set call, expected 2: Off fell through to the live path), `off_without_a_saved_previous_picture_leaves_the_picture_and_the_view_says_so` (state still present after Off), `still_image_only_with_a_registered_provider_removes_it_first_and_a_refusal_changes_nothing` (Applied, expected Refused), `a_platform_without_either_lock_screen_capability_reports_unsupported` (Applied, expected Failed). Already green at RED, honestly: `the_previous_picture_falls_back_to_the_image_stream_when_the_original_file_is_unknown` (the service stores whatever the fake's reader gave; the original-file-then-stream order is proven in the platform by `choose_previous`). cargo's output is not a format of `check tdd-red-evidence`, so the classifier was not run; the semantic assessment is from the panic messages in `target/vlog/116-2-red.log`. GREEN: all 22 lock_picture and lock_screen tests pass.

## Decisions Made

See key-decisions. No new `docs/DECISIONS.md` entry (D-069 records the design; the next free number, D-070, was not taken).

## Deviations from Plan

**1. [Plan reading] `read_current` returns `Result<Option<CurrentPicture>, PlatformError>`** (plan text: `Result<CurrentPicture, ...>`): `Ok(None)` is the unknown picture, so an OS failure and "no picture" stay distinct.

**2. [Plan reading] unknown-picture log line** is `lock picture previous unknown` (the plan's third variant, nothing is saved); the two saved lines are exactly `lock picture previous saved from original file` and `... from image stream`.

**3. [Rule 2 - correctness] `Machine` gained `picture` and `Deps` gained `pictures`, `screen`, `data`; `view_of` gained a fourth parameter (`&PictureSnapshot`); `Deps::product` takes the data folder.** The 05-115 tests were adapted (the `no_route` view case now sets `picture: false`, since a machine without live playback but with the picture is StillImageOnly, not Unsupported).

**4. [Rule 3] `support_of`** also maps live-unsupported (WOW64) with picture available to StillImageOnly, so an x86 package on 64-bit Windows still gets the fallback (D-002 still holds: both false is Unsupported).

**Total deviations:** 4 minor, no scope creep.

## Issues Encountered

None. `cargo xtask ci` itself was not run; its parts were: `cargo fmt --all -- --check` clean, `cargo clippy --workspace --all-targets -- -D warnings` clean, `cargo test --workspace --no-fail-fast -j 4` 4415 passed, 0 failed.

## What was run and what was only read

Run: the 22 `lock_picture::tests` and `lock_screen::tests` of apps/sucrose (looped 25 times, all green), the 2 platform `lock_picture::tests`, the sucrose-ipc portal tests, builds of sucrose and sucrose-portal, clippy and the workspace tests above. Not run (by rule, notes 3, 16, 19): the real WinRT calls (`read_current`, `set_picture` and the Windows file are compiled but never called by any test, run or verify; the person's picture was neither read nor set); no service process received a lock-screen request; the macOS and Linux arms were not compiled here (the stubs are re-exported by `os_linux` and `os_macos`, CI covers them). The real picture read and write are proven inside the Sandbox in 05-122 (step F8).

## Names later plans rely on

- platform: `Capabilities::lock_screen_picture`, `lock_picture::{PictureSource::{OriginalFile, ImageStream}, CurrentPicture {bytes, source}, MAX_PICTURE_BYTES, choose_previous, file_uri_to_path, read_current, set_picture}`.
- ipc: `LockModeView::{Off, Live, Picture}`, `LockScreenView::{mode, previous_picture_kept}`; `enabled` is now true for Live and Picture.
- service: `lock_picture::{render_still, StillError, previous_extension, PictureState {theme, fit, sync}, PictureFiles}`; `lock_screen::{PictureOs, Screen, PictureSnapshot, support_of, Machine::picture, Deps::{pictures, screen, data}, Deps::product(sink, data), ApplyPlan::{Picture, Restore}, view_of(.., &PictureSnapshot)}`.
- Files: `<data>/LockScreen/Picture.json`, `<data>/LockScreen/Previous.<jpg|png|bmp>`, `<data>/Cache/LockScreen/Picture.png`.
- Log lines (05-122): `lock screen apply theme=<key> plan=<nothing|remove|apply|picture|restore>`, `lock screen apply outcome=<..> ms=<n>`, `lock picture previous saved from original file`, `lock picture previous saved from image stream`, `lock picture previous unknown`, `lock picture previous restored`.
- Tests by exact name: `lock_picture::tests::{the_still_picture_follows_the_fit_on_the_primary_screen_size, a_screen_without_size_and_a_thumbnail_that_is_not_a_picture_are_refused, the_previous_picture_extension_comes_from_its_bytes, the_state_and_the_previous_picture_round_trip_through_their_files}`, `lock_screen::tests::{a_still_apply_saves_the_previous_picture_once_and_sets_the_theme_picture, the_previous_picture_falls_back_to_the_image_stream_when_the_original_file_is_unknown, off_restores_the_saved_previous_picture_and_forgets_it, off_without_a_saved_previous_picture_leaves_the_picture_and_the_view_says_so, still_image_only_with_a_registered_provider_removes_it_first_and_a_refusal_changes_nothing, a_platform_without_either_lock_screen_capability_reports_unsupported}`, platform `lock_picture::tests::{the_previous_picture_comes_from_the_original_file_then_the_stream_then_unknown, a_file_uri_names_a_local_path_and_nothing_else_does}`.

## Out of scope, recorded

- A live Apply that succeeds while a Picture.json exists (a build that later became live-capable) leaves the picture mode state in place; the view's Live mode wins. A later plan or the Sandbox run may decide whether a live Apply should restore the person's picture.
- The Portal does not yet read `mode` or `previous_picture_kept` (05-117).

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: T-05-325 (the saved picture is the person's own, in their data folder), T-05-326 (the capability report: `support_of` tested for both false), T-05-327 (a registered provider is removed before the picture, a refusal changes nothing, tested).

## Self-Check: PASSED

All created files exist; commits da4e5f5d, dfde35f9 and 5c113385 are in HEAD.

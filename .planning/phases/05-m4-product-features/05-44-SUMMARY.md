---
phase: 05-m4-product-features
plan: 44
subsystem: theme-create-gif
tags: [theme-create, gif, shell-thumbnail, generated-preview, stop-creating, com, ipc, drop-zone]

requires:
  - phase: 05-m4-product-features
    provides: "05-42: the create job of the theme worker, CREATE_MARKER, DEFAULT_COVER and DEFAULT_PREVIEW; 05-43: the Create Theme dialog, TILES, CreateDialog::enter, picker, probe"
provides:
  - "Platform::shell_thumbnail, Thumbnail and Capabilities::shell_thumbnail: the Windows shell's thumbnail of a file as straight RGBA"
  - "theme_preview: gif_preview (D-26 smaller copy of a GIF) and cover_jpeg"
  - "Gif themes created through the service: s_<name> source copy, shell cover, generated preview"
  - "PortalRequest::CancelCreate, CreateStageView::Cancelled and the Stop Creating button for every create type"
  - "The Gif tile and the 592 x 96 drop zone in the Create Theme dialog"
affects: [05-45, 05-46, 05-50, 05-52, 05-53, 05-54]

actuals:
  tokens: 34600
  tasks: 2
  commits: 2
plan_head_before: 2dca199a02d1363942d3b538fa9a7b4ea87617e9
plan_head_after: 23186a76d420848d3a32c679e569fd85fde33cf2

tech-stack:
  added: []
  patterns:
    - "A COM call of sucrose-platform enters its own STA apartment and leaves it after its last COM object; the HBITMAP is deleted on every path"
    - "A create has a cancel flag of its own (Arc<AtomicBool> in the job); the worker records the running one, so a cancel for a create that finished does nothing"
    - "A preview that cannot be made within its limits is the default preview, never a failed create"

key-files:
  created:
    - crates/sucrose-platform/src/os_windows/thumbnail.rs
    - apps/sucrose/src/theme_preview.rs
    - apps/sucrose/assets/theme/Default.jpg
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose-portal/src/dialogs/create.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - docs/GPUI.md

key-decisions:
  - "gif_preview writes the default preview itself when the file is no GIF, is damaged, stays too large or takes more than 20 s, so only a cancel or a write error ends it as an error"
  - "The delays of a halved preview add up (the kept frame gets the delays of the dropped ones), which doubles uniform delays and keeps the total time of the loop"
  - "The source of a Gif theme is held in the dialog's source_file, not in the address InputState (whose validator caps the text at 250 characters)"
  - "The first control of a new step takes the focus through cx.defer_in: window.on_next_frame did not run in a view test after a step change"

requirements-completed: []

coverage:
  - id: D1
    description: "Platform::shell_thumbnail returns the shell's thumbnail as RGBA in the caller's own COM apartment; unsupported elsewhere"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows/thumbnail.rs#shell_thumbnail_of_a_gif_is_an_rgba_picture, shell_thumbnail_of_a_missing_file_is_an_error_that_names_no_path, shell_thumbnail_straight_rgba_handles_opaque_and_premultiplied_pixels"
        status: pass
    human_judgment: false
  - id: D2
    description: "gif_preview scales to 320 px wide with the delays, copies a small GIF, halves frames above the cap, falls back on a broken file or time, stops when cancelled"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_preview.rs#gif_preview_*"
        status: pass
    human_judgment: false
  - id: D3
    description: "A Gif theme is created with s_<name>, the shell or default cover and the generated preview, in the library only whole"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_create_gif_copies_the_source_and_makes_cover_and_preview, theme_ops_create_gif_without_shell_writes_the_default_cover"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/themes.rs#themes_create_a_gif_theme_through_the_service"
        status: pass
    human_judgment: false
  - id: D4
    description: "Stop Creating removes the staging folder and reports Cancelled; a late cancel does nothing"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_cancel_removes_the_staging_folder_and_reports_cancelled, theme_ops_cancel_after_done_does_nothing; crates/sucrose-ipc/src/portal.rs#cancel_create_round_trips, create_stage_cancelled_round_trips; apps/sucrose-portal create_stop_creating_sends_cancel_and_returns_to_the_form"
        status: pass
    human_judgment: false
  - id: D5
    description: "The Gif tile, the drop zone (picker button, one dropped file, name, size, Remove File) and the preview note"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/create.rs#create_gif_tile_comes_first_and_its_drop_zone_opens_the_picker"
        status: pass
    human_judgment: true
    rationale: "A GPUI view test proves the bounds, the texts and the behaviour; how the dashed zone looks was not captured in this plan (05-54 and the maintainer's verification own it)"
  - id: D6
    description: "The generated preview's sizes (320 px, 1.5 MiB, three halvings, 20 s) on real GIFs of the maintainer's kind"
    verification: []
    human_judgment: true
    rationale: "The numbers are assumed (05-RESEARCH A20) and are measured on the release build in 05-54; this plan tested them on made-up GIFs"

duration: 27min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 44: Gif themes, shell cover, generated preview and Stop Creating Summary

**A Gif theme is created through the service with its source copied as s_<name>, the Windows shell's thumbnail (COM, own apartment, JPEG) or the legacy Default.jpg as its cover, and a smaller looping copy of the GIF made in-process as its preview (D-26); every create can now be stopped from the dialog with CancelCreate and Cancelled.**

## Performance

- **Duration:** about 27 min
- **Started:** 2026-12-08T23:31:00Z
- **Completed:** 2026-12-08T23:59:00Z
- **Tasks:** 2
- **Files modified:** 17 (3 new)

## Accomplishments

- `Platform::shell_thumbnail(path, max)` with `Capabilities::shell_thumbnail` (true on Windows only): `IShellItemImageFactory::GetImage` with `SIIGBF_THUMBNAILONLY`, read into straight RGBA with `GetDIBits`, in a single-threaded apartment the call enters and leaves itself; errors carry the HRESULT only, never a path.
- `theme_preview::gif_preview`: frames decoded one at a time by the GIF engine's `Animation`, scaled to 320 px wide (never up), delays kept, `GifEncoder` looping forever through a writer that stops at the 1.5 MiB cap; every second frame dropped up to three times; a GIF at most 320 px wide and 1.5 MiB is copied as it is; no GIF, damage, a size that never fits or 20 s of work give the embedded default preview.
- The Gif create path: source rule (regular file, never a link, `.gif` extension), chunked copy as `s_<name>`, cover order shell, then `Default.jpg`, then the picked `t_<name>`, preview order picked `p_<name>`, generated, default; Url and YouTube keep 05-42's defaults.
- Stop Creating for every type: `CancelCreate` (appended, protocol still 16), `CreateStageView::Cancelled`, a per-create cancel flag checked between steps, in the copy chunks and per frame.
- The dialog: Gif tile first, the 592 x 96 dashed drop zone (button that opens the picker, one dropped file, name, size read on the background executor, Remove File), the Gif preview note, Stop Creating beside "Creating Theme…".

## Task Commits

1. **Task 1: Gif theme with shell cover and generated preview (tracer)** - `02980d8d` (feat)
2. **Task 2: Stop Creating, strings, FEATURES** - `23186a76` (feat)

**Plan metadata:** the docs commit that follows this file.

## Files Created/Modified

See the front matter; `apps/sucrose/src/theme_ops.rs` holds the Gif branch, `CopyError`/`copy_chunked`, `CreateEnd` and the cancel plumbing.

## Decisions Made

See key-decisions. No entry was added to docs/DECISIONS.md (D-26 already covers the preview; the next free id stays D-060 plus the reserved D-061).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `image` added as a dev-dependency of sucrose-platform**
- **Found during:** Task 1
- **Issue:** the shell thumbnail test needs a real GIF file; the platform crate had no encoder.
- **Fix:** `image = { workspace = true }` under `[dev-dependencies]` (a workspace dependency another member already uses, which the plan allows); `Cargo.lock` gains one line.
- **Commit:** `02980d8d`

**2. [Rule 1 - Bug] Focus after a step change**
- **Found during:** Task 1 (GPUI view test)
- **Issue:** `window.on_next_frame` (05-43's way to focus the first control) did not move the focus in a view test after the tile click, so the Gif drop zone never held it.
- **Fix:** `cx.defer_in` in `CreateDialog::enter`; recorded in docs/GPUI.md.
- **Commit:** `02980d8d`

**3. A write that fails while copying a picked file is now the library's failure**
- **Found during:** Task 1. The 05-42 `copy_pick` mapped every `io::copy` error, a write error included, through `read_failure` (so a full disk read as File in Use or Access Warning), against its own comment. `copy_chunked` separates the two: a write error is `CreateFailure::Library`.

### Scope notes

- The plan's edge "a file named `.gif`" is built as "a file with the `.gif` extension that is no GIF" (`fake.gif`): a file whose whole name is `.gif` has no extension for `std::path` and `has_extension`, so it is refused as Access like any file without the extension.
- 1.5 MB is 1.5 MiB (1,572,864 bytes) in the code.
- The preview step of a Gif create can take up to 20 s inside the `Preview` stage; no new stage was added.

**Total deviations:** 3 auto-fixed (1 blocking, 2 bugs), 3 scope notes. **Impact:** none on the plan's truths.

## Issues Encountered

None that remain. `cargo fmt` rewrote the new files once each; nothing else.

## What was run and what was only read

Run: `cargo xtask ci` (fmt, clippy -D warnings, workspace tests), exit 0, 3535 passed, 0 failed, 137 ignored, 86 binaries (3515 before this plan). The verify command of Task 2 (including the localize gate: only the Round C awaiting-translation keys are missing, `Portal.ThemeCreate.Stop` and `PreviewNote.Gif` among them) exit 0. Task 1's verify pieces were run one by one (shell_thumbnail 3 passed, gif_preview 7, theme_ops whole suite, themes create_a_gif, Portal create_gif). Loops: the sucrose-platform test binary with the thumbnail tests 20 times, 0 failures; the sucrose binary with `theme_ops_create`, `gif_preview` and `theme_ops_` 20 times each, 0 failures; `themes create_a_gif` and `themes create` against a real service 20 times each, 0 failures. The shell thumbnail ran for real on this machine on a GIF the test made in its own scratch folder under the system temp folder; no file of the maintainer's library or profile was read. No Sucrose process was started outside the tests, no screen was captured and no input was sent; `tasklist` showed no sucrose.exe or sucrose-portal.exe afterwards. Not run: Linux and macOS builds (CI; the new code outside `cfg(windows)` is the trait default and a non-Windows capability test), the 24 other languages (05-52 and 05-53; the two new keys are covered by the existing `Portal.ThemeCreate.` entry of AWAITING_TRANSLATION), a visual capture of the Gif form or of Stop Creating, a real Stop Creating of a long preview through a running Portal (the service arm is a one-line call of `ThemeWorker::cancel_create`, which the worker test drives), and the GitHub CI.

## Names later plans rely on

New public names: `sucrose_platform::{Thumbnail, Capabilities::shell_thumbnail, Platform::shell_thumbnail}`; `theme_preview::{gif_preview, cover_jpeg, PreviewOutcome, Fallback, PreviewError, PREVIEW_MAX_WIDTH, PREVIEW_MAX_BYTES, PREVIEW_TIME_LIMIT}` (05-45 adds the video GIF there); in `theme_ops`: `ThemeWorker::cancel_create`, `CopyError`, `copy_chunked(source, target, cancel)`, the private `CreateEnd`, `Shell` and `os_shell`, `DEFAULT_PREVIEW` (now `pub(crate)`), `DEFAULT_SHELL_COVER` (`Default.jpg`, for Gif and Video covers), `SHELL_COVER_SIDE`, `GIF_EXTENSIONS`; the create functions now take `shell: &Shell` and `cancel: &AtomicBool` (`create_files(view, library, report, stopping, shell, cancel)`, `create_theme(..., stopping, shell, cancel)`), and `copy_pick` takes `cancel`. IPC: `PortalRequest::CancelCreate`, `CreateStageView::Cancelled` (protocol 16, `portal_protocol_version_is_16` kept). Portal: `CreateDialog::{stop, stopping}`, the private `source_extensions(kind)` and `CreateDialog::{choose_source, dropped, pick_source, remove_source, drop_zone}` (05-45 adds Video to `source_extensions`, to `TILES` and uses the same drop zone; the key `Portal.ThemeCreate.DragDrop.<Type>(.Title)` is built from `type_key`), the dialog fields `source_file` and `source_size` (`Values.source` is the chosen file for a file-source type), selectors `create-drop`, `create-drop-pick`, `create-drop-text`, `create-drop-name`, `create-drop-size`, `create-remove-source`, `create-stop`, `create-tile-Gif`. Keys: `Portal.ThemeCreate.{Stop, PreviewNote.Gif}` (new); the legacy `Portal.ThemeCreate.{Gif, Gif.Description, DragDrop.Gif, DragDrop.Gif.Title}` joined REQUIRED_KEYS. Log lines: `theme preview kind=gif bytes= frames=` (and `halvings=`), `theme preview kind=gif reason=... theme preview is the default`, `theme cover source=shell|default`, `theme create cancelled`. Tests: the thirteen named in the plan's behavior lists (`shell_thumbnail_*`, `gif_preview_*` plus `gif_preview_of_one_frame_is_one_frame` and `gif_preview_falls_back_when_the_time_is_up`, `cover_jpeg_is_a_jpeg_of_the_shell_picture_over_white`, `theme_ops_create_gif_*`, `themes_create_a_gif_theme_through_the_service`, `create_gif_tile_comes_first_and_its_drop_zone_opens_the_picker`, `theme_ops_cancel_*`, `cancel_create_round_trips`, `create_stage_cancelled_round_trips`, `create_stop_creating_sends_cancel_and_returns_to_the_form`). The step-one test keeps its old name `create_step_one_lists_the_url_and_youtube_tiles_in_the_legacy_order` and now also expects the Gif tile first.

## Known Stubs

None.

## Threat Flags

None. T-05-94 (the shell thumbnail runs on the theme worker, `SIIGBF_THUMBNAILONLY`, a failure gives the default cover) and T-05-95 (one frame decoded at a time, a 20 s limit, the cancel flag, a 1.5 MiB output cap with the default preview as fallback) are mitigated and covered by tests.

## Next Phase Readiness

- 05-45 can add Video to `TILES`, `source_extensions` and the create gate, reuse `DEFAULT_SHELL_COVER`, `os_shell` and `theme_preview`.
- Open for 05-54: the look of the drop zone at 900 px and in Arabic, the preview numbers measured on the release build, a real Stop Creating of a long preview, and the real-engine playback of a created Gif theme.

## Self-Check: PASSED

- `thumbnail.rs`, `theme_preview.rs` and `Default.jpg` exist (`cmp` with the legacy asset exits 0); commits `02980d8d` and `23186a76` are on this branch (`git rev-list --count` from the recorded base gives 2); touched text files show `i/lf w/lf`, `Default.jpg` is binary; every `unsafe` block in thumbnail.rs has a `// SAFETY:` line.

---
phase: 05-m4-product-features
plan: 49
subsystem: themes
tags: [publish, multipart, soferity, ipc, gpui, theme-sharing]

requires:
  - phase: 05-m4-product-features
    provides: "05-40 archive::{compress_theme, validate_archive}; 05-47/05-48 the theme worker, ShareView and the export job; Round B the store index, the identity and the fake server"
provides:
  - "Client::post_file: a hand-built multipart/form-data upload with a known length, progress, cancel and the https-only policy"
  - "soferity::{check_upload, post_upload, UploadError, UPLOAD_MAX_BYTES} and the fake server's upload rules and multipart reader"
  - "IPC PortalRequest::{PublishTheme, CancelPublish}, PortalEvent::Publish(PublishStageView) under protocol 16"
  - "the publish job of the theme worker behind an Uploader trait; the Publish in Store section of Theme Sharing"
affects: [05-50, 05-52, 05-53, 05-54]

actuals:
  tokens: 65362
  tasks: 2
  commits: 2
plan_head_before: 58f8edd30676735d3e47f6a2a34d8739fe5d79d1
plan_head_after: 4086794d11a81a86c8f4eff236cff4155bf91ece

tech-stack:
  added: []
  patterns:
    - "a multipart body built by hand and streamed through a Read that counts bytes and checks the cancel flag"
    - "the network behind a small trait in the worker (Uploader) so no test reaches the real server"
    - "a temp file owned by a Drop guard that retries the delete (a virus scanner can hold a new file on Windows)"

key-files:
  created: []
  modified:
    - crates/sucrose-http/src/lib.rs
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose-portal/src/dialogs/review.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/library/menu.rs
    - apps/sucrose-portal/src/store/mod.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - apps/sucrose-portal/locales/legacy.*.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md

key-decisions:
  - "The Portal asks the service for the store index with StoreRefresh when Theme Sharing opens; the answer goes to the dialog first and reaches the store page only when that page is on screen, so a Share dialog does not make the store page parse the index or ask for cards."
  - "The Uploader trait lives in theme_ops and the worker takes a factory (General.UserAgent in, boxed Uploader out); the test seam is a cfg(test) builder, so no app flag, setting or environment variable reaches the server address."
  - "Sent file name is <cleaned title>.zip; the local temp name takes a -2, -3 suffix when taken (accepted difference, FEATURES.md)."

patterns-established:
  - "A dialog that must not close while the service works blocks Escape with Dialog::on_cancel (read at event time) and follows the view in an observing footer entity."

requirements-completed: []

duration: 28min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 49: Publish a theme to the store Summary

**Theme Sharing publishes a theme to the Soferity store with the legacy steps and limits (limit check, temp archive, 90 MiB, import-rules check, hand-built multipart upload with progress and Stop Upload), proven against the fake server only.**

## Performance

- **Duration:** about 28 min
- **Tasks:** 2 (a tracer and an auto task)
- **Files modified:** 43 (9 in the first commit, 34 in the second, which holds the 25 regenerated legacy locale files)

## Accomplishments

- `Client::post_file` sends one file as `multipart/form-data` (part `file`, `filename` with quotes, backslashes and line breaks removed, `filename*=utf-8''...` for a non-ASCII name, `application/zip`, a random boundary, Content-Length known in advance, no chunked body), streams from disk, reports progress at most four times a second plus once at the end, looks at the cancel flag before every read, goes through the https-only address policy and is never retried. No crate and no ureq `multipart` feature were added.
- `soferity::check_upload` and `post_upload` apply the controller's limits (category 1..100 characters without `/`, appVersion 1..15, file 1 byte..90 MiB, the zero GUID never sent, the category percent-encoded in the path). The fake server applies `UploadOptionalController.cs` (422 for the zero GUID, a bad User-Agent, a missing, empty or over-100-MiB file, an extension other than `.zip`, a bad category or appVersion and the fourth upload of an identity in a day) and reads the multipart part.
- The theme worker runs the legacy publish steps in order and says each as `PortalEvent::Publish`: Preparing, Checking, Compressing, Measuring, Verifying, Uploading (percent), Done; and the ends LimitReached, Offline, CheckFailed, CompressFailed, TooLarge, VerifyFailed(code), Failed{status}, Cancelled, Blocked{premium}. A store mark (empty or with content) or a premium mark blocks it (store first, as legacy); one publish at a time; Stop Upload cancels cleanly; the temporary archive is deleted at every end.
- The Publish in Store section of Theme Sharing: the Store category select (from the service's cache index, Skeleton while loading, the UI language's order), the consequence line, Publish Theme, the legacy Publishing Warning, the status area with the legacy lines, an 8 px bar with its percent and Stop Upload, Escape and Close blocked while it runs, the next-step sentence after errors, and the empty select with "Publishing needs an internet connection." while Export Theme stays available.

## Task Commits

1. **Task 1 (tracer): the service publishes to the fake server** - `ae3eede4` (feat)
2. **Task 2: the Publish in Store section, strings, FEATURES** - `4086794d` (feat)

**Plan metadata:** the docs commit that holds this file.

## Names later plans rely on

New public names:
- `sucrose_http::Client::post_file(url, field, file_name, content_type, path, answer_cap, cancel, progress) -> Result<(u16, Vec<u8>), HttpError>`
- `sucrose_http::soferity::{check_upload, post_upload, UploadError (alias of DownloadPostError), UPLOAD_MAX_BYTES}`
- IPC (protocol stays 16): `PortalRequest::{PublishTheme { folder, category }, CancelPublish}`, `PortalEvent::Publish(PublishStageView)`, `PublishStageView` (Preparing, Checking, Compressing, Measuring, Verifying, Uploading { percent }, Done, LimitReached, Offline, CheckFailed, CompressFailed, TooLarge, VerifyFailed(CompatibilityType), Failed { status }, Cancelled, Blocked { premium })
- Service: `theme_ops::{publish, Uploader}`, `ThemeWorker::{publish, cancel_publish}`, private `ThemeJob::Publish`; `store_ops::machine_guid` is `pub(crate)`
- Portal: `dialogs::review::{PublishSetup, ShareFooter, open_publish_blocked, ShareView::{publishing, on_index, on_publish, set_connected}}`; `open_share` takes a `PublishSetup` as its third argument; `LibraryView::{on_store_index, on_publish}`; `StoreView::shown`; `store::category_name` is re-exported
- Strings: reworded legacy keys `Portal.ThemeShare.ThemePublish.{Publish, Preparing, Already.Close, Premium.Close, Size.Exceeded, Upload.Errored}` (now in `sucrose.en.yml` and `REPLACED_KEYS`, the last two with `%{size}` and `%{status}`); new `Portal.ThemeShare.{Consequence, Stop, Offline, NextStep}`; all are covered by the `Portal.ThemeShare.` prefix of `AWAITING_TRANSLATION`
- Marks: `share-publish-section`, `share-publish-heading`, `share-category`, `share-category-skeleton`, `share-publish-consequence`, `share-publish-offline`, `share-publish`, `share-publish-status`, `share-publish-state`, `share-publish-bar`, `share-publish-percent`, `share-publish-stop`, `share-publish-result`, `share-publish-next`, `share-publish-warning`, `publish-warning-close`, `share-close`
- Log lines: `publish check status=`, `publish upload status=`, `publish stage=` (never the title, author, contact or category)
- Tests: `upload_check_then_post_follow_the_controller_rules`, `upload_refuses_what_the_server_refuses`, `upload_daily_limit_answers_422_after_three`, `post_file_streams_with_progress_and_stops_on_cancel`, `post_file_part_names_a_non_ascii_title_with_filename_star`; `publish_requests_round_trip`, `publish_stages_round_trip`; `theme_ops_publish_runs_the_legacy_steps_in_order`, `theme_ops_publish_refuses_store_and_premium_themes`, `theme_ops_publish_too_large_stops_before_the_upload`, `theme_ops_publish_deletes_the_temporary_archive_in_every_case`, `theme_ops_publish_cancel_reports_cancelled`, `theme_ops_a_second_publish_while_one_runs_is_refused`; `share_publish_lists_the_store_categories_in_the_ui_order`, `share_publish_without_the_store_disables_publish_and_keeps_export`, `share_publish_of_a_store_or_premium_theme_shows_the_warning`, `share_publishing_shows_the_status_lines_and_only_stop_upload`, `share_close_and_escape_are_blocked_while_uploading`, `share_losing_the_service_ends_the_wait_for_the_publish`, `share_every_publish_text_resolves`

Changed, not renamed: `library_menu_lists_share_between_show_in_folder_and_edit` now expects the one `StoreRefresh` request that opening Theme Sharing sends (it expected no request). `ShareView::busy` also holds while a publish runs, so Export Theme waits then.

## Verification

Run here: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo xtask ci` (fmt, clippy, `cargo test --workspace`): 3632 passed, 0 failed (3612 before this plan, 20 new), 87 test binaries. The Task 1 verify commands and the Task 2 verify script (the six Portal tests by name, clippy, the localize gate against 524e44e4: exit 0) passed. The new http/service tests were looped 60 to 100 times (posts binary 60: 0 failures; theme_ops publish tests 100: 0 after the fix below; Portal share tests 60: 0). No COM or shell call was added.

Only read, not run: a real run of the Portal and a window capture (the plan's proof is GPUI test windows; nothing was started on the maintainer's desktop); the real Upload and Upload/Check endpoints (never called, D-03); macOS and Linux (code under non-Windows cfg was not compiled here, but no new cfg arm exists).

## Deviations from Plan

**1. [Rule 1 - Bug] The temporary archive could stay behind on Windows.** Found by the repeat loop: a virus scanner holding the new file makes the delete fail, or leaves a delete-pending file that read_dir still lists. Fix: `TempArchive` retries the delete 20 times 50 ms apart and the test helper `nothing_left` looks again for a few seconds. Commit `ae3eede4`.

**2. [Rule 3 - Blocking] An existing test expected no request from choosing Share Theme.** Opening the dialog now asks for the store index as the plan says. The expectation of `library_menu_lists_share_between_show_in_folder_and_edit` was changed to the single `StoreRefresh`. Commit `4086794d`.

**3. [Rule 2 - correctness] The store page must not act on the dialog's answer.** The answer to the dialog's `StoreRefresh` would make the store page parse the index and request cards although the Library page is on screen. The app gives the answer to the dialog first and to the store page only when the page is shown (`StoreView::shown`). Commit `4086794d`.

**4. Plan wording read as follows.** "Blocked themes show no publish button" (E11 partial row) is taken with the plan's own truth that the button shows the warning when pressed: the button is there, the warning opens and nothing is sent. Six legacy keys were reworded (UI-SPEC forced-generic rule and named placeholders), not only the four new ones the plan lists; they are in `REPLACED_KEYS` and `sucrose.en.yml` once.

**Total deviations:** 3 auto-fixed, 1 reading of the plan.

## Issues Encountered

None open. The `Already.Close` and `Premium.Close` of the legacy file read "Got It"; they now read "Close" as the plan names.

## Known Stubs

None.

## Threat Flags

None. The only new boundary is the Publish Theme upload that the plan's threat model names (T-05-102..104): sent only on the click with the consequence line above it, the file name cleaned and the category percent-encoded, no title, author or contact logged, never retried, tests reach only the fake server.

## Next Phase Readiness

05-54 can run the one real upload with the maintainer's approval: the service sends it with the identity of the machine through `SystemUploader`. THEM-05 stays open by design (marked by 05-54); this SUMMARY marks nothing. Left for 05-52 and 05-53: the 24 translations of the keys above.

## Self-Check: PASSED

- Files: `crates/sucrose-http/src/lib.rs`, `crates/sucrose-http/src/soferity.rs`, `apps/sucrose/src/theme_ops.rs`, `apps/sucrose-portal/src/dialogs/review.rs`, `docs/FEATURES.md` exist; `grep -c "pub fn post_upload" crates/sucrose-http/src/soferity.rs` is 1, `grep -c "PublishTheme {" crates/sucrose-ipc/src/portal.rs` is at least 1, `grep -c "Portal.ThemeShare.Consequence" apps/sucrose-portal/locales/sucrose.en.yml` is 1.
- Commits `ae3eede4` and `4086794d` are ancestors of HEAD; `git ls-files --eol` shows `i/lf w/lf` for the touched text files.

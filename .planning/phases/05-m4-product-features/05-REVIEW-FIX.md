---
phase: 05
fixed_at: 2026-12-17T14:58:23Z
review_path: .planning/phases/05-m4-product-features/05-REVIEW.md
iteration: 2
findings_in_scope: 35
fixed: 35
skipped: 0
status: all_fixed
---

# Phase 05: Code Review Fix Report

**Fixed at:** 2026-12-17T14:58:23Z
**Source review:** .planning/phases/05-m4-product-features/05-REVIEW.md
**Iteration:** 1

**Iteration 2:** The re-review of the fix round (05-REVIEW.md, "Re-review of the Fix Round") judged 33 of the 34 fixes resolved and WR-30's fix incomplete: WR-35. One gsd-code-fixer (F6) fixed it; the orchestrator read the diff (resolved: with the WR-29 transition guard, an install still Running when the link comes up can only be one from the old connection). The new info items IN-72 and IN-90..IN-94 stay open.

**Summary:**
- Findings in scope: 35 (every warning, WR-35 from the re-review included; fix scope critical_warning — there was no critical finding)
- Fixed: 35
- Skipped: 0
- The 71 info findings are out of scope and stay open in REVIEW.md and the disposition ledger.
- Two open threats of the phase security audit were fixed in the same round at the maintainer's choice (T-05-132, T-05-331); they are listed after the review findings.

The fixes were made by six gsd-code-fixer agents (sonnet) grouped by crate so that no two worked on dependent crates at the same time: F1 (sucrose-core, sucrose-config, sucrose-store, sucrose-platform) first, then in parallel F2 (apps/sucrose), F3a then F3b (apps/sucrose-portal), F4 (sucrose-lockscreen, apps/sucrose-setup) and F5 (xtask, workflows). One commit per finding (WR-25 and WR-26 share one), all on the main checkout.

**Orchestrator gate after all fixes (HEAD 79f601bf):** `cargo fmt --all -- --check` clean; `cargo clippy --workspace --all-targets -j 4 -- -D warnings` clean, and `cargo clippy -p sucrose --all-targets --features crash-test` clean; `cargo test --workspace --no-fail-fast -j 4` 4496 passed, 0 failed, 144 ignored (100 suites; 48 more tests than at the gate before the fixes). The machine-state readings (startup entries, scheduled tasks, Userinit, credential providers, the uninstall key, HKLM\Software\Sucrose, Program Files\Sucrose, power request overrides) were the same before and after the round. No #[ignore] test, setup, uninstaller or app was run.

**Needs a check on the real desktop or a signed release (logic changes not provable by unit tests alone):** WR-07 (lock screen Off with Sync), WR-09 (Clear Library list), WR-14 (signer key parity on a signed release build), WR-16 (folder-name rule alignment), WR-26 (Escape on a settings-page dialog), T-05-331 (the first tag run of release.yml).

## Fixed Issues

### WR-01: A failed renderer spawn in Fleet::spawn leaves the monitor blank with no retry
**Files modified:** apps/sucrose/src/service.rs
**Commit:** d2ea61b0
**Applied fix:** Fleet::spawn inserts the slot into `stopped` when supervisor.spawn fails, so revive_stopped retries it.
**Tests:** a_renderer_that_could_not_start_is_marked_stopped_so_the_next_use_retries_it.

**Fixer group:** F2

### WR-02: A store install start recycles the staging folder of a running import or create
**Files modified:** apps/sucrose/src/store_ops.rs, theme_ops.rs, service.rs
**Commit:** d173471d
**Applied fix:** ThemeWorker::busy_probe is handed to the StoreWorker (set_library_busy); the leftover clean-up is skipped while the theme worker has work, and a staging folder holding the .creating marker is never recycled. Residual: a theme job queued in the milliseconds between the probe and the end of the clean-up is not covered (no shared lock); the marker check covers creates.
**Tests:** store_ops_leftovers_stay_while_the_theme_worker_uses_the_library, store_ops_a_staging_folder_of_a_create_is_never_a_leftover.

**Fixer group:** F2

### WR-03: "setting changed" logs the values of CEF and WebView2 switches (and adapter names), contradicting the stated rule
**Files modified:** apps/sucrose/src/settings_host.rs
**Commit:** 99a9ecad
**Applied fix:** describe() logs CefArguments/WebArguments as a switch count and ScreenDevice/GraphicAdapter/NetworkAdapter as set/none.
**Tests:** describe_never_shows_free_text_of_a_change.

**Fixer group:** F2

### WR-04: A store install is not held back during a library move and keeps writing into the old library
**Files modified:** apps/sucrose/src/service.rs
**Commit:** 362c051d
**Applied fix:** StoreInstall is refused (Failed Library) while the library moves (store_install_library); Move Library answers Busy while the store or theme worker has work.
**Tests:** a_store_install_is_refused_while_the_library_moves (the decision; the loop wiring is not unit-testable).

**Fixer group:** F2

### WR-05: A late tick after the session ended builds a new Driver and a new XAML bitmap

**Files modified:** `crates/sucrose-lockscreen/src/hook.rs`
**Commit:** f89a0413
**Applied fix:** `ui_tick` returns when the slot is empty and `UI_DONE` is set, before the start path (Driver::new, XamlStage::new, strike).
**Tests:** `every_hook_entry_runs_inside_catch_unwind` now also checks on the source that `ui_tick` reads `UI_DONE` before `Driver::new` and `XamlStage::new`. A runtime test is not possible without LogonUI.

**Fixer group:** F4

### WR-06: The first-frame cache key does not change with the medium, so an old video's frame shows on every later lock

**Files modified:** `crates/sucrose-lockscreen/src/cache.rs`, `hook.rs`, `provider.rs`, `docs/FEATURES.md`
**Commit:** bb4b4b2d
**Applied fix:** crate-local, as asked. `cache_name(medium, sha256, canvas, fit)`; the key is `<medium>|<sha256>|<w>|<h>|<fit>|raw`. `Start` carries `sha256` from `LockConfig.sha256` (the digest the helper writes into Config.json). The lock-apply helper is untouched. An older config without a digest gives an empty digest and the old behaviour for that config only. FEATURES.md (lock screen row) now says the key holds the medium's SHA-256 (recorded behaviour change against the legacy key).
**Tests:** `the_cache_name_is_fnv1a_of_the_legacy_key` asserts the new key and that two videos with the same extension, screen and fit give two names.

**Fixer group:** F4

### WR-07: Turning the lock screen Off with Sync on does nothing when the desktop theme moved, and reports Applied
**Files modified:** apps/sucrose/src/lock_screen.rs
**Commit:** 00ab96be
**Applied fix:** off_target removes the installed theme when it equals the dialog's theme or the synced one; the picture-mode restore check uses the same rule. Logic fix: requires human verification.
**Tests:** off_with_sync_removes_the_installed_theme_when_the_desktop_has_moved_to_another_one (config A, dialog A, selected B, sync on). The picture-mode branch shares the helper but has no own test.

**Fixer group:** F2

### WR-08: Clear Cache and Clear Library are not held back while an update or prerequisite install is downloading into the cache
**Files modified:** apps/sucrose/src/clean.rs, update.rs, service.rs
**Commit:** 5efe2705
**Applied fix:** ClearBusy gets update and install; the gate refuses Clear Cache (only that action, the others do not touch Cache/Bundle or Cache/Install) while LatestState::downloading (Downloading or Verifying) or a prerequisite install runs.
**Tests:** clear_cache_waits_for_an_update_or_an_install_that_works_in_the_cache, the_latest_state_says_whether_a_package_is_in_the_cache.

**Fixer group:** F2

### WR-09: Clear Library moves every sub-folder of the library folder, not only themes, so the confirmation count can be far smaller than what moves
**Files modified:** apps/sucrose/src/clean.rs
**Commit:** 51e9013c
**Applied fix:** new theme_folders list (folders that hold SucroseInfo.json, valid library names) used by the clear and by the count of the question. The review's scan.corrupt suggestion was not used: scan lists every non-theme folder as corrupt (InfoMissing), which would still move them. Logic fix: requires human verification.
**Tests:** clear_library_moves_every_theme_to_the_bin_and_unselects extended (unrelated folder stays, count matches).

**Fixer group:** F2

### WR-10: A failed removal of the install folder leaves leftovers that no retry can remove

**Files modified:** `apps/sucrose-setup/src/uninstall.rs`, `apps/sucrose-setup/tests/uninstall.rs`
**Commit:** 83f9a30d
**Applied fix:** new order in `remove_everything`: idempotent steps (icons, startup, machine, GPU) -> data folder (while `App\files.json` still marks the install) -> root content except `App\files.json` and `Setup.lock` -> shortcuts and the Uninstall entry -> drop the lock and remove the root. Any failure before the last step leaves the file list and the entry, so Try Again finds the install and finishes. A failed early step (startup, GPU) now also keeps the shortcuts and the entry. Seam: `UninstallOs::remove_path` with a default (file system, retries, missing = success); tests override it. Side effect: with Delete Settings, a failing Uninstall entry step now happens after the data folder is gone (the reviewer's order); the retry offers it again.
**Tests:** `a_failed_removal_of_the_install_folder_keeps_the_file_list_and_the_entry`, `a_failed_removal_of_the_data_folder_keeps_the_whole_install`, `a_failed_uninstall_entry_keeps_the_file_list_so_a_second_try_can_finish` (each with a second run that removes everything); `a_failed_step_keeps_the_install_so_a_second_try_can_finish` now fails the `task` step (its data-stays assertion needs a step before the data folder). Scratch roots only; the uninstaller was never run.

**Fixer group:** F4

### WR-11: The rollback after a failed startup conversion leaves the entries the conversion already changed

**Files modified:** `apps/sucrose-setup/src/startup.rs`, `apps/sucrose-setup/tests/migrate.rs`
**Commit:** 5a41f138
**Applied fix:** different from the suggestion, because a reverse for the replaced Userinit token needs a new helper verb in `apps/sucrose-elevate`/`sucrose-platform` (outside my crates) and the Rust Run value/task undo would still leave a partly removed classic set. Instead only the write of the Rust entry can fail the conversion (it fails before it changed anything), and both classic removals are best effort after it: logged (`setup startup classic task left` / `classic value left`), no rollback. A rollback after the write is what left Rust entries pointing at the removed `App\`. A classic entry that stays points at removed C# folders and the next setup run removes it. Residual risk: in Priority + Scheduler, a leftover classic task makes the next setup run pick Scheduler mode and write the Rust task beside the Rust token (two Rust startup entries); the service should be single-instance, not verified. The Done page warning text only talks about shortcuts and the Uninstall entry, so I did not route this into `warnings` (no new locale key); the maintainer may want one.
**Tests:** three new tests in tests/migrate.rs with the fake OS (failed task removal after a replaced token; both removals tried when the task removal fails; a refused Rust entry write rolls back with the tree and all entries as before).

**Fixer group:** F4

### WR-12: `stay_awake_holds_while_a_wallpaper_plays` passes the monitor count as the engine-start count
**Files modified:** apps/sucrose/tests/foundation.rs
**Commit:** 057d364e
**Applied fix:** wait_for_engine_starts_on_every_slot(&off_service, 1); unused import removed. Compiled with --no-run, not run.

**Fixer group:** F2

### WR-13: Store theme listing walk has no cap on folders or requests and no visited set

**Files modified:** `crates/sucrose-store/src/install.rs`
**Commit:** 560fd26b
**Applied fix:** `plan` now delegates to `plan_with` (walk over a lister closure). Each folder is queued once (lower-case path set, so a repeated or self-naming folder is skipped) and at most `MAX_FOLDERS` (200) distinct folders are accepted, else `Refused("the theme has too many folders")`.
**Tests:** `store_install_a_folder_that_names_itself_or_twice_is_listed_once`, `store_install_a_listing_with_too_many_folders_is_refused`. sucrose-store: all tests pass, clippy clean.

**Fixer group:** F1

### WR-14: Lock screen DLL parity compares only the leaf certificate's common name

**Files modified:** `crates/sucrose-platform/src/lock_screen.rs`, `crates/sucrose-platform/src/os_windows/lock_screen.rs`, `docs/DECISIONS.md`
**Commits:** 5e9af3b4 (code), 072136b8 (docs)
**Applied fix:** `LockMachine::signer_of` returns `Signer { name, key }`; `key` is a SHA-256 fingerprint of the leaf's SubjectPublicKeyInfo (algorithm OID, parameters, key bits, unused bits), read in `RuntimeTrust`. `install_dll` requires both equal; both unsigned still match (D-069 dev builds). Logic/security change: fixed, requires human verification (the real WinVerifyTrust read of the key is not exercised against a signed release build).
**Docs:** D-069 gets an appended "Amended 2026-12-17" line. The first commit edited the entry in place; 072136b8 restored it and appended the amendment, because DECISIONS.md is append-only.
**Tests:** `a_dll_with_the_same_signer_name_but_another_key_is_refused_and_removed`, `the_key_fingerprint_tells_keys_apart`; existing parity test updated. `cargo test -p sucrose-platform lock_screen`: 31 passed. `cargo clippy -p sucrose-platform --all-targets` clean. The full sucrose-platform suite was not run (other tests touch OS entries).

**Fixer group:** F1

### WR-15: `scrub_home` does not remove a profile path that appears Debug-escaped in a panic message

**Files modified:** `crates/sucrose-core/src/crash_report.rs`
**Commit:** ef5087b8
**Applied fix:** `scrub_home` also scrubs the spelling with every backslash doubled (as `{:?}` and JSON write it), longest needle first, any letter case.
**Tests:** `the_home_folder_is_scrubbed_when_a_debug_formatted_path_doubles_the_backslashes`. sucrose-core: all tests pass, clippy clean.

**Fixer group:** F1

### WR-16: `is_plain_folder_name` drops a per-display assignment for any theme folder that contains `..` anywhere

**Files modified:** `crates/sucrose-config/src/model.rs`
**Commit:** 78624664
**Applied fix:** rejects only `"."` and `".."`, plus a trailing dot or space (so `"..."` stays refused), matching `is_library_folder` in the service; separator, drive and control checks unchanged. Fixed, requires human verification (rule alignment).
**Tests:** new `a_theme_folder_with_two_dots_inside_its_name_is_kept`; `display_assignments_drop_what_cannot_be_used` now drops `..`, `...` and `x. `. sucrose-config: all tests pass, clippy clean.

**Fixer group:** F1

### WR-17: Create Theme (and Import) can enter a waiting state with no connection and never leave it
**Files modified:** apps/sucrose-portal/src/app.rs, src/dialogs/mod.rs, src/dialogs/create.rs, src/dialogs/import.rs
**Commit:** 63382e0e
**Applied fix:** CreateDialog has a `connected` flag (from link_up at open, then `create::set_connected`); submit() refuses and the Create Theme button is disabled while the link is down. open_import shows the "can't add themes until connected" error toast and opens no dialog / sends nothing when the link is down.
**Tests:** create_with_the_link_down_sends_nothing_and_never_waits, create_opened_with_the_link_down_waits_for_the_link, import_with_the_link_down_opens_no_waiting_dialog.

**Fixer group:** F3a

### WR-18: Report Theme dialog stays locked forever when the link is down or drops mid-report
**Files modified:** apps/sucrose-portal/src/app.rs, src/dialogs/report.rs
**Commit:** c5ea3347
**Applied fix:** `report::set_connected` (from on_link_event) and ReportForm::set_connected. Link down while Checking, Sending or Editing moves the dialog to a new `Phase::Lost` (line `Portal.Connection.Lost`, form editable, Close/Escape free); link up returns Lost to Editing; can_send is false while disconnected. Deviation from the suggested fix: a new Phase::Lost instead of Phase::Offline, because Offline's line says "Reporting needs an internet connection", which is wrong for a lost service link.
**Tests:** report_losing_the_link_unlocks_the_dialog_and_send_waits_for_it, report_opened_with_the_link_down_cannot_send (Phase::Lost added to the existing phase-list tests).

**Fixer group:** F3a

### WR-19: Install dialog has no way out once the service goes away during Verifying, Installing or Rechecking
**Files modified:** apps/sucrose-portal/src/app.rs, src/dialogs/install.rs
**Commit:** 2141967c
**Applied fix:** `install::on_disconnected` via `Stage::on_link_lost`: Verifying/Installing/Rechecking become Failed(Installer), Downloading becomes Failed(Download), which restores Close, Try Again, Escape and the close mark. Install/Try Again show the failure instead of waiting when the link is down. The Update window modal mentioned in the finding (IN-46) was not touched (separate finding).
**Tests:** install_losing_the_link_ends_every_stage_that_waits_for_a_report, install_losing_the_link_while_installing_makes_the_dialog_closable.

**Fixer group:** F3a

### WR-20: Display Preferences placement radios can stick on "Applying" with the wrong mode
**Files modified:** apps/sucrose-portal/src/app.rs, src/dialogs/display.rs
**Commit:** 3e011267
**Applied fix:** DisplayPreferences.connected (from link_up when the dialog opens, then set_connected from on_link_event). Going down calls the new ModeState::clear_pending, so Applying goes and the radios show the stored mode; while down, choose_mode returns early and the radio group, Remove buttons, tile clicks and row clicks are inert.
**Tests:** display_placement_losing_the_link_clears_applying_and_holds_the_radios, display_mode_clear_pending_shows_the_broadcast_mode_again.

**Fixer group:** F3a

### WR-21: Enter on the focused "Restart now" button closes the prompt without restarting
**Files modified:** apps/sucrose-portal/src/dialogs/restart.rs
**Commit:** 6c632d40
**Applied fix:** on_ok override as in priority.rs: Enter restarts the affected wallpapers when Restart now holds the focus, otherwise it is Later.
**Tests:** restart_enter_on_the_focused_restart_now_sends_the_restart, restart_enter_with_the_focus_elsewhere_is_later, restart_escape_sends_nothing.

**Fixer group:** F3a

### WR-22: Create Theme shows the "library folder not writable" error when the link drops
**Files modified:** apps/sucrose-portal/src/dialogs/create.rs
**Commit:** 37d4bf30
**Applied fix:** a `lost` flag on CreateDialog (set while the link is down, cleared when it returns) shows the existing `Portal.Connection.Lost` line; CreateFailure::Library is no longer used for a lost link. Deviation: reused the existing key instead of adding Portal.ThemeCreate.Disconnected, so no locale files changed.
**Tests:** create_losing_the_service_ends_the_wait (extended: lost line shown, no library-folder text, line goes when the link is back).

**Fixer group:** F3a

### WR-23: Arguments editor stays disabled for good when the service link drops while Save is in flight
**Files modified:** apps/sucrose-portal/src/settings/arguments.rs
**Commit:** bafd3c67
**Applied fix:** set_connected(false) clears `saving` (draft kept). The Save click body moved into ArgumentsEditor::save so it can be tested.
**Tests:** arguments_losing_the_link_while_saving_enables_the_editor_again.

**Fixer group:** F3a

### WR-24: One oversized or unencodable request silently kills the Portal's write half until the service connection breaks
**Files modified:** `apps/sucrose-portal/src/ipc.rs`
**Commit:** d707325f
**Applied fix:** `write_requests` drops the connection slot only when `breaks_connection` says so (`IpcError::Io` or `Closed`); FrameTooLarge and Encode log the request kind and skip that one request.
**Tests:** `only_an_io_failure_or_a_closed_pipe_drops_the_write_half` (the decision as a pure function; a real pipe is not reachable from a test).

**Fixer group:** F3b

### WR-25: The Ctrl+F / Escape keystroke observer is not limited to the main Portal window
**Files modified:** `apps/sucrose-portal/src/app.rs`
**Commit:** 801cd8ae (shared with WR-26: both live in the one observer closure, so they could not be split into two commits)
**Applied fix:** the main window's handle is taken in `new`; the observer returns early for a keystroke of another window.
**Tests:** `escape_in_the_editor_window_keeps_the_settings_of_the_main_window` (Escape dispatched in the real editor window; fails without the fix).

**Fixer group:** F3b

### WR-26: Escape that closes a dialog on a settings page also leaves the settings
**Files modified:** `apps/sucrose-portal/src/app.rs`
**Commit:** 801cd8ae
**Applied fix:** `cx.intercept_keystrokes` (runs before dispatch) records in `escape_met_dialog` whether the main window had an active dialog when Escape arrived; the observer (runs after the dialog's Cancel) skips the leave-settings step when the flag is set. Requires human verification of the real key path on the desktop (logic fix); the GPUI test window exercises the same dispatch path.
**Tests:** `escape_that_closes_a_dialog_over_the_settings_keeps_the_settings` (consent dialog over the General page, then a second Escape returns to the Library; fails without the fix).

**Fixer group:** F3b

### WR-27: The background image is decoded for the window size at the time it is set and never again
**Files modified:** `apps/sucrose-portal/src/background.rs`
**Commit:** 0e4af23d
**Applied fix:** `Decoded` keeps the file's source size; `render` records the viewport in device pixels and, when no decode runs and `needs_decode` (wanted size from `decode_size` more than 1.25 times the decoded size) says so, decodes again on the background executor. `finish` releases the replaced image; a failed re-decode releases the image and keeps the error, so there is no retry loop. An image at its original size or at the cap never decodes again.
**Tests:** `background_a_window_that_grew_wants_the_image_decoded_again`, `background_an_image_at_its_original_size_or_the_cap_is_never_decoded_again`. No GPUI-level resize test (the decision is pure; the render hook is thin).

**Fixer group:** F3b

### WR-28: Stretch "None" does not show the image at its native size
**Files modified:** `apps/sucrose-portal/src/background.rs`
**Commit:** c761dbf3
**Applied fix:** legacy check: `docs/legacy/portal.md` (VisualBrush with `BackgroundStretch`, WPF `Stretch.None`) and `engines.md` section 3 mean the image at its own size, centered and cropped; `fit` already did that, only the decode shrank it. `decode_target(stretch, window)` aims a None decode at the long-edge cap instead of the window, so the image keeps its native size up to `MAX_LONG_EDGE`; `needs_decode` takes the stretch, so a change to None after a shrunk decode decodes again. Leaving None keeps the larger bitmap (at most the 2560 cap, no re-decode; memory only). No docs change: the FEATURES.md row records no deviation and this restores the legacy behaviour.
**Tests:** `background_stretch_none_decodes_at_the_native_size_up_to_the_cap`, `background_a_png_for_stretch_none_is_decoded_at_its_own_size`, `background_the_change_to_stretch_none_decodes_a_shrunk_image_again`.

**Fixer group:** F3b

### WR-29: StoreView::set_connected has no transition guard and re-sends StoreRefresh on every link event while the first index loads
**Files modified:** `apps/sucrose-portal/src/store/mod.rs`
**Commit:** 62617591
**Applied fix:** `StoreView` stores `connected` (starts false) and acts only on a change, like `LibraryView::set_connected`.
**Tests:** `store_a_repeated_connected_report_asks_for_the_index_once`.

**Fixer group:** F3b

### WR-30: Store installs and card details in flight are not reset when the connection to the service drops
**Files modified:** `apps/sucrose-portal/src/store/mod.rs`
**Commit:** a4a8142d
**Applied fix:** on the link dropping, every `Running` install ends as `Failed` through `end_install` (CloudOff for 3 s, its timer set, then the card is free again); the connection banner already names the loss, so no extra toast or locale key. On the link coming up while the page is shown, `ask_waiting_cards` asks only for cards still in `CardState::Waiting`; the index refresh stays limited to the Loading phase so a Ready page is not re-parsed (a deliberate narrowing of the review's suggestion). The StoreView hook is the per-page counterpart of F3a's disconnect hooks; `dialogs::link_up` was not needed because the store page already receives `set_connected`. Left as is: the `or_insert_with` in `on_install` for a late `Downloading` after the 3 s timer; with the reset, no report of a lost connection can arrive, and the service sends none after Done or Failed.
**Tests:** `store_an_install_in_flight_ends_as_failed_when_the_link_drops`, `store_cards_without_an_answer_are_asked_for_again_when_the_link_returns`.

**Fixer group:** F3b

### WR-31: A thumbnail that failed to decode once stays failed for the whole session, also after Try Again or a rescan
**Files modified:** `apps/sucrose-portal/src/library/mod.rs`
**Commit:** 79f601bf
**Applied fix:** `show_scanned` clears `failed` next to `preview_failed`.
**Tests:** `a_new_scan_gives_a_failed_thumbnail_another_chance`.

**Fixer group:** F3b

### WR-32: `--trial-update` package build never builds the lock screen DLL it then requires
**Files modified:** `xtask/src/package.rs`
**Commit:** 9df89b23
**Applied fix:** `trial_companion_args` now also lists `-p sucrose-lockscreen`, so the DLL is built under the trial `SUCROSE_BUILD_VERSION`.
**Tests:** `a_trial_package_goes_to_its_own_folder_unless_told_otherwise` asserts the three companion crates.

**Fixer group:** F5

### WR-33: `synth-library --force` deletes `Library`, `Setting` and `pool` of any folder it is pointed at
**Files modified:** `xtask/src/synth_library.rs`
**Commit:** 175cae1f
**Applied fix:** a non-empty folder without the synthetic marker that already holds `Library`, `Setting` or the pool folder is refused before anything is written, even with `--force`; the message says --force does not delete it. `--force` still writes into a foreign folder that holds none of the three names.
**Tests:** the generate test forces into a foreign folder holding each of the three names in turn: error, files kept, no marker written.

**Fixer group:** F5

### WR-34: D-054 import allow-list is proven on debug builds only; the shipped helper and lock screen DLL are never checked
**Files modified:** `xtask/src/package.rs`, `xtask/src/main.rs` (help text)
**Commit:** 7fcf2a5e
**Applied fix:** `verify_with` takes `Rules` and reads the import table of the extracted `sucrose-elevate.exe` (KnownDLLs, ntdll, API sets; Windows, the host's KnownDLLs list read in `run_verify`) and of `sucrose_lockscreen.dll` (no Visual C++ runtime, every OS). Where KnownDLLs cannot be read only the helper allow-list is skipped, with a note line.
**Tests:** pure `check_shipped_imports` test (allowed helper, planted library, VC runtime in the DLL with and without KnownDLLs); the package round trip still passes. Not provable locally: that the real release helper and DLL pass. The release.yml `archives` job (verify-package) proves it; a failure there would be a real D-054 finding.

**Fixer group:** F5

### WR-35: Incomplete fix of WR-30: a store install started while the link is down stays on the ring for good

**Files modified:** `apps/sucrose-portal/src/store/mod.rs`
**Commit:** 9e43a4f4
**Applied fix:** `install_card` returns early while `connected` is false (card unchanged, no ring, no StoreInstall request). `set_connected` now ends every Running install as Failed in both directions of a change; the WR-29 same-state guard and the refresh/ask_waiting_cards logic on link-up are kept.
**Tests:** new `store_an_install_is_refused_while_the_link_is_down_and_a_stale_one_ends_on_the_way_up` (link down click: no request, no ring, card idle; stale Running entry ends as Failed on link-up, frees after 3 s, installs again). The `installing_store` test helper now calls `set_connected(true)` before the page is shown.
**Verification:** cargo test -p sucrose-portal -j 4 (967 passed, 0 failed), clippy --all-targets -D warnings clean, fmt -p sucrose-portal. Run in the main checkout (no worktree). IN-72 left open.

**Fixer group:** F6

## Security Threats Fixed in the Same Round

### T-05-132: store Download and Search posts in the crash-test build
**Files modified:** apps/sucrose/src/store_ops.rs, telemetry.rs (comment), Cargo.toml (comment)
**Commit:** e41a6aae
**Applied fix:** SystemStore posts use telemetry_base() = telemetry::writes_base(). Report check/post (user-initiated, not telemetry) and index/download reads are unchanged.
**Tests:** store_ops_telemetry_writes_share_the_base_of_the_telemetry_module; crash-test only: store_ops_the_crash_test_build_sends_the_download_and_search_posts_to_the_closed_address (ran with --features crash-test, passes; connects only to 127.0.0.1:9).

No docs changed.

_Fixer: Claude (gsd-code-fixer)_

**Fixer group:** F2

### T-05-331: verify-package does not fail a release with an unsigned own file
**Files modified:** `xtask/src/package.rs`, `xtask/src/main.rs`, `.github/workflows/release.yml`
**Commit:** b78d1193
**Applied fix:** `cargo xtask verify-package [--require-signed] <installer>`. With the flag every file of PROGRAMS and OWN_LIBRARIES must carry a trusted signer containing "SignPath Foundation" (failure check `signers`); on an OS without Authenticode the flag fails instead of passing. Without the flag nothing changes, so unsigned or self-signed dev packages still verify (rust.yml does not call verify-package). release.yml passes the flag only when `github.ref_type == 'tag'` (release-signing, trusted certificate); test-signing push runs are signed with an untrusted certificate that the signer check reads as unsigned, so they keep the old call.
**Tests:** `a_release_package_needs_the_foundation_signer_on_its_own_files`: argument parsing, signer rule, a fully signed package passes, the DLL alone unsigned fails, the helper unsigned fails, nothing signed fails, no Authenticode fails, the default run stays unsigned-tolerant.
**CI will prove:** the YAML step (the `$require` expansion and the tag condition) and that the SignPath release signing request really signs sucrose_lockscreen.dll (05-122-SUMMARY:170: the `binaries` configuration must be pasted from docs/RELEASE.md first); the first tag run is the proof.
**Docs:** not edited. docs/RELEASE.md (outside my allowed docs) item 6 could mention `--require-signed` on a tag run.

**Fixer group:** F5


---

_Fixed: 2026-12-17T14:58:23Z_
_Fixer: 6 gsd-code-fixer agents (sonnet), merged by the orchestrator_
_Iteration: 2_

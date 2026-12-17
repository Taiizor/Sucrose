---
phase: 05-m4-product-features
reviewed: 2026-12-17T13:57:18Z
depth: standard
files_reviewed: 233
files_reviewed_list:
  - .github/workflows/release.yml
  - .github/workflows/rust.yml
  - Cargo.toml
  - apps/sucrose-elevate/Cargo.toml
  - apps/sucrose-elevate/build.rs
  - apps/sucrose-elevate/src/main.rs
  - apps/sucrose-portal/Cargo.toml
  - apps/sucrose-portal/build.rs
  - apps/sucrose-portal/src/app.rs
  - apps/sucrose-portal/src/app/editor.rs
  - apps/sucrose-portal/src/app/editor/controls.rs
  - apps/sucrose-portal/src/assets.rs
  - apps/sucrose-portal/src/background.rs
  - apps/sucrose-portal/src/banner.rs
  - apps/sucrose-portal/src/crash.rs
  - apps/sucrose-portal/src/crash_window.rs
  - apps/sucrose-portal/src/dialogs/about.rs
  - apps/sucrose-portal/src/dialogs/consent.rs
  - apps/sucrose-portal/src/dialogs/create.rs
  - apps/sucrose-portal/src/dialogs/cycling.rs
  - apps/sucrose-portal/src/dialogs/display.rs
  - apps/sucrose-portal/src/dialogs/edit.rs
  - apps/sucrose-portal/src/dialogs/import.rs
  - apps/sucrose-portal/src/dialogs/install.rs
  - apps/sucrose-portal/src/dialogs/lock_screen.rs
  - apps/sucrose-portal/src/dialogs/mod.rs
  - apps/sucrose-portal/src/dialogs/move_library.rs
  - apps/sucrose-portal/src/dialogs/priority.rs
  - apps/sucrose-portal/src/dialogs/report.rs
  - apps/sucrose-portal/src/dialogs/restart.rs
  - apps/sucrose-portal/src/dialogs/review.rs
  - apps/sucrose-portal/src/dialogs/tray_hint.rs
  - apps/sucrose-portal/src/dialogs/update.rs
  - apps/sucrose-portal/src/header.rs
  - apps/sucrose-portal/src/i18n.rs
  - apps/sucrose-portal/src/ipc.rs
  - apps/sucrose-portal/src/library/card.rs
  - apps/sucrose-portal/src/library/drop.rs
  - apps/sucrose-portal/src/library/grid.rs
  - apps/sucrose-portal/src/library/layout.rs
  - apps/sucrose-portal/src/library/menu.rs
  - apps/sucrose-portal/src/library/mod.rs
  - apps/sucrose-portal/src/library/pagination.rs
  - apps/sucrose-portal/src/library/thumbs.rs
  - apps/sucrose-portal/src/main.rs
  - apps/sucrose-portal/src/settings/arguments.rs
  - apps/sucrose-portal/src/settings/general.rs
  - apps/sucrose-portal/src/settings/mod.rs
  - apps/sucrose-portal/src/settings/other.rs
  - apps/sucrose-portal/src/settings/performance.rs
  - apps/sucrose-portal/src/settings/personal.rs
  - apps/sucrose-portal/src/settings/row.rs
  - apps/sucrose-portal/src/settings/rows.rs
  - apps/sucrose-portal/src/settings/system.rs
  - apps/sucrose-portal/src/settings/wallpaper.rs
  - apps/sucrose-portal/src/status_bar.rs
  - apps/sucrose-portal/src/store/browse.rs
  - apps/sucrose-portal/src/store/card.rs
  - apps/sucrose-portal/src/store/mod.rs
  - apps/sucrose-portal/src/store/sidebar.rs
  - apps/sucrose-portal/src/theme.rs
  - apps/sucrose-portal/src/toast.rs
  - apps/sucrose-setup/Cargo.toml
  - apps/sucrose-setup/build.rs
  - apps/sucrose-setup/src/args.rs
  - apps/sucrose-setup/src/consent.rs
  - apps/sucrose-setup/src/i18n.rs
  - apps/sucrose-setup/src/install.rs
  - apps/sucrose-setup/src/layout.rs
  - apps/sucrose-setup/src/lib.rs
  - apps/sucrose-setup/src/main.rs
  - apps/sucrose-setup/src/migrate.rs
  - apps/sucrose-setup/src/payload.rs
  - apps/sucrose-setup/src/shell.rs
  - apps/sucrose-setup/src/startup.rs
  - apps/sucrose-setup/src/ui/host.rs
  - apps/sucrose-setup/src/ui/mod.rs
  - apps/sucrose-setup/src/ui/uninstall.rs
  - apps/sucrose-setup/src/uninstall.rs
  - apps/sucrose-setup/tests/install.rs
  - apps/sucrose-setup/tests/migrate.rs
  - apps/sucrose-setup/tests/uninstall.rs
  - apps/sucrose/Cargo.toml
  - apps/sucrose/build.rs
  - apps/sucrose/src/analytic.rs
  - apps/sucrose/src/backup.rs
  - apps/sucrose/src/clean.rs
  - apps/sucrose/src/crash.rs
  - apps/sucrose/src/cycling.rs
  - apps/sucrose/src/discord.rs
  - apps/sucrose/src/i18n.rs
  - apps/sucrose/src/install.rs
  - apps/sucrose/src/keep_awake.rs
  - apps/sucrose/src/library_ops.rs
  - apps/sucrose/src/lifecycle.rs
  - apps/sucrose/src/lock_picture.rs
  - apps/sucrose/src/lock_screen.rs
  - apps/sucrose/src/logs.rs
  - apps/sucrose/src/main.rs
  - apps/sucrose/src/modules.rs
  - apps/sucrose/src/notices.rs
  - apps/sucrose/src/os_wallpaper.rs
  - apps/sucrose/src/placement.rs
  - apps/sucrose/src/portal_link.rs
  - apps/sucrose/src/power_override.rs
  - apps/sucrose/src/privacy.rs
  - apps/sucrose/src/render.rs
  - apps/sucrose/src/service.rs
  - apps/sucrose/src/service/properties.rs
  - apps/sucrose/src/settings_host.rs
  - apps/sucrose/src/startup.rs
  - apps/sucrose/src/store_ops.rs
  - apps/sucrose/src/system_ops.rs
  - apps/sucrose/src/telemetry.rs
  - apps/sucrose/src/theme_ops.rs
  - apps/sucrose/src/theme_preview.rs
  - apps/sucrose/src/tray_menu.rs
  - apps/sucrose/src/update.rs
  - apps/sucrose/tests/common/mod.rs
  - apps/sucrose/tests/foundation.rs
  - apps/sucrose/tests/portal.rs
  - apps/sucrose/tests/store.rs
  - apps/sucrose/tests/themes.rs
  - crates/sucrose-config/src/migrate.rs
  - crates/sucrose-config/src/model.rs
  - crates/sucrose-config/tests/migrate.rs
  - crates/sucrose-core/Cargo.toml
  - crates/sucrose-core/src/archive.rs
  - crates/sucrose-core/src/author.rs
  - crates/sucrose-core/src/crash_report.rs
  - crates/sucrose-core/src/language.rs
  - crates/sucrose-core/src/lib.rs
  - crates/sucrose-core/src/library.rs
  - crates/sucrose-core/src/lock_screen.rs
  - crates/sucrose-core/src/settings.rs
  - crates/sucrose-core/src/store_marker.rs
  - crates/sucrose-core/src/version.rs
  - crates/sucrose-core/tests/archive_csharp.rs
  - crates/sucrose-core/tests/library.rs
  - crates/sucrose-http/Cargo.toml
  - crates/sucrose-http/src/analytic.rs
  - crates/sucrose-http/src/lib.rs
  - crates/sucrose-http/src/soferity.rs
  - crates/sucrose-http/tests/client.rs
  - crates/sucrose-http/tests/policy.rs
  - crates/sucrose-http/tests/posts.rs
  - crates/sucrose-http/tests/support/fake_server.rs
  - crates/sucrose-ipc/src/lib.rs
  - crates/sucrose-ipc/src/portal.rs
  - crates/sucrose-ipc/tests/socket.rs
  - crates/sucrose-lockscreen/Cargo.toml
  - crates/sucrose-lockscreen/build.rs
  - crates/sucrose-lockscreen/src/audio.rs
  - crates/sucrose-lockscreen/src/cache.rs
  - crates/sucrose-lockscreen/src/canvas.rs
  - crates/sucrose-lockscreen/src/driver.rs
  - crates/sucrose-lockscreen/src/gif.rs
  - crates/sucrose-lockscreen/src/hook.rs
  - crates/sucrose-lockscreen/src/lib.rs
  - crates/sucrose-lockscreen/src/paths.rs
  - crates/sucrose-lockscreen/src/provider.rs
  - crates/sucrose-lockscreen/src/record.rs
  - crates/sucrose-lockscreen/src/session.rs
  - crates/sucrose-lockscreen/src/trust.rs
  - crates/sucrose-lockscreen/src/video.rs
  - crates/sucrose-lockscreen/src/xaml.rs
  - crates/sucrose-lockscreen/tests/decode.rs
  - crates/sucrose-lockscreen/tests/dll_load.rs
  - crates/sucrose-platform/Cargo.toml
  - crates/sucrose-platform/src/autostart.rs
  - crates/sucrose-platform/src/install.rs
  - crates/sucrose-platform/src/lib.rs
  - crates/sucrose-platform/src/local_time.rs
  - crates/sucrose-platform/src/lock_picture.rs
  - crates/sucrose-platform/src/lock_screen.rs
  - crates/sucrose-platform/src/os_linux.rs
  - crates/sucrose-platform/src/os_macos.rs
  - crates/sucrose-platform/src/os_windows.rs
  - crates/sucrose-platform/src/os_windows/autostart.rs
  - crates/sucrose-platform/src/os_windows/awake.rs
  - crates/sucrose-platform/src/os_windows/device.rs
  - crates/sucrose-platform/src/os_windows/elevate.rs
  - crates/sucrose-platform/src/os_windows/event_loop.rs
  - crates/sucrose-platform/src/os_windows/gpu.rs
  - crates/sucrose-platform/src/os_windows/install.rs
  - crates/sucrose-platform/src/os_windows/known_folders.rs
  - crates/sucrose-platform/src/os_windows/language.rs
  - crates/sucrose-platform/src/os_windows/lock_picture.rs
  - crates/sucrose-platform/src/os_windows/lock_screen.rs
  - crates/sucrose-platform/src/os_windows/message_box.rs
  - crates/sucrose-platform/src/os_windows/power_override.rs
  - crates/sucrose-platform/src/os_windows/prereq.rs
  - crates/sucrose-platform/src/os_windows/save_dialog.rs
  - crates/sucrose-platform/src/os_windows/scheduler.rs
  - crates/sucrose-platform/src/os_windows/thumbnail.rs
  - crates/sucrose-platform/src/os_windows/tray.rs
  - crates/sucrose-platform/src/os_windows/trust.rs
  - crates/sucrose-platform/src/os_windows/url.rs
  - crates/sucrose-platform/src/os_windows/userinit.rs
  - crates/sucrose-platform/src/power_override.rs
  - crates/sucrose-platform/src/unsupported.rs
  - crates/sucrose-platform/src/userinit.rs
  - crates/sucrose-platform/tests/scheduler.rs
  - crates/sucrose-platform/tests/userinit.rs
  - crates/sucrose-store/src/cache.rs
  - crates/sucrose-store/src/install.rs
  - crates/sucrose-store/src/lib.rs
  - crates/sucrose-store/tests/install.rs
  - crates/sucrose-store/tests/reads.rs
  - crates/sucrose-sysinfo/Cargo.toml
  - crates/sucrose-sysinfo/src/lib.rs
  - crates/sucrose-sysinfo/src/wmi_info.rs
  - crates/sucrose-update/Cargo.toml
  - crates/sucrose-update/src/keys.rs
  - crates/sucrose-update/src/lib.rs
  - crates/sucrose-update/src/naming.rs
  - crates/sucrose-update/src/package.rs
  - crates/sucrose-update/src/release.rs
  - crates/sucrose-update/src/signature.rs
  - crates/sucrose-update/src/verify.rs
  - crates/sucrose-update/tests/fixtures/release.json
  - xtask/Cargo.toml
  - xtask/src/fetch_engines.rs
  - xtask/src/localize.rs
  - xtask/src/lockscreen.rs
  - xtask/src/main.rs
  - xtask/src/measure.rs
  - xtask/src/package.rs
  - xtask/src/pe_imports.rs
  - xtask/src/sandbox.rs
  - xtask/src/serve_update.rs
  - xtask/src/synth_library.rs
  - xtask/src/update_keys.rs
findings:
  critical: 0
  warning: 35
  info: 77
  total: 112
  necessity: 2
status: issues_found
---

# Phase 5: Code Review Report

**Reviewed:** 2026-12-17T13:57:18Z
**Depth:** standard
**Files Reviewed:** 233
**Status:** issues_found

## Summary

Whole-phase review of Phase 05 (M4 — Product features) at the phase gates, HEAD 5cc6f6d4, diff base b7ffc71b (the phase start). The 233 source files the phase changed (about 225,000 lines; the 117 locale and translation-review YAML files were left out as data) were split by area into 12 lanes, each read by one gsd-code-reviewer at the same time. The reviewers ran nothing (no cargo, no apps); the orchestrator's gate at the same HEAD was green (cargo test --workspace 4448 passed, 0 failed; clippy -D warnings and fmt clean). Lane ids were renumbered into one sequence; the map is at the end.

No critical finding: no security hole, data loss or crash a user can hit was found. The 34 warnings cluster in three places: Portal dialogs and views that wait on the service and do not recover when the link drops (WR-17..WR-24, WR-29, WR-30), service workers that are not held back against each other (WR-02, WR-04, WR-08), and the lock screen apply and cache paths (WR-05..WR-07, WR-14). The leads the Round F executors handed to the review were evaluated in lane 3 and lane 8 (see WR-05..WR-07, and the info items about the inert-DLL status, the helper exit 7 text, the log line naming the dialog's theme and the unhook result).

### Lane 1: apps/sucrose service core (service.rs and its module)

service.rs (about 9,800 non-test lines of 17,824) and service/properties.rs (about 940 non-test lines of 2,076) were read for the IPC accept path, the library move and clear flow, the Use and cycling path, the Fleet placement and respawn code, the exit and Close Applications flow, and the property host. The tests modules were not reviewed line by line. No unwrap/expect/unsafe/indexing hazards were found outside tests (grep-checked). The shutdown, move, Use and property paths are consistent with the documented rules. One real defect was found (a renderer spawn failure is never retried) and a few smaller items.

necessity reference file: not read (the reference was not needed for the single necessity item, which rests on the code alone).

### Lane 2: apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations

Reviewed the non-test code of the theme, store, OS wallpaper, update, settings host and startup modules (the `#[cfg(test)]` parts were
not read). The code is carefully defended: the rollback paths, the staging folders, the path checks (single folder names, links
never followed, canonicalised thumbnail and export destinations), the consent gates and the key checks of the update all hold up when
traced. No security hole or crash was found. Three real defects remain, all at the seams between modules: two workers that clean or
write the same library folder without knowing each other, and a log line that prints values another comment promises are never
logged.

No external reviewer evidence and no structural findings were provided.

### Lane 3: lock screen (apps/sucrose lock_screen.rs and lock_picture.rs, crates/sucrose-lockscreen)

Reviewed the lock screen DLL crate (provider, trust check, records, hook, driver, session state machine, GIF/video/audio decoders, cache, canvas) and the service side (`lock_screen.rs`, `lock_picture.rs`). The security-relevant core (protected-folder check, no-create writes, catch_unwind on every entry, no DllMain, no registration export) is sound: the trust rule checks owner, ACL, reparse state and final path on the opened handle, and the medium is parsed in pure Rust (GIF) or by Media Foundation only after the trust check. I found no critical issue.

Three warnings: a UI-thread path that can build a second driver and a new XAML bitmap after the session has ended (the thing T-05-307 is meant to prevent), a first-frame cache whose key does not change when the medium changes (a previous video's frame is shown on every later lock), and an Off request that is silently ignored when Sync with Desktop is on and the desktop theme moved.

`xaml.rs` (6630 lines of generated bindings copied from the spike) was not read line by line; only its inclusion and lint allowances were checked. The necessity review reference was not read, so no necessity findings are made. The four leads from the executors are answered at the end.

### Lane 4: apps/sucrose remaining service modules (render, telemetry, tray menu, discord, library, cycling, placement, system ops, backup, crash, logs, power override, ...)

Read the non-test code of every listed file in full (test modules were skipped except where a test shapes behaviour). The
modules are in good shape: consent gating in telemetry and crash reports is consistent (one pair of gates in privacy.rs, every
caller uses it), the Discord client keeps blocking pipe I/O off the module thread, the system worker's busy accounting and the
backup/restore swap with roll-back hold up under the traces I ran, and the Hinnant date arithmetic in logs.rs, the cycling clock
(hold/resume/epoch) and the tooltip cut (UTF-16 units, char boundaries) are correct. The log file names that Clear Logs keeps match
what `sucrose-log` writes (`<app>.<date>.log`, daily, UTC). The Discord resource counts (49/24/24/37) match the locale files.

Two real defects remain, both in the Clear Cache / Clear Library path (one needed a look at the gate built in service.rs, noted in the
finding). No critical issues. The known flaky power_override test is not re-reported.

### Lane 5: apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate

Lane 5 covers the setup (install engine, migration, uninstall engine, setup window and uninstall dialog), the elevated helper stub and the service integration tests. The install engine (lock, stage, verify, swap, rollback) and the uninstall engine are carefully built: no `unwrap`/`expect`/`println` in non-test code, every OS call behind a fakeable trait, the lock taken before any stage is reported, and the leftovers of a cut-off run recovered at the next start. The elevated helper takes a closed verb set and nothing else.

No critical issue was found. Three warnings: the uninstall engine removes the user's Apps and features entry, shortcuts and startup entries before it deletes the install folder, so a failed folder removal cannot be retried (the retry says "not installed" while files remain); the install rollback after a failed startup-entry conversion does not undo what the conversion already wrote or replaced; and a measurement test passes a monitor count where a start count is expected, which makes it time out on a two-monitor machine.

The 3 s exit bound test routed elsewhere (portal.rs:278) was not re-reported; two sibling timing assumptions are listed as info.

The necessity rubric (`necessity-review.md`) was read; no necessity finding was made, so `necessity: 0`. No structural findings block and no external reviewer evidence were provided.

### Lane 6: crates sucrose-platform, sucrose-update, sucrose-store

All 51 files of the lane were read (test files for scheduler, userinit and the store were skimmed for reliability only). No fallow structural block was supplied and no external reviewer evidence was supplied.

The trust anchor (`sucrose-update`: strict signature parse, canonical signed text, Ed25519 verify, size/SHA-256 stream checks, 7z single-entry extraction capped at the signed size, test keys behind `cfg(test)`/`test-keys`) held up against the traces I tried: no field can inject a newline into the signed text, an asset name cannot carry whitespace or a separator, a bigger-than-signed entry is cut at size+1, and a wrong digest removes the extracted exe. The elevated-helper surface (`userinit`, `power_override`, `lock_screen`) is built as pure rules over small traits and checks the folder ACL, reparse points, PE machine and signer before it writes. The Windows FFI code has a `// SAFETY:` comment on every block and paired COM/handle guards.

Risks the Accepted decisions already name (D-036/D-053/D-054 plantable helper in the per-user folder, D-069 "both untrusted" signer parity for development builds, the revocation retry in `trust.rs`) are not reported as defects.

Two warnings and five info items remain. Nothing found is a crash, data loss or an exploitable hole without a precondition.

### Lane 7: crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo

All 30 files were read (source modules in full; the large test files and the type-definition body of `sucrose-ipc/src/portal.rs` were read selectively: logic, constants, `impl` blocks, `kind()`, `apply()`, the tests that pin behaviour I judged risky). No critical issue was found. The HTTP client (address policy per redirect hop, byte caps counted on the bytes read, never-retried writes, resumable download and pacer), the archive check and extraction (name rules, link refusal, case-insensitive collisions, counted caps, create_new writes, cleanup on failure), the lock screen header framing, the WMI apartment guard and the settings reader were traced for edge cases and hold up. Two warnings (a privacy scrub that misses Debug-escaped paths, and a folder-name rule that is stricter than the library's own) and six info items remain. The necessity assessment (#4100) was not performed in this lane.

### Lane 8: Portal dialogs (apps/sucrose-portal/src/dialogs)

All 17 files under apps/sucrose-portal/src/dialogs were read in full (production code; the test modules were skimmed only where they state intent). No security hole and no data-loss path was found: every link target is a build-time https constant or a checked value (is_mail / library::is_url, http and https only; the mailto local part cannot hold ':', '?' or a second '@'), no dialog touches the disk or the registry for its own account (D-032), and the Portal never reads an archive. The recurring defect class is UI state: dialogs that lock their own dismissal while they wait for the service (Escape, Close and the close mark blocked) but do not leave the waiting state when the link is down or drops, because ServiceLink::send drops requests while no connection exists (apps/sucrose-portal/src/ipc.rs:236-249, the dropped request is only logged) and only Import, Create (and Edit/Lock Screen/Share) react to a disconnect. The Display Preferences mode radios have the same hole in a quieter form.

Lead from 05-117 (Busy shown as the Failed line in the Lock Screen dialog): evaluated, see IN-01. It is reachable only in a narrow case and the shown text is acceptable; not a defect to fix before ship.

Necessity (#4100): no finding raised. The necessity reference was not loaded for this lane; nothing in the reviewed files looked like an impossible-state guard.

### Lane 9: Portal settings pages (apps/sucrose-portal/src/settings)

Reviewed the Portal settings pages (General, Personal, Performance, Wallpaper, System, Other), the shared row/field helpers
(row.rs), the Arguments editor and the test-only completeness table (rows.rs, compiled only under cfg(test); skimmed, tests
not audited line by line). The non-test code follows the "show only what the service broadcast" rule consistently. File I/O
(folder precheck, image check) runs on the background executor, OS pickers are asynchronous, and the destructive System
actions (clear, reset, restore) send their request only from the confirming button. No unsafe code, no secrets, no path
handling that reaches the filesystem on the UI thread. One real state-handling defect was found in the Arguments editor; the
rest are minor.

Template note: the page types are very repetitive (commit/clamp/send blocks in every page); this is consistent, not a defect.

### Lane 10: Portal root modules and build (apps/sucrose-portal/src/*.rs, build.rs, Cargo.toml)

Portal root modules and build (main, app, ipc, crash, crash_window, background, banner, header, status_bar, theme, toast, i18n, assets, build.rs, Cargo.toml). The code is careful: the panic hook, the crash hand-over, the IPC supervisor and the bidi helpers hold up against the edge cases traced (size caps, double panics, reconnect counting, UTF-8 cuts). No security hole or data-loss path was found. Production code was read in full; the large `#[cfg(test)]` parts were skimmed only. Findings that depend on library behaviour were checked in the pinned gpui-pre 0.3.16 and gpui-component 0.13.0 sources. The necessity pass (#4100) was not run in this lane, so no `necessity:` count is given.

### Lane 11: Portal library, store and app/editor (apps/sucrose-portal/src/library, store, app)

Reviewed the non-test code of the Portal library (grid, cards, menu, drop, thumbnails, pagination, layout), the store page (browse rules, cards, sidebar, view) and the properties editor (window, controls). Tests were read only where they affect reliability. The unsafe/unwrap/println scan of the non-test code is clean; thumbnail decoding is bounded (header check, JPEG scaling, shared decode budget, file size cap), the drop handler never opens or runs a dropped file, and index arithmetic in the grid, pagination and layout is guarded.

The real defects are all in how the store page (and, less so, the library page) handle the loss and return of the service connection: one redundant-request loop, one stuck-state case, one failed-thumbnail memory that survives a rescan. None is a security issue. Necessity assessment (necessity-review.md was not loaded for this lane): no necessity findings were raised.

### Lane 12: xtask, CI workflows and the workspace manifest

All 15 files were read; the non-test code of the security-relevant ones was read line by line (serve_update, update_keys, pe_imports,
lockscreen, package, fetch_engines, the generators of sandbox and synth_library, both workflows, both manifests). localize.rs was read for
its parsers, review-list and run paths. measure.rs (4376 lines, mostly statistics and formatting) was sampled: the process sampler,
adapter checks, summary maths, offset parsing and every indexing site (`c[0]`, `adapters[0].1[0]`) were traced; the guarantees behind them hold.
Test modules were not reviewed except where they show intent. No cargo command was run.

Found clean: the update fixture server (path resolution is a whitelist of two plain names, loopback only, bounded head, Range maths
checked), update key handling (keys refused inside the workspace, never printed, create_new writes, signature read back through the strict
parser before it is written), archive extraction in fetch_engines (hash before open, staging folder, top-folder and link checks, no
destination taken from an archive), the workspace manifest (the three gpui-pre patch lines carry one rev; unsafe lint denied;
xtask's `signing` feature is kept out of product builds by the `-p` package lists).

No critical issue. Three warnings: a packaging path that cannot work since 05-113, a destructive `--force`, and a security check (D-054)
that runs on the debug binaries, not the ones that ship.

Necessity (#4100) was not assessed: the necessity-review reference was not loaded for this lane, so no `necessity:` count is given.

## Critical Issues

None.

## Warnings

### WR-01: A failed renderer spawn in Fleet::spawn leaves the monitor blank with no retry

**Lane:** 1 (apps/sucrose service core; lane id WR-01)

**File:** `apps/sucrose/src/service.rs:7863-7904` (caller `7815-7833`, `7739-7756`)
**Issue:** `Fleet::spawn` assigns a slot, stores the assignment and joins the group before it calls `ctx.supervisor.spawn(slot)`. When that call fails (process creation refused, for example by an AV scan or low resources) the function logs and returns `false`, but nothing records the slot as wanted: `self.stopped` is not set, `rule_closed` is not set, and `apply_snapshot` still stores the monitor in `self.monitors` (line 7756). The next topology snapshot therefore sees the monitor as already running (`running_targets` is built from `self.monitors`), so `placement_actions` yields `SetRect`, not `Spawn`, and `move_to` sends to a slot with no connection. The `revive_stopped` and `respawn_closed` retry paths only look at `stopped` and `rule_closed`, so neither picks it up. Trigger: a transient spawn failure at service start, at a monitor hot-plug or at a display mode change. Consequence: that monitor shows no wallpaper until the user does a Use, Reload or restarts the service; the only trace is a warn line (the use path reports NO_RENDERER_STARTED only when no renderer started at all).
**Fix:** On a failed spawn, mark the slot so the existing retry path covers it, for example:
```rust
Err(error) => {
    tracing::error!(%error, slot, monitor = %monitor.id, "cannot start the renderer");
    self.stopped.insert(slot); // revive_stopped retries it on the next Use / reload
    false
}
```
or close the slot again (`self.slots.retire` plus removing the assignment) so the next snapshot spawns again, and record a notice when the budget is spent.

### WR-02: A store install start recycles the staging folder of a running import or create

**Lane:** 2 (apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations; lane id WR-01)

**File:** `apps/sucrose/src/store_ops.rs:754-761` (also `:995-1000`); other side: `apps/sucrose/src/theme_ops.rs:1318-1320`, `:1729-1737`
**Issue:** When the store worker takes an install while no other install runs (`clean == true`), it calls `clean_leftovers` on the
library of that install. That function sends every library folder named `<25 letters or digits>.tmp` to the recycle bin
(`staged`, `is_install_key`). The theme worker is a different thread and a different queue, and the service does not make the two
exclude each other (`service.rs:3574-3597` queues a store install with no check of the theme worker, `service.rs:3682-3713`
queues imports and creates with none of the store worker). `import_one` and `create_theme` stage in exactly the same shape:
`install_key(..)` (same 25-character alphabet) plus `.tmp`. The comment at `:753` only considers other store installs ("a running
install's staging folders are named like leftovers"). Trigger: the person imports a large archive (or creates a Web or
Application theme from a big folder) and, while it extracts or copies, clicks Install on a store card. The import's or create's
staging folder goes to the recycle bin mid-write. The import then ends with a location error or a failed rename (`theme_ops.rs:1326-1349`)
and the create ends Failed(Library); the work is lost and the staging data sits in the bin. The create's `.creating` marker does not
help, because `clean_leftovers` never looks at it.
**Fix:** Do not clear folders that another worker may own. Either (a) in `clean_leftovers` skip any folder that holds
`.creating` and run the clean only when `themes.busy()` is false (pass a "library worker is busy" flag into `StoreWorker`), or (b)
give store staging folders their own recognisable name (for example `<key>.store.tmp`, or write a `.installing` marker as the create
does) and clear only those:
```rust
let staged = |name: &str| name.strip_suffix(STAGING_SUFFIX).is_some_and(is_install_key);
// and in the folder loop: skip a folder that is not marked as a store staging folder
if !folder.join(STORE_STAGING_MARKER).is_file() { continue; }
```

### WR-03: "setting changed" logs the values of CEF and WebView2 switches (and adapter names), contradicting the stated rule

**Lane:** 2 (apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations; lane id WR-02)

**File:** `apps/sucrose/src/settings_host.rs:644-651` (callers `apps/sucrose/src/service.rs:3300`, `:3459`)
**Issue:** `describe` is documented as "the variant and its value, never a path (D-08)" and `check_switches` (`:350`) says "a value is never
logged". But `describe` only special-cases `BackgroundImage`; every other change goes through `format!("{other:?}")`.
`SettingChange::CefArguments(Vec<SwitchView>)` and `WebArguments` derive `Debug` over `SwitchView { name, value }`, so each save of the
argument editor writes all names and all values to the log at info level. Values are free text of up to 512 bytes and are
routinely paths or addresses (`user-data-dir=<folder under the profile>`, `proxy-server=<host or user:password@host>`). The same
happens for `GraphicAdapter` and `NetworkAdapter` (hardware names) and `ScreenDevice`. The log is what the person attaches through the
log bundle, so this leaks what the code comments promise it never writes.
**Fix:** Log the shape, not the content, for the free-text variants:
```rust
SettingChange::CefArguments(list) | SettingChange::WebArguments(list) => {
    format!("{}({} switches)", if matches!(change, SettingChange::CefArguments(_)) { "CefArguments" } else { "WebArguments" }, list.len())
}
SettingChange::GraphicAdapter(name) | SettingChange::NetworkAdapter(name) => {
    format!("Adapter({})", if name.is_empty() { "default" } else { "set" })
}
```
and add a test that a change with a value never shows the value in `describe`.

### WR-04: A store install is not held back during a library move and keeps writing into the old library

**Lane:** 2 (apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations; lane id WR-03)

**File:** `apps/sucrose/src/store_ops.rs:368-413` (queue), `apps/sucrose/src/store_ops.rs:1033-1088` (`install_theme`); found while tracing, the gap is in `apps/sucrose/src/service.rs:3574-3597` and `:915-947` (another lane's file)
**Issue:** `PortalRequest::StoreInstall` is the one theme-writing request that is not refused while `fleet.library_move` is set:
import, create and save all check it (`service.rs:3692`, `:3704`, `:3718`), the store install does not. `LibraryMoveFlow::start` in turn
does not look at `store.busy()` or `themes.busy()`. The install takes the library path when it is accepted, so an install that is
accepted during the move, or one that is already downloading when Move Library starts, finishes by renaming `<key>.tmp` to `<key>`
inside the old library after the move copied (or emptied) it. The Portal is told `Done`, the theme is not in the library the settings
now name, and the old folder may be recreated. Narrow trigger (install and move at the same time), but the consequence is a theme
reported installed that is not there.
**Fix:** In `service.rs` refuse `StoreInstall` while `fleet.library_move.is_some()` with `StoreInstallFailure::Library` (as the import
does), and make `LibraryMoveFlow::start` answer `Busy` while `store.busy()` or `themes.busy()` (the clears already do this through
`clear_busy`).

### WR-05: A late tick after the session ended builds a new Driver and a new XAML bitmap

**Lane:** 3 (lock screen; lane id WR-01)

**File:** `crates/sucrose-lockscreen/src/hook.rs:379-425` (and `hook.rs:438`)
**Issue:** `ui_tick` starts a session whenever the thread-local slot is empty and neither `stop` nor `STOP` is set. It never looks at `UI_DONE`. `finish()` empties the slot and sets `UI_DONE`, but `STOP` is only set by the worker a moment later (its loop sleeps up to `TICK_INTERVAL` = 10 ms before it sees `UI_DONE`). At the unlock the worker deliberately posts a `Housekeeping` message to the UI thread (`post()`, `hook.rs:998-1000`, "so that the UI thread can still see the end"), and the CALLWNDPROC hook usually ends the session first (`on_window_event` calls `finish`). The thread message is then taken by `hook_proc`, calls `on_tick(false)`, finds the slot empty and `STOP` still false, and runs the start path again: `Driver::new` (reads the guard, adds a strike and writes it), `XamlStage::new` (`WriteableBitmap::CreateInstanceWithDimensions` on a XAML tree that is going away), a log line "first tick", and a cached-frame read. The same happens for a frame the frame thread posts after `UI_DONE` (`pump` checks the flag only at the top of its loop). This is the XAML work after the end that `finish()`'s comment and T-05-307 say must not happen; the strike is written and cleared again, so an interrupted second session leaves a stray strike behind.
**Fix:**
```rust
fn ui_tick(slot: &mut Option<Ui>, stop: bool) {
    let now = elapsed_ms();
    if slot.is_none() {
        if UI_DONE.load(Ordering::SeqCst) {
            return; // the session already ended on this thread: never start another
        }
        // ... existing start path
```
Add a unit/source test next to `every_hook_entry_runs_inside_catch_unwind` that `ui_tick` reads `UI_DONE` before creating a driver.

### WR-06: The first-frame cache key does not change with the medium, so an old video's frame shows on every later lock

**Lane:** 3 (lock screen; lane id WR-02)

**File:** `crates/sucrose-lockscreen/src/hook.rs:418` and `hook.rs:897` (key), `crates/sucrose-lockscreen/src/cache.rs:58-61` and `cache.rs:94-100` (create-new only)
**Issue:** `cache_name(&start.medium, canvas, fit)` hashes the path of the protected copy. That path is always `<install>\\Media\\Medium.<ext>`, whatever video the person applied. `write_cached` uses `create_new`, so the file written for the first video is never replaced, and `lock-apply` does not clear the `Cache` folder (`crates/sucrose-platform/src/lock_screen.rs:340-425` only creates it). Trigger: apply video A (mp4), lock once so its first frame is cached, apply video B (mp4) with the same fit and screen. Every later lock shows A's first frame (`set_cached_frame`, `driver.rs:429-444`) until B's decoder produces its own first frame (hardware start-up plus the 10-sample prime, plus up to 10 s if sound is on, see IN-14). The stale file is only pruned after 30 days or when five newer names exist, and the same name is then recreated from whichever video plays at that time. The legacy key used the source path of the medium, which differed per video; the port changed the meaning of the key without recording it in FEATURES.md.
**Fix:** include the content identity in the key, which the config already holds: `format!("{medium}|{sha256}|{w}|{h}|{fit}|raw")` (pass `config.sha256` through `Start`), or have `lock-apply` delete `Cache\\frame_*.bgra` when the medium's digest changes. Add a test that two different media with the same extension give two cache names.

### WR-07: Turning the lock screen Off with Sync on does nothing when the desktop theme moved, and reports Applied

**Lane:** 3 (lock screen; lane id WR-03)

**File:** `apps/sucrose/src/lock_screen.rs:257-265`, `:395-404`, `:572-577` (and the dialog side `apps/sucrose-portal/src/dialogs/lock_screen.rs:266, 366`)
**Issue:** For an Off request `run_apply` resolves `target_key`, which with `choice.sync` returns the desktop's selected theme whenever that theme is playable, and `apply_plan(Want::Off { theme })` removes the provider only when `config.theme == theme`. The dialog sets `enable` only when the view's theme equals the card's folder (`is_current`), so Off is always asked from the theme that is installed. Trigger: apply theme A with Sync on (config.theme = A); later use theme B on the desktop (`Library.Selected` = B; D-18 says the copy changes only on Apply); open the dialog from card A, switch it Off, press Apply. `target_key` returns B, `config.theme` is A, the plan is `Nothing`, no prompt is raised, the outcome is `Applied`, and the fresh view still shows the lock screen On with theme A. The same comparison in the picture mode (`:575`, `state.theme`) skips `run_restore` and falls through to the live path, which also does nothing, so the still picture stays too. The test `enable_off_on_the_current_medium...` (`:1327-1334`) pins only the case where the desktop theme equals the installed theme, so the hole is untested.
**Fix:** Off must not depend on the desktop theme: remove when the installed theme equals either the dialog's theme or the synced one, e.g. `Want::Off { themes: [&choice.theme, target] }` and `config.theme == any`; apply the same two-name match in the restore check at `:575`. Add a test with config A, dialog A, selected B, sync on.

### WR-08: Clear Cache and Clear Library are not held back while an update or prerequisite install is downloading into the cache

**Lane:** 4 (apps/sucrose remaining service modules; lane id WR-01)

**File:** `apps/sucrose/src/clean.rs:189-216` (the gate), with the caller's input built at `apps/sucrose/src/service.rs:1210-1223` (another lane's file, found while tracing this gate)
**Issue:** `ClearBusy` only knows the library move, library maintenance, the store worker, the theme worker and the system worker. The update
module downloads its package into `<data>/Cache/Bundle` (`update.rs:60,370`) and the prerequisite installer downloads and runs from
`<data>/Cache/Install/<pid>-<nanos>` (`install.rs:188-198`). Clear Cache empties the whole `Cache` folder (`empty_folder`), so a click on Clear
Cache while an automatic update (`Update.Auto`) or an install is in its download stage deletes the partly written file. Rust opens files with
`FILE_SHARE_DELETE`, so the delete succeeds, the downloader keeps writing into an unlinked file and the later verify/rename step fails: the
update or install ends as a failure the user did not cause and nothing explains it. (During the installer's own run the exe is locked, so
the delete only counts as `failed`.) The legacy Clear Cache killed every Sucrose process, so this race is new with the live clear (D-30).
**Fix:** Add the two workers to the gate and refuse with Busy while either has work:
```rust
pub struct ClearBusy { /* ... */ pub update: bool, pub install: bool }
// gate(): (moving || maintenance || store || themes || system || update || install).then(|| busy(action))
// service.rs clear_busy(): update: !matches!(last_update stage, idle/up-to-date/failed), install: install.is_some()
```
A cheaper alternative is to make `clear_cache` skip `Bundle` and `Install`, but then the "everything inside Cache" claim of FEATURES.md changes and needs recording.

### WR-09: Clear Library moves every sub-folder of the library folder, not only themes, so the confirmation count can be far smaller than what moves

**Lane:** 4 (apps/sucrose remaining service modules; lane id WR-02)

**File:** `apps/sucrose/src/clean.rs:156-171` (filter at 158-162; `theme_ops::is_library_folder`)
**Issue:** The folders to move are every directory entry whose name passes `is_library_folder`, which is a file-name syntax check only (no
`SucroseInfo.json` test). The Portal's question and its enabled state come from `clean::sizes`, which counts themes found by
`library::scan`. A library location may be any existing writable folder (`check_location` accepts a folder that already holds other content, and
`library_is_safe` only refuses a drive root or a folder that holds the data folder). Trigger: the library location is pointed at a folder that has
2 themes and 30 unrelated sub-folders (a user-chosen shared or documents folder); the dialog says "Themes in your library: 2" and the action
sends all 32 folders to the Recycle Bin, and the `properties` copies of 32 names are deleted for good (D-27). The Bin makes the folders
recoverable, but the property copies and the surprise are not. FEATURES.md and the module doc say "theme folder" and "loose files, links
and staging folders are not themes", so the code does less than it claims.
**Fix:** Move only folders the scan lists (valid and corrupt themes) or that contain the info file:
```rust
let scan = library::scan(library, &app_version())?;
let names = scan.themes.iter().map(|t| t.folder.clone())
    .chain(scan.corrupt.iter().map(|c| c.folder.clone()))
    .filter(|name| theme_ops::is_library_folder(name));
```
(or test `library.join(name).join(INFO_FILE).is_file()` before `theme_ops::delete`), and make the question's count use the same list.

### WR-10: A failed removal of the install folder leaves leftovers that no retry can remove

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id WR-01)

**File:** `apps/sucrose-setup/src/uninstall.rs:349-363` (with `rust_install_present` at `:174` and the retry at `apps/sucrose-setup/src/ui/uninstall.rs:250-254`)
**Issue:** `remove_everything` removes the Apps and features entry (`remove_uninstall_entry`, line 349), the shortcuts, the startup entries and the machine-wide entries first, and deletes the root last (`remove_tree(root)`, line 356) and the data folder after that (line 359). The comment at line 350 and the test `a_failed_step_keeps_the_install_so_a_second_try_can_finish` only cover a failed registry/shortcut step. When the folder removal itself fails (a scanner, the shell or a preview handler holds a file in `App\\` for longer than the 5 x 300 ms retries), `fs::remove_dir_all` has usually already deleted part of the tree, possibly `App\\files.json`. The dialog then shows the Failed page with Try Again; the retry calls `rust_install_present` (`App\\files.json` exists), finds it missing, and returns `NotInstalled` ("Setup found no installed Sucrose to remove, so it changed nothing") while the folder and its files stay on disk. The Apps and features entry is already gone, so the user has no entry left to run the uninstaller again. The same happens when Delete Settings succeeds on the root but fails on the data folder: the root and the manifest are gone, so the data folder is never offered for removal again.
**Fix:** Make the order retry-safe: delete the install folder content first except the manifest and the setup copy, and remove `files.json`, the uninstall entry and the shortcuts only after the folder and the data folder are gone. For example:
```rust
// 1. stop processes, startup entries, machine step, gpu values (idempotent)
// 2. remove the data folder (Delete Settings) while the manifest still marks the install
// 3. remove the root's content; keep files.json and Setup.lock until last
// 4. only then: remove shortcuts and the Uninstall entry, drop the lock, delete the root
```
At minimum, keep the Uninstall entry until `remove_tree(root)` and the data folder succeeded, and add an engine test whose root removal fails (for instance a held file in a scratch root) and then retries.

### WR-11: The rollback after a failed startup conversion leaves the entries the conversion already changed

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id WR-02)

**File:** `apps/sucrose-setup/src/install.rs:560-572` (conversion in `apps/sucrose-setup/src/startup.rs:113-145`)
**Issue:** `startup::convert` is not atomic: it first replaces the C# Priority token (one elevated write), then writes the Rust Run value or task, then removes the C# task and the C# Run value. When a later step fails (for example the classic task cannot be removed in a Priority + Scheduler setup, or `enable_task` succeeded and `remove_legacy_task` fails), `undo.roll_back` restores the App folder and the classic folders but never reverts the registry or task changes. Result: the install is reported "rolled back" and the C# folders are back, but the Winlogon Userinit value now holds the Rust token (a path inside `App\\`, which does not exist at all when there was no previous App), or a Rust `Sucrose.Service` task/Run value points to a deleted `App\\sucrose.exe`, while the C# task is still registered. The user gets a broken or doubled startup entry after a "rolled back" install. The tests `a_refused_prompt_rolls_the_whole_install_back` and `a_new_service_that_does_not_start...` cover only a refused prompt and a dead service, never a failure after a first write.
**Fix:** Record what `convert` did and undo it in `roll_back`: remove the Rust Run value/task it wrote (`disable_autostart`, `disable_scheduler_task`), and for a replaced Priority token run a reverse helper verb or refuse the conversion when a later step is not available. Add a test with `priority + scheduler` where `remove_legacy_task` fails and assert the entries equal the state before the run.

### WR-12: `stay_awake_holds_while_a_wallpaper_plays` passes the monitor count as the engine-start count

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id WR-03)

**File:** `apps/sucrose/tests/foundation.rs:244`
**Issue:** `wait_for_engine_starts_on_every_slot(service, count)` in `common/mod.rs:579` waits until the renderer of every monitor slot has logged at least `count` engine starts (the number of slots is read inside from `monitor_slots()`). Every other caller passes the literal number of starts (1, 2, 3). Here the call passes `monitor_slots()` as `count`. On one monitor the value is 1 and the test works; on the maintainer's two-monitor setup (a second display is kept on for multi-monitor checks) each slot must log 2 starts after a single Use, which never happens, so the test panics after the 30 s wait ("2 slot(s) had to log 2 start(s) each") although the behaviour under test is fine. The other half of the proof (setting off: nothing held) is then never reached on that machine.
**Fix:**
```rust
wait_for_engine_starts_on_every_slot(&off_service, 1);
```
and drop the unused `monitor_slots` import from `foundation.rs:9`.

### WR-13: Store theme listing walk has no cap on folders or requests and no visited set

**Lane:** 6 (crates sucrose-platform, sucrose-update, sucrose-store; lane id WR-01)

**File:** `crates/sucrose-store/src/install.rs:259-296` (`plan`)
**Issue:** `plan` bounds files (`MAX_FILES`), total bytes, folder depth (`MAX_DEPTH` = 8) and the size of one listing (`LISTING_CAP` = 4 MiB), but not the number of folders or of listing requests. A `dir` entry is pushed for every directory entry of every listing, and the path is never remembered, so a listing that names the same folder (even itself) twice, or that carries a few thousand `dir` entries, is walked again each time: the work is up to (entries per listing)^8 GET requests, each a fresh `get_bytes`. The store answer is documented as untrusted (module header), the checks of `check_entry` pass for such entries (they are safe names under the theme folder), and the loop only ends on `MAX_DEPTH`, so a hostile or broken store answer (or a self-referencing folder entry from a server bug) makes "Install" hang with an endless request stream and no error, while the progress stays at 0. There is no cancel in this round (`never` flag).
**Fix:** Count requests and remember folders already queued, for example:
```rust
const MAX_FOLDERS: usize = 200;
let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
// ...in EntryKind::Dir:
if !seen.insert(relative.to_ascii_lowercase()) { continue; }
if seen.len() > MAX_FOLDERS || depth + 1 > MAX_DEPTH {
    return Err(InstallError::Refused("the theme has too many folders".to_owned()));
}
pending.push((relative, depth + 1));
```

### WR-14: Lock screen DLL parity compares only the leaf certificate's common name

**Lane:** 6 (crates sucrose-platform, sucrose-update, sucrose-store; lane id WR-02)

**File:** `crates/sucrose-platform/src/lock_screen.rs:321-326` (with `os_windows/lock_screen.rs:433-461`, `subject_of`)
**Issue:** `install_dll` accepts the DLL when `signer_of(helper) == signer_of(dll)`, and `signer_of` returns only the leaf's CN (`CertGetNameStringW`, `CERT_NAME_ATTR_TYPE`, OID 2.5.4.3) for any chain the OS trusts (no pinned root, thumbprint or public key). The result is a DLL that is registered as a SYSTEM-loaded credential provider (LogonUI). With a signed release the check therefore proves "same display name", not "same publisher key": any other trusted certificate whose CN reads the same (CAs do not guarantee a CN is unique across organisations, and a certificate issued to an organisation that signs many unrelated projects, such as a code signing foundation, carries one CN for all of them) lets a validly signed DLL of another vendor pass, provided it exports a COM server of the right machine type and is placed beside the helper in the per-user folder before the user accepts the UAC prompt. The same compare weakness is in the Ed25519-independent update path only as defence in depth (`authenticode_publisher` is not the anchor there), so the lock screen check is the one place a name match gates code that runs as SYSTEM.
**Fix:** Compare something that identifies the key, not the display name: return the leaf certificate's SHA-256 thumbprint or its SubjectPublicKeyInfo hash from `subject_of` (`CertGetCertificateContextProperty(CERT_HASH_PROP_ID)` or `CERT_CONTEXT.pCertInfo->SubjectPublicKeyInfo`) and require `ours.key == theirs.key` as well as `ours.name == theirs.name`; keep "both untrusted" for development builds as D-069 says.

### WR-15: `scrub_home` does not remove a profile path that appears Debug-escaped in a panic message

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id WR-01)

**File:** `crates/sucrose-core/src/crash_report.rs:247-259` (callers: `apps/sucrose/src/crash.rs:256-261`, `apps/sucrose-portal/src/crash.rs:519`; found while tracing the report builder)
**Issue:** The function replaces `C:\Users\<name>`, `C:/Users/<name>` and the raw home text. A panic message produced with `{:?}` of a path or string (an `unwrap()` on an error type that carries a `PathBuf`/`String`, `expect(&format!("{path:?}"))`, a custom error with a derived Debug) writes every backslash twice: `C:\\Users\\<name>\\...`. That text does not contain the needle `C:\Users\<name>` (the character after the first `C:\` is another backslash), so the account name stays in `Message`/`StackTraceString` and is posted to the server although D-32 says nothing personal is sent. The unit test (crash_report.rs:655-662) only covers single-backslash and forward-slash spellings.
**Fix:** Also scrub the escaped spelling, e.g. add `home.replace('\\', "\\\\")` (and the JSON-escaped form) to the needle list in `scrub_home`, longest needle first, and add a test with `format!("{:?}", r"C:\Users\Someone\a.txt")`.

### WR-16: `is_plain_folder_name` drops a per-display assignment for any theme folder that contains `..` anywhere

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id WR-02)

**File:** `crates/sucrose-config/src/model.rs:1271-1277` (used at 1219; pinned by the test at 1353)
**Issue:** `!name.contains("..")` rejects names such as `Vol..2` or `a..b`. A single folder name without separators can only escape through the exact names `.` and `..`, so the substring test is stricter than needed. The service's own rule (`apps/sucrose/src/theme_ops.rs:635-642`, `is_library_folder`) accepts such a folder as a valid library theme. Result: a theme the library lists and plays is silently dropped from `Engine.DisplayAssignments` on the next settings load (one warning line, no user message), and the next settings write removes it from the file for good, so the monitor loses its wallpaper after a restart. Trigger needs a folder name with two consecutive dots (rare but legal, and legacy C# libraries have no such restriction).
**Fix:** Align the two rules: reject only `name == "."`, `name == ".."` (the separator, drive and control checks already cover the rest), or share one validator from `sucrose-core` between `model.rs` and `theme_ops.rs`. Update the `a..b` case of the test to expect it kept.

### WR-17: Create Theme (and Import) can enter a waiting state with no connection and never leave it

**Lane:** 8 (Portal dialogs; lane id WR-01)

**File:** `apps/sucrose-portal/src/dialogs/create.rs:836-848` (same pattern: `apps/sucrose-portal/src/dialogs/import.rs:299-310`)
**Issue:** submit() sets `self.creating = Some(..)` and then calls `link.send(CreateTheme)`; neither checks that the service is connected. CreateDialog has no `connected` field, and `on_disconnected` (create.rs:1118) only resets a create that is already running at the moment the link drops. Trigger: Create Theme dialog open at a form step, the link drops (service restart or crash), the person presses Create Theme. The writer thread drops the request ("the service is not connected, request dropped", ipc.rs:246), `creating` stays set, Close is disabled (create.rs:2044), Escape and a click outside are blocked by `on_cancel(!creating)` (create.rs:1250) and the close mark is off. Stop Creating only sends a second dropped request and then disables itself (`stopping`). Nothing ever clears the state, also not after the link comes back, so the dialog is undismissable until the Portal restarts. open_import has the same shape: it queues a Batch (so `running()` is true and Close/Escape are blocked) and then sends, with no connection check; `on_disconnected` has already fired earlier and will not fire again.
**Fix:** give CreateDialog a `connected` flag fed by the same call that already reaches `create::on_disconnected` (add a `set_connected(bool, cx)` next to it, as edit::set_connected does), disable Create Theme while it is false, and refuse in submit(): `if !self.connected { return; }`. In open_import return early (or show the failure line) when the link is not connected, before add_batch.

### WR-18: Report Theme dialog stays locked forever when the link is down or drops mid-report

**Lane:** 8 (Portal dialogs; lane id WR-02)

**File:** `apps/sucrose-portal/src/dialogs/report.rs:250-262` (blocking at 114-117, 426-431, 486)
**Issue:** send() sets `phase = Checking` and sends; ReportForm has no connection state and app.rs on_link_event (app.rs:766-790) does not tell the report dialog about a disconnect. While `in_flight()` the Close button is disabled and `on_cancel` returns false, so a request that is dropped (link down when Send Report is pressed) or whose answer never comes (service restarts during the check or the upload) leaves Checking or Sending on screen with no way out. A reconnect does not help: the service has no report in flight to answer.
**Fix:** add `ReportForm::set_connected(bool, cx)` called from on_link_event. On disconnect while `phase.in_flight()` set `Phase::Offline` (an existing state with its own line and the form editable again); in send() return when not connected.

### WR-19: Install dialog has no way out once the service goes away during Verifying, Installing or Rechecking

**Lane:** 8 (Portal dialogs; lane id WR-03)

**File:** `apps/sucrose-portal/src/dialogs/install.rs:146-148, 190-242` (reports routed at app.rs:970)
**Issue:** dialog_state(Verifying | Installing | Rechecking) has no buttons and `escape_closes: false`, and the builder also turns off the keyboard, the overlay click and the close mark (install.rs:233-235). The only inputs that move the stage are PortalEvent::InstallProgress reports, and the file has no disconnect handler. If the service stops or the link drops in one of those three stages (the installer runs elevated and can take a while), the modal stays on screen for good, also after a reconnect (the service restarts with no install to report). Downloading is safe (Stop Download is local).
**Fix:** route a link-down event to install (like import::on_disconnected): set `Stage::Failed(InstallFailureView::Installer)` (or a dedicated "connection lost" failure) when the stage is Verifying, Installing or Rechecking, which restores Close and Try Again. Same idea for the Update window modal (see IN-46).

### WR-20: Display Preferences placement radios can stick on "Applying" with the wrong mode

**Lane:** 8 (Portal dialogs; lane id WR-04)

**File:** `apps/sucrose-portal/src/dialogs/display.rs:650-659` (state at 163-203)
**Issue:** choose_mode() sets `ModeState::pending` and sends the request without checking the link. While the service is away the request is dropped (ipc.rs:246). `pending` is cleared only by set_stored(same mode) or rejected(), and the dialog gets no disconnect or reconnect hook. Trigger: Display Preferences open (runtime held from an earlier report), link drops, person clicks Span or Duplicate. The radios then show the requested mode and the Applying spinner indefinitely; after the reconnect the Welcome calls set_stored(PerDisplay), which does not match `pending`, so the wrong mode and the spinner stay until the dialog is reopened. (The Cycling dialog guards the same case with `state() == Enabled` before every send, cycling.rs:358.) Tile, row and Remove clicks are also silently dropped without any feedback while disconnected.
**Fix:** give DisplayPreferences a `connected` flag fed from on_link_event, disable the radio group and the buttons while it is false, and in set_connected(false) clear `self.mode.pending` (add `ModeState::clear_pending()`). In choose_mode return early when not connected.

### WR-21: Enter on the focused "Restart now" button closes the prompt without restarting

**Lane:** 8 (Portal dialogs; lane id WR-05)

**File:** `apps/sucrose-portal/src/dialogs/restart.rs:124-165`
**Issue:** open_restart_prompt focuses Restart now on open (UI-SPEC E12: "Restart now (primary, focused on open)") but sets no `on_ok`. docs/GPUI.md (dialog entry) records that a dialog's Enter is its own Confirm action, that the default on_ok only closes the dialog, and that Enter on a focused footer button therefore closes the dialog without that button's click (seen on the Priority confirmation, which is why priority.rs, consent.rs and report.rs override on_ok). Consequence here: a keyboard user who presses Enter on the primary, focused button gets "Later" semantics: the dialog closes, no RestartWallpapers is sent and the saved change waits for the next start, with no message. restart.rs has no Enter test.
**Fix:** as in priority.rs: `.on_ok(move |_, window, cx| { let focused = restart_focus.is_focused(window); window.close_dialog(cx); if focused { link.send(RestartWallpapers{..}); } false })` (clone the handle and link for the closure), and add a view test that Tab/Enter on Restart now sends the request.

### WR-22: Create Theme shows the "library folder not writable" error when the link drops

**Lane:** 8 (Portal dialogs; lane id WR-06)

**File:** `apps/sucrose-portal/src/dialogs/create.rs:1118-1124` (text at 374)
**Issue:** on_disconnected stores `CreateFailure::Library` as the failure of a create that lost its link. reason() maps Library to `Portal.ThemeImport.LocationError`, whose English text is "Sucrose couldn't write to your library folder. Check the folder in Settings and try again." The cause was the lost service connection, so the person is sent to check a library folder that is fine. Tests pin the reuse (create.rs:3126 area), so it is deliberate, but the text is wrong for the cause.
**Fix:** add a dedicated failure line key (for example `Portal.ThemeCreate.Disconnected`, "The connection to Sucrose was lost. Try again.") and show it for this case through a Create-local enum or a separate `lost: bool`; keep `CreateFailure` for what the service reports. A new key needs the 25 language files.

### WR-23: Arguments editor stays disabled for good when the service link drops while Save is in flight

**Lane:** 9 (Portal settings pages; lane id WR-01)

**File:** `apps/sucrose-portal/src/settings/arguments.rs:260-263, 283-288, 463, 676-682`
**Issue:** Save sets `self.saving = true` and sends the change. `saving` is cleared only by `on_saved` (line 437) and
`on_rejected` (line 453). `set_connected(false)` only flips `connected` and never clears `saving`, and neither
`on_arguments` (the answer to the `request()` the Wallpaper page sends on every Welcome) nor `load` resets it. Trigger: the
user presses Save Arguments, the service exits or restarts before it answers (the answer is lost with the link). After the
Portal reconnects, `enabled()` (`connected && loaded && !saving`) stays false: both name/value boxes, Add, Reset, Remove and
Save are disabled until the Portal is closed. The draft the user typed is also stuck. The General page handles the identical
situation explicitly for its Startup request (`set_connected`, general.rs:556-565: "The answer of a request that was in flight
is lost with the connection"), and the System page clears `running` on disconnect (system.rs:411-412), so this editor is the
inconsistent one.
**Fix:**
```rust
pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
    if self.connected != connected {
        self.connected = connected;
        if !connected {
            // The answer of a Save in flight is lost with the link; the draft stays and can be saved again.
            self.saving = false;
        }
        cx.notify();
    }
}
```
Add a test next to the existing editor tests: Save, disconnect, reconnect, assert the boxes are enabled again.

### WR-24: One oversized or unencodable request silently kills the Portal's write half until the service connection breaks

**Lane:** 10 (Portal root modules and build; lane id WR-01)

**File:** `apps/sucrose-portal/src/ipc.rs:236-252`
**Issue:** `write_requests` treats every `connection.send` error as a broken connection and sets `*guard = None`. `write_frame` (`crates/sucrose-ipc/src/frame.rs:16-22`) returns `FrameTooLarge` (payload above 64 KiB) and `Encode` before a single byte is written, so the pipe is healthy. The reader thread keeps running and the UI keeps showing "Connected", but every later request hits the `None` branch ("the service is not connected, request dropped"). Nothing restores the slot until the reader fails. Trigger: a request that goes past the frame cap, for example a `ChangeProperty` whose control JSON is near the 60 KiB `MAX_PROPERTY_CONTROL` plus its folder and key, or a long `Searched` or path string. After it, Use, settings and every other write are lost with no toast.
**Fix:** Only drop the writer on an I/O failure; log and skip the one request otherwise.
```rust
if let Err(error) = connection.send(&request) {
    tracing::warn!(%error, request = request.kind(), "cannot send a request to the service");
    if matches!(error, sucrose_ipc::IpcError::Io(_) | sucrose_ipc::IpcError::Closed) {
        *guard = None;
    }
}
```

### WR-25: The Ctrl+F / Escape keystroke observer is not limited to the main Portal window

**Lane:** 10 (Portal root modules and build; lane id WR-02)

**File:** `apps/sucrose-portal/src/app.rs:302-314`
**Issue:** `Context::observe_keystrokes` (gpui-pre `app/context.rs:486`) fires for keystrokes in any window of the app and passes the window that received the key. The callback uses that window and the main window's state. Pressing Escape in the properties editor window, the consent window or the Update window leaves the main window's settings page (`set_mode(this.mode.back())`; `field_focused` and `has_active_dialog` are asked of the wrong window, so they report false). Ctrl+F in the editor calls `header.focus_search(window, cx)` with the editor's `Window` for a focus handle of the main window's input.
**Fix:** Remember the main window's handle in `new` and return early when the keystroke is for another window.
```rust
let main = window.window_handle();
let keys = cx.observe_keystrokes(move |this, event, window, cx| {
    if window.window_handle() != main { return; }
    // ...
});
```

### WR-26: Escape that closes a dialog on a settings page also leaves the settings

**Lane:** 10 (Portal root modules and build; lane id WR-03)

**File:** `apps/sucrose-portal/src/app.rs:307-313`
**Issue:** The comment says Escape leaves the settings "unless a field or a dialog has the keyboard", but keystroke observers run after the action that handled the key (gpui-pre `app.rs:2964`, "after a keystroke is resolved ... including the action that handled it"). gpui-component's `Cancel` handler marks the dialog `closing = true` synchronously (`root.rs:556`), and `has_active_dialog` ignores closing dialogs (`window_ext.rs:201-206`). So when the user presses Escape to dismiss a dialog or a restart prompt while a settings tab is shown, the dialog closes and the same key sends the window back to the library. The Escape tests (app.rs:1912, 3298) do not cover a dialog open in settings.
**Fix:** Decide before the action runs: record "a dialog was open" in an `on_key_down`/capture-phase listener or a `gpui::Action` binding on the root, or compare `has_active_dialog` captured at key-down with its value at key-up. A binding of Escape to a `LeaveSettings` action in the page's key context, which dialogs and fields shadow, avoids the order problem.

### WR-27: The background image is decoded for the window size at the time it is set and never again

**Lane:** 10 (Portal root modules and build; lane id WR-04)

**File:** `apps/sucrose-portal/src/background.rs:321-337` (and `decode_size`, 83-93)
**Issue:** `start_decode` uses `window.viewport_size()` at the call. The window opens at 900 x 600 and is resizable and maximizable. A `UniformToFill` or `Fill` image is decoded to about that size, then drawn by `fit` at the larger size after the user maximizes the window, so it is upscaled and soft. `set()` treats the same path as unchanged (`loaded.is_some()`), so nothing re-decodes on resize or when the Welcome arrives for another window size.
**Fix:** Track the size the image was decoded for. In `render` (or on a window-bounds observer, debounced) start a decode again when the viewport grows beyond about 1.25 times the decoded cover size, as long as the source is not already at its original size.

### WR-28: Stretch "None" does not show the image at its native size

**Lane:** 10 (Portal root modules and build; lane id WR-05)

**File:** `apps/sucrose-portal/src/background.rs:83-93, 110-133`
**Issue:** `decode_size` always shrinks an image that is larger than the window to the size that just covers it, whatever the stretch. For `Stretch::None`, `fit` then draws that already-shrunk bitmap at scale 1.0, so a 4000 x 3000 photo shows as a window-sized picture instead of the centered, cropped 1:1 view the legacy Portal (WPF `Stretch.None`) and `engines.md` section 3 describe. `docs/FEATURES.md` row "Window backdrop ... background image with stretch and opacity" records no such change. `set_stretch` also cannot fix it later because the pixels are already gone.
**Fix:** For `Stretch::None` decode at native size (bounded by `MAX_LONG_EDGE` and the existing pixel caps) or crop the centre window-sized region at decode time, and re-decode in `set_stretch` when the change crosses the None boundary. If the behaviour change is intended, record it in `docs/FEATURES.md`.

### WR-29: StoreView::set_connected has no transition guard and re-sends StoreRefresh on every link event while the first index loads

**Lane:** 11 (Portal library, store and app/editor; lane id WR-01)

**File:** `apps/sucrose-portal/src/store/mod.rs:439-443` (caller `apps/sucrose-portal/src/app.rs:775`, found while tracing this lane's code)
**Issue:** `App::on_link_event` calls `self.store.update(.., store.set_connected(connected, cx))` for every `LinkEvent`, including each `LinkEvent::Event(_)`, not only on a connect or disconnect. `LibraryView::set_connected` guards against this with `if self.connected == connected { return; }` (library/mod.rs:559), but `StoreView::set_connected` stores nothing and has no such guard. While the store page is shown, connected and in `Phase::Loading` (first open, slow or offline host), every event the service broadcasts (runtime changes, memory reports, anything) sends another `PortalRequest::StoreRefresh`. The service counts each one (`refresh_waiting += 1` in apps/sucrose/src/store_ops.rs:294), so a slow first load turns into a stream of redundant refresh requests and answers, each answer re-parsing the index file (`parse` bumps `generation`, so earlier parses are discarded and the work repeats).
**Fix:** Remember the last state and act only on the transition, like the library page:
```rust
pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
    if self.connected == connected {
        return;
    }
    self.connected = connected;
    if connected && self.shown && matches!(self.phase, Phase::Loading) {
        self.refresh();
    }
    // plus the reset described in WR-30 when !connected
}
```

### WR-30: Store installs and card details in flight are not reset when the connection to the service drops

**Lane:** 11 (Portal library, store and app/editor; lane id WR-02)

**File:** `apps/sucrose-portal/src/store/mod.rs:439-443`, `992-1000`, `1046-1056`
**Issue:** When the link is lost the app resets every other in-flight request (import and create dialogs stop waiting in app.rs:765-770, the library clears `exporting`, `pending_use` and `maintain_sent` in library/mod.rs:563-574), but the store page keeps its state:
- An install that was `Running` stays in `self.installs` for good. The only things that remove an entry are the 3 s timer started by `end_install`, which runs only after a Done, Started or Failed event, and those events were lost with the connection. `install_card` then returns at the "already installing" check for that card, so the card shows a frozen ring and ignores clicks until the Portal is restarted. A late `Downloading` event after the 3 s timer removed an entry also re-creates a `Running` entry with no end (the `or_insert_with` at line 1047).
- Cards in `CardState::Waiting` (their `StoreCards` request was lost) are never asked again after a reconnect: `set_connected` re-asks only when the phase is `Loading`, and the page is `Ready`. They show the skeleton until the user changes page or category.
Trigger: the service restarts or crashes (or the user stops it from the tray) while the store page is open and a theme is installing or the page's cards are loading.
**Fix:** On `!connected`, end every running install as Failed (or drop it) and cancel its timer; on reconnect while `shown` and `Ready`, call `ask_cards()` and `refresh()` again:
```rust
if !connected {
    self.installs.retain(|_, entry| !matches!(entry.control, InstallControl::Running { .. }));
} else if self.shown {
    self.refresh();
    self.ask_cards();
}
```

### WR-31: A thumbnail that failed to decode once stays failed for the whole session, also after Try Again or a rescan

**Lane:** 11 (Portal library, store and app/editor; lane id WR-03)

**File:** `apps/sucrose-portal/src/library/mod.rs:312`, `1084`, `1368`
**Issue:** `on_decoded` inserts the key of a failed decode into `self.failed`; `request_in_view` never queues a key found there. `show_scanned` clears `preview_failed` (line 1084) but not `failed`, so neither a reload (Try Again, library move, import, delete, store install) nor a new scan gives the thumbnail a second chance. The key is `(path, modified, bucket)`, so it is retried only when the file's mtime changes. A transient read error (an antivirus or backup lock on a freshly written file, a share that was briefly away) leaves the card on the ImageOff mark with an unchanged mtime until the Portal is restarted. The store page already does the right thing (`self.failed.clear()` in `reset_page`, store/mod.rs:694). The set also only grows: failed keys of themes that are gone are never removed.
**Fix:** Clear `failed` where `preview_failed` is cleared, so a rescan retries:
```rust
// show_scanned
self.preview_failed.clear();
self.failed.clear();
```

### WR-32: `--trial-update` package build never builds the lock screen DLL it then requires

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id WR-01)

**File:** `xtask/src/package.rs:337-351` (trial_companion_args), `:408-410`, `:432-435`
**Issue:** Since 05-113 every package carries `sucrose_lockscreen.dll` (`OWN_LIBRARIES`). `build_binaries` copies it from
`<target>/<triple>/release` for both paths, but only the normal path builds it (`release_build_args` lists `-p sucrose-lockscreen`).
The trial path builds `trial_companion_args` (`sucrose-portal` and `sucrose-elevate` only) and `trial_build_args` (`sucrose` only).
Trigger: `cargo xtask sandbox --trial round-e --packages <dir>` (it calls `build_trial_package` for 26.11.22.1 and 26.11.22.2) on a tree
without a release DLL fails at `cannot copy ...sucrose_lockscreen.dll`. With an older release DLL present, it is a stale one built under a
different `SUCROSE_BUILD_VERSION` (the build script reads it), so `check_program` then refuses it ("ProductVersion ... but the package is
26.11.22.2"). A stale DLL whose version happens to equal the trial version would be packaged without being rebuilt. The Round E trial can
therefore not be regenerated. No test covers it (`a_trial_package_goes_to_its_own_folder_unless_told_otherwise` only checks the companions have no
`--features`).
**Fix:** add `-p sucrose-lockscreen` to `trial_companion_args` and assert it in the test:
```rust
.chain(["-p", "sucrose-portal", "-p", "sucrose-elevate", "-p", "sucrose-lockscreen"])
```

### WR-33: `synth-library --force` deletes `Library`, `Setting` and `pool` of any folder it is pointed at

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id WR-02)

**File:** `xtask/src/synth_library.rs:1003-1012`, `:1049-1054` (`remove_dir` at `:533`)
**Issue:** The refusal text says "use --force to write into it anyway", but `--force` does more than write: after the marker is written the
run calls `remove_dir_all` on `<out>/Library`, `<out>/Setting` and `<out>/<POOL>` whether or not the folder is synthetic output. The guard
(`guarded_folders`) covers only the real Sucrose data folder and `SUCROSE_DATA_DIR`. Trigger: `--out` aimed at any non-empty folder that already
has a `Library` or `Setting` subfolder (a Unity or other project folder, an old data folder copy, a parent of the data folder that is not
guarded because it merely contains a child) together with `--force`. Consequence: recursive deletion of user files with no listing and no prompt.
**Fix:** when the folder is not marked synthetic, never remove an existing `Library`/`Setting`/pool; refuse (or write only into names that do not
exist), and say in the message that --force replaces those three folders:
```rust
if !marked {
    for dir in [&library_dir, &setting_dir, &pool_dir] {
        if dir.exists() { return Err(format!("{} exists and is not synthetic output; --force does not delete it", dir.display())); }
    }
}
```

### WR-34: D-054 import allow-list is proven on debug builds only; the shipped helper and lock screen DLL are never checked

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id WR-03)

**File:** `.github/workflows/rust.yml:237-250`, `xtask/src/main.rs:100-134`, `xtask/src/package.rs:1049-1073`
**Issue:** D-054 (Accepted) says the elevated helper's import table may hold only KnownDLLs, ntdll and API sets, and the lock screen DLL that
LogonUI loads as SYSTEM may import no VC++ runtime. Both checks run on `target/debug/...` (`cargo build -p sucrose-elevate`, no `--release`) in
rust.yml and in `cargo xtask ci`. The artifacts that ship are the release builds (`lto = "thin"`, `strip = true`), and `verify-package`
checks the Visual C++ rule only for the installer and `sucrose-setup.exe`; it never reads the import table of `sucrose-elevate.exe` or
`sucrose_lockscreen.dll` from the payload. A dependency or `cfg(not(debug_assertions))` code that adds an import in release only (or a build.rs flag that
differs by profile) reaches users, and the elevated process is the one D-054 exists to protect.
**Fix:** run the same two checks inside `verify_with` on the extracted `sucrose-elevate.exe` (allow-list, Windows) and `sucrose_lockscreen.dll`
(`check_no_vc_runtime`, every OS), so `cargo xtask verify-package` in release.yml (the `archives` job) proves the shipped bytes.

## Info

### IN-01: setup_close_reply ignores its `quitting` argument

**Lane:** 1 (apps/sucrose service core; lane id IN-01)

**File:** `apps/sucrose/src/service.rs:6128-6136`
**Issue:** The match is on `(quitting, library_moving)` but both arms use `_` for the first element, so `quitting` has no effect and the doc comment ("also when the service is already quitting") is carried by the wildcard. The parameter is dead and misleading for a reader who expects a different answer while quitting (see also the Quit path below).
**Fix:** Drop the parameter (`fn setup_close_reply(library_moving: bool)`) or give the quitting case its own arm. Related and unverified: when the service is already quitting through `LoopEvent::Quit` (not Close Applications) the setup is told `Closing`, but that path (lines 5010-5035) never sends `PortalEvent::Close`, so the Portal is not closed by it.
**Category:** necessity (dead parameter, provable from the two arms).

### IN-02: A late file-copy result reopens a document the editor already closed

**Lane:** 1 (apps/sucrose service core; lane id IN-02)

**File:** `apps/sucrose/src/service.rs:4568-4585`, `5655-5669`; `apps/sucrose/src/service/properties.rs:570-575`
**Issue:** `Event::PropertyFile` goes to `files_changed`, which always calls `open_properties` (`props.refresh`). If the Portal sent `CloseProperties` / `EditorClosed` (or disconnected) while the worker was still copying a large file, `refresh` opens the document again in the host and the service sends the Portal an unsolicited `Properties` view and blob chunks. The host then keeps that document open until the next `EditorClosed` or the service exit, and the event is also acted on while `quitting`. No data is lost (the chosen file value is saved), so this is minor.
**Fix:** In `finish_file_add`, when `props.file_value(folder, key)` is `None` (the document is not open), send only the `PropertyFileResult` and skip `file_chosen` / `open_properties`; also skip when `quitting`.

### IN-03: FileTarget::directory creates directories before the containment check

**Lane:** 1 (apps/sucrose service core; lane id IN-03)

**File:** `apps/sucrose/src/service/properties.rs:210-216`
**Issue:** `create_dir_all(theme_dir.join(folder))` runs before `canonicalize` and `starts_with(root)`. `file_target` already rejects `..`, roots and prefixes, so a plain traversal cannot reach here, but a link inside the theme folder (a symlink or junction a theme archive carried) that points outside lets `create_dir_all` create the missing tail of the path outside the theme before the check refuses it. `delete_file` also reaches this side effect on a folder that does not exist yet.
**Fix:** Canonicalize the deepest existing ancestor of `wanted` first and check it is inside `root`; only then create the rest.

### IN-04: add_file's temporary copy lives in the listed folder under the user's own filter

**Lane:** 1 (apps/sucrose service core; lane id IN-04)

**File:** `apps/sucrose/src/service/properties.rs:258-263`, `384-393`
**Issue:** The copy goes to `<name>.<pid>-<n>.sucrose-copy` inside the control's folder. With a filter of `*` (accepted by `accepts`), a temporary left by a crash or a kill during the copy is listed by `filedropdown_files` as a selectable file for good, and the same happens briefly while the copy runs.
**Fix:** Write the temporary into the working-copy folder (`<data_dir>/Properties`) or give it a name the listing skips, and remove stale `*.sucrose-copy` files in `directory()`.

### IN-05: Truncating cast next to a checked conversion

**Lane:** 1 (apps/sucrose service core; lane id IN-05)

**File:** `apps/sucrose/src/service.rs:7216`
**Issue:** `paused.as_millis() as u64` truncates, while line 7213 converts the same value with `u64::try_from(...).unwrap_or(u64::MAX)`. The log field can only disagree for a pause of more than 584 million years, so there is no user effect; it is an inconsistency only.
**Fix:** Compute the millisecond count once with `try_from` and use it for both.

### IN-06: The IPC accept loop spawns one unbounded reader thread per connection with no read timeout

**Lane:** 1 (apps/sucrose service core; lane id IN-06)

**File:** `apps/sucrose/src/service.rs:5916-5942`, `5972-5985`
**Issue:** `accept_loop` starts an `ipc-reader` thread for every accepted connection, and `read_connection` then blocks in `connection.recv()` for the first message with no deadline (crates/sucrose-ipc has no timeout or read-deadline code). A same-user process that opens connections and sends nothing holds one thread each for ever. The trust boundary is the per-user pipe, so this is not a privilege problem; it is a robustness gap for a buggy peer (for example a renderer that crashed between connect and Hello).
**Fix:** Cap the number of unauthenticated readers (a counter released when the first message arrives) and give the first `recv` a deadline (a few seconds) after which the connection is dropped.

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-07: A cycling exclusion that the service accepts can be too long for the view, so the Portal cannot show or undo it

**Lane:** 2 (apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations; lane id IN-01)

**File:** `apps/sucrose/src/settings_host.rs:210-220` and `:730-737`
**Issue:** `check_cycling_folder` accepts a folder name up to `MAX_PATH_TEXT` (4096 bytes), but `view_of` only sends names of at most
`MAX_CYCLING_FOLDER` (100 bytes) and at most `MAX_CYCLING_EXCLUSION` (200) entries, and `write` has no cap on the list. A theme folder
whose name is 101 bytes or longer (non-ASCII names count several bytes a character) can be excluded; the Portal then shows it as not
excluded, a second "exclude" is a silent no-op (`unchanged`, `:242`), and only Reset List removes it.
**Fix:** Use the same limit on both sides: reject (or never add) a name longer than `MAX_CYCLING_FOLDER` and refuse an add beyond
`MAX_CYCLING_EXCLUSION` entries, keeping the lenient path only for removal.

### IN-08: The update's "resume" log and the doc's "downloads the package resumably" can never apply

**Lane:** 2 (apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations; lane id IN-02)

**File:** `apps/sucrose/src/update.rs:808-810`, `:717-727`, module doc line 7
**Category:** necessity
**Issue:** `download` calls `prepare_folder`, which deletes the whole bundle folder and creates a new folder named by the clock and the
process id. `fetch_and_verify` then looks for `<installer>.part` in that brand-new folder and logs "update download resumed" when it
is there. It cannot be: the folder was created a moment before. So no download ever resumes across checks (an interrupted or
stopped download starts again from zero), and the `metadata` call and its log line are unreachable. Evidence: `prepare_folder` is the
only producer of `folder` and always starts from an empty directory.
**Fix:** Delete the lines 808-810 (the resume inside one call is done by `download_resumable` itself), and either drop the word
"resumably" from the module doc or keep the partial file by not clearing the folder while a `.part` file of the same release exists.

### IN-09: A panic in a store card fetch or report, or in the update thread, leaves flags set for the rest of the run

**Lane:** 2 (apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations; lane id IN-03)

**File:** `apps/sucrose/src/store_ops.rs:785-811` (`in_flight`), `:768-773` (`reporting`); `apps/sucrose/src/update.rs:546-575`
**Issue:** The store worker has `PanicMark` for the thread and `InstallMark` for installs, so panics are meant to be survivable, but the
cards job removes its cards from `in_flight` only after `fetch_batch` returns (the scoped threads catch panics, the `index` load does not),
and the report job clears `reporting` only after `run_report` returns. After a panic in either, `in_flight` keeps the cards (they are never
queued again and `busy()` stays true, so Clear Store Cache answers Busy until restart) or `reporting` stays true (every later report is
refused). `run_check` of the update has no `catch_unwind`: a panic drops the run guard but never reaches `module_off` or the final
`UpdateState`, so the Portal stays on "Checking", and after a panic in the download `Update.State` stays true until the next start.
Needs a bug elsewhere to trigger, hence info.
**Fix:** Clear the flags with a drop guard (as `InstallMark` does) and wrap the update thread body in `catch_unwind`, reporting
`Failed` and calling `module_off` on a panic.

### IN-10: `Update.Time` is not clipped in the settings view

**Lane:** 2 (apps/sucrose theme, store, OS wallpaper, update, settings host and startup operations; lane id IN-04)

**File:** `apps/sucrose/src/settings_host.rs:741`
**Issue:** Every other free-text field of `view_of` goes through `clip` (or is validated), but `update_time` is cloned as stored. The
service writes it, but the file is hand-editable and migrated from a legacy file; a very long value makes the whole `PortalSettings`
event exceed the frame limit, and the Portal gets no settings at all.
**Fix:** `update_time: clip(&settings.update.time),`

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-11: Live capability is never probed, and an inert or unloadable DLL gives the Portal no signal (lead a)

**Lane:** 3 (lock screen; lane id IN-01)

**File:** `crates/sucrose-platform/src/os_windows/lock_screen.rs:862` (other lane), `crates/sucrose-core/src/lock_screen.rs:499-515`, `apps/sucrose/src/lock_screen.rs:414-424`
**Issue:** `lock_screen_live` is `!is_wow64_process()`. `live_support` then reports `Supported` on a verified build (26100) with no status at all, and `NotChecked` elsewhere. If the DLL cannot be loaded or goes inert before it can write (missing import such as `mfplat.dll`, a folder that fails the trust check, a final path that differs from the loaded path, for example a relocated Program Files behind a junction, `trust.rs:311`), nothing is written, the log is refused too, and the Portal keeps saying Supported or Checking. The lead's N-edition case does not stand as a lock-screen-only defect: imports of `mfplat.dll`, `mfreadwrite.dll` and `d3d11.dll` are normal imports in the DLL (`build.rs` has no `/DELAYLOAD`), but D-054's text records that `sucrose.exe` imports `mfplat.dll` and `d3d11.dll` as normal imports as well, so a machine without the Media Feature Pack cannot start the service that would run the Apply. The GIF path is lost with the DLL on such a machine only in theory.
**Fix:** Decide the N-edition position once for the whole app (docs, other lane). For the DLL alone, delay-load the Media Foundation and D3D11 imports (`/DELAYLOAD:mfplat.dll`, `mfreadwrite.dll`, `d3d11.dll` with `delayimp.lib`) and probe them in `video_loop` so a GIF lock still works; and let `lock-apply` read the DLL's `Status.json` back after the first lock (it already offers StillImageOnly for the not-found case) with a "DLL never ran" state after N locks.

### IN-12: Every helper failure is "Failed. Nothing was changed. Try again", also exit 7 on a DLL that LogonUI holds (lead b)

**Lane:** 3 (lock screen; lane id IN-02)

**File:** `apps/sucrose/src/lock_screen.rs:763-772`, `crates/sucrose-platform/src/lock_screen.rs:308-331, 390-423`
**Issue:** `outcome_of` maps every `ElevateError` except `UacRefused` to `LockApplyOutcome::Failed`, only logging the error. `install_dll` ends with `EXIT_FILES` (7) when `rename_over` cannot replace a DLL that a running LogonUI has mapped; the old DLL stays and the Portal shows the text "The lock screen could not be changed. Nothing was changed. Try again." Trying again keeps failing until LogonUI exits (lock and unlock, or sign out), and the text gives no hint. The "Nothing was changed" claim is also wrong for the later EXIT_FILES paths of `apply_with` (medium renamed in place, then a config or guard write fails), which leave a new medium beside the old config.
**Fix:** Add an outcome (or a Portal note) for "files in use" (`EXIT_FILES`) with the text "Lock the PC once or sign out, then try again", and write the config before the medium rename or word the failure without "nothing was changed".

### IN-13: The service log line names the dialog's theme, not the theme the Sync rule resolved (lead c)

**Lane:** 3 (lock screen; lane id IN-03)

**File:** `apps/sucrose/src/lock_screen.rs:547, 564, 599-602, 696-698`
**Issue:** The lines `lock screen apply theme=... plan=...` that 05-122 cuts its measurements by print `choice.theme`. With Sync on, the medium played (and the `theme` in the config and header) is the desktop's theme (`resolve_medium`), so the log names a different theme than the one applied. Confirmed; log only, no behavior effect.
**Fix:** Log the resolved `theme` (already in a local at `:579-592`) and, when it differs, the dialog's theme as `dialog=...`. In `run_picture` log `key`.

### IN-14: The hook's unhook result is logged as a raw Debug error and the first unhook result is dropped (lead d)

**Lane:** 3 (lock screen; lane id IN-04)

**File:** `crates/sucrose-lockscreen/src/hook.rs:1028-1034`
**Issue:** `UnhookWindowsHookEx` returning FALSE with last error 0 becomes `Err(Error { code: HRESULT(0x00000000), message: "<localized text>" })`, and the line `hook: worker finished, unhook=Err(...)` is written. It is handled safely: `STOP` is already set, so a hook procedure that stays installed only reaches `ui_tick` with `STOP` true and sets `UI_DONE` (the DLL never unloads, `DllCanUnloadNow` is `S_FALSE`), and `finish()` leaked the UI state. Probably the thread's hooks were already removed with its window at the unlock. But the line is misleading: Debug text of a `windows` error with the machine's language, an "error" that is not an error, and the result of the CALLWNDPROC unhook (`:1030`) is discarded. Also, together with WR-05, a surviving hook keeps accepting ticks.
**Fix:** Log both results as `unhook msg=ok|already gone (0x...)`, treat `code == 0` as "already removed", and keep the line out of the error vocabulary. WR-05's `UI_DONE` check makes a surviving hook inert.

### IN-15: Starting the sound blocks the frame thread for up to 10 s before the first frame is posted

**Lane:** 3 (lock screen; lane id IN-05)

**File:** `crates/sucrose-lockscreen/src/hook.rs:892-900`, `crates/sucrose-lockscreen/src/audio.rs:119, 488`
**Issue:** `video_loop` evaluates `start_audio(start)` while building `Extras`, before `pump`; `AudioPlayer::start` waits up to `START_WAIT` (10 s) for the render device. On a sign-in or lock screen early in boot the audio service or default endpoint can be slow, and the whole video (including its already primed first sample) is held back for that long; the session's `FIRST_FRAME_MS` of 30 s still runs. Only for videos with Mute off.
**Fix:** Start the audio on its own thread without waiting for the ready message (`AudioPlayer::start` returns at once, the result is logged when it arrives), or call `pump` first and start the player from inside it.

### IN-16: `library_is_safe` compares paths textually, so a different letter case or a link defeats the "library must not hold the data folder" guard

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-01)

**File:** `apps/sucrose/src/clean.rs:130-135`
**Issue:** `data.starts_with(library)` is component-wise and case-sensitive on Windows, and neither side is canonicalized (`library_ops::check_with` does canonicalize for the same kind of question). If the stored library location is spelled differently from the data folder path (case, 8.3 name, a junction), the guard passes for a library that holds the data folder, and Clear Library then moves every sub-folder of that parent (including the data folder itself) to the Recycle Bin. A folder-picker path normally has the OS's own case, so the trigger is rare.
**Fix:** Resolve both with `fs::canonicalize` (falling back to the path) before `starts_with`, as `library_ops::resolved` does.

### IN-17: A refused Stay Awake request is never retried although the comment says it is

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-02)

**File:** `apps/sucrose/src/keep_awake.rs:67-74, 113-127`
**Issue:** `change` documents "a request the OS refuses is logged and left as it was, so the next command tries again", but `KeepAwake::hold` records `self.asked = hold` before the thread knows the result and returns early for an unchanged wish. After one failed `SetThreadExecutionState` the service keeps calling `follow` with the same wish, `hold` sends nothing, and the system is not kept awake until the wish flips (a rule, a wallpaper close). The call fails rarely, so the trigger is rare.
**Fix:** Have the thread report failure (or let `hold` resend while the thread's `held` differs), for example keep `asked` unchanged when the send is the first for that value and let the thread re-arm on the next `follow`; or drop the retry sentence from the comment.

### IN-18: An interrupted restore leaves the old `Properties` folder where the next restore deletes it

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-03)

**File:** `apps/sucrose/src/backup.rs:343-361, 391-409`
**Issue:** `Swap::begin` renames live to `Properties.restore.old` and then the new folder into place, and `apply_restore` writes the settings only after that. If the process ends between the two renames, the person's customizations exist only as `Properties.restore.old` and `Properties` is missing; the next restore starts with `remove_dir_all(&old)` (line 344), and a restore whose zip has no `Properties` never looks at it. Ending between the swap and the settings write leaves new properties with old settings. Nothing repairs either state at start.
**Fix:** In `begin`, if `old` exists and `live` does not, rename `old` back instead of deleting it; log the repair.

### IN-19: A signature-checked installer is run from a user-writable cache path with no handle held between the check and the run

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-04)

**File:** `apps/sucrose/src/install.rs:253-265`
**Issue:** `verify` and `run` are two separate path-based steps on `<data>/Cache/Install/<pid>-<nanos>/`. A same-user process can swap the file between them and the elevation prompt then names the swapped file. Windows shows the real publisher in that prompt and a same-user process can already change Sucrose's own files for a per-user install, so this is hardening, not a boundary (judgment-based).
**Fix:** Keep an exclusive-write handle open (`share_mode(FILE_SHARE_READ)`) from the end of the download to the launch, or verify the file again right before `run`.

### IN-20: `admit_at` answers Register for a Portal it did not register

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-05)

**File:** `apps/sucrose/src/portal_link.rs:249-256`
**Issue:** When the Welcome cannot be queued the link is not stored, but `admission` is still `PortalAdmission::Register`, so the caller (service.rs:3248-3264) logs "portal registered", sets `last_runtime` and clears `portal_spawned` for a Portal the registry does not hold. Needs a writer thread that died before its first event, so it is theoretical.
**Fix:** Return `PortalAdmission::Refuse(...)` (or a new variant) in the else branch so the caller's state matches the registry.

### IN-21: The crash hook reads the device names inside the panic hook

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-06)

**File:** `apps/sucrose/src/crash.rs:176-183, 224`
**Issue:** `Environment::read()` calls `sucrose_platform::device_names()` and the OS UI language from inside the hook, for every panic including those the system, install and power-override workers catch with `catch_unwind`. A panic in that read is a panic inside the hook and aborts the process, which the module doc ("never panics") rules out; the cost (SMBIOS/registry reads) is also paid per caught panic. Reports are only written with consent, so exposure is small.
**Fix:** Read the device names once when the context is installed or followed (they do not change), and wrap the hook body's report path in `catch_unwind`.

### IN-22: The crash-test feature comment sits above `[build-dependencies]` instead of `[features]`

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-07)

**File:** `apps/sucrose/Cargo.toml:37-44`
**Issue:** The three comment lines describing `crash-test` are placed before `[build-dependencies]`; the feature is declared at line 44 under `[features]`. A reader looking at the feature finds the update-trial comment next to it instead.
**Fix:** Move lines 37-39 down to just above `crash-test = []`.

### IN-23: Stray backslash escapes in a doc comment, and an MSVC-only link argument emitted for every Windows target

**Lane:** 4 (apps/sucrose remaining service modules; lane id IN-08)

**File:** `apps/sucrose/src/theme_preview.rs:353`; `apps/sucrose/build.rs:25-31`
**Issue:** (a) The doc line "Writes the preview of the video \`source\` to \`out\`" carries backslash-escaped backticks, so rustdoc shows them literally. (b) `build.rs` guards the manifest on `CARGO_CFG_TARGET_ENV == "msvc"` and warns otherwise, but the `/DELAYLOAD:libcef.dll` and `delayimp` link args are emitted for any `windows` target with x86/x86_64/aarch64, so a `*-pc-windows-gnu` build fails at link time with an unknown option instead of the clear warning. Only MSVC is supported (CLAUDE.md), so (b) is a clarity issue.
**Fix:** (a) Use plain backticks. (b) Put the delay-load block under the same `msvc` check.

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-24: A downgrade is shown and installed as "Updates Sucrose from X to Y"

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-01)

**File:** `apps/sucrose-setup/src/ui/mod.rs:215-223` (and `apps/sucrose-setup/src/install.rs:403`, no version guard)
**Issue:** `first_page` maps every installed Rust version that differs from the package version to `StartKind::Older`, so a setup older than the installed app (an old download) shows "Updates Sucrose from 26.12.20 to 26.12.15" with the primary button "Update Sucrose". `run_install` and the silent path have no check either, so the older package overwrites the newer program files; the settings store keeps files of newer builds as they are, so the older app then runs against settings it may not write. `compare_versions` already returns the order. Not recorded in `docs/FEATURES.md`.
**Fix:** Add a `StartKind::Newer` (or refuse the older package in the window and in `-s`, except on `--update`) when `compare_versions(&version, &facts.version) == Ordering::Greater`, with its own text, and record the rule in FEATURES.md.

### IN-25: Stop Setup between the Closing stage and the swap leaves closed Sucrose processes closed

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-02)

**File:** `apps/sucrose-setup/src/ui/mod.rs:736-741`, `apps/sucrose-setup/src/install.rs:511-521`
**Issue:** The Stop gate is checked only when the stage callback runs. `Stage::Closing` is entered before `close_app` and `stop_classic`, and `ReplacingClassic`/`Finishing` (the first stages that commit the gate) are entered after them. A Stop pressed while Sucrose (and the classic C# processes) are being ended still succeeds (`gate.stop()` sees an open gate), the window quits, and the process ends with Sucrose closed. Only an `--update` run starts Sucrose again (`finish_update`); a normal window run exits with 0 and nothing running (the test `a_stop_after_closing_brings_sucrose_back` covers only the update case). Small window, user-visible effect.
**Fix:** Commit the gate at `Stage::Closing` too (Stop Setup is then offered up to the closing stage only), or restart the previous service in `after_window` for a non-update run that was stopped after `Closing` entered.

### IN-26: `continue_from_start` and `try_again` of the setup window have no state guard

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-03)

**File:** `apps/sucrose-setup/src/ui/mod.rs:883-890`, `apps/sucrose-setup/src/ui/mod.rs:930-933`
**Issue:** `continue_from_consent` and the uninstall dialog's `choose`/`try_again` check the current page first, but `continue_from_start` and `SetupWindow::try_again` start an install from any state. A second click or key event delivered before the page re-renders starts a second install thread; it ends with `AlreadyRunning` and replaces the Progress page by the "setup already running" error page while the first install goes on.
**Fix:** Start with `if !matches!(self.state, State::Start(_)) { return; }` (and `State::Error(_)` for `try_again`).

### IN-27: Delete Settings removes any absolute folder the data-folder resolver names; the guard test is weak

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-04)

**File:** `apps/sucrose-setup/src/uninstall.rs:197-216`, `apps/sucrose-setup/tests/uninstall.rs:466-478`
**Issue:** `data_folder` refuses relative paths, drive roots and the install root or its ancestors/descendants, but `sucrose_core::paths::data_dir()` honours `SUCROSE_DATA_DIR`, so with that variable set to a general folder (for example a documents folder) the setup's Delete Settings choice runs `remove_dir_all` on it. The folder is not required to look like a Sucrose data folder. The test `delete_settings_never_removes_a_folder_that_is_no_data_folder` asserts `Failed(_) || os.data.is_none()`; the `None` case would also pass if the guard did nothing, and the ancestor/descendant branches of the guard (`is_under` both ways) are not exercised.
**Fix:** For the real OS ignore `SUCROSE_DATA_DIR` in the uninstaller (use the profile folder the installer's data location names), or require that the folder holds a `Setting` subfolder before removing it; add test cases for the ancestor and descendant of the root.

### IN-28: "Newest" leftover is chosen by name order of an id that starts with the process id

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-05)

**File:** `apps/sucrose-setup/src/install.rs:886-894` (id at `:901-911`), `apps/sucrose-setup/src/migrate.rs:129-135`
**Issue:** `recover_leftovers` and `recover_classic` sort leftover `App.old-<id>` / `<name>.old-<id>` folders by path and pop the last as "the newest". The id is `<pid>-<time>-<counter>` with the pid in decimal first, so name order is not time order (pid 900 sorts after pid 12000). With several leftovers (two cut-off runs) the older previous install can be put back instead of the newest.
**Fix:** Put the time first (fixed-width hex) in the id, or pick by folder modification time.

### IN-29: A spawn failure of the install or removal thread leaves the uninstall dialog unclosable

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-06)

**File:** `apps/sucrose-setup/src/ui/mod.rs:693-697`, `apps/sucrose-setup/src/ui/uninstall.rs:213-217,237-239`
**Issue:** `Actions::system().spawn` only logs when the thread cannot start. The uninstall dialog is already on the Removing page, where `may_close` is false, so it neither completes nor can be closed (the process must be killed). Practically rare (thread creation failure), but the dialog has no timeout or fallback.
**Fix:** Let the runner return a `Result` and, on failure, show the Failed page (`on_outcome(Failed(..))`).

### IN-30: Build script code is duplicated, and one parameter is never used

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-07)

**File:** `apps/sucrose-elevate/build.rs:44-126`, `apps/sucrose-setup/build.rs:25-107`
**Issue:** `build_version`, `four_parts` and `write_version_rc` are byte-for-byte copies (the same rule for the version limits and the resource text must be kept in two or more places, and a fix in one is easily missed). In the helper's copy the `icon` argument is always `None`, so its branch is dead code.
**Fix:** Move the shared build logic into a small build-dependency crate or an `include!`d file under the workspace, and drop the unused parameter in the helper.

### IN-31: Weak or timing-bound assertions in the service integration tests

**Lane:** 5 (apps/sucrose integration tests, apps/sucrose-setup, apps/sucrose-elevate; lane id IN-08)

**File:** `apps/sucrose/tests/portal.rs:130-134`, `:213-216`, `:294-297`; `apps/sucrose/tests/common/mod.rs:987-1009`; `apps/sucrose/tests/portal.rs:1050`; `apps/sucrose/tests/themes.rs:1011-1041`
**Issue:** (a) `memory_reports_arrive_while_connected` requires two once-per-second Memory reports within 3 s measured after the Welcome, and the AppVisible tray test (:213) requires the service to exit within 3 s: the same kind of bound as the routed CI flake (portal.rs:278) with 1 s of slack. (b) `a_service_with_the_tray_visible_stays...` proves "stays" with `!exits_within(2 s)` right after dropping the Portal; it also passes when the service has not even noticed the disconnect yet. (c) The two `#[test]` helpers at the end of `common/mod.rs` are compiled into every test binary that includes the module and run once per binary. (d) `portal.rs` keeps its own copy of `wait_for_engine_starts_on_every_slot` beside the one in `common`. (e) `themes_measure_import_large` reuses `large.zip` when the file exists, so an archive left half written by an interrupted run is imported as it is.
**Fix:** (a)/(b) poll for the log line that proves the disconnect was handled, then assert on the exit or the stay; widen the bounds. (c) Move the two checks into a unit test of one crate or into one test file. (d) Use the `common` function. (e) Write the archive to `large.zip.part` and rename.

---

_Reviewed: 2026-12-17T14:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-32: `legacy_task_exists` treats every non-zero `schtasks` exit as "task absent"

**Lane:** 6 (crates sucrose-platform, sucrose-update, sucrose-store; lane id IN-01)

**File:** `crates/sucrose-platform/src/os_windows/autostart.rs:327-335, 340-365`
**Issue:** `task_query_answer` returns `Ok(code == 0)`. `schtasks /Query /TN` also exits 1 for "access denied" and for a stopped Task Scheduler service, so those read as "the C# task is not there", while the doc of `legacy_scheduler_task_exists` (install.rs) promises that "cannot tell is never answered as absent". The setup would then skip the removal and leave the C# task beside Sucrose's own start entry.
**Fix:** Capture stderr/stdout of the query (or use the Task Scheduler COM folder read the rest of the module uses) and map only the "cannot find the file" answer to `Ok(false)`; any other non-zero code to `Err`.

### IN-33: Windows device names are rejected for store files but not for package paths or store cache names

**Lane:** 6 (crates sucrose-platform, sucrose-update, sucrose-store; lane id IN-02)

**File:** `crates/sucrose-update/src/package.rs:138-149` (`is_safe_relative_path`), `crates/sucrose-store/src/cache.rs:121-123` (`is_plain_name`)
**Issue:** `sucrose-store/src/install.rs::is_safe_name` refuses `CON`, `NUL`, `COM1` ... with or without an extension, but `is_safe_relative_path` (package `files.json`) and `is_plain_name` (card folder, cover name, preview name) do not. A cover named like a device writes into the device instead of a file, and a card key such as `CON` makes `create_dir_all` fail on every open of the store page. The package list is signed content, so that part is hardening only.
**Fix:** Move `is_safe_name`'s device test into `cache::is_plain_name` and call it from `is_safe_relative_path` parts.

### IN-34: URL-special characters are validated for theme downloads but not for card, preview and listing paths

**Lane:** 6 (crates sucrose-platform, sucrose-update, sucrose-store; lane id IN-03)

**File:** `crates/sucrose-store/src/lib.rs:416, 475-478, 437, 498-501`; `crates/sucrose-store/src/install.rs:241-247`
**Issue:** `download_theme` uses `plain_theme_name` (no `?`/`#`), but `fetch_card` and `fetch_preview` use `plain_url_part` only, so a `Source` or `Key` from the index holding `?` or `#` truncates the request path (the rest is read as query or fragment) and fetches another file than the name says. In `list_folder` a folder name containing `#` or `%` (both pass `is_safe_name`) is appended to the URL unencoded, so the listing of `a#b` is the listing of `a`. The reach is limited to the one store host.
**Fix:** Use `plain_theme_name` in `fetch_card`/`fetch_preview`, and percent-encode `#`, `?` and `%` (not only spaces) in `list_folder` path parts.

### IN-35: `terminate` acts on a PID found earlier without re-checking the image

**Lane:** 6 (crates sucrose-platform, sucrose-update, sucrose-store; lane id IN-04)

**File:** `crates/sucrose-platform/src/os_windows/install.rs:248-291`
**Issue:** `processes_under` returns `(pid, image)`, the setup later calls `terminate(pid)`, which opens the PID with `PROCESS_TERMINATE` and ends it. Between the two calls a PID can be reused by an unrelated process (the user may wait on a prompt in between), which would then be ended.
**Fix:** Take the `ProcessInfo`, reopen with `PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE`, compare `QueryFullProcessImageNameW` to `info.image` and only then call `TerminateProcess`.

### IN-36: Revocation-offline retry may not trigger for the code WinVerifyTrust actually returns

**Lane:** 6 (crates sucrose-platform, sucrose-update, sucrose-store; lane id IN-05)

**File:** `crates/sucrose-platform/src/os_windows/trust.rs:54-64, 78-87` (same list in `os_windows/lock_screen.rs:314`)
**Issue:** The retry-without-revocation path is entered only for `CRYPT_E_NO_REVOCATION_CHECK` (0x80092012) and `CRYPT_E_REVOCATION_OFFLINE` (0x80092013). WinVerifyTrust commonly reports an unreachable revocation source as `CERT_E_REVOCATION_FAILURE` (0x800B010E), which falls to `Untrusted` and is refused. This fails closed, so it is not a security issue, but the documented offline behaviour would not happen. I could not run it (no live Windows check allowed here), so this is unverified.
**Fix:** Test offline once on Windows; if the code is 0x800B010E add it to `Verdict::RevocationUnknown` (a revoked certificate has its own code, so it stays refused).

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-37: `derive(Debug)` prints the person's own text for `SearchTelemetry` and `PortalRequest`

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id IN-01)

**File:** `crates/sucrose-http/src/soferity.rs:256`, `crates/sucrose-ipc/src/portal.rs:103` (variants `Searched` 265, `ReportTheme` 276, `ChangeProperty` 175)
**Issue:** `ReportPayload` and `AnalyticTelemetry` hand-write `Debug` so no value is shown, but `SearchTelemetry` (`query_text`) and `PortalRequest` (email, notes, a passwordbox control value) derive it. The docs promise the text is never logged and rely on callers using only `kind()`; one `{:?}`/`?request` field in a log line or a panic message (which goes into the crash report) breaks that. No such use was found today (`rg` over apps and crates).
**Fix:** Hand-write `Debug` for `SearchTelemetry` (as for `ReportPayload`) and either hand-write it for `PortalRequest` (print `kind()`) or wrap the secret fields in a redacting newtype.

### IN-38: Non-Windows endpoint has no access control, and its bind errors are misread

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id IN-02)

**File:** `crates/sucrose-ipc/src/lib.rs:141-149` (socket_name), `:169` (`let _ = owner_sid`), `:203-205` (is_endpoint_taken)
**Issue:** (a) On Linux `GenericNamespaced` is an abstract-namespace socket: any local user can connect, and the name is derived from the user name only, so a second local user can also squat it; the module doc says "a Unix socket elsewhere". (b) `PermissionDenied` is mapped to `AlreadyRunning`, so an unwritable temp folder (macOS file socket) reads as "another Sucrose runs". (c) A file socket left by a crashed service makes every later bind return `AddrInUse`, i.e. a permanent `AlreadyRunning`. Linux and macOS have no wallpaper yet, hence info; it becomes real when those ports ship.
**Fix:** Record the limitation in docs/FEATURES.md or restrict the Unix socket (0600 file under a per-user runtime dir); on `AddrInUse` for a file socket try one connect and unlink the file when nothing answers; do not map `PermissionDenied` to `AlreadyRunning` outside Windows.

### IN-39: `post_upload` leaves `.` unescaped, so category `..` becomes a dot segment

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id IN-03)

**File:** `crates/sucrose-http/src/soferity.rs:470-487` with `crates/sucrose-http/src/lib.rs:668-678`
**Issue:** The category check refuses `/` and `\` but `percent_encode` keeps `.`, so a category of `..` (or `.`) yields `/Theme/<guid>/../<version>`, which a server or proxy may normalise to another route. The caller passes a fixed legacy list today, so this is hardening only.
**Fix:** Refuse `.` and `..` in `post_upload` (`NotSent("category")`), or percent-encode `.` in path segments.

### IN-40: `real_install_migrates` asserts a value of the maintainer's machine

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id IN-04)

**File:** `crates/sucrose-config/tests/migrate.rs:771`
**Issue:** The ignored test asserts `Backdrop::Acrylic` for whatever legacy folder it is pointed at (`SUCROSE_LEGACY_SETTING_DIR` or `%APPDATA%`). It fails on any other install even if the migration is right.
**Fix:** Print the backdrop and drop the assertion, or assert against the legacy file's own `BackdropType` through `map_theme`.

### IN-41: IPC tests do not prove who may connect or whom the peer is

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id IN-05)

**File:** `crates/sucrose-ipc/tests/socket.rs:62-84` and `:211-221`
**Issue:** `each_end_names_the_process_of_the_other` asserts nothing off Windows, and on Windows both ends are in one process, so it cannot tell a peer pid from the own pid (the comment says so). The restricted-pipe test only proves the owner can connect; nothing shows another SID is refused, which is the point of `restrict_to_owner`.
**Fix:** Add a Windows test that opens the pipe with a restricted token (or checks the pipe's DACL with `GetSecurityInfo`) and expects access denied.

### IN-42: `Fit` reads any non-string value as a hard error, unlike its doc

**Lane:** 7 (crates sucrose-core, sucrose-http, sucrose-ipc, sucrose-config, sucrose-sysinfo; lane id IN-06)

**File:** `crates/sucrose-core/src/lock_screen.rs:101-116`
**Issue:** `Fit::parse` says anything unknown is `Cover`, but `Deserialize` first reads a `String`, so `"fit": null` or a number makes the whole `Config.json` `Malformed` (and the DLL then treats the config as unusable) instead of defaulting that one field as every other field of the lenient model does.
**Fix:** Deserialize through `serde_json::Value`/`Option<String>` and map a non-string to `Fit::Cover`, or document that a non-string is refused.

---

_Reviewed: 2026-12-17T13:55:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-43: Lock Screen Busy is shown with the generic Failed line (lead from 05-117)

**Lane:** 8 (Portal dialogs; lane id IN-01)

**File:** `apps/sucrose-portal/src/dialogs/lock_screen.rs:301-302`
**Issue:** Evaluated. LockApplyOutcome::Busy ("a second Apply while one runs") is mapped to Problem::Failed, so the dialog shows "The lock screen couldn't be changed. Nothing was changed. Try again." and resets the controls to the service's view. With one registered Portal (service.rs: "the one registered Portal") and a dialog that cannot be closed while an Apply runs, Busy is reachable only when the earlier Apply of this same Portal is still running although this dialog already left Applying: set_connected(false) at lock_screen.rs:320-323 resets `stage` to Idle while the service keeps the worker, the person reopens the dialog after the link is back and presses Apply. In that case the text is acceptable (this request changed nothing and "Try again" is right) but "Nothing was changed" is not guaranteed for the older Apply, and that Apply's later LockScreenApplied(Applied) arrives at an Idle dialog and is dropped by the Stage::Idle check at line 289, so the toast never shows and the Failed line stays. The test at lock_screen.rs:996-1000 pins the mapping.
**Fix:** acceptable as is. If wanted: a one-line `Portal.ThemeLockScreen.Busy` ("Another change to the lock screen is still running. Try again in a moment.") and treat Busy like Refused (no reset of the controls).

### IN-44: Stale module documentation in dialogs/mod.rs

**Lane:** 8 (Portal dialogs; lane id IN-02)

**File:** `apps/sucrose-portal/src/dialogs/mod.rs:1`
**Issue:** The module doc lists "Help, About, the tray hint, the Move Library confirmation, the theme report and the Create Theme dialog", while the module now declares 17 dialogs (consent, cycling, display, edit, import, install, lock_screen, priority, restart, review, update). The 480/560 px statement also omits the 640, 560 and 728 px dialogs.
**Fix:** reword to "Modal dialogs of the Portal" and point at the per-dialog files.

### IN-45: Identical match arms for the source label

**Lane:** 8 (Portal dialogs; lane id IN-03)

**File:** `apps/sucrose-portal/src/dialogs/create.rs:1830-1835`
**Issue:** both arms of `source_label` return "Portal.ThemeCreate.ThemeUrl"; the match carries no information (the file-source types never use the label).
**Fix:** `let source_label = "Portal.ThemeCreate.ThemeUrl";`

### IN-46: Update modal can be closed during Checking without stopping the check; no disconnect release

**Lane:** 8 (Portal dialogs; lane id IN-04)

**File:** `apps/sucrose-portal/src/dialogs/update.rs:190-198, 445-451`
**Issue:** Checking has `escape_closes: true` but close_requested() sends StopUpdate only for Found and Downloading, so closing the modal while the check runs leaves the service to go on to Found, Downloading, Verifying and Installing unseen (the tray shows progress, tray_menu.rs:76, which limits the harm; legacy closing the Update window ended the process). Separately the Modal host never learns of a link loss (only Host::Window handles LinkEvent::Failed), so a Downloading modal whose service is gone has only Stop Download, which sends to a dead link and does not close it.
**Fix:** also send StopUpdate for Checking when the dialog is closed by the person, or record the intent in docs/FEATURES.md; add a set_connected hook to the modal like the one for the compact window.

### IN-47: Display Preferences keeps every finished decode task until the dialog closes

**Lane:** 8 (Portal dialogs; lane id IN-05)

**File:** `apps/sucrose-portal/src/dialogs/display.rs:722-730`
**Issue:** request_thumbnails pushes each Task into `self.tasks` and never removes finished ones; the vector grows with every theme change while the dialog is open and is emptied only in on_closed. Bounded by a session of one dialog, so small.
**Fix:** keep tasks in a map by thumbnail path and drop the entry in on_decoded.

### IN-48: Dead parameter binding in Edit Theme submit

**Lane:** 8 (Portal dialogs; lane id IN-06)

**File:** `apps/sucrose-portal/src/dialogs/edit.rs:635-642`
**Issue:** `submit(&mut self, window, cx)` does `let _ = window;`; the parameter is unused and exists only to satisfy callers.
**Fix:** drop the parameter (callers: the footer button and on_ok) or keep it and name it `_window`.

---

_Reviewed: 2026-12-17T14:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-49: A confirmed clear/reset/restore does nothing, with no message, when the service went away while its question was open

**Lane:** 9 (Portal settings pages; lane id IN-01)

**File:** `apps/sucrose-portal/src/settings/system.rs:499-512`
**Issue:** `start` returns silently when `self.state() != Enabled` (service unreachable) or an action is running. The question
dialog has already been closed by the confirm button (line 866), so the person who pressed "Clear Library" / "Restore Settings" /
"Reset Settings" sees the dialog vanish and nothing else. The data is safe (nothing was sent), but the click looks like it worked.
For Restore the picked source also stays in `self.restore` until the next pick.
**Fix:** In the early-return branch show an error toast (for example the existing `Portal.SystemSettingPage.Failed` text with the
`Failed.Other` reason) and clear `self.restore` for `Action::Restore`.

### IN-50: Save Arguments is disabled with no explanation when the list has more than MAX_SWITCHES (64) entries

**Lane:** 9 (Portal settings pages; lane id IN-02)

**File:** `apps/sucrose-portal/src/settings/arguments.rs:214-218, 603-611`
**Issue:** `can_save` includes `to_switches().len() <= MAX_SWITCHES`, but `error(index)` never reports it and no text is shown under the list. A user who adds a 65th row sees Save grey out for no visible reason (every row is valid).
**Fix:** Add a list-level note (new `RowError`-like text, for example "At most 64 arguments.") shown under the list when the count exceeds the limit, or refuse Add at the limit.

### IN-51: commit_number and commit_port repeat the same parsing

**Lane:** 9 (Portal settings pages; lane id IN-03)

**File:** `apps/sucrose-portal/src/settings/row.rs:35-64`
**Issue:** The two functions duplicate the trim / digits-only / u64 parse / clamp sequence; any future change (for example allowing a leading `+` or a grouping character) has to be made twice.
**Fix:** Have `commit_port` call `commit_number(text, 0, u32::from(PORT_MAX), u32::from(previous))` and convert the result with `u16::try_from(..).unwrap_or(PORT_MAX)`.

---

_Reviewed: 2026-12-17T13:55:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-52: Stale blanket `allow(dead_code)` attributes with reasons that no longer hold

**Lane:** 10 (Portal root modules and build; lane id IN-01)

**File:** `apps/sucrose-portal/src/main.rs:34`, `apps/sucrose-portal/src/app.rs:74-77`, `apps/sucrose-portal/src/ipc.rs:187-190`
**Issue:** `ServiceLink::send` is called from every page, yet it carries `allow(dead_code, reason = "the library and settings pages of the following plans send requests")`; `PortalApp` and the whole `mod i18n` carry the same kind of allowance for pages that exist now. These hide real dead code from `clippy -D warnings`. `theme.rs:346` already uses `expect(dead_code)`, which fails when the allowance becomes unneeded.
**Fix:** Delete these allowances; use `#[expect(dead_code, ...)]` only on the few items that really are unused.

### IN-53: `first_events` cannot guarantee the Welcome is in the early list the comment in `main` relies on

**Lane:** 10 (Portal root modules and build; lane id IN-02)

**File:** `apps/sucrose-portal/src/ipc.rs:447-463`, `apps/sucrose-portal/src/main.rs:210-222`
**Issue:** The function returns as soon as one event is read and the queue is empty. On a cold start the first event is `Connecting`, so the window opens with no stored language or theme and flips after the Welcome; with a running service `Connected` is queued a few instructions before `Event(Welcome)`, so a poll between the two returns `[Connected]` only. The comment in `main` ("the handshake that finished before this point") is therefore a best effort. The cost is a short flash of the OS language or theme.
**Fix:** If no flash is the goal, wait (up to the deadline) until a `Welcome`, `AlreadyOpen`, `Refused`, `Failed` or `Lost` has been seen, not just any first event; otherwise reword the comments.

### IN-54: `std::env::args()` panics on a non-Unicode argument before the crash hook exists

**Lane:** 10 (Portal root modules and build; lane id IN-03)

**File:** `apps/sucrose-portal/src/main.rs:158`
**Issue:** `env::args()` panics when an argument is not valid Unicode. This runs before `crash::install`, and the release build has no console, so the Portal would exit with no log line and no usage exit code (64) as `parse_args` gives for any other bad argument.
**Fix:** `std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect()` (a lossy name is simply "unknown argument").

### IN-55: An unknown cache folder becomes a cwd-relative store path

**Lane:** 10 (Portal root modules and build; lane id IN-04)

**File:** `apps/sucrose-portal/src/app.rs:244`
**Issue:** `cache_dir().unwrap_or_default()` gives an empty `PathBuf`, so `CacheLayout::new` yields the relative folder `Store` and the store page would read from the process's working directory. The comment says the page "reads nothing and shows Unknown". Only reachable where the OS reports no data folder.
**Fix:** Make `StoreView::new` take an `Option<CacheLayout>` and show Unknown for `None`.

### IN-56: Two channel crates in one binary

**Lane:** 10 (Portal root modules and build; lane id IN-05)

**File:** `apps/sucrose-portal/Cargo.toml:12-13`, `apps/sucrose-portal/src/ipc.rs:19,123-125`
**Issue:** `.claude/rules/cargo.md` asks for one channel crate across the workspace. The link uses `async-channel` for the UI side and `crossbeam-channel` for the writer queue and the retry signal; `async-channel` has `bounded`, `try_send` and `recv_blocking`.
**Fix:** Use `async_channel::bounded` for the request queue and retry signal and drop `crossbeam-channel` from this crate.

### IN-57: Untrusted image decoding has no panic isolation, and the path is a persisted setting

**Lane:** 10 (Portal root modules and build; lane id IN-06)

**File:** `apps/sucrose-portal/src/background.rs:153-191`
**Issue:** `decode_file` runs the `image` and `jpeg-decoder` decoders on a corrupt user file on the background executor. A decoder panic is a Portal crash (the hook starts the crash dialog) and, because the image path is a stored setting that the next Welcome applies again, can repeat at each start. No panic in these decoders was found; this is hardening, as a bad file should end in `BackgroundError::Unsupported`.
**Fix:** Wrap the decode in `std::panic::catch_unwind(AssertUnwindSafe(...))` and map a panic to `BackgroundError::Unsupported`. The hook still logs it, so also make `on_panic` skip the crash hand-over for a panic that a `catch_unwind` will absorb (for example by a thread-local "guarded" flag).

---

_Reviewed: 2026-12-17T14:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-58: The pending-delete list is not cleared when the connection drops

**Lane:** 11 (Portal library, store and app/editor; lane id IN-01)

**File:** `apps/sucrose-portal/src/library/mod.rs:563-574`, `803`
**Issue:** `set_connected(false)` clears `exporting` ("lost with the connection") but not `deleting`, which has the same lifetime. An entry for a Delete whose answer was lost stays, and a later delete of the same folder takes the stale entry first, so the toast can name the title the theme had at the earlier request (and the leftover entry stays in the list).
**Fix:** Add `self.deleting.clear();` next to `self.exporting.clear();`.

### IN-59: Backslash-escaped backticks in doc comments render as literal backticks

**Lane:** 11 (Portal library, store and app/editor; lane id IN-02)

**File:** `apps/sucrose-portal/src/app/editor.rs:97-99` (46 occurrences in the file), `apps/sucrose-portal/src/store/mod.rs:1661`, `1688`, `1712` and others (14 occurrences, all in the test helpers)
**Issue:** Doc comments such as `/// ... a window of \`size\` (width, height)` contain `\\` + backtick instead of a plain backtick, so rustdoc and editor hovers show the backticks and the backslashes as text instead of code spans. This looks like an escaping slip from generating the comments.
**Fix:** Replace the backslash-backtick pairs with plain backticks (search for `\\\`` in the two files).

---

_Reviewed: 2026-12-17T13:55:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-60: No job has `timeout-minutes`

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-01)

**File:** `.github/workflows/release.yml` (all jobs), `.github/workflows/rust.yml:35-260`
**Issue:** a hung Windows build, a stuck `signtool`/SignPath wait or a CEF download runs to the 360-minute default. The two signing jobs legitimately wait up
to 18000 s for approval, so they need an explicit larger value; the build jobs should not.
**Fix:** `timeout-minutes: 60` on build/test jobs, `timeout-minutes: 330` on the `sign-*` jobs.

### IN-61: Tag-derived version is interpolated into shell before it is validated

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-02)

**File:** `.github/workflows/release.yml:96-104`, `:104`, `:170`, `:289`, `:398` (also the `parameters:` blocks at `:232`, `:348`)
**Issue:** `version="${GITHUB_REF_NAME#v}"` goes to `GITHUB_OUTPUT` unchecked and is then pasted with `${{ ... }}` into `run:` scripts inside double
quotes. A tag such as `v1.2.3.4$(cmd)` matches `v*.*.*.*` and is executed by the shell before `xtask`'s `LegacyVersion` check runs. Only someone who can
push tags can do this and they could change the workflow too, so it adds little, but the fix is cheap.
**Fix:** validate in the "Resolve the version" step (`[[ $version =~ ^[0-9]+(\.[0-9]+){3}$ ]] || exit 1`) and pass the value to later steps through `env:`
(`VERSION: ${{ ... }}`, then `"$VERSION"`).

### IN-62: `verify-package` reports signers but never fails on a missing signature

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-03)

**File:** `xtask/src/package.rs:1075-1119`, `.github/workflows/release.yml:399`
**Issue:** an installer or program with no trusted signature produces the line `no signature Windows trusts` and the run still ends with `package ok`.
For a tag (release-signing) run, the `archives` job would upload unsigned files as `release-<arch>`.
**Fix:** add `--require-signed` (all PROGRAMS, OWN_LIBRARIES and the installer must have a publisher) and pass it when `github.ref_type == 'tag'`.

### IN-63: `cargo xtask ci` does not run what rust.yml runs

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-04)

**File:** `xtask/src/main.rs:77-137`, `.github/workflows/rust.yml:227-234`
**Issue:** the doc comment says "the same checks as rust.yml", but CI first writes the tone video fixture (`synth-library --media-fixtures --force`), which the
video tests need and fail without; `ci()` does not, so on a clean `target/` it fails where CI is green. It also skips the i686 leg and `cargo deny`.
**Fix:** run the fixture step on Windows before `cargo test`, and reword the comment ("the main checks of").

### IN-64: The C# trial package is trusted by size only

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-05)

**File:** `xtask/src/sandbox.rs:705-719`
**Issue:** `ensure_classic` accepts a cached file whose length equals the size in the release list, and the download is checked by length only. A truncated-and-padded
or replaced cache file, or a changed asset of the same size, goes into the Sandbox payload unverified (Sandbox-only, hence info).
**Fix:** print and record the SHA-256 in `SHA256SUMS.txt` for the classic package, or pin the hash like the engines.

### IN-65: KnownDLLs32 is merged into the allow-list for every image

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-06)

**File:** `xtask/src/pe_imports.rs:270-290`, `:305-308`
**Issue:** a 64-bit helper importing a library that only the WoW64 list names would pass; the rule should use the list of the image's own bitness (the machine type is
already readable with `machine()`).
**Fix:** read the key matching the image (`KnownDLLs` for AMD64/ARM64, `KnownDLLs32` for I386).

### IN-66: PE reader does unchecked arithmetic on file-controlled numbers

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-07)

**File:** `xtask/src/pe_imports.rs:63`, `:73-89`
**Issue:** `pe + 24`, `table + index * 40`, `directories + index * 8` are plain `usize` operations on 32-bit fields; on a 32-bit host (xtask built for i686) a crafted file overflows
(panic in debug, wrap in release) instead of returning `Err`. The reader in `fetch_engines.rs` uses `checked_add` throughout; use the same here.
**Fix:** `pe.checked_add(24).ok_or(...)` and checked multiplications.

### IN-67: `files_under` follows directory links

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-08)

**File:** `xtask/src/sandbox.rs:113-126`
**Issue:** `path.is_dir()` follows symlinks and junctions; a link loop below `--packages`/`--library` recurses until the stack overflows.
**Fix:** use `entry.file_type()` (does not follow links) and skip links.

### IN-68: `localize --review-mark/--review-clear` can write some targets and fail on another

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-09)

**File:** `xtask/src/localize.rs:1068-1073`, `:983-998`
**Issue:** without `--target` the edit runs for portal, service and setup in turn; if the language's Rust-only file is missing for a later target, the earlier targets'
review lists are already rewritten when the error is returned.
**Fix:** check that every selected target has the file before the first write.

### IN-69: A repeated flag in `lockscreen` silently uses the first value

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-10)

**File:** `xtask/src/lockscreen.rs:61-70`, `:104-118`
**Issue:** `--fit cover --fit fill` applies `cover`; `refuse_unknown` exists so a typo does not change what is applied, but a duplicate does exactly that.
**Fix:** reject a flag that occurs twice in `refuse_unknown`.

### IN-70: The rustup and toolchain steps are pasted four times in release.yml

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-11)

**File:** `.github/workflows/release.yml:48-69`, `:118-139`, `:252-273`, `:367-388`
**Issue:** the arm64 job repeats the whole x64 `binaries` job; a fix to one copy (for example the CR handling) can miss the others. rust.yml has a fifth, slightly different copy.
**Fix:** a local composite action (`.github/actions/rust-toolchain`) and a matrix entry for `windows-11-arm` in `binaries`.

### IN-71: Development signing passes the certificate password on the command line

**Lane:** 12 (xtask, CI workflows and the workspace manifest; lane id IN-12)

**File:** `xtask/src/package.rs:731-750`
**Issue:** `signtool ... /p <password>` is visible to other local processes for the run; the output is redacted, the process arguments are not. Development certificate only (D-025).
**Fix:** import the certificate into the user's store once and sign with `/sha1 <thumbprint>`, or document the exposure next to `SUCROSE_SIGN_PASSWORD`.

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

## Re-review of the Fix Round (2026-12-17)

After the fix round (05-REVIEW-FIX.md, commits 560fd26b..79f601bf), two gsd-code-reviewer agents (sonnet) re-read the changes of the fix commits (diff base 458e3e76): lane R-A the 13 Portal files, lane R-B the 26 other source files. They ran nothing; the orchestrator's gate at 79f601bf was green (fmt, clippy -D warnings, cargo test --workspace 4496 passed, 0 failed). Every fixed warning was judged resolved except WR-30, whose fix is incomplete (WR-35). New ids continue the sequence above.

**Lane R-A verdicts (Portal)**

Per fixed finding of the Portal scope:

- WR-17: resolved (Create refuses and disables Create Theme with the link down; Import opens no dialog and sends nothing)
- WR-18: resolved (Phase::Lost frees the Report dialog; Send waits for the link)
- WR-19: resolved (waiting install stages end as failures; Close, Try Again and Escape return). Copy detail in IN-72.
- WR-20: resolved (clear_pending on link loss; radios, tiles and Remove inert while down)
- WR-21: resolved (on_ok override as in priority.rs; Enter restarts only with Restart now focused)
- WR-22: resolved (lost flag shows Portal.Connection.Lost, key exists in all locales)
- WR-23: resolved (saving cleared on link loss, draft kept)
- WR-24: resolved (Encode and FrameTooLarge fail before any byte is written, so only Io and Closed drop the write half; write_frame confirms the order)
- WR-25: resolved (observer and interceptor limited to the main window handle)
- WR-26: resolved by code reading and the test; the interceptor runs before dispatch and the observer after the dialog's Cancel, as the fixer describes. The real-desktop check the fixer asked for still stands (only the GPUI test platform exercises the key path).
- WR-27: resolved (decode_size is exact for the decoded frame in the static and GIF paths, so needs_decode is false after a decode at the same window size: no re-decode loop; a failed re-decode sets error, which stops render from retrying)
- WR-28: resolved (Stretch None aims at the long-edge cap; the cap still shrinks images above it, which the fixer documents)
- WR-29: resolved (transition guard; first false to true asks once)
- WR-30: incomplete -> WR-35
- WR-31: resolved (failed cleared at each scan; scans are user driven, a failed decode does not trigger one, so no retry loop)

No critical findings. One warning and one info.

**Lane R-B verdicts (crates, apps/sucrose, setup, lock screen, xtask, workflows)**

Every fix of the scoped findings resolves the finding it names; no fix adds a critical or warning defect. Four info items remain (residual gaps, none a regression a user is likely to hit). No cargo or app was run (read-only review); the orchestrator gate (fmt, clippy, 4496 tests) is taken as given.

Per-finding verdicts:

- WR-01: resolved (a failed spawn marks the slot stopped; close() releases a never-started slot, revive_stopped retries it)
- WR-02: resolved (create marker + theme-worker probe); a check-then-clean race stays, see IN-90
- WR-03: resolved (every free-text variant of SettingChange is masked; remaining String variants are fixed vocabularies)
- WR-04: resolved (install refused while moving, move refused while store/themes work); see IN-93
- WR-05: resolved (ui_tick returns on UI_DONE before building a driver; UI_DONE is never reset, which matches the one-session-per-process design)
- WR-06: resolved (sha256 of the protected copy is in the key; the cache is pruned by KEEP_NEWEST/MAX_AGE so the new per-video names do not grow without bound)
- WR-07: resolved (off_target compares the installed theme with the dialog theme and the synced one)
- WR-08: resolved (update Downloading/Verifying and a running prerequisite install hold Clear Cache only)
- WR-09: resolved (one theme_folders list for the count and the clear; info-file check)
- WR-10: resolved (folders before entries, file list and lock kept to the end); see IN-92
- WR-11: resolved (only the Rust-entry write can fail convert; both classic removals are tried and logged)
- WR-12: not in scope of this report
- WR-13: resolved (folders listed once per lower-case path, MAX_FOLDERS = 200 plus the depth cap)
- WR-14: resolved (Signer = common name + SHA-256 of the leaf public key; both unsigned still match, signed vs unsigned is refused)
- WR-15: resolved (doubled-backslash spelling is scrubbed first)
- WR-16: resolved (only "." and ".." and trailing dot/space are refused; same rule as is_library_folder)
- WR-32: resolved (sucrose-lockscreen is in the trial companion build, same flags as the release build)
- WR-33: resolved (--force on a non-synthetic folder refuses when Library, Setting or the pool exists, before the marker is written)
- WR-34: resolved (helper import allow-list and no VC runtime import in the DLL are read from the shipped bytes)
- T-05-132: resolved for the Download and Search posts; see IN-91
- T-05-331: resolved (--require-signed on a tag run; Unsupported OS fails closed); see IN-94

**New findings**

### WR-35: Incomplete fix of WR-30: a store install started while the link is down stays on the ring for good

**Lane:** re-review A

**File:** `apps/sucrose-portal/src/store/mod.rs:1030-1060` (with `:443-466`)
**Issue:** WR-30 resets the running installs only at the moment the link goes down (`set_connected(false)`, and only on a change of state). `install_card` has no link check and the card is not disabled while the link is down (nothing in the store page reads `self.connected`). A click on a ready card, or the Install item of its menu, while the Portal shows "Reconnecting" inserts an `InstallEntry` with `Running { percent: 0 }`, and the request is dropped by the writer ("the service is not connected, request dropped"). No report ever comes. Repeated `Lost` events do not reset it (the guard returns early), and the transition to up does not touch installs. The card then ignores every click ("already installing") and shows the ring until the next link drop, which is the same stuck state WR-30 set out to remove. The same hole was closed for Create, Import, Report, Install and Display Preferences in this round (WR-17..WR-20), the store install was left out.
**Fix:** Refuse the install while the link is down, and end whatever runs on the way up as a belt-and-braces reset:
```rust
fn install_card(&mut self, category: &str, key: &str, cx: &mut Context<Self>) {
    if !self.connected {
        tracing::debug!(reason = "link down", "store install not asked for");
        return;
    }
    // ...
}
```
and in `set_connected` run the "end every Running install as Failed" loop for both directions of the change (any install that runs at the transition belongs to the old connection). Existing tests that click a card need `set_connected(true, cx)` first (the installing_store helper does not call it at present). Add a test: link down, click a ready card, assert no StoreInstall request and no ring.

### IN-72: Install dialog shows the download-failure text when the link is down

**Lane:** re-review A

**File:** `apps/sucrose-portal/src/dialogs/install.rs:270-277`
**Issue:** Install or Try Again with the link down sets `Stage::Failed(InstallFailureView::Download)`, so the dialog says the download failed although nothing was tried and the cause is the lost connection (the Create and Report dialogs show Portal.Connection.Lost for the same case, WR-22 and WR-18). The dialog stays usable and the next attempt after the reconnect works, so this is wording only.
**Fix:** Keep the stage but show the lost-connection line (a `lost` flag as in create.rs), or add a link-lost failure copy.

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

### IN-90: incomplete fix of WR-02, the probe and the clean-up are not atomic

**Lane:** re-review B

**File:** `apps/sucrose/src/store_ops.rs:763-785`
**Issue:** The worker asks `library_busy` once, then runs `clean_leftovers`. A theme import accepted by the service after the probe and before or while the clean-up recycles folders can still stage in a folder named like a leftover (the create case is covered by CREATE_MARKER, the import case only by the probe). The window is the length of the clean-up, so it is narrow. Side effect of the fix: a dead create's staging folder is now never cleared by the store, only by the next create.
**Fix:** Have the service refuse (or queue) a theme import while the store worker clears, or let imports write a marker like a create does and skip marked folders in `clean_leftovers`.

### IN-91: T-05-132 leaves the Report Theme post on the live address in the crash-test build

**Lane:** re-review B

**File:** `apps/sucrose/src/store_ops.rs:1525-1530`, `apps/sucrose/Cargo.toml:37-40`
**Issue:** `check_report` and `post_report` still use `SOFERITY`. They only run after the person fills the Report dialog, so the verification run does not trigger them, but the Cargo.toml comment says the crash-test build writes nothing to Soferity.
**Fix:** Route `post_report` through `telemetry_base()` as well, or narrow the comment to "the telemetry writes (Online, Analytic, Exception, Update, Download, Search)".

### IN-92: WR-10 order leaves the uninstall entry pointing at a deleted setup when a late step fails

**Lane:** re-review B

**File:** `apps/sucrose-setup/src/uninstall.rs:395-433` and `apps/sucrose-setup/src/uninstall.rs:336-370`
**Issue:** (a) After `remove_root_content` the setup program (a file of the root) is gone. If the shortcut or the entry removal fails after that, the comment promises the person can start the uninstall again from Apps and features, but that entry's command line names the deleted program; only a re-run of the installer finds the install through the kept file list. (b) `names()` turns a `read_dir` error on the root into an empty list, so an unreadable root is treated as emptied and the shortcuts and the entry are removed before the final `remove_tree(root)` fails.
**Fix:** Fail `remove_root_content` when the root cannot be listed (return the `read_dir` error), and correct the comment to say the retry is a second run of the setup.

### IN-93: the library move is refused for any store activity, not only an install

**Lane:** re-review B

**File:** `apps/sucrose/src/service.rs:4049-4051`
**Issue:** `store.busy()` counts every store job (index fetch, thumbnails, search, report), so a library move answers Busy while the store page is still loading cards. This matches the existing gate of the clear actions, but it is a new refusal for the move.
**Fix:** Optional: expose a store-install-only probe (`store.installing()`) for the move and keep `busy()` for the clears.

### IN-94: --require-signed does not cover the installer itself

**Lane:** re-review B

**File:** `xtask/src/package.rs:1160-1185`
**Issue:** `own_file` is the four programs and the lock screen DLL; the installer executable is only noted. T-05-331 is worded for the programs and the DLL, so this is not a regression, but a release whose outer installer lost its signature still prints "package ok". The signing step upstream is the only guard for it.
**Fix:** With `--require-signed`, also run `check_own_signer` on the installer (`*path == name`) once the Foundation signs it.

---

_Reviewed: 2026-12-17_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

## Lane Id Map

| Phase id | Lane | Lane id | Title |
|---|---|---|---|
| WR-01 | 1 | WR-01 | A failed renderer spawn in Fleet::spawn leaves the monitor blank with no retry |
| IN-01 | 1 | IN-01 | setup_close_reply ignores its `quitting` argument |
| IN-02 | 1 | IN-02 | A late file-copy result reopens a document the editor already closed |
| IN-03 | 1 | IN-03 | FileTarget::directory creates directories before the containment check |
| IN-04 | 1 | IN-04 | add_file's temporary copy lives in the listed folder under the user's own filter |
| IN-05 | 1 | IN-05 | Truncating cast next to a checked conversion |
| IN-06 | 1 | IN-06 | The IPC accept loop spawns one unbounded reader thread per connection with no read timeout |
| WR-02 | 2 | WR-01 | A store install start recycles the staging folder of a running import or create |
| WR-03 | 2 | WR-02 | "setting changed" logs the values of CEF and WebView2 switches (and adapter names), contradicting the stated rule |
| WR-04 | 2 | WR-03 | A store install is not held back during a library move and keeps writing into the old library |
| IN-07 | 2 | IN-01 | A cycling exclusion that the service accepts can be too long for the view, so the Portal cannot show or undo it |
| IN-08 | 2 | IN-02 | The update's "resume" log and the doc's "downloads the package resumably" can never apply |
| IN-09 | 2 | IN-03 | A panic in a store card fetch or report, or in the update thread, leaves flags set for the rest of the run |
| IN-10 | 2 | IN-04 | `Update.Time` is not clipped in the settings view |
| WR-05 | 3 | WR-01 | A late tick after the session ended builds a new Driver and a new XAML bitmap |
| WR-06 | 3 | WR-02 | The first-frame cache key does not change with the medium, so an old video's frame shows on every later lock |
| WR-07 | 3 | WR-03 | Turning the lock screen Off with Sync on does nothing when the desktop theme moved, and reports Applied |
| IN-11 | 3 | IN-01 | Live capability is never probed, and an inert or unloadable DLL gives the Portal no signal (lead a) |
| IN-12 | 3 | IN-02 | Every helper failure is "Failed. Nothing was changed. Try again", also exit 7 on a DLL that LogonUI holds (lead b) |
| IN-13 | 3 | IN-03 | The service log line names the dialog's theme, not the theme the Sync rule resolved (lead c) |
| IN-14 | 3 | IN-04 | The hook's unhook result is logged as a raw Debug error and the first unhook result is dropped (lead d) |
| IN-15 | 3 | IN-05 | Starting the sound blocks the frame thread for up to 10 s before the first frame is posted |
| WR-08 | 4 | WR-01 | Clear Cache and Clear Library are not held back while an update or prerequisite install is downloading into the cache |
| WR-09 | 4 | WR-02 | Clear Library moves every sub-folder of the library folder, not only themes, so the confirmation count can be far smaller than what moves |
| IN-16 | 4 | IN-01 | `library_is_safe` compares paths textually, so a different letter case or a link defeats the "library must not hold the data folder" guard |
| IN-17 | 4 | IN-02 | A refused Stay Awake request is never retried although the comment says it is |
| IN-18 | 4 | IN-03 | An interrupted restore leaves the old `Properties` folder where the next restore deletes it |
| IN-19 | 4 | IN-04 | A signature-checked installer is run from a user-writable cache path with no handle held between the check and the run |
| IN-20 | 4 | IN-05 | `admit_at` answers Register for a Portal it did not register |
| IN-21 | 4 | IN-06 | The crash hook reads the device names inside the panic hook |
| IN-22 | 4 | IN-07 | The crash-test feature comment sits above `[build-dependencies]` instead of `[features]` |
| IN-23 | 4 | IN-08 | Stray backslash escapes in a doc comment, and an MSVC-only link argument emitted for every Windows target |
| WR-10 | 5 | WR-01 | A failed removal of the install folder leaves leftovers that no retry can remove |
| WR-11 | 5 | WR-02 | The rollback after a failed startup conversion leaves the entries the conversion already changed |
| WR-12 | 5 | WR-03 | `stay_awake_holds_while_a_wallpaper_plays` passes the monitor count as the engine-start count |
| IN-24 | 5 | IN-01 | A downgrade is shown and installed as "Updates Sucrose from X to Y" |
| IN-25 | 5 | IN-02 | Stop Setup between the Closing stage and the swap leaves closed Sucrose processes closed |
| IN-26 | 5 | IN-03 | `continue_from_start` and `try_again` of the setup window have no state guard |
| IN-27 | 5 | IN-04 | Delete Settings removes any absolute folder the data-folder resolver names; the guard test is weak |
| IN-28 | 5 | IN-05 | "Newest" leftover is chosen by name order of an id that starts with the process id |
| IN-29 | 5 | IN-06 | A spawn failure of the install or removal thread leaves the uninstall dialog unclosable |
| IN-30 | 5 | IN-07 | Build script code is duplicated, and one parameter is never used |
| IN-31 | 5 | IN-08 | Weak or timing-bound assertions in the service integration tests |
| WR-13 | 6 | WR-01 | Store theme listing walk has no cap on folders or requests and no visited set |
| WR-14 | 6 | WR-02 | Lock screen DLL parity compares only the leaf certificate's common name |
| IN-32 | 6 | IN-01 | `legacy_task_exists` treats every non-zero `schtasks` exit as "task absent" |
| IN-33 | 6 | IN-02 | Windows device names are rejected for store files but not for package paths or store cache names |
| IN-34 | 6 | IN-03 | URL-special characters are validated for theme downloads but not for card, preview and listing paths |
| IN-35 | 6 | IN-04 | `terminate` acts on a PID found earlier without re-checking the image |
| IN-36 | 6 | IN-05 | Revocation-offline retry may not trigger for the code WinVerifyTrust actually returns |
| WR-15 | 7 | WR-01 | `scrub_home` does not remove a profile path that appears Debug-escaped in a panic message |
| WR-16 | 7 | WR-02 | `is_plain_folder_name` drops a per-display assignment for any theme folder that contains `..` anywhere |
| IN-37 | 7 | IN-01 | `derive(Debug)` prints the person's own text for `SearchTelemetry` and `PortalRequest` |
| IN-38 | 7 | IN-02 | Non-Windows endpoint has no access control, and its bind errors are misread |
| IN-39 | 7 | IN-03 | `post_upload` leaves `.` unescaped, so category `..` becomes a dot segment |
| IN-40 | 7 | IN-04 | `real_install_migrates` asserts a value of the maintainer's machine |
| IN-41 | 7 | IN-05 | IPC tests do not prove who may connect or whom the peer is |
| IN-42 | 7 | IN-06 | `Fit` reads any non-string value as a hard error, unlike its doc |
| WR-17 | 8 | WR-01 | Create Theme (and Import) can enter a waiting state with no connection and never leave it |
| WR-18 | 8 | WR-02 | Report Theme dialog stays locked forever when the link is down or drops mid-report |
| WR-19 | 8 | WR-03 | Install dialog has no way out once the service goes away during Verifying, Installing or Rechecking |
| WR-20 | 8 | WR-04 | Display Preferences placement radios can stick on "Applying" with the wrong mode |
| WR-21 | 8 | WR-05 | Enter on the focused "Restart now" button closes the prompt without restarting |
| WR-22 | 8 | WR-06 | Create Theme shows the "library folder not writable" error when the link drops |
| IN-43 | 8 | IN-01 | Lock Screen Busy is shown with the generic Failed line (lead from 05-117) |
| IN-44 | 8 | IN-02 | Stale module documentation in dialogs/mod.rs |
| IN-45 | 8 | IN-03 | Identical match arms for the source label |
| IN-46 | 8 | IN-04 | Update modal can be closed during Checking without stopping the check; no disconnect release |
| IN-47 | 8 | IN-05 | Display Preferences keeps every finished decode task until the dialog closes |
| IN-48 | 8 | IN-06 | Dead parameter binding in Edit Theme submit |
| WR-23 | 9 | WR-01 | Arguments editor stays disabled for good when the service link drops while Save is in flight |
| IN-49 | 9 | IN-01 | A confirmed clear/reset/restore does nothing, with no message, when the service went away while its question was open |
| IN-50 | 9 | IN-02 | Save Arguments is disabled with no explanation when the list has more than MAX_SWITCHES (64) entries |
| IN-51 | 9 | IN-03 | commit_number and commit_port repeat the same parsing |
| WR-24 | 10 | WR-01 | One oversized or unencodable request silently kills the Portal's write half until the service connection breaks |
| WR-25 | 10 | WR-02 | The Ctrl+F / Escape keystroke observer is not limited to the main Portal window |
| WR-26 | 10 | WR-03 | Escape that closes a dialog on a settings page also leaves the settings |
| WR-27 | 10 | WR-04 | The background image is decoded for the window size at the time it is set and never again |
| WR-28 | 10 | WR-05 | Stretch "None" does not show the image at its native size |
| IN-52 | 10 | IN-01 | Stale blanket `allow(dead_code)` attributes with reasons that no longer hold |
| IN-53 | 10 | IN-02 | `first_events` cannot guarantee the Welcome is in the early list the comment in `main` relies on |
| IN-54 | 10 | IN-03 | `std::env::args()` panics on a non-Unicode argument before the crash hook exists |
| IN-55 | 10 | IN-04 | An unknown cache folder becomes a cwd-relative store path |
| IN-56 | 10 | IN-05 | Two channel crates in one binary |
| IN-57 | 10 | IN-06 | Untrusted image decoding has no panic isolation, and the path is a persisted setting |
| WR-29 | 11 | WR-01 | StoreView::set_connected has no transition guard and re-sends StoreRefresh on every link event while the first index loads |
| WR-30 | 11 | WR-02 | Store installs and card details in flight are not reset when the connection to the service drops |
| WR-31 | 11 | WR-03 | A thumbnail that failed to decode once stays failed for the whole session, also after Try Again or a rescan |
| IN-58 | 11 | IN-01 | The pending-delete list is not cleared when the connection drops |
| IN-59 | 11 | IN-02 | Backslash-escaped backticks in doc comments render as literal backticks |
| WR-32 | 12 | WR-01 | `--trial-update` package build never builds the lock screen DLL it then requires |
| WR-33 | 12 | WR-02 | `synth-library --force` deletes `Library`, `Setting` and `pool` of any folder it is pointed at |
| WR-34 | 12 | WR-03 | D-054 import allow-list is proven on debug builds only; the shipped helper and lock screen DLL are never checked |
| IN-60 | 12 | IN-01 | No job has `timeout-minutes` |
| IN-61 | 12 | IN-02 | Tag-derived version is interpolated into shell before it is validated |
| IN-62 | 12 | IN-03 | `verify-package` reports signers but never fails on a missing signature |
| IN-63 | 12 | IN-04 | `cargo xtask ci` does not run what rust.yml runs |
| IN-64 | 12 | IN-05 | The C# trial package is trusted by size only |
| IN-65 | 12 | IN-06 | KnownDLLs32 is merged into the allow-list for every image |
| IN-66 | 12 | IN-07 | PE reader does unchecked arithmetic on file-controlled numbers |
| IN-67 | 12 | IN-08 | `files_under` follows directory links |
| IN-68 | 12 | IN-09 | `localize --review-mark/--review-clear` can write some targets and fail on another |
| IN-69 | 12 | IN-10 | A repeated flag in `lockscreen` silently uses the first value |
| IN-70 | 12 | IN-11 | The rustup and toolchain steps are pasted four times in release.yml |
| IN-71 | 12 | IN-12 | Development signing passes the certificate password on the command line |

---

_Reviewed: 2026-12-17T13:57:18Z_
_Reviewer: 12 gsd-code-reviewer lanes (sonnet), merged by the orchestrator_
_Depth: standard_

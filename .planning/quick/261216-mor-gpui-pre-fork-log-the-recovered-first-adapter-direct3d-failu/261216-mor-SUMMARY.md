---
phase: quick-261216-mor
plan: 01
subsystem: gpui-pre fork (D-059, D-061, D-067)
tags: [gpui-pre, gpui-pre-d3d11, gpui-pre-windows, logging, direct3d, fork]
requires: []
provides:
  - "gpui-pre-d3d11 logs an adapter that refuses the Direct3D device as a WARN with the target gpui_d3d11::directx_devices; an ERROR only when no adapter, WARP included, makes a device"
  - "gpui-pre-windows enables a Dialog's parent window again when the dialog cannot be created"
  - "the three [patch.crates-io] gpui-pre lines at fork rev 9ee4df6eeaadf0ab372ac1d546222763875bb971"
affects: [sucrose-portal, sucrose-setup, sucrose logs]
tech-stack:
  added: []
  patterns: ["RAII guard (DisabledParent) for a window disabled for modality", "log:: macros instead of gpui_util log_err so a line has a target"]
key-files:
  created: []
  modified: [Cargo.toml, Cargo.lock, docs/DECISIONS.md, docs/GPUI.md, .claude/rules/cargo.md]
key-decisions:
  - "The failure path of the Dialog guard only re-enables the parent; no SetForegroundWindow, because the dialog never appeared"
  - "The ERROR is written once inside the walk (inspect_err on get_warp_device), not by every caller"
  - "D-059 gets an Amended line too, as the coordinator asked for D-059/D-067"
requirements-completed: []
duration: 35 min of executor time (excluding the wait at the push checkpoint)
completed: 2026-12-16
status: complete
actuals:
  tasks: 3
  commits: 2
plan_head_before: 9f7ab27a55b149b2c56384c44aae5878d9ee7ea8
plan_head_after: cd31e5ebf3a11675333d3ee150f873110fda2ae6
---

# Phase quick-261216-mor Plan 01: gpui-pre fork, the recovered first-adapter failure and the Dialog parent Summary

**A Direct3D adapter that refuses the device but is recovered by the walk now logs a WARN with the target gpui_d3d11::directx_devices (ERROR only when no adapter, WARP included, makes a device), and a Dialog that cannot be created enables its parent again; the workspace takes both from fork rev 9ee4df6eeaadf0ab372ac1d546222763875bb971.**

## What was done

### Task 1 (fork clone outside the tree, two commits on 72cf839c0cf7c71a12e766e862d237bf43e3c50f)

Clone: the Windows temp folder, sucrose-forks, gpui-pre-mor (not committed anywhere in Sucrose). Both commits are authored from the maintainer's global git identity and carry no owner/repo#N reference or pull-request URL.

- `05168c673f6337705c3eab61806a8d4c13ab8f62` "Log an adapter that refuses the Direct3D device as a warning while the walk goes on". gpui-pre-d3d11/src/directx_devices.rs: the result of get_device (context unchanged) is matched; on Err `log::warn!("{error:#}; trying the next adapter")` and the loop goes on; `get_warp_device(...).inspect_err` writes `log::error!("no adapter can make a Direct3D device, WARP included: {error:#}")` and returns the same error. The `gpui_util::ResultExt` import moved into the debug-only block of check_debug_layer_available. Changed lines of the new file: 1, 112, 176, 184-200, 204-206. gpui-pre-d3d11/SUCROSE.md: one bullet.
- `9ee4df6eeaadf0ab372ac1d546222763875bb971` "Enable a dialog's parent again when the dialog cannot be created". gpui-pre-windows/src/window.rs: private `DisabledParent` (new, hwnd, keep, Drop with EnableWindow(parent, true) under a SAFETY comment); `WindowsWindow::new` calls `keep()` right before the final Ok; every earlier return and an unwinding panic re-enable the parent. Changed lines of the new file: 473-476, 593-594, 599-644. gpui-pre-windows/SUCROSE.md: the opening paragraph and a new closing section.
- The rest of the repository is byte-identical to 72cf839c0cf7c71a12e766e862d237bf43e3c50f and the root to 9778a594 (Task 1 verify, exit 0). rustfmt.exe --edition 2024 --check on both files: exit 0 (target/vlog/mor-rustfmt.txt).

Probe (probe-mor, probe-mor-nod3d11 in the same Windows temp folder, never committed): cargo metadata shows gpui-pre, gpui-pre-windows and gpui-pre-d3d11 from one git+file source at the clone HEAD; cargo check finished; the five release-mode tests passed (a_walk_past_every_adapter_ends_on_warp, a_warp_session_has_no_next_adapter, the_first_session_names_its_adapter, walking_next_adapter_from_the_first_session_ends_on_a_software_adapter, the_walk_logs_no_error_and_every_line_has_its_target); the build without the d3d11 feature finished both unpatched and patched. The printed records of the logging test (target/vlog/mor-probe-records.log, a --nocapture run kept apart from the log the verify reads):

```
record: INFO [gpui_d3d11::directx_devices] Using GPU: <first adapter>
record: INFO [gpui_d3d11::directx_devices] Created device with Direct3D 11.1 feature level.
record: INFO [gpui_d3d11::directx_devices] Using GPU: Microsoft Basic Render Driver (the software rasterizer, WARP)
record: INFO [gpui_d3d11::directx_devices] Created device with Direct3D 11.1 feature level.
```

No ERROR record and no empty target.

### Task 2 (checkpoint, the coordinator's)

Resume message reply, verbatim: `push onaylandı`. target/vlog/mor-approval.txt (written at 14:35Z, before the push): `reply=push onaylandı`, `translation=push approved`. The coordinator pushed the clone's main as a fast-forward with the gh credential helper (72cf839..9ee4df6, not forced); the remote main and target/vlog/mor-pushed-rev.txt are N = `9ee4df6eeaadf0ab372ac1d546222763875bb971`. The executor pushed nothing. The maintainer also answered the plan's "Please confirm" item 1 on 2026-12-16 with "Yeterli (Önerilen)": the proof level (code reading, structural gates, the fork probe, the new text inside the built Portal and setup; the WARN line itself first seen in the next Windows Sandbox run, Round F UAT) is enough.

### Task 3 (Sucrose tree, two commits)

- `6dc616fa` build(261216-mor): the three patch lines B to N, the D-061 and D-067 comments extended (Dialog parent; WARN and ERROR). Cargo.lock diff against the starting commit `9f7ab27a`: exactly three lines, each `source = "git+https://github.com/Taiizor/gpui-pre?rev=72cf839c0cf7c71a12e766e862d237bf43e3c50f#72cf839c0cf7c71a12e766e862d237bf43e3c50f"` replaced by the same form with 9ee4df6eeaadf0ab372ac1d546222763875bb971.
- `cd31e5eb` docs(261216-mor): two "- Amended 2026-12-16 (261216-mor" lines (D-059 after its Exit bullet, D-067 after its Exit bullet; no existing line changed, +2 -0), docs/GPUI.md (line 7 names the Dialog parent change; the adapter gotcha tells the WARP/WARN/ERROR lines and why gpui_util log_err lines have an empty target), .claude/rules/cargo.md (two changes in gpui-pre-windows src/window.rs).

## Gates (what was run)

- Guard tests (target/vlog/mor-guards.log): the_gpui_pre_d3d11_adapter_fallback_patch_is_in_use, the_adapter_fallback_patch_check_fails_on_an_unpatched_or_split_lock, the_gpui_pre_windows_text_drop_patch_is_in_use, the_text_drop_patch_check_fails_on_an_unpatched_or_split_lock, rtl_the_windows_text_system_wraps_a_sentence_with_its_first_words_on_the_first_line: 5 passed.
- cargo build -p sucrose-portal -p sucrose-setup -j 4: finished. The literal "no adapter can make a Direct3D device, WARP included" is in target/debug/sucrose-portal.exe (1) and target/debug/sucrose-setup.exe (1) (target/vlog/mor-binary-grep.txt).
- cargo fmt --all -- --check: clean. cargo clippy --workspace --all-targets -j 4 -- -D warnings: no warning, no error (target/vlog/mor-clippy.log).
- cargo test --workspace --no-fail-fast -j 4 (target/vlog/mor-ws.log): exit 0, 96 test binaries, 4258 passed, 0 failed, 142 ignored; no FAILED result, no compile error.
- The Task 3 verify script of the plan (approved branch): exit 0.
- `git grep -n 72cf839c -- . ':(exclude).planning'`: apps/sucrose-portal/src/library/drop.rs:428 (the synthetic checker input), docs/DECISIONS.md:475 (D-067's Decision, history) and :479 (the new Amended line), docs/MEASUREMENTS.md:58 (the measured build). Cargo.toml and Cargo.lock name none.

## Only read, not run

- Neither failure branch was provoked on this machine: adapter 0 makes a device, and nothing forces WindowsWindow::new to fail. The WARN line, the ERROR line and the Dialog parent re-enable are proven by the code, the counts in the verify, the probe (no ERROR or empty target on the normal walk) and the strings in the built binaries. The WARN line itself first appears in the next Windows Sandbox run (Round F UAT).
- Sucrose opens no WindowKind::Dialog window, so fix 2 changes no Sucrose behaviour today.
- No window was opened, no app started, no screen capture, no input, no UAC; the maintainer's data and C# install were not touched. No FFI call was added to a Sucrose crate (the one unsafe call is in the fork), so the 20-run loop of note 4 does not apply.

## Deviations from Plan

None - plan executed as written. The probe's test log for the verify is the run without --nocapture (the ok lines need it); the records come from a separate --nocapture run.

## Out-of-scope observation

check_debug_layer_available in gpui-pre-d3d11 (debug builds only) still uses gpui_util log_err on DXGIGetDebugInterface1, so a debug build on a machine without the DXGI debug layer can still log an empty-target ERROR there. Not in release builds and not in the Sandbox logs; left unchanged.

## Names later plans rely on

No new Sucrose public name. Fork names: `DisabledParent` (private, gpui-pre-windows window.rs); fork rev 9ee4df6eeaadf0ab372ac1d546222763875bb971 (the three patch lines). Log lines: WARN target gpui_d3d11::directx_devices "...; trying the next adapter"; ERROR "no adapter can make a Direct3D device, WARP included: ...".

## Threat Flags

None.

## Known Stubs

None.

## Self-Check: PASSED

Commits 6dc616fa and cd31e5eb are on develop-rust above 9f7ab27a; the fork commits 05168c67 and 9ee4df6e are on the remote main; the files named above exist.

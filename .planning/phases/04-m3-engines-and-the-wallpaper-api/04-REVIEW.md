---
phase: 04-m3-engines-and-the-wallpaper-api
reviewed: 2026-12-02T00:00:00Z
depth: standard
files_reviewed: 1
files_reviewed_list:
  - apps/sucrose/src/render.rs
findings:
  critical: 0
  warning: 0
  info: 2
  total: 2
  necessity: 0
status: issues_found
---

# Phase 04: Code Review Report

**Reviewed:** 2026-12-02T00:00:00Z
**Depth:** standard
**Files Reviewed:** 1
**Status:** issues_found

## Summary

Incremental re-review of fix commit 09af7516 (WR-31) in `apps/sucrose/src/render.rs`. The fix is correct and complete for what it claims:

- `needs_reload` compares only `looping`, `stretch` and `hardware_decoding`, the other fields of `PlaybackSettings` being `volume` and `pause`. No field is missed.
- WR-27 holds: a properties-only or theme_dir-only difference is `AlreadyPlaying` and loads nothing.
- WR-29 holds: a looping, stretch or hardware_decoding difference calls `load`, which fails on CEF and WebView2, so the start fails as before.
- Volume on the already-playing path is applied once per engine kind. mpv, GIF and an engine without a controller take `apply_volume` directly. Web, libVLC, Media Foundation and Application controllers (`controls_engine`) get `set_global` in the common tail. `sync.volume` is stored by `apply_volume`, and the controlled path does not read it, so the skipped store there is harmless.
- `played.1` follows `SetVolume` and the already-playing path. `pause_level` is still set before the comparison.
- Test 1 (`a_volume_or_pause_difference_alone_loads_nothing_and_is_remembered`) fails without the fix: the old `played.1 == *settings` made a volume difference a load, and its closure panics. Test 2 is a regression guard that passes both before and after, as intended.

Two minor remarks only. No ledger finding changed shape.

## Info

### IN-49: `played` follows `SetVolume` but not `SetLoop` or `SetStretch`

**File:** `apps/sucrose/src/render.rs:884-888, 1002-1006`
**Issue:** After WR-31, `played.1` holds the values in force for volume only. `SetLoop` and `SetStretch` change the engine live but leave `played.1.looping` and `played.1.stretch` at the start values. A later `LoadSource` for the same source is compared with stale values. The result is a needless reload (an mpv restart, or a failed start and respawn on CEF and WebView2) after the loop or stretch mode was changed live and a Use of the same theme follows. The reverse case, an `AlreadyPlaying` verdict while the engine differs, is only possible if a live call arrives without the persisted setting changing. The mismatch predates WR-31, but the fix now makes the three live-applied settings inconsistent with each other.
**Fix:** Mirror the volume handling in the two arms: `played.1.looping = looping;` after `engine.set_loop`, `played.1.stretch = stretch;` after `engine.set_stretch`. Add a test for it.

### IN-50: Doc comment of `load_in_place` not reflowed; a failed live volume is recorded as in force

**File:** `apps/sucrose/src/render.rs:1036, 1046`
**Issue:** The edited doc line is 170 characters, against `max_width = 120` (rustfmt does not wrap comments, so this passes the gates). Separately, `played.1` is set to the new settings before the caller's `apply_volume` runs. If `engine.set_volume` fails (it only logs a warning), the volume is remembered as applied, and a later `LoadSource` with the same volume neither reloads nor re-applies it. `SetVolume` now behaves the same way. The window is small because the engines' `set_volume` rarely fails.
**Fix:** Reflow the doc comment to 120 columns. Optionally have `apply_volume` return whether the engine took the value and update `played.1.volume` only then.

---

_Reviewed: 2026-12-02T00:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

---
phase: 04
fixed_at: 2026-12-02T00:00:00Z
review_path: .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW.md
iteration: 1
findings_in_scope: 1
fixed: 1
skipped: 0
status: all_fixed
---

# Phase 04: Code Review Fix Report

**Fixed at:** 2026-12-02T00:00:00Z
**Source review:** .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 1
- Fixed: 1
- Skipped: 0

IN-48 is out of scope (fix_scope critical_warning) and remains in REVIEW.md.

## Fixed Issues

### WR-31: A volume-only or pause-only difference in the Hello catch-up now makes a web renderer exit as a failed start (incomplete fix of WR-29)

**Files modified:** `apps/sucrose/src/render.rs`
**Commit:** 09af7516 (fixed: requires human verification, logic change)
**Applied fix:**
- New `needs_reload` decides a reload only on `looping`, `stretch` and `hardware_decoding`; `is_playing` uses it, so a volume and/or pause difference counts as already playing.
- `load_in_place` sets `played.1` to the new settings on that path, so later comparisons use the values in force. `pause_level` is still set before the load.
- New `apply_volume` (shared with `SetVolume`): on the already-playing path a changed volume is applied live to a non-controlled engine (mpv); a controller that carries the volume (web, libVLC) still gets `audio.set_global(settings.volume)` after the load, as before.
- `SetVolume` now updates `played.1.volume`, so `is_playing` no longer compares against the start volume.
- WR-27 and WR-29 behaviour is kept: a properties-only or theme_dir-only difference loads nothing; a looping, stretch or hardware_decoding difference on CEF or WebView2 is still a failed start; a real Use still reloads.

**Tests (apps/sucrose/src/render.rs):**
- `a_volume_or_pause_difference_alone_loads_nothing_and_is_remembered`: load is never called, outcome AlreadyPlaying, `played` holds the new values.
- `a_looping_stretch_or_hardware_decoding_difference_reloads`: each of the three (and a volume plus looping mix) calls load once and is remembered.
- Gates: `cargo fmt --all`, `cargo clippy -p sucrose --all-targets -- -D warnings` clean; `cargo test -p sucrose --bin sucrose`: 697 passed, 0 failed, 2 ignored. Run in the main checkout (no worktree).

---

_Fixed: 2026-12-02T00:00:00Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_

---
phase: 04-m3-engines-and-the-wallpaper-api
reviewed: 2026-12-02T00:00:00Z
depth: standard
files_reviewed: 3
files_reviewed_list:
  - apps/sucrose/src/render.rs
  - crates/sucrose-engine-web/src/pages/PageVolume.js
  - crates/sucrose-engine-web/tests/pages.rs
findings:
  critical: 0
  warning: 1
  info: 1
  total: 2
  necessity: 0
status: issues_found
---

# Phase 04: Code Review Report

**Reviewed:** 2026-12-02T00:00:00Z
**Depth:** standard
**Files Reviewed:** 3
**Status:** issues_found

## Summary

Incremental re-review of the two fix commits after e4187f98: 2431a37d (WR-29, `load_in_place` in render.rs) and f5510aac (WR-30, WeakSet membership and pruning in PageVolume.js), plus their tests. The scope was the diffs, the code they call, and the service side that decides when a `LoadSource` is sent (`hello_catch_up`, `load_slot`, `load_source`, `replace_theme`, `loads_in_place`).

WR-30 is correct. `trackedSet` and `tracked` stay consistent (an element is added to both, only dead references are pruned, and `applyToElement` still runs for every call). `applyToMedia` resets both thresholds, the thresholds cannot drop below `PRUNE_FROM`, and the amortised cost holds. The WR-28 behaviour is unchanged: media is tracked on creation, load, the src/srcObject setters, the media events and in shadow roots.

WR-29 does what its title says, and WR-27 still holds: a properties-only or theme_dir-only difference is not sent to a web renderer (`hello_catch_up` gates it with `loads_in_place`), mpv and libVLC keep playing the same source and apply the new set, and a real Use of a web theme goes through Restart. One regression remains: a settings difference that is only the volume or the pause kind now ends a web renderer.

## Warnings

### WR-31: A volume-only or pause-only difference in the Hello catch-up now makes a web renderer exit as a failed start (incomplete fix of WR-29)

**File:** `apps/sucrose/src/render.rs:881-905` (with `apps/sucrose/src/service.rs:3545-3552` and `apps/sucrose/src/service.rs:4562-4572`)
**Issue:** `load_in_place` treats every difference in `PlaybackSettings` as a reason to call `switch_source`. For CEF and WebView2 that call always returns `Unsupported`, which is now a failed start. `PlaybackSettings` also carries `volume` and `pause`, and neither needs a reload:
- `Fleet::set_sound` rewrites `assignment.settings.volume` for every assignment (saved volume change or a sound rule silencing the wallpapers). If this happens between the Hello reply and the registration of the writer, the `SetVolume` it sends finds no connection, and `hello_catch_up` sees `current.settings != sent.settings` and sends a `LoadSource`.
- A pause-kind change in the stored job has the same shape.

Before WR-29 that `LoadSource` was a no-op for the same page, and the code after it still ran (`audio.set_global(settings.volume)`, `pause_level` is set before the load), so the web renderer took the new volume and stayed up. Now the renderer reports a failure, sets `start_failed` and quits. This costs one unit of the supervisor's restart budget and a visible page reload, and the new volume is never applied by the old renderer. The window is small, but the case is exactly one that the service's catch-up exists to handle. The volume value in `played` is also never updated by `SetVolume`, so `is_playing` compares against the volume at start, not the one in force. The real-Use case is not affected (a web theme goes through Restart).
**Fix:** Decide "needs a reload" on the settings that an engine can only apply by loading (`looping`, `stretch`, `hardware_decoding`), and treat a difference in `volume` and `pause` alone as already playing, since both are applied after the load. For example:
```rust
fn needs_reload(played: &PlaybackSettings, next: &PlaybackSettings) -> bool {
    PlaybackSettings { volume: 0, pause: next.pause, ..*played } != PlaybackSettings { volume: 0, ..*next }
}
// is_playing(played, source, settings) => played.0 == source && !needs_reload(&played.1, settings)
```
Keep `played.1` updated when a load worked (as `load_in_place` does now), and add a test where only `volume` differs and `load` must not be called.

## Info

### IN-48: The WR-30 test asserts source text, not behaviour

**File:** `crates/sucrose-engine-web/tests/pages.rs:669-688`
**Issue:** `the_page_volume_shim_keeps_its_tracking_lists_bounded` only checks that exact lines occur in the shim (for example `tracked = tracked.filter(alive);`) and that `tracked.some(` is gone. It does not prove that a list is bounded, and it fails on a harmless rename or reformat while passing for a prune that never runs (for example one that is placed after an early `return`). It matches the style of the neighbouring shim tests, so it is not a regression, but it is the only evidence for WR-30.
**Fix:** If a JS runtime is available to the test suite, run the shim against a small DOM stub that creates more than `PRUNE_FROM` elements with a fake `WeakRef` whose `deref` returns `undefined`, then assert the lists shrink. Otherwise keep the text checks and say in the doc comment that they pin the structure only.

---

_Reviewed: 2026-12-02T00:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

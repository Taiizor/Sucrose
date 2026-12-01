---
phase: 04-m3-engines-and-the-wallpaper-api
fixed_at: 2026-12-01T23:36:11.652Z
review_path: .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW.md
iteration: 1
findings_in_scope: 2
fixed: 2
skipped: 0
status: all_fixed
---

# Phase 4: Code Review Fix Report

**Fixed at:** 2026-12-01T23:36:11.652Z
**Source review:** .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 2
- Fixed: 2
- Skipped: 0

Out of scope and untouched: IN-47 and every other ledger finding.

## Fixed Issues

### WR-29: A web renderer silently drops a settings difference that the Hello catch-up sends (WR-27 incomplete)

**Files modified:** `apps/sucrose/src/render.rs`
**Commit:** 2431a37d
**Status:** fixed: requires human verification (logic change in the LoadSource handling)
**Applied fix:** `is_unsupported_for_playing_source` and its no-op arm are deleted. The LoadSource decision is now `load_in_place`: the same source with the same settings loads nothing (the WR-27 property-set-only case, which the service already keeps away from web renderers); every other load failure, including Unsupported from CEF or WebView2 for the same source with other settings, is returned and ends the renderer as a failed start, so the respawn plays the stored assignment with the new settings, as before WR-27. `played` is updated only after a load that worked. The live route was not taken: a page cannot take every changed field (hardware decoding) live.
**Tests:** `a_web_engine_told_other_settings_for_its_page_fails_and_keeps_what_it_plays` (Unsupported with the same source and other settings is an error and `played` is unchanged; it fails if the no-op returns), `the_same_source_with_the_same_settings_loads_nothing`, `a_new_source_or_new_settings_load_and_are_remembered_only_when_the_engine_took_them`; the predicate test was replaced. The existing `a_load_source_for_what_plays_is_not_a_reload` and the 04-85, 04-86 and WR-27 tests stay green (`cargo test -p sucrose`: 695 passed, 0 failed, 2 ignored).

### WR-30: The page-volume shim tracks every created media element and shadow root in lists that are never pruned between level changes (WR-28 fix)

**Files modified:** `crates/sucrose-engine-web/src/pages/PageVolume.js`, `crates/sucrose-engine-web/tests/pages.rs`
**Commit:** f5510aac
**Applied fix:** `track()` tests membership through a `WeakSet` (no linear scan). `tracked` and `roots` are filtered of dead weak references once their length passes a limit (256 at first, then twice what was left after the cleaning; `applyToMedia` resets the limits too). WR-28 behaviour (tracking on creation and load, shadow roots) is unchanged.
**Tests:** new `the_page_volume_shim_keeps_its_tracking_lists_bounded` in `crates/sucrose-engine-web/tests/pages.rs` (string checks on the shim, as the other shim tests); `cargo test -p sucrose-engine-web` all green. The three real WebView2 tests (`a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level`, `the_global_volume_reaches_a_theme_with_its_own_properties_on_webview2`, `the_sucrose_volume_of_a_web_theme_without_properties_reaches_the_page_on_webview2`) passed, 3 of 3; output in `target/wr30-webview2-tests.txt`; `tasklist.exe` showed no sucrose.exe or sucrose-portal.exe afterwards.

## Verification

Gates ran in the main checkout (no worktree): `cargo fmt --all`, `cargo clippy -p sucrose --all-targets -- -D warnings` and `-p sucrose-engine-web -p sucrose-engine-webview2`, `cargo test -p sucrose`, `cargo test -p sucrose-engine-web`. Line endings of the touched files stayed LF. No docs touched.

---

_Fixed: 2026-12-01T23:36:11.652Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_

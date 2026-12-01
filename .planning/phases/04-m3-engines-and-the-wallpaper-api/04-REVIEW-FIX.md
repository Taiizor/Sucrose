---
phase: 04-m3-engines-and-the-wallpaper-api
fixed_at: 2026-12-01T23:17:36.181Z
review_path: .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW.md
iteration: 1
findings_in_scope: 2
fixed: 2
skipped: 0
status: all_fixed
---

# Phase 4: Code Review Fix Report

**Fixed at:** 2026-12-01T23:17:36.181Z
**Source review:** .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 2
- Fixed: 2
- Skipped: 0

Verification ran in the main checkout (`use_worktrees` not used; no worktree was created), so the numbers are reproducible from the tree. IN-43..IN-46 are out of scope (`critical_warning`) and untouched.

## Fixed Issues

### WR-27: The Hello catch-up sends `LoadSource` to renderers that cannot load a source in place

**Files modified:** `apps/sucrose/src/service.rs`, `apps/sucrose/src/render.rs`
**Commit:** 916112f3
**Status:** fixed: requires human verification (logic change in a race window)
**Applied fix:** The catch-up decision moved into a pure `hello_catch_up(sent, current)`. A source or settings difference (a Use) still sends `LoadSource`. A properties-only or theme_dir-only difference sends it only when `loads_in_place(sent.engine, current.engine)`, so a CEF or WebView2 renderer is never sent a message it answers with Unsupported. On the renderer side, a `LoadSource` for the source and settings it already plays skips `switch_source` (an mpv or libVLC video is not restarted) and only applies the property set and levels, and Unsupported from `load_source` for the source it already plays is a no-op instead of a failed start. A Use between two mpv or libVLC themes still reloads and applies the new set.
**Tests added:** service `a_properties_only_difference_never_sends_load_source_to_a_web_renderer`, `a_properties_difference_reaches_a_player_and_a_use_reaches_every_engine`, `an_unchanged_assignment_and_a_moved_rectangle_send_the_right_catch_up`; render `a_load_source_for_what_plays_is_not_a_reload`, `unsupported_for_the_playing_source_is_a_no_op_and_for_another_source_a_failure`.
**Tests run:** `cargo clippy -p sucrose --all-targets -- -D warnings` clean; `cargo test -p sucrose --bin sucrose` 693 passed, 0 failed, 2 ignored; the named load_source, working_copy, `a_copy_made_after_the_assignment_reaches_the_next_respawn` and loads_in_place tests pass.

### WR-28: The WebView2 page-volume shim leaves sounds at full level that its tracking does not reach

**Files modified:** `crates/sucrose-engine-web/src/pages/PageVolume.js`, `crates/sucrose-engine-web/tests/pages.rs`, `docs/FEATURES.md`, `docs/DECISIONS.md`
**Commit:** 598dac9b
**Status:** fixed: requires human verification (page script behavior; shadow and detached cases are covered by string checks, not a browser run)
**Applied fix:** Elements are tracked when created or loading: `new Audio()` (patched constructor that still requires `new`), `document.createElement`, `HTMLMediaElement.prototype.load`, the `src` and `srcObject` setters, and `loadstart`/`play`/`playing`/`volumechange` capture listeners on the document and on every shadow root `attachShadow` made (closed ones too, the call returns the root). `applyToMedia` now walks the document, open shadow roots inside it, and the roots recorded from `attachShadow`. Remaining limits recorded in `docs/FEATURES.md` (Global volume row) and a new D-045 amendment in `docs/DECISIONS.md`: a closed shadow root the parser made from markup, a frame that blocks scripts, speech synthesis.
**Tests added:** `the_page_volume_shim_tracks_media_when_it_is_created_or_loads_and_reaches_shadow_roots` in `crates/sucrose-engine-web/tests/pages.rs`.
**Tests run:** `cargo clippy -p sucrose-engine-web --all-targets -- -D warnings` clean; `cargo test -p sucrose-engine-web` all passed (pages.rs 33 passed); script parse check with bun. Real WebView2 tests (output in `target/fix28-webview2.txt`), all 3 passed with ratio 0.30 and every session at level 1.00: `a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level`, `the_global_volume_reaches_a_theme_with_its_own_properties_on_webview2`, `the_sucrose_volume_of_a_web_theme_without_properties_reaches_the_page_on_webview2`. `tasklist.exe` showed no sucrose process afterwards.

---

_Fixed: 2026-12-01T23:17:36.181Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_

---
phase: 04-m3-engines-and-the-wallpaper-api
reviewed: 2026-12-02T00:00:00Z
depth: standard
files_reviewed: 36
files_reviewed_list:
  - apps/sucrose-portal/Cargo.toml
  - apps/sucrose-portal/src/ipc.rs
  - apps/sucrose/src/render.rs
  - apps/sucrose/src/render/audio.rs
  - apps/sucrose/src/service.rs
  - apps/sucrose/tests/common/mod.rs
  - apps/sucrose/tests/engines.rs
  - apps/sucrose/tests/fixtures/web-themes/tone-frame/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/tone-frame/frame.html
  - apps/sucrose/tests/fixtures/web-themes/tone-frame/index.html
  - apps/sucrose/tests/portal.rs
  - crates/sucrose-engine-mf/src/lib.rs
  - crates/sucrose-engine-mf/src/output.rs
  - crates/sucrose-engine-mf/src/player.rs
  - crates/sucrose-engine-mf/src/vblank.rs
  - crates/sucrose-engine-mf/tests/stretch.rs
  - crates/sucrose-engine-mpv/src/engine.rs
  - crates/sucrose-engine-mpv/src/properties.rs
  - crates/sucrose-engine-mpv/tests/deny_list.rs
  - crates/sucrose-engine-mpv/tests/options.rs
  - crates/sucrose-engine-mpv/tests/properties.rs
  - crates/sucrose-engine-vlc/src/engine.rs
  - crates/sucrose-engine-vlc/src/properties.rs
  - crates/sucrose-engine-vlc/tests/player.rs
  - crates/sucrose-engine-vlc/tests/properties.rs
  - crates/sucrose-engine-web/src/pages.rs
  - crates/sucrose-engine-web/src/pages/PageVolume.js
  - crates/sucrose-engine-web/tests/pages.rs
  - crates/sucrose-engine-webview2/src/engine.rs
  - crates/sucrose-engine-webview2/src/host.rs
  - crates/sucrose-engine/src/engine.rs
  - crates/sucrose-ipc/src/portal.rs
  - crates/sucrose-ipc/src/protocol.rs
  - crates/sucrose-platform/src/input.rs
  - crates/sucrose-platform/src/lib.rs
  - crates/sucrose-platform/src/os_windows.rs
findings:
  critical: 0
  warning: 2
  info: 4
  total: 6
  necessity: 1
status: issues_found
---

# Phase 04: Code Review Report (gap-closure round, plans 04-84..04-91)

**Reviewed:** 2026-12-02
**Depth:** standard
**Files Reviewed:** 36
**Status:** issues_found

## Summary

Incremental re-review of the changed hunks since b5587187 and the code they call. Nothing was built or run. The review covered the working-copy refresh (WR-01), the `LoadSource` extension and `apply_theme_set` for mpv and libVLC, the bounded vertical-blank wait, the WebView2 page-volume shim and its Rust side, the `PortalRequest::kind()` log redaction, the deny-list growth, the Windows `embed_application` capability and the new tests. The implementations follow their plans. The new wire fields are covered by PROTOCOL_VERSION 17 and the round-trip tests. I found no critical issue.

Two warnings. One is a regression in the Hello catch-up path: it now sends `LoadSource` to renderers that cannot load in place. The other is a set of gaps in the page-volume shim: some sounds still play at full volume, now that the audio sessions are no longer lowered. Four info items follow.

The open ledger findings were not re-reported. None of them was made worse or changed shape by this round.

## Resolved since the last review

- CR-01: `PortalRequest::kind()` is the only part of a request the portal's log lines print (`apps/sucrose-portal/src/ipc.rs`). The three drop paths are covered by value-independence tests. No other `?request` or `{request:?}` log site remains in the portal, the service or the IPC crate.
- WR-01: `Fleet::refresh_working_copies` runs after every property request except `ChangeProperty`, after a successful timer flush, and before each respawn path (`restart_after`, `respawn_closed`, `shell_restarted`, `revive_stopped`, the stopped-slot revival). The catch-up condition in `read_connection` also compares the new fields.
- WR-16: the mpv deny list grew to the aliases and file-path options, and `tests/deny_list.rs` sweeps the pinned libmpv's option list.

## Warnings

### WR-27: The Hello catch-up sends `LoadSource` to renderers that cannot load a source in place

**File:** `apps/sucrose/src/service.rs:3604-3620` (with `apps/sucrose/src/render.rs:867-885`, `crates/sucrose-engine-cef/src/engine.rs:463`, `crates/sucrose-engine-webview2/src/engine.rs:501`)
**Issue:** Plan 04-85 added `current.properties != sent.properties || current.theme_dir != sent.theme_dir` to the "a Use came in the same gap" test in `read_connection`. A working copy can now appear or vanish between the Hello reply and the writer registration. The editor's first flush does this, and `refresh_working_copies` makes the stored assignment follow within one loop turn. In that case the service sends a `LoadSource` with the unchanged source. CEF and WebView2 renderers answer `Engine::load_source` with `EngineError::Unsupported` (they are restarted on a Use and never load in place). `wait_for_close` turns that error into `report_failure` and returns, so the renderer exits as a failed start and the supervisor spends restart budget. Before this round only `source` or `settings` could differ, and only a Use changes those. A Use also takes the restart path for these engines, which closes the renderer instead. The window is narrow, but the trigger (the first edit of a Web theme's properties while a renderer starts) is an ordinary action. For mpv and libVLC the same message reloads the identical file from the start (a visible restart) just because a copy appeared.
**Fix:** Do not use the video `LoadSource` for a properties-only difference. Either gate the new comparison on the engine loading in place (reuse `loads_in_place` with the job's engine), or send a separate message for a properties change that only engines with `apply_theme_set` act on. As a minimum, have the renderer treat `Unsupported` from `load_source` with a source equal to the one it plays as a no-op:
```rust
if current.source != sent.source || current.settings != sent.settings {
    send_to(renderers, slot, &ToRenderer::LoadSource { /* as now */ });
}
// properties/theme_dir differences: only for a slot whose engine loads in place
```

### WR-28: The WebView2 page-volume shim leaves sounds at full level that its tracking does not reach

**File:** `crates/sucrose-engine-web/src/pages/PageVolume.js:72-123`
**Issue:** Since 04-89 the session level of a WebView2 theme page stays at 1.0, so the wallpaper volume (the global volume times the set's volume) only reaches the page through this script. The script scales an `HTMLMediaElement` only when the element is tracked. An element is tracked when its `volume` setter is called, when `play()` is called, or when a `play` or `playing` event reaches a capture listener on `document`. `applyToMedia` then finds elements with `document.querySelectorAll('audio,video')`, which does not enter shadow roots. Three paths are therefore unscaled:
- An element in a shadow tree that starts with the `autoplay` attribute. `play` is not a composed event, so it never reaches the document's capture listener.
- A detached element (`new Audio(src)` with `autoplay = true`) that nothing calls `play()` on.
- A document or frame that blocks scripts (a sandboxed iframe).

`speechSynthesis` output is also unscaled, because it is neither an element nor Web Audio. All of these now play at full level whatever the user set. Before 04-89 the session level covered them. Global volume 0 and a muted set stay silent through the page mute, so the gap affects partial levels only.
**Fix:** Track elements when they are created or loaded rather than when they play. Hook `HTMLMediaElement.prototype.load` and the `src`/`srcObject` setters, or listen to `loadstart` and `volumechange` on `document` with capture. Pierce open shadow roots in `applyToMedia`. If the remaining gaps (sandboxed frames, speech synthesis) are accepted, record them in `docs/FEATURES.md` with the D-045 amendment.

## Info

### IN-43: Already-defended-elsewhere: `unsafe impl Send` wrapper for a type that is already `Send`

**File:** `crates/sucrose-engine-mf/src/output.rs:279-283`
**Category:** necessity
**Issue:** `SendOutput` and its `unsafe impl Send` exist to move an `IDXGIOutput` to the helper thread. The pinned `windows` 0.62.2 already declares `unsafe impl Send for IDXGIOutput {}` (`windows-0.62.2/src/Windows/Win32/Graphics/Dxgi/mod.rs:4176`), so the closure in `wait_for_vblank` is `Send` without the wrapper. The proof is in the vendored crate, not in this repository, so this is Info. The wrapper adds an `unsafe` block that D-011 and `clippy::undocumented_unsafe_blocks` have to keep justifying.
**Fix:** Capture the `IDXGIOutput` directly in the closure and delete `SendOutput`. Keep the `// SAFETY:` note on the `WaitForVBlank` call.

### IN-44: libVLC reads the new theme's property file twice for one `LoadSource`

**File:** `apps/sucrose/src/render.rs:893-900` and `crates/sucrose-engine-vlc/src/engine.rs:188-205`
**Issue:** The renderer calls `start_set` to get the volume and mute for `replace_set_levels`. `apply_theme_set` then calls `start_set_reporting` for the picture controls and the speed. Both read and parse the same working copy. If the editor writes the copy between the two reads, the session level and the picture come from different versions of the set. A broken file logs its warning twice.
**Fix:** Read the set once. Give `apply_theme_set` a result that carries the levels, or add an engine call that returns `(volume, muted)` of the set it applied, and feed that to `replace_set_levels`.

### IN-45: mpv `replace_set` cannot put back a name written with a list suffix

**File:** `crates/sucrose-engine-mpv/src/properties.rs:425-460`
**Issue:** `written` is keyed by the name exactly as the set wrote it, and the earlier value is read with `sink.get(name)`. A key such as `volume-max-add` or `x-toggle` is a write form, not a readable property. `get` returns `None`, so on the next replacement the name is logged as "no earlier value to put back" and dropped, and the changed value stays for the rest of the run. The `PropertySink::get` doc says nothing is put back when the player cannot say, but the suffix case is not mentioned. I did not find a built-in key with a suffix, so the impact is limited to themes that use one.
**Fix:** Record and restore under the base name that `is_refused` already computes (strip `options/` and the list suffix), or refuse list-suffix writes in a set.

### IN-46: Docs of `refresh_working_copies` and its call sites claim more than the code does

**File:** `apps/sucrose/src/service.rs:5270-5280` and the doc of `Job::properties`
**Issue:** The doc says "a slot without a job and an assignment of a theme whose engine has no set keep what they have". The code writes `job.working_copy()` for every slot that has a job, so a theme without a set gets `None`, not what the assignment had. The `Job::properties` doc says the refresh runs "right before every respawn". For `restart_after` it runs when the restart is decided, before the supervisor's delay. A later copy write is still caught, because the flush path refreshes too. Neither point causes wrong behavior today. They can mislead the next change to the refresh.
**Fix:** Reword both comments to match: only a slot with no job is left alone, and `restart_after` refreshes at decision time, with the flush and request paths covering later writes.

---

_Reviewed: 2026-12-02_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_

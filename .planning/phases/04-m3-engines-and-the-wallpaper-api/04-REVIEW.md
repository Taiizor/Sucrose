---
phase: 04-m3-engines-and-the-wallpaper-api
reviewed: 2026-12-01T18:21:14Z
depth: standard
files_reviewed: 287
files_reviewed_list:
  - apps/sucrose/src/service.rs
  - apps/sucrose/src/service/properties.rs
  - apps/sucrose/Cargo.toml
  - apps/sucrose/build.rs
  - apps/sucrose/src/data_hub.rs
  - apps/sucrose/src/engines.rs
  - apps/sucrose/src/fullscreen.rs
  - apps/sucrose/src/governor.rs
  - apps/sucrose/src/install.rs
  - apps/sucrose/src/main.rs
  - apps/sucrose/src/placement.rs
  - apps/sucrose/src/portal_link.rs
  - apps/sucrose/src/render.rs
  - apps/sucrose/src/render/app.rs
  - apps/sucrose/src/render/audio.rs
  - apps/sucrose/src/render/heavy.rs
  - apps/sucrose/src/settings_host.rs
  - apps/sucrose/src/signals.rs
  - apps/sucrose/src/sound.rs
  - apps/sucrose/src/topology.rs
  - apps/sucrose/tests/common/mod.rs
  - apps/sucrose/tests/engines.rs
  - apps/sucrose/tests/fixtures/web-themes/all-controls/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/all-controls/SucroseProperties.json
  - apps/sucrose/tests/fixtures/web-themes/all-controls/index.html
  - apps/sucrose/tests/fixtures/web-themes/audio/SucroseCompatible.json
  - apps/sucrose/tests/fixtures/web-themes/audio/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/audio/index.html
  - apps/sucrose/tests/fixtures/web-themes/calls/SucroseCompatible.json
  - apps/sucrose/tests/fixtures/web-themes/calls/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/calls/SucroseProperties.json
  - apps/sucrose/tests/fixtures/web-themes/calls/index.html
  - apps/sucrose/tests/fixtures/web-themes/certs/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/certs/index.html
  - apps/sucrose/tests/fixtures/web-themes/hello/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/hello/index.html
  - apps/sucrose/tests/fixtures/web-themes/input/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/input/index.html
  - apps/sucrose/tests/fixtures/web-themes/seek/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/seek/index.html
  - apps/sucrose/tests/fixtures/web-themes/storage/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/storage/index.html
  - apps/sucrose/tests/fixtures/web-themes/sync/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/sync/index.html
  - apps/sucrose/tests/fixtures/web-themes/system-data/SucroseCompatible.json
  - apps/sucrose/tests/fixtures/web-themes/system-data/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/system-data/index.html
  - apps/sucrose/tests/fixtures/web-themes/tone-props/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/tone-props/SucroseProperties.json
  - apps/sucrose/tests/fixtures/web-themes/tone-props/index.html
  - apps/sucrose/tests/fixtures/web-themes/tone/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/tone/index.html
  - apps/sucrose/tests/fixtures/web-themes/traversal/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/traversal/index.html
  - apps/sucrose/tests/fixtures/web-themes/url-input/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/url/SucroseInfo.json
  - apps/sucrose/tests/fixtures/web-themes/youtube/SucroseInfo.json
  - apps/sucrose/tests/portal.rs
  - apps/sucrose-portal/locales/legacy.en.yml
  - apps/sucrose-portal/locales/sucrose.en.yml
  - apps/sucrose-portal/src/app.rs
  - apps/sucrose-portal/src/app/editor.rs
  - apps/sucrose-portal/src/app/editor/controls.rs
  - apps/sucrose-portal/src/assets.rs
  - apps/sucrose-portal/src/banner.rs
  - apps/sucrose-portal/src/dialogs/display.rs
  - apps/sucrose-portal/src/dialogs/install.rs
  - apps/sucrose-portal/src/dialogs/mod.rs
  - apps/sucrose-portal/src/dialogs/restart.rs
  - apps/sucrose-portal/src/header.rs
  - apps/sucrose-portal/src/i18n.rs
  - apps/sucrose-portal/src/ipc.rs
  - apps/sucrose-portal/src/library/card.rs
  - apps/sucrose-portal/src/library/mod.rs
  - apps/sucrose-portal/src/main.rs
  - apps/sucrose-portal/src/settings/arguments.rs
  - apps/sucrose-portal/src/settings/general.rs
  - apps/sucrose-portal/src/settings/mod.rs
  - apps/sucrose-portal/src/settings/other.rs
  - apps/sucrose-portal/src/settings/performance.rs
  - apps/sucrose-portal/src/settings/personal.rs
  - apps/sucrose-portal/src/settings/row.rs
  - apps/sucrose-portal/src/settings/wallpaper.rs
  - apps/sucrose-portal/src/theme.rs
  - apps/sucrose-portal/src/toast.rs
  - apps/sucrose-portal/themes/sucrose.json
  - crates/sucrose-engine-cef/Cargo.toml
  - crates/sucrose-engine-cef/build.rs
  - crates/sucrose-engine-cef/src/browser.rs
  - crates/sucrose-engine-cef/src/engine.rs
  - crates/sucrose-engine-cef/src/lib.rs
  - crates/sucrose-engine-cef/src/scheme.rs
  - crates/sucrose-engine-web/Cargo.toml
  - crates/sucrose-engine-web/src/args.rs
  - crates/sucrose-engine-web/src/js.rs
  - crates/sucrose-engine-web/src/keys.rs
  - crates/sucrose-engine-web/src/lib.rs
  - crates/sucrose-engine-web/src/mime.rs
  - crates/sucrose-engine-web/src/moves.rs
  - crates/sucrose-engine-web/src/origin.rs
  - crates/sucrose-engine-web/src/page.rs
  - crates/sucrose-engine-web/src/pages.rs
  - crates/sucrose-engine-web/src/pages/GifContent.html
  - crates/sucrose-engine-web/src/pages/VideoContent.html
  - crates/sucrose-engine-web/src/pages/YouTubeContent.html
  - crates/sucrose-engine-web/src/pages/properties-cef.json
  - crates/sucrose-engine-web/src/pages/properties-sucrose.json
  - crates/sucrose-engine-web/src/pages/properties-webview.json
  - crates/sucrose-engine-web/src/pause.rs
  - crates/sucrose-engine-web/src/profile.rs
  - crates/sucrose-engine-web/src/serve.rs
  - crates/sucrose-engine-web/src/youtube.rs
  - crates/sucrose-engine-web/tests/args.rs
  - crates/sucrose-engine-web/tests/js.rs
  - crates/sucrose-engine-web/tests/keys.rs
  - crates/sucrose-engine-web/tests/origin.rs
  - crates/sucrose-engine-web/tests/page.rs
  - crates/sucrose-engine-web/tests/pages.rs
  - crates/sucrose-engine-web/tests/profile.rs
  - crates/sucrose-engine-web/tests/serve.rs
  - crates/sucrose-engine-web/tests/youtube.rs
  - crates/sucrose-engine-webview2/Cargo.toml
  - crates/sucrose-engine-webview2/src/engine.rs
  - crates/sucrose-engine-webview2/src/host.rs
  - crates/sucrose-engine-webview2/src/lib.rs
  - crates/sucrose-engine/Cargo.toml
  - crates/sucrose-engine/src/choice.rs
  - crates/sucrose-engine/src/engine.rs
  - crates/sucrose-engine/src/fit.rs
  - crates/sucrose-engine/src/lib.rs
  - crates/sucrose-engine/src/prereq.rs
  - crates/sucrose-engine/src/sync.rs
  - crates/sucrose-engine-gif/Cargo.toml
  - crates/sucrose-engine-gif/src/decode.rs
  - crates/sucrose-engine-gif/src/engine.rs
  - crates/sucrose-engine-gif/src/fit.rs
  - crates/sucrose-engine-gif/src/lib.rs
  - crates/sucrose-engine-gif/src/present.rs
  - crates/sucrose-engine-gif/tests/formats.rs
  - crates/sucrose-engine-mf/Cargo.toml
  - crates/sucrose-engine-mf/src/engine.rs
  - crates/sucrose-engine-mf/src/lib.rs
  - crates/sucrose-engine-mf/src/output.rs
  - crates/sucrose-engine-mf/src/player.rs
  - crates/sucrose-engine-mf/tests/stretch.rs
  - crates/sucrose-engine-mpv/Cargo.toml
  - crates/sucrose-engine-mpv/src/config.rs
  - crates/sucrose-engine-mpv/src/engine.rs
  - crates/sucrose-engine-mpv/src/lib.rs
  - crates/sucrose-engine-mpv/src/player.rs
  - crates/sucrose-engine-mpv/src/properties-mpv.json
  - crates/sucrose-engine-mpv/src/properties.rs
  - crates/sucrose-engine-mpv/tests/options.rs
  - crates/sucrose-engine-mpv/tests/properties.rs
  - crates/sucrose-engine-vlc/Cargo.toml
  - crates/sucrose-engine-vlc/src/engine.rs
  - crates/sucrose-engine-vlc/src/lib.rs
  - crates/sucrose-engine-vlc/src/loader.rs
  - crates/sucrose-engine-vlc/src/options.rs
  - crates/sucrose-engine-vlc/src/player.rs
  - crates/sucrose-engine-vlc/src/properties-vlc.json
  - crates/sucrose-engine-vlc/src/properties.rs
  - crates/sucrose-engine-vlc/src/sys.rs
  - crates/sucrose-engine-vlc/tests/load.rs
  - crates/sucrose-engine-vlc/tests/player.rs
  - crates/sucrose-engine-vlc/tests/properties.rs
  - xtask/Cargo.toml
  - xtask/engines.toml
  - xtask/src/audio_probe.rs
  - xtask/src/bindgen_mpv.rs
  - xtask/src/bindgen_vlc.rs
  - xtask/src/fetch_engines.rs
  - xtask/src/localize.rs
  - xtask/src/main.rs
  - xtask/src/measure.rs
  - xtask/src/media.rs
  - xtask/src/synth_library.rs
  - crates/sucrose-config/src/model.rs
  - crates/sucrose-config/tests/migrate.rs
  - crates/sucrose-core/src/compatible.rs
  - crates/sucrose-core/src/lib.rs
  - crates/sucrose-core/src/paths.rs
  - crates/sucrose-core/src/process_lists.rs
  - crates/sucrose-core/src/properties.rs
  - crates/sucrose-core/src/settings.rs
  - crates/sucrose-core/src/theme.rs
  - crates/sucrose-core/tests/compatible.rs
  - crates/sucrose-core/tests/fixtures/compatible/1.real.json
  - crates/sucrose-core/tests/fixtures/compatible/bing-wallpaper-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/empty.json
  - crates/sucrose-core/tests/fixtures/compatible/fluid-simulation-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/living-room-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/lorem-picsum-wallpaper-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/media-parallax-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/music-tunnel-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/neo-matrix-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/neomorphic-music-player-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/ray-music-visualizer-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/simple-system-1.showcase.json
  - crates/sucrose-core/tests/fixtures/compatible/unknown-key.json
  - crates/sucrose-core/tests/fixtures/properties/1.real.json
  - crates/sucrose-core/tests/fixtures/properties/2.real.json
  - crates/sucrose-core/tests/fixtures/properties/3.real.json
  - crates/sucrose-core/tests/fixtures/properties/4.real.json
  - crates/sucrose-core/tests/fixtures/properties/5.real.json
  - crates/sucrose-core/tests/fixtures/properties/6.real.json
  - crates/sucrose-core/tests/fixtures/properties/7.real.json
  - crates/sucrose-core/tests/fixtures/properties/all-controls.json
  - crates/sucrose-core/tests/fixtures/properties/all-types.json
  - crates/sucrose-core/tests/fixtures/properties/alves-town-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/empty-list.json
  - crates/sucrose-core/tests/fixtures/properties/fluid-simulation-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/living-room-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/lorem-picsum-wallpaper-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/media-parallax-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/music-tunnel-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/neo-matrix-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/neomorphic-music-player-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/not-json.json
  - crates/sucrose-core/tests/fixtures/properties/rainy-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/ray-music-visualizer-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/sky-series-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/sliding-clock-black-white-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/triangles-and-light-1.showcase.json
  - crates/sucrose-core/tests/fixtures/properties/unknown-type.json
  - crates/sucrose-core/tests/properties.rs
  - crates/sucrose-core/tests/theme.rs
  - crates/sucrose-ipc/Cargo.toml
  - crates/sucrose-ipc/src/blob.rs
  - crates/sucrose-ipc/src/frame.rs
  - crates/sucrose-ipc/src/lib.rs
  - crates/sucrose-ipc/src/portal.rs
  - crates/sucrose-ipc/src/protocol.rs
  - .cargo/config.toml
  - .claude/rules/cargo.md
  - .claude/rules/platform-ffi.md
  - .github/workflows/rust.yml
  - CLAUDE.md
  - Cargo.toml
  - crates/sucrose-platform/Cargo.toml
  - crates/sucrose-platform/examples/app_wallpaper.rs
  - crates/sucrose-platform/src/app.rs
  - crates/sucrose-platform/src/audio.rs
  - crates/sucrose-platform/src/geometry.rs
  - crates/sucrose-platform/src/input.rs
  - crates/sucrose-platform/src/lib.rs
  - crates/sucrose-platform/src/os_linux.rs
  - crates/sucrose-platform/src/os_macos.rs
  - crates/sucrose-platform/src/os_windows.rs
  - crates/sucrose-platform/src/os_windows/app.rs
  - crates/sucrose-platform/src/os_windows/audio_session.rs
  - crates/sucrose-platform/src/os_windows/display.rs
  - crates/sucrose-platform/src/os_windows/event_loop.rs
  - crates/sucrose-platform/src/os_windows/gpu.rs
  - crates/sucrose-platform/src/os_windows/installer.rs
  - crates/sucrose-platform/src/os_windows/prereq.rs
  - crates/sucrose-platform/src/os_windows/raw_input.rs
  - crates/sucrose-platform/src/os_windows/session.rs
  - crates/sucrose-platform/src/os_windows/surface.rs
  - crates/sucrose-platform/src/os_windows/tray.rs
  - crates/sucrose-platform/src/os_windows/trust.rs
  - crates/sucrose-platform/src/unsupported.rs
  - crates/sucrose-platform/tests/display.rs
  - crates/sucrose-platform/tests/trust.rs
  - crates/sucrose-sysinfo/Cargo.toml
  - crates/sucrose-sysinfo/src/audio.rs
  - crates/sucrose-sysinfo/src/date.rs
  - crates/sucrose-sysinfo/src/graphic.rs
  - crates/sucrose-sysinfo/src/lib.rs
  - crates/sucrose-sysinfo/src/media.rs
  - crates/sucrose-sysinfo/src/memory.rs
  - crates/sucrose-sysinfo/src/network.rs
  - crates/sucrose-sysinfo/src/power.rs
  - crates/sucrose-sysinfo/src/process_watch.rs
  - crates/sucrose-sysinfo/src/processor.rs
  - crates/sucrose-sysinfo/src/storage.rs
  - crates/sucrose-sysinfo/src/storage_units.rs
  - crates/sucrose-sysinfo/src/visualizer.rs
  - crates/sucrose-sysinfo/src/wmi_info.rs
  - crates/sucrose-sysinfo/tests/payload.rs
  - crates/sucrose-sysinfo/tests/process_trace.rs
  - crates/sucrose-sysinfo/tests/visualizer.rs
  - docs/ARCHITECTURE.md
  - docs/DECISIONS.md
  - docs/FEATURES.md
  - docs/GPUI.md
  - docs/MEASUREMENTS.md
findings:
  critical: 2
  warning: 26
  info: 42
  total: 70
  necessity: 3
status: issues_found
---

# Phase 4: Code Review Report

**Reviewed:** 2026-12-01T18:21:14Z
**Depth:** standard
**Files Reviewed:** 287 (test fixtures under apps/sucrose/tests/fixtures and crates/sucrose-core/tests/fixtures were skimmed, not read line by line; the phase's SUMMARY key-files plus the evaluation scope of its task commits, without binary fixtures and Cargo.lock; diff base 1c56abfb)
**Status:** issues_found

## Summary

The Phase 04 scope (287 source files, about 145,000 lines) was too large for one reviewer, so the maintainer chose seven parallel `gsd-code-reviewer` passes at standard depth, one per area, each focused on `git diff 1c56abfb..HEAD` of its files. This report merges the seven partial reports; finding ids were renumbered across the phase (the original slice id is noted under each finding). Necessity was assessed by every slice except G2.

Totals: 2 critical, 26 warning, 42 info (3 of them necessity findings).

Overlap with the security audit (04-SECURITY.md, run in the same gate): CR-01 is the same defect as T-04-115 and T-04-105, and the mpv deny-list warning from slice G5 is the same defect as T-04-110.

### Slice G1: the service core: apps/sucrose/src/service.rs and apps/sucrose/src/service/* (2 files)

Reviewed the non-test code of service.rs (lines 1-6700; the 5200 test lines were skimmed only) and all of properties.rs. The property host itself (atomic writes, debounce, plain_name checks, canonical-path guard for file dropdowns, value-only merge) is sound. The defects are in how the service wires it to the renderers: a stale working-copy path in stored assignments, unchecked frame sizes on the new ApplyProperty path, a partial-failure restart loop, and a few robustness and necessity items. No Critical issues found.

### Slice G2: the rest of the sucrose app (renderer, governor, signals, placement, data hub, engines selection, settings host) and its integration tests (22 files)

Slice G2 is the rest of the sucrose app (governor, fullscreen rule, signals worker, sound rules, placement, topology, data hub, engine report, settings host, install, portal link, the renderer and its audio and Heavy-pause parts) plus its integration tests and web-theme fixtures. The non-test source was read in full; the integration tests were read for reliability, the fixtures only skimmed (they are inert test pages). The pure state machines (governor, debounce, topology, placement, sound) hold up against the edge cases I traced (zero thresholds, unread signals, reconfigure while active, simultaneous completion, slot reuse, truncated ids). The installer path (HTTPS only, size cap, Authenticode check before run, private folder removed on every path) is sound. No Critical issue was found. The findings are a lost-request race in the Heavy pause, a service-main-thread stall risk in the data hub, tests that play real wallpapers in the default test run, and small robustness gaps.

The necessity category (#4100) was not assessed in this pass (necessity-review.md was not loaded), so no `necessity:` count is given.

### Slice G3: the Portal UI (GPUI) in apps/sucrose-portal (28 files)

Slice G3 is the GPUI Portal in `apps/sucrose-portal` (28 files, about 21k lines, of which roughly 12k are production code). New files were read whole outside their `#[cfg(test)]` modules; changed files were read through `git diff 1c56abfb..HEAD` plus the surrounding code. `src/close.rs` (new in the phase, not in the file list) was also read; no findings. A script checked every localization key literal used in the Portal against `legacy.en.yml` and `sucrose.en.yml` (all resolve) and every `tr_with` call against the `%{...}` placeholders of its string (all match). There is no `unwrap`/`expect`/`println!` in production code of these files, and no `unsafe`.

The structure is sound (pure models such as `DisplayModel`, `ArgumentsDraft` and `affected_engines` are separated from the views, and the UI sends requests and shows only broadcasts). The defects are concentrated at the edges where the link to the service drops or loses a request, one logging path that exposes a password, and one text-field behavior in the properties editor. Necessity assessment (`necessity-review.md` read): no findings.

### Slice G4: the engine trait crate and the web engines (sucrose-engine, sucrose-engine-web, sucrose-engine-cef, sucrose-engine-webview2) (46 files)

Slice G4 is the engine trait crate and the three web crates: `sucrose-engine`, `sucrose-engine-web`, `sucrose-engine-cef`, `sucrose-engine-webview2`. All 46 files are new since the diff base and were read whole, except the test modules inside the CEF/WebView2 sources and the test files under `crates/sucrose-engine-web/tests/` (skimmed only). The necessity rubric was read; no necessity finding stands (the double-decode guard in `origin::resolve` is a deliberate defense layer on a trust boundary, so it is reported as a plain defect, IN-15).

The security core holds up. `origin::resolve` decodes once, refuses NUL, backslash, colon, UNC, dot segments, over-long paths and anything whose canonical path leaves the canonical root; `origin::url_path` rejects look-alike hosts; `youtube::https_host` handles `@`, backslash and port tricks; the CEF and WebView2 adapters stream only what `serve::plan` decides. Every unsafe block that was read has a `// SAFETY:` comment. No Critical issue was found.

The two Warnings are robustness and privacy defects that are provable from the code: a lossy command queue that can drop a Resume or a Mute for good, and a log line that writes the full page address (path and query) of a URL wallpaper at info level. The Info items are small edge cases, one dead public function and duplicated pump code.

Not re-reported (already tracked): T-04-179/FLAG-04-82, F6, COVERAGE.md SetMuted row, placement height 1032 vs 1080, 04-75 gap, D13 duplicate mousedown, Media Foundation lost-device test. The Accepted decisions D-017/D-021 (legacy Chromium switches such as `no-sandbox`, `disable-web-security`, `remote-allow-origins=*` stay user-controlled) were not treated as defects.

### Slice G5: the native video/GIF engines (sucrose-engine-mpv, -vlc, -mf, -gif) and xtask (45 files)

Reviewed the native video and GIF engines (sucrose-engine-mpv, -vlc, -mf, -gif) and xtask. The unsafe code is small, every block has a SAFETY comment, and the archive extraction in `fetch_engines.rs` (tar.bz2 and 7z, staging folder, top-folder check, link refusal, hash before open, PE export reader with checked arithmetic) held up against every hostile input I traced. No Critical issue was found. The four warnings are: an incomplete deny-list for theme-written mpv properties, a Media Foundation `load` that ignores the pause state, a surface-thread block on the libVLC state mutex, and a GIF memory bound that is not the one the docs claim. Files read in full: gif decode/engine/present, vlc loader/options/engine/player/properties/vlccore, mf engine/player (to the render loop), mf output (first half), mpv engine/properties, fetch_engines (diff plus download path), bindgen_vlc, main. Skimmed: vlc sys.rs (generated), mf output second half, xtask measure.rs and synth_library.rs (only guard and process-spawn paths), tests (only for reliability). Test files are consistent: the real-libVLC tests are `#[ignore]`d and Windows-gated.

### Slice G6: sucrose-core (themes, library, properties), sucrose-config and sucrose-ipc (20 files)

Reviewed sucrose-core (theme gate, properties, compatible, process lists, rule conditions, paths), sucrose-config (display assignments, new Engine keys) and sucrose-ipc (blob reassembly, protocol, portal messages). The new theme-source gate (`verified_address`, `checked_youtube_ids`) holds up: every non-http(s) scheme, hostless address, whitespace and control character is refused, and the YouTube ids are restricted to `[A-Za-z0-9_-]{1,64}` before the embed page is built from them. The wire enums stayed append-only (the git diff shows only the intended `NotVideo` -> `TypeNotPlayable` rename at the same index), protocol versions were bumped for the struct changes, the blob reassembler is bounded (one blob, 2 MiB, 5 s, 48 KiB per chunk), and no secrets or personal data are in the fixtures. No critical issues. Two warnings: one validation rule that is stricter than the gate it protects and so silently deletes valid per-monitor assignments, and one frame-size guarantee that is not enforced for the Adapters event.

### Slice G7: sucrose-platform, sucrose-sysinfo, workspace config, CI and docs (54 files)

Reviewed sucrose-platform (Windows event loop, raw input, session, display, audio sessions, trust, installer, prereq, application embedder, held frame in the surface), sucrose-sysinfo (all providers, visualizer, WASAPI capture, GSMTC media, PDH, WMI, ICMP), workspace config, CI and docs. The unsafe code is generally careful: every block has a SAFETY comment, handles are closed on all paths, buffers are aligned, and the pure logic (descendants, choose, edid_key, storage units, power flags) is well tested. The Authenticode check fails closed and compares the exact signer name plus the Microsoft root policy.

The main concern is one privacy/security default: raw keyboard input of every application is forwarded to Web and URL pages. The rest are robustness defects (a possible permanent block in Drop, a timeout that is defeated by a join, a verify-then-run gap, a display-id lookup that gives up at the first bad path, missing CI timeouts) and small doc or test inconsistencies. No necessity findings.

## Critical Issues

### CR-01: Dropped requests are logged with their full Debug payload, which includes passwordbox values

**File:** `apps/sucrose-portal/src/ipc.rs:155`, `apps/sucrose-portal/src/ipc.rs:157`, `apps/sucrose-portal/src/ipc.rs:191`
**Issue:** `ServiceLink::send` and the writer thread log `tracing::warn!(?request, ...)` when the queue is full, the writer is gone, or (line 191) "the service is not connected, request dropped". `PortalRequest` derives `Debug` (`crates/sucrose-ipc/src/portal.rs`), so `PortalRequest::ChangeProperty { control, .. }` is printed whole. The properties editor sends the whole control as JSON text (`app/editor/controls.rs:372`, `send_value`), and for a `Passwordbox` that text contains the typed password in clear (`{"type":"passwordbox","value":"<password>"}`). Reproduction: open the editor on a theme with a passwordbox while the service is disconnected (Lost or Failed banner), type a value and press Enter or leave the field; the password lands in the warn-level log file in clear. Those logs are what the "Report an issue" flow asks users to attach. The same line also logs every other request payload (paths, folder names), which is more than a drop notice needs.
**Fix:** Do not format the request. Log a short, payload-free description, for example:
```rust
fn kind(request: &PortalRequest) -> &'static str { /* a match returning the variant name */ }
// ...
None => tracing::warn!(request = kind(&request), "the service is not connected, request dropped"),
```
Alternatively implement `Debug` for `ChangeProperty` by hand so `control` prints as its length only (this also protects any future `{:?}` of a request).

*Slice G3 (reported there as CR-01).*

### CR-02: Keystrokes typed in any application reach Web and URL wallpaper pages by default

**File:** `crates/sucrose-platform/src/input.rs:312-322` (also `crates/sucrose-platform/src/os_windows/raw_input.rs:44-66`, `crates/sucrose-engine-web/src/page.rs:63-65`, `crates/sucrose-core/src/settings.rs:239`)
**Issue:** `register` uses `RIDEV_INPUTSINK`, so the loop window gets every key of the machine while another window is in front. `should_forward` lets a key through when the keyboard device is on and `cursor_inside` is true; `desktop_foreground` only matters when `filter.desktop_only` is set. The defaults are `InputType = MouseKeyboard` and `InputDesktop = false` (docs/legacy/formats.md:122), and `takes_input` is true for every Web and URL page (`matches!(self, Self::Theme | Self::Url)`), whether or not the page listens for keys. Sequence: the user selects a URL wallpaper (any remote site), keeps the defaults, moves the mouse over that monitor and types a password into a browser or password manager on it. Each key is decoded in `decode`, passes `should_forward` and is posted to the page as a `keydown`/`keyup`, so the page's JavaScript (and the remote server behind it) can read it. `should_post` only suppresses duplicates when the page itself has the focus. T-04-45 covers logging only, not this exposure. The legacy app had the same default, but the rewrite should not carry a keylogger-shaped default for untrusted remote content forward silently (CLAUDE.md: record behavior changes in docs/FEATURES.md).
**Fix:** Make keyboard events conditional on the desktop being in front regardless of `InputDesktop`:
```rust
InputEvent::Key { .. } | InputEvent::FocusClick => keyboard && desktop_foreground,
```
(keep `desktop_only` for the mouse), or default `InputType` to `OnlyMouse` for URL pages, and record the change in docs/FEATURES.md. Add a test in `input.rs` that a key with `desktop_only = false` and `desktop_foreground = false` is not forwarded.

*Slice G7 (reported there as CR-01).*

## Warnings

### WR-01: Respawned renderers start from a stale working-copy path and lose the user's property edits

**File:** `apps/sucrose/src/service.rs:4163-4177` (also `4049-4072`, `5367-5400`, `2013-2017`)
**Issue:** `Job::working_copy()` returns the path only if the file exists *when the assignment is made* (`is_file()`). The assignment is stored in `SharedAssignments` and is only rebuilt by `assignment_at` (spawn, `adopt_job`/`reassigned`). The first ChangeProperty of a theme that had no working copy creates the file about 300 ms later (`flush_due`), but nothing refreshes `Assignment.properties` of the running slots. Every respawn path that reuses the stored assignment therefore starts the renderer with `properties: None`, and render.rs reads only that field (`render.rs:264`, `render.rs:177`): supervisor crash restart (`supervisor.restart_after`, line 2016), explorer.exe restart (`shell_restarted`, line 5396), fullscreen-rule Close then `respawn_closed` (line 5062) and `revive_stopped`. Sequence: theme with no C# copy is playing, user changes a slider (live ApplyProperty works), explorer.exe restarts or the renderer crashes, the new renderer plays the theme defaults while the editor and the file say otherwise. The doc comment on `Job.properties` (lines 4080-4083) promises the opposite ("a restart starts from the copy").
**Fix:** After a successful write that created the file, or at the top of every respawn path, re-derive it for the slots of that theme, for example:
```rust
fn refresh_working_copies(&self) {
    let mut assignments = lock_assignments(&self.assignments);
    for assignment in assignments.values_mut() {
        if let Some(job) = self.theme_of_slot(assignment.slot).and_then(|t| self.jobs.get(&t)) {
            assignment.properties = job.working_copy();
        }
    }
}
```
and call it from `run` after `props.flush_due` returns an Ok entry (or before `supervisor.spawn`/`restart_after`). Add a test with a job whose copy appears after `assignment_at`.

*Slice G1 (reported there as WR-01).*

### WR-02: ApplyProperty messages are never checked against MAX_FRAME; one large control ends the renderer's writer thread

**File:** `apps/sucrose/src/service.rs:3155-3169`, `3192-3195`, `3266-3268`; `apps/sucrose/src/service/properties.rs:735-741, 860-930`
**Issue:** `change()` caps the *incoming* control at 60 KiB, but the text sent to renderers is re-serialized from the *stored* control (`merged` keeps the stored dropdown items, texts and filedropdown fields), which comes from the theme's own SucroseProperties.json or a C# copy and has no size cap (`read_properties` has none). `restore_properties` sends every control of the document. `apply_to_renderers` passes the text to `send_to` without `fits_a_frame`. A frame over MAX_FRAME (64 KiB) makes `Connection::send` fail, and `Link::for_connection` then stops its writer (lines 828-838); every later message to that renderer (Close, SetVolume, Clock, Pause) returns `Offer::Failed`, so the control channel of that renderer is dead until it restarts. This is the same hazard that `split_data` documents as T-04-141, but only the data path is guarded.
**Fix:** In `apply_to_renderers` build the message once and check it:
```rust
if !fits_a_frame(&message) {
    tracing::warn!(%folder, key, "a property control is larger than one IPC frame and is not sent");
    return;
}
```
Optionally also refuse such a control in `merged`/`parse_control` so the editor learns about it (`Refusal::TooLong`).

*Slice G1 (reported there as WR-02).*

### WR-03: restart_wallpapers aborts half way and reports failure after some renderers were already closed

**File:** `apps/sucrose/src/service.rs:5968-5979`
**Issue:** The loop calls `plan_for(...)?` and `fleet.restart_with(job, renderers)` per affected theme. If the second theme cannot be planned (theme removed, engine now missing), the `?` returns `Err` after the first theme's renderers were already sent Close and marked want-back. The Portal gets `RestartFailed` while one wallpaper did restart, and the remaining themes never restart, so the "restart now" prompt cannot be satisfied for them. `restart_for_engine` (6514-6530) handles the same case with `continue`; the two paths disagree.
**Fix:** Plan all jobs first (collect `Vec<Job>`), return the error before touching any renderer, or log and `continue` like `restart_for_engine` and report the failures at the end.

*Slice G1 (reported there as WR-03).*

### WR-04: A failed write is silently dropped when the editor's property set changes (unsaved edits lost without a log line)

**File:** `apps/sucrose/src/service/properties.rs:505-508` (and `767-772`)
**Issue:** `open()` handles a kind change with `let _ = self.close(folder);`. `close` writes the dirty document, then removes it from `open` whether or not the write succeeded. When the write fails (disk full, AV lock beyond the 8 retries) the user's pending edits are discarded and nothing is logged, although `log_property_writes` exists for exactly this and the docs of `flush_due` promise "a document that failed stays dirty and is tried again when it closes". This is reachable: change the Video engine from mpv to libVLC while the editor holds a dirty document, then open the properties again (`refresh` skips its write because the kinds differ).
**Fix:** Return the close result to the caller and log it, or keep the document when the write fails:
```rust
if let Some(Err(error)) = self.close(folder) {
    tracing::warn!(%folder, %error, "the previous working copy could not be saved");
}
```
(and make `close` keep the document when `write` failed if the intent is a retry).

*Slice G1 (reported there as WR-04).*

### WR-05: A filedropdown with folder "." lets the editor overwrite or delete the theme's own manifest files

**File:** `apps/sucrose/src/service/properties.rs:658-667` (`file_target`), `222-260` (`add_file`), `263-276` (`delete_file`)
**Issue:** `file_target` accepts `.` (`Component::CurDir`) and `directory()` only checks that the canonical folder stays inside the theme. With `"folder": "."` and `"filter": "*"` (both theme-controlled, from a downloaded theme) `list()` returns `SucroseInfo.json`, `SucroseProperties.json` and the page itself. `delete_file` then removes any of them, and `add_file` replaces one when the user picks a file of the same name. The theme's own `SucroseProperties.json` is the source of `Restore Default` and `Delete Copy` for `Base`, so deleting it breaks the theme (the gate then refuses it). The user performs each action, but the editor offers them for files that are not user content.
**Fix:** Refuse names that match the theme's manifest files (case-insensitive: `SucroseInfo.json`, `SucroseProperties.json`, `SucroseCompatible.json`) and the theme's `Source`, or reject a folder whose canonical path equals the theme root, in `file_target` and in both operations.

*Slice G1 (reported there as WR-05).*

### WR-06: Heavy pause loses its release when a resume and a new pause arrive before the surface thread wakes

**File:** `apps/sucrose/src/render/heavy.rs:97-100` and `:141-143`
**Issue:** `Heavy::ask` keeps a single `Option<Request>` slot, so a later request overwrites an earlier one that the surface thread has not taken yet. Sequence: the wallpaper is held (`Phase::Held`, engine Heavy-released). The service sends `Pause(false)`: `set_paused` restores the engine and posts `Resumed`. Before the loop wakes it sends `Pause(true)` at Heavy: the engine is paused at Light and `Hold(epoch)` overwrites `Resumed`. `on_wake` then sees `Hold` in `Phase::Held` and only does `self.epoch = epoch`, with the comment "held already". But the engine is not released any more: it was restored by the resume. The held frame stays up and the engine runs at Light for the whole pause, so the Heavy resource saving (D-044) is silently lost for that pause. The back-to-back resume and pause is plausible when two rules flip within one service pass.
**Fix:** Make the Held case do the release again, which is idempotent for the engines (mpv checks `released.is_none()`):
```rust
Phase::Held => {
    self.epoch = epoch;
    release_engine(heavy, engine, epoch, None);
}
```
Alternatively replace the slot with a small queue so `Resumed` is never dropped.

*Slice G2 (reported there as WR-01).*

### WR-07: The service main thread can block on a slow sampler read when the data hub stops or a group is released

**File:** `apps/sucrose/src/data_hub.rs:136-147`, `:396-401`, `:909-925`
**Issue:** `DataHub::drop` joins the worker, and `DataModule::release_groups` takes the same `Mutex<SystemState>` the worker holds for the whole of each `read()`. Both are called from the service main thread (`service.rs:1850`, `:1938`, `:1864` via `follow()`). A read can take seconds: `ProcessorSampler::new` runs a WMI query for the static fields, `StorageSampler`, `GraphicSampler::new` and `MediaSession::start` open OS sessions. A renderer that exits or reconnects while the first Processor read runs therefore stalls the service loop (tray, Portal events, rules) for that time. The doc comment at `:897-899` records the wait as intended, but it contradicts the plain-threads-never-block-the-loop rule in .claude/rules/rust.md and D-008 (service stays light and responsive).
**Fix:** Do the slow opens outside the lock (build the sampler first, then lock to store it), or make `release` post the group to the hub thread over a channel instead of locking. At minimum have `follow()` hand the hub to a short-lived thread to drop and join it.

*Slice G2 (reported there as WR-02).*

### WR-08: Default `cargo test` plays real web wallpapers on the desktop

**File:** `apps/sucrose/tests/portal.rs:713`, `:860`, `:1472`, `:1519`, `:1592`
**Issue:** `use_plays_a_web_theme`, `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen`, `switching_web_themes_on_webview2_closes_each_renderer_cleanly`, `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` and `the_webview2_smartscreen_setting_leaves_the_smartscreen_switch_out_of_the_renderer` have no `#[ignore]`. They only skip when CEF or WebView2 is missing, so on the maintainer's PC `cargo test --workspace` and `cargo xtask ci` start CEF or WebView2 renderers that attach a surface behind the icons on every monitor. Every other test that does this is `#[ignore]`d with a reason, and `tests/common/mod.rs:197-199` states the opposite rule ("a renderer must not flash on the desktop"). The test at `:1519` also asserts a 1.5 s exit bound and its own doc comment says that under the full suite the close "nearly always" takes the slower path, so it is timing-sensitive by admission.
**Fix:** Mark these `#[ignore = "plays a web wallpaper on the desktop from a scratch data folder; ..."]` like their siblings, keeping the skip-when-missing guard for the on-purpose runs. Keep the non-playing assertions (settings written, Use outcome) in separate non-ignored tests where possible.

*Slice G2 (reported there as WR-03).*

### WR-09: `SettingChange::DeveloperPort` is the only numeric setting not validated

**File:** `apps/sucrose/src/settings_host.rs:150` (the `other => other` arm of `validate`)
**Issue:** Every other number is clamped to its legacy range, but `DeveloperPort(u16)` passes through. A value from 1 to 1023, or one whose sum with a slot number overflows 65535, is stored and then treated as "no debugging" by `args::debugging_port` (`PortOutOfRange`), which the CEF engine logs and `arguments_answer` swallows with `.ok().flatten()`. The Portal is told the value was stored, but DevTools never opens and nothing says why.
**Fix:** In `validate`, accept 0 or a port the engine would accept and refuse the rest with a sentence, for example:
```rust
SettingChange::DeveloperPort(port) if port == 0 || args::debugging_port(port, u8::MAX).is_ok() => SettingChange::DeveloperPort(port),
SettingChange::DeveloperPort(_) => return Err("Use 0, or a port from 1024 to 65279.".to_owned()),
```

*Slice G2 (reported there as WR-04).*

### WR-10: The install dialog has no way out when the connection to the service is lost

**File:** `apps/sucrose-portal/src/dialogs/install.rs:128-166`, `apps/sucrose-portal/src/app.rs:437-452`
**Issue:** While the stage is Verifying, Installing or Rechecking, `dialog_state` offers no button and `escape_closes` is false (`keyboard(false)`, `overlay_closable(false)`, `close_button(false)`); in Downloading only Stop Download exists. The dialog leaves those stages only through an `InstallProgress` event. `PortalApp::on_link_event` forwards only `PortalEvent::InstallProgress` to `install::on_progress`; `LinkEvent::Lost` and `LinkEvent::Failed` never reach the dialog (grep: the only caller of `install::on_progress` is app.rs:619). If the service dies or the pipe drops during the signature check or the installer run, no further report ever arrives and the modal stays over the whole window with no button, no Escape and no overlay click (Stop Download is also absent in those stages). The user can only close the Portal window. A Failed state with Try Again is exactly what the UI-SPEC wants for a failed install, but it is never reached on a lost link.
**Fix:** On a lost or failed link, move the open dialog to a failure stage (add a link-lost failure, or reuse `InstallFailureView::Installer`) so Close and Try Again appear, and clear the `Open` global. For example, in `on_link_event` after `next_state`: `if !connected { install::on_link_lost(window, cx); }` with `on_link_lost` setting `stage = Stage::Failed(..)`.

*Slice G3 (reported there as WR-01).*

### WR-11: "Pending" UI state is never cleared when the request behind it is dropped (Arguments Save, Placement Mode)

**File:** `apps/sucrose-portal/src/settings/arguments.rs:262`, `:284-289`, `:450`, `:666-673`; `apps/sucrose-portal/src/dialogs/display.rs:163-203`, `:593-597`
**Issue:** Two controls keep a "waiting for the service" flag that only a broadcast (`Changed`) or a `Rejected` clears, but `ipc.rs:191` drops requests silently while disconnected (and on a full queue):
- `ArgumentsEditor.saving` is set on Save Arguments and cleared only in `on_saved`/`on_rejected`. `enabled()` is `connected && loaded && !saving`, so after a dropped Save every control of that editor (Add, Reset, Save, the inputs) stays disabled for the rest of the Portal's life. `set_connected` and `on_arguments` (which runs again after reconnect) do not reset it.
- `ModeState.pending` is set by `choose`, and `set_stored` clears it only when the broadcast mode equals the pending one. After a dropped request, the reconnect Welcome calls `set_placement` with the service's real mode; `pending` keeps the other mode, so the radios show the mode the service does not have and the "Applying" spinner never ends.
The library already handles the same situation (`LibraryView::set_connected(false)` clears `pending_use`), so this is an inconsistency, not a design choice.
**Fix:** Reset both on connection loss: in `ArgumentsEditor::set_connected` set `self.saving = false` when `connected` becomes false; in `DisplayPreferences` add a `set_connected`/`load` path that does `self.mode.pending = None` (for example make `set_placement` called from `load` call a new `ModeState::reset(mode)`).

*Slice G3 (reported there as WR-02).*

### WR-12: A number box rewrites its text while the user is still typing

**File:** `apps/sucrose-portal/src/app/editor/controls.rs:392-459` (`schedule_text`, `commit_text`), `:330`
**Issue:** Every `InputEvent::Change` of a text, number or password field schedules `commit_text` after 300 ms. For `TextKind::Number`, `commit_text` clamps, reformats to `places` decimals and calls `state.set_value(shown)` on the field that still has the focus. Typing "1" in a numberbox with `places = 2` and pausing 300 ms turns the text into "1.00" with the cursor at the end; the next key gives "1.005", which then commits as 1.01. Typing "-" first (negative values) and pausing makes `commit_number` return `None`, so the field reverts to the previous value and the minus sign disappears. With `min = 10`, typing "5" and pausing rewrites it to "10" before the user adds the "0". The live send is wanted (UI-SPEC Live apply); rewriting the visible text is only needed on Enter or leaving the field.
**Fix:** Split the two uses: the 300 ms timer sends the clamped value when the text parses, but does not call `set_value`; Enter and `InputEvent::Blur` (and only those) reformat the text. For example pass a `reformat: bool` into `commit_text` and call it with `false` from `schedule_text`.

*Slice G3 (reported there as WR-03).*

### WR-13: The editor's learned window "frame shift" is unbounded and permanent for the run

**File:** `apps/sucrose-portal/src/app/editor.rs:983-999`
**Issue:** After the first editor window, `off = placed.origin - read_back` is stored in `FRAME_SHIFT` whenever it is not within 2 px, and every later window asks for `origin + shift`. The comment explains the intended 4 px invisible-frame difference, but any other cause of a mismatch is learned as well: `display_id` is `None` when no GPUI display matches the monitor within 1.5 px (the doc comment says GPUI then converts with the primary display's scale), a window the OS clamped to the work area, or the user moving the window within the 300 ms. The resulting offset can be hundreds of pixels, and is then applied to all later windows, including ones on other monitors, which can place the editor off-screen. Only the first mismatch is learned (`*shift == (0, 0)`) so it is never corrected.
**Fix:** Learn the shift only when it is plausible, for example `if off.0.abs() <= 16 && off.1.abs() <= 16 && *shift == (0, 0)`, and skip learning when `display_id` was `None`.

*Slice G3 (reported there as WR-04).*

### WR-14: A full command queue drops Pause, Resume and PageMute for good; the pump never reconciles

**File:** `crates/sucrose-engine-cef/src/engine.rs:357-370` (also `crates/sucrose-engine-webview2/src/engine.rs:397-410`)
**Issue:** `CefEngine::queue` and `WebView2Engine::queue` use `try_send` on a bounded(64) channel and, when it is full, log and drop the command. That queue is shared with every forwarded input event (`forward_input`, lines 513-534 in CEF, 540-561 in WebView2: clicks, keys, wheel, flushed moves). The comment says "the engine's state values always hold the latest of each", which is true for volume, loop, shuffle and stretch values only because the pump reads them from `PageState`. It is not true for the commands that carry an action:
- `Command::Pause { paused, level }`: the handle writes `state.page.set_paused(paused)` but the pump learns of a pause only through the command (`self.pause.apply(...)` in `drain`). A dropped Resume leaves `PauseState.paused = true` and the page stuck in the Light or Heavy pause (frozen or suspended, no data pushes, no volume calls) until the next Pause or Resume arrives. A dropped Heavy step leaves the page running while the renderer believes it is held.
- `Command::PageMute(bool)`: not stored anywhere (`set_page_mute` only queues it). A dropped mute leaves a page audible that the Portal shows as muted; the trait doc (`sucrose-engine/src/engine.rs:97-99`) promises "The value is kept for a page that is not there yet".
The test `a_full_queue_drops_the_command_instead_of_blocking_the_caller` pins this behavior with a volume command, where it is harmless. A 64-event backlog needs the surface thread stalled (CEF freeze/thaw work, a long synchronous `create_environment` retry sleep of 2 s in WebView2 at start, a heavy `push_data`), while raw input keeps flowing, so it is rare but the result is permanent, not self-healing.
**Fix:** Keep action state in `PageState` (an `AtomicBool`/`AtomicU8` for the mute, the paused flag plus level for the pause) and have `drain` reconcile after the loop, for example:
```rust
// after the try_recv loop in drain()
let want_paused = self.state.page.paused();
if want_paused != self.pause.is_paused() {
    self.apply_pause(want_paused, self.state.page.heavy());
}
if let Some(muted) = self.state.page.take_mute_change() { self.host.set_audio_muted(muted); }
```
Alternatively give control commands their own channel (or never drop them, dropping only `Command::Input`), so input bursts cannot displace them. Apply the same change to both engines, or move the shared pump logic into `sucrose-engine-web` (see IN-20).

*Slice G4 (reported there as WR-01).*

### WR-15: The full address of the page (path and query) is logged at info level for every page load

**File:** `crates/sucrose-engine-cef/src/browser.rs:696` and `:729-733`; `crates/sucrose-engine-webview2/src/host.rs:996`
**Issue:** `on_load_end` logs `tracing::info!(url = ?url, status, "page loaded")`, `on_load_error` logs `failed_url` at warn, and the WebView2 `NavigationCompleted` handler logs the full source at info. For a Url wallpaper the address is the user's own link and may carry tokens, session ids or a user name (`https://user:pass@host/`, `?token=...`). The same crate already states the rule it breaks: `webview2/src/host.rs:187-189` documents `uri_host` as "Never the path or the query, which can carry secrets", and uses it for the referer and certificate lines; `sucrose-engine-web/src/page.rs:283` (`describe`) names theme files "without its path or its text". The log directory is also the folder users attach to bug reports. For Web themes the address is only the origin plus a theme-relative path, which is harmless; the leak is the Url type.
**Fix:** Log the host and the status only, for example `tracing::info!(host = %sucrose_engine_web::youtube::https_host(&url).unwrap_or_default(), status, "page loaded")` in CEF and `host = %uri_host(&url)` in WebView2; for a virtual-origin page log the path length or nothing. Do the same for `failed_url` in `on_load_error`.

*Slice G4 (reported there as WR-02).*

### WR-16: mpv property deny-list is incomplete for names mpv resolves through aliases

**File:** `crates/sucrose-engine-mpv/src/properties.rs:24-61` (and `is_refused` 124-139)
**Issue:** A theme's `SucroseProperties.json` key becomes the name of an `mpv_set_property_string` call (`engine.rs:225`), and the only gate is `REFUSED_PROPERTIES`, a deny-list compared by exact name. mpv resolves renamed options through aliases, so a name that is not in the list reaches the same option. The pinned build is v0.42; to my recollection (not verifiable in this repo, check with `mpv --list-options` of the pinned libmpv) `screenshot-directory` and `watch-later-directory` are the deprecated spellings of `screenshot-dir` and `watch-later-dir`, and only the old spellings are listed. Other file-writing or file-reading options are absent as well: `dump-stats` (writes a file), `input-file` (reads commands from a FIFO), `sub-file`, `audio-file`, `external-file` (read local files), `profile` (applies profiles). D-017 states the intent: a theme must not write files, load code or open a channel. A deny-list cannot keep that promise across mpv upgrades.
**Fix:** Invert the gate: allow only the property names of the built-in set (`video-zoom`, `saturation`, `hue`, `sharpen`, `brightness`, `contrast`, `scale-blur`, `gamma`, `speed`, `mute`, `volume`, `sid`) plus a short reviewed list, and refuse everything else with the existing `Refused` path. If the free-form key is a parity requirement (D-007), keep the deny-list, add the names above, and add an ignored test that sets every name of `mpv --list-options` and `property-list` to a probe and fails when a name outside the allow-list exists that takes a path value.

*Slice G5 (reported there as WR-01).*

### WR-17: Media Foundation `Player::load` always plays, so a Use during a pause starts the new video

**File:** `crates/sucrose-engine-mf/src/player.rs:1081-1103` (and `create_again` 1030-1074, which ends in `Play()`)
**Issue:** `ToRenderer::LoadSource` reaches `switch_source` (`apps/sucrose/src/render.rs:854-871`), which does not re-send the pause. libVLC re-applies its pause after `begin` (`player.rs:665`), mpv keeps its `pause` property across `loadfile`, and the GIF pump keeps `paused`. The Media Foundation `load` calls `SetSource` then `Play()` unconditionally. Sequence: a fullscreen-app rule pauses the renderer (Light), the user picks another video theme in the Portal, the service sends LoadSource, and Media Foundation decodes and draws behind the fullscreen app until the next resume. With a Heavy pause the `released` branch (1089-1092) recreates the media engine, plays it and clears `released`, so the renderer holds a surface frame for a decoder that is running again. This breaks PLAY-05 resource guarantees for this engine only.
**Fix:** Remember the paused state in `Player` (it already has `released`; add an `AtomicBool` set in `set_paused`/`release`, cleared in `resume`). In `load`, call `Play()` only when not paused, and in the released branch recreate with `autoplay: false`, seek, and stay released (keep `released = Some(0.0)`) so the next resume plays it.

*Slice G5 (reported there as WR-02).*

### WR-18: libVLC `set_size` on the surface thread waits on the state mutex that Heavy resume and seek hold for seconds

**File:** `crates/sucrose-engine-vlc/src/engine.rs:121-130`, `crates/sucrose-engine-vlc/src/player.rs:1017-1023, 859-887, 776-812`
**Issue:** `SizePump::set_rect` runs on the thread that owns the desktop surface and calls `Player::set_size`, which takes `state.lock()`. Every command holds that lock for its whole libVLC work: `set_paused` calls `libvlc_media_player_stop` under it, and `resume_released`/`begin` call `seek_when_ready`, which polls for up to 3 s (`Duration::from_secs(3)`) with the lock held. A monitor or DPI change during a Heavy resume or a Loop Mode rebuild therefore freezes the surface message loop for up to 3 s. libVLC's own video window is a child of that surface, so a `stop` that waits for the video output thread while the parent thread is blocked on the mutex is a deadlock shape, not just a stall. The clock thread (`wait_event`, line 1255) has the same wait but does not own a window.
**Fix:** Make the surface-thread path non-blocking: store the new size in an `AtomicU64`/small `Mutex<(u32,u32)>` that is not the command lock, and let the clock thread (`wait_event`) apply `apply_stretch` when it changed. Or use `try_lock` in `set_size` and record the size for the next command to apply. Also move the `seek_when_ready` wait out of the locked region (wait on the clock thread, then take the lock to call `set_time`).

*Slice G5 (reported there as WR-03).*

### WR-19: GIF decoder bound is the whole source canvas, not a few screen-sized frames

**File:** `crates/sucrose-engine-gif/src/decode.rs:25-32, 245-257, 402-423, 491-498`
**Issue:** `MAX_SOURCE_PIXELS` is 8192 x 8192 (64 Mpixel). A frame handed out by the `image` decoder is the full composed canvas as RGBA (`RawFrame.image`, 256 MiB at the limit), and `open_scaled` keeps two of them at once (`pending` and `ahead`), while the GIF/WebP iterator keeps its own composed canvas. A hostile or just huge 8192 x 8192 animation therefore needs about 768 MiB before the first frame is scaled, and `finish` then allocates `prepared` and `pixels` on top. The module docs and T-04-66 say "the memory of a playing animation is a few frames, whatever its length"; that holds for frame count, not frame size. `MAX_ALLOC` (256 MiB) equals one such canvas, so the decoder's own limit and `MAX_SOURCE_PIXELS` also disagree: a canvas just under the pixel cap can fail with `Malformed` instead of `TooLarge`. CLAUDE.md names low resource use as a feature.
**Fix:** Lower `MAX_SOURCE_PIXELS` to what a real wallpaper needs (for example 4096 x 4096 = 64 MiB per frame, about 200 MiB peak), derive `MAX_ALLOC` from it (`MAX_SOURCE_PIXELS * 4 * 3`), and drop the look-ahead frame by deciding `single` from the format (GIF/APNG/WebP frame count in the header, or one extra `next` that is scaled immediately and stored as a `DecodedFrame`, not as a full canvas).

*Slice G5 (reported there as WR-04).*

### WR-20: Display assignment theme-name rule rejects valid library folders and the entry is then lost on the next save

**File:** `crates/sucrose-config/src/model.rs:1248-1255` (used at `:1196`)
**Issue:** `is_plain_folder_name` rejects any name that contains `..` as a substring (`!name.contains("..")`). The library gate it is meant to mirror, `check_selected` in `crates/sucrose-core/src/theme.rs:509-516`, only refuses names whose path components are not one `Normal` component, so a folder called `a..b` or `Summer..Remix` is a valid, selectable theme. The unit test `display_assignments_drop_what_cannot_be_used` even pins `{"MonitorId":"m4","Theme":"a..b"}` as dropped. Sequence: the user applies the theme `Summer..Remix` to monitor 2 in Per display mode, the service stores the assignment, and on the next start `Fields::display_assignments` drops the entry with only a `tracing::warn`. The next settings write serialises the shortened list, so the assignment is permanently erased and that monitor falls back to the Windows wallpaper. The only thing that needs to be refused for traversal is a component equal to `..`, and `/`, `\\` and `:` are already refused separately.
**Fix:**
```rust
fn is_plain_folder_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_ASSIGNED_THEME_CHARS
        && name != "."
        && name != ".."
        && !name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
}
```
and change the test case `a..b` to expect it is kept (the `..`, `..\\up` and `sub/dir` cases stay refused).

*Slice G6 (reported there as WR-01).*

### WR-21: `PortalEvent::Adapters` is documented and tested as "fits one frame" but per-name length is not bounded

**File:** `crates/sucrose-ipc/src/portal.rs:332-341` and `:1545-1576`; sender at `apps/sucrose/src/service.rs:1430-1439`
**Issue:** `MAX_ADAPTERS` caps only the number of names. The names are the OS's own strings and are passed through untruncated (`adapter.name.clone()`, `network_list.into_iter().take(MAX_ADAPTERS)`). The test that claims the worst case uses 255 ASCII bytes per name (128 names x 256 = 32 KiB). A name of 255 characters in a 3-byte script is 765 bytes, and 128 of them is about 98 KiB, which is above `MAX_FRAME` (64 KiB), so `write_frame` refuses it with `FrameTooLarge`. The other messages in this file (`Welcome`, `Runtime`, `Arguments`) are tested with 3-byte characters at the byte limit; this one is not, and `MAX_ADAPTER_TEXT` is counted in characters, not bytes. Realistic machines are far below this, but the stated invariant is not enforced, and the failure mode is the Performance page getting no adapter list.
**Fix:** cut each name at a byte limit in the sender (for example `MAX_ADAPTER_BYTES = 256`, truncating on a char boundary) for both lists and for `graphic_selected` / `network_selected`, and change the test to use `"\u{20ac}".repeat(MAX_ADAPTER_BYTES / 3)` names.

*Slice G6 (reported there as WR-02).*

### WR-22: One failing display path drops the stable id of every later monitor

**File:** `crates/sucrose-platform/src/os_windows/display.rs:98-117`
**Issue:** In `display_targets`, a nonzero `DisplayConfigGetDeviceInfo` status for the source or target name of one path does `return targets`, so all remaining active paths are skipped, not just the broken one. Virtual or indirect display drivers (the maintainer's intentional DISPLAY9) can refuse the target-name query. Every monitor behind the failing path then falls back to its GDI name in `attach_display_ids`, and `stable_id` (which settings use to remember monitors, D-08) changes with the `\\.\DISPLAYn` numbering after a replug. The doc says "returns what was read so far", but there is no reason to stop.
**Fix:** Use `continue` instead of `return targets` in both branches (keep the debug log), so one bad path only loses its own id. Add a test around the join with a gap in the middle (the pure `attach_display_ids` already supports it).

*Slice G7 (reported there as WR-01).*

### WR-23: `AppProcess::drop` can block forever when the job cannot be terminated

**File:** `crates/sucrose-platform/src/os_windows/app.rs:495-498`
**Issue:** `Drop` calls `self.job.terminate_all()`; on error it only logs and then runs `self.child.wait()`. If `TerminateJobObject` fails (access denied on a program that created its own job in a way that blocks termination, or any other error), the child is still running and `wait()` never returns. The renderer's surface thread hangs in drop, so the surface and the renderer never end, and the service waits on it. The kill-on-close of `RendererJob` only happens after this body returns, so it cannot help.
**Fix:** Do not wait unconditionally. On a terminate error, try `self.child.kill()` and then a bounded wait (`try_wait` loop with a deadline, e.g. 2 s), and let the job handle close (kill-on-close) do the rest:
```rust
if let Err(error) = self.job.terminate_all() {
    tracing::warn!(%error, "cannot end the application's processes");
    let _ = self.child.kill();
}
let deadline = Instant::now() + Duration::from_secs(2);
while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
    std::thread::sleep(Duration::from_millis(20));
}
```

*Slice G7 (reported there as WR-02).*

### WR-24: The 10 s start timeout of `MediaSession` is defeated by an unbounded join

**File:** `crates/sucrose-sysinfo/src/media.rs:426-433` (and `media.rs:456-467`, `media.rs:657`, `media.rs:799-800`)
**Issue:** `start` waits `recv_timeout(10 s)` for the worker, but on timeout it sends `Stop` and then `worker.join()`. The worker is stuck in a blocking WinRT call (`Manager::RequestAsync().join()` or `TryGetMediaPropertiesAsync().join()`), and it only reads the stop message between refreshes, so `join` blocks as long as the call does. The same join is in `Drop`. A hung media player or GSMTC service therefore blocks whichever thread starts or drops the session (the data hub thread), with no upper bound.
**Fix:** On timeout, drop the `JoinHandle` (detach the thread; it exits when the call returns and sees `Stop`) instead of joining, and make `Drop` do the same when a short `is_finished` poll (for example 500 ms) does not succeed. Log the detach once.

*Slice G7 (reported there as WR-03).*

### WR-25: The signature check and the installer launch work on a path, not on one file

**File:** `crates/sucrose-platform/src/os_windows/trust.rs:232-234`, `crates/sucrose-platform/src/os_windows/installer.rs:29-45`, `crates/sucrose-platform/src/lib.rs:550-585`
**Issue:** `verify_microsoft_signature` opens the file with `File::open` (std shares read, write and delete), verifies it and drops the handle on return. `run_installer` later starts the same path through `ShellExecuteExW`. The trait doc calls the check "the only authority for running a downloaded installer", but nothing binds the verified bytes to the executed ones: any process of the same user can replace the file in the gap (apps/sucrose/src/install.rs calls `verify` then `run` as two separate steps). The OS shows a UAC prompt with the real publisher, which limits the damage, but the guarantee in the docs is not true.
**Fix:** Keep the verification handle open with share mode `FILE_SHARE_READ` only (`OpenOptionsExt::share_mode(1)`) until the installer process has started, or expose a combined `verify_and_run` that holds the handle across `ShellExecuteExW`. At least reword the trait doc so it does not claim more than the code gives.

*Slice G7 (reported there as WR-04).*

### WR-26: No CI job has a timeout

**File:** `.github/workflows/rust.yml:26-121`
**Issue:** The `fmt`, `check` and `deny` jobs have no `timeout-minutes`. The `check` matrix now also builds the CEF wrapper with CMake and Ninja, downloads and unpacks the CEF dist and runs desktop-dependent tests (event loop, audio, WinTrust) on five runners; a hung test, a stalled download or a blocked revocation lookup holds a runner for the 6 h default.
**Fix:** Add `timeout-minutes` per job (for example 15 for `fmt` and `deny`, 60 for `check`), and `timeout-minutes` on the `Fetch the pinned CEF` step.

*Slice G7 (reported there as WR-05).*

## Info

### IN-01: The asynchronous C# cache import (ImportPhase, props_waiting, worker thread) is redundant with the synchronous import at startup

**Category:** necessity
**File:** `apps/sucrose/src/service.rs:1603-1612`, `2433-2455`, `2544-2567`, `3008-3027`; `apps/sucrose/src/service/properties.rs:332-370`
**Issue:** `run` calls `ensure_imported` synchronously before the first wallpaper (line 1606) so that renderers find the copies. The first property request then starts a worker that calls the same function; the `IMPORTING` mutex plus `to.exists()` make it return `Ok(0)` every time the first call succeeded. What remains is a state machine (`ImportPhase`, a queue of waiting requests, a PortalGone special case that clears it) for the cases "startup import failed" and "legacy cache appeared after start", and a way to hang: if the worker thread ever ends without sending `PropertiesImported` (there is no panic hook as in `spawn_move_step`), `props_import` stays `Running` and every property request is queued forever. Evidence the state cannot matter in the normal flow: the early return at properties.rs:340 and the synchronous call at service.rs:1606.
**Fix:** Drop the worker and the waiting queue, handle property requests directly, and rely on the startup import; if a retry is wanted, make it one more synchronous `ensure_imported` call guarded by a bool.

*Slice G1 (reported there as IN-01).*

### IN-02: Stale `#[allow(dead_code)]` with a wrong reason on UseTransition

**File:** `apps/sucrose/src/service.rs:5452-5455`
**Issue:** The attribute says `Restart` is dead code kept as a fallback. `UseTransition::Restart` is constructed in `handle_use` (line 5668, `UseDecision::Restart`) and matched in `replace_theme`, and `LoadSource` is constructed in `USE_TRANSITION`; no variant is dead, so the allow suppresses nothing and misleads the next reader.
**Fix:** Remove the `#[allow]` and the "switched to if the maintainer sees a black frame" claim from it (keep the explanation on `USE_TRANSITION`).

*Slice G1 (reported there as IN-02).*

### IN-03: Filter parsing is duplicated between FileTarget::accepts and list_files

**File:** `apps/sucrose/src/service/properties.rs:159-176` and `crates/sucrose-engine-web/src/js.rs:172-182`
**Issue:** The same split on `|`, trim, "*"/"*.*" and extension-suffix logic is written twice. If one changes (for example a pattern like `name*`), `accepts` and the list the editor shows disagree, so a file is accepted but never listed, or the reverse.
**Fix:** Expose one `filter_matches(filter, name)` from sucrose-engine-web and use it in `list_files` and `FileTarget::accepts`.

*Slice G1 (reported there as IN-03).*

### IN-04: A file copy that finishes after the editor closed re-opens the document and drops the new selection

**File:** `apps/sucrose/src/service.rs:3257-3271`, `3274-3294`
**Issue:** `files_changed` calls `props.file_chosen` (returns `None` when the document is closed, so the added file is not selected) and then `open_properties`, which opens the document again although the editor sent CloseProperties, EditorClosed or the Portal disconnected. The re-opened, clean document stays in `PropertiesHost.open` until the next close_all and accepts changes for a closed editor.
**Fix:** In `finish_file_add`, skip the document step when `props.file_target(folder, key)` is `None` (the document is not open), and only send the result.

*Slice G1 (reported there as IN-04).*

### IN-05: `admit` reports `Register` when the Welcome could not be queued

**File:** `apps/sucrose/src/portal_link.rs:195-201`
**Issue:** If `newcomer.offer(welcome())` is not `Queued`, the registry stays empty but `admit` still returns `PortalAdmission::Register`. The caller (`service.rs:2060-2066`) then logs "portal registered", stores `last_runtime` and clears `portal_spawned`, so the service believes a Portal is open. It needs a dead writer on a fresh, empty queue, so it is unlikely in practice.
**Fix:** Return `PortalAdmission::Refuse("cannot reach the portal".into())` on that branch so the caller's state matches the registry.

*Slice G2 (reported there as IN-01).*

### IN-06: A failed sampler keeps the old settings for 60 s

**File:** `apps/sucrose/src/data_hub.rs:673-704`, `:717-749`
**Issue:** The "settings changed, make a new sampler" check only fires for `Held::Ready`. After `Held::Failed` (for example no counter for the adapter), the Graphic and Network groups ignore a changed `GraphicAdapter`, `NetworkAdapter` or `PingType` until `RETRY_AFTER` passes, and `Held::Ready` with `found == false` is never rebuilt when the adapter appears.
**Fix:** Remember `graphic_for` / `made_for` on failure as well and reset to `Held::Empty` whenever the stored value differs, whatever the state.

*Slice G2 (reported there as IN-02).*

### IN-07: The Processor rule reads a stale load when the PDH collect fails

**File:** `apps/sucrose/src/signals.rs:455-457`
**Issue:** `let _ = sampler.sample();` drops the result and `sampler.now()` returns the last good figure, so a PDH query that keeps failing makes the rule see an old load as fresh forever (the GPU path, by contrast, reopens its query after a failure). `ProcessorSampler::new` also reads WMI static fields on every open, which the rule never uses.
**Fix:** Have the sampler report whether the collect worked, treat a failed collect as an unread load (`None`) and reopen after `RETRY_AFTER`.

*Slice G2 (reported there as IN-03).*

### IN-08: A scanner that is replaced can still deliver a late answer

**File:** `apps/sucrose/src/sound.rs:271-276`
**Issue:** `set_others` is ignored only while no scanner exists. If the others-silent rule is switched off and on quickly, an answer queued by the old scanner is applied to the new one until its first probe. The window is one scan period.
**Fix:** Tag the answer with a scanner generation, or reset `others` when a scanner is created (it is already `false` there) and drop answers whose generation differs.

*Slice G2 (reported there as IN-04).*

### IN-09: Stale `#[allow(dead_code)]` attributes whose reasons have lapsed

**File:** `apps/sucrose-portal/src/app.rs:55-58`, `apps/sucrose-portal/src/main.rs:23`, `apps/sucrose-portal/src/ipc.rs:148-151`
**Issue:** The allows say "the library and settings pages of the following plans read these fields/send requests" and "the Portal pages of the following plans call these helpers". Those pages exist now and `ServiceLink::send` is used everywhere, so the attributes only hide genuinely unused items from clippy (`-D warnings` cannot catch them). The module-level allow in main.rs covers a whole module.
**Fix:** Remove the three attributes and delete or use whatever clippy then reports.

*Slice G3 (reported there as IN-01).*

### IN-10: Restart prompt copy is ungrammatical for "The new arguments"

**File:** `apps/sucrose-portal/locales/sucrose.en.yml:63`, `:67`
**Issue:** The body is `"%{setting} applies when the %{engines} wallpapers restart."` and the Arguments setting text is "The new arguments", giving "The new arguments applies when the CEF wallpapers restart." The setting names also bake English grammar (subject-verb agreement, "The ...") into a sentence template that the 25 languages must translate.
**Fix:** Use a verb form that agrees with every setting ("%{setting} take effect ..." fails for singular ones), or make the sentence neutral: "Restart the %{engines} wallpapers to apply %{setting}." with setting texts such as "the new arguments" and "the certificate setting".

*Slice G3 (reported there as IN-02).*

### IN-11: Opening the install dialog twice leaves the first one orphaned; Escape and close leave a stale `Open` global

**File:** `apps/sucrose-portal/src/dialogs/install.rs:191-197`, `:275-278`, `:284-298`
**Issue:** `open_install_dialog` overwrites the `Open` global without checking for an open dialog. The fallback toast's Install action (`app.rs:711`) is clickable above a modal, so it can open a second dialog on top of a first one; later reports update only the second, and `window.close_dialog` on Done closes only the top one, leaving the first at its old stage. Separately, Escape, the title close button and an overlay click in the Confirm and Failed stages close the dialog without clearing `Open`, so the global keeps a dead `Shared` until the next open (a late `Done`/`Cancelled` would then close whatever dialog is on top).
**Fix:** Clear `Open` when the dialog is released (the `watch_close` guard pattern of `display.rs`), and ignore an Install request while `Open` is `Some`.

*Slice G3 (reported there as IN-03).*

### IN-12: A pending slider or text change is lost when the editor document is dropped or the window closes inside the send window

**File:** `apps/sucrose-portal/src/app/editor.rs:373-381`, `:702-711`; `apps/sucrose-portal/src/app/editor/controls.rs:392-402`
**Issue:** A slider drag keeps its newest value in `SliderRow.pending` and sends it from a trailing task up to 50 ms later; a text field sends 300 ms after the last key. `drop_document` (Refresh, Restore Default's reload, showing another theme) and `Drop for PropertiesEditor` clear the rows and fields, which cancels those tasks without sending. A value typed or dragged shortly before closing the window or pressing Refresh Interface is never sent, and Refresh then shows the old value. The window is short, so this is low impact.
**Fix:** Before `drop_document` and in `Drop`, flush: call `send_pending` for every slider with `pending.is_some()` and `commit_text` for every field with a pending task.

*Slice G3 (reported there as IN-04).*

### IN-13: Doc comments in editor.rs contain literal backslash-backtick sequences

**File:** `apps/sucrose-portal/src/app/editor.rs:95-98`, `:114`, `:121`, `:133`, `:148`, `:210`, `:223`, `:229`, `:236`, `:265`, `:327`, `:354`, `:914-915`, `:1283`
**Issue:** 18 doc-comment lines contain a backslash before the backtick (for example `/// ... of \`size\` (width, height) ...`), which rustdoc renders as a stray backslash and breaks the inline code. They look like an escaping artifact of how the file was written.
**Fix:** Replace the escaped backticks with plain backticks.

*Slice G3 (reported there as IN-05).*

### IN-14: `CefHost::navigate` is dead code and its doc points at a flow that does not exist

**File:** `crates/sucrose-engine-cef/src/browser.rs:1485-1490` (stub at `:1844`, doc reference at `:321`)
**Issue:** `navigate` ("the Portal's Use between two Web themes") has no caller in the workspace (`grep "\.navigate("` finds none); `CefEngine::load_source` answers `Unsupported` and the service starts a new renderer instead. The public function and its two doc mentions describe a path that is not taken.
**Fix:** Remove `navigate` (real and stub) and the `[CefHost::navigate]` mention in `FocusRequest::Navigation`, or wire it up if in-place theme switching is planned.

*Slice G4 (reported there as IN-01).*

### IN-15: A file whose name contains a literal `%XX` sequence cannot be served

**File:** `crates/sucrose-engine-web/src/origin.rs:118-122`
**Issue:** The double-decode guard refuses a path when decoding the already decoded text changes it. A real file name such as `100%Dance.mp4` or `Mix 100%Dark.png` is encoded by `page_url`/`generated_url` as `100%25Dance.mp4`, decodes once to the right name, and is then refused because `%Da` is a valid escape (`percent_decode_str(...).decode_utf8_lossy() != decoded`), so the page gets a 404 (`Reject::DoubleEncoded`, logged at info as a traversal). The same holds for `a%20b.mp4`. The resolver never decodes twice, so `%252e` can only ever mean the literal file name `%2e`, which is not a traversal; the guard adds nothing against traversal that the colon, dot-segment, backslash and canonical-root checks do not already give. This is defense in depth on a trust boundary, so it is kept as a defect report, not removed as unnecessary. The existing tests (`tests/origin.rs:81-82`) pin `%252e%252e/x` and `%2500` as refused, and `100%25.txt` as accepted, which is why the false positive is not caught.
**Fix:** Keep the guard for what matters and let literal percent text through: refuse only when the second decode produces a separator, colon, NUL or dot segment, for example check `second.contains(['/', '\\', ':', '\0'])` or `second.split('/').any(is_dots_segment)` instead of any change. Add a test with `100%Dance.mp4`.

*Slice G4 (reported there as IN-02).*

### IN-16: `pump_until` waits the full timeout when the completion handler is dropped without being called

**File:** `crates/sucrose-engine-webview2/src/host.rs:354-381`
**Issue:** `rx.try_recv()` is matched with `if let Ok(value)`, so `TryRecvError::Disconnected` (the handler and its sender were released without `Invoke`) is treated like `Empty`: the loop keeps pumping messages until `CREATE_TIMEOUT` (30 s) and then reports `TimedOut`. The surface thread is blocked in the meantime and the user sees nothing. `await_browser_exit` has the same shape with a 1.5 s bound, which is harmless.
**Fix:** `match rx.try_recv() { Ok(v) => return Ok(v), Err(mpsc::TryRecvError::Disconnected) => return Err(HostError::Setup(format!("{what} was abandoned"))), Err(mpsc::TryRecvError::Empty) => {} }`.

*Slice G4 (reported there as IN-03).*

### IN-17: The Video page starts at full engine volume until the first volume call arrives

**File:** `crates/sucrose-engine-web/src/pages/VideoContent.html:44-46` and `:155-159`
**Issue:** `var engineVolume = 100, propertyVolume = 100;` and `video.src = ...; SucrosePlay();` run during page parse, while the engine's `SucroseVolume(level)` (0 for a follower renderer, D-02/D-06) arrives only with the page calls after `on_load_end`. A follower or an unmuted-by-default renderer can therefore play a short burst of sound at 100 % before the call lands. The YouTube page already does it the safe way (`engineVolume = 0`, `e.target.setVolume(0)`).
**Fix:** Start the Video page with `engineVolume = 0` and call `SucroseApplyVolume()` once at the end of the script, so audio can only start after the engine has said the level; the engine's `volume_call` is always part of `engine_calls`.

*Slice G4 (reported there as IN-04).*

### IN-18: A missing main frame after the document-start script registration leaves the renderer on a blank page without an error

**File:** `crates/sucrose-engine-cef/src/browser.rs:1242-1244`
**Issue:** After `about:blank` is created and the script registered, the wallpaper address is loaded with `if let Some(frame) = browser.main_frame() { frame.load_url(...) }`. If `main_frame()` is `None`, nothing is loaded, nothing is logged, and `skip_blank` stays true, so `on_playing` never fires and the service sees a renderer that never plays and never fails.
**Fix:** Treat `None` as a start failure (`return Err(CefError::CreateBrowser)` after closing the browser) or at least `tracing::error!`.

*Slice G4 (reported there as IN-05).*

### IN-19: `ensure_file_with` leaves a partial temporary file when the write fails

**File:** `crates/sucrose-engine-web/src/pages.rs:204`
**Issue:** `fs::write(&temporary, bytes)?` returns early on a write error (disk full, quota) and leaves `<Name>Content.html.<pid>.tmp` behind in `<cache>/Content`; only the rename failure path removes it. The pid-suffixed names then pile up across renderers.
**Fix:** `if let Err(error) = fs::write(&temporary, bytes) { let _ = fs::remove_file(&temporary); return Err(error); }`.

*Slice G4 (reported there as IN-06).*

### IN-20: The CEF and WebView2 pumps duplicate about 400 lines of command handling

**File:** `crates/sucrose-engine-cef/src/engine.rs:42-100,544-735` and `crates/sucrose-engine-webview2/src/engine.rs:46-97,571-751`
**Issue:** `Command`, `queue`, `forward_input`, `drain`, `apply_pause`, `apply_properties`, `post_input`, `push_data`, `acquire_profile` and `debugging_port` are copies, differing only in the host calls. Any fix to one (WR-14 first) has to be made twice, and the copies are already drifting (CEF keeps a `State` struct with the move slot, WebView2 an `Arc<MoveSlot>` beside the state; CEF handles `Property` before the debug log, WebView2 inside the match). `sucrose-engine-web` already holds the shared pure parts (`PauseState`, `MoveSlot`, `PageState`).
**Fix:** Move the queue, the command enum and the `drain` loop into `sucrose-engine-web` behind a small `PageHost` trait (`execute_script`, `set_muted`, `freeze`/`thaw`, `post_to_widget`, `send_mouse_wheel`, `open_devtools`) that each engine implements.

*Slice G4 (reported there as IN-07).*

### IN-21: mpv ignores a `volume` Numberbox that libVLC honours

**File:** `crates/sucrose-engine-mpv/src/properties.rs:334-337, 343-345`
**Issue:** `apply` updates `levels.set_volume` only for `ControlKind::Slider` with key `volume`, then skips the generic `volume` write (`if key == "volume" && name == "volume" { continue; }`). A theme that declares `volume` as a Numberbox is dropped silently: no level update, no write. The libVLC path (`vlc/properties.rs:155`, `level_values` 167) accepts Slider and Numberbox.
**Fix:** Match `Slider { .. } | Numberbox { .. }` in the `volume` arm, as `level_values` does.

*Slice G5 (reported there as IN-01).*

### IN-22: mpv `mute` property goes to mpv's own mute, which on WASAPI is a session mute

**File:** `crates/sucrose-engine-mpv/src/properties.rs:174-179, 339`
**Issue:** For key `mute` the generic path writes `mute=yes` to mpv besides the combined `volume` level. D-045 and the libVLC/Media Foundation engines go out of their way to never set a Windows audio-session mute (the libVLC bindings leave out `libvlc_audio_set_mute` for that reason). mpv's WASAPI output implements `mute` with `ISimpleAudioVolume::SetMute`, which would mute the renderer's session. I could not run it here.
**Fix:** Verify with `cargo xtask audio-probe` (the `muted` field is in the output). If it mutes the session, treat `mute` like the volume: update `levels.muted`, write only the effective `volume`, and skip the `mute` write.

*Slice G5 (reported there as IN-02).*

### IN-23: libVLC start-failure reason reads thread-local `libvlc_errmsg` on the clock thread

**File:** `crates/sucrose-engine-vlc/src/player.rs:1220-1225, 587-600`
**Issue:** `start_failure()` calls `last_error()` (`libvlc_errmsg`) from the clock thread after an `EncounteredError` event. libVLC 3 keeps that message per thread and the error is raised on the input thread, so the text is usually "no reason given" or a stale message from an earlier call on the clock thread.
**Fix:** Keep the generic sentence for this path (drop `last_error()` here), and keep `last_error()` only where the failing call was made on the same thread (`open`, `begin`).

*Slice G5 (reported there as IN-03).*

### IN-24: `Player::wait_event` handles a disconnected channel that cannot occur

**File:** `crates/sucrose-engine-vlc/src/player.rs:1246-1249`
**Category:** necessity
**Issue:** The `Disconnected` arm sleeps for the timeout. The sender lives in `Shared`, and `Player` owns an `Arc<Shared>` (`shared`, and the raw clone in `data`) for its whole life, while the receiver is a field of the same `Player`. The channel cannot disconnect while `wait_event` can be called. (The mpv equivalent is real: its sender lives on the event thread.)
**Fix:** Treat `Disconnected` as `unreachable`-style: return `false` without the sleep, or fold it into the `Timeout` arm with a comment.

*Slice G5 (reported there as IN-04).*

### IN-25: mpv crate manifest lost its final newline

**File:** `crates/sucrose-engine-mpv/Cargo.toml:27`
**Issue:** `git diff` shows `workspace = true` replaced by the same text with "No newline at end of file". The other manifests of the slice end with a newline.
**Fix:** Restore the trailing newline (keep the file's existing CRLF in the working copy).

*Slice G5 (reported there as IN-05).*

### IN-26: bindgen-vlc requires every listed function, including ones the engine never calls

**File:** `xtask/src/bindgen_vlc.rs:28-72, 156`
**Issue:** `dynamic_link_require_all(true)` makes `sys::Vlc::from_library` fail for the whole library when any of the 42 listed names is missing. `libvlc_audio_get_volume`, `libvlc_video_get_adjust_int`, `libvlc_audio_output_set`, `libvlc_media_player_is_playing`, `libvlc_video_get_size` are not called by `player.rs`. A libVLC 3.x build lacking one of them (the loader accepts any 3.x) loads as `LoadFailed` for nothing.
**Fix:** Remove the unused names from `FUNCTIONS` and regenerate, or generate with optional symbols for them.

*Slice G5 (reported there as IN-06).*

### IN-27: GIF `load_source` ignores `settings.stretch`

**File:** `crates/sucrose-engine-gif/src/engine.rs:343-347`
**Issue:** mpv, libVLC and Media Foundation apply the new settings' stretch in `load_source`; the GIF engine stores only `looping`. `switch_source` (`render.rs:936-958`) does not call `set_stretch` either, so a LoadSource whose `PlaybackSettings.stretch` differs from the running one keeps the old fit. Today the service sends `SetStretch` separately, so this is a latent difference between engines.
**Fix:** In `load_source` also `self.queue(Command::Stretch(settings.stretch))`.

*Slice G5 (reported there as IN-07).*

### IN-28: Media Foundation output has no software device fallback

**File:** `crates/sucrose-engine-mf/src/output.rs:271-296`
**Issue:** `D3D11CreateDevice` is called with `D3D_DRIVER_TYPE_HARDWARE` only. On a machine or VM without a hardware D3D11 device the built-in player (the default video engine per D-006) fails at start with "the video output could not be created".
**Fix:** Retry with `D3D_DRIVER_TYPE_WARP` when the hardware call fails, or make the start failure hint name the mpv switch (it already does for codec failures, not for this one).

*Slice G5 (reported there as IN-08).*

### IN-29: libVLC dependency loading still searches the current folder and `PATH` after the system folders

**File:** `crates/sucrose-engine-vlc/src/loader.rs:338-345`
**Issue:** T-04-156 keeps the current folder and relative `PATH` entries out of the search for `libvlc.dll` itself, but `LOAD_WITH_ALTERED_SEARCH_PATH` resolves the DLL's own dependencies from its folder, then the system folders, then the current folder and `PATH`. A dependency missing from the first two places can still be taken from a user-writable folder.
**Fix:** Use `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` (libloading `load_with_flags`) so dependencies come only from the library's own folder and System32.

*Slice G5 (reported there as IN-09).*

### IN-30: `place_vlc` removes the working `vlc` folder before the replacement is moved in

**File:** `xtask/src/fetch_engines.rs:703-718`
**Issue:** After the staging folder is complete, `remove_dir_all(&target)` runs and then `rename(&staging, &target)`. If the rename fails (antivirus lock, permissions) the previous working `vlc` folder is already gone and only `vlc.new` is left, which the next run deletes first. The comment promises "swapped in only when complete".
**Fix:** Rename the old folder to `vlc.old` first, rename the staging folder in, then delete `vlc.old`; restore it when the second rename fails.

*Slice G5 (reported there as IN-10).*

### IN-31: Property parser lets a non-finite number through and then writes it as `null`

**File:** `crates/sucrose-core/src/properties.rs:430-438` (read), `:189-210` (write)
**Issue:** `number_field` accepts a numeric string with `text.trim().parse::<f64>()`, and Rust parses `"inf"`, `"infinity"` and `"NaN"`. A theme with `"value": "inf"` on a slider or numberbox reads as `f64::INFINITY`; `fields()` then builds `Value::from(f64::INFINITY)`, which serde_json turns into `null`. The written working copy and the page call get `"value": null`, and a later read turns it into 0.0. Data in the file changes silently.
**Fix:** reject non-finite results in `number_field` (`.filter(|n| n.is_finite())` before returning, same `wrong()` error).

*Slice G6 (reported there as IN-01).*

### IN-32: Stray duplicate-case key survives next to the computed `valuetext`

**File:** `crates/sucrose-core/src/properties.rs:534`
**Issue:** every other field is read with `take_field` (exact, then ASCII case-insensitive), but the dropdown drops the stored `valuetext` with `object.remove("valuetext")`, which is exact-case only. A file with `"ValueText": "x"` keeps that key in `extra`, and the writer emits it after the computed `valuetext`, so the file holds two spellings with possibly different text.
**Fix:** `let _ = take_field(&mut object, "valuetext");`.

*Slice G6 (reported there as IN-02).*

### IN-33: Unknown control types do not keep their field order as read

**File:** `crates/sucrose-core/src/properties.rs:503-508`
**Issue:** `original` is built after `take_field` removed `type`, then `type` is inserted again, so with `preserve_order` it moves to the last position (and `Type` spelled in any case becomes `type`). The module and `ControlKind::Unknown` docs say `raw` is "the whole control object as read". The content survives, only the order differs, so this is cosmetic, but the claim and the behaviour differ.
**Fix:** either build `original` before the `take_field` of `type` (and leave the key as spelled), or soften the doc text.

*Slice G6 (reported there as IN-03).*

### IN-34: Round-trip tests compare the re-read value with the first read, not with the file

**File:** `crates/sucrose-core/tests/properties.rs:48-97`, `crates/sucrose-core/tests/compatible.rs:48-87`
**Issue:** `round_trip` returns `(read(file), read(write(read(file))), text)` and the tests assert the two parsed values are equal. A parser that drops or rewrites something (a field, a key spelling, a number) drops it in both reads and the test still passes. The "lossless" claim of the module docs is therefore not proven by the real and showcase fixtures. In `compatible.rs` line 83 the `if !first.templates().is_empty()` is also always true after line 66.
**Fix:** also assert `serde_json::from_str::<Value>(&written)` equals the `Value` of the original fixture, after normalising what is intentionally changed (`valuetext`, `1` vs `1.0`, the `type` position).

*Slice G6 (reported there as IN-04).*

### IN-35: `chunks` hides an impossible overflow behind `unwrap_or(u16::MAX)`

**File:** `crates/sucrose-ipc/src/blob.rs:31-32`
**Category:** necessity
**Issue:** the comment says at most 43 parts fit a `u16`. That holds only while `BLOB_MAX` / `BLOB_CHUNK` stay as they are; if `BLOB_MAX` is raised past about 3 GiB or `BLOB_CHUNK` shrinks enough, `total` silently becomes 65535 with a different number of chunks, and the reader would wait for chunks that never come (until the 5 s window). Evidence the state cannot occur today: `BLOB_MAX = 2 MiB`, `BLOB_CHUNK = 48 KiB`, guarded by the length check on line 23.
**Fix:** state the invariant at compile time, `const _: () = assert!(BLOB_MAX.div_ceil(BLOB_CHUNK) <= u16::MAX as usize);`, and use `u16::try_from(..).expect("the blob cap bounds the chunk count")`.

*Slice G6 (reported there as IN-05).*

### IN-36: `PortalSettings::apply` ends in a catch-all that forwards any future change to the performance view

**File:** `crates/sucrose-ipc/src/portal.rs:962-966`
**Issue:** the last arm `performance => self.performance.apply(performance)` (and the `_ => {}` inside `PerformanceView::apply`) means a `SettingChange` variant added later and not handled here compiles and is silently ignored by the Portal's view; the test `apply_sets_exactly_the_field_a_change_names` only covers variants someone remembers to list. Not a bug today.
**Fix:** list the performance variants explicitly in the `PortalSettings::apply` match (or have `PerformanceView::apply` return a bool and assert in a test that every variant is claimed by exactly one view).

*Slice G6 (reported there as IN-06).*

### IN-37: Doc comments of two functions are merged in os_windows.rs

**File:** `crates/sucrose-platform/src/os_windows.rs:161-174`
**Issue:** The doc of `monotonic_ns` ("QueryPerformanceCounter scaled to nanoseconds...") sits directly above the doc of `disconnect_pipe`, so rustdoc shows both on `disconnect_pipe` and `monotonic_ns` has none.
**Fix:** Move the first paragraph down to `monotonic_ns`.

*Slice G7 (reported there as IN-01).*

### IN-38: CLAUDE.md status and engine list are stale

**File:** `CLAUDE.md` (Status section and non-negotiable 3)
**Issue:** The file still says "M0 ... is in place; no product feature exists yet" and "libmpv now; libVLC and CEF later", while Phase 4 ships CEF, WebView2, libVLC, mpv, GIF, Media Foundation and the data hub (D-036). The workspace line was updated in this phase, these two were not; the file's own rule is to keep the docs true in the same change.
**Fix:** Update the Status paragraph (current phase from `.planning/STATE.md`) and the engine sentence.

*Slice G7 (reported there as IN-02).*

### IN-39: The Pinger doc understates how long its thread can run after drop

**File:** `crates/sucrose-sysinfo/src/network.rs:203-205`, `network.rs:432-438`
**Issue:** The doc says dropping ends the thread "after the echo in progress (at most about two seconds)". `PingBackend::online` calls the blocking system resolver for up to eight hosts in turn, and a resolver timeout is often several seconds per host, so the detached thread can outlive the drop by far more. Nothing is blocked (the thread is detached), but the claim and any timing assumption based on it are wrong.
**Fix:** Reword the doc, or check the stop channel between the host lookups (pass a `&dyn Fn() -> bool` to `online`).

*Slice G7 (reported there as IN-03).*

### IN-40: `CERT_E_REVOCATION_FAILURE` is not treated as "revocation unknown"

**File:** `crates/sucrose-platform/src/os_windows/trust.rs:74-84`
**Issue:** `classify` maps only `CRYPT_E_NO_REVOCATION_CHECK` and `CRYPT_E_REVOCATION_OFFLINE` to the offline fallback; `CERT_E_REVOCATION_FAILURE` (0x800B010E), a documented WinVerifyTrust result when a revocation source cannot be reached, falls into `Untrusted` and the install is refused offline. The direction is safe (fails closed), but it may contradict the module doc that promises the repeat without revocation. I could not confirm on a machine which code the OS returns offline; verify with the network disabled.
**Fix:** If the offline run returns 0x800B010E, add it to the `RevocationUnknown` arm and extend `os_verdicts_are_told_apart_and_unknown_ones_fail_closed`.

*Slice G7 (reported there as IN-04).*

### IN-41: A timed-out installer keeps running while the caller sees a failure

**File:** `crates/sucrose-platform/src/os_windows/installer.rs:20-21`, `installer.rs:56-70`
**Issue:** After 30 minutes `WaitForSingleObject` times out, the handle is closed and `Err(Failed)` is returned, but the installer process is left running. The caller then offers a retry, which can start a second concurrent installer (the VC++ bootstrapper uses a mutex, other installers do not). The thread is also blocked for up to 30 minutes with no cancel path (`cancel` in install.rs is not consulted during the wait).
**Fix:** Wait in slices (for example 500 ms) and return early when a cancel flag is set, and document or surface "installer still running" as its own error so the caller does not start another.

*Slice G7 (reported there as IN-05).*

### IN-42: `embed` can leave the program's window hidden when `SetParent` fails

**File:** `crates/sucrose-platform/src/os_windows/app.rs:259-280`
**Issue:** `embed` first queues `SWP_HIDEWINDOW` for the program's window, then changes the styles. On a `SetParent` error it restores style and ex-style and returns, but the window stays hidden and the comment says "The window stays what it was". The renderer ends as a failed start in that case, so the effect is small, but the program (if it survives) has an invisible window.
**Fix:** On the error path also queue `SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS`, or fix the comment.

*Slice G7 (reported there as IN-06).*

---

_Reviewed by seven parallel gsd-code-reviewer passes (sonnet), merged by the execute-phase orchestrator._
_Id map: G1 WR-01 → WR-01; G1 WR-02 → WR-02; G1 WR-03 → WR-03; G1 WR-04 → WR-04; G1 WR-05 → WR-05; G1 IN-01 → IN-01; G1 IN-02 → IN-02; G1 IN-03 → IN-03; G1 IN-04 → IN-04; G2 WR-01 → WR-06; G2 WR-02 → WR-07; G2 WR-03 → WR-08; G2 WR-04 → WR-09; G2 IN-01 → IN-05; G2 IN-02 → IN-06; G2 IN-03 → IN-07; G2 IN-04 → IN-08; G3 CR-01 → CR-01; G3 WR-01 → WR-10; G3 WR-02 → WR-11; G3 WR-03 → WR-12; G3 WR-04 → WR-13; G3 IN-01 → IN-09; G3 IN-02 → IN-10; G3 IN-03 → IN-11; G3 IN-04 → IN-12; G3 IN-05 → IN-13; G4 WR-01 → WR-14; G4 WR-02 → WR-15; G4 IN-01 → IN-14; G4 IN-02 → IN-15; G4 IN-03 → IN-16; G4 IN-04 → IN-17; G4 IN-05 → IN-18; G4 IN-06 → IN-19; G4 IN-07 → IN-20; G5 WR-01 → WR-16; G5 WR-02 → WR-17; G5 WR-03 → WR-18; G5 WR-04 → WR-19; G5 IN-01 → IN-21; G5 IN-02 → IN-22; G5 IN-03 → IN-23; G5 IN-04 → IN-24; G5 IN-05 → IN-25; G5 IN-06 → IN-26; G5 IN-07 → IN-27; G5 IN-08 → IN-28; G5 IN-09 → IN-29; G5 IN-10 → IN-30; G6 WR-01 → WR-20; G6 WR-02 → WR-21; G6 IN-01 → IN-31; G6 IN-02 → IN-32; G6 IN-03 → IN-33; G6 IN-04 → IN-34; G6 IN-05 → IN-35; G6 IN-06 → IN-36; G7 CR-01 → CR-02; G7 WR-01 → WR-22; G7 WR-02 → WR-23; G7 WR-03 → WR-24; G7 WR-04 → WR-25; G7 WR-05 → WR-26; G7 IN-01 → IN-37; G7 IN-02 → IN-38; G7 IN-03 → IN-39; G7 IN-04 → IN-40; G7 IN-05 → IN-41; G7 IN-06 → IN-42._

# Sucrose (Rust rewrite)

## What This Is

Sucrose is an open-source live wallpaper engine: Video, GIF, Web, URL, YouTube and Application wallpapers, with audio-reactive and system-status data for web wallpapers. The `develop-rust` branch rewrites the Windows-only C# (WPF) app from scratch in Rust for Windows, macOS and Linux, keeping every existing feature and improving them where possible. It serves today's Sucrose users on Windows first, then macOS and Linux users.

## Core Value

An existing user upgrades and loses nothing (themes, store, web wallpapers and their JavaScript API, settings migrated automatically) while the new app uses less memory and CPU than the C# one. Feature parity serves these two goals.

## Requirements

### Validated

- ✓ Cargo workspace at the repo root (`crates/`, `apps/`, `xtask/`) with `[workspace.dependencies]` and `[workspace.lints]`; `src/` and `exp/` excluded (D-011) — M0
- ✓ `rust-toolchain.toml` (1.99.0), `rustfmt.toml`, `clippy.toml`, `deny.toml` (all dependencies pass the license list) — M0
- ✓ CI workflow `.github/workflows/rust.yml`: fmt; clippy `-D warnings` and tests on Windows, Ubuntu and macOS; cargo-deny (first CI run green on Windows, Ubuntu and macOS: run 44968506512) — M0
- ✓ `sucrose-log`: daily rolling log files under `Log/`; `SUCROSE_DATA_DIR` and `SUCROSE_LOG` overrides — M0
- ✓ `sucrose-core` (paths) and `sucrose-platform` (trait + stubs for all three OSes) — M0
- ✓ `apps/sucrose` (service stub) and `apps/sucrose-portal` (empty GPUI window, built from scratch) — M0
- ✓ `cargo xtask ci` runs the CI checks locally — M0
- ✓ CI green on Windows x86/x64/ARM64, macOS arm64 (x86_64 checked) and Linux x86_64/aarch64 (runs 44968506512, 44978158638) — Phase 1 (red again on develop-rust since 2026-11-22; see STATE.md Blockers/Concerns and 04-VERIFICATION.md W-1, W-2)
- ✓ A video theme plays behind the desktop icons on every monitor on Windows (libmpv), survives explorer restarts and monitor changes, pauses for fullscreen apps; RAM/CPU measured against the C# MpvPlayer + Backgroundog (final M1 build: 299 MB, 0.43 % CPU, 16.4 % GPU on the RTX 3050) — Phase 2 (M1). Accepted limitation G-02-7 (D-031): after a display change, a monitor outside explorer's desktop window shows the static Windows wallpaper until explorer moves that window
- ✓ Service with one IPC and single instance, optional modules that do not start when disabled, versioned `Setting/Sucrose.json` with atomic writes and automatic migration of legacy `Setting/*.json` (D-032); the Portal shows the library (sort, search, paging, hover previews, corrupt themes to the bin, library move), applies wallpapers through the service and persists settings; start with the OS (D-034); light, dark or OS theme with Mica, Acrylic or Tabbed backdrop; library memory stays bounded (500-theme D-25 rerun on the final build: working set final 163 MB against 168) — Phase 3 (M2)
- ✓ Every wallpaper type plays on Windows on every engine that supports it: GIF/APNG/WebP on the built-in renderer; Video on libmpv, libVLC (pinned 3.0.24 in a `vlc` folder, D-047) and the built-in Media Foundation player (D-048); Web, URL and YouTube on WebView2 and CEF (pinned dist, delay-loaded, D-036) with the C#-compatible JavaScript API (system data, audio spectrum, media session, input forwarding); Application wallpapers in their renderer's job (D-049). Engine detection with install hints and a reported fallback; display modes (per display, span, duplicate, a different wallpaper per monitor kept by a stable monitor id, D-042) and stretch modes; property editing with all ten control types, and a Use in place that carries the new theme's set (D-050); every performance rule with the legacy timings, a Heavy pause that releases engine resources behind a held picture and never suspends a process (D-044); TLS validated by default (D-037). Verified 7/7 and UAT 6/6 on 2026-12-02; numbers in `docs/MEASUREMENTS.md`. Accepted: libVLC shows 1-2 s of black on a Use in place (F-91-1); the first CEF start after a build or a long pause stays black for 5-12 s while the antivirus scans the CEF files; with the legacy defaults a key typed in another application reaches a Web or URL page (CR-02, AR-04-21) — Phase 4 (M3)
- ✓ Product features on Windows: the Soferity store (browse, search, install, report, review; v8 endpoints until the API rewrite, D-022); theme create, edit, import, export, share and publish; wallpaper cycling; the lock screen wallpaper with live Video and GIF playback through Sucrose's credential provider DLL and a still-picture fallback (D-068, D-069); hide desktop icons, the OS wallpaper from the thumbnail and stay awake (D-065); display preferences; 25 languages with right-to-left layout; Discord Rich Presence; crash reports and telemetry behind consent and the existing opt-outs (D-062); an own installer, updater and uninstaller in LocalAppData\Sucrose\App that migrate the C# install and install only Ed25519-verified updates (D-063, D-066), signed through SignPath Foundation (D-064; proven at test-signing level). Verified 6/6 and UAT complete on 2026-12-17 (16 passed, 2 deferred). Open before the first signed release: the privacy policy's retention and deletion texts and the first tag run with --require-signed (ROADMAP backlog 999.1, 999.2) — Phase 5 (M4)

### Active

- [ ] macOS: every `docs/FEATURES.md` row macOS allows; everything else reported through platform capabilities, never faked — M5
- [ ] Linux, X11 first, then Wayland compositors, under the same rule — M6
- [ ] Parity sign-off: every `docs/FEATURES.md` row ported or covered by an accepted decision; C# code removed; docs and `CLAUDE.md` rewritten — M7
- [ ] Legacy problems are fixed, not carried over: TLS validation, verified updates, CEF path traversal, crash reports despite opt-out, non-atomic settings, restart loops, known bugs (`docs/FEATURES.md` → "Legacy problems not to carry over")

### Out of Scope

- GitHub store server, GitHub update source, personal access token, theme report GitHub issue template — Soferity API only (D-020)
- Donate page, advertising settings and `Donate.json` migration — removed (D-023)
- Commandog trampoline and the Pipe/Signal/Transmission channels as contracts — replaced by one IPC (D-008, D-009)
- Bundling the WebView2 Runtime or the VC++ Redist — user-side prerequisites, detected with download hints (D-028)
- A web runtime in the core or the UI — GPUI via gpui-kit (D-004)
- Building on `exp/GPUI/Sucrose.Portal` — throwaway experiment, not the base of `apps/sucrose-portal`
- Faking what an OS cannot do (for example Application wallpapers on macOS or Wayland) — reported through platform capabilities (D-002)
- Changing `src/` (legacy C#) — read-only reference until it is removed at M7 (D-016)

## Context

- **Legacy reference:** the C# app in `src/` (read-only). Exact behavior, settings keys, file formats and the JavaScript API are in `docs/legacy/` (`portal.md`, `services.md`, `engines.md`, `formats.md`, `lock-screen.md`). The lock screen exists only on branch `lock-screen-native` (112de37f).
- **Living docs:** `docs/DECISIONS.md` (decision log, append-only), `docs/FEATURES.md` (parity checklist with per-OS support), `docs/ARCHITECTURE.md` (target processes, crates, traits), `docs/PORTING.md` (porting procedure, NuGet → crate mapping), `docs/GPUI.md` (UI notes). `.planning/` holds the requirements, roadmap and phase work; measurements are in `docs/MEASUREMENTS.md`.
- **Process model (D-008, D-009):** `sucrose` service (always on while a wallpaper is active), `sucrose --render` (one renderer per wallpaper surface, crash-isolated), `sucrose-portal` (only while its window is open); all talk over one local-socket IPC.
- **UI:** GPUI via `gpui-kit 0.13` on Rust 1.100.1 (D-056), with `gpui-pre`, `gpui-pre-windows` and `gpui-pre-d3d11` taken from the Taiizor/gpui-pre fork (D-059, D-061, D-067). Prototype numbers: window in ~0.3 s, ~90 MB on the settings page, ~142 MB with 30 thumbnails; the real Portal (Phase 3) decodes thumbnails at card size into a bounded cache (64 images / 48 MiB), releases images from the GPUI atlas and keeps library paging inside the D-25 rule (`docs/MEASUREMENTS.md`).
- **Environment:** the maintainer works on Windows 11 from WSL2 and PowerShell. `cargo` in WSL is the Windows toolchain; Linux builds run in Docker or CI; macOS builds run in CI and need a real Mac for manual testing.
- **Open questions:** store and update protocol deferred to the API rewrite, v8 endpoints until then (D-022); Linux package formats (M6); Apple Developer ID; the SignPath release certificate for the first signed release (D-064; ROADMAP backlog 999.1, 999.2). Resolved in Phase 5: the update signature is Ed25519 (D-063); the lock screen plays live through a credential provider DLL (D-068, D-069).

## Constraints

- **Compatibility**: themes (`SucroseInfo.json`, `SucroseProperties.json`, `SucroseCompatible.json`, archives) and the web JavaScript API stay compatible; legacy settings are migrated automatically; proven with fixture tests — D-007
- **Platforms**: Windows, macOS and Linux from the first commit, parity order Windows → macOS → Linux; OS-specific code only in `sucrose-platform` and engine crates — D-002; target architectures Windows x86, x64 and ARM64, macOS arm64 + x86_64 as one universal binary, Linux x86_64 and aarch64 — D-027
- **Tech stack**: Rust edition 2024 on the pinned stable toolchain; `rustfmt` and `clippy -D warnings`; C/C++ only through FFI — D-001
- **UI**: GPUI via an exactly pinned `gpui-kit`; one design language on every OS — D-004
- **Engines**: engine binaries (libmpv now; libVLC and CEF in M3) ship inside the package, pinned and hash-verified by `cargo xtask fetch-engines`, loaded at runtime with own `bindgen` bindings via `libloading`; the WebView2 Runtime and VC++ Redist stay user-installed prerequisites with download hints — D-028, D-013
- **Safety**: `unsafe` only in `sucrose-platform` and engine/FFI crates, each block with a `// SAFETY:` comment — D-011
- **Performance**: optional modules never start when disabled (D-008); user-visible changes are measured (RAM/CPU, release build) and notable numbers recorded in `docs/MEASUREMENTS.md`
- **Dependencies**: port the capabilities Sucrose uses, not whole packages (D-010); licenses must pass `cargo-deny` (GPL-3.0 compatible)
- **Security**: TLS validation on, installers and updates verified before they run, crash reports respect the opt-out — D-017, D-019
- **Signing**: Windows signed with signtool, certificate location from environment variables; macOS unsigned until a Developer ID exists — D-025
- **Defaults**: legacy defaults are kept (`StoreAdult`, `TelemetryData`, `ExceptionData` = true) — D-024
- **Repository**: everything committed works from WSL and PowerShell; automation lives in `xtask` (D-014); no symlinks, no `/mnt/...` paths

## Key Decisions

The authoritative, append-only log is `docs/DECISIONS.md` (D-001 … D-069). The ones that shape the roadmap most:

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| Rewrite from scratch in Rust (D-001) | Cross-platform, lower RAM/CPU for an always-on app, single native binaries | — Pending |
| Windows, macOS, Linux; parity order Windows → macOS → Linux (D-002) | Existing users and the reference implementation are on Windows | — Pending |
| Keep every feature, improve where possible, record behavior changes (D-003) | Nobody loses a feature on upgrade | — Pending |
| UI is GPUI through gpui-kit (D-004) | No web runtime in the core | — Pending |
| Engine binaries ship in the package (D-028, supersedes D-005); built-in GIF and OS video (D-006) | Parity with the C# package, which bundled libmpv, libVLC and CEF | — Pending |
| Keep theme/API formats, migrate settings automatically (D-007) | Existing themes, store and web wallpapers keep working | — Pending |
| Modular service, one renderer per wallpaper, Portal only while open (D-008) | Crash isolation, near-idle cost | — Pending |
| One IPC: local sockets with postcard (D-009) | Speed; same endpoint gives single instance | — Pending |
| Own installer, updater and uninstaller (D-019) | Full control, verified updates | ✓ Phase 5 (D-063, D-066) |
| GitHub integrations removed (D-020) | Soferity API only | — Pending |
| Lock screen wallpaper in scope (D-026) | Maintainer decision; mechanism decided before it is built | ✓ Phase 5 (live playback, D-068, D-069) |
| Target architectures: Windows x86, x64 and ARM64; macOS arm64 + x86_64 as one universal binary; Linux x86_64 and aarch64 (D-027) | Keep every Windows architecture the legacy app shipped; add ARM64 Linux and both macOS architectures | — Pending |
| Roadmap and phase work move to `.planning/` (GSD); Phase 1–8 = M0–M7, each phase title carries its M label (e.g. "Phase 2: M1 — Video wallpaper on the desktop (Windows)"; GSD needs the colon after the phase number) | One planning system; GSD phases may commit | — Pending |
| Wait for explorer after a display change, no fallback window; G-02-7 is an accepted limitation (D-031) | The 02-26 spike caught 8 of 8 moves and every episode ended in 1.73-2.11 s; a fallback window would cover the static wallpaper but fight explorer | ✓ Accepted at the 02-26 checkpoint (Phase 2) |
| Settings live in `Setting/Sucrose.json`, versioned, written atomically, with the service as the only writer (D-032) | Legacy files are migrated once and never modified; a kill during a write never corrupts settings | ✓ Phase 3 |
| The Portal talks to the service over the one endpoint, routed by its first message (D-033) | One IPC and one single-instance mechanism for service, renderers and Portal | ✓ Phase 3 |
| Sucrose's own start entry is `Sucrose.Service`, separate from the C# entry (D-034) | The C# install keeps its own entry; Sucrose only detects it | ✓ Phase 3 |
| Automated checks of window backdrops may copy the screen (D-035) | PrintWindow captures no content under Acrylic, so backdrop checks need a real screen capture | ✓ Phase 3 |
| CEF is built against the pinned dist and delay-loaded (D-036) | CEF is about 430 MB unpacked; the always-on service never maps `libcef.dll`, only Web renderers and CEF subprocesses do | ✓ Phase 4 |
| Web engines validate TLS certificates by default; "Allow invalid certificates" restores the legacy behavior (D-037) | The C# engines accepted every certificate ("TLS validation disabled everywhere") | ✓ Phase 4 |
| One virtual origin and Rust-owned web data; the primary monitor keeps the persistent web profile (D-038, D-040) | Every theme keeps a fixed address without a local port to protect; two browsers on one profile folder corrupt it | ✓ Phase 4 |
| A Heavy pause releases engine resources and keeps the last picture; no process is ever suspended (D-044) | The C# Heavy pause suspended processes, which PLAY-05 forbids | ✓ Phase 4 |
| Web wallpapers are muted per page, never by an audio session mute (D-045) | Windows remembers a session mute per executable, and the WebView2 runtime is shared with other applications | ✓ Phase 4 |
| The built-in video player is Media Foundation's media engine (D-048); libVLC 3.0.24 is pinned and shipped in a `vlc` folder next to the executable (D-047) | Parity with the legacy NebulaLive player and the C# libVLC package, hash-verified like the other engines (D-028) | ✓ Phase 4 |
| Application wallpapers run in their renderer's job and embed the program's own main window (D-049) | The whole program tree ends with its renderer; no shell, no elevation | ✓ Phase 4 |
| GPUI comes from the Taiizor/gpui-pre fork: gpui-pre, gpui-pre-windows and gpui-pre-d3d11 (D-059, D-061, D-067) | Right-to-left text wraps in reading order, links dropped from a browser reach the library, and a window opens on the next adapter or WARP when its renderer cannot be built | ✓ Phase 5 |
| Update packages carry an Ed25519 signature file (D-063); installs go to LocalAppData\Sucrose\App with stage, verify and swap (D-066) | Verified updates (D-019) without admin rights; a failed install leaves the working Sucrose in place | ✓ Phase 5 |
| Releases are signed through SignPath Foundation in GitHub Actions (D-064) | Free open-source code signing; no certificate on the maintainer's machines | ✓ Phase 5 (test-signing; release certificate pending) |
| Lock screen: live playback through Sucrose's credential provider DLL in one Program Files folder with signature parity, the medium over a pipe (D-068, D-069) | The S1 run showed the unlock works with the hook; a still picture remains the fallback where live cannot run | ✓ Phase 5 |
| Consent before any post, a random installation ID, the store search only (D-062) | Issue #213: nothing is sent before the user answers | ✓ Phase 5 |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition** (via `/gsd-transition`):
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone** (via `/gsd-complete-milestone`):
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-12-17 after Phase 5*

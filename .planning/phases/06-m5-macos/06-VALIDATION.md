---
phase: "06"
slug: "m5-macos"
# status lifecycle: draft (seeded by plan-phase) → validated (set by validate-phase §6)
# audit-milestone §5.5 distinguishes NOT-VALIDATED (draft) from PARTIAL (validated + nyquist_compliant: false) (#2117)
status: draft
nyquist_compliant: false
wave_0_complete: false
created: "2026-12-17"
---

# Phase 06 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution. Source: 06-RESEARCH.md "Validation Architecture". The phase is planned in rounds; each round's plans add their rows to the per-task map.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | Rust built-in test harness via cargo (Rust 1.100.1, edition 2024); GPUI test context (`gpui` with `test-support`) and `Window::render_to_image` for Portal captures; tracing capture through `crate::test_log::with_subscriber` in apps/sucrose |
| **Config file** | workspace `Cargo.toml`, `rust-toolchain.toml`; `.github/workflows/rust.yml` (macos-latest arm64 leg and the x86_64-apple-darwin check); new in this phase: `.github/workflows/macos-probe.yml` and an Intel leg |
| **Quick run command** | `cargo test -p <touched crate>` on the Windows host for pure code; Linux container: `cargo clippy -p <crate> --target aarch64-apple-darwin --all-targets -- -D warnings` for the crates the container can reach |
| **Full suite command** | `cargo xtask ci` locally (Windows); the CI macOS job runs `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` |
| **Estimated runtime** | ~2 min warm locally (Phase 5 gate: 117 s, `-j 4`); a macOS CI leg takes longer and is read after each wave's push |

---

## Sampling Rate

- **After every task commit:** the crate's `cargo test` on the Windows host plus the container cross-clippy for the macOS target.
- **After every plan wave:** `cargo xtask ci` locally; after the maintainer's push, read the macOS arm64 job (and the Intel leg once it exists); workflows are not dispatched by hand.
- **Before `/gsd-verify-work`:** full workspace green on every CI leg, the macOS packages built and verified on the runner, then the single real-Mac session (D-01); real-Mac items not run stay "unproven" (Phase 5 precedent).
- **Each round:** planned only after the previous round executed (06-CONTEXT D-38).
- **Max feedback latency:** 180 seconds locally; one CI run per wave for macOS-only code.

---

## Where Each Check Runs

| Place | What it proves | What it cannot prove |
|-------|----------------|----------------------|
| Windows local gate | pure logic compiled on every OS: geometry/scale conversion, tray entry structure, plist and InfoPlist.strings builders, Remote/Virtual matchers over a process list, fullscreen decision over a window list, update swap rules on temp folders, sig naming tests, capability-to-UI mapping, FEATURES.md macOS-column scan | any objc2 call (it is cfg-gated away) |
| Linux container cross-clippy | the macOS-gated code type-checks and lints for aarch64-apple-darwin and x86_64-apple-darwin on the reachable crates | linking, runtime, the three Apple-SDK crates |
| macOS CI runner (arm64, macOS 26) | build, clippy, tests including objc2 calls: monitors, window creation (if the probe shows a WindowServer), tray creation, sysctl/IOKit reads, dylib load of libmpv/libvlc/CEF, engine start against a fixture, IPC socket permissions and peer-uid refusal, package build, codesign verify and requirement check, dmg create/attach/copy/detach, update swap on a real bundle, GPUI render_to_image captures of the Portal | permission prompts, macOS 14, real GPU, Apple's wallpaper compositing at the desktop level (unless the probe says yes) |
| macOS CI runner (Intel) | native x86_64 slices of the above | same |
| Real Mac (one session) | V4, V13: audio tap prompt, Input Monitoring, Accessibility, SMAppService approval, Finder restart for icons, Aerial warning, Local Network, TCC persistence across an update, Open Anyway first launch, window level on the real wallpaper, media session | Intel (D-01) |


## Phase Requirements to Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| MAC-01 | scale/rect conversion, stable monitor id, fullscreen decision, debounce | unit (all OS) | cargo test -p sucrose-platform geometry | existing geometry.rs; new macOS tests Wave 0 |
| MAC-01 | desktop window exists on every NSScreen, level, collection behavior, Retina size | macOS runner integration | cargo test -p sucrose-platform --test macos_surface (name proposed) | Wave 0 (new) |
| MAC-01 | tracer: service + renderer + libmpv plays a Video fixture, renderer reports Playing | macOS runner integration | cargo test -p sucrose --test macos_tracer (proposed) | Wave 0 (new; needs a video fixture, see gaps) |
| MAC-02 | engine availability for mpv, VLC, CEF (installed / missing / wrong architecture) | unit + runner | cargo test -p sucrose-engine choice; runner load tests per engine crate | choice.rs tests exist; engine load tests new |
| MAC-02 | WKWebView page loads a theme through the origin strategy; AVFoundation plays H.264 | macOS runner | per-crate tests | Wave 0 (new) |
| MAC-03 | sysctl/IOKit readers fill the Bios/Motherboard keys; battery; GPU list | macOS runner | cargo test -p sucrose-sysinfo | Wave 0 (new macOS module tests) |
| MAC-03 | spectrum math reused; tap lifecycle code compiles; permission note states | unit + GPUI capture | cargo test -p sucrose-sysinfo visualizer; Portal tests | visualizer exists |
| MAC-03 | adapter "test" exit code gates the media session; bundled perl path | macOS runner | cargo test with the built adapter | Wave 0 (new) |
| MAC-04 | tray entries build on macOS; status item created | macOS runner | cargo test -p sucrose-platform tray | Wave 0 |
| MAC-04 | status mapping (Enabled, RequiresApproval, NotRegistered, NotFound) and plist text | unit (all OS) | cargo test -p sucrose-platform autostart | autostart.rs tests exist; mapping Wave 0 |
| MAC-05 | bundle layout, rpaths, deployment target, codesign requirement is not a cdhash, dmg attach and copy | macOS runner via cargo xtask package --os macos then xtask verify-package | cargo xtask verify-package (extended) | Wave 0 (new) |
| MAC-05 | Ed25519 + naming + swap + translocation refusal + failure keeps the old app | unit (all OS) + runner | cargo test -p sucrose-update; -p sucrose-platform install | partly existing |
| MAC-06 | no ? left in the macOS column; every unsupported capability has a UI note | unit scan + GPUI capture | cargo test -p xtask features_macos (proposed); Portal capability tests | Wave 0 (new test) |


---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 06-01-T1 | 06-01 | 1 | MAC-01, MAC-02 | T-06-01, T-06-03 | probe runs with contents: read, captures under a watchdog | CI probe | yaml parse + grep (local); macos-probe.yml at push 1 | ❌ W0 | ⬜ pending |
| 06-01-T2 | 06-01 | 1 | MAC-01 | — | Intel legs, minos 14.2, no fail-fast | CI config | yaml parse (local); rust.yml at push 1 | ✅ | ⬜ pending |
| 06-01-T3 | 06-01 | 1 | MAC-01, MAC-02 | — | verdict recorded from artifacts | CI record | 06-PROBE.md key check | ❌ W0 | ⬜ pending |
| 06-02-T1 | 06-02 | 2 | MAC-02 | T-06-04, T-06-07 | archive and per-file sha256 before use; plain names only | unit | cargo test -p xtask fetch_engines | ✅ | ⬜ pending |
| 06-02-T2 | 06-02 | 2 | MAC-02 | T-06-05 | snapshot identity checked against the 2026-11-13 hash | unit + local run | cargo test -p xtask mirror_libmpv; fetch-engines --from | ❌ W0 | ⬜ pending |
| 06-02-T3 | 06-02 | 2 | MAC-02 | T-06-06 | releases list order unchanged, rollback otherwise | release check | fetch-engines from the release URLs | ❌ W0 | ⬜ pending |
| 06-03-T1 | 06-03 | 2 | MAC-01 | T-06-08, T-06-09 | AppKit only on the main thread | unit + container clippy; runner test | cargo test -p sucrose-platform; macos_main_thread (CI) | ❌ W0 | ⬜ pending |
| 06-03-T2 | 06-03 | 2 | MAC-01 | T-06-10 | uid from getuid | unit (Linux container) | cargo test -p sucrose-platform --lib unix | ❌ W0 | ⬜ pending |
| 06-04-T1 | 06-04 | 3 | MAC-01 | T-06-11, T-06-13, T-06-14 | private folder, 0600 socket, lock, length limit | unit (Windows) + socket tests (Linux container) | cargo test -p sucrose-ipc | ❌ W0 | ⬜ pending |
| 06-04-T2 | 06-04 | 3 | MAC-01 | T-06-12 | peer euid checked after accept and connect | unit + container | cargo test -p sucrose-ipc | ❌ W0 | ⬜ pending |
| 06-05-T1 | 06-05 | 3 | MAC-01 | T-06-15, T-06-16 | the window ignores clicks; rectangles map without overlap | unit (every OS) | cargo test -p sucrose-platform --lib geometry::mac | ❌ W0 | ⬜ pending |
| 06-05-T2 | 06-05 | 3 | MAC-01 | T-06-17 | window list read with type checks | runner test | macos_main_thread (CI) | ❌ W0 | ⬜ pending |
| 06-06-T1 | 06-06 | 3 | MAC-02 | — | render symbols resolve from the pinned library | ignored test (Windows) | cargo test -p sucrose-engine-mpv --test load -- --ignored --exact loads_the_fetched_libmpv_by_absolute_path | ✅ | ⬜ pending |
| 06-06-T2 | 06-06 | 3 | MAC-02 | T-06-18, T-06-19, T-06-20 | absolute paths only, no PATH, no DYLD_ | unit | cargo test -p sucrose-engine-mpv | ✅ | ⬜ pending |
| 06-07-T1 | 06-07 | 4 | MAC-02 | T-06-21, T-06-22 | render context freed before the handle | container clippy; runner test | cargo test -p sucrose-engine-mpv; macos_render (CI) | ❌ W0 | ⬜ pending |
| 06-07-T2 | 06-07 | 4 | MAC-02 | — | size follows the surface | runner test | cargo test -p sucrose-engine-mpv --test macos_render -- --ignored (CI) | ❌ W0 | ⬜ pending |
| 06-07-T3 | 06-07 | 4 | MAC-02 | — | software path only when the probe found no OpenGL | conditional | 06-PROBE.md gl_context branch | ✅ | ⬜ pending |
| 06-08-T1 | 06-08 | 5 | MAC-01, MAC-02 | T-06-24 | no process left after the test | runner integration | cargo test -p sucrose --test macos_tracer -- --ignored --test-threads=1 (CI) | ❌ W0 | ⬜ pending |
| 06-08-T2 | 06-08 | 5 | MAC-01, MAC-02 | T-06-26 | libmpv cache re-verified by fetch-engines | CI config | yaml parse (local) | ✅ | ⬜ pending |
| 06-08-T3 | 06-08 | 5 | MAC-01, MAC-02 | T-06-25 | evidence recorded, docs from the record | CI record | 06-08-ci.txt checks | ❌ W0 | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] .github/workflows/macos-probe.yml and xtask/data/macos-probe/DesktopLevel.swift (D-01).
- [ ] macOS video fixture: the tests that read the tone video are Windows-only today (rust.yml makes it on Windows legs); the macOS leg needs a fixture route (synth-library --video-file with a committed or CI-made file; ffmpeg is not guaranteed on the image) before the tracer test.
- [ ] rust.yml: MACOSX_DEPLOYMENT_TARGET=14.2 env, an Intel leg (macos-15-intel), the tracer test step.
- [ ] xtask engines.toml os dimension and macOS rows; fetch-engines dylib/dmg/framework layouts.
- [ ] A macOS test helper that fails loudly when no WindowServer session exists (never silently skips).
- [ ] Docs: new DECISIONS entries (next free number after D-069) and FEATURES cells at the end of each round (D-37).

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| System audio tap prompt, grant and denial (D-09, D-10) | MAC-03 | TCC prompts cannot be answered on a hosted runner | one batched real-Mac session (D-01), runbook in Turkish inside the question |
| Input Monitoring and Accessibility prompts (D-11, D-13) | MAC-03, MAC-06 | TCC prompts | same session |
| SMAppService approval or the user-LaunchAgent fallback, "Allow in the Background" (D-07, D-19) | MAC-04 | Background Task Management UI on a user Mac | same session |
| Finder restart for Hide desktop icons (D-23), Aerial/dynamic wallpaper warning (D-25) | MAC-01 | needs the user's real desktop | same session |
| Gatekeeper "Open Anyway" first launch, update in place keeping TCC grants, Trash uninstall, .dmg Finder window (D-02, D-04, D-06, D-07) | MAC-05 | unsigned/not notarized first-open flow and TCC persistence on a real Mac | same session |
| Wallpaper window level on the real wallpaper, macOS 14.x behavior, real GPU playback, media session (D-12) | MAC-01, MAC-02, MAC-03 | hosted images are macOS 15/26 without a real GPU | same session |

---

## Validation Sign-Off

- [ ] All tasks have `<automated>` verify or Wave 0 dependencies
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 180s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending

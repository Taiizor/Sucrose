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
| **Quick run command** | `cargo test -p <touched crate>` on the Windows host for pure code; Linux container: `cargo clippy -p <crate> --target aarch64-apple-darwin --all-targets -- -D warnings` for the crates the container can reach; from Round B on also `cargo clippy -p <crate> --all-targets --locked -- -D warnings` (native Linux) in the same run |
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
| Linux container clippy | the macOS-gated code type-checks and lints for aarch64-apple-darwin and x86_64-apple-darwin on the reachable crates; from Round B on also the changed crates natively for Linux, and the whole workspace natively before each of the pushes 2 to 5 | linking, runtime, the three Apple-SDK crates for the Apple targets |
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
| 06-09-T1 | 06-09 | 6 | MAC-01, MAC-04 | T-06-27, T-06-28 | checks under a time limit, no window name read | CI config | structure check in the plan | ❌ W0 | ✅ green |
| 06-09-T2 | 06-09 | 6 | MAC-01, MAC-04 | T-06-29 | the certificate is made in the job, no trust change | CI config | structure check in the plan | ❌ W0 | ✅ green |
| 06-09-T3 | 06-09 | 6 | MAC-01, MAC-04 | — | verdict only from the artifacts | CI record | record check of target/vlog/06-09-ci.txt | ❌ W0 | ✅ green |
| 06-10-T1 | 06-10 | 7 | MAC-01 | T-06-31 | a log out is never held up | unit + container clippy; runner test | cargo test -p sucrose-platform; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-10-T2 | 06-10 | 7 | MAC-01 | T-06-30 | signals observed only while a rule is armed | unit + container clippy; runner test | cargo test -p sucrose-platform; cargo test -p sucrose governor; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-11-T1 | 06-11 | 8 | MAC-01 | T-06-33 | no private API in shipped code | unit + container clippy; runner test | cargo test -p sucrose-platform; container clippy: sucrose-platform (Linux, both Apple targets); the window count is asserted | ❌ W0 | ✅ green |
| 06-11-T2 | 06-11 | 8 | MAC-01 | T-06-32 | only the own window is copied | unit + container clippy; runner test | cargo test -p sucrose-platform; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-12-T1 | 06-12 | 9 | MAC-01 | T-06-34 | no window title is read | unit + container clippy; runner test | cargo test -p sucrose-platform --lib foreground_mac; cargo test -p sucrose -- fullscreen:: governor::; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-12-T2 | 06-12 | 9 | MAC-01 | T-06-35 | the poll runs only while the rule is armed | unit + container clippy; runner test | cargo test -p sucrose-platform; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-13-T1 | 06-13 | 10 | MAC-01 | T-06-36 | no renderer outlives a killed service | unit; runner test | cargo test -p sucrose --test foundation -- --test-threads=1; test, evidence and picture names in macos_desktop.rs | ❌ W0 | ✅ green |
| 06-13-T2 | 06-13 | 10 | MAC-01 | — | rules act and recover | CI config + container clippy | rust.yml structure check (step, each variable from its own field, fields against 06-PROBE.md, absolute evidence folder); container clippy: --workspace (Linux) | ❌ W0 | ✅ green |
| 06-13-T3 | 06-13 | 10 | MAC-01 | T-06-37 | docs from the record | CI record | record check of target/vlog/06-13-ci.txt; the two-display pictures of each leg with a virtual display | ❌ W0 | ✅ green |
| 06-14-T1 | 06-14 | 11 | MAC-01 | T-06-38 | Windows Span unchanged | unit + container clippy; runner test | cargo test -p sucrose -- placement:: service::; cargo test -p sucrose-ipc protocol; container clippy: sucrose-platform (Linux, both Apple targets), sucrose-ipc (Linux) | ❌ W0 | ✅ green |
| 06-14-T2 | 06-14 | 11 | MAC-01 | — | two displays show one picture | script | structure check in the plan (test, decision, FEATURES) | ❌ W0 | ✅ green |
| 06-15-T1 | 06-15 | 12 | MAC-01 | T-06-39 | the assertion ends with the wallpaper | unit + container clippy; runner test | cargo test -p sucrose keep_awake; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-15-T2 | 06-15 | 12 | MAC-01 | — | a GPU choice is reported only where there is one | unit + container clippy; runner test | cargo test -p sucrose-sysinfo power; cargo test -p sucrose-platform --lib gpu_mac; cargo test -p sucrose -- signals:: gpu_preference; container clippy: sucrose-platform, sucrose-sysinfo (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-16-T1 | 06-16 | 13 | MAC-01, MAC-04 | T-06-40 | only https and one fixed pane are opened | unit + container clippy; runner test | cargo test -p sucrose-platform --lib; cargo test -p sucrose-core language; container clippy: sucrose-platform, sucrose-core (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-16-T2 | 06-16 | 13 | MAC-01, MAC-04 | T-06-41 | errors name no path | unit + container clippy; runner test | cargo test -p sucrose-platform; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-17-T1 | 06-17 | 14 | MAC-04 | T-06-42, T-06-43 | only the menu's own ids act; Windows tray unchanged | unit + container clippy; runner test | cargo test -p sucrose-platform; cargo test -p sucrose -- notices:: tray_menu:: service::; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-17-T2 | 06-17 | 14 | MAC-04 | — | the item leaves nothing behind | unit + container clippy; runner test | cargo test -p sucrose-platform; container clippy: sucrose-platform (both Apple targets), --workspace (Linux) | ❌ W0 | ✅ green |
| 06-17-T3 | 06-17 | 14 | MAC-04 | — | docs from the record | CI record | record check of target/vlog/06-17-ci.txt | ❌ W0 | ✅ green |
| 06-18-T1 | 06-18 | 15 | MAC-01 | T-06-44, T-06-45 | the previous value is stored before the change | unit + container clippy; runner test | cargo test -p sucrose -- desktop_icons desktop_state; cargo test -p sucrose-platform --lib icons_mac; cargo test -p sucrose --test foundation desktop_icons_state_is_reported_without_a_change; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-18-T2 | 06-18 | 15 | MAC-01 | — | quit and log out give it back | unit | cargo test -p sucrose -- desktop_icons service:: | ❌ W0 | ✅ green |
| 06-19-T1 | 06-19 | 16 | MAC-01 | T-06-46 | the previous picture is never Sucrose's own | unit + container clippy; runner test | cargo test -p sucrose -- os_wallpaper desktop_state; cargo test -p sucrose-platform --lib picture_mac; cargo test -p sucrose-platform --test os_wallpaper; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-19-T2 | 06-19 | 16 | MAC-01 | T-06-47 | a Space is restored when it is opened | unit + container clippy; runner test | cargo test -p sucrose -- os_wallpaper service::; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-20-T1 | 06-20 | 17 | MAC-01 | T-06-48 | nothing is sent before the confirmation | unit | cargo test -p sucrose-portal -- icons i18n::; cargo test -p xtask localize | ❌ W0 | ✅ green |
| 06-20-T2 | 06-20 | 17 | MAC-01 | — | no slideshow switch is claimed | unit + container clippy | cargo test -p sucrose-portal -- background_image lock_hint slideshow wallpaper_page lost_picture setting_rows; cargo test -p sucrose-platform --lib windows_reports_both; cargo test -p sucrose-ipc portal; cargo test -p sucrose -- os_wallpaper the_slideshow_wishes_need_the_slideshow_capability; cargo test -p sucrose-platform --test os_wallpaper; cargo test -p xtask localize; container clippy: sucrose-platform, sucrose-ipc (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-21-T1 | 06-21 | 18 | MAC-04 | T-06-49 | the button changes nothing | unit | cargo test -p sucrose-portal -- general row app i18n; cargo test -p xtask localize | ❌ W0 | ✅ green |
| 06-21-T2 | 06-21 | 18 | MAC-04 | — | Windows texts unchanged | unit | cargo test -p sucrose-portal; cargo test -p xtask localize | ❌ W0 | ✅ green |
| 06-22-T1 | 06-22 | 19 | MAC-04 | T-06-50, T-06-51 | no key material is read or printed | unit; runner test | cargo test -p xtask app_bundle; cargo test -p sucrose-platform autostart; sha256 of the icon | ❌ W0 | ✅ green |
| 06-22-T2 | 06-22 | 19 | MAC-04 | — | one Sucrose, whichever process gets the event | unit + container clippy; runner test | cargo test -p sucrose -- service::; cargo test -p sucrose --test portal a_launcher_that_passes_on_the_foreground_gets_the_open_portal_focused -- --test-threads=1; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-23-T1 | 06-23 | 20 | MAC-04 | T-06-52 | one entry after every change | unit + container clippy; runner test | cargo test -p sucrose-platform; cargo test -p sucrose startup; container: cargo test -p sucrose-platform --locked --test autostart; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-23-T2 | 06-23 | 20 | MAC-04 | T-06-53 | a login start ends when Sucrose runs | unit + container clippy; runner test | cargo test -p sucrose -- login the_repair anything_else_is_refused startup; container clippy: sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-24-T1 | 06-24 | 21 | MAC-01, MAC-04 | T-06-54, T-06-55 | a link or foreign lock is refused | unit (Windows and Linux container) + container clippy; runner test | cargo test -p sucrose-ipc --lib; container: cargo test -p sucrose-ipc --locked --lib; container clippy: sucrose-ipc, sucrose-platform (Linux, both Apple targets) | ❌ W0 | ✅ green |
| 06-24-T2 | 06-24 | 21 | MAC-01, MAC-04 | — | the timer exists only on Unix | unit + container clippy | cargo test -p sucrose -- service::; container clippy: --workspace (Linux), sucrose-platform (both Apple targets) | ❌ W0 | ✅ green |
| 06-25-T1 | 06-25 | 22 | MAC-01, MAC-04 | T-06-56 | refuses to run outside CI | CI config | structure check of rust.yml and macos_app.rs (programs built first, CI guard, absolute evidence folder) | ❌ W0 | ✅ green |
| 06-25-T2 | 06-25 | 22 | MAC-01, MAC-04 | T-06-57 | no secret, masked password | CI config + container clippy | structure check of rust.yml and macos_app.rs; container clippy: --workspace (Linux) | ❌ W0 | ✅ green |
| 06-25-T3 | 06-25 | 22 | MAC-01, MAC-04 | T-06-58 | docs from the record | CI record | record check of target/vlog/06-25-ci.txt: six tests and both signatures on each of the three macOS legs | ❌ W0 | ⚠️ flaky (red on its own run 51390517975 for the dead login item; green since 51416069991) |
| 06-26-T1 | 06-26 | 23 | MAC-01, MAC-04 | T-06-59 | every skipped test says why | unit; runner test | cargo test -p sucrose --test portal -- --test-threads=1; cargo test -p sucrose --test foundation -- --test-threads=1; no startup test without Need::Windows | ❌ W0 | ✅ green (on the runners in 51606664000) |
| 06-26-T2 | 06-26 | 23 | MAC-01, MAC-04 | — | nothing else ignored starts | unit + container clippy; runner test | cargo test -p sucrose --test themes --test engines --no-run; the six test names against the CI step; container clippy: --workspace (Linux) | ❌ W0 | ✅ green (on the runners in 51606664000) |
| 06-27-T1 | 06-27 | 24 | MAC-04 | T-06-60 | placeholders unchanged, no bidi control | script + unit | cargo xtask localize --check (exit 1, only the texts of the languages still to come); cargo test -p sucrose-portal -- i18n::tests::every_language_resolves_the_required_keys | ❌ W0 | ✅ green |
| 06-27-T2 | 06-27 | 24 | MAC-04 | T-06-60 | placeholders unchanged, no bidi control | script + unit | cargo xtask localize --check (exit 1, only the texts of the languages still to come); cargo test -p sucrose-portal -- i18n::tests::every_language_resolves_the_required_keys | ❌ W0 | ✅ green |
| 06-28-T1 | 06-28 | 25 | MAC-04 | T-06-61 | placeholders unchanged, no bidi control | script + unit | cargo xtask localize --check (exit 1, only the texts of the languages still to come); cargo test -p sucrose-portal -- i18n::tests::every_language_resolves_the_required_keys | ❌ W0 | ✅ green |
| 06-28-T2 | 06-28 | 25 | MAC-04 | T-06-61 | the awaited filter is gone | script + unit | cargo xtask localize --check (exit 0); cargo test -p sucrose-portal -- i18n::tests::every_language_resolves_the_required_keys; cargo test -p xtask localize | ❌ W0 | ✅ green |
| 06-29-T1 | 06-29 | 26 | MAC-01, MAC-04 | T-06-62 | no unproven part marks a requirement | script + container clippy | structure check in the plan (table, named tests, real-Mac list, decisions); container clippy: --workspace (Linux) | ❌ W0 | ✅ green |
| 06-29-T2 | 06-29 | 26 | MAC-01, MAC-04 | — | one green run of the final tree | CI record | record check of target/vlog/06-29-ci.txt: ten green jobs, the named lines on each of the three macOS legs | ❌ W0 | ✅ green |
| 06-30-T1 | 06-30 | 27 | MAC-02 | T-06-63 | the check `fetch` of RoundCWeb.swift writing outside its folder | script | static checks of the two Swift programs and the origin pages in the plan (no download, no *.py in the repository) | ❌ W0 | ⬜ pending |
| 06-30-T2 | 06-30 | 27 | MAC-02 | T-06-64 | artifacts with third-party theme files | script | structure check of the probe job in the plan: only `round-c-out/*.jsonl`, `*.log` and `*.png` are uploaded, tone.mp4 is made before the page opens | ❌ W0 | ⬜ pending |
| 06-31-T1 | 06-31 | 28 | MAC-02 | T-06-65 | the CEF archive and the VLC dmg of the probe | script | structure check in the plan: checks and quoted names of the CEF program, the upload list, `covered` of c_cef_covered | ❌ W0 | ⬜ pending |
| 06-31-T2 | 06-31 | 28 | MAC-02 | T-06-66 | a keychain dialog or a hanging engine that nobody can click | script | structure check in the plan: checks and limits of the libVLC and AVFoundation programs | ❌ W0 | ⬜ pending |
| 06-31-T3 | 06-31 | 28 | MAC-02 | — | the verdict of push 1 and the stops | CI record | record check of target/vlog/06-31-ci.txt: run, head and rust line, 27 keys on four images with a reader each, every met stop answered in 06-CONTEXT by a line that names plan 06-31 and the stop, artifacts, three new real-Mac rows | ❌ W0 | ⬜ pending |
| 06-32-T1 | 06-32 | 29 | MAC-02 | T-06-67 | a crafted fat header read by the service | unit | cargo test -p sucrose-engine; cargo test -p sucrose -- engines:: service:: | ❌ W0 | ⬜ pending |
| 06-32-T2 | 06-32 | 29 | MAC-02 | T-06-67 | a crafted fat header read by the service | unit + container clippy | cargo test -p sucrose-engine mach_o; cargo test -p sucrose -- engines::; container clippy: workspace (Linux), sucrose-engine (both Apple targets); deferred-items check | ❌ W0 | ⬜ pending |
| 06-33-T1 | 06-33 | 30 | MAC-02 | T-06-68 | a replaced CEF archive or VLC dmg | unit | cargo test -p xtask | ❌ W0 | ⬜ pending |
| 06-33-T2 | 06-33 | 30 | MAC-02 | T-06-69, T-06-70 | a link or odd name in an archive or image that writes outside the dist; an image left mounted | unit + container clippy | cargo test -p sucrose-engine mach_o; cargo test -p xtask; cargo xtask fetch-engines --os macos --engine libvlc --arch all (three dmgs, hashes); container clippy: sucrose-engine (Linux, both Apple targets) | ❌ W0 | ⬜ pending |
| 06-33-T3 | 06-33 | 30 | MAC-02 | T-06-68 | a libVLC reported as ready although no player exists | unit + container clippy | cargo test -p sucrose-engine-vlc loader::; the ignored test that loads the fetched libvlc.dll; the bindings against the function list; container clippy: sucrose-engine-vlc (Linux, both Apple targets) | ❌ W0 | ⬜ pending |
| 06-34-T1 | 06-34 | 31 | MAC-02 | T-06-71 | a poisoned or stale engine cache entry | script | structure check of rust.yml in the plan: matrix fields, conditions, ids and places of the steps; deferred-items check | ❌ W0 | ⬜ pending |
| 06-34-T2 | 06-34 | 31 | MAC-02 | T-06-71 | a poisoned or stale engine cache entry | script | structure check of rust.yml in the plan: fetch, cache and placing steps with their conditions, CEF placed again after the build | ❌ W0 | ⬜ pending |
| 06-35-T1 | 06-35 | 32 | MAC-02 | T-06-72, T-06-73 | a framework planted elsewhere; a build that quietly downloads another CEF | unit + container clippy | cargo test -p sucrose-engine-cef; a build without the dist (--keep-going): both scripts name the command; container clippy: sucrose-engine-cef (Linux, both Apple targets with dox) | ❌ W0 | ⬜ pending |
| 06-35-T2 | 06-35 | 32 | MAC-02 | — | every process starts with an application object CEF accepts | unit + container clippy | cargo test -p sucrose-platform; container clippy: workspace (Linux), sucrose-platform (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-36-T1 | 06-36 | 33 | MAC-02 | T-06-76 | a page that never lets the browser close | unit + container clippy | cargo test -p sucrose-engine-cef; container clippy: sucrose-engine-cef (Linux, both Apple targets with dox) | ❌ W0 | ⬜ pending |
| 06-36-T2 | 06-36 | 33 | MAC-02 | T-06-74, T-06-75 | a page that gets the camera or microphone through a legacy switch; cookies of the CEF profile encrypted with a fixed key | unit + container clippy | cargo test -p sucrose-engine-web --test args; cargo test -p sucrose -- settings_host::; cargo test -p sucrose-engine-cef -p sucrose-engine-webview2; FEATURES row Web (local HTML) has the Round D sentence; container clippy: workspace (Linux), sucrose-engine-cef (both Apple targets with dox) | ❌ W0 | ⬜ pending |
| 06-37-T1 | 06-37 | 34 | MAC-02 | T-06-78 | a bundle whose nested code is signed in the wrong order or not at all | unit + container test | cargo test -p xtask app_bundle; cargo test -p sucrose -- engines:: render::; container: cargo test -p xtask app_bundle (links and modes) | ❌ W0 | ⬜ pending |
| 06-37-T2 | 06-37 | 34 | MAC-02 | T-06-77 | helpers or services left by a failed test | unit + script + container clippy | cargo test -p sucrose --test foundation --test portal; structure check in the plan (the count by name and the app step); container clippy: workspace (Linux), sucrose-platform (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-37-T3 | 06-37 | 34 | MAC-02 | — | green legs with the named lines | CI record | record check of target/vlog/06-37-ci.txt: tested commit in the history, green legs, the named lines with the app test, the YouTube line and the measurement; the run id in six FEATURES rows and in MEASUREMENTS; real-Mac rows | ❌ W0 | ⬜ pending |
| 06-38-T1 | 06-38 | 35 | MAC-02 | T-06-79 | a path that leaves the theme folder through the scheme handler | unit + container clippy | cargo test -p sucrose-engine-web; cargo test -p sucrose-engine-webkit; macos_page asks for --ignored and has a watchdog, the SAFETY lint is on, 979 packages; container clippy: workspace (Linux), sucrose-engine-webkit and -web (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-38-T2 | 06-38 | 35 | MAC-02 | T-06-80, T-06-81 | a cancelled request that answers a stopped task (WebKit raises an exception); the YouTube exception built without the need | unit + container clippy | cargo test -p sucrose-engine-webkit; cargo test -p sucrose-engine-web --test pages; the YouTube route against c_webkit_youtube of 06-PROBE.md; container clippy: sucrose-engine-webkit (Linux, both Apple targets) | ❌ W0 | ⬜ pending |
| 06-39-T1 | 06-39 | 36 | MAC-02 | T-06-82, T-06-84 | an invalid certificate accepted without the user's option; web data left outside the data folder | unit + container clippy | cargo test -p sucrose-engine-webkit; six page lines in macos_page.rs, the refusal of getDisplayMedia, 979 packages; container clippy: sucrose-engine-webkit (Linux, both Apple targets) | ❌ W0 | ⬜ pending |
| 06-39-T2 | 06-39 | 36 | MAC-02 | T-06-83 | a page that opens windows, downloads or gets the camera | unit + container clippy | cargo test -p sucrose-engine-webkit; the WKWebView sentences of FEATURES with their named differences; container clippy: workspace (Linux), sucrose-engine-webkit (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-40-T1 | 06-40 | 37 | MAC-02 | T-06-85 | the release page address | unit | cargo test -p sucrose-portal -- wallpaper i18n:: arguments; cargo test -p xtask localize | ❌ W0 | ⬜ pending |
| 06-40-T2 | 06-40 | 37 | MAC-02 | T-06-85 | the release page address | unit + script + container clippy | cargo test -p sucrose-portal -- other restart i18n::; cargo test -p sucrose-portal; cargo test -p xtask localize; check of the 16 keys, texts and placeholders in the plan; container clippy: workspace (Linux) | ❌ W0 | ⬜ pending |
| 06-41-T1 | 06-41 | 38 | MAC-02 | T-06-86 | http pages allowed inside the app | unit | cargo test -p sucrose -- engines:: render::; cargo test -p xtask app_bundle; 979 packages | ❌ W0 | ⬜ pending |
| 06-41-T2 | 06-41 | 38 | MAC-02 | T-06-87 | WebKit processes left after a killed renderer | unit + script + container clippy | cargo test -p sucrose --test foundation; structure check in the plan (nine tests; the page step with its condition, --ignored and 10 to 15 minutes; --skip the_app_; the app step); container clippy: workspace (Linux) | ❌ W0 | ⬜ pending |
| 06-41-T3 | 06-41 | 38 | MAC-02 | — | green legs with the named lines | CI record | record check of target/vlog/06-41-ci.txt: tested commit in the history, green legs, the named lines (app tests, ten page checks, YouTube), the run id in five FEATURES rows, both Portal pictures | ❌ W0 | ⬜ pending |
| 06-42-T1 | 06-42 | 39 | MAC-02 | T-06-88 | a crafted MP4 with endless or oversized boxes | unit + container clippy | cargo test -p sucrose-engine -p sucrose-engine-avf; 982 packages; container clippy: sucrose-engine-avf (Linux, both Apple targets) | ❌ W0 | ⬜ pending |
| 06-42-T2 | 06-42 | 39 | MAC-02 | T-06-89 | a source that is an address or a relative path | unit + container clippy | cargo test -p sucrose-engine-avf; container clippy: workspace (Linux), sucrose-engine-avf (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-43-T1 | 06-43 | 40 | MAC-02 | T-06-90 | a video whose header makes the service read for long | unit | cargo test -p sucrose -- engines:: render:: service::; cargo test -p sucrose --test portal the_engine_report_follows_the_welcome_and_comes_again_on_request; 982 packages | ❌ W0 | ⬜ pending |
| 06-43-T2 | 06-43 | 40 | MAC-02 | T-06-90 | a video whose header makes the service read for long | unit + script + container clippy | cargo test -p sucrose-ipc portal; cargo test -p sucrose-portal; cargo test -p xtask localize; cargo test -p sucrose --test portal; check of the five texts and their use in the plan; container clippy: workspace (Linux) | ❌ W0 | ⬜ pending |
| 06-44-T1 | 06-44 | 41 | MAC-02 | T-06-91 | a planted libvlc or plugin | unit + container clippy | cargo test -p sucrose-engine-vlc; guard, watchdog and package count checks; container clippy: sucrose-engine-vlc (Linux, both Apple targets) | ❌ W0 | ⬜ pending |
| 06-44-T2 | 06-44 | 41 | MAC-02 | T-06-92 | a deadlock between libVLC's output and the main thread at the end | unit + container clippy | cargo test -p sucrose-engine-vlc (the volume rule with it); cargo test -p xtask app_bundle; cargo test -p sucrose -- render::; container clippy: workspace (Linux), sucrose-engine-vlc (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-45-T1 | 06-45 | 42 | MAC-02 | T-06-93 | a huge or endless animation | unit + container clippy | cargo test -p sucrose-engine-gif; cargo test -p sucrose -- engines::; container clippy: workspace (Linux), sucrose-engine-gif (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-45-T2 | 06-45 | 42 | MAC-02 | T-06-94 | the frame buffer behind a CGImage | unit + container clippy | cargo test -p sucrose-engine-gif; container clippy: workspace (Linux), sucrose-engine-gif (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-46-T1 | 06-46 | 43 | MAC-02 | T-06-95 | a broken libVLC folder | unit + script + container clippy | cargo test -p sucrose --test foundation; structure check in the plan (the 14 lines, the condition of the player step, the app names); container clippy: workspace (Linux) | ❌ W0 | ⬜ pending |
| 06-46-T2 | 06-46 | 43 | MAC-02 | T-06-96 | green legs with the named lines; evidence of the runs | CI record | record check of target/vlog/06-46-ci.txt: tested commit in the history and with the plan's step, green legs, the named lines, the run id beside each engine in FEATURES, the codec toast picture, no real-Mac id twice | ❌ W0 | ⬜ pending |
| 06-47-T1 | 06-47 | 44 | MAC-02 | T-06-97 | an activity that is never ended | unit + script + container clippy | the four keys of 06-PROBE.md against the code and the decision, a resting uncovered page only with the maintainer's answer; cargo test -p sucrose -- render:: service::; cargo test -p sucrose-platform --lib; container clippy: workspace (Linux), sucrose-platform (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-47-T2 | 06-47 | 44 | MAC-02 | T-06-98 | the covering program of the test | unit + script + container clippy | cargo test -p sucrose --test foundation; cargo test -p sucrose-engine sync::tests; the FEATURES sentence and the real-Mac rows; container clippy: workspace (Linux) | ❌ W0 | ⬜ pending |
| 06-48-T1 | 06-48 | 45 | MAC-02 | T-06-99 | a green step that ran nothing | unit + script + container clippy | cargo test -p sucrose --test portal --test themes; structure check in the plan (the cargo line, the names, the condition and the place of the step); container clippy: workspace (Linux) | ❌ W0 | ⬜ pending |
| 06-48-T2 | 06-48 | 45 | MAC-02 | T-06-100 | the wait for mpv at the close | unit + script + container clippy | cargo test -p sucrose-engine-mpv; cargo test -p sucrose --test portal --test foundation; structure check in the plan (22 names, five of them ignored on macOS only); container clippy: workspace (Linux), sucrose-engine-mpv (both Apple targets) | ❌ W0 | ⬜ pending |
| 06-48-T3 | 06-48 | 45 | MAC-02 | — | green legs with the named lines | CI record | record check of target/vlog/06-48-ci.txt: tested commit in the history and with the plan's step and mpv rule, green legs, the named lines, 22 service tests on macos-latest, the pause and sync numbers per engine, the release measurement row | ❌ W0 | ⬜ pending |
| 06-49-T1 | 06-49 | 46 | MAC-02 | T-06-101 | a placeholder or control character in a translation | unit + script | the 16 keys of the six languages read from the files (keys, order, placeholders, marks) and the lines of cargo xtask localize --check; cargo test -p sucrose-portal -- i18n::tests::every_language_resolves_the_required_keys (the keys resolve) | ❌ W0 | ⬜ pending |
| 06-49-T2 | 06-49 | 46 | MAC-02 | T-06-101 | a placeholder or control character in a translation | unit + script | as 06-49-T1 for the next six languages | ❌ W0 | ⬜ pending |
| 06-50-T1 | 06-50 | 47 | MAC-02 | T-06-102 | a placeholder or control character in a translation | unit + script | as 06-49-T1 for the next six languages | ❌ W0 | ⬜ pending |
| 06-50-T2 | 06-50 | 47 | MAC-02 | T-06-102 | a placeholder or control character in a translation | unit + script | as 06-49-T1 for the last six languages, 16 Turkish review marks, cargo xtask localize --check without a problem, the filter gone; cargo test -p xtask localize | ❌ W0 | ⬜ pending |
| 06-51-T1 | 06-51 | 48 | MAC-02 | T-06-103 | a requirement marked from memory | script + container clippy | table check in the plan: each proof is a macOS test of its engine, RM-01 to RM-62 as before the round, edge cases, FEATURES sentences with a run or what is not proven, 982 packages; cargo xtask localize --check; container clippy: workspace (Linux) | ❌ W0 | ⬜ pending |
| 06-51-T2 | 06-51 | 48 | MAC-02 | T-06-104 | green legs with the named lines; pictures and logs of the runs | CI record | record check of target/vlog/06-51-ci.txt: tested commit with the table, all jobs green, the named lines on every macOS leg, the full set and 22 service tests on macos-latest, no "push 6" left, the Portal pictures | ❌ W0 | ⬜ pending |

Container clippy in the Round B rows: the docker command of the plan, one `Finished` line per clippy run in its log. The command column is a short form; the plan's `<verify>` binds.

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

## Round B: requirement part × proof

Written by 06-29 from the records of the round and completed with its last push: CI run 51606664000 (commit b003b900, all ten jobs green, 4551 tests passed and 0 failed on each macOS leg). A name in backticks is a test that exists, or a line `macos_main_thread` prints. The run ids are GitHub Actions runs of the workflow "Rust"; the images are the hosted macOS ones (debug builds, software OpenGL, one display at 1x unless a test adds a virtual one). "real Mac only" names the rows of 06-REAL-MAC.md that hold what no runner can show of that part.

| Requirement | Part | Proof (test) | CI run and images | Real Mac |
|-------------|------|--------------|-------------------|----------|
| MAC-01 | Desktop-level surface; it takes no clicks (D-27) | `a_video_theme_plays_on_the_macos_desktop`, `macos_main_thread: display checks passed` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-07, RM-08, RM-09 |
| MAC-01 | Every monitor and hot-plug | `a_second_display_gets_its_own_renderer_and_loses_it` (the second display is a virtual one) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-06, RM-10, RM-17 |
| MAC-01 | DPI and Retina | `a_retina_display_gets_a_surface_at_its_backing_scale` (a virtual 2x display) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-05 |
| MAC-01 | Every Space (D-27) | `macos_main_thread: display checks passed` (a Space change the test posts; no runner had a second Space) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-59 |
| MAC-01 | Duplicate and Span over several monitors (D-52 item 1, D-075) | `span_shows_one_picture_over_two_displays`, `a_second_display_gets_its_own_renderer_and_loses_it` (Duplicate; the second display is a virtual one) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-27, RM-28 |
| MAC-01 | Fullscreen detection per monitor | `a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it`, `the_affected_monitor_scope_pauses_only_the_covered_display` (the native fullscreen part was not reached on macos-26-intel) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-18, RM-19, RM-23, RM-24, RM-25 |
| MAC-01 | Power state: battery, AC, Low Power Mode (D-19) | `the_power_state_of_this_mac_can_be_read`, `low_power_mode_is_the_battery_saver` (the runners have no battery; the second is a unit test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-29 |
| MAC-01 | Power events: sleep and wake | `sleep_and_wake_map_to_the_power_events` (unit test), `macos_main_thread: notification checks passed` (notifications the test posts) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-21 |
| MAC-01 | Session events: lock, user switch, log out | `a_posted_lock_pauses_and_the_unlock_resumes` (a notification the test posts), `a_log_out_ends_now_and_any_other_quit_closes_first` (unit test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-15, RM-20, RM-22 |
| MAC-01 | Screen saver | `the_screen_saver_pauses_the_wallpaper` (started and ended by the test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-13, RM-16 |
| MAC-01 | Stay Awake | `an_assertion_is_listed_while_it_is_held_and_gone_after`, `stay_awake_holds_while_a_wallpaper_plays` (setting on and off through the running service; a rule pause is not in it) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-53 |
| MAC-01 | Picture of a Heavy pause | `a_heavy_pause_holds_the_picture_and_releases_it`, `macos_main_thread: held frame checks passed` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-14, RM-61 |
| MAC-01 | Hide desktop icons (D-23, D-42) | `hidden_icons_come_back_on_toggle_quit_and_after_a_kill` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-46 |
| MAC-01 | OS wallpaper, the lock screen picture among it (D-24, D-25, D-51) | `the_desktop_picture_is_set_and_comes_back_after_a_kill` (not run on macos-26-intel, whose image takes no desktop picture), `a_space_opened_later_gets_its_picture_back` (unit test) | 51606664000: macos-latest, macos-15-intel | real Mac only: RM-40, RM-41, RM-42, RM-43, RM-44, RM-45 |
| MAC-01 | GPU capability (D-16) | `the_metal_devices_are_listed_and_the_default_is_one_of_them`, `the_runner_has_no_gpu_choice`, `an_integrated_and_a_discrete_gpu_make_a_choice` (unit test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-60 |
| MAC-04 | Menu bar icon: menu, paused look, turned off; no Dock icon (D-31, D-32) | `macos_main_thread: tray checks passed`, `the_tray_follows_the_notification_area_switch_live` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-47, RM-48, RM-49, RM-50, RM-51, RM-52 |
| MAC-04 | Start at login: the entry, a start by launchd, a real login (D-07, D-50) | `normal_startup_leaves_one_entry_and_no_second_sucrose`, `a_login_item_that_starts_nothing_gives_way_to_the_file` (the LaunchAgent fallback; the step "macOS login item that starts nothing (Round B)") | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-31, RM-35, RM-36, RM-37, RM-38, RM-39, RM-62 |
| MAC-04 | Data under the macOS config folder (D-36) | `opening_the_app_starts_one_service_and_the_portal` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-04 | App bundle, one instance and reopen (D-33, D-35) | `opening_it_again_brings_the_portal_forward` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-33 |

- **MAC-01: not marked.** 15 of its 15 parts have a "real Mac only" row, so by the Complete rule and this plan's addition it stays Pending until the one real-Mac session after Round F (06-CONTEXT D-01, D-38).
- **MAC-04: not marked.** The menu bar icon, start at login and the reopen path each have a "real Mac only" row; no real login was run anywhere. It stays Pending until the same session.

Left to later rounds (the approved deferral of D-38, not gaps of this table):

- Round C (engines): CEF, libVLC, WKWebView, AVFoundation, the built-in GIF renderer, and their pauses.
- Round D: input forwarding, system data, audio capture, the media session, the Accessibility offer of the desktop-focus rules, and their permission notes.
- Round E: the consent at first launch, the dmg, real signing, updates and the uninstall action.
- Round F (the Portal on macOS): the greyed Application cards, the window chrome, the app menu, the Portal's Dock behaviour, the window blur and the remaining permission notes.

---

## Round C: requirement part × proof

Written by 06-51 from the records of the round and completed with its last run: CI run 51911142716 (commit 0591b7ca, push 6, workflow "Rust", all ten jobs green at the first attempt), whose lines are in the job logs of its three macOS legs. A name in backticks is a test that exists, or a line a crate's test program prints. The images are the hosted macOS ones (debug builds, software OpenGL, one display at 1x unless a test adds a virtual one). "real Mac only" names the rows of 06-REAL-MAC.md that hold what no runner can show of that part.

| Requirement | Engine | Part | Proof (test) | CI run and images | Real Mac |
|-------------|--------|------|--------------|-------------------|----------|
| MAC-02 | libmpv | detected (ready, missing, damaged, without code for this Mac) | `mpv_plays_gif_and_video` (ready); `a_missing_mpv_library_is_reported_with_the_repair_hint` (missing); `load_reports_a_file_that_is_not_a_library` (damaged: the loader only, not through the service); `a_library_without_code_for_this_processor_has_no_build_for_it` (without code, a synthetic header) | 51911142716: the three macOS legs, unit tests among them | real Mac only: RM-99 |
| MAC-02 | libmpv | plays: Video and Gif | `a_video_theme_plays_on_the_macos_desktop`, `mpv_plays_gif_and_video` (libmpv draws with Apple's software renderer on these images) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-01, RM-02, RM-07, RM-08, RM-97 |
| MAC-02 | libmpv | pauses | `every_engine_rests_and_resumes_in_both_pauses`, `macos_render: render checks passed` (the second is the render path and tries no pause) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-92, RM-96 |
| MAC-02 | libmpv | sharp and Span | `a_retina_display_gets_a_surface_at_its_backing_scale`, `span_shows_one_picture_over_two_displays` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-05, RM-27, RM-28 |
| MAC-02 | libmpv | two displays | `every_engine_shares_one_time_base_over_two_displays` (software drawing: judged by the clocks, the two pictures at most two steps apart) | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-06, RM-94 |
| MAC-02 | libmpv | covered | `a_covered_wallpaper_keeps_its_time_and_comes_back` (a 3 frames a second file) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-91, RM-97 |
| MAC-02 | libmpv | sound | `an_engine_that_carries_its_volume_is_told_what_the_person_hears`, `runtime_properties_carry_volume_and_looping_of_the_settings`, `the_effective_level_is_the_wallpaper_volume_times_the_sets_volume_and_mute_mutes` | 51911142716: unit tests, every macOS leg | real Mac only: RM-03, RM-84, RM-85 |
| MAC-02 | libmpv | Portal | `the_app_shows_the_engines_of_this_mac`, `the_app_says_why_a_webm_plays_with_mpv`, `wallpaper_an_engine_without_a_build_for_this_mac_offers_the_release_page` | 51911142716: the three macOS legs, unit tests among them | real Mac only: RM-103 |
| MAC-02 | libmpv | in Sucrose.app | `the_app_says_why_a_webm_plays_with_mpv` (the WebM plays with mpv out of the bundle) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | CEF | detected (ready, missing, damaged, without code for this Mac) | `cef_is_reported_ready_and_plays_a_web_theme` (ready); `a_damaged_cef_is_reported_and_not_a_crash`, `a_missing_cef_falls_back_to_wkwebview_for_this_run` (framework gone, helper not executable); `cef_on_macos_needs_its_framework_its_data_and_its_helper_and_code_for_this_mac`, `a_library_without_code_for_this_processor_has_no_build_for_it` (without code, synthetic answers) | 51911142716: the three macOS legs, unit tests among them | real Mac only: RM-99 |
| MAC-02 | CEF | plays: Web | `cef_is_reported_ready_and_plays_a_web_theme` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-64, RM-71 |
| MAC-02 | CEF | plays: Gif | `cef_plays_every_type_it_supports` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | CEF | plays: Video | `cef_plays_every_type_it_supports` (a VP9 WebM: the official CEF has no H.264) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-100 |
| MAC-02 | CEF | plays: Url | `cef_plays_every_type_it_supports` (a page the test serves on 127.0.0.1) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | CEF | plays: YouTube | `cef_plays_a_youtube_theme` (the page and its player loaded; every leg says real Mac only: youtube error 150, the bot check) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-66 |
| MAC-02 | CEF | pauses | `every_engine_rests_and_resumes_in_both_pauses` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-92, RM-96 |
| MAC-02 | CEF | sharp and Span | `cef_draws_sharp_on_a_2x_display_and_its_part_of_a_span` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-05, RM-27 |
| MAC-02 | CEF | two displays | `every_engine_shares_one_time_base_over_two_displays`, `cef_runs_on_two_displays_with_one_persistent_profile` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-06, RM-94 |
| MAC-02 | CEF | covered | `a_covered_wallpaper_keeps_its_time_and_comes_back` (the page rests almost completely and comes back) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-65, RM-91, RM-93 |
| MAC-02 | CEF | sound | `without_session_volumes_a_page_that_applies_its_level_starts_no_worker`, `a_web_page_takes_its_level_in_the_page_where_sessions_have_none` | 51911142716: unit tests, every macOS leg | real Mac only: RM-72, RM-85 |
| MAC-02 | CEF | Portal | `the_app_shows_the_engines_of_this_mac`, `wallpaper_an_engine_without_a_build_for_this_mac_offers_the_release_page` | 51911142716: the three macOS legs, unit tests among them | real Mac only: RM-103 |
| MAC-02 | CEF | ends without leftovers | `a_killed_cef_renderer_leaves_no_helper` (a killed renderer); `open_devtools_reaches_the_web_renderer` (a renderer closed with DevTools open: the step "No crash report of Sucrose (macOS)" was green on the three legs, where run 51877372415, before the fix, left one crash report inside CEF per leg) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | CEF | asks nothing | `cef_asks_the_person_nothing` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-67, RM-69 |
| MAC-02 | CEF | in Sucrose.app | `the_app_plays_a_web_theme_with_cef` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | WKWebView | detected (ready, missing, damaged, without code for this Mac) | `wkwebview_is_reported_ready_and_plays_a_web_theme`, `the_os_web_view_of_macos_is_ready_with_the_system_version` (part of macOS: nothing to miss, damage or lack) | 51911142716: the three macOS legs, unit tests among them | not needed |
| MAC-02 | WKWebView | plays: Web | `wkwebview_plays_every_type_it_supports`, `wkwebview_is_reported_ready_and_plays_a_web_theme` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-63, RM-74 |
| MAC-02 | WKWebView | plays: Gif | `wkwebview_plays_every_type_it_supports` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | WKWebView | plays: Video | `wkwebview_plays_every_type_it_supports` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-100 |
| MAC-02 | WKWebView | plays: Url | `wkwebview_plays_every_type_it_supports`, `the_app_opens_an_http_address_in_wkwebview` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-76 |
| MAC-02 | WKWebView | plays: YouTube | `wkwebview_plays_a_youtube_theme` (the page loaded under its https address; every leg says real Mac only: youtube error 0, a picture that stayed black, so which refusal it was cannot be told; the probe of 06-31, c_webkit_youtube, read 153 from the scheme and 150 from the https address) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-66, RM-77 |
| MAC-02 | WKWebView | pauses | `every_engine_rests_and_resumes_in_both_pauses`, `macos_page: pause checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-92, RM-96 |
| MAC-02 | WKWebView | sharp and Span | `wkwebview_draws_sharp_on_a_2x_display_and_its_part_of_a_span` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-05, RM-27 |
| MAC-02 | WKWebView | two displays | `every_engine_shares_one_time_base_over_two_displays`, `wkwebview_runs_on_two_displays_with_one_persistent_profile` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-06, RM-94 |
| MAC-02 | WKWebView | covered | `a_covered_wallpaper_keeps_its_time_and_comes_back` (the page rests almost completely and comes back) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-65, RM-91, RM-93 |
| MAC-02 | WKWebView | sound | `macos_page: volume checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-78, RM-81, RM-85 |
| MAC-02 | WKWebView | Portal | `the_app_shows_the_engines_of_this_mac`, `wallpaper_the_os_web_view_is_named_by_its_os`, `wallpaper_the_wkwebview_row_explains_that_it_has_no_switches`, `other_open_devtools_is_disabled_for_wkwebview_alone_on_macos` | 51911142716: the three macOS legs, unit tests among them; portal-wallpaper-2.png of the three app artifacts | real Mac only: RM-75, RM-103 |
| MAC-02 | WKWebView | ends without leftovers | `a_killed_wkwebview_renderer_leaves_no_process`, `macos_page: teardown checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | WKWebView | refusals of a page | `macos_page: refusal checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | WKWebView | user agent and Safari's inspector | `macos_page: settings checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-75 |
| MAC-02 | WKWebView | in Sucrose.app | `the_app_opens_an_http_address_in_wkwebview` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | libVLC | detected (ready, missing, damaged, without code for this Mac) | `libvlc_is_reported_ready_and_plays_gif_and_video` (ready); `libvlc_is_offered_for_gif_and_video_installed_or_missing` (missing); `a_damaged_libvlc_falls_back_and_says_why` (core gone, plugins gone, unreadable); `a_library_without_code_for_this_processor_has_no_build_for_it` (without code, a synthetic header) | 51911142716: the three macOS legs, unit tests among them | real Mac only: RM-99 |
| MAC-02 | libVLC | plays: Video and Gif | `libvlc_is_reported_ready_and_plays_gif_and_video`, `vlc_player: play checks passed` (only with Apple's software renderer that test code inserts: these images have no accelerated OpenGL) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-68, RM-82 |
| MAC-02 | libVLC | pauses | `every_engine_rests_and_resumes_in_both_pauses`, `vlc_player: control checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-92, RM-96, RM-98 |
| MAC-02 | libVLC | sharp and Span | `the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-05, RM-27 |
| MAC-02 | libVLC | two displays | `every_engine_shares_one_time_base_over_two_displays` (software drawing: judged by the clocks, the two pictures at most two steps apart until the follower seeks for drift, then its picture by the place it was sent to) | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-06, RM-95 |
| MAC-02 | libVLC | covered | `a_covered_wallpaper_keeps_its_time_and_comes_back` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-68, RM-91 |
| MAC-02 | libVLC | sound | `a_volume_reaches_the_player_where_no_session_carries_it`, `vlc_player: control checks passed` | 51911142716: the three macOS legs, unit tests among them | real Mac only: RM-84, RM-85 |
| MAC-02 | libVLC | Portal | `the_app_shows_the_engines_of_this_mac`, `the_app_plays_with_libvlc_and_the_built_in_player`, `wallpaper_an_engine_without_a_build_for_this_mac_offers_the_release_page` | 51911142716: the three macOS legs, unit tests among them | real Mac only: RM-103 |
| MAC-02 | libVLC | ends without leftovers | `vlc_player: end checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | libVLC | in Sucrose.app | `the_app_plays_with_libvlc_and_the_built_in_player` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-68 |
| MAC-02 | AVFoundation | detected (ready, missing, damaged, without code for this Mac) | `the_built_in_video_player_is_installed_where_it_is_built` (part of macOS: nothing to miss, damage or lack) | 51911142716: unit tests, every macOS leg | not needed |
| MAC-02 | AVFoundation | plays: Video | `the_built_in_player_plays_a_video_and_hands_a_webm_to_mpv`, `macos_player: play checks passed` (a file it cannot read goes to mpv) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-83, RM-87, RM-89 |
| MAC-02 | AVFoundation | pauses | `every_engine_rests_and_resumes_in_both_pauses`, `macos_player: pause checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-92, RM-96 |
| MAC-02 | AVFoundation | sharp and Span | `the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-05, RM-27 |
| MAC-02 | AVFoundation | two displays | `every_engine_shares_one_time_base_over_two_displays` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-06, RM-94 |
| MAC-02 | AVFoundation | covered | `a_covered_wallpaper_keeps_its_time_and_comes_back` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-91, RM-92 |
| MAC-02 | AVFoundation | sound | `an_engine_that_carries_its_volume_is_told_what_the_person_hears` | 51911142716: unit tests, every macOS leg | real Mac only: RM-84, RM-85 |
| MAC-02 | AVFoundation | Portal | `the_app_shows_the_engines_of_this_mac`, `the_app_says_why_a_webm_plays_with_mpv`, `the_app_plays_with_libvlc_and_the_built_in_player` | 51911142716: macos-latest, macos-15-intel, macos-26-intel; portal-codec-toast.png of the three app artifacts | not needed |
| MAC-02 | AVFoundation | in Sucrose.app | `the_app_plays_with_libvlc_and_the_built_in_player` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-02 | built-in GIF | detected (ready, missing, damaged, without code for this Mac) | `the_built_in_gif_renderer_is_ready_with_the_system_version_on_macos` (part of Sucrose: nothing to miss, damage or lack) | 51911142716: unit tests, every macOS leg | not needed |
| MAC-02 | built-in GIF | plays: Gif | `the_built_in_gif_renderer_plays_under_both_legacy_names`, `macos_present: layer checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-88 |
| MAC-02 | built-in GIF | pauses | `every_engine_rests_and_resumes_in_both_pauses`, `macos_present: pause checks passed` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-92, RM-96 |
| MAC-02 | built-in GIF | sharp and Span | `the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span`, `macos_present: fit checks passed` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-05, RM-27 |
| MAC-02 | built-in GIF | two displays | `every_engine_shares_one_time_base_over_two_displays` | 51911142716: macos-latest, macos-15-intel (not on macos-26-intel, short set) | real Mac only: RM-06, RM-94 |
| MAC-02 | built-in GIF | covered | `a_covered_wallpaper_keeps_its_time_and_comes_back` (no clock: it shows that the steps move again) | 51911142716: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-91, RM-92 |
| MAC-02 | built-in GIF | Portal | `the_app_shows_the_engines_of_this_mac` | 51911142716: macos-latest, macos-15-intel, macos-26-intel | not needed |

**MAC-02: not marked.** 50 of the 66 rows say "real Mac only", so by the Complete rule and the addition of 06-51 it is left out of `requirements-completed` and stays Pending until the one real-Mac session after Round F (06-CONTEXT D-01, D-38). That is the expected result of the round. MAC-01 and MAC-04 wait for the same session. macOS 14.2, the supported minimum, is proven by no runner for any row (RM-07).

The table first stood on run 51877372415 (commit ff8ab337, push 5), where the proofs of macos-26-intel came from a second attempt of the run on the same commit (its first attempt showed a black screen); such proofs count like those of a first attempt. Run 51911142716 of the final tree repeated every proof above and passed every leg at its first attempt. The first run of push 6 (51901469026, commit e1e7961b) failed one test on macos-latest and one on macos-26-intel; 0591b7ca answers both. Its unit tests ran in the final run; no log of that run shows the new second look at a black capture, so no Mac has exercised that path.

Left to later rounds, the approved deferral of 06-CONTEXT D-38 and not gaps of this table. Round D: input forwarding to web pages, audio data, system data, the media session, the microphone and camera question, and the permission notes. Round E: the three packages, the universal CEF merge, real signing, updates, the uninstall action and the libVLC plugin cache (D-05 is partial until then). Round F: the Application cards, window blur, the Portal's Dock behaviour and the remaining permission notes, then the real-Mac session.

The edge cases of the round, each with the test or the real-Mac row that covers it:

- a file with a wrong extension: `the_bytes_decide_the_format_not_the_extension` (built-in GIF renderer). The built-in video player also judges the bytes and not the name (`a_vp9_track_in_an_mp4_is_refused`). For mpv, libVLC, CEF and WKWebView flagged: not covered, no test gives one of them a wrongly named file on a Mac.
- a damaged, foreign or unreadable engine file: `a_damaged_cef_is_reported_and_not_a_crash`, `a_damaged_libvlc_falls_back_and_says_why` (unreadable among its forms), `load_reports_a_file_that_is_not_a_library` (libmpv, the loader only) and, for a foreign one, `a_library_without_code_for_this_processor_has_no_build_for_it` (a synthetic header). A damaged libmpv through the service and a real package of the other kind: RM-99.
- a renderer killed while it writes its web store: flagged: not covered. `macos_page: teardown checks passed` and `a_killed_wkwebview_renderer_leaves_no_process` kill a renderer, not in the middle of a write; no test kills a CEF renderer during one.
- two renderers on one profile: `cef_runs_on_two_displays_with_one_persistent_profile`, `wkwebview_runs_on_two_displays_with_one_persistent_profile` (not on macos-26-intel).
- no internet and its return: flagged: not covered. No test takes the network away on a Mac, so what a Url or YouTube wallpaper shows without it, and whether it comes back by itself, is not known.
- a pause before the first frame or twice: `macos_page: pause checks passed`, `macos_player: pause checks passed` and `macos_present: pause checks passed` pause before the first frame; `every_engine_rests_and_resumes_in_both_pauses` posts a second lock notification to each of the six engines. For mpv, libVLC and CEF a pause before the first frame is flagged: not covered on a Mac.
- a display that goes or changes its scale: `every_engine_shares_one_time_base_over_two_displays` (a display goes under a playing theme) and `a_new_scale_reopens_the_decoder_at_the_frame_on_screen` (built-in GIF renderer, unit test). A scale that changes under a playing wallpaper on a Mac: RM-102.
- sleep and wake: `sleep_and_wake_map_to_the_power_events` (the mapping, a unit test). A playing wallpaper across a real sleep: RM-21, RM-86.
- an unplugged audio device: RM-85.
- a settings file from Windows: `a_windows_settings_file_keeps_its_engine_names_and_plays_on_a_mac_or_is_refused`.
- Rosetta: RM-90.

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

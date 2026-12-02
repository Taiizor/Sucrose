---
phase: quick-261202-p5l
plan: 01
subsystem: platform, sysinfo, engine-cef, tests
tags: [linux, macos, clippy, cfg, d-002]
requires: []
provides:
  - "sucrose-platform compiles on Linux and macOS again (W-1 closed)"
  - "CI's Linux clippy and test commands pass in the container with the pinned toolchain"
key-files:
  modified:
    - crates/sucrose-platform/src/os_linux.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-sysinfo/src/graphic.rs
    - crates/sucrose-sysinfo/src/media.rs
    - crates/sucrose-sysinfo/src/network.rs
    - crates/sucrose-sysinfo/src/wmi_info.rs
    - crates/sucrose-sysinfo/tests/payload.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-config/tests/store.rs
    - crates/sucrose-ipc/tests/socket.rs
    - apps/sucrose/src/service/properties.rs
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
decisions:
  - "Dead code that only Windows code or unit tests use is cfg-gated (cfg(windows) or cfg(any(windows, test))), never allowed; no lint suppression was needed"
  - "The Tray and DesktopSurface stubs got an empty Drop so the explicit drop() calls of the renderer and the service build on every OS"
metrics:
  duration: "about 25 minutes"
  completed: 2026-12-02
status: complete
commits: 7
plan_head_before: d5f92f0e873040fab356ecdb65f461387acf2df9
plan_head_after: 0def693e3e2d1c7e34cf3d9aa64972312e0cc96c
actuals:
  tokens: 5000
  tasks: 3
  commits: 7
---

# Phase quick-261202-p5l Plan 01: Fix the Linux and macOS build of Sucrose Summary

The Rust workspace now passes `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked` on Linux in the container (2497 passed, 0 failed, 73 ignored), starting from the AppProcess re-export (W-1) and fixing every further failure the container showed; macOS is checked as far as a Linux cross check reaches.

## Container

Official `rust:latest` image, `rustc 1.99.0 (b940084d7 2026-09-28)` and clippy 0.1.99 from the pinned toolchain, CI's apt list, the checkout mounted read-only, output in the named volumes. Logs under `target/linux-check/` (`platform`, `clippy-1..5`, `test-1`, `test-2`, `final`, `macos`, `macos-full`, `macos-tree`); the final evidence is `final.log` (clippy then tests, both exit 0, no warning or error line).

## Tasks and commits

| Task | Commit | What |
|---|---|---|
| 1 | 82aeefa7 | `AppProcess` added to the `pub use crate::unsupported::{...}` list of os_linux.rs and os_macos.rs (rustfmt wrapped the line at 120 columns); Capabilities untouched. sucrose-platform clippy and its tests (106 + 18 + 15 passed) green in the container |
| 2 | 623a08eb | sucrose-platform: empty `Drop` on the `Tray` and `DesktopSurface` stubs |
| 2 | 87d0a53d | sucrose-sysinfo |
| 2 | cfd8bfc0 | sucrose-engine-cef |
| 2 | 96ce7f4a | sucrose-config and sucrose-ipc test imports |
| 2 | bcf448fd | apps/sucrose properties test |
| 3 | 0def693e | deferred-items.md entry resolved |

## Inventory (live container output, all class (a))

Clippy (`clippy-1.log`, first pass; the blocked crates showed up on later passes):

| Crate | Item | Fix |
|---|---|---|
| sucrose-sysinfo graphic.rs | `ENGINE_3D`, `is_3d_of`, `summed_load` never used | `#[cfg(any(windows, test))]` (their unit tests run everywhere) |
| sucrose-sysinfo media.rs | `CROP`, `ART_JPEG_QUALITY`, `ART_MIN_SIDE`, `ART_ATTEMPTS`, `ART_DECODE_SIDE`, `ART_DECODE_ALLOC`, `base64`, `crop_png`, `decode_art`, `text_len`, `Fitted`, `encode_jpeg`, `encode_png`, `fit_art`, `thumbnail_text`, `thumbnail_text_within` | `#[cfg(any(windows, test))]` |
| sucrose-sysinfo network.rs | `STATUS_UNKNOWN` (lib and lib test) | `#[cfg(windows)]` (only the Windows ping backend uses it) |
| sucrose-sysinfo wmi_info.rs | non-Windows `processor_info` never used | removed: its only caller is the Windows `ProcessorSampler`; the non-Windows sampler already reports `Unsupported("the processor counters")` |
| sucrose-sysinfo tests/payload.rs | unused `thread`/`Duration` imports, `CORE_KEYS`, `load` | `#[cfg(windows)]`, like the tests that use them |
| sucrose-engine-cef browser.rs | `Pump` + methods (`schedule`, `take`, `peek`), `Repainted::pending`, `clear`, `wait_for`, `answered`; then `Mutex`/`PoisonError` imports | `#[cfg(any(test, all(windows, any(x86_64, aarch64))))]`: the Windows host and the unit tests are the only users |
| sucrose-config tests/store.rs | unused `OpenOptions` | imported inside the two Windows-only tests |
| sucrose-ipc tests/socket.rs | unused `time::Duration` | imported inside the Windows-only test |
| sucrose (render.rs:549, service.rs:2991) | `clippy::drop_non_drop` on `drop(surface)` and `drop(tray)` (visible only after the crates below it compiled) | empty `Drop` on the stubs in unsupported.rs; the explicit drops stay (they order the shutdown) |
| sucrose-platform | `AppProcess` re-export (E0432) | Task 1 |

Tests (`test-1.log`, 688 + others): one failure, `service::properties::tests::a_filedropdown_target_exists_only_for_a_filedropdown_with_a_folder_inside_the_theme` ("C:\\x" is refused). Class (a), a Windows assumption in the test: `file_target` relies on `Path::components`, where `C:\x` is a drive prefix on Windows and an ordinary file name on Linux and macOS. The case is now only expected on Windows (`cfg!(windows)`); the other four escaping folders are still refused everywhere. No production code changed.

Counts: 15 files over six crates plus the stub file are within the fences (under 15 workspace files, under 60 items); no stop rule and no fence was reached. No class (b) container artifact appeared (no root or read-only failure), and no class (c) item (no headless-only test failure, no missing system package, no Cargo or CI change).

## Totals

- Linux container, final run: clippy exit 0; tests 2497 passed, 0 failed, 73 ignored (70 result lines).
- Windows gate: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast` 2620 passed, 1 failed, 117 ignored (`target/p5l-windows-test.log`). The one failure was the known load-sensitive `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (apps/sucrose/tests/portal.rs:1573); rerun alone it passed. The two W-2 tests (data_hub graphic counters, service restart) passed in this run, so they appear load-dependent on this machine; what keeps CI red on the Windows runner is outside this task.

## macOS coverage

`cargo clippy --workspace --all-targets --locked --keep-going --target aarch64-apple-darwin -- -D warnings` in the container (`macos-full.log` shows the first attempt). Two dependency build scripts need the Apple toolchain and fail on Linux: `ring` (cc: unrecognized `-arch`, `-mmacosx-version-min`; reached by `sucrose` and `xtask`) and `gpui-pre-apple` (the Metal shader stitching; reached by `sucrose-portal`), confirmed with `cargo tree -i`. With `--exclude sucrose --exclude xtask --exclude sucrose-portal` the run exits 0: checked clean (lib, tests and integration targets) were sucrose-core, sucrose-engine-web, sucrose-platform, sucrose-config, sucrose-ipc, sucrose-log, sucrose-engine, sucrose-engine-vlc, sucrose-engine-mpv, sucrose-engine-mf, sucrose-engine-webview2, sucrose-engine-cef, sucrose-sysinfo, sucrose-engine-gif. Not checked: `sucrose` (the service binary, whose `drop` fix is proven only by the Linux run), `sucrose-portal` and `xtask`. CI's macos-latest job (native clippy, tests, the x86_64 check) stays the authority on the next push.

## Deviations from Plan

None in kind: every fix is a class (a) fix under the plan's rules. Notes:
- The `Drop` on the two stubs is an addition to `sucrose-platform` (rule 5, "extend the existing unsupported stubs"); the Capabilities literals are unchanged (diff gate: 0 lines).
- No lint suppression, no `#[ignore]`, no crate-wide allow, no test removed (`#[test]` added 0, removed 0).

## Line endings

All edits kept the working-copy endings: os_linux.rs, os_macos.rs, unsupported.rs, wmi_info.rs, browser.rs, store.rs, socket.rs and payload.rs stayed CRLF (inserted lines were normalised with `sed 's/\r\?$/\r/'` after `sed i`/`a` edits; 0 lines without CR before and after); graphic.rs, media.rs, network.rs, properties.rs and deferred-items.md stayed LF. `cargo fmt --all` was not needed (`--check` passed), so the Windows wrapper restored nothing.

## Docker volumes left in place (warm for later Linux checks)

| Volume | Size |
|---|---|
| sucrose-linux-target | 9.965 GB |
| sucrose-linux-registry | 529.9 MB |
| sucrose-linux-rustup | 1.426 GB |

Remove with `docker volume rm sucrose-linux-target sucrose-linux-registry sucrose-linux-rustup`.

## Decisions needed

None. (Unchecked here: the native macOS run, left to CI as above.)

## Known Stubs

None added. The `Drop` impls are no-ops by design on platforms without the feature.

## Self-Check: PASSED

- Commits 82aeefa7, 623a08eb, 87d0a53d, cfd8bfc0, 96ce7f4a, bcf448fd, 0def693e exist on develop-rust (`git log`); `git rev-list --count d5f92f0e..HEAD` is 7.
- `src/`, 04-VERIFICATION.md, every Cargo.toml, Cargo.lock and .github unchanged (`git diff --quiet d5f92f0e` exit 0).
- `target/linux-check/final.log` shows rustc 1.99.0 and exit=0.

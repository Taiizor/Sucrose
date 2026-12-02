---
phase: quick-261202-x4n
plan: 01
subsystem: platform
tags: [windows, i686, x86, ci, clippy, win32]
requires: []
provides:
  - "Windows x86 (i686-pc-windows-msvc) workspace compiles, passes clippy -D warnings and builds all tests"
affects: [sucrose-platform]
tech-stack:
  added: []
  patterns: ["inferred cast (as _) where a windows-crate signature differs by pointer width"]
key-files:
  created: []
  modified:
    - crates/sucrose-platform/src/os_windows/app.rs
    - crates/sucrose-platform/src/os_windows/surface.rs
    - crates/sucrose-platform/src/os_windows/gpu.rs
key-decisions:
  - "Window styles are written through an inferred cast so SetWindowLongPtrW compiles at both pointer widths; x64 bits unchanged"
  - "The two CEF-dependent portal tests that fail on i686 are handed to a follow-up task that enables CEF on Windows x86 (maintainer decision 2026-12-02); portal.rs is not changed here"
requirements-completed: [FND-01, FND-02]
status: complete
commits: 1
plan_head_before: 2b953a2d9f84bb24b13f0188fc3bc44b820bf64e
plan_head_after: 9c94966448d5e7b91e96af9535545d8ffb360cbb
actuals:
  tokens: 300  # chars/4 over the 7 added and 4 removed lines of the diff
  tasks: 3
  commits: 1
completed: 2026-12-02
---

# Phase quick-261202-x4n Plan 01: Windows x86 (i686) build fix Summary

**The Windows x86 target now compiles, lints clean and builds every test; the full i686 suite passes except two CEF-dependent portal tests, which are handed to the follow-up task that builds CEF for x86.**

## Scope

Scope of this task: the i686 build compiles and passes clippy; i686 test failures are limited to the two CEF-dependent portal tests, handed over (below). Nothing was pushed and no CI run was triggered. The real proof is the next CI run (job `check (windows-latest, i686)`) after the maintainer pushes.

## i686 target install

- Command: `rustup target add --toolchain 1.99.0 i686-pc-windows-msvc` (from the repo root).
- Result: `rustup target list --installed --toolchain 1.99.0` lists `i686-pc-windows-msvc` and `x86_64-pc-windows-msvc`.
- Remove it with: `rustup target remove --toolchain 1.99.0 i686-pc-windows-msvc`.
- `rust-toolchain.toml` is untouched. The i686 build output is `target/i686-pc-windows-msvc` (8.4 GB after the runs).

## Inventory of i686 errors

| # | Class | Crate | File:line | First error line | Fix (commit) |
|---|-------|-------|-----------|------------------|--------------|
| 1 | (a) | sucrose-platform | os_windows/app.rs:777 | E0308 mismatched types (isize vs i32) | `value as isize` became `value as _`, with a comment; SetWindowLongPtrW is SetWindowLongW (i32) on 32-bit in windows 0.62.2 (9c949664) |
| 2 | (a) | sucrose-platform | os_windows/surface.rs:715 | E0308, same | same fix (9c949664) |
| 3 | (a) | sucrose-platform | os_windows/gpu.rs:385 (test) | `this arithmetic operation will overflow` (arithmetic_overflow, 4 GiB as usize) | test value 3 GiB, expected 3072 MB, comment (DXGI reports SIZE_T); found by the test build, clippy did not show it (9c949664) |
| 4 | (d), S2 handed over | apps/sucrose tests | tests/portal.rs:747 `use_plays_a_web_theme` | assertion: the engine that started is CEF | not changed here; follow-up task (see below) |
| 5 | (d), S2 handed over | apps/sucrose tests | tests/portal.rs:878 `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` | assertion: the default engine is CEF on slot 0 | not changed here; follow-up task (see below) |

x64 behavior is unchanged: the x64 value written by `set_window_long` is the same zero-extended isize, and the test change only lowers a test constant that fits both widths. No `target_pointer_width` or `target_arch` cfg was added.

## Handed over to the CEF-on-x86 follow-up

Items 4 and 5 fail at i686 and fail again when rerun alone (`target/x4n/i686-rerun-alone.log`: 0 passed, 2 failed), so they are not load-sensitive. Both tests assume the engine that plays a Web wallpaper is CEF and skip only when Web is not playable. On x86 CEF is not built (D-036: the cef dependency and `mod imp` are gated to x86_64 and aarch64), so Web stays playable through the WebView2 fallback. The test does not skip, and the renderer log says `engine started engine="WebView2"` where the assertion expects `Cef`. The same two tests pass on x64 (`target/x4n/x64-portal-two.log`: 2 passed). This is correct behavior of today's x86 build, not a 32-bit bug.

The maintainer decided (2026-12-02) to enable CEF on Windows x86 now, in a separate quick task. The two portal tests stay unchanged and should pass once CEF runs on x86. Facts for that task: the i686 Rust target is now installed (D-036 said it was not, which was the only reason CEF was not built for x86); the windows32 CEF archive is pinned and verified; cef-dll-sys 156.7.0 ships i686 bindings; `apps/sucrose/build.rs` adds the libcef delay-load only for x86_64 and aarch64, and `crates/sucrose-engine-cef/Cargo.toml:21` plus `browser.rs:375` carry the arch gate; the CEF code calls SetWindowLongPtrW and GetWindowLongPtrW with isize, which will hit the same pointer-width issue fixed here once it compiles at 32-bit.

## Gate results

| Gate | Result |
|------|--------|
| i686 `cargo clippy --workspace --all-targets --keep-going --target i686-pc-windows-msvc -- -D warnings` | exit 0 |
| i686 `cargo test --workspace --no-run --target i686-pc-windows-msvc` | exit 0 |
| i686 `cargo test -p sucrose-platform --target i686-pc-windows-msvc` | 193+18+15+4+1 passed, 0 failed |
| i686 `cargo test --workspace --no-fail-fast --target i686-pc-windows-msvc` | 70 test binaries, 2614 passed, 2 failed (items 4 and 5), 117 ignored |
| x64 `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| x64 `cargo test --workspace --no-fail-fast` | 70 test binaries, 2627 passed, 0 failed, 117 ignored; no load-sensitive reruns were needed |
| `cargo fmt --all --check` | exit 0 |

The i686 suite was run once in full; after the decision it was not rerun, because the only code change since is none (the three-file commit predates the full i686 run). Logs are under `target/x4n/`.

## Diff guards

Against base 2b953a2d for `crates apps xtask`: 3 files, 7 insertions, 4 deletions; added `#[ignore]`: 0; added crate-level allow: 0; `#[test]` added 0, removed 0; added target cfgs: 0; CRLF files: 0; no change to `src`, any Cargo.toml, Cargo.lock, rust-toolchain.toml, .cargo, .github or docs. All edited files stay LF.

## Linux and macOS check

Skipped: every changed line is inside `os_windows` modules (`mod os_windows` is compiled only on Windows), so Linux and macOS compile none of it. macOS is left to CI.

## Deviations from Plan

**1. [Rule 1 - Bug] 32-bit overflow in a sucrose-platform test.** Found during Task 1; the unit test passed 4 GiB as a usize. Fixed in the same commit as the style cast (class (a), small, one crate). Commit 9c949664.

No other deviations. The plan's stop rule S2 was reached at Task 3 and resolved by the maintainer (handover above).

## Follow-ups

- Follow-up quick task: build CEF for Windows x86 (handover above). Its docs updates will cover D-036 and the CEF row of docs/FEATURES.md Architectures, which still say the i686 target "is not installed" (not edited here, to keep phase 4 verification current).
- `crates/sucrose-engine-vlc/tests/window.rs:70` joins `std::env::consts::ARCH` (x86 on i686), while `load.rs` and `player.rs` map x86 to i686. It is an ignored test; not changed.
- CI: the i686 job should compile and lint green after this commit; it stays red on the two portal tests until CEF is enabled on x86.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- app.rs, surface.rs and gpu.rs exist and carry the change; commit 9c949664 is an ancestor of HEAD; `git rev-list --count 2b953a2d..HEAD` is 1.

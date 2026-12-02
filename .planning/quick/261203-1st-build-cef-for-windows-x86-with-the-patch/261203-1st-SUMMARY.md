---
phase: quick-261203-1st
plan: 01
subsystem: engine-cef
tags: [cef, windows-x86, i686, cef-rs-fork, vc-redist, ci]
status: complete
requires: [quick-261203-12b, quick-261202-x4n]
provides: [cef-on-windows-x86, patched-cef-git-dependency]
affects: [crates/sucrose-engine-cef, crates/sucrose-platform, apps/sucrose, xtask, .github/workflows/rust.yml]
tech-stack:
  added: []
  patterns: ["[patch.crates-io] to a pinned git rev", "registry view chosen per architecture"]
key-files:
  created: []
  modified:
    - Cargo.toml
    - Cargo.lock
    - deny.toml
    - crates/sucrose-engine-cef/Cargo.toml
    - crates/sucrose-engine-cef/build.rs
    - crates/sucrose-engine-cef/src/lib.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-cef/src/scheme.rs
    - apps/sucrose/build.rs
    - crates/sucrose-platform/src/os_windows/prereq.rs
    - xtask/src/fetch_engines.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - .claude/rules/cargo.md
decisions:
  - "D-052: CEF on Windows x86 through a patched cef from the Taiizor/cef-rs fork (supersedes the x86 bullet of D-036)"
metrics:
  duration: "about 25 minutes"
  completed: 2026-12-03
actuals:
  tokens: 40000
  tasks: 3
  commits: 4
plan_head_before: 48c1ecf492cbb8e38fe16574b1e2c77ed30cb44b
plan_head_after: 47d5d2955eb0ae8bf4bce8aeebd9e6bb22d900d3
---

# Phase quick-261203-1st Plan 01: CEF for Windows x86 Summary

CEF is now built, delay-loaded and offered on Windows x86 from the patched cef of the Taiizor/cef-rs fork (rev 66dbfff9c989c19c12399ecbb44849ba095f6b26), and both CEF portal tests play the hello Web theme on CEF from the i686 sucrose.exe. Nothing was pushed and no upstream PR or issue was opened.

## Commits

| Task | Commit | Message |
|------|--------|---------|
| 1a | 38249057 | fix: read the x86 VC++ runtime from the 32-bit registry view |
| 1b | d5498409 | feat: build CEF for Windows x86 from the patched cef fork |
| 2 | 73ab0bdd | ci: build and test CEF in the Windows x86 job |
| 3 | 47d5d295 | docs: record CEF on Windows x86 through the patched cef fork (D-052) |

## What changed

- **VC++ view (prereq.rs):** new `registry_view(arch)`: x86 reads KEY_WOW64_32KEY, x64, ARM64 and Other read KEY_WOW64_64KEY; `vc_redist` uses it. A unit test pins the view per architecture (written first, red by compile error, then green on x64 and i686). Before this, an i686 service reported CEF as missing the Redistributable (reg.exe /reg:64 lists only X64, /reg:32 lists X86 and X64 on the maintainer's machine).
- **Patch:** `[patch.crates-io] cef = { git = ..., rev = 66dbfff9... }` at the end of the root Cargo.toml; deny.toml has `allow-git = ["https://github.com/Taiizor/cef-rs"]` and unknown-git stays deny.
- **Lock diff:** only three entries moved, exactly as the plan allowed: `cef`, `cef-dll-sys` and `download-cef` (registry source and checksum replaced by the fork rev). cef-dll-sys and download-cef came from the same checkout, so cef-dll-sys needed no patch line of its own. No "patch was not used" warning; `cargo tree -i cef --target all` shows the fork rev; `cargo metadata --locked` exits 0.
- **Gates:** `target_arch = "x86"` added to all 17 two-architecture gates (Cargo.toml, lib.rs, browser.rs, scheme.rs) and "x86" to both build.rs arch matches; the git grep for the old pair finds nothing. Doc comments of BUILT, NO_BUILD_FOR_ARCHITECTURE, the stub subprocess module, the stub mod imp and CefError::Unsupported rewritten. NO_BUILD_FOR_ARCHITECTURE and engines.rs keep their behavior.
- **32-bit style casts (browser.rs):** `without_sizing_frame` takes and returns u32 style bits; `drop_sizing_frame`, the window test and the visibility closure read GWL_STYLE as u32 and the write goes back through `as _` (isize on 64-bit, i32 on 32-bit). No other i686 compile issue came up in sucrose-engine-cef.
- **xtask:** `dist_fetched` counts "i686" with x86_64 and aarch64; the test asserts i686 not fetched while empty, fetched with an archive.json, and a target with no CEF build (arm64ec) as fetched (red first, then green).
- **CI:** i686 matrix entry has `cef: true`; the fetch runs `--arch ${{ matrix.arch }}`; the CEF restore key uses `matrix.arch` instead of `runner.arch`. The python structure check against 48c1ecf4 prints "rust.yml structure ok: CEF jobs ['aarch64', 'i686', 'x86_64']" and actionlint exits 0.
- **Docs:** D-052 added, D-036 amended, FEATURES.md (CEF row Win x86 now a tick, prerequisite row), ARCHITECTURE.md (CI bullet, engine crate line) and .claude/rules/cargo.md updated. FEATURES.md still has no final newline; every changed file is LF.

## Gate results

| Gate | Result |
|------|--------|
| cargo fmt --all --check | clean |
| clippy -D warnings, workspace, x64 | exit 0 |
| clippy -D warnings --keep-going, workspace, i686 | exit 0 |
| cargo test --workspace --no-fail-fast, x64 | 2628 passed, 0 failed, 102 ignored (x4n: 2627 passed) |
| cargo test --workspace --no-fail-fast, i686 | 2628 passed, 0 failed, 113 ignored (x4n: 2614 passed, 2 failed) |
| cargo metadata --locked | exit 0 |
| Linux Docker harness (rustc 1.99.0, clippy and tests with --locked) | exit 0, 2498 passed, 0 failed (log target/linux-check/1st-linux.log) |
| Portal CEF tests, i686 (target/1st/t1-portal-i686.log) | 2 passed, no skip line |
| Portal CEF tests, x64 (target/1st/t1-portal-x64.log) | 2 passed, no skip line |
| cargo test -p sucrose-engine-cef --target i686-pc-windows-msvc | 52 passed (runs drop_sizing_frame on real windows at 32-bit) |
| cargo test -p xtask ci_knows_whether_the_cef_dist_of_the_host_is_fetched | 1 passed |

No test needed a rerun: there was no failure in either suite, so no load-sensitive rerun is recorded. The i686 count rose by 14 passed and lost the two failures because the CEF tests of the engine crate and the two portal tests now compile and pass at 32-bit; x64 rose by the one new registry_view test.

## Renderer evidence (engine="Cef")

The two i686 portal tests assert the renderer log: `use_plays_a_web_theme` requires that the engine that started contains "Cef" and `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` requires `starts(log)[0]` to contain `engine="Cef"` (portal.rs lines 747 and 879); a WebView2 start fails them. Both passed on i686 (13.99 s) and x64 (15.04 s). The tests read the renderer log from their scratch data folder and do not print the line, so the log file of the cargo run (target/1st/t1-portal-i686.log) holds only the pass lines; the evidence is the assertion, not a quoted log line.

## Build times

The first i686 workspace clippy with CEF (check only) took 1 min 48 s. The first i686 test build that compiled the libcef wrapper plus linked and ran the two portal tests took 53.8 s end to end in total. No build script line said cef-dll-sys was downloading CEF.

## Deviations from Plan

None - plan executed as written. Two notes:
- The plan path given to the executor named the 12b folder; the real plan lives in .planning/quick/261203-1st-build-cef-for-windows-x86-with-the-patch/, and this SUMMARY is there.
- docs/FEATURES.md prerequisite row: my first wording kept the old "{x86,x64,ARM64}, 64-bit view" text the plan's check forbids; it was reworded before the commit.

## MEASUREMENTS.md decision

No row was added to docs/MEASUREMENTS.md (CLAUDE.md non-negotiable 6 is addressed by this note): `cargo xtask measure` has no target or executable option, so an x86 renderer measurement needs a separate release i686 build and a desktop run, which is not cheap. The x86 dist size (354 MB unpacked, 147 MB archive) is in D-052 and the FEATURES.md CEF row. An x86 RAM/CPU run is a follow-up for the parity measurement round.

## Not run locally

cargo-deny is not installed (and was not installed): only CI's deny job (EmbarkStudios/cargo-deny-action) checks the new allow-git entry and the git source.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register: the git source of cef (T-1st-01) is pinned to the full sha in Cargo.toml and Cargo.lock and allowed by one allow-git entry.

## Follow-ups

1. The upstream PR to tauri-apps/cef-rs, after the maintainer's review, with the licensing question first: may lines from an Apache-2.0-only project (tanso) go into the "Apache-2.0 OR MIT" cef-rs. Not opened here.
2. Drop the [patch.crates-io] section and the allow-git entry once an upstream cef release for the pinned CEF has complete i686 wrappers.
3. An x86 RAM/CPU measurement in the parity round.
4. **The real proof is the next CI run after the maintainer pushes:** the i686 job now builds and tests with CEF (fetch --arch i686, own cache key, CMake and Ninja check) and the deny job checks the git source. Nothing was pushed.

## Self-Check: PASSED

- Commits 38249057, d5498409, 73ab0bdd, 47d5d295 exist on develop-rust (git rev-list 48c1ecf4..HEAD = 4).
- Logs exist under target/1st/ and target/linux-check/1st-linux.log; no sucrose.exe process was left running (tasklist.exe).

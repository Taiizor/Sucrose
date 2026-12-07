---
phase: 05-m4-product-features
plan: 21
subsystem: toolchain-and-ui-dependency
tags: [ui-06, d-056, rust-1.100, gpui-kit-0.13, gpui-pre-windows, rtl, directwrite, release-gate]
requires:
  - phase: 05-m4-product-features
    provides: "05-18 Round A foundation (limit 1 of docs/GPUI.md open, the 2 of 30 editor-close residual, the Linux container harness)"
provides:
  - "rust-toolchain.toml 1.100.1, workspace rust-version 1.100, gpui-kit =0.13.0 and the test-only gpui (gpui-pre) =0.3.16 in lockstep (one gpui-pre in Cargo.lock)"
  - "A release Portal that draws Arabic and Hebrew in reading order (limit 1 of docs/GPUI.md fixed, measured against an Edge reference)"
  - "docs/DECISIONS.md D-056"
affects: [05-22, 05-23, 05-29, 05-33, ui-06]
plan_head_before: 7d360413c67d7b266a0c26449aa91e05d4e8a88c
plan_head_after: bce7b01de549ed30961699284d6cdb7ddc59c214
key-files:
  created: []
  modified:
    - rust-toolchain.toml
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-sysinfo/Cargo.toml
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/atlas.rs
    - apps/sucrose-portal/src/background.rs
    - apps/sucrose-portal/src/settings/row.rs
    - docs/DECISIONS.md
    - docs/GPUI.md
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
key-decisions:
  - "D-056 (Accepted; chosen by the maintainer on 2026-12-06): Rust 1.100.1 and gpui-kit =0.13.0 with gpui-pre =0.3.16 in lockstep; gpui-kit 0.12 skipped; no fork, patch or Portal workaround"
requirements-completed: []
duration: about 85 min wall (long builds, 30 editor closes and the Linux container were wait time)
completed: 2026-12-07
status: complete
actuals:
  tokens: 26000   # chars/4 over the diff of plan_head_before..plan_head_after without Cargo.lock
  tasks: 3
  commits: 3
coverage:
  - id: D1
    description: "Release gate: gpui-kit 0.13.0 is published and both Zed fixes are in the published gpui-pre-windows 0.3.16"
    requirement: "UI-06"
    verification:
      - kind: other
        ref: "target/upgrade-gate/verdict.txt (verdict=PASS; pr_67281=176/176, pr_67847=77/81), the plan's awk recomputation"
        status: pass
    human_judgment: false
  - id: D2
    description: "Toolchain 1.100.1 then gpui-kit 0.13.0 with gpui-pre 0.3.16 in two commits; workspace builds, clippy and tests pass"
    verification:
      - kind: other
        ref: "cargo xtask ci (3143 passed, 0 failed, 129 ignored, 78 binaries); cargo tree -p sucrose-portal -i gpui-pre names one version"
        status: pass
    human_judgment: false
  - id: D3
    description: "A release Portal in Arabic and Hebrew draws the Library tab label and the search hint in reading order, joined like an Edge reference"
    requirement: "UI-06"
    verification: []
    human_judgment: true
    rationale: "No GPUI test can see glyph order; I read the captures against an Edge rendering, the maintainer's own look at Arabic and Hebrew is 05-33's"
  - id: D4
    description: "Focus, title bar and scrollbar tests pass on the new gpui-kit; 0 of 30 editor closes logged the vsync line"
    verification:
      - kind: unit
        ref: "priority_dialog (3), display_keyboard_focus (1), rtl_title (1), theme_title_bar (1), grid_scrollbar (3); target/upgrade-close/cycles-16-30.txt and the first 15 cycles"
        status: pass
    human_judgment: false
  - id: D5
    description: "Linux container passes clippy -D warnings and the workspace tests on 1.100.1; cargo deny check ran on the new lock file"
    verification:
      - kind: other
        ref: "target/linux-check/upgrade.log: rustc 1.100.1, clippy finished, 2980 passed 0 failed; cargo deny: advisories FAILED (serde_json 1.0.154, present before this plan), bans, licenses, sources ok"
        status: fail
    human_judgment: true
    rationale: "The advisories finding is not caused by this plan, but the maintainer decides how the serde_json advisories are handled"
---

# Phase 05 Plan 21: Rust 1.100.1 and gpui-kit 0.13 upgrade Summary

**Rust 1.100.1 and gpui-kit 0.13.0 (gpui-pre and gpui-pre-windows 0.3.16, one gpui-pre in the lock file) carry Zed's right-to-left glyph-order fix: a release Portal in Arabic and Hebrew now draws the Library tab label and the search hint in reading order like an Edge reference, and 0 of 30 editor closes logged the vsync line (2 of 30 before).**

## Performance

- **Duration:** about 85 min wall; most of it builds (the toolchain change made all of target/ stale), the 30 editor closes and the Linux container
- **Started:** 2026-12-07T15:11Z, **Completed:** 2026-12-07T16:40Z
- **Tasks:** 3 (Task 1 gate PASS, no checkpoint presented; Task 2 tracer; Task 3 auto)
- **Files modified:** 13 (and Cargo.lock)

## What was run and what was only read

Run by me:
- **Task 1 gate** (nothing in the repository changed before it passed; `git status` showed only the STATE.md edit that was already there): crates.io API read; `gpui-kit-0.13.0.crate`, `gpui-pre-0.3.16`, `gpui-pre-windows-0.3.16`, `gpui-base-0.13.0` and `gpui-component-0.13.0` downloaded from static.crates.io and extracted under target/upgrade-gate/crates; `gh pr view` and `gh pr diff` of zed #67281 and #67847 (both MERGED, 2026-12-03 and 2026-12-04). The added lines of each PR's `crates/gpui_windows` hunks (blank, comment-only and under-20-character lines dropped) were searched in the same-named file of the published gpui-pre-windows source with a script in the scratchpad (exact-line search, not `grep -rF`, so the result is per file): **#67281 176 of 176, #67847 77 of 81**. The four unmatched lines are in `platform.rs` (`| WM_GPUI_FORCE_UPDATE_WINDOW`, `if self.state.directx_devices.borrow().is_some() {`, `.replace(Some(directx_devices.clone()));`, `Some(WPARAM(validation_number)),`): the published source words them differently. For #67281 the found lines sit in `DrawGlyphRun` (`direct_write.rs`, the odd-`bidiLevel` branch with `is_rtl`) and its tests; the PR's `layout.runs.reverse()` is in the gpui-pre crate. Verdict: `gpui_kit=0.13.0`, `gpui_pre=0.3.16`, `gpui_pre_windows=0.3.16`, `rust_version=` unstated in every published manifest (the 0.13.0 release notes say "Rust 1.100 is the minimum", so the workspace takes 1.100), `verdict=PASS`. The plan's awk recomputation printed PASS.
- **Toolchain commit** (`6892cfd3`): `cargo xtask ci` green on gpui-kit 0.10 with 1.100.1 (3132 passed, 0 failed).
- **gpui-kit commit** (`c76d4288`): `cargo check --workspace --all-targets`, then `cargo xtask ci` (3143 passed, 0 failed); `cargo tree -p sucrose-portal -i gpui-pre` names `gpui-pre v0.3.16` only; `cargo build --release -p sucrose -p sucrose-portal`.
- **Captures**: release Portal in Arabic and in Hebrew (scratch data folders target/upgrade-rtl/ar and /he, `General.Culture` AR and HE, `General.TelemetryData=false`, `--no-focus`, PrintWindow through capture.ps1), the Library page (`portal-ar.png`, `portal-he.png`) and the General page (`portal-ar-general.png`, `portal-he-general.png`); the reference `reference.png` from Edge headless (Segoe UI 20 px, `dir="rtl"`) of the four strings. I looked at all of them. Every Rust process I started was stopped (`tasklist` shows none).
- **Task 3 tests**: `priority_dialog` (3), `display_keyboard_focus` (1), `rtl_title` (1), `theme_title_bar` (1), `grid_scrollbar` (3) pass.
- **30 editor closes** on a release build (scratch target/upgrade-close/data with `--media-fixtures --select tone-video`, `SUCROSE_MEASURE_EDITOR=tone-video`, `--no-focus`, a scratch PowerShell helper that posts WM_CLOSE to the editor window of the Portal process I started and to nothing else, 2.5 s, both processes stopped each cycle): cycles 1 to 15 driven from my shell loop, cycles 16 to 30 by one scratch PowerShell script (target/upgrade-close/cycles.ps1, same steps); one trial cycle before them. **0 of 30 logged `(0x80070578)`, and no ERROR or WARN line at all after `editor placed`** (the last log reads `editor placed ... agree=true`). Before: 2 of 30 on 0.3.12.
- **Measurement**: release Portal in English on the library (target/upgrade-measure, one tone-video wallpaper, the Portal starts the service), `cargo xtask measure --side portal --seconds 60`: working set median 110 MB, peak 111; private median 88 MB, peak 88 (81 samples after a 20 s warm-up). The Round A M1 row read 112 and 103 MB. One run; the 15 MB lower private figure is not attributed (docs/MEASUREMENTS.md says so).
- **Linux container** (the 05-18 U6 harness, `docker info` answered when I got there): `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo clippy --workspace --all-targets --locked -- -D warnings` finished, `cargo test --workspace --locked` 2980 passed, 0 failed, 81 ignored; `cargo install cargo-deny --locked` (cargo-deny 0.22.3) worked and `cargo deny check` ran: **bans ok, licenses ok, sources ok, advisories FAILED**: RUSTSEC-2026-0649 and RUSTSEC-2026-0650, both on `serde_json 1.0.154`, plus a yanked-crate warning for `pin-project-lite 0.2.18`. Both crates are at the same version in `Cargo.lock` at `7d360413`, before this plan, so no crate the upgrade added is named. I did not fix them (out of scope; see Findings).
- Final `cargo fmt --all --check` and `cargo xtask ci`: exit 0, 3143 passed, 0 failed, 129 ignored, 78 result lines.

Only read, not run: the macOS side of the title bar padding (gpui-component 0.10.0 source, not re-read in 0.13), CI on Linux and macOS after a push (not available to me), the 0.11/0.12/0.13 release notes (read from the GitHub releases of longbridge/gpui-kit, which carry the breaking-change lists; gpui-kit has no CHANGELOG file in the crate).

## Release notes read (breaking changes that touch what the Portal uses)

- 0.13: `App::open_window` is asynchronous (hits `main.rs` and `app/editor.rs`, fixed); `open_dialog` and `open_alert_dialog` return `DialogId` (no Portal closure needed a `;`); `TextMark`/`BlockNode::Root` fields (the Portal builds neither); tree-sitter 0.27 (unused).
- 0.12: `PopupMenuItem` variants gain fields (the Portal builds none), `InputMode::Extras`, WebView on upstream Wry (unused), `gpui-pre` and `web-threads` default features (the workspace uses the defaults), dialogs focus their first control on open (workarounds kept, tests pass).
- 0.11: `x11` default feature (defaults kept), `chrono` replaced by `jiff` in Calendar (unused), upstream GPUI blanket `IntoElement`, `Path`, `WindowBounds::centered` signature (compiled unchanged).
- Not in the notes, found by the compiler and the tests: `ShapedGlyphs` no longer derefs mutably (a test text system), and a dropped image is evicted one frame later (five tests).

## Deviations from Plan

**1. [Rule 3 - Blocking] `open_window` is asynchronous in gpui-pre 0.3.16**
- **Found during:** Task 2 (compile)
- **Issue:** `gpui_kit::open_window` returns a `Task`; `main.rs` and `app/editor.rs` matched on a `Result`.
- **Fix:** `main.rs` spawns a task that awaits the open, then activates the app (or logs and quits on an error, as before); `open_editor` moves the tracking, the raise and the placement move into one task that awaits the open (the monitor reference is dropped first so the task is `'static`). Behaviour is unchanged: the last run logged `editor placed ... agree=true`. One difference to know: two `open_editor` calls before the first task has run would open two editors (the slot is set when the task resolves); the task runs at the next turn of the loop, so no click path can reach it.
- **Files modified:** apps/sucrose-portal/src/main.rs, apps/sucrose-portal/src/app/editor.rs
- **Committed in:** `c76d4288`

**2. [Rule 1 - Bug in tests] Dropped images leave the atlas one frame later**
- **Found during:** Task 2 (`cargo xtask ci`; five tests in `atlas.rs` and `background.rs` failed)
- **Issue:** gpui-pre 0.3.16 evicts a dropped image that the last frame painted only when a frame without it has been drawn; the tests asserted the entry gone right after `run_until_parked`.
- **Fix:** test helper `gone_from_atlas` draws a frame without the image first; the background test does the same. `atlas::release_image` and `release_images` are unchanged and still correct; the header of `atlas.rs` and docs/GPUI.md say what 0.3.16 does.
- **Files modified:** apps/sucrose-portal/src/atlas.rs, apps/sucrose-portal/src/background.rs, docs/GPUI.md
- **Committed in:** `c76d4288`, `bce7b01d`

**3. [Rule 3 - Blocking] The test text system that stores glyphs from the left**
- **Found during:** Task 2 (`settings/row.rs` test)
- **Issue:** `ShapedGlyphs` has no `DerefMut`.
- **Fix:** the test rebuilds the glyph buffer with `ShapedGlyphs::from_vec`; the footer test it serves passes unchanged.
- **Files modified:** apps/sucrose-portal/src/settings/row.rs
- **Committed in:** `c76d4288`

**4. [Rule 1 - Toolchain lint] Unused dependency `sucrose-core` in `sucrose-sysinfo`**
- **Found during:** Task 2 step 1 (cargo 1.100's `cargo::unused_dependencies`, a warning)
- **Fix:** removed the line from `crates/sucrose-sysinfo/Cargo.toml` (nothing in the crate names `sucrose_core`); Cargo.lock loses one edge. In the toolchain commit `6892cfd3`.

**5. [Plan wording] The captures show the Library page, not only the General page**
- The plan starts the Portal on `GeneralSetting`, but the two strings to judge (`Portal.MainWindow.MenuLibrary`, `Portal.MainWindow.SearchBoxHint`) are on the Library page. I captured both pages in both languages; the glyph-order record rests on the Library captures.

**6. [Plan wording] The gate searched per file, not with `grep -rF` over the tree, and the manifests state no `rust-version`**
- Same result for every line it found; the per-file search is stricter. The workspace `rust-version` is 1.100 from the 0.13.0 release notes.

**7. [Environment, not mine] target/debug was emptied during the run**
- Between about 16:03 and 16:17 UTC `target/debug` was removed by something other than my commands (free space on E: went from 45 to 130 GB; no `cargo clean` or delete was run by me). The next test run rebuilt everything, and three tests in `apps/sucrose/tests/portal.rs` failed because the CEF runtime beside `target/debug` was gone ("CEF is not installed next to the executable"). I ran `cargo xtask fetch-engines --engine cef` (the repository's own pinned, hash-verified tool; it copied 240 files from the cache in `target/engines`, nothing downloaded) and the gate then passed. The libmpv and libVLC runtimes beside `target/debug` were not restored; the tests that need them are `#[ignore]`d.

**Total deviations:** 4 auto-fixed (2 Rule 3, 2 Rule 1) plus 3 notes. **Impact:** no behaviour change intended or seen; scope stayed inside the Portal's compile fixes and the plan's files.

## Findings outside this plan

- `cargo deny check` (Linux container, `cargo-deny 0.22.3`): RUSTSEC-2026-0649 and RUSTSEC-2026-0650 on `serde_json 1.0.154` (a direct workspace dependency, unchanged by this plan) fail the advisories check, and `pin-project-lite 0.2.18` is yanked (warning). CI runs `cargo deny`, so it will report them after a push; a `cargo update -p serde_json` (if a fixed patch exists) is a dependency update of its own. Not done here.
- Cargo 1.100 prints two more `unused dependency` warnings on Linux only (`tracing` in `sucrose-platform`, `image` in `sucrose-sysinfo`), because their users are Windows code. They are warnings, clippy `-D warnings` passes. Gating them with `cfg(windows)` dependency tables would be a manifest change for a later plan; not done.
- The editor and the Portal window open asynchronously now; any later plan that opens a window and uses its handle right away must continue from the task (see below).

## Known Stubs

None.

## Threat Flags

None. (T-05-41: exact pins, the published source read by the gate, Linux `cargo deny` run: it names `serde_json`, which this plan did not add. T-05-42: toolchain first in its own commit, `cargo xtask ci` after each step, the tests and captures above.)

## Names later plans rely on

- Unchanged: `atlas::release_image`, `atlas::release_images`, `close::close_window`, `close::close_portal`, `open_editor` (same signature, but it returns before the window exists), `track`, `forward`, `dialogs::footer()`, `PORTAL_PROTOCOL_VERSION`.
- New or changed API of the pinned crates the store plans will meet: `gpui_kit::open_window(options, cx, build) -> Task<Result<(AnyWindowHandle, Entity<V>)>>` (the builder must be `'static`; a dropped pending task cancels the open; in an async context call it inside `cx.update`); `WindowExt::open_dialog` and `open_alert_dialog` return `DialogId` (`close_dialog_by_id` exists); a dialog focuses its first control on open (gpui-component 0.12); `ShapedGlyphs::from_vec`; `AsyncApp::update` returns the closure's value directly (no `Result`).
- Test helper: `atlas::tests::gone_from_atlas` (test-only, private): draw one frame without the image, then check the atlas.
- Versions: `gpui-kit =0.13.0`, `gpui` (package `gpui-pre`) `=0.3.16`, gpui-pre-windows 0.3.16, `rust-version 1.100`, channel 1.100.1. D-056 is the entry; the next free decision id is D-057.

## Complete rule

`requirements-completed: []`: this plan marks nothing; UI-06 is marked by 05-33 (its A2 isolate capture and the Arabic and Hebrew eye checks run on this build). Limit 1 of docs/GPUI.md is recorded as fixed and measured by captures read against an Edge reference; the maintainer's own look is 05-33's.

## Next Phase Readiness

Ready for 05-22. The Linux container is green on clippy and tests; the `cargo deny` advisories above are for the maintainer. Nothing was pushed.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

## Self-Check: PASSED

Files found: rust-toolchain.toml, Cargo.toml, Cargo.lock, docs/DECISIONS.md, docs/GPUI.md, target/upgrade-gate/verdict.txt, the three captures and the reference, target/linux-check/upgrade.log, target/measure/upgrade-portal-en.json. Commits found on HEAD: 6892cfd3, c76d4288, bce7b01d. The SUMMARY is LF.

---
phase: 05-m4-product-features
plan: 106
subsystem: infra
tags: [gpui-pre, gpui-pre-d3d11, gpui-pre-windows, dxgi, warp, fork, d3d11]
requires:
  - phase: 05-m4-product-features
    provides: "05-105 window-open error chain and adapter lines; D-059 and D-061 (the Taiizor/gpui-pre fork, rev 6043e558)"
provides:
  - "gpui-pre-d3d11 0.3.16 as a third crate of Taiizor/gpui-pre (subdirectory gpui-pre-d3d11/), imported unchanged then changed: adapter walk from a given index, explicit WARP, next_adapter, adapter_name, is_software"
  - "gpui-pre-windows open_window retry on the next adapter, down to WARP, with the WARN text ending in 'trying the next adapter'"
  - "Fork main at 72cf839c0cf7c71a12e766e862d237bf43e3c50f (fast-forward of 6043e558, pushed with the maintainer's recorded approval)"
affects: [05-107, 05-108]
gap_ids: [G-05-11b]
actuals:
  tokens: 17000
  tasks: 3
  commits: 0
plan_head_before: 2b4f95a20b36afd5be73abe520b993602da7bc16
plan_head_after: 2b4f95a20b36afd5be73abe520b993602da7bc16
tech-stack:
  added: []
  patterns: ["D-061 pattern: import commit (byte-identical to the registry crate), change commit, SUCROSE.md per crate", "fork proven by a probe crate outside the tree with a file:/// git patch of all three crates"]
key-files:
  created: []
  modified: []
key-decisions:
  - "Fork half only: the Sucrose tree has no commit in this plan (commits: 0 counts the Sucrose tree; the three fork commits live in Taiizor/gpui-pre); the workspace patch and the decision entry are 05-107"
  - "The retry skips WindowKind::AnchoredPopup (never supported on Windows, fails on every adapter) and any window opened while another is open"
requirements-completed: []
coverage:
  - id: D1
    description: "gpui-pre-d3d11 0.3.16 imported byte-identical, then given the adapter walk, explicit WARP and the next_adapter, adapter_name and is_software API"
    verification:
      - kind: integration
        ref: "probe-106 tests::a_walk_past_every_adapter_ends_on_warp"
        status: pass
      - kind: integration
        ref: "probe-106 tests::a_warp_session_has_no_next_adapter"
        status: pass
      - kind: integration
        ref: "probe-106 tests::the_first_session_names_its_adapter"
        status: pass
    human_judgment: false
  - id: D2
    description: "gpui-pre-windows open_window retries on the next adapter down to WARP (compiles with and without the d3d11 feature)"
    verification:
      - kind: other
        ref: "probe-106 cargo check (d3d11) and probe-106-nod3d11 cargo check, both Finished"
        status: pass
    human_judgment: true
    rationale: "No window was opened and no renderer failure was provoked on this machine; the retry path itself is proven by the Sandbox re-run of 05-108"
  - id: D3
    description: "The three commits are on Taiizor/gpui-pre main as a fast-forward after the recorded approval"
    verification:
      - kind: other
        ref: "Task 3 verify command (approval record, remote main = clone HEAD = pushed rev, reflog push time after the record)"
        status: pass
    human_judgment: false
duration: 17min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 106: Adapter fallback in the gpui-pre fork Summary

**gpui-pre-d3d11 and gpui-pre-windows in Taiizor/gpui-pre now walk to the next DXGI adapter and finally to WARP when a window's renderer cannot be built; three commits are on fork main (72cf839c, fast-forward of 6043e558) after the maintainer's recorded "push onaylandı".**

## Performance

- **Duration:** 17 min of agent work (plus the wait for the maintainer's answer)
- **Started:** 2026-12-16T00:26:49Z
- **Tasks:** 3 (Task 1 tracer, Task 2 checkpoint, Task 3 recorded push)
- **Files modified in the Sucrose tree:** 0 (the work is in the fork clone; the SUMMARY and planning state are the only Sucrose commits)

## Accomplishments

- Commit A `bf6c40f3` imports gpui-pre-d3d11 0.3.16 into `gpui-pre-d3d11/`: the sha256 of the `.crate` equals the Cargo.lock checksum `12b6dcd2…c72942c` and `diff -rq` against the registry source (`.cargo-ok` left out) is empty (`target/vlog/106-diff-import.txt`, 0 bytes).
- Commit B `51628a75` (gpui-pre-d3d11 src only plus SUCROSE.md): `D3D11Session::starting_at(disable_direct_composition, first_adapter)`, `next_adapter()`, `adapter_name()`, `is_software()`; `new(disable)` equals `starting_at(disable, 0)`; the device set remembers adapter index, name and software flag (software = DXGI software flag or the Microsoft Basic Render Driver); when `EnumAdapters` has no adapter left the device is made on WARP through `EnumWarpAdapter`; device-loss recovery walks again from the session's first index; a failed `D3D11CreateDevice` and a failed `create_renderer` name their adapter. One token (`..`) in a destructuring of `directx_renderer.rs`.
- Commit C `72cf839c` (gpui-pre-windows): `create_window_on_some_adapter` retries `WindowsWindow::new` on the next adapter while no window is open (WARN with adapter name and `{error:#}`, ending in "trying the next adapter"; `detach_gpu`, `attach_gpu_session`, parameters copied by `copy_window_params`), the `#[cfg(not(feature = "d3d11"))]` stub gains the four methods, SUCROSE.md section. The gpui-pre root is unchanged (`git diff --quiet 6043e558 HEAD` outside the two subdirectories).
- Probe outside the tree (Windows temp folder, copy of rust-toolchain.toml, `file:///` git patch of gpui-pre, gpui-pre-windows and gpui-pre-d3d11 at the clone HEAD): `cargo metadata` shows the three packages from one source, `cargo check` Finished with no error, `cargo test` 4 passed, 0 failed. The no-d3d11 probe finished both without the patch and with it.
- Task 3: the orchestrator recorded the approval and pushed; the gate (Task 3 verify, run as written) exits 0.

## Task Commits

All three fork commits are in the clone `%TEMP%\sucrose-forks\gpui-pre-106` and on Taiizor/gpui-pre main (full shas):

1. **Task 1a: import** - `bf6c40f387824dbabe88d19cc5706d3fd4fdcab6` Import gpui-pre-d3d11 0.3.16 as published on crates.io
2. **Task 1b: adapter walk and WARP** - `51628a75e604466f644369e04491df7bff6f959f` Fall back to the next adapter and WARP when a renderer cannot be built
3. **Task 1c: window retry** - `72cf839c0cf7c71a12e766e862d237bf43e3c50f` Retry a window on the next adapter when its renderer cannot be built

There is no task commit in the Sucrose tree (`commits: 0`, `plan_head_before` equals `plan_head_after` at the time of the SUMMARY); the SUMMARY commit follows.

Lines changed (new-file ranges): commit B: `directx_devices.rs` 17-18, 45-52, 56-58, 62-72, 91-93, 98-108, 139-151, 156-169, 182-184, 187-195, 199-232, 248-249; `directx_renderer.rs` 170; `gpui_d3d11.rs` 34-35, 39-40, 42-48, 50-51, 54, 58-77, 96-101, 131, 133-135; `SUCROSE.md` 1-38 (new). Commit C: `platform.rs` 338-399 (`create_window_on_some_adapter`), 490-495 (`attach_gpu` split), 848 (`open_window`), 1601-1641 (`copy_window_params`); `graphics.rs` 19-26, 30-41; `SUCROSE.md` 4-5, 31-64.

## Maintainer approval record (Task 2 and 3)

The resume message of the orchestrator carried the maintainer's reply verbatim as the line:

```
push onaylandı
```

with the translation "push approved". `target/vlog/106-approval.txt` (written by the orchestrator before the push, UTF-8, LF, mtime unix 1797381718) holds exactly:

```
reply=push onaylandı
translation=push approved
```

**Outcome: pushed.** The orchestrator checked that remote main was still 6043e558bf40a26a649dec0adf37d0b49cb55186, pushed from the clone as a fast-forward without force (`6043e55..72cf839  main -> main`; reflog entry `refs/remotes/origin/main@{1797381755}: update by push`, after the record), and `target/vlog/106-pushed-rev.txt` holds **72cf839c0cf7c71a12e766e862d237bf43e3c50f**, equal to the remote main (`106-remote-after.txt`) and the clone's HEAD.

## Names later plans rely on

For 05-107 (workspace patch, decision entry) and 05-108 (Sandbox re-run):

- Pushed rev: `72cf839c0cf7c71a12e766e862d237bf43e3c50f` of https://github.com/Taiizor/gpui-pre (main). It also holds gpui-pre unchanged since 6043e558 and the earlier gpui-pre-windows text-drop change.
- Three crates in that repository: `gpui-pre` (root), `gpui-pre-windows` (`gpui-pre-windows/`), `gpui-pre-d3d11` (`gpui-pre-d3d11/`, new). 05-107 adds `gpui-pre-d3d11 = { git = ..., rev = ... }` to the workspace patch and moves the other two lines to the same rev.
- Public API of `gpui_d3d11::D3D11Session`: `new(bool)` (unchanged), `starting_at(bool, u32) -> Result<Self>`, `next_adapter(&self) -> Option<Result<Self>>`, `adapter_name(&self) -> String`, `is_software(&self) -> bool`.
- The WARN literal `trying the next adapter` (the full message is "the window could not be created on adapter {adapter}: {error:#}; trying the next adapter") in gpui-pre-windows `src/platform.rs`; 05-108 greps the built Portal and setup for it. Other retry lines: "…and no adapter is left to try: …" and "…the next adapter has no usable device either: …", INFO "next adapter: {name} (software rasterizer: {bool})", INFO "Using GPU: {name}" per adapter tried.
- Scratch kept (not committed): clone `%TEMP%\sucrose-forks\gpui-pre-106`, probes `%TEMP%\sucrose-forks\probe-106`, `probe-106-nod3d11`, `probe-106-path`; `target/vlog/106-*` (fork-log, diff-import, probe-metadata/check/test, nod3d11-base/check, remote-before/after, approval, pushed-rev).
- Guard for 05-107: the patched `gpui-pre-windows` now needs `gpui-pre-d3d11` of the same rev (the retry calls `next_adapter`, `adapter_name`, `is_software`), so all three patch lines must move together.

## Decisions Made

- The Sucrose tree is untouched by this plan; Cargo.toml, Cargo.lock and deny.toml are not changed (`git status --porcelain -- Cargo.toml Cargo.lock deny.toml` prints nothing).
- Retry is skipped for `WindowKind::AnchoredPopup` (`PopupNotSupportedError`): it fails on every adapter and would only create sessions pointlessly.
- A failure to make the next session (WARP included) returns the window's own error and leaves the current session attached, so the platform never ends up headless by a failed retry.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Task 1's verify regex rejected `gpui_d3d11.rs`**
- **Found during:** Task 1 verify
- **Issue:** the commit-B filter `^gpui-pre-d3d11/(src/[a-z_]+\.rs|SUCROSE\.md)$` cannot match `gpui_d3d11.rs` (digits), a file the plan itself names for commit B, so the command exited 1 on a correct commit.
- **Fix:** ran the command from a scratch copy with `[a-z0-9_]+`; nothing else changed; it exited 0.
- **Files modified:** none (scratch copy only)

**2. [Rule 1 - Format] Commits B and C amended after rustfmt**
- **Found during:** Task 1, after the probe check
- **Issue:** `rustfmt --check` showed formatting differences in `directx_devices.rs` and `platform.rs`.
- **Fix:** formatted both, rebuilt B and C on a temporary branch (amend, cherry-pick, amend), main moved to the result; before any push, so the pushed history is the formatted one (final shas above).
- **Verification:** `rustfmt --check` clean on the four changed `.rs` files; probes re-run at the final HEAD.

**3. [Rule 2 - Extra evidence] Fourth probe test**
- **Issue:** the plan names three probe tests; I added `tests::walking_next_adapter_from_the_first_session_ends_on_a_software_adapter` (outside the commits, in the probe only): from the first session, `next_adapter` ended on a software adapter after 3 hops. All four passed.

**4. [Orchestrator-owned push] The orchestrator wrote the approval record and ran the push**
- Task 3 says the executor writes `106-approval.txt` and pushes. Because the orchestrator owns pushes to public repositories, the orchestrator wrote the record and then ran the push itself (the order the plan requires, record first, then push, was kept: record mtime 1797381718, push reflog time 1797381755) and resumed this agent. I wrote neither `106-approval.txt` nor `106-pushed-rev.txt` and did not push; Task 3's verify, run as written, exited 0.

---

**Total deviations:** 4 (1 plan verify defect, 1 format amend, 1 extra test, 1 process note)
**Impact on plan:** none on the result.

## Issues Encountered

None. A first probe `cargo check` and the rustfmt amend were routine; no os error 1455 occurred.

## Out-of-scope finding

`WindowsWindow::new` (gpui-pre-windows `src/window.rs`) disables the active window with `EnableWindow(parent, false)` for a `WindowKind::Dialog` before the window is created. When creation then fails, nothing re-enables the parent. This predates the plan and was left alone; with the retry, a Dialog that fails on every adapter still leaves its parent disabled, as before.

## What I ran and what I only read

Ran: the fork clone, commits A to C, `diff -rq` and sha256 of the import, `rustfmt --check`, probe `cargo metadata`, `cargo check` (d3d11, path, and the two no-d3d11 variants) and `cargo test` (4 tests, they make D3D11 devices, no window), Task 1's verify (with the regex fix), Task 2's verify and Task 3's verify. Not run: any window or renderer failure (no window was opened; the retry path is compiled, not exercised: 05-108's Sandbox re-run does that); the workspace gate (no Sucrose source changed); cargo fmt/clippy/test of the Sucrose workspace (nothing to build). Windows toolchain only; Linux/macOS builds of the fork crates do not exist (`#![cfg(target_os = "windows")]`).

## Threat Flags

None. The unsafe code added to the fork follows the crate's own wrappers with SAFETY comments (T-05-294); no new FFI surface in Sucrose.

## Known Stubs

None.

## Next Phase Readiness

05-107 can patch the workspace to rev 72cf839c (three crates) and write the decision entry and GPUI lesson; 05-108 re-runs the Sandbox and greps for the WARN literal.

## Self-Check: PASSED

- Pushed rev 72cf839c0cf7c71a12e766e862d237bf43e3c50f equals the recorded `106-pushed-rev.txt`, the remote main and the clone HEAD; the three fork commits are ancestors of it.
- `target/vlog/106-approval.txt` first line `reply=push onaylandı`; Task 3 verify exit 0.
- Sucrose tree clean before this SUMMARY; Cargo.toml, Cargo.lock, deny.toml unchanged.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-16*

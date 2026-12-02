---
phase: quick-261203-2uy
plan: 01
subsystem: cef-rs fork (external clone)
tags: [cef, windows-x86, stdcall, upstream-pr-prep]
status: complete
commits: 3
---

# Quick 261203-2uy: Upstream cef-rs PR branch for 32-bit Windows Summary

Branch `feat/windows-x86-stdcall` (three Conventional Commits on upstream dev 3210792) is pushed to Taiizor/cef-rs; no pull request or issue exists anywhere, and `sucrose/cef-v156.7.0-i686` still points at 66dbfff9.

## What was done

- Port of tanso 1c15c1432d3bdea55303eef55f0b710045f61a24 onto upstream dev: wrapper generator keeps the declared calling convention, `rc.rs` uses stdcall on 32-bit Windows, i686 wrappers regenerated, README x86 row, CHANGELOG entry.
- Example fix (maintainer chose "fix the example" over excluding it in CI): `tests_shared` did not compile on i686 because windows-sys aliases the `*WindowLongPtrW` functions to the i32 `*WindowLongW` there.
- New `windows-x86` CI job after `cross-compile-windows`.
- Environment incident: the first run of the CI command without `--exclude tests_shared` died when the machine ran out of RAM (many "Doc-tests cef ... FAILED" lines at the end of target/2uy-i686-workspace-test.log, session killed). The rerun with `-j 4 -- --test-threads=4` and 14.3 GB free memory passed everything, so the earlier doctest failures were the crash, not the port.

## Commits (on the fork, base upstream/dev 3210792)

| Sha | Message |
|---|---|
| a2547bf | feat: support 32-bit Windows |
| ec44d87 | fix(examples): build tests_shared on 32-bit Windows |
| ef9da37 | ci: test 32-bit Windows |

Remote head equals local HEAD: ef9da370bea6c77d7dbc4a3a630703b67d261818 (git ls-remote).

- Branch: https://github.com/Taiizor/cef-rs/tree/feat/windows-x86-stdcall
- Compare: https://github.com/tauri-apps/cef-rs/compare/dev...Taiizor:cef-rs:feat/windows-x86-stdcall

Files changed against upstream/dev: 7 (the plan said 6; the example fix added `examples/tests_shared/src/browser/util_win.rs`): `.github/workflows/rust.yml`, `README.md`, `cef/CHANGELOG.md`, `cef/src/bindings/i686_pc_windows_msvc.rs`, `cef/src/rc.rs`, `examples/tests_shared/src/browser/util_win.rs`, `update-bindings/src/parse_tree.rs`. All LF (git ls-files --eol), working tree clean.

## Numbers

- i686 wrappers: 786 of 3303 methods and 0 trampolines before; 3303 methods and 290 stdcall trampolines after (equal to x86_64).
- The other 7 targets regenerate byte-identical to upstream/dev.

## Test results (Windows 11 x64, WOW64 for i686; toolchain cargo +1.99.0, stable equals 1.99.0, i686 std only installed there, no rustup change)

- cef lib test, i686 and x64: ok (dictionary_value_out_param passes on both).
- CI job's command (`cargo test --target i686-pc-windows-msvc --workspace --exclude update-bindings --no-fail-fast -j 4 -- --test-threads=4`, CEF 158 x86 dist, log target/2uy-i686-workspace-test-rerun.log in the clone), exit 0: cef lib 5 passed, cef-dll-sys 2 passed, download-cef 2 passed, tests_shared 1 passed, Doc-tests cef 68 passed (11.44 s), all other binaries 0 tests, 0 failed anywhere.
- An earlier run with `--exclude tests_shared` also passed (68 doctests ok), before the example fix.
- rust.yml structure check: ok (jobs rust, cross-compile-windows, windows-x86; existing jobs identical to dev). actionlint: base output empty, new output empty, diff identical.
- Pushed ref checks: remote branch equals local HEAD; sucrose/cef-v156.7.0-i686 = 66dbfff9c989c19c12399ecbb44849ba095f6b26; `gh pr list --repo tauri-apps/cef-rs --author Taiizor --state all` empty.

Not verified locally: the CI job itself on GitHub's windows-latest runner (cache path expansion of `~/.local/share/cef-x86`, PowerShell `$env:CEF_PATH` within the step). It mirrors tanso's job and the other jobs' conventions; the first real run is the PR's CI.

## Deviations from Plan

- [Rule 1 - Bug] The example `tests_shared` failed to compile on i686 (isize vs i32 window-long APIs); fixed in ec44d87 on the maintainer's choice. Diff is 7 files instead of 6.
- The previous executor was cut off by an out-of-memory crash; Task 3 was finished by a continuation executor.

## Threat flags

None. Nothing opened upstream; only the one branch was pushed (no force).

## PR draft (for the maintainer's review; not opened)

**Title:** `feat: support 32-bit Windows`

**Description:**

### Summary

`cef` did not build for `i686-pc-windows-msvc`. CEF declares its callbacks `__stdcall` on 32-bit Windows, and bindgen keeps that in `cef-dll-sys`. The wrapper generator, however, dropped every function pointer whose convention was not C, so the generated i686 file had only 786 of the 3303 wrapper methods and no callback trampolines (x86_64 has 290). `rc.rs` also filled the ref-count slots with `extern "C"` functions, which fails with E0308 (mismatched ABI) there.

### Changes

- `update-bindings`: the generator emits each trampoline in the convention bindgen declared and fails generation on any convention it does not know.
- `cef/src/rc.rs`: ref-count callbacks use stdcall on 32-bit Windows and C elsewhere.
- `cef/src/bindings/i686_pc_windows_msvc.rs`: regenerated with the new generator from the unchanged `cef-dll-sys` bindings: 3303 methods and 290 trampolines, equal to x86_64. The other seven targets regenerate byte-identical to `dev`.
- `examples/tests_shared`: on i686, windows-sys aliases `SetWindowLongPtrW`/`GetWindowLongPtrW` to the `i32` `SetWindowLongW`/`GetWindowLongW`, so the `isize` casts and the `transmute::<isize, _>` did not compile. The casts now follow the parameter type and the old window procedure is transmuted through `usize`; types and bits are unchanged on x64 and arm64.
- README: x86 row in the Supported Targets table; `cef/CHANGELOG.md` entry.
- CI: a new `windows-x86` job builds and tests the workspace for `i686-pc-windows-msvc` against the exported x86 CEF distribution with its own cache. `update-bindings` is excluded: it generates on the host, and Windows asks to elevate a 32-bit executable whose name looks like an installer, which its test binary does.

### Testing

On Windows 11 x64 (32-bit binaries under WOW64), CEF 158 distributions exported with `export-cef-dir`:

- `cargo test -p cef` lib on i686 and x86_64: pass.
- `cargo test --target i686-pc-windows-msvc --workspace --exclude update-bindings --no-fail-fast`: all pass (cef 5 unit tests, cef-dll-sys 2, download-cef 2, tests_shared 1, 68 `cef` doctests).
- Regeneration of all eight targets: only the i686 file changes.
- `actionlint` on the workflow reports nothing new; the job itself has not run on GitHub yet.

### Notes

- The bindings-changed workflow will regenerate the i686 file with this generator after merge.
- The job uses its own CEF cache (`cef-windows-x86-<hash of Cargo.toml>`).

### Credit

Ported from kurogane-rs/tanso: https://github.com/kurogane-rs/tanso/commit/1c15c1432d3bdea55303eef55f0b710045f61a24 (tanso is Apache-2.0 OR MIT, like cef-rs).

No PR or issue was opened by the tooling; the maintainer opens the PR after review.

## Self-Check: PASSED

- Remote branch equals local HEAD ef9da37; Sucrose branch ref unchanged; no PR from the branch or by the author.
- Sucrose repository: only the quick-task directory is untracked/uncommitted.

---
phase: 05-m4-product-features
plan: 91
subsystem: packaging
tags: [versioninfo, embed-resource, icon, signpath, build-script, version]
requires:
  - phase: 05-m4-product-features
    provides: "05-76 and 05-88 build scripts of sucrose-elevate and sucrose-setup, D-029 version mapping"
provides:
  - "a VERSIONINFO resource in sucrose.exe, sucrose-portal.exe, sucrose-setup.exe and sucrose-elevate.exe: ProductName Sucrose, four-part ProductVersion and FileVersion, own FileDescription, CompanyName Taiizor, GPL-3.0-only copyright, OriginalFilename"
  - "the legacy app icon in the first three binaries (apps/sucrose/resources/windows/sucrose.ico)"
  - "SUCROSE_BUILD_VERSION: a build-time four-part version override read by the four build scripts and by sucrose_core::VERSION"
affects: [05-92, 05-93, 05-98, 05-99]
requirements-completed: []
actuals:
  tokens: 6500
  tasks: 2
  commits: 3
plan_head_before: d9167c1ad6c965a5d48328686884451df6712c41
plan_head_after: 5afeeb18915f5802fb2410f296b73c25764ef0c1
tech-stack:
  added: ["embed-resource 3.0.12 as a build-dependency of the four binaries (already locked through gpui-pre)"]
  patterns:
    - "a write_version_rc / build_version / four_parts triple copied into each build script (build scripts share no module)"
    - "the override is validated on every target; the resource is compiled on Windows MSVC targets only"
key-files:
  created:
    - apps/sucrose/resources/windows/sucrose.ico
  modified:
    - apps/sucrose/build.rs
    - apps/sucrose-portal/build.rs
    - apps/sucrose-setup/build.rs
    - apps/sucrose-elevate/build.rs
    - apps/sucrose/Cargo.toml
    - apps/sucrose-portal/Cargo.toml
    - apps/sucrose-setup/Cargo.toml
    - apps/sucrose-elevate/Cargo.toml
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-core/src/lib.rs
    - crates/sucrose-core/src/version.rs
    - docs/ARCHITECTURE.md
key-decisions:
  - "The resource is compiled with embed_resource::compile_for for the one named binary and checked with manifest_required, so a missing resource compiler fails the build instead of shipping a binary without the metadata SignPath enforces"
  - "The override accepts exactly four plain numbers, no sign, no leading zero, each at most 65535 (the Windows file version word); sucrose-core and the build scripts apply the same rule"
  - "No DECISIONS entry (the plan names none); no decision id was taken"
duration: 16 min
completed: 2026-12-15
status: complete
coverage:
  - id: D1
    description: "Each of the four built binaries reports ProductName Sucrose and ProductVersion 26.11.22.1 (the workspace version 26.11.22+1 by D-029)"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "PowerShell (Get-Item target/debug/<exe>).VersionInfo for sucrose, sucrose-portal, sucrose-setup, sucrose-elevate"
        status: pass
    human_judgment: false
  - id: D2
    description: "sucrose.exe, sucrose-portal.exe and sucrose-setup.exe carry the legacy icon; the helper has none; the linker manifest of sucrose.exe and the asInvoker manifest and import table of the helper are unchanged"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "ExtractAssociatedIcon pixel comparison against the .ico; grep -a of the manifest text; cargo xtask check-imports target/debug/sucrose-elevate.exe prints ok"
        status: pass
    human_judgment: false
  - id: D3
    description: "SUCROSE_BUILD_VERSION=26.11.22.9 gives ProductVersion 26.11.22.9 and sucrose_core::VERSION 26.11.22.9; three parts, five parts and a non-number fail the build script naming the variable and the four-part form"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/version.rs#version::tests::app_version_reads_a_four_part_build_version"
        status: pass
      - kind: unit
        ref: "crates/sucrose-core/src/version.rs#version::tests::a_build_version_without_four_numeric_parts_is_refused"
        status: pass
      - kind: other
        ref: "cargo build -p sucrose with SUCROSE_BUILD_VERSION=26.11.22, 26.11.22.1.2, 26.11.x.1 (exit 101, message names the variable) and 26.11.22.9 (exit 0)"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 91: Version resource and build-time version override Summary

**Every shipped binary carries a VERSIONINFO resource (ProductName Sucrose, four-part version, own description) and the three windowed ones the legacy icon, through a per-binary build script and embed-resource, and a packaging build can set the version with SUCROSE_BUILD_VERSION.**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-15T09:02:00Z
- **Completed:** 2026-12-15T09:18:00Z
- **Tasks:** 2
- **Files modified:** 14 (13 modified, 1 created)

## Accomplishments

- `sucrose.exe`, `sucrose-portal.exe`, `sucrose-setup.exe` and `sucrose-elevate.exe` report ProductName `Sucrose` and ProductVersion and FileVersion `26.11.22.1`, read back with PowerShell `VersionInfo` on the files under `target/debug` (none was started). Descriptions: `Sucrose`, `Sucrose Portal`, `Sucrose Setup`, `Sucrose elevated helper`.
- The icon is the legacy `ICO.ico` copied byte for byte to `apps/sucrose/resources/windows/sucrose.ico` (`git ls-files --eol`: `i/-text`); the shell icon of the first three binaries is pixel-identical to it, the helper's is not (it has none).
- `SUCROSE_BUILD_VERSION=26.11.22.9` changed ProductVersion and FileVersion to `26.11.22.9` and `sucrose_core::VERSION` (cargo rebuilt the dependants on its own). Three parts, five parts and `26.11.x.1` failed with `SUCROSE_BUILD_VERSION must have four numeric parts like 26.11.22.1, got <value>` (exit 101).
- `sucrose_core::version::LegacyVersion::from_four_parts` and `from_build`; `app_version` maps the Cargo form or the four-part form.

## Task Commits

1. **Task 1 RED: failing tests for the four-part build version** - `2907a4ca` (test)
2. **Task 1 GREEN: sucrose.exe resource, icon, override** - `baf6eb46` (feat)
3. **Task 2: Portal, setup and helper resources, ARCHITECTURE** - `5afeeb18` (feat)

RED assessment: with `from_four_parts` stubbed to refuse everything, both named tests failed on their first assertion (`left: Err(ComponentCount)`, `right: Ok(LegacyVersion { 26, 11, 22, 1 })` and `... 9`), the other nine version tests passed. `cargo test` output is not a report format of `gsd_run check tdd-red-evidence`, so that classifier was not run; the assessment is by reading the failures.

## Files Created/Modified

- `apps/*/build.rs` (four) - `build_version`, `four_parts`, `write_version_rc`; the existing link arguments and manifests are untouched, the resource is added beside them
- `crates/sucrose-core/src/lib.rs` - `VERSION` from `option_env!("SUCROSE_BUILD_VERSION")`, else the workspace version
- `crates/sucrose-core/src/version.rs` - `from_four_parts`, `from_build`, two tests
- `Cargo.toml`, four app `Cargo.toml` files, `Cargo.lock` - workspace dependency `embed-resource` 3.0.12 and its build-dependency lines
- `docs/ARCHITECTURE.md` - one sentence on the resource, the icon and the override

## Decisions Made

See key-decisions above. No `docs/DECISIONS.md` entry was written and no decision id was taken (the next free id is still the one after D-062 plus the planned D-063..D-066).

## Names later plans rely on

- `write_version_rc(version, binary, description, icon)`, `build_version()`, `four_parts()` in each of the four `apps/*/build.rs`
- `sucrose_core::version::LegacyVersion::{from_four_parts, from_build}`; `sucrose_core::VERSION` now follows `SUCROSE_BUILD_VERSION`
- `apps/sucrose/resources/windows/sucrose.ico` (the Portal and the setup name it as `../sucrose/resources/windows/sucrose.ico`)
- Tests: `version::tests::app_version_reads_a_four_part_build_version`, `version::tests::a_build_version_without_four_numeric_parts_is_refused`
- Packaging (05-92, 05-93): set `SUCROSE_BUILD_VERSION` in the environment of the build only (from WSL also `WSLENV=SUCROSE_BUILD_VERSION`); it is not an app flag or a setting and is set in no committed file, CI step or test

## Deviations from Plan

None - plan executed exactly as written. Two small choices inside the plan's text: the build scripts also refuse leading zeros and parts above 65535 (a VERSIONINFO word), and an empty override counts as malformed.

## Issues Encountered

- Task 1 was committed with only the sucrose crate's changes, so the three other apps' files were set aside under the scratchpad while `Cargo.lock` was regenerated and put back for Task 2. No effect on the result.

## Verification run

Run: `cargo test -p sucrose-core -- version::tests` (11 passed); `cargo build` of the four binaries; the PowerShell version, icon and manifest reads above; `cargo xtask check-imports target/debug/sucrose-elevate.exe` (prints `ok`); the four override builds; `cargo clippy --workspace --all-targets -- -D warnings` (clean); `cargo xtask ci` (exit 0); a final `cargo build --workspace` without the variable, so `target/debug` again holds the workspace version (`26.11.22.1` read back from `sucrose.exe`). `git diff 6cb15ec8 -- Cargo.lock` adds only the three member packages (`sucrose-elevate`, `sucrose-setup`, `sucrose-update`) and dependency-list lines, no third-party package.

Only read, not run: Linux and macOS builds (no Docker run here; the resource code runs only after the Windows MSVC check and the version check is platform-neutral, so the other legs should build unchanged). No FFI was added, so the 20-run loop of the notes did not apply. No process was started; no SignPath call, no network call, nothing under ../Certificate.

## Known Stubs

None.

## Threat Flags

None. T-05-194 mitigated: the metadata comes from the workspace version or a validated override.

## Next Phase Readiness

05-92 (SignPath) can enforce ProductName Sucrose and the four-part version; 05-93 can build a newer package with `SUCROSE_BUILD_VERSION`. This plan marks no requirement: `requirements-completed` is empty and SVC-04 is marked by 05-99.

## Self-Check: PASSED

Files exist (the icon, four build scripts, version.rs); commits `2907a4ca`, `baf6eb46` and `5afeeb18` are in HEAD.

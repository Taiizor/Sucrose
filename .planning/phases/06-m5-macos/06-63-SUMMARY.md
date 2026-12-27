---
phase: 06-m5-macos
plan: 63
subsystem: infra
tags: [macos, rust, xtask, mediaremote-adapter, now-playing, app-bundle, codesign, clang, licenses]

requires:
  - phase: 06-m5-macos
    provides: "06-52's and 06-54's d_media_test, d_media_stream, d_media_own, d_media_orphan and the clang lines that compiled on the four images; Sucrose.app and its signing order (06-37, 06-44, 06-61)"
provides:
  - "The engines.toml pin of mediaremote-adapter v0.9.1 (source, commit and SHA256) and the layout \"source\""
  - "cargo xtask fetch-engines --engine mediaremote-adapter: checks the archive on every OS, builds it on macOS and places media-remote/ beside the development programs"
  - "The reader inside Sucrose.app (Resources, Frameworks, Helpers), its BSD-3-Clause text among the licenses"
  - "The CI step \"Build the pinned media reader (macOS)\", docs/DECISIONS D-091 and the Round D rows of COVERAGE.md"
affects: [06-64, 06-66, 06-67, 06-69, 06-75]

actuals:
  tokens: 42900
  tasks: 2
  commits: 4

plan_head_before: 5cde2bd8b15f4d6d795cf88ed8a9aede92359424
plan_head_after: 39be2be311692c8baddb790e818945d6df58fc80
commits: 4

tech-stack:
  added: ["mediaremote-adapter v0.9.1 (BSD-3-Clause), compiled from its pinned source; no Rust package"]
  patterns:
    - "A pin of layout \"source\": verified on every machine, compiled on the one OS it is for, placed as one replaced folder"
    - "A build tool behind a trait, so that the whole run is tested with a fake tar, clang and codesign"

key-files:
  created:
    - xtask/src/media_adapter.rs
    - xtask/licenses/mediaremote-adapter-LICENSE.txt
  modified:
    - xtask/engines.toml
    - xtask/src/fetch_engines.rs
    - xtask/src/app_bundle.rs
    - xtask/src/engines_mac.rs
    - xtask/src/main.rs
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/COVERAGE.md

key-decisions:
  - "D-091: now playing on macOS is mediaremote-adapter alone, built by us from its pinned source; perl runs it in a process of its own"
  - "The build signs the framework and the test client ad hoc, as the probe and the project's own build did; app-bundle signs both again"
  - "The pin's commit must be 40 hex digits and end the address, so the kept file and the source's top folder follow from it"

requirements-completed: []

coverage:
  - id: D1
    description: "The adapter is pinned by commit, SHA256 and size; a row of another form is refused; a Mac of either processor picks it, a Windows host only with --os macos"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "xtask/src/fetch_engines.rs: the_media_reader_is_pinned_by_commit_and_hash, every_mac_gets_the_one_universal_reader"
        status: pass
    human_judgment: false
  - id: D2
    description: "The pinned archive is downloaded and its hash checked on a host that is not macOS, where the task then stops"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "cargo xtask fetch-engines --engine mediaremote-adapter --os macos --arch universal (Windows): sha256 ok, built on macOS only"
        status: pass
    human_judgment: false
  - id: D3
    description: "The build takes the 31 named files, compiles both parts for arm64, x86_64 and macOS 14.2, lays out the versioned framework and places the three parts; a failure keeps the earlier build"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "xtask/src/media_adapter.rs: the_clang_lines_name_every_source_and_both_architectures, a_missing_source_or_a_failed_compiler_keeps_the_earlier_build, the_framework_has_the_versioned_layout (fake tools; the whole run with its links on Linux)"
        status: pass
    human_judgment: true
    rationale: "tar, clang and codesign of macOS have not run this code; the first real build is push 4 of Round D (06-66)"
  - id: D4
    description: "Sucrose.app holds the script, the framework and the test client, the two Mach-O files before the programs in the signing order; app-bundle names the command when a part is missing"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "xtask/src/app_bundle.rs: the_bundle_holds_the_media_reader_and_its_license, the_media_reader_is_signed_before_the_app, the_bundle_is_signed_inside_out, the_bundle_holds_both_programs_the_dylibs_and_the_agent, the_bundle_holds_cef_with_one_helper_app"
        status: pass
    human_judgment: false
  - id: D5
    description: "The bundle with the reader is signed by codesign and verifies with --deep --strict"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "codesign runs on a Mac only: the step Build Sucrose.app at push 4 proves it"
  - id: D6
    description: "The license file is the LICENSE of the pinned commit, byte for byte"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "xtask/src/app_bundle.rs#the_bundle_holds_the_media_reader_and_its_license (SHA256 of the committed file)"
        status: pass
    human_judgment: false
  - id: D7
    description: "CI builds the reader on each macOS leg; a failed build does not skip the leg and leaves it red"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "a YAML load of rust.yml with the plan's step-order and condition checks"
        status: pass
    human_judgment: true
    rationale: "The workflow has not run with the new step"
  - id: D8
    description: "D-091, the bundle's three places in ARCHITECTURE.md and the Round D rows of COVERAGE.md, which passes GSD's check"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "gsd_run check api-coverage.verify-pre .planning/phases/06-m5-macos: passed true, 61 capabilities"
        status: pass
    human_judgment: false

duration: 16min
completed: 2026-12-27
status: complete
---

# Phase 6 Plan 63: The now playing reader, pinned, built and bundled Summary

**mediaremote-adapter v0.9.1 is pinned by commit and SHA256, compiled by xtask with Apple's clang into `media-remote/` on a Mac, and carried inside Sucrose.app with its BSD-3-Clause text. The compiler and codesign have not run it yet.**

## Performance

- **Duration:** about 16 min
- **Started:** 2026-12-27T03:27Z
- **Completed:** 2026-12-27T03:43Z
- **Tasks:** 2
- **Files:** 11 (2 new)

## Accomplishments

- The pin in `xtask/engines.toml` (layout `source`); the download and its hash check work on this Windows host, where the task stops.
- `xtask/src/media_adapter.rs`: the 31 named files out of the archive, two clang calls, the versioned framework, one replaced folder `media-remote/` in each build folder; an earlier build survives a failure.
- `app-bundle`: script in `Contents/Resources`, framework in `Contents/Frameworks`, test client in `Contents/Helpers`, license among the licenses; both Mach-O files in the signing order behind CEF's helper app.
- CI step "Build the pinned media reader (macOS)"; D-091; ARCHITECTURE.md; COVERAGE.md passes its check again (the two long rows of Round C shortened).

## Task Commits

1. **Task 1** (tracer, TDD): `c5758f1ec` (test), `79163f0c4` (feat)
2. **Task 2** (TDD): `351b3e186` (test), `39be2be31` (feat)

Both test commits failed on assertions before the code was written (5 of 5, then 5 tests), with stubs so that they compiled.

Tracer: the plan's verify of Task 1 passed on the tree that was committed as `79163f0c4`, before Task 2 began.

## What was run

- Windows: `cargo test -p xtask` after Task 1 (315 passed, 2 ignored); `cargo test -p xtask app_bundle` after Task 2 (21 passed); `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings`.
- Linux container (rustc 1.100.1): `cargo clippy --workspace --all-targets` and `cargo test -p xtask -- media_adapter app_bundle` (25 passed, the framework's links included).
- `cargo xtask fetch-engines --engine mediaremote-adapter --os macos --arch universal` (Windows): downloaded the pinned address, `sha256 ok`, stopped there.
- The extraction once more by hand with Windows' `tar.exe` (bsdtar 3.8.9, libarchive like macOS's) and the 31 member names of the code: exit 0, 31 files; the scratch folder was removed.
- Not run: the full workspace suite (the orchestrator's), the Apple-target clippy (xtask holds no macOS-only code), any clang or codesign for macOS, any Sucrose app.

## Names later plans rely on

- `xtask/src/media_adapter.rs`: `NAME` ("mediaremote-adapter"), `FOLDER` ("media-remote"), `SCRIPT` ("mediaremote-adapter.pl"), `FRAMEWORK` ("MediaRemoteAdapter.framework"), `TEST_CLIENT` ("MediaRemoteAdapterTestClient"), `missing_part`, `provide`, `Pinned`, `BuildTool`, `AppleTools`.
- `cargo xtask fetch-engines --engine mediaremote-adapter` places `target/<profile>/media-remote/{mediaremote-adapter.pl, MediaRemoteAdapter.framework, MediaRemoteAdapterTestClient}` (`release` only when that folder exists; no triple folders, as for the universal libmpv).
- In the bundle: `Contents/Resources/mediaremote-adapter.pl`, `Contents/Frameworks/MediaRemoteAdapter.framework`, `Contents/Helpers/MediaRemoteAdapterTestClient`, `Contents/Resources/licenses/mediaremote-adapter-LICENSE.txt`; `app_bundle::media_parts`.
- CI: step "Build the pinned media reader (macOS)", id `media-adapter`, part of "Engines that could not be fetched (macOS)".
- Decision number taken: **D-091**.

## Decisions Made

See `key-decisions` and docs/DECISIONS.md D-091.

## Deviations from Plan

**1. [Rule 2 - Missing critical step] The build signs what it made, ad hoc.** The plan names tar and clang; the probe's step that compiled and ran the reader, and the project's own CMake file, also sign the framework (and the probe the client) with `codesign --sign -`. The build does both, so that a development build is made the way that was tried. `79163f0c4`.

**2. Three framework links, not two.** The plan's test line says "the two links"; the probe's layout that `codesign` accepted has `Versions/Current`, `MediaRemoteAdapter` and `Resources`. `FRAMEWORK_LINKS` holds the three.

**3. One file outside files_modified.** `xtask/src/engines_mac.rs`: `plist`, `Value`, `remove_folder` and `replace_folder` are `pub(crate)` now, used for the framework's property list and the replaced folders; in `app_bundle.rs` `copy_tree_with_links` and `make_link` likewise.

**4. Small additions.** A row of the reader for another OS is refused; its commit must be 40 hex digits and end the address; an `--arch` no Mac has does not pick it; the license file's SHA256 is also a unit test; the Status line of ARCHITECTURE.md names the new part of `fetch-engines`.

**Total deviations:** 4, none changes what ships or what a later plan was told to find.

## Assumptions about macOS not checked

- `/usr/bin/xcrun clang` with these arguments: the probe ran the same compiler arguments with `clang` from its PATH (06-PROBE.md, `d_media_test`); through `xcrun` not run.
- `/usr/bin/tar -xzf ... -C <folder> <members>`: tried with bsdtar of Windows, not of macOS.
- `codesign` of the framework in `Contents/Frameworks` and of the program in `Contents/Helpers`, and `--verify --deep --strict` of the app with them: not run. That `Contents/Helpers` is a place for nested code is from memory of Apple's TN2206, not read again.
- A Mac without the command line tools: `xcrun` fails and may also show macOS's own install window; the error names `xcode-select --install`. Not seen.
- Whether perl loads the framework from `media-remote/` and from the bundle is 06-64's matter.

## Issues Encountered

None. `docs/FEATURES.md` is unchanged: nothing reads the reader yet (06-64 writes the row).

## Known Stubs

None. The reader is built and carried; its use is plan 06-64.

## User Setup Required

None. Building on a Mac needs Apple's command line tools, which a Rust toolchain there needs anyway.

## Next

Unproven until push 4 (06-66):

- "Build the pinned media reader (macOS)" on the three legs: the log says `mediaremote-adapter: built v0.9.1 for arm64 and x86_64` and `mediaremote-adapter: placed .../target/debug/media-remote`.
- "Build Sucrose.app (Round B)": the bundle with the reader verifies.
- The new row changes the key of every engine cache: the first run after this plan downloads libmpv, CEF and libVLC again on each leg, Windows too.

## Self-Check: PASSED

- Files: `xtask/src/media_adapter.rs` and `xtask/licenses/mediaremote-adapter-LICENSE.txt` found.
- Commits: `c5758f1ec`, `79163f0c4`, `351b3e186`, `39be2be31` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` gives no errors (8 deliverables, 5 automated, 3 for a person).

---
phase: 06-m5-macos
plan: 02
subsystem: infra
tags: [macos, libmpv, iina, dylibs, fetch-engines, xtask, sevenz, licensing, github-release]

requires:
  - phase: 06-01
    provides: D-070 (minimum macOS 14.2) and the macOS and Intel CI legs
provides:
  - An OS dimension in xtask/engines.toml and fetch-engines (`os`, `--os`, layout "dylibs")
  - Three pinned macOS libmpv archives, published as the release engines-libmpv-macos-20261113
  - cargo xtask mirror-libmpv-macos, the licence inventory of the 48 dylibs and the source offer
  - The render API headers (render.h, render_gl.h) in the Windows libmpv cache
  - D-071, the macOS engine sources
affects: [06-06, 06-08, Round C engines, Round E packaging]

actuals:
  tokens: 27648
  tasks: 3
  commits: 2

commits: 2
plan_head_before: bdfb6a41d24f8b768a48650342d46436891830dc
plan_head_after: 4c76170df5efd1f51ebbbd912706f760110792bb

tech-stack:
  added: []
  patterns:
    - "An engine with no verifiable upstream download is mirrored as a release of this repository and pinned by the SHA256 of our archive, with a per-file manifest inside"
    - "A pin names its OS; only the pins of the machine's own OS are placed next to the executables"

key-files:
  created:
    - xtask/src/mirror_libmpv.rs
    - xtask/licenses/libmpv-macos-licenses.md
    - xtask/licenses/libmpv-macos-source-offer.txt
  modified:
    - xtask/src/fetch_engines.rs
    - xtask/src/main.rs
    - xtask/engines.toml
    - docs/DECISIONS.md
    - docs/FEATURES.md

key-decisions:
  - "D-071: macOS libmpv is IINA's dylib set of 2026-11-13, unchanged, mirrored as a release of this repository and pinned per flavor"
  - "The macOS set ships under GPL-3.0-or-later: IINA's recipe builds FFmpeg with --enable-gpl --enable-version3"
  - "The recipe cited is iina/deps-buildscripts at f158f0b4, not the older homebrew-mpv-iina tap the plan named"
  - "A universal dylib set is placed in target/debug/mpv (and target/release/mpv when it exists), not in the apple triple folders"

patterns-established:
  - "layout = \"dylibs\": a flat 7z of dylibs with MANIFEST.sha256, checked file by file after the archive hash"

requirements-completed: []

coverage:
  - id: D1
    description: "A pin has an OS; fetch-engines picks the rows of the chosen OS, verifies a dylibs archive against its manifest and refuses unsafe names and links"
    requirement: MAC-02
    verification:
      - kind: unit
        ref: "cargo test -p xtask fetch_engines"
        status: pass
    human_judgment: false
  - id: D2
    description: "On a macOS host the verified dylibs are placed whole into <profile dir>/mpv/"
    requirement: MAC-02
    verification:
      - kind: unit
        ref: "xtask/src/fetch_engines.rs#the_macos_dylibs_are_placed_whole_in_an_mpv_folder_beside_the_executables"
        status: pass
    human_judgment: true
    rationale: "The macOS host was simulated on Windows through the function's parameters; no macOS machine has run it"
  - id: D3
    description: "The Windows libmpv rows also extract render.h and render_gl.h, and an older cache is extracted again"
    verification:
      - kind: unit
        ref: "xtask/src/fetch_engines.rs#the_windows_libmpv_rows_also_extract_the_render_headers"
        status: pass
      - kind: other
        ref: "cargo xtask fetch-engines --engine libmpv, then test -s on both headers"
        status: pass
    human_judgment: false
  - id: D4
    description: "cargo xtask mirror-libmpv-macos refuses another snapshot and builds the three archives with manifest, inventory and source offer"
    requirement: MAC-02
    verification:
      - kind: unit
        ref: "cargo test -p xtask mirror_libmpv"
        status: pass
      - kind: e2e
        ref: "cargo xtask mirror-libmpv-macos --out target/libmpv-macos-mirror"
        status: pass
    human_judgment: false
  - id: D5
    description: "Each of the three flavors downloads from its release URL and matches its pin"
    requirement: MAC-02
    verification:
      - kind: e2e
        ref: "06-02-PLAN.md Task 3 automated verify command (three downloads, sha256 ok)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The licence inventory of the 48 dylibs and the source offer"
    verification: []
    human_judgment: true
    rationale: "A reading of licence files, not a licence audit; two notes are marked [ASSUMED]. The maintainer approved the upload after seeing the summary"
  - id: D7
    description: "D-071 and the FEATURES libmpv note name the macOS pin; the mac cells stay ?"
    verification:
      - kind: other
        ref: "grep for 'libmpv from a mirrored IINA snapshot' in docs/DECISIONS.md and engines-libmpv-macos-20261113 in docs/FEATURES.md"
        status: pass
    human_judgment: false

duration: 29min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 02: macOS libmpv mirror and OS-aware engine pins Summary

**xtask/engines.toml now pins libmpv for macOS in three flavors from a mirrored IINA dylib snapshot published by this repository, and fetch-engines downloads each, checks all 48 dylibs against a manifest and places them on a Mac**

## Performance

- **Duration:** 29 min wall clock, including the wait at the Task 3 checkpoint
- **Started:** 2026-12-22T14:02:15Z
- **Completed:** 2026-12-22T14:31:37Z
- **Tasks:** 3 of 3
- **Files modified:** 8

## Accomplishments

- `fetch-engines` knows the OS of a pin. A macOS host never picks a Windows row, and a row of another OS is downloaded and checked but not placed.
- The `dylibs` layout: archive hash before opening, plain names only, every dylib against `MANIFEST.sha256`, nothing kept on a mismatch.
- The IINA snapshot of 2026-11-13 (mpv v0.42.0, 48 dylibs per flavor) is mirrored, pinned and downloadable.
- The Windows libmpv cache carries the render API headers that 06-06 binds.

## Archives and pins

As printed by the builder; they equal the rows of `xtask/engines.toml`.

```
universal sha256 231be4c5853695e609857eda072508bc7f15381a3f56bdc301639561e2379961 size 37250296
aarch64 sha256 1a2c8adf58dc4c0ec0cf13fceccc5c5c5e1395ad9417ffc98c36d5c0af32d7c7 size 18261007
x86_64 sha256 add316fb0d002eab71a57b4a28ed94f003ea8f14aafaf5d74c0981a61ea87947 size 21244017
```

**Snapshot check** (the downloaded files, before pinning): 48 files per flavor; all 144 sizes match the server and all are dated 2026-11-13; the universal total (127,817,744 B), the universal `libmpv.2.dylib` size and SHA256 and both slice sizes match 06-RESEARCH. The single-architecture `libmpv.2.dylib` files are 4,416,592 B (arm64) and 4,555,536 B (x86_64), which 06-RESEARCH does not record; all 96 single-architecture files have the LC_UUID of their universal slice.

**Licences:** `grep -c '\[ASSUMED\]' xtask/licenses/libmpv-macos-licenses.md` = 2. Both are general notes: third-party code compiled inside a dylib was not audited beyond what libjxl bundles, and the binaries are taken to come from recipe commit f158f0b4 (IINA publishes no tag; the version strings of 12 of the projects match it). The 48 per-library licences were read from upstream licence files or source headers.

## Release

The maintainer approved the upload on 2026-12-22. The orchestrator created it:
<https://github.com/Taiizor/Sucrose/releases/tag/engines-libmpv-macos-20261113> (prerelease, not latest, not a draft, tag at 75feaee608074c99e422d84e695b627c8bdedf6c, published 2026-12-22T14:27:53Z).

| | First five releases | Latest |
|---|---|---|
| Before | v26.11.22.0, v26.10.5.0, v26.8.31.0, v26.7.21.0, v26.7.5.0 | v26.11.22.0 |
| After | v26.11.22.0, v26.10.5.0, v26.8.31.0, v26.7.21.0, v26.7.5.0 | v26.11.22.0 |

The orchestrator reports the mirror as entry 147 of 147 and no workflow run started. I read the release, its tag commit and the "after" lists again with `gh` and they agree.

Download proof (`target/vlog/06-02-url-<arch>.log`): each flavor was downloaded from its release URL after its cache was deleted, reported `sha256 ok` and extracted 48 dylibs that match the manifest.

## Task Commits

1. **Task 1: a macOS pin from engines.toml to the dev folder** - `e25f2745` (feat)
2. **Task 2: mirror, pins, inventory, source offer, D-071** - `4c76170d` (feat)
3. **Task 3: upload and download proof** - no commit (no file changed; the record is `target/vlog/06-02-release.txt`)

## Files Created/Modified

- `xtask/src/fetch_engines.rs` - OS dimension, `--os`, dylibs layout, render headers, tests
- `xtask/src/mirror_libmpv.rs` - the mirror builder
- `xtask/src/main.rs` - the `mirror-libmpv-macos` subcommand and usage
- `xtask/engines.toml` - three macOS libmpv rows and their header comment
- `xtask/licenses/libmpv-macos-licenses.md` - licence inventory
- `xtask/licenses/libmpv-macos-source-offer.txt` - source offer
- `docs/DECISIONS.md` - D-071 (the number taken)
- `docs/FEATURES.md` - the libmpv row of the architectures table

## What was run

On the Windows host: `cargo test -p xtask` (277 passed, 0 failed, 2 ignored), the three task verify commands, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask fetch-engines --engine all` (libmpv, CEF and VLC stay in place). Cargo.lock has 976 packages. The orchestrator reports its workspace gate on 4c76170d: build, clippy and fmt clean, 4514 tests passed, 0 failed, 144 ignored.

Not run: anything on macOS or Linux, including clippy and the tests of `xtask` there.

## Decisions Made

D-071 records the sources of the macOS engines; the other decisions are in the frontmatter's `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The source offer cites the recipe IINA builds with today**
- **Found during:** Task 2
- **Issue:** the plan names the `iina/homebrew-mpv-iina` tap; IINA's README now names `iina/deps-buildscripts`, so a source offer pointing at the tap would point at the wrong recipe
- **Fix:** the source offer, inventory, release notes and D-071 cite `iina/deps-buildscripts` at f158f0b43daee2f90e825373b9cef12a0c84b9dd
- **Files modified:** the two files in xtask/licenses, xtask/src/mirror_libmpv.rs, docs/DECISIONS.md
- **Committed in:** 4c76170d

**2. [Rule 1 - Bug] An existing extraction test needed the two new headers**
- **Found during:** Task 1
- **Issue:** `extraction_writes_only_the_two_named_entries_to_fixed_paths` failed once the Windows rows extract four files
- **Fix:** the headers were added to its fixture and it is now `extraction_writes_only_the_named_entries_to_fixed_paths`
- **Files modified:** xtask/src/fetch_engines.rs
- **Committed in:** e25f2745

**Total deviations:** 2 auto-fixed (both Rule 1). **Impact:** no change of scope.

**Smaller choices**
- Dylib names are limited to `[A-Za-z0-9._+-]`, stricter than the plan asked; two names that differ only in case are refused.
- The archives were built twice: the version-string check changed the wording of the inventory and source offer, so they were rebuilt before pinning. The pins are of the published files.

## Names later plans rely on

No plan name was renamed. New or changed:

- `fetch_libmpv_dylibs(pin, from, target_dir, host)`, `host` being the new `Host { os, arch }`
- `destinations(target_dir, os, arch, host)`, `select(pins, options, host)`
- `triple(os, arch) -> Option<&str>`, now private
- `is_plain_dylib_name`, `parse_dylib_manifest`, `file_sha256` (crate-visible)
- `cargo xtask mirror-libmpv-macos --out <dir>`; `cargo xtask fetch-engines --os windows|macos`
- Dev folder `target/<profile>/mpv/`; cache `target/engines/mpv-macos/<arch>/dist/`
- On a Mac, `fetch-engines --engine cef` or `libvlc` fails with "no macos pin" until Round C adds those rows

## Issues Encountered

- libssh's own git site answers scripts with a bot check, so its licence was read from the project's GitLab mirror.

## Next Phase Readiness

- 06-06 has the headers for the render API bindings and the dylibs for its loader (`cargo xtask fetch-engines --engine libmpv` on the macOS runners).
- The change of `xtask/engines.toml` changes the CEF cache key, so the Windows CI legs download CEF once on the next push.
- MAC-02 stays partial (Round A); it completes in Round C.

## User Setup Required

None - no external service configuration required.

## Threat Flags

None. The new downloads and the release are the surfaces of the plan's threat model (T-06-04 to T-06-07).

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

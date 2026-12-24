---
phase: 06-m5-macos
plan: 33
subsystem: infra
tags: [macos, cef, libvlc, fetch-engines, dmg, hdiutil, mach-o, engine-pins]

requires:
  - phase: 06-m5-macos
    provides: "06-31: c_cef_layout: copy and the dmg layout the probe read (06-PROBE.md); 06-32: the Mach-O header reader"
provides:
  - "xtask/engines.toml: CEF 156.0.31 for macOS arm64 and x86_64, libVLC 3.0.24 dmgs universal, arm64 and intel64"
  - "fetch-engines extracts the macOS CEF dist (cef_macos_<arch>) and, on a Mac, places target/<profile>/cef/Sucrose CEF.app and target/<profile>/vlc/"
  - "sucrose_engine::mach_o::exported_symbols and MachOError"
  - "No libVLC offered on macOS before its player; binding libvlc_media_player_set_nsobject"
affects: [06-34, 06-35, 06-36, 06-37, 06-44, 06-46, 06-51]

actuals:
  tokens: 34800
  tasks: 3
  commits: 5
plan_head_before: 07d6e813b7780708f804cac0430979357597df59
plan_head_after: 0814691d4473f8acd51ffc38d86e56eee2b44f49
commits: 5

tech-stack:
  added: []
  patterns:
    - "OS commands of a task (hdiutil) sit behind a small trait, so the whole flow, a 'mounted' image included, is tested on every OS"
    - "A mounted image and its mount folder each have a drop guard, declared in the order that detaches first"

key-files:
  created:
    - xtask/src/engines_mac.rs
    - xtask/licenses/libvlc-macos-source-offer.txt
  modified:
    - xtask/engines.toml
    - xtask/src/fetch_engines.rs
    - xtask/src/main.rs
    - xtask/src/app_bundle.rs
    - xtask/src/bindgen_vlc.rs
    - xtask/Cargo.toml
    - Cargo.lock
    - crates/sucrose-engine/src/mach_o.rs
    - crates/sucrose-engine-vlc/src/loader.rs
    - crates/sucrose-engine-vlc/src/sys.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md

key-decisions:
  - "D-082: CEF and libVLC on macOS are the makers' own builds pinned by SHA256, a dmg is opened on a Mac only, one helper app 'Sucrose Helper' whose program is a copy of sucrose"
  - "The side bundle's marker is inside it (Contents/.verified), so it moves into place with the bundle"

requirements-completed: []

coverage:
  - id: D1
    description: "CEF for both Mac architectures is pinned, downloaded, verified and extracted with its framework tree and executable bits"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/fetch_engines.rs#a_macos_cef_dist_keeps_its_framework_tree_and_its_executable_files"
        status: pass
      - kind: integration
        ref: "cargo xtask fetch-engines --os macos --engine cef --arch aarch64 (real download, sha256 ok, extracted on Windows)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The three libVLC dmgs are pinned, downloaded and hash-checked, and not opened off macOS"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/fetch_engines.rs#a_dmg_is_verified_and_not_opened_off_macos"
        status: pass
      - kind: integration
        ref: "cargo xtask fetch-engines --os macos --engine libvlc --arch all"
        status: pass
    human_judgment: false
  - id: D3
    description: "A libVLC core is refused unless every slice exports the five libvlccore functions"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine/src/mach_o.rs#exported_symbols_of_a_slice_are_read_and_a_cut_table_is_an_error"
        status: pass
      - kind: unit
        ref: "xtask/src/fetch_engines.rs#a_macos_core_without_a_player_function_is_refused_with_its_name"
        status: pass
      - kind: manual_procedural
        ref: "temporary test (not committed) over the arm64 and universal dmgs unpacked with 7-Zip in the Linux container"
        status: pass
    human_judgment: false
  - id: D4
    description: "On a Mac the side bundle and the vlc folder are placed beside the programs, and the image is detached"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/engines_mac.rs (five tests over synthetic trees and a fake image tool)"
        status: pass
    human_judgment: true
    rationale: "hdiutil and a mounted image exist on a Mac only; nothing was placed on one yet (push 2, 06-34)"
  - id: D5
    description: "libVLC is not offered on macOS before its player, and the player's binding is generated"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/loader.rs#on_macos_no_folder_is_searched_while_there_is_no_player"
        status: pass
      - kind: integration
        ref: "crates/sucrose-engine-vlc/tests/load.rs#loads_the_fetched_libvlc_by_absolute_path_and_reports_a_3_x_version"
        status: pass
    human_judgment: true
    rationale: "The loader's own cfg!(target_os = \"macos\") answer runs only on a macOS runner"
  - id: D6
    description: "Files written by xtask carry no quarantine attribute; a user's download is Round E's dmg (backstop truth)"
    verification: []
    human_judgment: true
    rationale: "Only a Mac can show the attributes of the placed files; the user's download does not exist before Round E"

duration: 40min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 33: CEF and libVLC for macOS Summary

**CEF 156.0.31 and VideoLAN's libVLC 3.0.24 dmgs are pinned for macOS by SHA256; `fetch-engines` extracts them and, on a Mac, lays them out beside the development programs, while the libVLC loader offers nothing on macOS until its player exists.**

## Performance

- **Duration:** 40 min
- **Started:** 2026-12-24T21:56:50Z
- **Completed:** 2026-12-24T22:36:45Z
- **Tasks:** 3
- **Files modified:** 15

## Accomplishments

- Five new rows in `xtask/engines.toml`. The downloaded files match the plan and the makers' published values: both CEF archives (size, SHA256, and the SHA1 of CEF's index.json) and the three dmgs (SHA256 of VideoLAN's .sha256 files; sizes of the servers). No release, tag or mirror was made.
- `xtask/src/engines_mac.rs`: the side bundle `cef/Sucrose CEF.app` with the framework and one helper app, and the dmg reader (`hdiutil` by absolute path, detach on success, error and panic).
- `sucrose_engine::mach_o::exported_symbols` reads the symbol table of a slice; a core that lacks a function is refused with its name, the pin and the slice.
- On macOS the libVLC loader searches no folder and says why. Windows and Linux search as before.
- `sys.rs` generated again (in the rust container, on a copy of the workspace): 12 lines added, all for `libvlc_media_player_set_nsobject`, none removed.
- Decision number taken in `docs/DECISIONS.md`: **D-082** (amends D-071).

## Task Commits

1. **Task 1 (tracer): CEF from the pin to the side bundle** - `96ed2639` (feat)
2. **Task 2: libVLC out of the dmg, export check, licence offer, docs** - `0a4444ff` (feat)
3. **Task 3: no libVLC on macOS yet, the binding** - `9e84c0ff` (test), `43a09f65` (feat)

Fix after the tasks: `0814691d` (fix).

The tracer gate ran the Task 1 check again after its commit (exit 0) before Task 2.

## TDD (Task 3)

RED: `on_macos_no_folder_is_searched_while_there_is_no_player` against a stub `files_for` that searched the same folders for every OS. libtest's JUnit output of the built test binary, as in 06-32; `check tdd-red-evidence` answered `RED_EVIDENCE_OK` (11 tests, 1 failed). Semantic assessment: the target ran and failed on its first planned assertion (the list of files had to be empty); no load or compile fault. GREEN: `43a09f65`. No refactor commit. The record is in the ignored folder `.gsd/tdd-evidence/06-33/`.

## What was run and what was only read

Run here:
- the three `<automated>` commands of the plan (exit 0 each). The second one failed once: its grep asks for the words "06-CONTEXT D-54" in DECISIONS and my first entry wrote the ids in another order; reworded.
- `cargo xtask fetch-engines --engine all`, then `cargo build -p sucrose`: `libcef.dll`, `libmpv-2.dll`, `vlc/libvlc.dll` and `locales/` are beside the Windows executables, and no side bundle is made on Windows.
- `cargo test -p xtask` (298 passed, 2 ignored), `cargo test -p sucrose --bin sucrose engines::` (34 passed), the ignored export test of the Windows libvlccore files, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` on Windows.
- in the Linux container (rustc 1.100.1): clippy of the whole workspace natively, of `sucrose-engine` and `sucrose-engine-vlc` for both Apple targets, `cargo test -p xtask` (the Unix mode bits and links included) and `cargo test -p sucrose-engine`.
- the new dmg and side-bundle tests 60 times over (no failure).
- the real arm64 and universal dmgs, unpacked with 7-Zip in the container, through `extract_libvlc` and the export check: 335 and 341 plugins, 14 headers, both libraries resolved to files, all five functions in every slice, `libvlc_media_player_set_nsobject` exported by the arm64 code of `libvlc.dylib`.

Only read, or not run at all:
- nothing ran on a Mac. `hdiutil` was never called, no image was mounted and no side bundle was placed from a real dist.
- the x86_64 CEF archive was downloaded and hashed but not extracted (06-34), and the x86_64 dmg was verified but not unpacked.
- `xtask` was not linted for an Apple target (`ring` needs an Apple C toolchain); it has no macOS-gated code, only `cfg(unix)`.
- no Sucrose app was started.

## Disk

The macOS downloads and the extracted arm64 CEF dist (about 815 MB) were removed after the checks, so nothing new stays under `target/engines/`. The next `fetch-engines --os macos` downloads them again (264 MiB of CEF for both architectures, 210 MiB of dmgs). The Windows caches are as they were.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A panic during the copy left the mount folder behind**
- **Found during:** the check for leftovers after Task 3
- **Issue:** `open_dmg` removed the folder after the copy returned. The panic case of its own test left one empty folder in the temporary folder per run.
- **Fix:** the folder has its own drop guard, dropped after the one that detaches; the test now asserts the folder of the panic case too. The 63 empty folders my own runs had made were removed.
- **Files modified:** xtask/src/engines_mac.rs
- **Verification:** `cargo test -p xtask`, no `sucrose-dmg-*` folder left
- **Committed in:** `0814691d`

### Differences from the plan's text

- `place_side_bundle` takes the pin's SHA256 as a third argument (the marker names it).
- `open_dmg` takes the command runner as its second argument (`ImageTool`); attaching is tried three times, 5 s apart, because the probe saw "Resource busy".
- The headers of the dmg go to `<cache>/include/vlc/`, beside `dist/`, so the dist is placed whole.
- `xtask/src/app_bundle.rs` (not in the plan's file list): `MINIMUM_SYSTEM` became `pub(crate)`, so there is one value.
- `cef-dist-v1` in `rust.yml` was not bumped although `extract_cef` changed: the Windows tree is the same, and the key hashes `engines.toml`, which changed.

**Total deviations:** 1 auto-fixed (1 bug).
**Impact on plan:** none on its scope.

## Issues Encountered

None beyond the reworded DECISIONS line above.

## Names later plans rely on

No name was renamed.
- `engines_mac`: `SIDE_BUNDLE`, `FRAMEWORK`, `HELPER_APP`, `HELPER_NAME`, `side_plist()`, `helper_plist(identifier, version, build)`, `place_side_bundle(dist, profile_dir, sha256) -> SideBundle`, `Helper`, `ImageTool`, `Hdiutil`, `open_dmg(archive, tool, copy)`, `extract_libvlc(mount, cache)`.
- Helper path: `cef/Sucrose CEF.app/Contents/Frameworks/Sucrose Helper.app/Contents/MacOS/Sucrose Helper`. Development identifiers: `dev.sucrose.cef` and `dev.sucrose.cef.helper`.
- Folders: `target/engines/cef/156.0.31/cef_macos_<aarch64|x86_64>/`, `target/engines/vlc-macos/<arch>/{dist,include}/`, `target/<profile>/vlc/`.
- `sucrose_engine::mach_o::{exported_symbols, MachOError}`; `app_bundle::MINIMUM_SYSTEM` is `pub(crate)`; in `fetch_engines`, `copy_tree`, `same_file` and `copy_with_time` are `pub(crate)`.
- In the libVLC loader: the private `files_for(macos, exe_dir, path_var)` (06-44 replaces its macOS answer) and `first_complete`.
- Tests: the twelve the plan names, and `only_the_named_files_of_the_image_are_taken`, `a_file_outside_the_image_is_never_taken`.

## Next

Not proven yet, and what will prove it (the runner lines of push 2, with the macOS steps 06-34 adds):
- `hdiutil` attach and detach, the links inside the mounted image and the copy: "took libvlc, libvlccore and N plugins out of the image", then "the arm64 (or x86_64) code of ... exports the 5 libvlccore functions".
- The side bundle from the real dist: "CEF bundle in ... (framework copied; ...)", and 06-34's `test -x` on the helper after "Build the tests".
- The loader's macOS answer and the new tests on macOS: the test step of the three macOS legs.
- Whether CEF loads the framework of the side bundle as its maker ships it (flat) and starts the unsigned helper app. The probe laid the framework out versioned (`Versions/A`) and signed both; 06-36 is the first to load these files, and 06-37 signs Sucrose.app.
- For 06-44: `LoadError::hint` for "not found" still speaks of `sucrose.exe` and a PATH folder (the plan changed nothing else of the loader). No report shows it on macOS today, because no renderer loads libVLC there.

## Known Stubs

None. The loader's empty search on macOS is the planned behavior until 06-44.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

The created files and the five commits were found (checked after writing).

---
phase: 06-m5-macos
plan: 06
subsystem: infra
tags: [macos, libmpv, render-api, bindgen, rpath, dylibs, loader, cargo-build-script]

requires:
  - phase: 06-02
    provides: "the macOS libmpv dylib pins, target/<profile>/mpv/, render.h and render_gl.h in the Windows libmpv cache"
provides:
  - "sys.rs with the libmpv render API (six mpv_render_context functions, their types, the OpenGL and software API names)"
  - "A macOS loader search (<exe>/mpv, <exe>/../Frameworks/mpv), a wrong-slice error and macOS hints"
  - "macOS run paths on the sucrose binary and on the engine crate's integration tests"
  - "vo=libmpv on macOS"
affects: [06-07, 06-08, Round C engines, Round E packaging]

actuals:
  tokens: 9716
  tasks: 2
  commits: 2

commits: 2
plan_head_before: e406c8076be65fda46208b2a1bae4ae3a3ee68c7
plan_head_after: e39a9c2ad53f3181d72e77db470615204bfb7301

tech-stack:
  added: []
  patterns:
    - "A test binary's run path counts from <profile>/build/<package>/<hash>/out/, the layout Cargo 1.100.1 uses on Windows and macOS"
    - "A pure helper used only on macOS is cfg(any(target_os = \"macos\", test)), so its unit test runs on the Windows host"

key-files:
  created:
    - crates/sucrose-engine-mpv/build.rs
  modified:
    - xtask/src/bindgen_mpv.rs
    - crates/sucrose-engine-mpv/src/sys.rs
    - crates/sucrose-engine-mpv/src/loader.rs
    - crates/sucrose-engine-mpv/src/config.rs
    - apps/sucrose/build.rs
    - crates/sucrose-engine-mpv/src/lib.rs
    - xtask/src/main.rs
    - docs/ARCHITECTURE.md

key-decisions:
  - "The engine crate's test binaries get two run paths: @executable_path/../../../../mpv for Cargo's build/<package>/<hash>/out layout and the plan's @executable_path/../mpv for the deps layout"
  - "sys.rs was regenerated in the rust container, as in 02-01, because libclang is not installed on the maintainer's machine; no LLVM was installed"

patterns-established:
  - "macOS engine libraries are searched only in the development folder next to the executable and in the bundle's Frameworks folder, never on PATH"

requirements-completed: []

coverage:
  - id: D1
    description: "sys.rs binds the render API and the pinned Windows libmpv-2.dll resolves every symbol of sys::Mpv"
    requirement: MAC-02
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-mpv/tests/load.rs#loads_the_fetched_libmpv_by_absolute_path"
        status: pass
      - kind: other
        ref: "git diff -U0 e22da117 -- crates/sucrose-engine-mpv/src/sys.rs: 121 added lines, only the provenance comment removed"
        status: pass
    human_judgment: false
  - id: D2
    description: "The macOS search is the mpv folder and the bundle's Frameworks/mpv, and dyld's incompatible-architecture message is recognized"
    requirement: MAC-02
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mpv/src/loader.rs#the_macos_search_is_the_mpv_folder_and_the_bundle_frameworks_never_path"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-mpv/src/loader.rs#an_incompatible_architecture_message_is_a_wrong_architecture"
        status: pass
    human_judgment: true
    rationale: "Both tests ran on Windows; the macOS-only branches (folders, the open() mapping, the hints) are type-checked and linted for both Apple targets but have not run"
  - id: D3
    description: "The sucrose executable and the engine crate's integration tests carry the macOS run paths"
    requirement: MAC-02
    verification:
      - kind: other
        ref: "build script output with CARGO_CFG_TARGET_OS=macos and linux (target/vlog), and the Mach-O load commands of the 48 dylibs"
        status: pass
    human_judgment: true
    rationale: "No macOS binary was linked or loaded; the run paths show their effect only on a macOS runner (06-07, 06-08)"
  - id: D4
    description: "mpv's video output is vo=libmpv on macOS and vo=gpu elsewhere"
    requirement: MAC-02
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mpv/src/config.rs#the_video_output_is_the_render_api_on_macos_and_gpu_elsewhere"
        status: pass
    human_judgment: false

duration: 16min
completed: 2026-12-22
status: complete
---

# Phase 6 Plan 06: libmpv render API and macOS loading Summary

**sys.rs now binds libmpv's render API, the loader finds and blames libmpv correctly on macOS, the binaries carry the run paths the IINA dylibs need, and mpv is told to draw through vo=libmpv there**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-22T16:15:55Z
- **Completed:** 2026-12-22T16:32:00Z
- **Tasks:** 2 of 2
- **Files modified:** 9

## Accomplishments

- `bindgen-mpv` reads `client.h`, `render.h` and `render_gl.h`. The real Windows `libmpv-2.dll` loads with the new `sys::Mpv`, which requires every symbol.
- On macOS the loader looks only in `<exe>/mpv` and `<exe>/../Frameworks/mpv`, reports a dylib without a slice as `WrongArchitecture` and has its own hints. The Windows texts are unchanged.
- The run paths are on `sucrose` and on the engine crate's integration tests. No vendor file is edited.

## Task Commits

1. **Task 1: render API symbols resolve from the real libmpv** (tracer) - `a6c4da1c` (feat)
2. **Task 2: libmpv is found, loaded and blamed on macOS** - `e39a9c2a` (feat)

Tracer gate: interactive run, `end-of-phase`, automated verify only. The verify command of Task 1 (without the generation step) was run again after the commit and passed, so execution went on without a checkpoint.

## Files Created/Modified

- `xtask/src/bindgen_mpv.rs` - three headers, render API allowlists
- `crates/sucrose-engine-mpv/src/sys.rs` - regenerated: 121 added lines, only the provenance comment replaced
- `crates/sucrose-engine-mpv/src/loader.rs` - macOS search, `is_wrong_architecture`, hints, tests
- `crates/sucrose-engine-mpv/src/config.rs` - `vo=libmpv` on macOS and its test
- `crates/sucrose-engine-mpv/build.rs` - new: the integration tests' run paths on macOS
- `apps/sucrose/build.rs` - the executable's run paths on macOS
- `crates/sucrose-engine-mpv/src/lib.rs`, `xtask/src/main.rs` - the doc line and help line that named only `client.h`
- `docs/ARCHITECTURE.md` - where libmpv is loaded from on macOS

## What was run

On the Windows host:

- `cargo test -p sucrose-engine-mpv`: the lib tests 46 passed, the properties tests 67 passed, 0 failed.
- `cargo test -p sucrose-engine-mpv -- --ignored` (headless, `vo=null`): load 1, options 15, deny_list 1 passed, 0 failed.
- `cargo test -p sucrose --no-fail-fast` (includes `portal.rs`: 60 passed, 45 ignored): 1323 passed, 0 failed, 83 ignored.
- `cargo build -p sucrose`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.

In the Linux container (`rustc 1.100.1`): `cargo clippy -p sucrose-engine-mpv --all-targets --locked -- -D warnings` for Linux, `aarch64-apple-darwin` and `x86_64-apple-darwin`, after each task: clean.

Without a Mac:

- A script over the Mach-O load commands of the three dylib sets: `libmpv.2.dylib` exports all six render functions in every slice; each slice has 48 `@rpath/<name>` ids, 141 `@rpath` dependencies that all name a file of the same folder, no `LC_RPATH` and no other non-system dependency.
- The two build scripts print the run paths for a macOS target and none for Linux (the engine one also none for Windows).

Cargo.lock has 976 packages.

Not run: anything on macOS. `apps/sucrose/build.rs` was not exercised by a macOS link, and no dylib was loaded.

## Decisions Made

No new entry in `docs/DECISIONS.md`. The two decisions of this plan are in the frontmatter's `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] bindgen ran in the rust container, not on the host**
- **Found during:** Task 1
- **Issue:** `cargo run -p xtask --features bindgen -- bindgen-mpv`, the first step of the task's verify command, exits 101 on this machine: libclang is not found. The plan's precondition asks for libclang "as when sys.rs was generated in 02-01", and 02-01 generated it in the rust Docker image because the machine has none.
- **Fix:** the same command ran in `rust:latest` with `libclang-dev clang`, on a container copy of the workspace (the checkout stayed read-only) with `--header` pointing at the pinned `client.h`. The output was copied to `sys.rs` and formatted with `cargo fmt --all`; nothing was edited by hand. The rest of the verify command ran unchanged. Nothing was installed on the host.
- **Files modified:** crates/sucrose-engine-mpv/src/sys.rs
- **Verification:** the diff against e22da117 adds 121 lines and removes only the provenance comment
- **Committed in:** a6c4da1c

**2. [Rule 1 - Bug] The planned test run path does not reach the dylibs**
- **Found during:** Task 2
- **Issue:** the plan places test binaries in `target/<profile>/deps`. Cargo 1.100.1 puts them in `target/<profile>/build/<package>/<hash>/out/`, on Windows here and in the macOS arm64 job log of run 51064149652, so `@executable_path/../mpv` resolves to nothing.
- **Fix:** `@executable_path/../../../../mpv` was added; the planned path stays for the older layout.
- **Files modified:** crates/sucrose-engine-mpv/build.rs
- **Committed in:** e39a9c2a

**3. [Rule 1 - Bug] The loader's PATH-search tests would have failed on the macOS legs**
- **Found during:** Task 2
- **Issue:** five existing tests expect the exe folder and `PATH` entries, which the macOS search no longer has; CI runs them on macOS.
- **Fix:** those five and their helper are `cfg(not(target_os = "macos"))`. The new macOS test asserts the macOS search, also against a library on `PATH`.
- **Files modified:** crates/sucrose-engine-mpv/src/loader.rs
- **Committed in:** e39a9c2a

**4. [Rule 1 - Bug] The "loaded from a PATH folder" warning would have fired on every macOS load**
- **Found during:** Task 2
- **Issue:** `load_default` warned whenever the library's folder was not the executable's folder; on macOS it never is.
- **Fix:** the check is now `warn_if_from_path`, compiled off macOS only, and the "cannot tell where the executable lives" warning has a macOS text.
- **Files modified:** crates/sucrose-engine-mpv/src/loader.rs
- **Committed in:** e39a9c2a

---

**Total deviations:** 4 auto-fixed (1 blocking, 3 bugs). **Impact:** no change of scope. Three files outside `files_modified` got one-line or one-sentence doc corrections.

## Names later plans rely on

No plan name was renamed.

- `loader::macos_folders(exe_dir)` and `loader::is_wrong_architecture(message)`: private to the loader, `cfg(any(target_os = "macos", test))`. `loader::LIBRARY_NAMES`, `loader::load`, `load_default` and `locate` keep their names.
- `sys` items for the player: `MPV_RENDER_API_TYPE_OPENGL` and `_SW` (NUL-terminated byte arrays), `mpv_render_param_type_MPV_RENDER_PARAM_*`, `mpv_render_update_flag_MPV_RENDER_UPDATE_FRAME`, `mpv_render_update_fn`, `mpv_render_param`, `mpv_opengl_init_params`, `mpv_opengl_fbo`, and the six `mpv_render_context_*` methods of `sys::Mpv`.
- **06-07, `tests/macos_render.rs`:** `load_default()` does not work from a test binary (there is no `mpv/` next to it). Load `<target>/debug/mpv/libmpv.2.dylib` by absolute path with `loader::load`; its dependencies resolve through the test's run path to `<target>/<profile>/mpv/`, so that folder must be the placed one. It must stay an integration test (`rustc-link-arg-tests` does not reach the lib's unit tests; a `harness = false` `[[test]]` is one).
- **06-08, the service and renderer:** `target/debug/sucrose` finds `target/debug/mpv/` through `@executable_path/mpv`. `apps/sucrose`'s own test binaries get no run path; the tracer must spawn the binary (`CARGO_BIN_EXE_sucrose` is the copy directly in the profile folder on Windows; not checked on macOS).
- With `--target <triple>` a test binary's run path leads to `target/<triple>/<profile>/mpv`, where `fetch-engines` places nothing. The CI legs build without `--target`.

## Issues Encountered

- The first container generation came out formatted at rustfmt's default width, because the workspace's rustfmt settings were not in the container copy. `cargo fmt --all` on the host restored the repository's layout.

## Next Phase Readiness

- 06-07 can build the macOS player on the bound render API.
- Unproven until a macOS runner: the loader's macOS search and error mapping, and that the run paths resolve the dylibs (06-07's engine test, 06-08's tracer).
- MAC-02 stays partial (Round A); it completes in Round C. The service's availability answer for a wrong architecture is Round C's.

## User Setup Required

None - no external service configuration required.

## Known Stubs

None.

## Threat Flags

None. The search folders and run paths are those of T-06-18; the test-only run paths stay inside the Cargo target folder.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-22*

## Self-Check: PASSED

The created file exists and the task commits a6c4da1c and e39a9c2a are ancestors of HEAD.

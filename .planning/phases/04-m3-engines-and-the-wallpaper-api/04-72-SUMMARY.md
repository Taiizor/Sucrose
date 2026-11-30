---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 72
subsystem: engines-libvlc
tags: [round-e, libvlc, tracer, fetch-engines, bindgen, loader, detection, eng-04]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "The Engine seam (04-01..04-71): Engine, EngineClock, Availability, the libmpv loader and the fetch-engines manifest this plan copies the shape of"
provides:
  - "libVLC 3.0.24 pinned for i686, x86_64 and aarch64 in xtask/engines.toml (url, size, sha256, layout = vlc); fetch-engines --engine libvlc verifies, extracts through safe_parts into a staging folder and places a vlc folder next to the dev executables"
  - "cargo xtask bindgen-vlc and the committed dynamic-loading bindings crates/sucrose-engine-vlc/src/sys.rs (no mute call bound, D-045)"
  - "Crate sucrose-engine-vlc: loader (vlc folder, exe folder, absolute PATH entries; 3.x only) and VlcEngine (start, Light pause, volume, clock) with flag-only event callbacks"
  - "Service detection of libVLC from files only (library, core library, plugins), the Portal offers libVLC for Gif and Video; the renderer starts EngineId::Vlc"
  - "Tracer proof: a Video theme set to VlcPlayerLive plays on libVLC on DISPLAY1"
affects: [04-73, 04-74, 04-75, 04-81]
plan_head_before: 32e85aeb250458f3db17fe097ded50b9ecd14b6a
plan_head_after: 50bbe3fc6aa836d23456b4836e5326a4e6698726
actuals:
  tokens: 36900
  tasks: 2
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A third manifest layout (vlc) next to the libmpv file pair and the CEF tree: extract a fixed allow-list of entries into a staging folder, rename when complete, copy into a vlc folder beside each dev executable folder, skip when the placed folder carries this pin's marker"
    - "libVLC callbacks only set atomics and wake a channel; every libVLC call stays on the renderer's own threads"
key-files:
  created:
    - crates/sucrose-engine-vlc/Cargo.toml
    - crates/sucrose-engine-vlc/src/lib.rs
    - crates/sucrose-engine-vlc/src/loader.rs
    - crates/sucrose-engine-vlc/src/engine.rs
    - crates/sucrose-engine-vlc/src/sys.rs
    - crates/sucrose-engine-vlc/tests/load.rs
    - xtask/src/bindgen_vlc.rs
  modified:
    - xtask/engines.toml
    - xtask/src/fetch_engines.rs
    - xtask/src/bindgen_mpv.rs
    - xtask/src/main.rs
    - Cargo.toml
    - Cargo.lock
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/engines.rs
    - apps/sucrose/tests/portal.rs
key-decisions:
  - "The libvlc pins record the license of the package as shipped, GPL-2.0-or-later: COPYING.txt in the archive is the GPL v2 text and the plugins are GPL; libvlc.dll and libvlccore.dll themselves are LGPL-2.1-or-later"
  - "The first frame is the first MediaPlayerVout event with a video output count above 0, or the first TimeChanged above 0; it is logged once as vlc first frame with the time since the engine began opening the file"
  - "bindgen-vlc writes two stub headers (stdio.h with FILE, basetsd.h with SSIZE_T) under target/engines/vlc/bindgen-stubs, so the Docker run needs neither a C library nor a Windows SDK"
  - "libVLC_new takes 0.2 to 0.6 s because the archive carries no plugins/plugins.dat and the libVLC run does not write one with --quiet: every start scans the plugin folder"
requirements-completed: []
duration: "29 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "libVLC 3.0.24 is pinned for three architectures, fetched with its SHA256 checked before the archive is opened, extracted through a fixed allow-list and placed in a vlc folder next to the executables"
    requirement: ENG-04
    verification:
      - kind: unit
        ref: "xtask fetch_engines: the_committed_manifest_pins_libvlc_for_three_architectures, a_libvlc_row_without_its_required_fields_is_refused, the_libvlc_entry_filter_maps_the_kept_entries_to_fixed_places_and_drops_the_rest, an_unsafe_or_foreign_libvlc_entry_name_refuses_the_archive, libvlc_extraction_* and the_vlc_folder_is_placed_whole_replaced_and_left_alone_when_current (33 pass)"
        status: pass
      - kind: integration
        ref: "cargo xtask fetch-engines --engine libvlc --arch all: sha256 ok for i686 (36 MiB) and aarch64 (33 MiB), x86_64 cached; 463, 463 and 450 files extracted"
        status: pass
    human_judgment: false
  - id: D2
    description: "The loader searches the vlc folder next to the executable, the executable folder, then absolute PATH entries only, and refuses a libVLC that is not 3.x"
    requirement: ENG-04
    verification:
      - kind: unit
        ref: "sucrose-engine-vlc loader tests (10 pass) and tests/load.rs --ignored loads the fetched libvlc.dll and reads 3.0.24"
        status: pass
    human_judgment: false
  - id: D3
    description: "The service reports libVLC installed from files only and the Portal offers it for Gif and Video"
    requirement: ENG-04
    verification:
      - kind: unit
        ref: "apps/sucrose engines tests: libvlc_is_installed_when_its_library_core_and_plugins_are_in_the_vlc_folder, libvlc_is_offered_for_gif_and_video_installed_or_missing; portal.rs the_engine_report_follows_the_welcome_and_comes_again_on_request"
        status: pass
    human_judgment: false
  - id: D4
    description: "A Video theme set to VlcPlayerLive plays on libVLC on DISPLAY1"
    requirement: ENG-04
    verification:
      - kind: e2e
        ref: "Task 1 verify run on target/vlc-tracer: Renderer log engine started engine=\"Vlc\", vlc first frame elapsed_ms=1527, Service log wallpaper placed theme=\"tone-video\""
        status: pass
    human_judgment: true
    rationale: "The logs prove the engine and the first video output; the picture on the desktop was not captured (the renderer owns no top-level window for PrintWindow) and is looked at in 04-81"
---

# Phase 4 Plan 72: libVLC tracer Summary

**libVLC 3.0.24 pinned and verified for three architectures, fetched into a vlc folder next to the executable, bound with committed bindgen output, loaded at runtime by a new sucrose-engine-vlc crate, detected by files in the service, and playing a Video theme on DISPLAY1.**

## Performance

- **Duration:** 29 min
- **Started:** 2026-11-30T14:28:02Z
- **Completed:** 2026-11-30T14:57:00Z
- **Tasks:** 2 (Task 1 the tracer, Task 2 the tests of the pins, the extraction rules and the placement)
- **Files modified:** 17 (7 created)

## Accomplishments

- `cargo xtask fetch-engines --engine libvlc [--arch all]`: SHA256 and size checked before the 7z is opened, only `libvlc.dll`, `libvlccore.dll`, `plugins/**`, `sdk/include/vlc/**.h` and `COPYING.txt` of the single `vlc-3.0.24/` top folder are written (staging folder renamed to `dist` only when complete), then `vlc/` (the two DLLs and `plugins/`) is placed next to `target/debug` and `target/release`; a placed folder carrying the same pin is left alone.
- `cargo xtask bindgen-vlc` was run once in the official `rust` Docker image; `sys.rs` is committed (861 lines, 46 functions, no `libvlc_audio_set_mute`), so CI never needs libclang or libVLC.
- `sucrose-engine-vlc`: the loader and `VlcEngine` (`libvlc_new` with the legacy options plus `--ignore-config`, `--no-lua`, `--no-metadata-network-access`, `--no-sub-autodetect-file`, `--no-video-title-show`, `--quiet`; `:input-repeat=65535` when looping and `:avcodec-hw=any|none`; `set_hwnd`, input off, volume, play).
- The service reports libVLC from files (`engines detected ... vlc=Installed`); the Portal offers VlcPlayerLive for Gif and Video; the renderer starts `EngineId::Vlc` with the player-style audio controller.

## Tracer evidence (Task 1 verify, run twice: first the build, then the exact verify command)

Pin and placement, as 04-74 copies them into docs/DECISIONS.md D-047 and the FEATURES rows:

| arch | url | size | sha256 |
|---|---|---|---|
| i686 | https://download.videolan.org/vlc/3.0.24/win32/vlc-3.0.24-win32.7z | 38188211 | 80b61c03a5c7c4d4b44a79a2db34eda244ad6b09f1e0f44fcf6183f4c10e9966 |
| x86_64 | https://download.videolan.org/vlc/3.0.24/win64/vlc-3.0.24-win64.7z | 39384682 | 1ed59c09152e78aff84663fa76efab26057716576db74332858810e5ef54ae1f |
| aarch64 | https://download.videolan.org/vlc/3.0.24/winarm64/vlc-3.0.24-winarm64.7z | 35567426 | 4c448ca4995bafc4954a4c929bc7dad756eb0a234afc9d58946ad05b8fe51389 |

- Layout: `target/engines/vlc/<arch>/{vlc-3.0.24-<win>.7z, dist/, .verified}`; placed as `<exe folder>/vlc/{libvlc.dll, libvlccore.dll, plugins/, .verified}`.
- Loader order: `<exe>/vlc/libvlc.dll`, `<exe>/libvlc.dll`, then each absolute `PATH` entry as `<folder>/vlc/libvlc.dll` and `<folder>/libvlc.dll`; the current folder and relative, empty, network or repeated entries are skipped; `locate` needs `libvlccore.dll` and a non-empty `plugins` folder beside the library; `load` uses an absolute path with `LOAD_WITH_ALTERED_SEARCH_PATH` and refuses a version that does not start with `3.`; a PATH load is logged as a warning with its path.
- libVLC version string: `3.0.24 Vetinari`.
- `plugins/plugins.dat`: not in the archive, and not written at run time either (nothing under `target/debug/vlc/plugins` changed after two runs); `libvlc_new` therefore scans the plugin folder on every start (0.17 s warm, 0.6 s cold).
- Renderer log lines of the exact verify run (`target/vlc-tracer/Log/Renderer-0.2026-11-30.log`):
  - `2026-11-30T14:49:04.528885Z  INFO sucrose::render: engine started engine="Vlc"`
  - `2026-11-30T14:49:05.878479Z  INFO sucrose_engine_vlc::engine: vlc first frame elapsed_ms=1527`
  - Service: `wallpaper placed monitor=\\.\DISPLAY1 ... theme="tone-video" rect=[0, 0, 1920, 1080]`, `engine chosen kind=Video configured=VlcPlayerLive engine=Vlc fell_back=false`.
- First frame: 1527 ms after the engine began opening the file (2035 ms on the first, cold run), of which `libvlc_new` is 0.17 to 0.6 s.
- The tracer gate: the verify re-ran end to end after the Task 1 commit and passed (Tracer verified end-to-end, expanding to Task 2).

## Task Commits

1. **Task 1: A Video theme plays on libVLC on DISPLAY1** - `21b0445d` (feat)
2. **Task 2: Every libVLC pin verifies, unsafe archives are refused, the loader order and the detection hold** - `619b2cf8` (test)
3. **Fix: the engine report test of the Portal expects libVLC in the build** - `50bbe3fc` (fix)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

- `xtask/engines.toml` - three libvlc rows and the header comment on the vlc layout
- `xtask/src/fetch_engines.rs` - `fetch_libvlc`, `extract_vlc`, `vlc_destination`, `place_vlc`, the libvlc manifest rules, `archive_path` for libVLC, 11 new tests
- `xtask/src/bindgen_vlc.rs`, `xtask/src/main.rs`, `xtask/src/bindgen_mpv.rs` - the bindgen task and `pin_summary(engine, arch)`
- `crates/sucrose-engine-vlc/` - the new crate and its ignored load test
- `apps/sucrose/src/{engines,render}.rs`, `apps/sucrose/Cargo.toml`, `Cargo.toml`, `Cargo.lock` - detection, start, dependency
- `apps/sucrose/tests/portal.rs` - the engine report assertion

## Decisions Made

See key-decisions. D-047 (the vlc folder layout) is written by 04-74 from the table above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] bindgen needs stdio.h and basetsd.h**
- **Found during:** Task 1 (the Docker bindgen run)
- **Issue:** `libvlc.h` includes `<stdio.h>` and `libvlc_media.h` includes `<basetsd.h>` (clang defines `_MSC_VER` for the msvc target); `-ffreestanding` has neither
- **Fix:** `bindgen_vlc.rs` writes two stub headers into `target/engines/vlc/bindgen-stubs` and adds the folder to the include path; the Docker run passes `--header` because `CARGO_TARGET_DIR` is inside the container
- **Files modified:** xtask/src/bindgen_vlc.rs
- **Committed in:** 21b0445d

**2. [Rule 3 - Blocking] pin_summary named libmpv only**
- **Found during:** Task 1
- **Issue:** `bindgen-vlc` has to quote the libVLC pin; `xtask/src/bindgen_mpv.rs` is outside the plan's file list
- **Fix:** `pin_summary(engine, arch)`; the one libmpv call site passes `"libmpv"`
- **Files modified:** xtask/src/fetch_engines.rs, xtask/src/bindgen_mpv.rs
- **Committed in:** 21b0445d

**3. [Rule 1 - Bug] The Portal engine report test asserted libVLC is not in the build**
- **Found during:** plan verification (`cargo xtask ci`)
- **Issue:** `apps/sucrose/tests/portal.rs` `the_engine_report_follows_the_welcome_and_comes_again_on_request` expected VlcPlayerLive Unsupported; the plan says portal.rs is not edited in Round E, but detection now reports Ready or Missing, so the test fails on every machine
- **Fix:** assert Ready or Missing for VlcPlayerLive and Unsupported for NebulaLive (the built-in video player, still not in the build); nothing else in the file changed
- **Files modified:** apps/sucrose/tests/portal.rs
- **Verification:** the test passes; `cargo xtask ci` passes
- **Committed in:** 50bbe3fc

**4. [Rule 1 - Bug] A backslash entry name was accepted on Windows**
- **Found during:** Task 2 (the unsafe-name test failed)
- **Issue:** `safe_parts` sees `\` as a separator on Windows and a plain character elsewhere, so `vlc-3.0.24\plugins\a.dll` was read as a nested path on the maintainer's machine; no escape was possible (`..` and drive prefixes are still refused) but the plan says a backslash name refuses the archive
- **Fix:** `vlc_destination` refuses any name with a backslash on every host
- **Files modified:** xtask/src/fetch_engines.rs
- **Committed in:** 619b2cf8

**5. [Plan wording] Pin license** - the plan expected LGPL-2.1-or-later; COPYING.txt in the archive is the GPL v2 text and the plugins are GPL, so the rows say GPL-2.0-or-later with a header comment (see key-decisions).

**6. [TDD order] Task 2** is `tdd="true"` but the tracer needed the code first, so its tests were written after the code and passed on their first run except the backslash case in deviation 4, which failed (RED) and was fixed (GREEN) inside the same Task 2 commit.

---

**Total deviations:** 4 auto-fixed (2 blocking, 2 bugs), 2 notes
**Impact on plan:** No scope change. D-047 and the libVLC FEATURES rows are 04-74's, as the plan says.

## Issues Encountered

- `cargo fmt` through the Windows wrapper rewrote `xtask/src/fetch_engines.rs` and `apps/sucrose/tests/portal.rs` to LF; both were restored to CRLF before their commits (they were `w/crlf`). `Cargo.toml` and `apps/sucrose/Cargo.toml` have no final newline and kept none. `apps/sucrose/src/engines.rs`, `xtask/src/main.rs`, `Cargo.lock` and every new file are LF. The first `bindgen` Docker runs failed on the lock file (new workspace member, fixed by `cargo metadata`) and on the two headers above; the Docker volumes created for the cache were removed afterwards.
- No desktop capture of the picture: the renderer has no top-level window for `capture.ps1` (PrintWindow); the proof is the Vout event, to be looked at in 04-81.
- Not proved here: sound on libVLC (the tone fixture plays, the audio probe is 04-73), the starting volume reaching libVLC's audio output (set before play, no readback), stretch (libVLC letterboxes: UniformToFill is 04-74), Duplicate and Span (04-74).

## Known Stubs

Intentional, resolved by 04-74 (the plan names them): `VlcEngine::set_loop`, `set_stretch` and `load_source` answer `Unsupported` (the renderer logs it; a Use restarts the renderer), a Heavy pause is a Light one, `EngineClock::frame_period` is the default band and never final, `loop_gen` is always 0, `set_audio` keeps the trait default (every VLC renderer plays its sound until 04-74 decides the master clock rule).

## Threat Flags

None: the new surface is the one in the plan's threat model (T-04-155 download and extraction, T-04-156 loader, T-04-157 options), and no crates.io crate was added (T-04-SC): `Cargo.lock` only gains the workspace member.

## User Setup Required

None. A development build needs `cargo xtask fetch-engines --engine libvlc` (a default `fetch-engines` now fetches it too).

## Next Phase Readiness

04-73 (audio probe) and 04-74 (clock following, Duplicate, loop, stretch, volume ownership, Heavy pause, D-047 and the FEATURES rows) can build on `sucrose_engine_vlc::engine`; the pin table and loader order above are theirs to copy. ENG-04 is not marked: 04-81 marks it. 

## Self-Check: PASSED

Files found: crates/sucrose-engine-vlc/{Cargo.toml,src/lib.rs,src/loader.rs,src/engine.rs,src/sys.rs,tests/load.rs}, xtask/src/bindgen_vlc.rs. Commits found on HEAD: 21b0445d, 619b2cf8, 50bbe3fc. Acceptance criteria: libvlc rows 3 (>=3), bindgen-vlc in main.rs 2 (>=1), sucrose_engine_vlc::engine::start in render.rs 1, sucrose_engine_vlc::loader::locate in engines.rs 1, libvlc_audio_set_mute in sys.rs 0, ignore-config in engine.rs 2, xtask fetch_engines lists 10 tests with libvlc in the name, EOLs as recorded above. `cargo xtask ci` passed (fmt, clippy -D warnings, workspace tests); no Sucrose process left running.

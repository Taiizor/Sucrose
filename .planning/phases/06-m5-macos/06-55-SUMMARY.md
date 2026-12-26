---
phase: 06-m5-macos
plan: 55
subsystem: system-data
tags: [macos, sysinfo, mach, sysctl, host_statistics64, host_processor_info, localtime_r, performance-rules, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-54: the Round D verdict (d_memory, d_zone) and the round-d artifacts of run 51989344290"
provides:
  - "Memory, Date and Processor readers of sucrose-sysinfo on macOS"
  - "mac_sysctl (number, text, value), mach_host and report in sucrose-sysinfo for the later readers"
  - "Manifest features and dependencies that 06-56 uses"
  - "Step \"macOS service tests on system data (Round D)\" in rust.yml; Need::Graphic and Need::Network"
affects: [06-56, 06-57, 06-58, 06-75]

actuals:
  tokens: 29610
  tasks: 2
  commits: 4
plan_head_before: 151b124cf738b527aec658e30c65cd79ff3ca1f0
plan_head_after: 44c12d51c631c79cb485f0afc8aa2ecbeca0abe8
commits: 4

tech-stack:
  added: [mach2 0.6.0 and libc 0.2.191 as direct macOS dependencies of sucrose-sysinfo]
  patterns:
    - "The arithmetic of a macOS reader is pure and gated cfg(any(target_os = \"macos\", test)), so it is tested on Windows"
    - "A test that measures the resident size runs its readings in a process of its own"

key-files:
  created:
    - crates/sucrose-sysinfo/src/mac_sysctl.rs
  modified:
    - crates/sucrose-sysinfo/src/memory.rs
    - crates/sucrose-sysinfo/src/date.rs
    - crates/sucrose-sysinfo/src/processor.rs
    - crates/sucrose-sysinfo/src/lib.rs
    - crates/sucrose-sysinfo/Cargo.toml
    - crates/sucrose-sysinfo/tests/payload.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/engines.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - Cargo.toml
    - Cargo.lock

key-decisions:
  - "MemoryUsed is internal minus purgeable plus wired plus compressed pages; the virtual figures add the swap file that exists now (06-CONTEXT D-64 (9))"
  - "mac_sysctl::value is an unsafe fn: its type must accept any bytes"
  - "The host port is asked for once in lib.rs (mach_host), shared by the memory and processor readers"

requirements-completed: []

coverage:
  - id: D1
    description: "A Mac's memory is read, and the Memory rule can pause and resume a wallpaper there"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/memory.rs#the_used_memory_of_a_mac_is_app_wired_and_compressed, #a_mac_without_swap_reports_its_memory_as_virtual"
        status: pass
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/memory.rs#the_memory_agrees_with_vm_stat (macOS runners)"
        status: unknown
    human_judgment: true
    rationale: "The macOS reader is type-checked and linted only; it runs first at push 2 (06-58)"
  - id: D2
    description: "A Mac's local time and processor are read for pages and for the Processor rule"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo: a_tm_becomes_the_local_time, the_load_of_a_core_comes_from_its_ticks_also_when_they_wrap, a_core_without_new_ticks_keeps_its_load"
        status: pass
      - kind: unit
        ref: "crates/sucrose-sysinfo: the_date_is_the_clock_of_this_mac, the_processor_of_this_mac_is_named_and_loaded, reading_the_ticks_gives_every_buffer_back and the two processor tests of tests/payload.rs on macOS"
        status: unknown
    human_judgment: true
    rationale: "The macOS readers and their tests run first at push 2 (06-58)"
  - id: D3
    description: "Eight service tests that waited for system data run on macOS, in a step of their own"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "the python checks of both <automated> commands of 06-55-PLAN.md, bash -n over the step's script, clippy of apps/sucrose for both Apple targets"
        status: pass
      - kind: e2e
        ref: "rust.yml step \"macOS service tests on system data (Round D)\""
        status: unknown
    human_judgment: true
    rationale: "No test of the step was run here or on a Mac; first at push 2 (06-58)"

duration: 23 min
completed: 2026-12-26
status: complete
---

# Phase 06 Plan 55: Memory, date and processor of a Mac Summary

**sucrose-sysinfo reads the memory, the local time and the processor of a Mac from the kernel, and eight rule and Heavy pause service tests are switched on for macOS; nothing of it has run on a Mac yet.**

## Performance

- **Duration:** 23 min
- **Started:** 2026-12-26T19:32Z
- **Completed:** 2026-12-26T19:55Z
- **Tasks:** 2 of 2
- **Files modified:** 14

## Task Commits

1. **Task 1: a Memory rule on macOS** (tracer, TDD) - `608351340` (test), `03cc75804` (feat)
2. **Task 2: date and processor** (TDD) - `12e1eb8eb` (test), `44c12d51c` (feat)

Each test commit holds the tests and a stand-in that reports nothing. Before the code, the two memory tests, then `a_tm_becomes_the_local_time` and the two tick tests, failed on their assertions. The macOS-only tests could not be seen failing: they run on no machine here.

## What was run

- Windows: the two test commands of the plan (`cargo test -p sucrose-sysinfo`: 107 unit tests passed, 1 ignored; `tests/payload.rs` 22 passed), both python checks of the workflow step, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`.
- Linux container, rustc 1.100.1: workspace clippy, clippy of sucrose-sysinfo (all targets) for aarch64 and x86_64 Apple, and clippy of apps/sucrose (all targets) for both Apple targets with the stand-in C compiler.
- Not run: `cargo xtask ci` and the workspace tests (the orchestrator's gate), any test of apps/sucrose that starts the service (they play a wallpaper on the desktop), anything on a Mac.
- The tracer gate took the passing verify commands of Task 1, run on the committed content, and did not run them a second time (the maintainer's rule against repeating passed tests).
- `Cargo.lock` holds 982 packages; only the entry of sucrose-sysinfo grew (libc, mach2).

## What differs on a Mac in the switched-on tests

The waits are wider through `os_secs`; on Windows every bound is the one it was.

- Start of an engine and of a page: a hosted Mac reads the engine from disk and starts AppKit per renderer. A page has 60 s to load (as `PAGE_LIMIT` in macos_engines.rs), pauses and resumes up to 60 s, a renderer started again after a rule 60 s.
- mpv and libVLC draw in software. libVLC runs under the tests' software OpenGL (`start_for_libvlc`), without which it draws nothing on a hosted Mac.
- libVLC's first reported time after a Heavy resume: Windows -0.05..=0.6 s past the held position, macOS -0.05..=1.0 s. Run 51877372415 showed up to 0.61 s on the Intel images.
- WKWebView logs `heavy pause engine="WebKit"` with no field for what it let go: that line without `frame=` is asked for, the held frame must be above the view before the view is hidden, and it goes no earlier than 0.9 s after the resume.
- A missing tone video fails on macOS with the command that makes it.
- The Processor rule test keeps one thread busy, on macOS only.

## The tests that run for the first time at push 2 (06-58), with the assumption of each

For the reviewer before that push. All are in the step, on every macOS leg unless said.

| Test | Assumption not proven on a Mac |
|---|---|
| `a_processor_rule_pauses_the_wallpaper` | one busy thread keeps the load of all cores above 1 % for 5 polls; the built-in GIF renderer plays |
| `a_memory_rule_pauses_the_wallpaper` | the memory load is above 1 %; the menu bar tray logs `tray shows the rule` with the English text |
| `a_rule_change_from_the_portal_takes_effect_at_once` | as above; a closed wallpaper starts again within 60 s after the counter goes off |
| `a_heavy_pause_keeps_the_picture_and_releases_mpv` | the resume position stays within 0.2 s with software drawing (the macOS logs of run 51877372415 showed the same position before and after) |
| `a_heavy_pause_suspends_a_web_theme_on_cef` | CEF produces frames again inside the 3 s limit of a page on macOS; if the limit passes first, the order check fails |
| `a_heavy_pause_keeps_the_picture_and_releases_libvlc` | the 1.0 s bound above; the second pause captures a picture |
| `a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame` (full legs) | the tone video reloads fast, so the test proves the order of the two log lines and not a visible black gap |
| `a_heavy_pause_suspends_a_web_theme_on_webview2` (full legs) | the `tone` page has a picture in a WKWebView (share at least 0.01) |

## Assumptions about macOS that could not be checked here

- `host_statistics64` writes at least up to `internal_page_count` and says so in its count. Looked at: the struct and signature in libc 0.2.191; the XNU source (osfmk/kern/host.c) is cited by round-d-facts/b and was not opened in this run. A shorter answer is an OS error, not a number.
- `vm_kernel_page_size` is the page size of the counts. Looked at: mach2 0.6.0 `vm_page_size.rs`. The probe measured `host_page_size`, not this variable. `the_memory_agrees_with_vm_stat` proves it on the native legs; Rosetta is not run by any test.
- The array of `host_processor_info` is given back with `vm_deallocate` of count x 4 bytes. Looked at: the libc signatures and round-d-facts/b (sysinfo and Stats sources as cited there). `reading_the_ticks_gives_every_buffer_back` proves it.
- `ps -o rss=` prints KiB. Not checked here.
- Apple's pages for `localtime_r` and the sysctl names were not opened; the probe read both on the four images (`d_zone` fresh, check `processor`).

## Decisions Made

No entry in docs/DECISIONS.md. `d_memory` agreed with vm_stat within 0.3 %, so the formula of the facts file stands.

## Deviations from Plan

**1. [Rule 2 - Correctness] `mac_sysctl::value` is `unsafe`**
- A safe generic read into any `T` would be unsound. Name and arguments are the plan's. Commit `03cc75804`.

**2. [Rule 3 - Blocking] The libVLC pause test uses the software renderer of the tests**
- `start_for_libvlc` instead of `TestService::start`; on Windows it is the same call. Commit `03cc75804`.

**3. [Rule 1 - Bug] The buffer test measures in a process of its own**
- The resident size of the shared test process also holds what other tests allocate, which would make an 8 MiB bound flaky. The test starts its own binary for itself and checks that the readings line came. Name and bound are the plan's. Commit `44c12d51c`.

**4. The host port moved from memory.rs to lib.rs** when the processor reader needed it too. Commit `44c12d51c`.

**Total:** 3 auto-fixes and one move. No scope change.

## Post-execution review

Seven findings, all held and are applied, two of them further than proposed. No macOS code of the fixes has run on a Mac.

- `56c0e47b`: the mpv pause test arms the rule once mpv has drawn (up to 8.3 s after the start on Intel); the resume test compares the held frame with the first frame drawn after the resume, so it now does prove that no black gap shows. The run where the frame went 1.2 s too early is its unit test.
- `6dacc3d6`: the libVLC pause test does the same after `vlc first frame` and plays `steps.mp4` on macOS.
- `71629812`: a tick counter that steps back gives no load. The proposed "no movement" would have read busy ticks alone as 100 %, and the next sample would have counted the missing idle phase as one second: the core is left out and its older reading kept.
- `3f7f0abd` (product, macOS): a Heavy pause waits up to 30 s until mpv has drawn, instead of staying at Light after three black looks. Proven by a unit test only; no runner test starts a pause before the first frame.
- `498dac93`: the data hub test reads Memory and Processor on macOS too.
- Settled: `vm_kernel_page_size` is the kernel's page size under Rosetta as well (read in XNU's mach_init.c and Apple's vm_stat.c); the reason stands at the call.

## Issues Encountered

- The first test builds failed for lack of commit memory (rustc 0xc0000409, "failed to mmap rmeta"); with `-j 2` they passed. Not a code error.

## Known Stubs

None.

## Names later plans rely on

Nothing the plan named was renamed.

- `sucrose-sysinfo`: `mac_sysctl::number(&CStr)`, `mac_sysctl::text(&CStr)`, `unsafe mac_sysctl::value<T: Copy>(&[c_int])`; `mach_host()` and `report(std::fmt::Arguments)` (tests, the caller writes the `macos system: ` prefix) in lib.rs; `MacMemory::status`, `of_tm`, `load`, `Tracker::record_ticks`, `ProcessorSampler`.
- apps/sucrose tests: `Need::Graphic` (`a_graphics_rule_samples_the_selected_adapter`), `Need::Network` (`a_network_threshold_pauses`, `system_data_reaches_a_web_theme`); `Need::SystemData` is gone. `TONE_VIDEO_COMMAND` and `BusyThread` in portal.rs.
- rust.yml: step "macOS service tests on system data (Round D)", arrays `tests` (6) and `full_only` (2), log `target/macos-app/service-tests-system-data.log`.
- Manifests: objc2-io-kit `libc` + `ps`, CFData, NSURL, NSString, NSArray, NSDictionary, NSError, NSValue; sucrose-platform is a development dependency on Windows and macOS.

## Next

What has not run, and what will prove it at push 2 (06-58):

| Code | Proof on the runner |
|---|---|
| macOS memory reader | `macos system: memory used=... load=... vm_stat=...` (step Test) |
| macOS date | `macos system: date ...` |
| macOS processor | `macos system: processor threads=... load=... cores_now=...` |
| The kernel array is given back | `macos system: ticks readings=4000 resident_before=... resident_after=...` |
| Payload shape of Memory and Processor | the ok lines of the three tests of tests/payload.rs |
| The service tests | `macos service tests (Round D, system data): 6 of 6 passed ...`, 8 of 8 on the full legs |

A real Mac: that MemoryUsed equals Activity Monitor's figure (the row of 06-54 in 06-REAL-MAC.md). MAC-03 stays open; 06-75 decides it.

## Noticed, left alone

- `docs/ARCHITECTURE.md` still says sucrose-sysinfo has "so far the Date group"; it was out of date before this plan.
- The skip message of the mpv Heavy pause test in portal.rs names a shorter `synth-library` command than the fixture comment does.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-26*

## Self-Check: PASSED

The created files exist and the four commits are ancestors of HEAD.

---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 55
subsystem: measurement
tags: [xtask, measure, rust-row, portal-steady, display-modes, properties-editor, desk-02, prop-01]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-38 (the --row adapter check and rust_cell), the Portal series sampler and portal_summary of M2, 04-48 (SUCROSE_MEASURE_EDITOR)"
provides:
  - "cargo xtask measure --rust-row <label>=<rust.json> ... --scenario --notes: one MEASUREMENTS row for several Rust results of one machine (C# column a dash, each label's rust_cell with its renderer count)"
  - "cargo xtask measure --portal-steady <label>=<portal.json> ... --scenario --notes [--warmup]: one row with the median and peak of the working set and the private bytes after the warm-up per Portal series"
  - "xtask: rust_adapters, adapter_names and with_gpu_note shared by --row and --rust-row"
affects: [04-56]
requirements-completed: []
actuals:
  tokens: 6000
  tasks: 2
  commits: 4
plan_head_before: 8d620d2fca5f7e14153bcc43480a75054771323f
plan_head_after: 21ea01d8c6060dea4865bdeacb30e2ebd7f6a015
tech-stack:
  added: []
  patterns: ["a flag that takes label=file values reads them up to the next flag (labelled_values) and refuses a repeated or empty label", "the adapter check of --row is a function of one Rust result (rust_adapters), so any number of results is checked against the first adapter"]
key-files:
  created: []
  modified:
    - xtask/src/measure.rs
key-decisions:
  - "--portal-steady refuses a series that is not a release build (as --portal-row does) but only warns when a series is incomplete (the Portal exited), as --portal-summary does; the plan names only the short-series refusal"
  - "Runs in a --rust-row cell are joined with ' / ' as the plan's format says; every run starts with its label and a colon, so the cells stay readable although rust_cell has slashes of its own"
patterns-established:
  - "New measure modes only read result files; the sampler paths are untouched"
status: complete
coverage:
  - id: D1
    description: "--rust-row prints one row for several Rust results with the C# column a dash, each label's totals and per-role breakdown, each run's renderer count, and refuses results on different adapters naming them"
    requirement: DESK-02
    verification:
      - kind: unit
        ref: "xtask/src/measure.rs#rust_row_args_take_labelled_results_and_refuse_bad_ones, rust_row_lists_the_labels_in_order_with_each_runs_renderer_count, rust_row_refuses_runs_on_different_adapters_and_names_them, rust_row_refuses_a_result_without_an_adapter_or_of_another_side"
        status: pass
    human_judgment: false
  - id: D2
    description: "--portal-steady prints one row with the median and peak of the working set and the private bytes after the warm-up per series, refuses a series shorter than the warm-up plus 20 s and a non-release build, and the USAGE names SUCROSE_MEASURE_EDITOR"
    requirement: PROP-01
    verification:
      - kind: unit
        ref: "xtask/src/measure.rs#portal_steady_args_take_labelled_series_and_a_warm_up, portal_steady_gives_the_median_and_the_peak_after_the_warm_up, portal_steady_ignores_the_warm_up_samples_and_honours_a_longer_warm_up, portal_steady_refuses_a_series_shorter_than_the_warm_up_plus_twenty_seconds, portal_steady_refuses_a_series_that_is_not_a_release_build"
        status: pass
      - kind: other
        ref: "cargo xtask ci (fmt, clippy -D warnings, test --workspace) exit 0"
        status: pass
    human_judgment: false
duration: 7min
completed: 2026-11-28
---

# Phase 4 Plan 55: Rust-only and steady-state measure rows Summary

**`cargo xtask measure` prints one MEASUREMENTS row for several Rust results of one machine (`--rust-row`, adapter-checked) and one steady-state row for several Portal series (`--portal-steady`, median and peak after the warm-up).**

## Performance

- **Duration:** 7 min
- **Started:** 2026-11-28T22:21:00Z
- **Completed:** 2026-11-28T22:27:40Z
- **Tasks:** 2
- **Files modified:** 1

## Accomplishments

- `--rust-row`: labelled results are read, every GPU-using process of every result must share one adapter (the pairwise check of `--row`, G-02-6, generalized through `rust_adapters`), and the row is `| date | scenario | – | label: rust_cell / label: rust_cell | notes + GPU sentence |`. A Span run shows `service + 1 renderer` next to `service + 2 renderers` for the others, so the renderer count is never hidden (the DESK-02 edge). A different adapter is refused naming each run's adapter (and the LUID note when the names are equal); a non-Rust, adapter-less or empty input is refused.
- `--portal-steady`: per label the median and the peak of the working set and the private bytes of the samples after `--warmup` (default 20 s); a series with less than 20 s after the warm-up is refused (exactly 20 s passes); the notes name the warm-up and the sampling interval(s). The USAGE lists both modes and names `SUCROSE_MEASURE_EDITOR=<theme folder>` as the measurement-only switch the Portal reads once at start.
- Neither mode starts, stops or signals a process; `--side` sampling is unchanged. A smoke run of `--portal-steady` on two synthetic result files printed a correct row.

## Task Commits

1. **Task 1: --rust-row** - `8d09960d` (test, RED: tests fail on assertions against a stub), `16d82c4b` (feat)
2. **Task 2: --portal-steady** - `c33a1ca9` (test, RED), `21ea01d8` (feat)

**Plan metadata:** the docs commit that adds this SUMMARY, STATE.md, ROADMAP.md.

## Files Created/Modified

- `xtask/src/measure.rs` - the two modes, their argument parsing (`labelled_values`), `rust_row`, `portal_steady`, shared adapter helpers, USAGE, 9 tests

## Decisions Made

See key-decisions: release build required and incomplete series only a warning for `--portal-steady`; runs joined with ` / `.

## Deviations from Plan

None - plan executed exactly as written. (The release-build refusal of `--portal-steady` is an addition inside the plan's scope that mirrors `--portal-row`; it is listed under key-decisions.)

**TDD note:** the Rust RED gate cannot be classified by `gsd_run check tdd-red-evidence` (no cargo reporter adapter). RED semantic assessment: each `test(04-55)` commit compiled against a stub that returns `Err("not implemented")` or an unknown-argument error, and the named tests failed on their own assertions (for example `rust-row args: "unknown argument '--rust-row'"`, `one adapter: "not implemented"`), not on a build error.

## Issues Encountered

None. A smoke run with `cargo run` needs repository-relative result paths (the Windows toolchain does not read WSL `/tmp` paths); the scratch files were removed afterwards.

## Line endings

`xtask/src/measure.rs` is LF in the index and the working copy before and after `cargo fmt`; nothing needed restoring. `.planning/STATE.md`, `ROADMAP.md` and `REQUIREMENTS.md` are LF; checked after the state updates.

## User Setup Required

None - no external service configuration required.

## Known Stubs

None.

## Threat Flags

None - the modes only read developer-run result files (T-04-121, accepted); no crate was added (T-04-SC).

## Next Phase Readiness

04-56 can print its display-mode row with `--rust-row Per display=... Duplicate=... Span=...` and its editor row with `--portal-steady closed=... open=... closed again=...`; the measurement mode itself belongs to 04-56.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-28*

## Self-Check: PASSED

- FOUND: xtask/src/measure.rs
- FOUND commits: 8d09960d, 16d82c4b, c33a1ca9, 21ea01d8
- `cargo xtask ci` exit 0

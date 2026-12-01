---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 84
subsystem: engine-mpv-property-deny-list
tags: [gap-closure, security, mpv, deny-list, T-04-110, WR-16, libmpv-sweep]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "D-017 deny-list REFUSED_PROPERTIES and PropertyApplier (04-50)"
provides:
  - "REFUSED_PROPERTIES extended by 14 decided names, the alias audio and 24 file-path options found by a sweep of the pinned libmpv v0.42.0"
  - "crates/sucrose-engine-mpv/tests/deny_list.rs: an ignored sweep that fails when libmpv accepts an alias of a refused name or an option that expects a file and the list does not refuse it"
  - "One refuses_<name> test per added name, plus the adjacency and empty-name edge tests"
affects: [04-91, verify-work, phase-4-verification]
plan_head_before: b56e3b508ef6963a6283650dfee6f9b5ea8f2f10
plan_head_after: 31d2ee30ebd97944150bb6611ff4bcc4fc087fad
actuals:
  tokens: 7500
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A deny-list is audited against the real library: the sweep reads option-info for every option name instead of trusting a hand-written list"
key-files:
  created:
    - crates/sucrose-engine-mpv/tests/deny_list.rs
  modified:
    - crates/sucrose-engine-mpv/src/properties.rs
    - crates/sucrose-engine-mpv/tests/properties.rs
    - docs/FEATURES.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW-DISPOSITION.md
key-decisions:
  - "D-017 deny-list kept (not an allow-list); no D-id added (04-86 records D-050)"
  - "Removed options that libmpv still lists but rejects as unknown (14 names) are counted, not failed, when a throw-away handle answers MPV_ERROR_OPTION_NOT_FOUND"
requirements-completed: []
coverage:
  - id: D1
    description: "The 14 decided names are refused end to end (list, is_refused, mpv_commands, applier at start and live), one test each"
    requirement: "PROP-05"
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-engine-mpv --test properties refuses_"
        status: pass
    human_judgment: false
  - id: D2
    description: "No alias of a refused name and no file-path option of the pinned libmpv escapes the list"
    requirement: "PROP-05"
    verification:
      - kind: integration
        ref: "cargo test -p sucrose-engine-mpv --test deny_list -- --ignored"
        status: pass
    human_judgment: false
  - id: D3
    description: "Refused names are refused for live changes too"
    requirement: "PROP-02"
    verification:
      - kind: unit
        ref: "tests/properties.rs refuses_* (PropertyApplier::apply)"
        status: pass
    human_judgment: false
duration: 7min
completed: 2026-12-01
status: complete
---

# Phase 4 Plan 84: Deny-list sweep against the pinned libmpv Summary

**REFUSED_PROPERTIES now covers filters, file options, aliases and every file-path option of libmpv v0.42.0, proven by an ignored sweep that reads option-info for all 888 options.**

## Performance

- **Duration:** about 7 min
- **Completed:** 2026-12-01
- **Tasks:** 2
- **Files modified:** 5 (1 created)

## Accomplishments

- Task 1 (tracer): the 14 decided names (vf, af, lavfi-complex, dump-stats, screenshot-dir, watch-later-dir, input-file, sub-file, sub-files, audio-file, audio-files, external-file, external-files, profile) are refused, each with its own `refuses_<name>` test (list, `is_refused`, `mpv_commands`, `PropertyApplier::apply` live and `apply_set` at start, nothing written through the recording sink). Adjacency (`a_name_that_only_starts_with_a_refused_name_is_judged_by_its_own_entry`) and empty-name (`an_empty_name_or_a_bare_suffix_is_not_listed_and_the_player_refuses_it`) tests added; `LAVFI-Complex` and `file-local-options/dump-stats` added to the case and path test.
- Task 2: `tests/deny_list.rs` sweeps the pinned libmpv. Printed counts: `checked options=888 aliases=24 file_options=44 removed=14`. Names the sweep added (names only): audio (alias of aid), playlist, cover-art-files, sub-file-paths, audio-file-paths, watch-history-path, ordered-chapters-files, chapters-file, dvd-device, dvda-device, bluray-device, bluray-key-file, cookies-file, tls-ca-file, tls-cert-file, tls-key-file, sub-ass-styles, sub-fonts-dir, osd-fonts-dir, ao-pcm-file, icc-profile, lut, image-lut, target-lut, o. Each has a `refuses_<name>` test. 04-86 and the built-in sets are unaffected (no built-in key is refused; the built-in-set tests pass).
- The U+0131 look-alike check passes: libmpv rejects the dotless-i spelling of every refused name containing an i.
- docs/FEATURES.md row "Built-in property sets for web pages, mpv, VLC" has the "Gap closure (04-84, T-04-110):" sentence; 04-REVIEW-DISPOSITION.md marks WR-16 fixed (04-84), open count 69.

## Task Commits

1. **Task 1: decided names refused end to end** - `3a57de6c` (feat)
2. **Task 2: libmpv sweep, sweep names, docs, WR-16** - `31d2ee30` (feat)

**Plan metadata:** recorded by the docs(04-84) commit that follows this file.

## Verification

- `cargo test -p sucrose-engine-mpv --test properties`: 60 passed, 0 failed (35 passed after Task 1; 39 refuses_ tests at the end).
- `cargo test -p sucrose-engine-mpv --test deny_list -- --ignored --nocapture`: 1 passed, log in target/gap-04-84-deny.log.
- `cargo test -p sucrose-engine-mpv --test options -- --ignored every_generated_option_is_accepted_by_the_pinned_libmpv`: 1 passed.
- `cargo clippy -p sucrose-engine-mpv --all-targets -- -D warnings`: clean. `git diff -- crates/sucrose-engine-mpv/src/config.rs`: empty.
- `cargo xtask ci` (fmt, clippy, workspace tests): exit 0, 2545 passed, 0 failed (target/gap-04-84-ci.log).
- No app or test binary was left running; no desktop capture or input.

## Decisions Made

None new. D-017 stays a deny-list; the maintainer's 2026-12-01 confirmation (04-CONTEXT D-31) covers refusing every file-path option.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The sweep cannot read option-info for removed options**
- **Found during:** Task 2, first run of the sweep
- **Issue:** The plan says the sweep fails when option-info cannot be read. libmpv v0.42.0 still lists 14 removed options (script, script-opt, sub-file, audio-file, cover-art-file, external-file, sub-ass-vsfilter-aspect-compat, sub-ass-vsfilter-blur-compat, focus-on-open, glsl-shader, gamut-warning, gamut-clipping, tone-mapping-desaturate, tone-mapping-desaturate-exponent) in `options` but has no option-info for them, so the literal rule failed on every run.
- **Fix:** an unreadable option is accepted only when a throw-away handle answers `MPV_ERROR_OPTION_NOT_FOUND` (-5) to `mpv_set_option_string` and `mpv_set_property_string` on the running handle is also rejected; such names are counted as `removed=<n>`. Any other unreadable option still fails the test.
- **Files modified:** crates/sucrose-engine-mpv/tests/deny_list.rs
- **Committed in:** 31d2ee30

**2. [Rule 1 - Bug] Plan's adjacency example became a listed name**
- **Found during:** Task 2
- **Issue:** the sweep added `sub-file-paths` (a file-path option), so the Task 1 example "sub-file-paths is not refused by the prefix" was no longer true.
- **Fix:** the not-refused example is now `sub-file-order`; `sub-file-paths` moved to the refused side.
- **Files modified:** crates/sucrose-engine-mpv/tests/properties.rs
- **Committed in:** 31d2ee30

**3. [Rule 3 - Blocking] clippy print_stderr in the sweep**
- **Issue:** the required `eprintln!` report failed `-D warnings`. Fix: `#[allow(clippy::print_stderr)]` on that test (the same attribute the mf stretch tests use).
- **Committed in:** 31d2ee30

**Total deviations:** 3 auto-fixed. **Impact on plan:** none on scope; the sweep stays strict for every option libmpv accepts.

## Issues Encountered

None beyond the deviations above.

## Line endings

Restored: none needed. properties.rs, tests/properties.rs, 04-REVIEW-DISPOSITION.md were w/lf and stay LF; docs/FEATURES.md is still w/crlf with no final newline (edited in place, never rewritten by fmt); deny_list.rs is new (LF).

## Complete rule

Case 1 for the run: every automated proof passed. PROP-05 and PROP-02 are completed by 04-91 (the maintainer's Use check and the orchestrator's re-run of this sweep), so `requirements-completed` is `[]` as the plan states.

## Known Stubs

None.

## Threat Flags

None. T-04-182 mitigated by the list, the sweep and the refusal at start and live; T-04-183 accepted (legacy themes that set a now-refused name get one warning).

## Out-of-scope findings

None.

## Next Phase Readiness

04-91 U1 re-runs `cargo test -p sucrose-engine-mpv --test deny_list -- --ignored` against the pinned DLL.

## Self-Check: PASSED

- FOUND: crates/sucrose-engine-mpv/tests/deny_list.rs, commits 3a57de6c and 31d2ee30 are ancestors of HEAD.

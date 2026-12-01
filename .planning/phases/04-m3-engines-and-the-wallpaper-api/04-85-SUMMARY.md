---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 85
subsystem: engine-mpv-theme-set-on-use
tags: [gap-closure, mpv, ipc, protocol-17, property-set, D-26, D-31, G-04-75]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-84: REFUSED_PROPERTIES extended, PropertyApplier and start_set (04-50)"
provides:
  - "ToRenderer::LoadSource carries properties (the new theme's working copy when it exists) and theme_dir; PROTOCOL_VERSION 17"
  - "Engine::apply_theme_set (default Unsupported) and its mpv implementation: a Use in place replaces the running property set without a restart"
  - "PropertyApplier::replace_set, PropertySink::get, Applied::restored, start_set_reporting"
affects: [04-86, 04-91, verify-work, phase-4-verification]
plan_head_before: 5435bf9ea0aeb1e477d0c5ecdf7363f855ac1b33
plan_head_after: baf6061f56722a05ded298df2fae88533ef37818
actuals:
  tokens: 11300
  tasks: 2
  commits: 4
tech-stack:
  added: []
  patterns:
    - "One applier mutex guards the levels and the names written, so a live change and a set replacement never interleave"
    - "A replacement puts back each name the previous set wrote to the value the player reported before the first write"
key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/protocol.rs
    - crates/sucrose-engine/src/engine.rs
    - crates/sucrose-engine-mpv/src/engine.rs
    - crates/sucrose-engine-mpv/src/properties.rs
    - crates/sucrose-engine-mpv/tests/properties.rs
    - crates/sucrose-engine-mpv/tests/options.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/tests/engines.rs
key-decisions:
  - "No new D-id (04-86 records D-050); the D-31 gap 2 route was followed as the maintainer chose it"
  - "A recorded name is dropped from the put-back list once it was put back, and a name is recorded only when its first write took"
  - "start_set_reporting returns the set and whether it came from the working copy, so the log line needs no second read of the file"
requirements-completed: []
coverage:
  - id: D1
    description: "LoadSource carries the new theme's working copy and folder; PROTOCOL_VERSION is 17; the service fills both fields in load_slot, load_source and the Hello catch-up"
    requirement: "PROP-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc/src/protocol.rs#load_source_keeps_its_wire_index_and_survives_the_wire"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#load_source_carries_the_new_themes_working_copy_and_folder"
        status: pass
    human_judgment: false
  - id: D2
    description: "A second set replaces the values of the first on the pinned libmpv (saturation and brightness back to 0)"
    requirement: "PROP-05"
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-mpv/tests/options.rs#a_second_set_replaces_the_values_of_the_first"
        status: pass
    human_judgment: false
  - id: D3
    description: "A replacement puts back what only the previous set wrote, in first-write order, before the new set; idempotent; atomic against a live change; reports a name with no earlier value"
    requirement: "PROP-05"
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mpv/tests/properties.rs#replacing_the_set_puts_back_what_only_the_previous_set_wrote"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-mpv/tests/properties.rs#a_live_change_and_a_set_replacement_never_interleave"
        status: pass
    human_judgment: false
  - id: D4
    description: "A Use between two mpv themes on the desktop: one engine start per slot, three sources loaded in place, theme set applied with from_working_copy true, false, true"
    requirement: "PROP-02"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_use_between_two_mpv_themes_applies_the_second_themes_set"
        status: pass
    human_judgment: true
    rationale: "The values showing on the picture are the maintainer's check in 04-91 (Use on mpv and libVLC); this plan proves the writes and the log lines only"
duration: 14 min
completed: 2026-12-01
status: complete
---

# Phase 4 Plan 85: A Use between two mpv themes applies the second theme's set Summary

**LoadSource (protocol 17) carries the new theme's working copy and folder, and the running mpv renderer replaces its property set on a Use in place, putting back what the old set changed, without a restart.**

## Performance

- **Duration:** 14 min
- **Started:** 2026-12-01T20:13:54Z
- **Completed:** 2026-12-01T20:27:18Z
- **Tasks:** 2
- **Files modified:** 9

## Accomplishments

- `ToRenderer::LoadSource` gained `properties: Option<String>` and `theme_dir: String` after `settings`; `PROTOCOL_VERSION` is 17 and the version test is `the_protocol_version_is_17_because_load_source_gained_the_working_copy`.
- The service fills both fields in `Fleet::load_slot`, `Fleet::load_source` and the Hello catch-up, which also resends when the stored assignment's properties or folder differ from what the renderer was assigned.
- `Engine::apply_theme_set` (default `Unsupported`) and `MpvEngine::apply_theme_set`: `start_set_reporting` reads the copy, else the theme's own file, else the built-in set; `PropertyApplier::replace_set` applies it. The renderer calls it after `switch_source`; Unsupported is a debug line, any other error a warn with the error only.
- `replace_set` puts back (first-write order) the names the previous set wrote and the new one does not, resets the set's volume to 100 and unmuted, applies the new set in file order and writes the effective volume last, under the applier's one mutex.
- The desktop test passed on the real service with libmpv. Renderer lines (counts only, two slots):

```
slot 0: engine started engine="Mpv"            slot 1: engine started engine="Mpv"
slot 0: theme set applied controls=13 written=17 restored=0 failed=0 refused=0 from_working_copy=true
slot 0: theme set applied controls=13 written=17 restored=0 failed=0 refused=0 from_working_copy=false
slot 0: theme set applied controls=13 written=17 restored=0 failed=0 refused=0 from_working_copy=true
(slot 1 logged the same three lines)
```

## Task Commits

1. **Task 1: Tracer, a second mpv theme's set reaches the running player** - `a11269be` (feat)
2. **Task 2: put back what the previous set changed (TDD)**
   - RED `c5f672a2` (test): four replacement tests failed on `restored: 0`
   - GREEN `8e411fcd` (feat): applier state with first-write order and earlier values
   - Desktop test `baf6061f` (test)

**Plan metadata:** recorded in the docs commit after this file.

## TDD Gate Compliance

RED: `cargo test -p sucrose-engine-mpv --test properties` failed 4 tests on the planned assertions (`restored` 0 instead of 1 or 2, values not put back); the other new tests (idempotency, interleaving, no secret in a report) already held by design and are kept as pins. GREEN: all 67 tests of the file pass. No refactor commit.

## Files Created/Modified

- `crates/sucrose-ipc/src/protocol.rs` - LoadSource fields, version 17, tests
- `crates/sucrose-engine/src/engine.rs` - `apply_theme_set`
- `crates/sucrose-engine-mpv/src/engine.rs` - `apply_theme_set`, `PropertySink::get` for the player
- `crates/sucrose-engine-mpv/src/properties.rs` - `replace_set`, `get`, `restored`, `start_set_reporting`, applier state
- `crates/sucrose-engine-mpv/tests/properties.rs`, `tests/options.rs` - unit and real-libmpv tests
- `apps/sucrose/src/service.rs`, `apps/sucrose/src/render.rs` - sending and applying
- `apps/sucrose/tests/engines.rs` - the desktop test

## Decisions Made

None new (no D-id). Followed D-31 gap 2 route and D-26.

## Deviations from Plan

**1. [Plan wording] The desktop test starts on gap-b and changes gap-a's properties while it is not playing**
- **Found during:** Task 2
- **Issue:** The task text (Use gap-a, change it, Use gap-b, then gap-a) gives two loads and the lines false, true. The must-have says three loads and true, false, true.
- **Fix:** Use gap-b (the start), change gap-a's saturation while gap-b plays (the change touches only the working copy), then Use gap-a, gap-b, gap-a. This gives one start, three `source loaded` and true, false, true.
- **Files modified:** apps/sucrose/tests/engines.rs
- **Commit:** baf6061f

**2. [Plan wording] Two monitors, so two renderer slots**
- **Issue:** The plan says one `engine started` line; with DISPLAY1 and DISPLAY9 attached each of the two slots logs one. The test asserts one start per slot and the same three lines per slot.

**3. [Rule 1 - Bug in my test] The property file key is `PropertyList`**
- **Found during:** Task 1 real-libmpv test; the first run wrote 0 properties because the set JSON had no `PropertyList` wrapper. Fixed in the test before the commit.

**4. [Design detail] Put-back bookkeeping**
- A name is recorded only when its first write took (a refused write changed nothing); a name that was put back is dropped from the record, so a later replacement does not write it again; `volume` is never recorded (the effective volume is written last anyway).

**5. [Test scope] No-secret-in-logs**
- The threat model asks a test that a passwordbox value appears in no log line. The test `a_passwordbox_value_is_in_no_report_of_a_replacement` asserts the value is in no `Applied` report (which feeds the log counts); the log line itself carries only counts and `from_working_copy` by construction, and no tracing capture was added.

**Total deviations:** 5 (2 plan wording, 1 test bug, 2 design/scope notes). **Impact:** none on the goal.

## Line endings

`crates/sucrose-ipc/src/protocol.rs`, `crates/sucrose-engine/src/engine.rs`, `crates/sucrose-engine-mpv/src/engine.rs` and `crates/sucrose-engine-mpv/tests/options.rs` were `w/crlf`; I turned them to LF to edit and restored CRLF before the first commit and after every `cargo fmt` (checked with `git ls-files --eol`: still `w/crlf`). The other five files were `w/lf` and stayed LF. `docs/FEATURES.md` was not touched (no task named a row).

## Issues Encountered

- `service::tests::a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused` failed once inside the first `cargo xtask ci` (a known load-sensitive test); it passed six times alone and the second `cargo xtask ci` run passed (2553 passed, 0 failed).

## Known Stubs

None.

## Requirements

`requirements-completed` is `[]` by the plan: PROP-02 and PROP-05 are completed by 04-91, where the maintainer's Use check on mpv and libVLC lands. Every proof of this plan passed. libVLC and the other engines are 04-86.

## Next Phase Readiness

Ready for 04-86 (libVLC and other engines use `Engine::apply_theme_set`) and the 04-91 maintainer check. `PropertySink::get` and `start_set_reporting` are available to reuse.

## Self-Check: PASSED

All nine files exist; commits `a11269be`, `c5f672a2`, `8e411fcd`, `baf6061f` are ancestors of HEAD; `cargo xtask ci` passed; no Rust Sucrose process is running.

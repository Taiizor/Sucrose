---
phase: 05-m4-product-features
plan: 84
subsystem: platform
tags: [power-override, stay-awake, elevation, powercfg, hklm-record, uac]
requires:
  - phase: 05-76
    provides: sucrose-elevate.exe, ElevatedVerb, run_verb_with, EXIT_* codes, Platform::run_elevated
provides:
  - ElevatedVerb::PowerOverrideAdd and PowerOverrideRemove (power-override-add, power-override-remove)
  - sucrose_platform::power_override pure plan over an OverrideStore (add_recorded, remove_recorded)
  - os_windows WindowsOverrides store (HKLM record, powercfg.exe from GetSystemDirectoryW)
  - service PowerOverrideWorker with an injected elevator, wanted_verb
  - D-065 and the ported Stay awake FEATURES row
affects: [05-90, 05-98]
actuals:
  tokens: 33600
  tasks: 2
  commits: 3
commits: 3
plan_head_before: 2a21e14af29a0b85c4411f08953d34f94d5f5227
plan_head_after: 839ed5a8fa9a6324b5ce6dc61df648c4cb3b7690
tech-stack:
  added: []
  patterns:
    - "pure plan over a store trait, Windows store only in os_windows (same shape as UserinitStore)"
    - "elevator injected into the service worker; only service.rs run passes the real one"
key-files:
  created:
    - crates/sucrose-platform/src/power_override.rs
    - crates/sucrose-platform/src/os_windows/power_override.rs
    - apps/sucrose/src/power_override.rs
  modified:
    - crates/sucrose-platform/src/userinit.rs
    - crates/sucrose-platform/src/os_windows/userinit.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/foundation.rs
    - apps/sucrose-elevate/src/main.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "D-065: the Stay Awake override is carried over (trigger, sucrose.exe name mapping and its wider effect, record key, exact removal)"
requirements-completed: []
coverage:
  - id: D1
    description: "The pure plan writes, records and removes exactly the overrides Sucrose wrote and touches nothing when not elevated"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/power_override.rs#tests (12 tests over a fake store)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The service asks for power-override-add on Stay Awake off and power-override-remove on on, through an injected elevator; a refused prompt keeps the setting and is logged"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/power_override.rs#tests (5 tests over a recording fake elevator)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The real powercfg override and its HKLM record, written after the maintainer's UAC consent, turn the web engines' display requests off"
    verification: []
    human_judgment: true
    rationale: "The real write needs the maintainer's UAC prompt and is the 05-98 step; no test or step of this plan raised a prompt, ran powercfg or wrote HKLM"
duration: 18min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 84: Stay Awake override Summary

**Stay Awake off asks the elevated helper for a recorded powercfg override of sucrose.exe and msedgewebview2.exe, on removes exactly what was recorded, with the elevator injected so no test can raise a prompt.**

## Performance

- **Duration:** 18 min
- **Started:** 2026-12-15T04:57:00Z
- **Completed:** 2026-12-15T05:16:00Z
- **Tasks:** 2 (Task 1 as test, feat; Task 2 as docs)
- **Files modified:** 18

## Accomplishments

- Pure plan (`sucrose_platform::power_override`): add records before it writes, leaves a foreign override alone, writes nothing twice; remove acts only on recorded constant names, keeps a record whose removal failed, drops the key when empty; unelevated touches nothing, not even a read.
- Windows store (`WindowsOverrides`, never constructed in a test): HKLM 64-bit view record under `Software\Sucrose\PowerOverride`, existing overrides read from `...\PowerRequestOverride\Process`, powercfg.exe from `GetSystemDirectoryW` with separate arguments, no shell, no window. `cargo xtask check-imports target/debug/sucrose-elevate.exe` still prints `ok`.
- Service worker: ordered queue, one `power-override` thread only while requests exist, one call site (`wanted_verb` in the Change arm after `host.apply`), logs `power override requested/done/refused/failed`.
- `stay_awake_holds_while_a_wallpaper_plays` (ignored, name kept) sends no Stay Awake change; its third state comes from a second scratch service `stay-awake-off`.
- D-065 (`## D-065` placed directly after D-063; D-064 is left for 05-92 to insert in its numeric place), the FEATURES Stay awake row (still yellow until 05-98), ARCHITECTURE, and two code comments that said the override was not carried over.

## Task Commits

1. **Task 1 RED:** `a5119af0` (test) - failing plan tests (6 of the platform tests, 5 service tests), verbs, reshaped foundation test
2. **Task 1 GREEN:** `ebd26d26` (feat) - plan, Windows store, helper arms, service worker and wiring
3. **Task 2:** `839ed5a8` (docs) - D-065, FEATURES, ARCHITECTURE

**Plan metadata:** the docs(05-84) completion commit that follows this file.

## RED evidence

Run of `cargo test -p sucrose-platform --lib -- power_override::tests userinit::tests` at a5119af0: 8 failed, 22 passed; the failures were assertion failures of `add_writes_and_records_both_names_when_none_exists`, `an_override_sucrose_did_not_write_is_left_alone_and_not_recorded`, `a_second_add_writes_nothing_new`, `remove_takes_away_exactly_the_recorded_overrides`, `remove_with_no_record_changes_nothing`, `add_add_remove_leaves_no_override_and_no_record`, `a_failed_removal_keeps_its_record_so_a_retry_can_finish`, `a_record_of_a_name_that_is_not_ours_is_never_acted_on` against stubs that returned `EXIT_REGISTRY`. Service: 5 failed of 5 against stubs (`wanted_verb` always None, no-op request). The cargo-test log is not one of the formats of `gsd_run check tdd-red-evidence`, so the classifier was not run; the stubs compile, so the failures are on assertions, not on build errors.

## Names later plans rely on

- `sucrose_platform::power_override::{OVERRIDE_PROCESSES, REQUESTS, RECORD_KEY, OverrideStore, OverrideError, add_recorded, remove_recorded, powercfg_arguments}`. `OverrideStore` methods return `Result<_, OverrideError>` (the plan's interface sketch had plain values for `existing` and unit returns; a registry or powercfg failure needs an error to reach `EXIT_REGISTRY`). `add_recorded(elevated, &mut store)` and `remove_recorded(elevated, &mut store)` return an `EXIT_*` code.
- `crate::os_windows::power_override::WindowsOverrides` is `pub(crate)` and unit struct. 05-90's uninstall-machine step needs a call that runs `remove_recorded(is_elevated(), &mut WindowsOverrides)`: today only `run_verb(ElevatedVerb::PowerOverrideRemove)` does that, in the helper. 05-90 can use that verb, or add its own wrapper.
- `ElevatedVerb::{PowerOverrideAdd, PowerOverrideRemove}`, args `power-override-add`, `power-override-remove`.
- Service: `power_override::{PowerOverrideWorker, Elevate, wanted_verb}`; `PowerOverrideWorker::new(Arc<dyn Fn(ElevatedVerb) -> Result<(), ElevateError> + Send + Sync>)` and `request(verb)`; log lines as listed above.
- Test names: `power_override::tests::*` (platform and service), `userinit::tests::userinit_a_power_verb_never_reaches_the_userinit_value`, `tests::the_helper_takes_only_a_closed_verb` (sucrose-elevate).
- Decision: D-065 taken; D-064 stays free for 05-92.

## Decisions Made

D-065 as above. Worth knowing: the record is written before the override (an override of Sucrose's is never left without a record; a failed write takes its record back); remove acts only on the two constant names even if the record key holds others; `WindowsOverrides::clear_override` does not call powercfg for an override that is already gone.

## Deviations from Plan

**1. [Rule 3 - Blocking] Helper test name in the plan's verify.** The verify filters `main::tests::the_helper_takes_only_a_closed_verb`, but a binary crate's test path is `tests::the_helper_takes_only_a_closed_verb`; the filter ran zero tests. Ran `tests::the_helper_takes_only_a_closed_verb` (passes). No code change.

**2. [Rule 3 - Blocking] Verify grep for `... ok` is brittle.** With stderr interleaving (note 4) the line of `remove_takes_away_exactly_the_recorded_overrides` was garbled in the log although the run reported 32 passed, 0 failed. I counted results, not the line.

**3. [Rule 1 - structure] `run_verb_with` transform match.** The plan said the power verbs return `EXIT_REFUSED` before the Userinit store is read; the match moved out of the `apply_with` closure into a `fn` pointer, with an extra test `userinit_a_power_verb_never_reaches_the_userinit_value`.

**4. Extra doc corrections (orchestrator note 13).** `apps/sucrose/src/keep_awake.rs` and `crates/sucrose-platform/src/os_windows/awake.rs` comments and one sentence of `docs/ARCHITECTURE.md` said no power override is involved; corrected in the same plan. `crates/sucrose-platform/tests/userinit.rs` (non-Windows test) lists the four verbs.

**Total deviations:** 4, none changes behavior from the plan.

## What was run and what was only read

- Run: `cargo test -p sucrose-platform --lib` (288 passed), the named platform, helper and service tests, `cargo clippy --workspace --all-targets -- -D warnings` clean, `cargo fmt --all --check` clean, `cargo xtask check-imports target/debug/sucrose-elevate.exe` ok, the 20-run loops of the platform test binary filter (`power_override userinit`) and of `sucrose --bin sucrose -- power_override::tests` (0 failing runs of 20 each), `cargo test -p sucrose --test foundation --no-run` (compiles; `stay_awake_holds_while_a_wallpaper_plays` is listed).
- `cargo xtask ci` and `cargo test --workspace --no-fail-fast` each stopped at one failure of the known load-sensitive `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (portal.rs, exit-wait bound); it passes alone (rerun). Every other binary passed in the no-fail-fast run. This plan sends no Stay Awake change and starts no WebView2 renderer.
- NOT run: `stay_awake_holds_while_a_wallpaper_plays` (ignored, plays a wallpaper on the desktop; 05-98 runs it with the maintainer); the real helper verbs; `WindowsOverrides` (never constructed in a test); anything with UAC, powercfg or HKLM writes. Linux and macOS were not built here: the pure module and the worker use no cfg and the Windows store is in the Windows-only module.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register (T-05-174, -175, -176, -228, -229 handled as planned).

## Issues Encountered

None.

## Self-Check: PASSED

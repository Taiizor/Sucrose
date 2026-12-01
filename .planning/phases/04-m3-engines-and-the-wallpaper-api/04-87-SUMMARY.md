---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 87
subsystem: portal-log-privacy-input-parity-capabilities
tags: [gap-closure, CR-01, CR-02, F6, T-04-105, T-04-115, D-002, D-031, tracing, input-forwarding, capabilities]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-86: D-050, the 04-75 and WR-01 dispositions; HEAD e7bb730b"
provides:
  - "PortalRequest::kind: the variant name without any payload, the only part of a request a log line may print"
  - "Payload-free queue-full, writer-gone and not-connected warn lines in the Portal, with three capture tests"
  - "CR-02 pinned: three should_forward tests and the FEATURES sentence; no rule or default changed"
  - "Capabilities::embed_application is true on Windows"
affects: [04-91, verify-work, phase-4-verification]
plan_head_before: e7bb730bbc7cd08ecfdc54cded53d2b57a98a9c9
plan_head_after: fb1c26b00b547e8bc54a2ca2c2c5ac6792653526
actuals:
  tokens: 10700
  tasks: 3
  commits: 5
tech-stack:
  added: []
  patterns:
    - "A request is logged by its kind() only; a test captures the log through a tracing_subscriber::fmt subscriber writing into a shared buffer and checks the secret in raw, JSON-escaped, \\u-escaped and Debug form"
key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose-portal/src/ipc.rs
    - apps/sucrose-portal/Cargo.toml
    - Cargo.lock
    - crates/sucrose-platform/src/input.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/lib.rs
    - docs/FEATURES.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW-DISPOSITION.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
key-decisions:
  - "PortalRequest::kind is an exhaustive match without a wildcard arm, so a new request variant must be named and no payload can leak through a default"
  - "CR-02 is accepted for legacy parity (the maintainer, 2026-12-01): tests and docs only, should_forward and the defaults are unchanged"
requirements-completed: [PROP-01, TYPE-04, WAPI-07]
coverage:
  - id: D1
    description: "A dropped Portal request (queue full, writer gone, service not connected) logs only the variant name; a passwordbox value never reaches the log (CR-01, T-04-105, T-04-115)"
    requirement: PROP-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/ipc.rs#a_dropped_request_with_a_passwordbox_logs_no_value_when_the_writer_is_gone"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/ipc.rs#a_dropped_request_with_a_passwordbox_logs_no_value_when_the_queue_is_full"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/ipc.rs#a_dropped_request_with_a_passwordbox_logs_no_value_when_the_service_is_not_connected"
        status: pass
    human_judgment: false
  - id: D2
    description: "The legacy interaction model is pinned: Close and Mouse Only forward no key or focus click, Input Desktop keeps keys from pages while another window is in front, the defaults forward a key over the page (CR-02)"
    requirement: TYPE-04
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/input.rs#close_and_only_mouse_never_forward_a_key_or_the_focus_click"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/input.rs#input_desktop_keeps_keys_from_the_page_while_another_window_is_in_front"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/input.rs#the_legacy_defaults_forward_a_key_typed_in_another_window_over_the_page"
        status: pass
    human_judgment: false
  - id: D3
    description: "Capabilities::embed_application is true on Windows and false by default (F6)"
    requirement: TYPE-06
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/os_windows.rs#windows_reports_that_it_can_embed_an_application"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/lib.rs#no_capability_is_claimed_by_default"
        status: pass
    human_judgment: true
    rationale: "TYPE-06 is listed by 04-91, whose unattended U4 reads the service's startup line on the release build"
duration: 10min
completed: 2026-12-01
status: complete
---

# Phase 4 Plan 87: Portal log privacy, legacy input parity and the Application capability Summary

**Dropped Portal requests log only their variant name (a passwordbox value never reaches a log, proved in three forms), the kept legacy input model is pinned by tests and FEATURES, and the Application capability is true on Windows.**

## Performance

- **Duration:** 10 min
- **Started:** 2026-12-01T20:54:55Z
- **Completed:** 2026-12-01T21:05:00Z
- **Tasks:** 3
- **Files modified:** 10

## Accomplishments

- CR-01 / T-04-105 / T-04-115: `PortalRequest::kind()` returns the variant name; the three warn lines of `apps/sucrose-portal/src/ipc.rs` log `request = request.kind()` and no other field. No wire change, no `PORTAL_PROTOCOL_VERSION` bump. Three tests send a `ChangeProperty` with a passwordbox control through each drop path and read the captured log: it names `ChangeProperty` and the drop, holds neither the control text nor the secret (raw, JSON-escaped, `\u`-escaped in lower and upper case hex, Rust Debug, and the Debug of the whole control), and is the same line for an empty, a one-character and a non-ASCII value (letters, quote, backslash). Mutation check: with the three lines turned back into `?request`, all three tests fail.
- CR-02 kept for legacy parity: three tests in `input.rs` (Close and Only Mouse never forward a key or the focus click in any desktop-focus state; Input Desktop forwards no key while another window is in front and does when the desktop is in front; the legacy defaults forward a key over the page while another window is in front). Nothing above the tests module of `input.rs` changed (checked with the plan's cmp against 296fd832). The FEATURES row says it, and the review disposition records CR-01 `fixed` (04-87) and CR-02 `skipped` (accepted for legacy parity), open count 68 to 66.
- F6: `embed_application: true` in `Current::capabilities` on Windows; the field doc names D-049 and says macOS and Linux report false until they have an embedder. The 04-81 F6 entry in deferred-items.md now reads `status: fixed in code (04-87)`.

## Task Commits

1. **Task 1 (tracer): a passwordbox value never reaches the Portal log** - `679ea61c` (fix)
2. **Task 2: CR-02 tests** - `3460564c` (test); **FEATURES sentence and dispositions** - `d30b7437` (docs)
3. **Task 3: F6 capability** - `dc36d67b` (fix); **deferred-items status** - `fb1c26b0` (docs)

**Plan metadata:** the docs commit that carries this SUMMARY.

## Tracer feedback gate

The task's verify (portal and ipc tests, no `?request` left, clippy) re-ran green before Task 2 started. Expansion continued (auto-verifiable `<verify>`, no human check).

## Reader grep for F6

`grep -rn 'embed_application' crates apps xtask --include=*.rs` after the change:

- `crates/sucrose-platform/src/lib.rs:194` the field declaration
- `crates/sucrose-platform/src/lib.rs:608` the new default test
- `crates/sucrose-platform/src/os_windows.rs:82` the Windows setter
- `crates/sucrose-platform/src/os_windows.rs:470` the new Windows test

No reader outside the declaration, the setter and the tests; the service prints the whole struct in its startup line, so only the logged value changes.

## Files Created/Modified

See the front matter. No file was created.

## Decisions Made

None beyond the two in the front matter; no new D-entry (the plan does not call for one).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Struct update left over after the Windows setter**
- **Found during:** Task 3 (clippy)
- **Issue:** with `embed_application` set, `Current::capabilities` names every field of `Capabilities`, so `..Capabilities::default()` trips `clippy::needless_update` under `-D warnings`.
- **Fix:** removed the `..Capabilities::default()` line; the other fields are unchanged.
- **Files modified:** crates/sucrose-platform/src/os_windows.rs
- **Committed in:** dc36d67b

**2. [Plan wording] Task 3 verify filter and the cfg attribute**
- The plan's verify `cargo test ... capabilit` matches only `no_capability_is_claimed_by_default`; the Windows test name has no `capabilit`. Both ran together (`-- capabilit windows_reports_that_it_can_embed_an_application`: 2 passed). `#[cfg(windows)]` was left off the Windows test because `os_windows.rs` is itself compiled on Windows only.
- Task 2's tests pass on arrival, as they pin existing behaviour (the plan's "tdd" marker has no RED to show here).

**Total deviations:** 1 auto-fixed (1 blocking), 2 plan-wording notes. **Impact:** none on scope.

## Issues Encountered

None. `cargo xtask ci` passes: fmt, clippy, tests 2570 passed / 0 failed (2562 before, plus the 8 new tests). No app was started; `tasklist.exe` shows no Sucrose process.

## Line endings

Before: `apps/sucrose-portal/Cargo.toml`, `apps/sucrose-portal/src/ipc.rs`, `crates/sucrose-platform/src/lib.rs` and `docs/FEATURES.md` were `w/crlf`; the rest `w/lf`. After my edits and `cargo fmt` I restored CRLF on those four before their commits (FEATURES.md without touching its last line, which has no line ending) and left the LF files LF (Cargo.lock, portal.rs, input.rs, os_windows.rs, deferred-items.md, 04-REVIEW-DISPOSITION.md). `git ls-files --eol` confirmed it before each commit; each commit's diff shows only the intended lines.

## Known Stubs

None.

## Threat Flags

None. T-04-188 (mitigated, tests), T-04-189 (accepted, maintainer 2026-12-01), T-04-190 (mitigated), T-04-SC (no crate added; `cargo tree -p sucrose-portal -e dev` shows the already-used tracing-subscriber 0.3.23, Cargo.lock gains one dependency edge).

## Requirements

PROP-01, TYPE-04 and WAPI-07 have their last part here (unit tests; case 1 of the Complete rule). TYPE-06 is left to 04-91's unattended U4 on the release startup line.

## Next Phase Readiness

04-88 can start; nothing here blocks it.

## Self-Check: PASSED

All ten files exist, commits 679ea61c, 3460564c, d30b7437, dc36d67b and fb1c26b0 are ancestors of HEAD, and the plan's verify commands pass.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-12-01*

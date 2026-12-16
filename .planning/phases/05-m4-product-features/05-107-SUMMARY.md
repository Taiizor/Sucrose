---
phase: 05-m4-product-features
plan: 107
subsystem: infra
tags: [gpui-pre, gpui-pre-d3d11, gpui-pre-windows, cargo-patch, dxgi, warp, decision]
requires:
  - phase: 05-m4-product-features
    provides: "05-106 fork main 72cf839c (gpui-pre-d3d11 imported then changed; gpui-pre-windows adapter retry) pushed with the recorded 'push onaylandı'"
provides:
  - "[patch.crates-io] gpui-pre, gpui-pre-windows and gpui-pre-d3d11 at one fork rev 72cf839c; Cargo.lock shows all three from that git source"
  - "Guard tests the_gpui_pre_d3d11_adapter_fallback_patch_is_in_use and the_adapter_fallback_patch_check_fails_on_an_unpatched_or_split_lock"
  - "docs/DECISIONS.md D-067, the cargo rule for three crates, the GPUI adapter lesson"
affects: [05-108]
gap_ids: [G-05-11b]
actuals:
  tokens: 4500
  tasks: 2
  commits: 2
plan_head_before: d0879faeae8f1ca98c44d7b4c21a0c528e229902
plan_head_after: f4284b00c65c538714d9c2bf903cdd6ccd53bdca
tech-stack:
  added: []
  patterns: ["D-061 pattern: one repository, one rev, a lock-reading guard test with a synthetic-text checker test"]
key-files:
  created: []
  modified:
    - Cargo.toml
    - Cargo.lock
    - apps/sucrose-portal/src/library/drop.rs
    - .claude/rules/cargo.md
    - docs/DECISIONS.md
    - docs/GPUI.md
key-decisions:
  - "D-067 (next free id after D-066): gpui-pre-d3d11 as a third crate in Taiizor/gpui-pre; the new DXGI/D3D11 unsafe lives in that fork crate, Sucrose's own crates gain none"
requirements-completed: []
coverage:
  - id: D1
    description: "The workspace takes gpui-pre, gpui-pre-windows and gpui-pre-d3d11 from one rev of the fork; Cargo.lock changes only the three sources"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal library::drop::tests::the_gpui_pre_d3d11_adapter_fallback_patch_is_in_use"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal library::drop::tests::the_adapter_fallback_patch_check_fails_on_an_unpatched_or_split_lock"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal library::drop::tests::the_gpui_pre_windows_text_drop_patch_is_in_use"
        status: pass
    human_judgment: false
  - id: D2
    description: "The decision entry D-067, the cargo rule and the GPUI lesson describe the third crate"
    verification:
      - kind: other
        ref: "target/vlog/107-gate2.sh (Task 2 verify) GATE2_OK"
        status: pass
    human_judgment: true
    rationale: "Wording and the claim that the fallback works are judged by the maintainer; the fallback itself is proven only by the Sandbox re-run of UAT test 11 (05-108)"
duration: 20min
completed: 2026-12-16
status: complete
---

# Phase 5 Plan 107: Workspace patch for the adapter fallback Summary

**The workspace builds every GPUI window with the fork's next-adapter and WARP fallback: gpui-pre, gpui-pre-windows and the new gpui-pre-d3d11 patch lines sit at fork rev 72cf839c, guarded by two tests, and D-067 records the third crate.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-12-16T00:49:30Z
- **Completed:** 2026-12-16T01:09:00Z
- **Tasks:** 2
- **Files modified:** 6

## Branch taken

The patch branch. `target/vlog/106-approval.txt` line 1 reads exactly `reply=push onaylandı` (05-106-SUMMARY.md records the same reply). The remote main of Taiizor/gpui-pre read by `git ls-remote` (`GIT_TERMINAL_PROMPT=0 git -c credential.helper=`) is 72cf839c0cf7c71a12e766e862d237bf43e3c50f, equal to `target/vlog/106-pushed-rev.txt`.

## Accomplishments

- Cargo.toml: gpui-pre and gpui-pre-windows moved from 6043e558 to 72cf839c, the new line `gpui-pre-d3d11 = { git = "https://github.com/Taiizor/gpui-pre", rev = "72cf839c..." }` added with a comment naming D-067 and its guard test; the D-059 and D-061 comments extended by a sentence each so they stay true.
- Cargo.lock (diff quoted below): only the rev in the sources of gpui-pre and gpui-pre-windows, and the gpui-pre-d3d11 source (registry to the same git rev) with its checksum line removed. No other package changed version or source. deny.toml unchanged (`git diff --quiet 53a103d2 -- deny.toml` exits 0).
- drop.rs: `adapter_fallback_patch_problem` (the D-061 helpers `patch_line` and `lock_source` reused; the D-061 checker and its two tests untouched) and the two tests below.
- D-067 appended to docs/DECISIONS.md (D-059, D-061 not edited); .claude/rules/cargo.md names the three lines and the re-apply rule; docs/GPUI.md "Versions" and one gotcha bullet (adapter walk, retry, WARP as the floor, how to read it in the log).

Cargo.lock diff of the task commit (`git diff -U0`):

```
-source = "git+https://github.com/Taiizor/gpui-pre?rev=6043e558...#6043e558..."      (gpui-pre)
+source = "git+https://github.com/Taiizor/gpui-pre?rev=72cf839c...#72cf839c..."
-source = "registry+https://github.com/rust-lang/crates.io-index"                   (gpui-pre-d3d11)
-checksum = "12b6dcd2d72f51b62968b5824ffd44bc14ad6de8ee5c4dcf24e35f2d8c72942c"
+source = "git+https://github.com/Taiizor/gpui-pre?rev=72cf839c...#72cf839c..."
-source = "git+https://github.com/Taiizor/gpui-pre?rev=6043e558...#6043e558..."      (gpui-pre-windows)
+source = "git+https://github.com/Taiizor/gpui-pre?rev=72cf839c...#72cf839c..."
```

## Task Commits

1. **Task 1: three patch lines, lock, guard tests** - `4aca8223` (feat)
2. **Task 2: D-067, cargo rule, GPUI lesson** - `f4284b00` (docs)

**Plan metadata:** the docs commit that follows this SUMMARY.

TDD note: the guard test was written first and failed on the unpatched lock (`the_gpui_pre_d3d11_adapter_fallback_patch_is_in_use ... FAILED`, the checker test passed on synthetic text); it was committed together with the patch, so no failing commit exists in history.

## Decision id

D-067 was the next free number (the last entry was D-066 at write time); no earlier gap plan took it.

## Names later plans rely on

- Tests: `library::drop::tests::the_gpui_pre_d3d11_adapter_fallback_patch_is_in_use`, `library::drop::tests::the_adapter_fallback_patch_check_fails_on_an_unpatched_or_split_lock`; private helper `adapter_fallback_patch_problem` in `apps/sucrose-portal/src/library/drop.rs`.
- Fork rev for all three crates: `72cf839c0cf7c71a12e766e862d237bf43e3c50f`. WARN literal "trying the next adapter" (05-106) is in every build now: 05-108 greps the built Portal and setup for it.
- D-067 in docs/DECISIONS.md names where the Sandbox cost is read (/gsd-verify-work 5, docs/MEASUREMENTS.md); that measurement is NOT yet recorded.
- Scratch (not committed): `target/vlog/107-*` (remote-main, red, build, 1.log, clippy, clippy-ws, ws.log, entry, gate1.sh, gate2.sh).

## Deviations from Plan

None - plan executed exactly as written. Two small additions inside scope: the D-059 and D-061 comments in Cargo.toml each gained a sentence (note 13: they would otherwise say the crates differ only by one change), and the plan's verify command was run from a script file (`target/vlog/107-gate1.sh`, same checks) instead of inline.

## Issues Encountered

None. The first build after the patch took 2 min 37 s (`cargo build -p sucrose-portal`); no os error 1455 and no network failure.

## What was run and what was only read

Run: the two new tests (first RED, then ok), the D-059 and D-061 guards (ok at the new rev; 4 of 4 exact tests passed, `target/vlog/107-1.log`); Task 1 gate script GATE_OK and Task 2 gate script GATE2_OK; `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --no-fail-fast -j 4`: 4224 passed, 0 failed (4222 before plus the two new tests; `target/vlog/107-ws.log`). Not run: no window was opened, no app started, no Sandbox, no FFI loop (the plan adds no Sucrose FFI); the retry itself is only compiled and proven by 05-106's probe, the real proof is the Sandbox re-run (05-108). `cargo deny` not run (known unrelated advisories; deny.toml untouched).

## Threat Flags

None. The only new trust surface is the fork rev already accepted in the plan's threat model (T-05-299, T-05-SC).

## Known Stubs

None.

## Next Phase Readiness

05-108 prepares the Sandbox re-run of UAT test 11; G-05-11b stays open until that run shows a window opening after a failed adapter.

## Self-Check: PASSED

- Commits 4aca8223 and f4284b00 are ancestors of HEAD; files modified exist; Cargo.toml has the `gpui-pre-d3d11 = { git = "https://github.com/Taiizor/gpui-pre"` line.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-16*

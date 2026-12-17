---
phase: 05-m4-product-features
plan: 121
subsystem: tooling
tags: [sandbox, xtask, lock-screen, docs, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-113/05-114 early trial generator and its lessons, 05-109..05-120 the feature"
provides:
  - "cargo xtask sandbox --trial round-f --packages <dir> --library <dir>: the final lock screen Sandbox trial (steps F1..F8 of 05-122)"
  - "The lock screen documented as built in FEATURES, ARCHITECTURE and docs/legacy/lock-screen.md"
affects: [05-122]
actuals:
  tokens: 42000
  tasks: 2
  commits: 2
plan_head_before: b33d8212a8046aeae0fa5cd1c6a15b482d355089
plan_head_after: b9849356dc6118af34e86e6d80226fe5f2b957d4
tech-stack:
  added: []
  patterns: ["step files with literal paths, exit codes compared as text, ISO times written by PowerShell", "shared step helpers (prep_check_and_password, lock_waits, provider_markers, events_and_wer) used by the early and the final trial"]
key-files:
  created: []
  modified: [xtask/src/sandbox.rs, docs/FEATURES.md, docs/ARCHITECTURE.md, docs/legacy/lock-screen.md]
key-decisions:
  - "The final trial's .wsb has networking on: the setup installs the VC++ runtime by downloading Microsoft's installer and the Sandbox has none (05-114)"
  - "No new docs/DECISIONS.md entry (D-069 stays the last): nothing here is a new decision"
requirements-completed: []
coverage:
  - id: D1
    description: "The final trial is generated from a package and a scratch library, nothing opened"
    requirement: DESK-10
    verification:
      - kind: unit
        ref: "xtask sandbox::tests::{the_round_f_layout_has_the_files_05_122_uses, the_round_f_steps_record_before_every_lock_and_lock_only_inside_the_sandbox, the_round_f_still_step_writes_the_not_found_status_only_after_a_prompt, the_round_f_trial_needs_the_three_themes_and_the_installer, the_round_f_wsb_has_networking_on_and_a_read_only_payload, the_round_f_arguments_name_the_packages_and_the_library, the_trial_sampler_writes_the_cpu_time_with_the_invariant_culture}"
        status: pass
    human_judgment: false
  - id: D2
    description: "The step files run correctly inside Windows Sandbox"
    verification: []
    human_judgment: true
    rationale: "The step files were reviewed as text only; running them is 05-122's checkpoint"
  - id: D3
    description: "FEATURES, ARCHITECTURE and the legacy file describe the lock screen as built"
    verification:
      - kind: other
        ref: "the task 2 grep command (row has D-069 and Apply to Lock Screen, ARCHITECTURE has both capabilities, legacy file has D-069, no 'Lock Screen follows in Round F')"
        status: pass
    human_judgment: true
    rationale: "Prose accuracy needs a reader"
duration: 22 min
completed: 2026-12-17
status: complete
---

# Phase 5 Plan 121: The final Round F Sandbox trial and the lock screen docs Summary

**`cargo xtask sandbox --trial round-f` writes the final Windows Sandbox trial (installer, scratch library, nine step files, networking-on .wsb) from a package and a scratch library, and FEATURES, ARCHITECTURE and the legacy file now describe the lock screen as built.**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-17T01:48Z
- **Completed:** 2026-12-17T02:11Z
- **Tasks:** 2
- **Files modified:** 4

## Accomplishments

- **Task 1 (tracer):** `--trial round-f --packages <dir> --library <dir>` (the other trials unchanged). The payload is `rust\<x64 installer>`, `library\Setting\Sucrose.json` and `library\Library\...` (the three themes), `tools\xtask.exe`, `SHA256SUMS.txt` (every payload file), `steps\` with the nine files and an empty `out\`. Each missing piece is a named error and nothing is written before all are there. The installer and `xtask.exe` (the two programs a step runs before the setup installs VC++) go through the 33511f6e import check.
- **Task 2:** the FEATURES row (status left ⬜), the ARCHITECTURE "Lock screen" section (data flow, the two capabilities, the files and their writers, how the DLL ends a session through the probe, the 10 ms tick and the `WM_DESTROY` hook) and the legacy file's Rust port note.
- **Static review** (the 05-99 and 05-114 practice): the trial was generated once from fake inputs into `target/vlog/round-f-review`, every step file and the .wsb were read as the maintainer will run them, then the folder was removed. It found two defects (below).
- **What was run:** `cargo fmt`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo test -p xtask -- sandbox::tests` (31 passed, the five named tests of the plan ok, 05-113's early test included), `cargo xtask ci` (fmt and clippy passed; its `cargo test --workspace` failed on two known load-sensitive tests of `apps/sucrose/tests/portal.rs`, both pass alone), then `cargo test --workspace --no-fail-fast -j 4`: **4448 passed, 0 failed** (4441 before, 7 new). **What was only read:** the generated step files and the .wsb (never run or opened), the claims in the docs (read from the SUMMARYs of 05-109..05-120 and D-068/D-069, not re-measured). The ci import-check stage after the tests did not run (the first command stopped at the failed test); nothing it checks changed. No COM, shell, registry, process or pipe code was added, so the 20-run loop of note 4 does not apply.

## Task Commits

1. **Task 1: the final trial generator** - `c120e695` (feat)
2. **Task 2: the docs** - `b9849356` (docs)

**Plan metadata:** the commit that carries this file. `commits: 2` is measured (`git rev-list --count b33d8212..HEAD` before the SUMMARY commit).

## Files Created/Modified

- `xtask/src/sandbox.rs` - the round-f trial, shared step helpers, 7 new tests
- `docs/FEATURES.md` - the Lock screen wallpaper row
- `docs/ARCHITECTURE.md` - the Lock screen section, a bullet under Data and paths, the round-f trial in the xtask line
- `docs/legacy/lock-screen.md` - the Rust port note

## Decisions Made

- The step files judge only exit codes (`set RC=%ERRORLEVEL%`, `if not "%RC%"=="0"`), never words (the Sandbox is Turkish). A step needs step 1 to have written `done` (`findstr /x /c:"done"`), so a failed install stops the lock steps.
- Step 1 does not need `xtask.exe` to work (its `lockscreen status` is a report only); the early trial stopped when it failed.
- Step times are written as ISO 8601 with the offset by PowerShell, the same form as the sampler's, so 05-122 can cut samples by `locked-at` and `unlocked-at`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The round-f .wsb has networking on (the plan said off)**
- **Found during:** Task 1 (orchestrator note; confirmed in `apps/sucrose-setup/src/prereq.rs` and `xtask/src/package.rs`)
- **Issue:** `sucrose.exe` and the Portal import VCRUNTIME140; only the setup is built with the static runtime, and it installs the VC++ Redistributable by downloading Microsoft's installer. With networking off F1 cannot finish.
- **Fix:** `trial_wsb(networking, ...)`; the final trial uses `Enable`, the early trial's `early_wsb` stays `Disable`. The payload stays read-only, `out` writable, no LogonCommand. The plan's test that pinned "networking off" is replaced by `the_round_f_wsb_has_networking_on_and_a_read_only_payload`.
- **Files modified:** xtask/src/sandbox.rs
- **Committed in:** c120e695

**2. [Rule 1 - Bug] The scratch library's location pointed at the host**
- **Found during:** Task 1 static review
- **Issue:** `synth-library` writes the absolute host path of the library into `Library.Location`; copied into the Sandbox it names a folder that does not exist there.
- **Fix:** step 1 pins `Library.Location` to `%APPDATA%\Sucrose\Library` of the Sandbox user (with the privacy keys, which it also pins after the copy) before the install.
- **Committed in:** c120e695

**3. [Rule 1 - Bug] The trial sampler wrote the CPU time with the Sandbox's culture**
- **Found during:** Task 1 (05-114's measurement note)
- **Issue:** a decimal comma split each CSV row into seven fields.
- **Fix:** `TRIAL_SAMPLER` writes the CPU seconds with the invariant culture (the early trial shares the constant; test `the_trial_sampler_writes_the_cpu_time_with_the_invariant_culture`).
- **Committed in:** c120e695

**4. [Plan note] The FEATURES verify's "follows in Round F" count was already 0**
- 05-117 had already replaced that sentence in the card menu row (it says the Lock Screen item is in); Task 2 left that row alone.

**5. [Refactor, no behavior change]** the early trial's step builders now call shared helpers (`step_header`, `prep_check_and_password`, `prep_labels`, `lock_waits`, `provider_markers`, `events_and_wer`, `trial_wsb`); the text they generate is identical (the early tests pass unchanged).

---

**Total deviations:** 3 auto-fixed (1 blocking, 2 bugs), 1 plan note, 1 refactor.
**Impact on plan:** none on scope; the networking change is what lets F1 finish.

## Issues Encountered

- `cargo xtask ci`'s workspace test run failed once on `the_setup_close_waits_for_the_portal_process_not_for_its_connection` and `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (the known load-sensitive tests). Both passed alone (`target/vlog/121-portal-rerun.log`) and the whole workspace passed on the `--no-fail-fast` run (`target/vlog/121-ws.log`).

## Names later plans rely on

- Command: `cargo xtask sandbox --trial round-f --packages <dir> --library <dir>` (writes `target/sandbox/round-f/`: `round-f.wsb`, `payload\`, an empty `out\`); `generate_final(packages, library, xtask_exe, root)`, `final_steps`, `trial_wsb`.
- Payload: `rust\<installer>`, `library\Setting\Sucrose.json`, `library\Library\{video-file,tone-video,gif-anim}\...`, `tools\xtask.exe`, `SHA256SUMS.txt`; steps `1-prep.cmd`, `2-lock.cmd`, `3-lock.cmd`, `4-lock.cmd`, `5-lock.cmd`, `6-still.cmd`, `6-lock.cmd`, `7-uninstall.cmd`, `8-record.cmd`.
- Files in `out\<n>\`: every step `started.txt`, `ended.txt`, `done.txt` (first line `done` or `failed`, then `exit code N`, then the time; last thing written; 6-still uses `still-started.txt`, `still-ended.txt`, `still.txt`). Lock steps 2..6: `apply-provider-class-present.txt`, `apply-provider-list-present.txt`, `apply-folder-present.txt`, `Config-before.json`, `Status-before.json`, `Log\*.log` (the service log before the lock), `apply-recorded.txt`, `log-before.txt` (byte count, CR LF after it), `locked-at.txt`, `logonui-start-seconds.txt`, `logonui-end-seconds.txt`, `unlocked-at.txt`, `lock-failed.txt`, `unlock-failed.txt`, `folder-absent.txt`, `provider-class-present.txt`, `provider-list-present.txt`, `provider-checked.txt`, and the copies `LockScreen.log`, `Status.json`, `Config.json`. Step 1: `hash-check.txt`, `net-user.txt`, `net-user-exit.txt`, `status-before.txt`, `status-exit.txt`, `copy-library.txt`, `copy-exit.txt`, `sucrose-json-before.txt`, `sucrose-json-after.txt`, `install-started.txt`, `install-exit.txt`, `processes.txt`, `service-started-by-step.txt` (only when the step had to start the service). Step 6-still: `still-status-before.json`, `still-exit.txt`, `still-status-after.json`. Step 7: `exitcode.txt`, `uninstall-exitcode.txt`, `uninstall-copy-waited.txt`, `folders-after.txt`, `folder.txt`, `uninstall-entry.txt`, `Log\*.log`, the apply and provider markers. Step 8: `provider-class.txt`, `provider-list.txt`, `folder.txt`, `status-after.txt`, `application-events.txt`, `wer-folders.txt`, `picture-files.txt`, `Picture\`, `Log\`, the copies of the log, status, config and guard.
- The sampler: `C:\Out\sampler.csv` (`time,pid,name,working_set,private_bytes,cpu_seconds`, ISO time, invariant numbers), started by step 1, stopped by step 8.
- The Sandbox password stays `Sucrose-F1!` for `WDAGUtilityAccount`.

## Known Stubs

None.

## Threat Flags

None: the generated step files are text under `target/`, never run here; the still-image status write exists only in `6-still.cmd` inside one elevated call (T-05-334), and no package was added to `Cargo.lock` (T-05-SC).

## User Setup Required

None.

## Next Phase Readiness

05-122 generates the real trial (`cargo xtask package`, `synth-library --media-fixtures --video-file ... --select video-file`, then this command), prepares the ready gate and relays the steps. Two things to watch in its checks: `log-before.txt` holds a CR LF (the K1 rule already strips non-digits), and the Sandbox's decimal comma no longer affects `sampler.csv`.

## Self-Check: PASSED

- `xtask/src/sandbox.rs`, `docs/FEATURES.md`, `docs/ARCHITECTURE.md`, `docs/legacy/lock-screen.md` exist; commits `c120e695` and `b9849356` are ancestors of HEAD; the task 1 and task 2 verify commands pass; `git ls-files --eol` shows `w/lf` for every touched file.

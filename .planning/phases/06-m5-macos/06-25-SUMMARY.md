---
phase: 06-m5-macos
plan: 25
subsystem: testing
tags: [macos, app-bundle, smappservice, launchagent, finder, desktop-picture, dirhelper, ci, runner]

requires:
  - phase: 06-22
    provides: "cargo xtask app-bundle, reopen handling (D-078)"
  - phase: 06-23
    provides: "the login item and the LaunchAgent file (D-079)"
  - phase: 06-24
    provides: "the endpoint keeper (D-080) and the picture review fixes"
  - phase: 06-18
    provides: "Hide desktop icons (D-076) and, with 06-19/06-20, the OS picture (D-077)"
provides:
  - "apps/sucrose/tests/macos_app.rs: six end-to-end tests of Sucrose.app on the hosted Macs, ad hoc and self-signed"
  - "AppUnderTest in apps/sucrose/tests/common/macos.rs"
  - "a check that replaces a login item launchd never starts with the LaunchAgent file (does not yet hold on the hosted Intel images)"
  - "06-REAL-MAC.md rows RM-35 to RM-58"
affects: [06-29, "/gsd-debug before push 5", Round E installer and uninstaller, real-Mac session, /gsd-verify-work]

actuals:
  tokens: 91400
  tasks: 3
  commits: 23

commits: 23
plan_head_before: d2b1eead4fe8d91f745f4cbe72dec15270bde1a1
plan_head_after: c8429bfe270b76aca93c7b4c90e1cd48261b29a1

tech-stack:
  added: []
  patterns:
    - "A macOS app test works on the installed bundle and the runner's real home folder, is #[ignore]d and refuses to run without CI=true and SUCROSE_APP_TEST=1"
    - "A runner step builds a bundle below RUNNER_TEMP, never below target/: rust-cache restores folder trees without their files"
    - "A product that asks the OS to register something proves that it took effect (LoginCheck) instead of trusting the status"

key-files:
  created:
    - apps/sucrose/tests/macos_app.rs
  modified:
    - apps/sucrose/tests/common/macos.rs
    - .github/workflows/rust.yml
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/startup.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/os_wallpaper.rs
    - crates/sucrose-platform/src/login_mac.rs
    - crates/sucrose-platform/src/os_macos/login_item.rs
    - crates/sucrose-platform/src/picture_mac.rs
    - crates/sucrose-platform/src/autostart.rs
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-ipc/src/unix.rs
    - xtask/src/app_bundle.rs
    - docs/FEATURES.md
    - docs/DECISIONS.md
    - docs/MEASUREMENTS.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "A newly registered login item that macOS calls enabled and does not start within 30 s is replaced by the LaunchAgent file (D-079 addendum (e)); on the hosted Intel images the replacement is undone by the next service, open for /gsd-debug"
  - "The Startup cell of FEATURES.md is partial on macOS until both login item defects are fixed"
  - "A restore gives back a person's own .heic or .heif picture; only the Portal's question keeps the broad rule (D-077 addendum)"
  - "No new decision number was taken: dated addenda to D-076, D-077, D-078 and D-079 only; D-080 stays the last entry"

requirements-completed: []

coverage:
  - id: D1
    description: "Opening Sucrose.app gives one service without a Dock icon and the Portal, data under Application Support; a second opening gives no second service"
    requirement: "MAC-04"
    verification:
      - kind: e2e
        ref: "CI run 51390517975, macos_app.rs#opening_the_app_starts_one_service_and_the_portal and #opening_it_again_brings_the_portal_forward, three macOS legs"
        status: pass
    human_judgment: false
  - id: D2
    description: "Normal startup leaves exactly one entry that starts Sucrose, and turning it off removes it, ad hoc and self-signed"
    requirement: "MAC-04"
    verification:
      - kind: e2e
        ref: "CI run 51390517975, macos_app.rs#normal_startup_leaves_one_entry_and_no_second_sucrose (pass on macos-latest, fail on both Intel legs)"
        status: fail
    human_judgment: true
    rationale: "Two open defects on the Intel images, to /gsd-debug; a real login only a real Mac shows"
  - id: D3
    description: "Hidden desktop icons come back on toggle, quit, SIGTERM and after a kill"
    requirement: "MAC-01"
    verification:
      - kind: e2e
        ref: "CI run 51390517975, macos_app.rs#hidden_icons_come_back_on_toggle_quit_and_after_a_kill, three macOS legs"
        status: pass
    human_judgment: false
  - id: D4
    description: "Background Image shows a copy from Desktop/ and gives the earlier picture back, also after a kill"
    requirement: "MAC-01"
    verification:
      - kind: e2e
        ref: "CI run 51390517975, macos_app.rs#the_desktop_picture_is_set_and_comes_back_after_a_kill (macos-latest, macos-15-intel)"
        status: pass
      - kind: e2e
        ref: "the same test on macos-26-intel: 'not proven here', the image takes no desktop picture"
        status: unknown
    human_judgment: true
    rationale: "Not proven on one image; several Spaces and Aerial pictures only on a real Mac"
  - id: D5
    description: "The service stays reachable after the system's temporary folder cleaning"
    requirement: "MAC-04"
    verification:
      - kind: e2e
        ref: "CI run 51390517975, macos_app.rs#the_temp_cleaning_leaves_the_service_reachable, three macOS legs"
        status: pass
    human_judgment: false
  - id: D6
    description: "The pictures of the Portal window, the menu bar icon, the hidden icons and the desktop picture"
    verification: []
    human_judgment: true
    rationale: "Looked at by the maintainer at the end of the round (backstop truth of the plan)"

duration: 3h 57m
completed: 2026-12-23
status: complete
---

# Phase 6 Plan 25: Sucrose.app end to end on the hosted Macs Summary

**Sucrose.app is opened, reopened, hides icons, sets the desktop picture and survives temp cleaning on the hosted Macs; starting at login is proven on Apple Silicon only, and both Intel legs end with two open defects**

## Performance

- **Duration:** 3h 57m, CI waits included
- **Started:** 2026-12-23T14:16:00Z
- **Completed:** 2026-12-23T18:13:00Z
- **Tasks:** 3
- **Files changed:** 27 (before this file and the planning state)
- **Pushes:** Round B push 4 and its two repeats, by the orchestrator (the second repeat was started by the maintainer's own push of the same commit). No executor pushed.

## Result of the last run

CI run 51390517975, commit `7a369230`, conclusion **failure**. fmt, deny, both Ubuntu jobs, the three Windows jobs and check (macos-latest, aarch64) succeeded; check (macos-15-intel, x86_64) and check (macos-26-intel, x86_64) failed, in "macOS app tests (Round B)" and "macOS login item, self-signed (Round B)", on one test only. Test counts over each macOS log: macos-latest 4541 passed, 0 failed, 111 ignored; macos-15-intel and macos-26-intel 4539 passed, 2 failed, 111 ignored (the startup test with each signature).

| Test (`macos_app.rs`) | macos-latest (26.7.3 arm64) | macos-15-intel (15.8.3) | macos-26-intel (26.7.3) |
|---|---|---|---|
| opening_the_app_starts_one_service_and_the_portal | pass | pass | pass |
| opening_it_again_brings_the_portal_forward | pass | pass | pass |
| hidden_icons_come_back_on_toggle_quit_and_after_a_kill | pass | pass | pass |
| the_desktop_picture_is_set_and_comes_back_after_a_kill | pass | pass | not proven here |
| normal_startup_..., ad hoc | pass, entry=bundled | **FAIL**, entry=file | **FAIL**, entry=file |
| normal_startup_..., self-signed | pass, entry=bundled | **FAIL**, entry=file | **FAIL**, entry=file |
| the_temp_cleaning_leaves_the_service_reachable | pass | pass | pass |

`macos-26-intel` takes no desktop picture at all, in an unlocked session too (`this image does not take a desktop picture ... session locked=no`), so the locked session of the probe was not the cause.

## Not proven (flagged for /gsd-debug; Complete rule case 2)

Verbatim from the job logs of both Intel legs:

- `macos app: login item case=fell-back-to-file`
- `macos app: login item signature=adhoc entry=file disabled_by_os=false status=Enabled` (and `signature=selfsigned`)
- `macos app: FAILED normal_startup_leaves_one_entry_and_no_second_sucrose: the next service removed the LaunchAgent file`
- macos-26-intel, ad hoc, also: `macos app: FAILED normal_startup_leaves_one_entry_and_no_second_sucrose: the answer to startup off: Some(StartupInfo { mode: Normal, entry_present: true, disabled_by_os: false, legacy_entry: false, refusal: None })`
- `launchctl print` of the bundled job: `job state = spawn failed`, `last exit code = 78: EX_CONFIG`, `properties = partial import | runatload | abandon process group | resolve program | has LWCR | tle system`
- `backgroundtaskmanagementd`: `effectiveDisposition: FATAL ERROR - fullPath is nil, container=(null)`

**Two defects are open.**

1. **launchd cannot start the bundled item on the Intel images.** Cause unknown. In run 51370611473 it DID start on macos-15-intel with both signatures (`last exit code = 0`), with the same runner image version. Between the two runs the test came to move the bundle into `/Applications` instead of copying it, and the program changed; the bundle's LaunchAgent plist did not. Whether either matters is not known.
2. **After the fallback the file is removed again.** `SMAppService` still answers enabled after the unregister (perhaps for the file of the same label, not proven). `login_mac::plan_repair` removes a file beside a registered item before it looks at the stand-in mark or `--from-login`; the service log of the start the file made says `start at login: the file beside the login item inside the app was removed`. So D-079 (f) does not hold and startup is lost. In the same logs, turning startup off then logs `login item failed: SMAppServiceErrorDomain 144`.

### The Task 3 verify command

It exits 1 on this record, as it must. Its checks, run one by one so that each shows:

```
job not success: check (macos-15-intel, x86_64)
job not success: check (macos-26-intel, x86_64)
missing: macos-15-intel normal_startup_leaves_one_entry_and_no_second_sucrose
missing: macos-26-intel normal_startup_leaves_one_entry_and_no_second_sucrose
missing: macos-26-intel the_desktop_picture_is_set_and_comes_back_after_a_kill
```

All six login item lines (three legs, two signatures) are there. The record is `target/vlog/06-25-ci.txt` with its copy `06-25-ci-51390517975.txt` (not committed). Only the last run has a record file; the logs of the earlier runs 51362593716 and 51370611473 are under `target/macos-ci/`.

### Addendum 2026-12-24 (debug session macos-start-at-login-fails)

- **Defect 2 is fixed and proven** on macos-latest, macos-15-intel and macos-26-intel in run 51434798707 (commit `3591f3b6`): the item and the file have labels of their own (`88604c53`), a marked file stays (`2d26f3eb`), and an item turned on again after a login start is checked (`37423c13`). The new test `a_login_item_that_starts_nothing_gives_way_to_the_file` forces the fallback in every CI run.
- **Defect 1 stays open and is watched** (the maintainer's decision). It did not occur in run 51416069991 and came back once in run 51434798707 on macos-15-intel; the file carried start at login there. Cause not known.
- Run 51434798707 is red on macos-15-intel only by `upload_refuses_what_the_server_refuses` of `sucrose-http`, which has nothing to do with this plan (deferred-items.md).
- The table and the text around this addendum describe run 51390517975 and are left as they were. MAC-01 and MAC-04 are still decided by 06-29.

## D-50 answered for macOS 15 and 26

No image refused the registration of a self-signed or an ad hoc bundle: `SMAppService` answered enabled everywhere.

| macOS | Self-signed bundle |
|---|---|
| 26.7.3, Apple Silicon (macos-latest) | accepted and started by launchd; the item stays, no file |
| 15.8.3, Intel (macos-15-intel) | accepted; started in run 51370611473; not started in run 51390517975, where the file was written (and then removed, defect 2) |
| 26.7.3, Intel (macos-26-intel) | accepted and never started (both runs); the file was written in run 51390517975 (and then removed) |

## What the runner lines prove

| From | Claim | Result |
|---|---|---|
| 06-18 | Finder preference write and restart, SIGTERM quit, value kept after a kill | proven, three legs |
| 06-20 | The quit waits for Finder | proven, three legs |
| 06-19, 06-20, 06-24 | Picture set, read back, restored, also after a kill | proven on macos-latest and macos-15-intel |
| 06-21, 06-23 | Login item registered, `--login` run by launchd | proven on macos-latest; Intel: see "Not proven" |
| 06-21 | Portal tests of the new texts | step "Test" green on the macOS legs |
| 06-22 | Bundle builds, signs and verifies; reopen delivered; libmpv loads from `Frameworks/mpv` | proven, three legs (`macos_main_thread: the app opened again: [Reopen]`, `renderer [..] plays the tone video`) |
| 06-22 | Opening again reaches the Portal | `reopen handled by service`, Portal closed and open |
| 06-23 | A detached child has its own session | proven, three legs |
| 06-24 | Endpoint times renewed, lost socket bound again, cleaning job | proven, three legs |
| 06-25 | GPUI starts on the paravirtual GPU | `portal: window shown` in every start |

Start times (open to service start / to Portal connected): 86/298, 91/297 and 119/416 ms. Finder restart requests: 363 to 3215 ms (MEASUREMENTS.md, "macOS app start (06-25)").

## Task Commits

| Commit | Message |
|---|---|
| `4ec4bd6b` | fix(06-23): retry a refused login item and go back to it at a later start |
| `fc0c5ece` | fix(06-23): register nothing on a scratch data folder, keep another copy's entry |
| `2dee4bde` | fix(06-23): wait for the Portals the service started |
| `4d80984a` | test(06-25): open Sucrose.app on the macOS runners the way a person does |
| `9f3b27d9` | test(06-25): prove startup, icons, picture and temp cleaning from Sucrose.app |
| `d646fcb6` | docs(06-25): note three open points of the macOS desktop and startup paths |
| `21a69ca4` | test(06-25): collect the crash reports of the app test and its fixture |
| `3ce93bee` | test(06-25): require the exit to wait for Finder to be put back |
| `7081f28c` | fix(06-19): give back a person's own HEIC desktop picture |
| `e53a5a31` | fix(06-24): keep a rebound socket when its times cannot be renewed |
| `675e0a1e` | fix(06-19): look at a switched Space once more when it showed no copy |
| `0b5eccb2` | test(06-25): survive a picture-less image, a consent dialog and a late -600 |
| `6eb329fb` | fix(06-25): build the app outside the cached folder on the macOS legs |
| `a2b264a7` | test(06-25): wait for the refusal line of a delete before asserting it |
| `0a96c055` | fix(06-25): know the monitors after a start with no theme |
| `1e67302b` | fix(06-10): warn about the Dock icon only when the policy is not Accessory |
| `c4213422` | fix(06-19): report a picture left behind only after a restore |
| `ccce751a` | test(06-25): read the app's start times from the log, refuse the Dock warning |
| `3ffcb637` | fix(06-23): put the LaunchAgent file in place of a login item that never starts |
| `e5e34a0e` | test(06-25): give the software renderer of a slow runner more time |
| `7a369230` | test(06-25): accept the file in place of a dead login item, explain a failure |
| `1be84164` | docs(06-25): record push 4 of the macOS app test |
| `c8429bfe` | docs(06-25): quote the service log for the removed fallback file |

Task 1 is `4d80984a`, Task 2 `9f3b27d9`, Task 3 the two `docs(06-25)` record commits (`1be84164`, `c8429bfe`) and the CI fixes before them.

## Deviations from Plan

### Asked by the orchestrator before Task 1 (findings of a read-only review of 06-22 and 06-23)

1. **[Rule 1] A refused login item is retried and tried again at a later start** (`4ec4bd6b`). The missing retry and way back were confirmed in the code; the refusal right after an unregister was not reproduced.
2. **[Rule 2] Nothing is registered or repaired while `SUCROSE_DATA_DIR` is set; a file is rewritten only when its program is gone** (`fc0c5ece`).
3. **[Rule 1] The Portals the service starts are waited for on Unix** (`2dee4bde`).

### Auto-fixed from reviews and CI runs

4. **[Rule 1] A person's own HEIC picture was never given back** (`7081f28c`): the restore has its own rule; D-077 addendum.
5. **[Rule 1] A rebound socket was removed when its times could not be renewed** (`e53a5a31`).
6. **[Rule 1] One read per Space switch** (`675e0a1e`): one more look a second later; whether macOS answers late is not verified.
7. **[Rule 3] The bundle step failed on a cached folder tree without files** (`6eb329fb`): the bundle is built below `$RUNNER_TEMP/app`, evidence folders are removed first, and `app-bundle` replaces a tree that holds no file.
8. **[Rule 1] A race in a themes test on windows-11-arm** (`a2b264a7`, test only, asked by the orchestrator).
9. **[Rule 1] DESK-09: a service started with no theme knew no monitor after a Per display Use** (`0a96c055`). Windows had the same defect (shared code; the new unit test failed there before the fix). Not run on a Windows desktop. DESK-09 is marked Complete and its real-desktop check had wallpapers already playing: for /gsd-verify-work.
10. **[Rule 1] A false Dock icon warning at every start from the bundle** (`1e67302b`) and **a "picture not back everywhere" line after a successful set** (`c4213422`).
11. **[Rule 1] Both start times were the time of the test's first poll** (`ccce751a`): they come from the service log now. The `238`/`238` of run 51370611473 is not a measurement.
12. **[Rule 2] The product checks its own registration** (`3ffcb637`): `sucrose --login` tells the running service (`Launch::LoginStart`, a new message at the end of the enum; `PORTAL_PROTOCOL_VERSION` stays 19), and an item without a login start in 30 s is replaced by the file. This does not yet hold on the Intel images (defect 2).
13. **[Rule 3] Test-only changes for the runners** (`21a69ca4`, `3ce93bee`, `0b5eccb2`, `e5e34a0e`, `7a369230`): crash reports, the wait for Finder, an image that takes no picture, a time limit for tools, a retry of `open`, 60 s for the software renderer, the file accepted as an entry with a full explanation when a login start is missing.

### Differences from the plan text

- The bundle is built below `$RUNNER_TEMP/app` and moved into `/Applications`, not built into `target/app` (the plan's key link says `--out target/app`).
- The app is opened with `open /Applications/Sucrose.app`, not `open -b`, so no other copy can be picked.
- The app test step has a 30 minute limit (plan: 25), the self-signed step 15.
- `macos_fixture` gained `picture get` and `picture set`: a test thread cannot reach AppKit's main thread.
- The test theme's thumbnail is `Preview.gif`, so the picture test also shows where `Cache` lands; the open test does not require `Cache`.
- A missing Portal window fails only the two Portal tests. A reopen with a visible Portal window requires no log line.
- The search outside the data folder prunes `Containers` and `Group Containers` and allows the identifier's preferences, saved state, `Caches` and `HTTPStorages`.
- The cleaning test waits for the old control file to go, not for the `dirhelper` job to end (it stays loaded).
- The FEATURES Startup cell is partial (⚠️) on macOS, not ✅ as the plan says: the record does not carry ✅.
- Beyond the plan's D-079 addendum, D-076 and D-078 got one dated addendum each, because their "not proven yet: push 4" lines had become stale.

**Total deviations:** 13 entries, the three asked fixes included. **Impact:** product fixes in the login item, the picture restore, the endpoint keeper, the monitor list and two log lines; the rest is test and CI.

## Names later plans rely on

No plan name was renamed. New:

- Tests in `apps/sucrose/tests/macos_app.rs` (the six names in the table above); `AppUnderTest`, `wait_seen`, `run_tool`, `bundle_processes` in `tests/common/macos.rs`.
- Variables `SUCROSE_APP_TEST`, `SUCROSE_APP_SIGNATURE`; `SUCROSE_DESKTOP_EVIDENCE` from 06-13.
- rust.yml steps "Build Sucrose.app (Round B)", "macOS app tests (Round B)", "Sign Sucrose.app with a throwaway certificate (Round B)", "macOS login item, self-signed (Round B)", "Collect the macOS app evidence (Round B)", "Upload the macOS app evidence"; artifacts `macos-app-<os>`.
- `Launch::LoginStart`; `startup::LoginCheck`; `sucrose_platform::{login_item_newly_registered, replace_login_item_with_file}` and `sucrose_platform::autostart::{FROM_LOGIN_FLAG, write_stand_in_entry, entry_stands_in}`; the argument `--from-login`.
- `picture_mac::comes_back`; fixture commands `picture get`, `picture set <path>`.
- Real-Mac rows RM-35 to RM-58.

## Verification: what was run and what was only read

- **Run by this continuation:** `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` on Windows (both exit 0); the Task 3 verify command (exit 1, above); the acceptance greps (DESK-09 line 1, "macOS app start (06-25)" 1, 58 real-Mac rows, both test names and both rust.yml texts present).
- **Run by the executor before this one, on `7a369230`, as its returns say:** the Task 1 and Task 2 verify commands (the Linux container clippy included) exit 0; `cargo test -j 4` for `sucrose`, `sucrose-platform`, `sucrose-ipc`, `sucrose-portal`, `sucrose-setup`, `sucrose-engine-mpv` and `xtask`: 3546 passed, 0 failed; clippy of `sucrose-platform` and `sucrose-ipc` for both Apple targets.
- **Not run:** `cargo test --workspace` as one command (the orchestrator's gate), `cargo deny`, anything on macOS on this machine.
- **Only read:** the job logs and the service logs of the artifacts. This continuation did not look at the screenshots.
- No Sucrose app was started on the maintainer's machine outside the test processes. `Cargo.lock` stays at 977 packages.

## Issues Encountered

- WARN lines of the last run's app logs, no ERROR was found among them: the two login item defects; `a renderer did not leave in time, stopping it` once (macos-15-intel, picture test); "No theme is selected" at starts with nothing selected; libmpv software renderer, desynchronisation and underrun lines on runners without a GPU; `portal_link` "cannot send" and "does not keep up" lines from the test's own short-lived client (as read for run 51370611473); two font lines of the gpui libraries at every Portal start (deferred-items).
- A context monitor hook wrote "context exhaustion at 75%" into STATE.md's session fields while this continuation ran; the session record below replaces it.

## Known Stubs

None.

## Threat Flags

| Flag | File | Description |
|------|------|-------------|
| threat_flag: ipc message | crates/sucrose-ipc/src/portal.rs | `Launch::LoginStart` on the user-only launcher endpoint: a program of the same user could send it and so keep the service from replacing a dead login item. It changes nothing else. |

## Next Phase Readiness

- **/gsd-debug first** (the two defects), then push 5 (06-29) proves the fix. 06-26 to 06-28 do not depend on it.
- MAC-01 and MAC-04 stay out of `requirements-completed`: only 06-29 decides them. REQUIREMENTS.md is unchanged.
- The pictures for the end of the round: `target/macos-ci/51390517975/macos-app-<leg>/`.
- Not proven by any runner: what 06-REAL-MAC.md lists.

## Self-Check: PASSED

The files named above exist, the 23 commits of the plan are ancestors of HEAD, and the grep criteria hold. The plan's own Task 3 verify does not pass (see "Not proven"); that is the recorded result of the run, not a missing piece of this plan.

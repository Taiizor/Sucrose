---
phase: 06-m5-macos
plan: 61
subsystem: platform
tags: [macos, rust, tcc, system-audio, permissions, portal-protocol, info-plist, localization]

requires:
  - phase: 06-m5-macos
    provides: "06-60's system audio tap (AudioCapture::start returns at once, audio_silent_with); 06-54's d_preflight_live, d_tap_writeback, d_tap_denied, d_responsible, d_panes and d_lproj"
provides:
  - "Permission and PermissionState in sucrose-platform, read and asked on macOS through TCCAccessPreflight and TCCAccessRequest"
  - "AudioGate: one question per process when a page first listens, no capture while it is open or refused"
  - "PortalEvent::Permissions with the cause SystemAudioDenied, PortalRequest::ReadPermissions, Portal protocol 21"
  - "xtask/locales/infoplist.yml and the 25 InfoPlist.strings of Sucrose.app (English text only so far)"
affects: [06-62, 06-63, 06-67, 06-68, 06-70, 06-72, 06-75]

actuals:
  tokens: 21900
  tasks: 2
  commits: 6

tech-stack:
  added: []
  patterns:
    - "A permission source of two closures (state, request), so every test hands in a fake and no test asks the OS"
    - "An answer from another thread is one atomic value the next reading takes; nothing waits for it"

key-files:
  created:
    - crates/sucrose-platform/src/permission.rs
    - crates/sucrose-platform/src/os_macos/permission.rs
    - apps/sucrose/src/permissions.rs
    - xtask/locales/infoplist.yml
  modified:
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos.rs
    - apps/sucrose/src/data_hub.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/main.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose-portal/src/app.rs
    - xtask/src/app_bundle.rs
    - xtask/src/localize.rs
    - .github/workflows/rust.yml
    - docs/ARCHITECTURE.md

key-decisions:
  - "No second look: d_tap_writeback is `same` on the four images, so a permission given in System Settings counts after Sucrose is opened again (D-64 (11)); no tap is ever built while the permission is refused"
  - "The state is told after each look at it, not only after a release of the group or a change, so a stray reading behind a release cannot leave the board without it"
  - "TCC's Boolean is read as a byte"

requirements-completed: []

coverage:
  - id: D1
    description: "One question per process when a page first listens; capture only when allowed; a refusal, a taken-back and a given permission, the person's answer against a stale reading, and no answer at all"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/permissions.rs: the_question_is_asked_once_and_only_when_a_page_listens, a_permission_taken_back_ends_the_capture_and_one_given_starts_it, the_persons_answer_stands_until_macos_says_otherwise, no_answer_from_macos_builds_the_tap_and_names_no_cause, a_cause_holds_only_while_a_listening_theme_runs"
        status: pass
    human_judgment: false
  - id: D2
    description: "A refused or unanswered capture gives 128 zeros per channel with the media keys as they are, starts nothing, and an answer on the caller's own stack stops no reading"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/data_hub.rs: a_refusal_gives_silence_and_leaves_the_media_fields, an_allowed_question_starts_the_capture_at_the_next_reading, an_answer_on_the_callers_own_stack_ends_no_reading"
        status: pass
    human_judgment: false
  - id: D3
    description: "The service tells the Portal the causes after its Welcome and at each change, and nothing where the OS asks nothing; Portal protocol 21"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#a_portal_is_told_the_permissions_after_its_welcome_and_never_where_the_os_asks_nothing"
        status: pass
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs#the_portal_protocol_version_is_21_because_the_service_tells_what_macos_has_not_allowed"
        status: pass
    human_judgment: false
  - id: D4
    description: "The address of the pane System Audio Recording, with System Settings behind it"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/lib.rs#the_audio_pane_has_an_address_and_a_fallback"
        status: pass
    human_judgment: false
  - id: D5
    description: "Reading and asking on macOS through the two functions of TCC"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "cargo clippy -p sucrose-platform --all-targets in the Linux container for aarch64-apple-darwin and x86_64-apple-darwin"
        status: pass
    human_judgment: true
    rationale: "Type-checked and linted only. TCCAccessRequest was never called by the probe; the preflight runs first on the runners at push 3 (06-62)"
  - id: D6
    description: "The words of macOS's question in Info.plist and 25 InfoPlist.strings, English where a language has no text"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "xtask/src/app_bundle.rs: the_bundle_says_in_every_language_why_it_listens, a_strings_file_escapes_quotes_backslashes_and_line_ends, only_texts_with_a_feature_are_in_the_plist; xtask/src/localize.rs#a_language_without_a_text_gets_the_english_one"
        status: pass
    human_judgment: false
  - id: D7
    description: "macOS's own question, its words in the Mac's language, and an answer given, refused or left open by a person"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Nobody answers a dialog on a hosted image: the rows of 06-62 in 06-REAL-MAC.md (backstop)"
  - id: D8
    description: "rust.yml writes the runner's permission row before the tests whose page listens"
    verification:
      - kind: other
        ref: "a YAML load and a step-order check"
        status: pass
    human_judgment: true
    rationale: "The workflow has not run since the step moved"

duration: 45 min
completed: 2026-12-27
status: complete
commits: 6
plan_head_before: 64d7a1488d5e9c30f82ef844e3a32965085c3b0f
plan_head_after: bf1aabf1e3467bd50c133d77338349c35d9d25d9
---

# Phase 6 Plan 61: The system audio permission on macOS Summary

**A page that listens makes macOS ask for the Mac's sound once, a refusal leaves that page silent while the Portal is told the cause (protocol 21), and Sucrose.app says why it listens; no macOS code of this plan has run on a Mac.**

## Performance

- **Duration:** about 45 min (the session ended once in between and was resumed)
- **Started:** 2026-12-27T01:07:37Z
- **Completed:** 2026-12-27T01:52:10Z
- **Tasks:** 2
- **Files modified:** 15

## Accomplishments

- One question per process, asked when a page first listens; no capture while it is open or refused, and the page gets 128 zeros per channel with the media keys untouched.
- `PortalEvent::Permissions` holds the cause `SystemAudioDenied` only while a listening theme runs; Windows and Linux ask and send nothing.
- macOS is read and asked through two functions looked up at run time; where one is missing, one line names it and the tap raises the question itself.
- `Sucrose.app` carries the text of the question in Info.plist and in 25 `InfoPlist.strings`, all English until 06-72.

## Task Commits

1. **Task 1 (tracer, TDD)** - `62d960a73` (test), `791f84190` (feat)
2. **Task 2 (TDD)** - `3c76004be` (test), `c9d77a79a` (feat)

Fixes after the tasks: `0685dd8c8` (rust.yml step order), `bf1aabf1e` (TCC's Boolean).

RED: the 11 new tests of Task 1 and the 4 of Task 2 failed on their assertions against stubs. The RED classifier has no adapter for cargo output, so the record is this paragraph. The tracer gate after Task 1 (`end-of-phase`, automated verify only) passed: tracer verified end-to-end, expanding.

## What was run

On this Windows machine (narrow runs, note 34):
- `cargo test -p sucrose permission`: 6 passed. `cargo test -p sucrose data_hub`: 37 passed.
- `cargo test -p sucrose-ipc`: 143 passed. `cargo test -p sucrose-platform --lib`: 446 passed.
- The verify command of Task 2 as written (exit 0): `xtask app_bundle` 19 passed, `xtask localize` 38 passed and 1 ignored, `localize --check` ending 1 with only the awaited keys of 06-58.
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, the probe check of the second look, `Cargo.lock` unchanged.

In the Linux container (rust 1.100.1): clippy of the workspace for Linux; of `sucrose-platform` and `sucrose-ipc` for both Apple targets; of `sucrose` with all targets for aarch64-apple-darwin (the round-c stand-in compiler script; not for x86_64).

Not run: anything on macOS, the whole `sucrose` and `sucrose-portal` test packages, `cargo xtask ci` and the workspace suite (the orchestrator's gate).

Cargo failed several times with os error 1455 and LLVM out of memory (the machine's commit memory); the same commands passed with `-j 1` or `-j 2`.

`a_refusal_gives_silence_and_leaves_the_media_fields` follows the real media session of the machine that runs it, read only, and prints key names, never values.

## What differs on a Mac

- A page that listens now reads the permission first. On the hosted runners the row of the runner agent answers `granted`; without it the service would call `TCCAccessRequest` and leave a question on the screen. `every_data_group_reaches_a_web_theme_on_cef` and `..._on_the_os_web_view` listen, and their step ran before the permission step. (Wrong, see the correction under "Post-execution review": they do not listen.)
- A Portal client of a macOS app test now gets `PortalEvent::Permissions` once a theme listens (also an empty view); `PortalClient::next_event` does not skip it, and 06-68 is planned to.
- The unit tests of the sampler hand in a source that says `denied` on macOS, so no unit test there builds a tap or raises a question.

## Open decision: a permission given while Sucrose runs

**What was measured** (06-PROBE.md, `d_preflight_live` and `d_tap_writeback`): a running process kept being told `refused` after the row allowed it, by the preflight and by writing a tap's description back, but a tap it made then heard the sound.

**What is built** (the plan's rules): no second look, and no tap while refused. A permission given in System Settings counts after Sucrose is opened again; 06-62 adds that sentence (D-64 (11)). The finding changes nothing in `AudioGate`, because the only way to use it inside the gate is to build a tap while refused and listen for samples, which the plan forbids and which cannot tell a refusal from silence while nothing plays.

**Proposal, not built:** when the state is refused and a look is asked for, the service starts a short-lived child of itself that only calls `TCCAccessPreflight` and ends. A new process has no kept answer, and macOS charges it to Sucrose (`d_responsible app:self`). If the child says granted, the gate captures, and the measurement says a tap in the old process then hears. No question, no second request, no tap while refused. It costs a program mode, the second-look thread the plan describes, and a runner test; that a child of a running service reads the new answer was not measured. Rows written into the database are not the switch in System Settings, where macOS itself may offer to quit and reopen the app (c-audio-media.md section 2, not verified).

**Recommendation:** keep what is built, and decide after the real-Mac session shows what the switch does. Decide before 06-62 only if its "quit and open Sucrose again" sentence should not be written.

## Names later plans rely on

- `sucrose_platform::{Permission, PermissionState}`, `Platform::{has_permissions, permission_state, request_permission}`, `SettingsPane::SystemAudio`; no `second_look`
- `apps/sucrose/src/permissions.rs`: `Answer`, `LookAgain` (defined here, not in data_hub.rs), `PermissionSource::{new, platform}`, `AudioGate::{new, step, look_again, looker, news}`, `GateStep`, `PermissionBoard::{set_listening, set_audio, causes, told, view}`, `state_word`, the test fake `permissions::fake::FakePermission`
- `data_hub.rs`: `StartCapture`, `TellPermission`, `system_sampling_with_thumbnails(settings, source, tell)` returning four closures, `sampling`, `DataModule::wants`
- `service.rs`: `Event::Permission`, `publish_permissions`; log line `permission system-audio state=<granted|denied|not-asked|no-answer>`, once for each look
- `sucrose_ipc::portal`: `PortalRequest::ReadPermissions`, `PortalEvent::Permissions`, `PermissionsView`, `PermissionCause::SystemAudioDenied`, `PORTAL_PROTOCOL_VERSION` 21
- `xtask`: `xtask/locales/infoplist.yml`, `localize::{info_texts, info_texts_of, InfoTexts, INFO_FILE}`, `app_bundle::{INFO_TEXTS, FURTHER_FOLDERS, lproj, strings_file, info_strings, english_usage_texts}`
- rust.yml: "Allow what the Round D tests need on this runner (macOS, D-62)" now stands before "macOS service tests on system data (Round D)"
- No new decision number (06-62 writes the entry)

## Decisions Made

See `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The state is told after each look**
- **Found during:** Task 1
- **Issue:** a pass of the hub that read Audio behind a release would have marked the state as told while the board forgot it, and the next theme's Portal would never learn of a refusal.
- **Fix:** `AudioGate::news` gives the state after each look and each answer; `publish_permissions` still sends only changes.
- **Committed in:** `791f84190`

**2. [Rule 3 - Blocking] The permission step of rust.yml moved** (a file outside the plan's list)
- **Found during:** after Task 2
- **Issue:** two tests of the step before it run a page that listens; without the row the service now asks macOS there.
- **Fix:** the step, unchanged, stands before "macOS service tests on system data (Round D)"; two comments follow.
- **Committed in:** `0685dd8c8`

**3. [Rule 1 - Bug] TCC's Boolean**
- **Found during:** the second reading of the macOS file
- **Fix:** the block takes a byte, not `BOOL`.
- **Committed in:** `bf1aabf1e`

**4. [Note 13] docs/ARCHITECTURE.md** named the permission texts as not there yet; corrected, with the bundle's strings files. 06-63 plans to rewrite the same sentence.

**5. [Small choices]** The fallback round trip of the replaced protocol 20 test stays as `a_fallback_view_round_trips_with_its_cause`; `AudioGate::news`, `PermissionBoard::view` and `state_word` are beyond the plan's names.

**Total deviations:** 3 auto-fixed (2 bugs, 1 blocking), one doc correction and the small choices.
**Impact on plan:** no product behavior beyond the plan.

## Assumptions about macOS not checked

Looked at: the locked block2 0.6.2 and objc2-core-foundation 0.3.2 sources, the probe's `RoundDAudio.swift` (preflight only, returning a 32-bit integer), 06-PROBE.md and c-audio-media.md. Apple's documentation pages were not opened.

- `TCCAccessRequest`: its signature is the one other programs declare. That it returns at once on a thread without a run loop, and on which queue it calls back, was not seen.
- A request while the responsible program has no `NSAudioCaptureUsageDescription` (a build folder started from a terminal, not Sucrose.app): refused, ignored or the end of the process is not known. The hosted tests have the row and should never request; a crash report there would be the sign.
- An `InfoPlist.strings` in UTF-8 without a byte order mark was read by the probe with ASCII text only; the translations of 06-72 are not ASCII.
- The preflight itself is taken to return quickly: it runs under the sampler's lock, for which a release from the main thread waits.

## Issues Encountered

- The memory failures under "What was run".

## Post-execution review

No blocker, two warnings, six minor findings; all held. Nothing of the fixes has run on a Mac.

- `d91fa8586` (findings 1 and 4): the two data group tests were green with a refused, open or unread permission; they now need `permission system-audio state=granted` in the service log, and rust.yml leaves them out when the permission step did not go well. **Corrected on 2026-12-31 (`a85114a5`, 06-62):** neither page listens. Both ask for the nine system groups and not for `Audio`, so the service never reads the permission for them (D-008), the awaited line never came and both tests failed in run 52053885639. The wait and the condition in rust.yml are gone; the two `system_audio_*` tests of `macos_app.rs` prove the permission (run 53074863886).
- `0023a078c`, `31514f2bf` (finding 2): macos-26-intel never showed macOS's question in three runs; 06-PROBE.md and D-090 say so. The refused app test of 06-62 also asks the log for a request that was made (`b986a05fe`).
- `6f6499561` (findings 3 and 5): the media session is opened after the capture again, as before this plan, so a system without a capture opens none (`a_system_without_a_capture_opens_no_media_session`, seen failing without the fix); `a_new_look_reaches_the_gate_of_the_sampler` covers the look closure.
- Findings 6, 7 and 8 ask for no code. For the rows of 06-62 in 06-REAL-MAC.md: close the question with Escape, see whether Sucrose stands in the list and whether the next start asks again (macOS may answer "false" there too); start a build folder's `sucrose` from Terminal with a listening theme (expected: not-asked, then denied, the service lives); what the preflight says on macOS 14.2 and 14.3.
- Noticed by the reviewer, not checked: in Arabic and Hebrew AppKit may put the window buttons on the right, where the Portal's title bar does not expect them.

## Known Stubs

None. The Portal only logs the view at debug level; 06-62 shows it, as the plan says.

## User Setup Required

None.

## Next

- Not proven yet, and the lines of push 3 (06-62) that will prove it:
  - the functions are found and the row is read: the service log's `permission system-audio state=granted` / `state=denied` in 06-62's two app tests
  - the bundle's texts: `macos app: usage texts languages=25 keys=1`
  - no request on the hosted runners: the two data group tests print the service's `permission system-audio state=granted` and fail on any other answer (their pages alone look the same whatever macOS answers), and "No crash report of Sucrose (macOS)" stays green
- Only a real Mac shows the question itself, and what the switch in System Settings does to a running Sucrose.
- MAC-03 stays open: 06-75 decides it.
- Noticed, not changed: section 2.3 of `.github/PRIVACY_POLICY.md` still speaks of Windows loopback only (06-60 noted it too).

## Self-Check: PASSED

The six commits are ancestors of HEAD, the four new source files exist, and `uat.classify-coverage` accepts the coverage block.

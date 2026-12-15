---
phase: 05-m4-product-features
plan: 83
subsystem: portal-settings
tags: [update, settings, other-page, ipc, i18n, gpui]

requires:
  - phase: 05-m4-product-features
    provides: "05-81 PortalSettings::update_time and the test-only AWAITING_TRANSLATION list, 05-82 the automatic check that reads Update.Auto and Update.AutoType"
provides:
  - "The Update group of the Other page: Update Channel, Update Method with the Download Bandwidth Limit, Automatic Update with How the Check Will be Performed"
  - "Five SettingChange variants and six PortalSettings fields (protocol 18, appended) with the service storing them under the legacy Update keys"
  - "The legacy limit-type bug fixed: the unit select reads and writes Update.LimitType and offers Kilobyte, Megabyte and Gigabyte per second"
  - "CURRENT_ROUND is Owner::RoundE: every ported row of SETTING_ROWS is drawn by its page"
affects: [05-94, 05-95, 05-96, 05-97, 05-98, 05-99]

actuals:
  tokens: 25700
  tasks: 2
  commits: 4

plan_head_before: fe0bc69590eeddb215c8a4aab6f7d7cff00c7d88
plan_head_after: 9c9b09638fa2766cc8a3967f9be6c24c5a3cc47c
commits: 4

tech-stack:
  added: []
  patterns: ["RED commit against a skeleton (new variants, no-op service arms, empty option lists), then the implementation", "a select lists a stored value the Portal does not offer after its own options so the select shows what is stored"]

key-files:
  created: []
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md

key-decisions:
  - "A UpdateLimit unit is accepted when it is Kilobyte, Megabyte or Gigabyte or equals the unit already stored, so a migrated Terabyte is kept and its value can change; any other unit is refused (T-05-173)"
  - "The unit text uses the project placeholder %{unit} with tr_with, not the plan's {0}, so right-to-left isolation of the value applies"
  - "The mode select is always drawn and disabled while Automatic Update is off (the plan), where 05-UI-SPEC says it is shown while on"

requirements-completed: []
duration: 21 min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 83: The Update group of the Other page Summary

**Update Channel, Update Method with a Kilobyte/Megabyte/Gigabyte-per-second bandwidth limit that finally reads Update.LimitType, and Automatic Update with its check mode, stored by the service under the legacy Update keys; CURRENT_ROUND is Round E**

## Performance

- **Duration:** 21 min
- **Started:** 2026-12-15T04:27:34Z
- **Completed:** 2026-12-15T04:48:00Z
- **Tasks:** 2 (each as a failing-test commit and an implementation commit)
- **Files modified:** 9

## Accomplishments

- `SettingChange::{UpdateChannel, UpdateExtension, UpdateLimit { value, unit }, UpdateAuto, UpdateAutoType}` and `PortalSettings::{update_channel, update_extension, update_limit_value, update_limit_type, update_auto, update_auto_type}` appended under protocol 18 (no bump). Defaults are the legacy ones: Release, Executable, 500 Megabyte, on, Sometimes Visible.
- The service stores each change under `Update.ChannelType`, `ExtensionType`, `LimitValue`/`LimitType`, `Auto`, `AutoType`; the value is clamped to 0..=99999999 (0 is no limit and stays 0).
- The Update group sits between Priority and Developer. The unit select shows the stored `Update.LimitType` (a test gives the network rule a different unit and checks it is ignored), each option "<unit> per second"; the method options read "Compressed (.7z)" and "Executable (.exe)". Update Module and Update Server are not drawn.
- `CURRENT_ROUND` is `Owner::RoundE`; `setting_rows_every_round_e_row_is_registered_by_its_page` pins the five rows and that Module and Server stay NotPorted. No other Round E row exists in the table, so nothing had to be left out.
- FEATURES, Settings pages row: the group, the limit-type fix and the Kilobyte/Megabyte/Gigabyte behavior change are recorded.

## Task Commits

1. **Task 1 (tracer): Update group, setting changes, service storage**: RED `0c356dc9` (test), GREEN `3e197250` (feat)
2. **Task 2: CURRENT_ROUND is Round E, FEATURES**: RED `1ae46c90` (test), GREEN `9c9b0963` (feat)

**Plan metadata:** docs commit follows (SUMMARY, STATE, ROADMAP).

RED evidence (run, not classified with `gsd_run check tdd-red-evidence`; the project's earlier plans do not use it): the ipc test failed on its assertion that `apply` sets the fields (left Release/500, right PreRelease/99999999); the three `settings_host` tests failed on the stored-value assertions (for example `left: 500, right: 0`); the four Portal tests failed on empty option lists and a missing group ("no update-channel", "the Update group is drawn"); the Task 2 tests failed on `Owner::RoundE.is_built(CURRENT_ROUND)` and the pin (left RoundD, right RoundE).

## Names later plans rely on

- IPC: `SettingChange::{UpdateChannel, UpdateExtension, UpdateLimit, UpdateAuto, UpdateAutoType}`; `PortalSettings::{update_channel, update_extension, update_limit_value, update_limit_type, update_auto, update_auto_type}`.
- Service: `settings_host::check_limit_unit` (private) and `LIMIT_UNITS`; the unit-refusal sentence is the existing `UNIT_UNKNOWN`.
- Portal: `OtherPage::{update_group, show_update, send_change, pick_unit, commit_limit}`, free functions `channel_choices`, `method_choices`, `mode_choices`, `limit_choices(stored)`, `mode_disabled`, `LIMIT_UNITS` in `settings/other.rs`; debug selectors `update-channel`, `update-method`, `update-limit`, `update-unit`, `update-auto`, `update-mode`.
- Changed signature: `OtherPage::rebuild_labels(&mut self, window, cx)` (it was `(cx)`); the call in `app.rs` follows.
- New Portal keys (Rust-only, in sucrose.en.yml and REQUIRED_KEYS, whole names in `AWAITING_TRANSLATION` for 05-94..05-97 to translate and 05-98 to remove): `Portal.OtherSettingPage.Update.PerSecond` ("%{unit} per second"), and the two method suffix keys `Portal.OtherSettingPage.Update.Compressed` (".7z") and `Portal.OtherSettingPage.Update.Executable` (".exe"). The legacy keys the group uses (`Portal.Area.Update`, Channel, Update, Update.Limit, Auto, Auto.Update with descriptions, the UpdateChannelType, UpdateExtensionType and UpdateAutoType options) were added to REQUIRED_KEYS. The yml header lists the new placeholder `%{unit}`.
- No new decision entry; the next free decision id is unchanged (D-063 is for 05-78).

## Deviations from Plan

**1. [Rule 2 - convention] The per-second text uses `%{unit}` with `tr_with`, not `{0}`**
- **Found during:** Task 1
- **Issue:** the plan names the key text "{0} per second"; every Rust-only key with a value uses a named `%{name}` placeholder filled by `tr_with`, which also isolates the value in right-to-left languages.
- **Fix:** `"%{unit} per second"`; the English result is the same ("Gigabyte per second").
- **Files modified:** apps/sucrose-portal/locales/sucrose.en.yml, apps/sucrose-portal/src/settings/other.rs
- **Committed in:** 3e197250

**2. [Rule 1 - bug avoided] A migrated unit outside the three must pass the service when it is the stored one**
- **Found during:** Task 1 design
- **Issue:** the plan says a migrated Terabyte is kept and shown, but the number field sends `UpdateLimit { value, unit: <stored> }`; refusing every unit outside the three would make the value of a migrated Terabyte limit impossible to change.
- **Fix:** `SettingsHost::apply` also accepts the unit that is already stored (`check_limit_unit`); `validate` keeps the pure rules (value clamp, a known storage unit). Test `a_migrated_terabyte_unit_is_kept_until_changed`.
- **Files modified:** apps/sucrose/src/settings_host.rs
- **Committed in:** 3e197250

**3. [Rule 3 - blocking] `rebuild_labels` needs the window**
- **Found during:** Task 1
- **Issue:** the Update selects hold texts of the language, so a language change must set their options again; `OtherPage::rebuild_labels` had no window.
- **Fix:** signature `(window, cx)`; the call in `app.rs` and one existing test follow.
- **Committed in:** 3e197250

The service constant the plan calls `MAX_STORAGE_VALUE` is `MAX_SIZE` in `settings_host.rs`; it is the one used (same value, 99999999).

**Total deviations:** 3 auto-fixed (1 convention, 1 bug avoided, 1 blocking). **Impact:** none on scope; no Cargo dependency changed.

## Issues Encountered

- The first Update-switch test pressed a control outside the small default test window and sent nothing; the test now resizes the window to 1000x2400 before pressing (the RTL test already did).
- `cargo xtask ci` exits 0 (fmt, clippy -D warnings, tests, build). The orchestrator's known load-sensitive tests did not fail in this run.

## What was run and what was only read

- Run: the new tests (ipc 1, settings_host 3, Portal 5 + 1 rows test), the whole `sucrose-portal` test binary (909 passed), `xtask localize::tests` (33 passed, `the_committed_locale_files_have_no_problem` ok with the three keys listed), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `cargo xtask ci` (exit 0), and both plan `<automated>` verifies (exit 0). The Task 1 verify was re-run after the GREEN commit as the tracer gate.
- Not run: the real Portal or service (no desktop run; every test is a GPUI test window or a unit test with a scratch folder), the machine state of note 16 (untouched; no process started), a Linux or macOS build (nothing in this plan is cfg-gated; the code has no OS-specific part). No FFI, COM, registry or process code was added, so no 20-run loop was needed.
- Layout of the Update group in the real window was not looked at; the RTL test checks the edges, not a capture.

## Threat Flags

None. T-05-173 is mitigated: a Portal can only send Kilobyte, Megabyte, Gigabyte or the stored unit, and the value is clamped (D-032: the service is the only writer).

## Known Stubs

None.

## Next Phase Readiness

The Update settings exist and are read by the 05-82 automatic check at its next service start. 05-94..05-97 translate the three keys; 05-98 removes `AWAITING_TRANSLATION` and marks UI-04 and SVC-03 from the Sandbox and run proofs.

## Self-Check: PASSED

The nine modified files exist and the four task commits are ancestors of HEAD.

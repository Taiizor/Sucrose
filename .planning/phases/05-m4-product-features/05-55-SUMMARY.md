---
phase: 05-m4-product-features
plan: 55
subsystem: service-privacy
tags: [consent, installation-id, telemetry, soferity, ipc, d-42, d-43, d-44]
requires:
  - phase: 05-m4-product-features
    provides: "05-27 and 05-28 (the Download and Search posts), 05-29 (Report), 05-48 (Publish), the settings host and the Portal protocol of Rounds A to C"
provides:
  - "The consent gate (privacy::may_send_statistics, may_write_reports) and the random installation ID (General.ConsentAnswered, General.InstallationId) in the service"
  - "Every Soferity call (Download, Search, Report check and post, Upload check and upload) carries the installation ID; the MD5 identity and sucrose_sysinfo::identity are removed"
  - "Portal protocol 17: PortalSettings fields, SettingChange::DataConsent, PortalRequest::NewInstallationId, PortalEvent::Settings"
affects: [05-56, 05-57, 05-58, 05-59, 05-67, 05-75]
plan_head_before: e55da0f5d7e597f35714652967fd8ae36d1f49a2
plan_head_after: 7725d8bb8dc5497690bd98ff7668a81a16ac70eb
actuals:
  tokens: 25200
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "One consent gate in privacy.rs asked by every caller; the identity travels inside the request a worker was given, never read from a global"
    - "An ID made from std's randomly keyed RandomState, mixed with the process id and the clock, formatted as a version 4 GUID (no new crate)"
key-files:
  created:
    - apps/sucrose/src/privacy.rs
  modified:
    - crates/sucrose-config/src/model.rs
    - crates/sucrose-config/src/migrate.rs
    - crates/sucrose-config/tests/migrate.rs
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-http/Cargo.toml
    - Cargo.toml
    - crates/sucrose-ipc/src/portal.rs
    - crates/sucrose-sysinfo/src/lib.rs
    - apps/sucrose/src/main.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose-portal/src/app.rs
  deleted:
    - crates/sucrose-sysinfo/src/identity.rs
key-decisions:
  - "A fresh settings file has both data switches off and no answer; a migrated C# file keeps its legacy values (both on) and counts as answered only when both are off (P2)"
  - "The ID is made and settled in load_settings on the service's main thread before any worker starts; store and theme workers take it from the request"
  - "PortalEvent::Settings(PortalSettings) is appended now (05-67 names the same variant) so the Portal learns a new ID"
requirements-completed: []
duration: 20 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 55: Consent gate and random installation ID Summary

**The service posts nothing and writes no crash report before the consent answer, every Soferity call carries a random per-installation GUID instead of the MD5 of user name, model and SID, and a Library search is never posted.**

## Performance

- **Duration:** 20 min (2026-12-09T16:41:17Z to 2026-12-09T17:02Z; the session was closed once and resumed)
- **Tasks:** 2
- **Files modified:** 17 (one created, one deleted)

## Accomplishments

- `apps/sucrose/src/privacy.rs`: `may_send_statistics`, `may_write_reports`, `settle_at_start` (creates the ID, applies P2 on `LoadOutcome::Migrated` only), `new_installation_id`, `replace_installation_id`.
- `General.ConsentAnswered` and `General.InstallationId` in the model; `TelemetryData` and `ExceptionData` default to off for a fresh file (the migration keeps the C# defaults).
- Store worker: `StoreParams` carries `consent_answered` and `identity`, built by `StoreParams::from_settings`; the Search post is queued only for the Store page, with the answer stored and `TelemetryData` on; the Download post follows the same gate; Report and Publish carry the ID and are not gated.
- `identity_guid`, `store_ops::machine_guid` and the `sucrose_sysinfo::identity` module are gone (`git grep` for the three names under apps and crates prints nothing); `md-5` is a dev-dependency of `sucrose-http` with `md5_guid` in `tests/posts.rs`.
- Portal protocol 17 with the appended fields, `SettingChange::DataConsent`, `PortalRequest::NewInstallationId`.

## Task Commits

1. **Task 1: a first start gets one installation ID and a store search waits for the consent answer** - `3e824874` (feat)
2. **Task 2: every Soferity call carries the installation ID, the Portal gets the switches, the answer and the ID** - `7725d8bb` (feat)

**Plan metadata:** the docs commit that holds this SUMMARY and the state files.

## Names later plans rely on

New public or crate-visible names: `privacy::{may_send_statistics, may_write_reports, settle_at_start, new_installation_id, replace_installation_id, StartFix}` (`StartFix::changed`); `StoreParams { consent_answered, identity }` and `StoreParams::from_settings(&Settings)`; `StoreFetch::{post_download(payload, identity), post_search(payload, identity), check_report(identity), post_report(payload, identity)}`; `install_theme(fetch, library, card, wallpaper, params: &StoreParams, progress)` (the `telemetry: bool` argument became `params`); `ThemeWorker::publish(folder, category, library, user_agent, identity)` and the uploader factory `Fn(&str, &str)` (user agent, identity); `soferity::is_guid_text` is now public; `General::{consent_answered, installation_id}`; `PortalSettings::{telemetry_data, exception_data, consent_answered, installation_id}`; `SettingChange::DataConsent { telemetry, exception }`; `PortalRequest::NewInstallationId`; `PortalEvent::Settings(PortalSettings)`; `PORTAL_PROTOCOL_VERSION` 17; `md5_guid` in `crates/sucrose-http/tests/posts.rs` (test only). Log lines: `installation id created`, `consent answered from the classic settings`, `installation id replaced`, `search post skipped consent=unanswered`, `search post skipped page=Library`, `search post skipped telemetry=off`, `download post skipped consent=unanswered`, `download post skipped telemetry=off`.

New test names: `privacy::tests::a_fresh_settings_file_gets_one_installation_id_that_a_second_start_keeps`, `privacy::tests::the_installation_id_is_a_version_4_guid_in_the_d_form`, `privacy::tests::nothing_is_sent_or_written_before_the_consent_answer`, `privacy::tests::a_migrated_classic_file_with_both_switches_off_counts_as_answered`, `privacy::tests::a_fresh_file_with_both_switches_off_stays_unanswered`; `store_ops::tests::a_store_search_before_the_consent_answer_sends_nothing`, `store_ops::tests::an_answered_store_search_is_sent_with_the_installation_id`, `store_ops::tests::a_library_search_is_never_posted`, `store_ops::tests::the_download_post_needs_the_answer_and_carries_the_installation_id`, `store_ops::tests::a_report_is_sent_with_the_installation_id_whatever_the_answer`; `theme_ops::tests::a_publish_uses_the_installation_id_whatever_the_answer`; `settings_host::tests::the_consent_answer_stores_both_switches_and_the_answer_at_once`, `settings_host::tests::a_new_installation_id_replaces_the_old_one`; `portal::tests::portal_protocol_version_is_17`, `portal::tests::round_d_privacy_messages_round_trip`; `model::tests::a_fresh_settings_file_has_both_data_switches_off_and_no_answer`, `model::tests::the_consent_answer_and_the_installation_id_round_trip`; `md5_guid_equals_the_dotnet_guid_of_the_md5_of_the_text` (renamed from `identity_guid_equals_the_dotnet_guid_of_the_md5_of_the_text`). Removed: `store_ops_identity_of_this_machine_prints_its_guid` (ignored, printed the derived identity). Changed: `store_ops_search_with_telemetry_on_posts_once` (a Library search is no longer posted; the second post is a Store search).

## Files Created/Modified

See the front matter. Task 1 holds the model, privacy.rs, the settle step in `service::load_settings` and the Search path of `store_ops.rs`; Task 2 holds the rest of the identity swap, the IPC and the settings host.

## Decisions Made

None beyond the plan; the choices below are implementation details of the settled D-42, D-43 and D-44.

- The ID is created in `load_settings`, right after `SettingsHost::open`, through `SettingsHost::update` (one save, only when something changed). The service logs `installation id created` and never the ID.
- `new_installation_id` sets the version and variant bits on the bytes of two `RandomState` hashes; a stored ID that is upper case, not a GUID or all-zero is replaced, a lower-case GUID of any version is kept.

## Deviations from Plan

**1. [Rule 3 - Blocking] The migration tests expected the old data-switch defaults**
- **Found during:** Task 1 (`cargo test -p sucrose-config`)
- **Issue:** `Settings::default()` now has both switches off, but `migrate` keeps the C# defaults (on), so three tests that compared a migration of nothing with `Settings::default()` failed.
- **Fix:** `crates/sucrose-config/src/migrate.rs` (test) and `crates/sucrose-config/tests/migrate.rs` build the expected value with both switches on (`legacy_defaults()`). No migration code changed.
- **Files modified:** those two files (not in the plan's files_modified)
- **Commit:** `3e824874`

**2. [Rule 3 - Blocking] PortalEvent::Settings and a Portal match arm**
- **Found during:** Task 2
- **Issue:** the plan says the service broadcasts the changed settings after `NewInstallationId`, but no event carries a view or an ID (`SettingChange` has no ID variant, and a Portal request must not be able to set the ID). 05-56 reads "the broadcast ID" and 05-67 lists `PortalEvent::Settings`.
- **Fix:** appended `PortalEvent::Settings(PortalSettings)` (round-trip and wire-index tests updated) and, because the Portal's event match is exhaustive, one arm in `apps/sucrose-portal/src/app.rs` that stores the view. The pages that show the new fields are 05-56. **05-67 should reuse this variant, not add a second one.**
- **Files modified:** `crates/sucrose-ipc/src/portal.rs`, `apps/sucrose-portal/src/app.rs` (the latter not in the plan's files_modified)
- **Commit:** `7725d8bb`

**3. [Rule 2 - Missing] A dead-code allowance for may_write_reports**
- `may_write_reports` has its test and its caller is the crash-report writer of 05-59, so a `#[allow(dead_code, reason = ...)]` keeps `clippy -D warnings` green until then. Remove it in 05-59.

**4. Plan text versus the scratch run.** The Task 1 verify expects `"ConsentAnswered": false` after the scratch starts. It held, because `synth-library` writes a `Sucrose.json` that the service `Loaded` (not `Migrated`), so P2 did not apply. A scratch folder that holds only classic `Setting/*.json` files with both switches off would be answered by P2 (covered by the unit test, not run).

**Total deviations:** 3 auto-fixed (two blocking, one missing), plus one plan-text note.

## Edge cases and limits

- **Unsaved settings:** when there is no config folder the ID lasts for the run only (it is settled in memory). When the folder exists but cannot be opened, the in-memory host cannot be updated, so no ID is created and every post is refused as `NotSent("identity")`, which is safe; the log says `the installation ID could not be saved` only when a save fails.
- **Idempotency (SVC-06):** a second start keeps the ID and the answer (verified by the scratch run and `a_fresh_settings_file_gets_one_installation_id_that_a_second_start_keeps`); a second `DataConsent` with the same values writes the same state (`the_consent_answer_stores_both_switches_and_the_answer_at_once`).
- **Concurrency:** the ID is settled before any worker exists; workers read it from the request they were given, so a new ID applies from the next request. The Search queue keeps the ID of the request that queued each post.

## Verification (what ran and what was only read)

Ran: the nine Task 1 tests, the five Task 2 sucrose tests, the two ipc tests, the two config tests and the `posts` suite (each named test has its "... ok" line); `git grep` for `identity_inputs`, `machine_guid`, `identity_guid` under apps and crates prints nothing; `cargo metadata` shows `md-5` as a dev dependency of `sucrose-http` only; `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings` (clean); `cargo test --workspace --no-fail-fast` (3665 passed, 0 failed); `cargo xtask ci` (exit 0). Tracer run: a scratch data folder (target/round-d-55, synth-library with both switches and Discord off) started twice with `--no-portal`; the first start wrote a version 4 `InstallationId`, the second kept it, `installation id created` appears once, the ID is not in the Service log, `ConsentAnswered` stayed false, and no `sucrose.exe` was left (`tasklist`). No post of any kind was sent, no real server was reached, and no Portal was started. No FFI, COM or pipe code was added, so no 20-times loop of a test binary was run.

Only read: the plan text of 05-56 and 05-67 (their use of the new names); the FEATURES.md and DECISIONS.md rows (05-56 Task 3 writes the D-42..D-44 rows and D-062; the telemetry row still names the MD5 identity until then).

## Issues Encountered

- One full `cargo build --workspace --all-targets` at default parallelism crashed rustc once (stack overflow, invalid metadata); a rerun with `-j 4` was clean. Not related to the code.
- The session was closed once mid-Task 2; the work was reviewed and finished from the working tree.

## User Setup Required

None - no external service configuration required.

## Threat Flags

None new: the new messages travel on the existing Portal pipe; the ID is stored in the settings file the service already writes.

## Known Stubs

None.

## Next Phase Readiness

05-56 (the consent window, Data rows and the Installation ID row) can read `PortalSettings.{telemetry_data, exception_data, consent_answered, installation_id}` and send `SettingChange::DataConsent` and `PortalRequest::NewInstallationId`; the Portal keeps the view the service sends with `PortalEvent::Settings` in `self.settings`. SVC-05 and SVC-06 are marked by 05-75, not by this plan.

## Self-Check: PASSED

- FOUND: apps/sucrose/src/privacy.rs; absent as intended: crates/sucrose-sysinfo/src/identity.rs
- FOUND commits: 3e824874, 7725d8bb

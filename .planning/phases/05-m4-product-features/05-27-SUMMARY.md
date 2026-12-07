---
phase: 05-m4-product-features
plan: 27
subsystem: store
tags: [store, telemetry, soferity, identity, md5, http-post]

requires:
  - phase: 05-m4-product-features
    provides: "05-25 and 05-26 install path (install_theme, StoreFetch, StoreWorker::install, StoreParams), 05-05 sucrose-http (Client, is_valid_user_agent, Client::for_test)"
provides:
  - "Client::post_json and post_json_with_status: https-only JSON writes, never retried, 20 s total"
  - "sucrose_http::soferity: identity_guid, ZERO_GUID, DownloadTelemetry (validate), DownloadPostError, post_download"
  - "sucrose_sysinfo::identity: IdentityInputs, identity_inputs (user name, WMI model, token SID)"
  - "the Download post of a store install, sent once before the download only with General.TelemetryData on"
affects: [05-28, 05-29, 05-33]

actuals:
  tokens: 19000
  tasks: 2
  commits: 2
plan_head_before: 67631198e636c5ca960a5d021a4fa721bb711d60
plan_head_after: cf4aa741fb35593ac663667a30f2081e927da405

tech-stack:
  added: ["md-5 0.10.6 (direct workspace dependency; already in Cargo.lock)"]
  patterns:
    - "a write goes through the one Client with the same address policy as a read and is never retried"
    - "a test server that applies the real controller's rules through a handler (FakeServer::start_handler)"
    - "personal inputs live in a type whose Debug prints nothing, and only a hash of them is kept and sent"

key-files:
  created:
    - crates/sucrose-http/src/soferity.rs
    - crates/sucrose-http/tests/posts.rs
    - crates/sucrose-sysinfo/src/identity.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - crates/sucrose-http/Cargo.toml
    - crates/sucrose-http/src/lib.rs
    - crates/sucrose-http/tests/support/fake_server.rs
    - crates/sucrose-sysinfo/Cargo.toml
    - crates/sucrose-sysinfo/src/lib.rs
    - apps/sucrose/src/store_ops.rs
    - apps/sucrose/src/service.rs
    - docs/FEATURES.md

key-decisions:
  - "The post goes out in install_theme after the incompatibility check and after the local setup (folders, key) that can fail, and before the first listing request, so a post means a download that is really attempted"
  - "The telemetry flag is part of StoreParams and is copied into the InstallRequest when the click is accepted; every service call site fills it from SettingsHost, so a later request cannot change what an earlier click does"
  - "The identity GUID is computed once per process in a static OnceLock in store_ops.rs (not on the worker, which ends when idle); only the 36-character GUID is kept and it is never logged"
  - "Field lengths are counted in UTF-16 code units, as the C# server counts string.Length"

patterns-established:
  - "DownloadPostError separates NotSent (nothing left the machine) from Http (a request was made)"

requirements-completed: []

coverage:
  - id: D1
    description: "A store install sends one legacy Download post before the download when General.TelemetryData is on, and nothing (nothing built) when it is off"
    requirement: SVC-06
    verification:
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_install_with_telemetry_on_posts_once_before_the_listing"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_install_with_telemetry_off_sends_no_download_post"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/store_ops.rs#store_ops_three_installs_send_three_posts_one_each"
        status: pass
    human_judgment: false
  - id: D2
    description: "The post is accepted by a fake server that applies the v8 DownloadTelemetryController rules, never retried, and a payload the server would refuse is not sent"
    requirement: STOR-01
    verification:
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#download_post_is_accepted_by_the_controller_rules"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#the_controller_rules_refuse_what_the_server_refuses"
        status: pass
      - kind: integration
        ref: "crates/sucrose-http/tests/posts.rs#a_post_answered_with_an_error_is_made_once"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Rust identity GUID equals the GUID .NET computes from the same user name, model and SID of this computer"
    requirement: SVC-06
    verification:
      - kind: other
        ref: "cargo test -p sucrose store_ops_identity_of_this_machine -- --ignored --nocapture, compared with the PowerShell/.NET computation by cmp (equal)"
        status: pass
    human_judgment: false
  - id: D4
    description: "No real write was made: every post of every test went to the local fake server"
    requirement: STOR-01
    verification: []
    human_judgment: true
    rationale: "The absence of a real write to sucrose.soferity.com is a property of how the tests and the verify were run (no app was started, no live test written); the first real write is 05-33's, with the maintainer's approval"

duration: 16min
completed: 2026-12-07
status: complete
---

# Phase 5 Plan 27: The Download post of a store install Summary

**A store install now sends the legacy Download post (MD5-GUID identity, validated payload, never retried) before it downloads, only with Share Usage Statistics on, proven against a fake server that applies the v8 controller's rules and against .NET for the identity.**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-07T19:27:06Z
- **Completed:** 2026-12-07T19:43:00Z
- **Tasks:** 2
- **Files modified:** 13 (3 new)

## Accomplishments

- `Client::post_json` (and `post_json_with_status`, which also gives the 2xx status for the log): https only, `Content-Type: application/json; charset=utf-8`, the answer read under a byte cap, any status outside 200 to 299 is `Status`, a redirect is not followed, never retried (not even after a failed connection), 20 s in all (`POST_TIMEOUT`).
- `sucrose_http::soferity`: `identity_guid` (MD5 of `<user>-<model>-<SID>` as a .NET Guid, lower case "D" form), `ZERO_GUID`, `DownloadTelemetry` in the legacy JSON order with `validate` (empty fields and the server's 15, 100, 15, 200, 15 limits, counted in UTF-16 units), `post_download` that refuses the zero GUID, a non-GUID identity and an invalid payload before any request.
- `sucrose_sysinfo::identity`: the user name (`GetUserNameW`), the model (WMI `Win32_ComputerSystem.Model`, trimmed) and the token's user SID (`OpenProcessToken`, `GetTokenInformation`, `ConvertSidToStringSidW`, `LocalFree`), each `Default` when unreadable; unsupported on macOS and Linux. `IdentityInputs` has a `Debug` that prints nothing.
- The install job: `install_theme(..., telemetry, progress)` builds and sends the post once, logs `download post sent|refused|failed|not sent` or `download post skipped telemetry=off`, and goes on whatever the result. The flag is read from SettingsHost when the click is accepted.
- docs/FEATURES.md: the Telemetry row states what is sent, when, what never leaves the process and why there is no SHA-256 fallback; the install-flow row names the post.

## md-5 record (05-CONTEXT D-01 "Planner confirmations" item 3)

- Cargo.lock before the change: `md-5` 0.10.6, source `registry+https://github.com/rust-lang/crates.io-index`, checksum `d89e7ee0cfbedfc4da3340218492196241d89eefb6dab27de5df917a6d2e78cf` (in the lock through `oo7`).
- `cargo info md-5`: version 0.10.6 (latest 0.11.0, not taken, the lock's copy is shared), license MIT OR Apache-2.0, repository https://github.com/RustCrypto/hashes.
- This matches the maintainer's record, so nothing was asked. The lock-file change is one thing only: `sucrose-http`'s dependency list gained `md-5` and `serde`; no package was added or updated.

## Task Commits

1. **Task 1: the post, the identity and the install's use of them (tracer)** - `054b50f9` (feat)
2. **Task 2: FEATURES says what the post sends** - `cf4aa741` (docs)

**Plan metadata:** the commit that carries this SUMMARY (docs: complete plan)

## What was run and what was only read

Run:
- `cargo test -p sucrose-http --test posts`: 9 passed. `cargo test -p sucrose-http`: all targets passed (12 + 19 (5 ignored live) + 5 + 9).
- `cargo test -p sucrose-sysinfo identity`: 3 passed. `cargo test -p sucrose store_ops`: 47 passed, 1 ignored (the identity test).
- The ignored `store_ops_identity_of_this_machine_prints_its_guid` and the PowerShell/.NET computation of the same three values; the two GUIDs were compared with `cmp` and are **equal**. The GUID and its inputs were written only to files under `target/identity` and the test log under `target/vlog`; they were not read into any report.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (Windows), and `cargo xtask ci` (fmt, clippy, workspace tests): passed, 3329 passed and 0 failed in the test run of the ci task.

Only read (not run): the cfg arms for macOS and Linux (`identity_inputs` returns `Unsupported`, `text_or_default` is allowed dead there as in `wmi_info`) were not compiled here; CI's Linux and macOS clippy covers them. The legacy C# sources and the server controller (`../Private`) were read as reference; the server was not contacted.

No app was started and no real post, live or otherwise, was sent: every post of every test went to a local fake server started by test code. `General.TelemetryData` was never needed in a run because no app run was made.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] clippy `print_stdout` on the ignored identity test**
- **Found during:** Task 1 (clippy)
- **Issue:** the plan's test prints one line with `println!`, which `-D warnings` refuses
- **Fix:** `#[allow(clippy::print_stdout, reason = ...)]` on that one test, as `crates/sucrose-http/tests/client.rs` does for its live test
- **Files modified:** apps/sucrose/src/store_ops.rs
- **Committed in:** 054b50f9

### Choices where the plan left room (not errors)

- The identity cache is a process-wide `OnceLock` in store_ops.rs, not a field of the worker: the worker (and its steps) is built per install thread and ends when idle, so a per-worker cache would recompute the WMI read on every install. The kept value is the GUID only.
- `StoreFetch` got `post_download(&self, &DownloadTelemetry) -> Result<u16, DownloadPostError>` as the poster seam; the plan said "a fake poster". `Client::post_json_with_status` exists beside `post_json` so the log can say the status of a sent post.
- `StoreParams.telemetry` is filled at all four service call sites (refresh, cards, preview, install) from `general.telemetry_data`; only the install reads it.
- The post is sent after the folders and the key are ready (not right after the incompatibility check), so a library that cannot be written sends nothing.

**Total deviations:** 1 auto-fixed (Rule 3), 4 choices recorded. **Impact:** none on scope.

## Issues Encountered

None. `cargo deny` was not run (the two known advisories on serde_json and pin-project-lite are outside this plan and were not touched).

## Known Stubs

None.

## Threat Flags

None: the one new network write (the Download post) is T-05-58, T-05-59 and T-05-60 of the plan's register, mitigated as written (only the GUID leaves the process, the flag is carried by the job, https only through sucrose-http with the server's User-Agent and a validated payload).

## Names later plans rely on

New public names: `sucrose_http::Client::post_json(url, body: &[u8], cap) -> Result<Vec<u8>, HttpError>`, `Client::post_json_with_status(...) -> Result<(u16, Vec<u8>), HttpError>`, `sucrose_http::POST_TIMEOUT` (20 s); `sucrose_http::soferity::{identity_guid, ZERO_GUID, DownloadTelemetry, DownloadPostError, post_download}`; `sucrose_sysinfo::identity::{IdentityInputs, identity_inputs, UNREADABLE}`; `StoreParams.telemetry`; `StoreFetch::post_download`; `store_ops::machine_guid` (private, the cached GUID the Search post of 05-28 can reuse by making it `pub(crate)`); the test fixture's `FakeServer::start_handler(Fn(&Recorded) -> Route)` and `Recorded.body`; log lines `download post sent|refused|failed|not sent` and `download post skipped telemetry=off`.

Changed signature: `store_ops::install_theme(fetch, library, card, wallpaper, progress)` is now `install_theme(fetch, library, card, wallpaper, telemetry: bool, progress)`. The Search post (05-28) and the report (05-29) should send through `post_json` with the same `Client`; the test fixture's handler hook is how a controller's rules are applied.

## Next Phase Readiness

Ready for 05-28 (the Search post): the client, the identity and the validation pattern exist. SVC-06 stays partial and is not listed in `requirements-completed`; STOR-01's write part is proven only against the fake server and is marked by 05-33.

## Post-execution review

The phase gate after this plan found the `sucrose-sysinfo` lib test binary crashing: 0xc0000005 (STATUS_ACCESS_VIOLATION) in 9 of 20 runs, 2 hangs and one heap-corrupted test, always with `this_machine_has_three_inputs_and_the_sid_is_a_sid` in flight; `cargo xtask ci` of this plan had passed by chance. Debug session `.planning/debug/resolved/sysinfo-identity-wmi-crash.md`.

- **Root cause:** `wmi_info::query::first_instance` (the identity's model read, new here) and `storage::drives::read` opened a `wmi::WMIConnection` on a thread that never initialised COM. While another thread held the multithreaded apartment, the wmi crate used it implicitly and skipped its own `CoIncrementMTAUsage`, so the audio or media worker's `CoUninitialize` (in the service also the per-call COM helpers of `sucrose-platform`) tore the apartment down in the middle of the read. The service's store worker had the same exposure.
- **Fix:** `c1e59651`. `wmi_info::query` enters COM on the reading thread for the length of every read (an `Apartment` guard: `CoInitializeEx` MTA, `CoUninitialize` after the connection is released; a single-threaded caller keeps its apartment), through one entry point `query::rows` that `first_instance` and `storage::drives::read` both use. The values read are unchanged: the rows of all five WMI queries are byte-identical to the wmi crate's own path, and the identity GUID still equals the .NET GUID of 05-27 Task 1 (D-32). Regression test `wmi_info::tests::a_wmi_read_survives_another_thread_leaving_the_multithreaded_apartment` (red 10 of 10 before the fix); `.claude/rules/platform-ffi.md` now says never to lean on the implicit MTA.
- **Proof:** the full lib test binary passed 100 of 100 runs (120 s timeout each, no crash, no hang); `cargo test --workspace --no-fail-fast` 3330 passed, 0 failed; clippy `-D warnings` and `cargo fmt` clean.

### Names later plans rely on

Unchanged: `store_ops::machine_guid`, `sucrose_sysinfo::identity::identity_inputs` and `wmi_info::query::first_instance` keep their names and signatures, so 05-28 reuses them as planned. New: `wmi_info::query::rows(query) -> Result<Vec<Instance>, SysInfoError>`, the one way the crate opens WMI; a later WMI read goes through it (or `first_instance`) and never opens `WMIConnection` itself.

## Self-Check: PASSED

- Files exist: crates/sucrose-http/src/soferity.rs, crates/sucrose-http/tests/posts.rs, crates/sucrose-sysinfo/src/identity.rs.
- Commits exist: 054b50f9, cf4aa741 (ancestors of HEAD).
- Acceptance: `md-5` is in Cargo.toml; `fn post_json` is in crates/sucrose-http/src/lib.rs; `Win32_ComputerSystem` is in identity.rs; `Download post`, `TelemetryData` and `FIPS` are in docs/FEATURES.md; the new and changed files show `i/lf w/lf`.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-07*

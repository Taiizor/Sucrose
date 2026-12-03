---
phase: 05-m4-product-features
plan: 05
subsystem: infra
tags: [http, tls, ureq, rustls, platform-verifier, security, sec-01]

requires:
  - phase: 05-m4-product-features
    provides: "the Round A foundation of 05-01..05-04 (no code dependency; the plan only follows them in wave order)"
provides:
  - "crates/sucrose-http: Client::{new, get_bytes, download_to, for_test, for_test_with_user_agent}, HttpError, ErrorKind, is_valid_user_agent, DEFAULT_USER_AGENT, CONNECT_TIMEOUT, READ_TIMEOUT, TOTAL_TIMEOUT, MIN_BYTES_PER_SECOND, MAX_REDIRECTS, Progress; cargo feature test-support"
  - "The prerequisite download (SystemSteps::new(user_agent)) and cargo xtask fetch-engines on the one client; no direct ureq dependency left in apps/sucrose or xtask"
  - "crates/sucrose-http/tests/support/fake_server.rs (FakeServer, Route, Recorded), the client every later round tests against without a network"
  - "tests/policy.rs: the grep, manifest and lock-file policy of SEC-01"
affects: [05-18, 05-06, 05-17]

actuals:
  tokens: 23000
  tasks: 2
  commits: 3

commits: 3
plan_head_before: adff09f0100154a1c1852e1d9f22c3b4cb44bd1b
plan_head_after: 833e239aba7707e5fd1610f9b46248d2c1ba0979

tech-stack:
  added: ["ureq feature platform-verifier (rustls-platform-verifier 0.7.1)"]
  patterns:
    - "Every HTTP call goes through sucrose_http::Client; redirects are followed by the crate so each hop meets the address policy"
    - "A test seam behind a cargo feature that only dev-dependencies may enable, enforced by a policy test"

key-files:
  created:
    - crates/sucrose-http/Cargo.toml
    - crates/sucrose-http/src/lib.rs
    - crates/sucrose-http/tests/client.rs
    - crates/sucrose-http/tests/policy.rs
    - crates/sucrose-http/tests/support/fake_server.rs
  modified:
    - Cargo.toml
    - Cargo.lock
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/install.rs
    - apps/sucrose/src/service.rs
    - xtask/Cargo.toml
    - xtask/src/fetch_engines.rs
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md
    - docs/PORTING.md

key-decisions:
  - "Redirects are followed by sucrose-http itself (ureq max_redirects 0, status errors handled by the crate), so the https-only rule, the limit of 3 and the 127.0.0.1 origin rule of the test client are one code path that the tests exercise"
  - "rustls handshake errors reach ureq as an io error that wraps rustls::Error; naming that type would need a direct rustls dependency (T-05-SC), so the io branch matches rustls's own messages (invalid peer certificate, received fatal alert, ...) and maps them to ErrorKind::Tls"
  - "A download reports progress on its first bytes and then at most every 250 ms, so a cancel from the callback is testable"

patterns-established:
  - "Names later plans rely on: see the section of that name below"

requirements-completed: []

coverage:
  - id: D1
    description: "One client (crates/sucrose-http) with RootCerts::PlatformVerifier, https only, connect 15 s and per-read 30 s timeouts, 3 redirects, a byte cap counted on bytes read and the server-pattern User-Agent"
    requirement: SEC-01
    verification:
      - kind: integration
        ref: "cargo test -p sucrose-http --test client (19 tests against the fixture server)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-http --lib (3 tests)"
        status: pass
    human_judgment: false
  - id: D2
    description: "An expired, self-signed or wrong-host certificate is refused with ErrorKind::Tls and a live GET of https://sucrose.soferity.com/v8/Kernel/Release succeeds"
    requirement: SEC-01
    verification:
      - kind: integration
        ref: "cargo test -p sucrose-http --test client -- --ignored live_ (4 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The real WebView2 Bootstrapper downloads through the client and passes the Microsoft signature check; a copy with one byte changed is refused"
    requirement: SEC-01
    verification:
      - kind: integration
        ref: "cargo test -p sucrose install -- --ignored webview2_bootstrapper_downloads_and_passes_the_signature_check"
        status: pass
    human_judgment: false
  - id: D4
    description: "cargo xtask fetch-engines downloads through the client and the SHA256 pin is verified"
    requirement: SEC-01
    verification:
      - kind: other
        ref: "cargo xtask fetch-engines --engine libmpv with the cached archive and .verified moved aside (real download, sha256 ok)"
        status: pass
    human_judgment: false
  - id: D5
    description: "No workspace member calls ureq outside sucrose-http, nothing calls disable_verification, Cargo.lock holds no native-tls or openssl, no [dependencies] entry turns on test-support"
    requirement: SEC-01
    verification:
      - kind: unit
        ref: "cargo test -p sucrose-http --test policy (5 tests)"
        status: pass
    human_judgment: false
  - id: D6
    description: "docs/FEATURES.md records both D-40 statements (every Sucrose connection validates TLS through the one client; the AllowInvalidCertificates switch for web wallpaper pages is engine-level and stays) and the proxy note"
    requirement: SEC-01
    verification: []
    human_judgment: true
    rationale: "A documentation statement; a reader checks the wording"

duration: 14 min
completed: 2026-12-03
status: complete
---

# Phase 05 Plan 05: One shared HTTP client with TLS validation Summary

**crates/sucrose-http: one ureq agent with OS trust roots (rustls-platform-verifier), https only, a cap counted on bytes read and classified errors, now serving the prerequisite download and the engine fetch, with fixture-server, live and policy tests**

## Performance

- **Duration:** 14 min
- **Started:** 2026-12-03T21:19:00Z
- **Completed:** 2026-12-03T21:33:00Z
- **Tasks:** 2 (task 2 as a RED and a GREEN commit)
- **Files modified:** 15 (5 created)

## Accomplishments

- `Client` builds one ureq agent with `RootCerts::PlatformVerifier`, `https_only`, name lookup 15 s, connect 15 s, per-read 30 s and no automatic redirects; the agent carries a total time of 30 minutes, and a download whose cap needs longer at 64 KiB/s gets that time on its own requests (corrected after the review: CO-1, CO-2 and N-2). It follows up to 3 redirects itself and checks every hop (an http, ftp or foreign-origin target is `Insecure` before any connection). `get_bytes` counts bytes against the caller's cap (exactly the cap passes, one more is `TooLarge`, with or without Content-Length), returns an empty body as empty bytes and tries a connection failure (a name that does not resolve included, CO-1) twice more after 1 s and 3 s. `download_to` streams to `<dest>.part` in 64 KiB reads, checks the cancel flag before the request and before every read, compares Content-Length when the body is not content-encoded, renames on success and removes the part file on every failure.
- `HttpError::kind()` gives the callers Unreachable, Tls, Status(code), TooLarge, Cancelled, Insecure and Io (D-37 transport part). The User-Agent is `General.UserAgent` only when `is_valid_user_agent` accepts it, else the legacy default.
- `SystemSteps::new(user_agent)` wraps the client; the service passes `General.UserAgent`. `cargo xtask fetch-engines` downloads through the client with the pinned size as the cap and still verifies the SHA256.
- `tests/policy.rs` keeps it that way (see the test list below).
- docs/ARCHITECTURE.md (crate row and dependency rule), docs/FEATURES.md (both D-40 statements, the proxy note) and docs/PORTING.md (the updater row said "on ureq") are true again.

## Task Commits

1. **Task 1: the prerequisite download runs through sucrose-http over validated TLS (tracer)** - `6e6c52aa` (feat)
2. **Task 2: nothing else talks HTTP on its own** - RED `68db1cb1` (test), GREEN `833e239a` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md (after this file).

## Tracer feedback gate

Task 1 is the tracer. Its verify chain (sucrose-http tests, the ignored live tests, the install tests, the ignored Bootstrapper test, `cargo build -p sucrose`) passed before Task 2 started: tracer verified end-to-end, expanded.

## What ran and what was only read

Ran, all passing:
- `cargo test -p sucrose-http`: 27 tests (3 in the library, 19 in tests/client.rs with 4 ignored live tests not counted, 5 in tests/policy.rs); includes `client_is_clone_and_send` and `two_threads_share_one_client`.
- `cargo test -p sucrose-http --test client -- --ignored live_`: 4 passed. Error kinds quoted from the run:
  - `https://expired.badssl.com/`: kind Tls: "invalid peer certificate: Expired"
  - `https://self-signed.badssl.com/`: kind Tls: "invalid peer certificate: UnknownIssuer"
  - `https://wrong.host.badssl.com/`: kind Tls: "invalid peer certificate: NotValidForName"
  - `https://sucrose.soferity.com/v8/Kernel/Release`: 200, 22233 bytes, parses as JSON. No antivirus interference was seen: all three negative cases got a TLS error, none got an answer (Flagged assumption 1 did not trigger, so no `curl.exe -v` check was needed).
- `cargo test -p sucrose install`: 26 passed; `-- --ignored webview2_bootstrapper_downloads_and_passes_the_signature_check`: passed (signer "Microsoft Corporation"; one byte changed: "the signature does not match the file"); the ignored `real_install_selected_theme_passes_the_gate` matched the same filter and passed.
- `cargo xtask fetch-engines --engine libmpv` with the cached archive and the `.verified` marker moved aside: downloaded 30 MiB from GitHub (redirected, followed by the client), "sha256 ok", extracted, placed.
- `cargo test -p xtask fetch_engines`: 37 passed.
- `cargo clippy -p sucrose-http -p sucrose -p xtask --all-targets -- -D warnings`, `cargo fmt --all`, and `cargo xtask ci` (fmt, clippy, test of the whole workspace): exit 0, 2757 passed, 0 failed (2730 after 05-04 plus the 27 new tests).
- `git ls-files --eol` shows `i/lf w/lf` for the crate and docs files.

Only read, not run: the Linux and macOS arms (the crate holds no `cfg` and no OS code, so there is nothing target specific; CI runs it, 05-18 runs the Docker check). The RED evidence of Task 2 was not passed through `gsd_run check tdd-red-evidence`: Task 2 is a `tdd="true"` task of an `execute` plan, and the classifier has no adapter for cargo test output.

### New Cargo.lock packages

`rustls-platform-verifier 0.7.1`, `rustls-platform-verifier-android 0.2.0`, `webpki-root-certs 1.0.12`, `combine 4.6.9`, `jni 0.22.4`, `jni-macros 0.22.4`, `simd_cesu8 1.2.0` (seven crates; the jni ones and `simd_cesu8` are the Android arm of the verifier and are not compiled on Windows) and the workspace package `sucrose-http`. No `native-tls` or `openssl` (policy test).

### Task 2 RED evidence

Command: `cargo test -p sucrose-http --test policy` at `68db1cb1`. Exit non-zero, 3 passed and 2 failed, the two failing tests being the two that scan the tree: `xtask\Cargo.toml: lists ureq; depend on sucrose-http instead` and `xtask\src\fetch_engines.rs: uses ureq outside crates/sucrose-http/src`. Semantic assessment: both targets executed and failed on the planned assertion for the intended reason (the real violation in xtask); the three string and lock tests passed because their rules were already satisfied. A first run also reported a false positive on the root manifest (the GPUI `test-support` feature), which was a defect of the rule, fixed before the RED commit by limiting the rule to `sucrose-http` entries and pinned by a string test. GREEN: `833e239a`, all 5 pass.

## Names later plans rely on

New, kept exactly: `sucrose_http::Client` (`new(Option<&str>)`, `get_bytes(url, cap)`, `download_to(url, dest, cap, &AtomicBool, progress)`, `for_test(base_url)`, `for_test_with_user_agent(base_url, Option<&str>)`), `HttpError`, `ErrorKind`, `is_valid_user_agent`, `DEFAULT_USER_AGENT`, `CONNECT_TIMEOUT`, `READ_TIMEOUT`, `TOTAL_TIMEOUT`, `MIN_BYTES_PER_SECOND` (added by the review fix CO-2), `MAX_REDIRECTS`, `Progress`, feature `test-support`; `SystemSteps::new(user_agent: &str)` (`SystemSteps` is no longer a unit struct); test fixture `FakeServer::start(Vec<(&str, Route)>)`, `url()`, `at(path)`, `requests()`, `Route::{ok, status, redirect, without_length, truncated}`. No existing name was renamed or moved. A crate that wants the fixture server includes it with `#[path = "support/fake_server.rs"] mod fake_server;` from its own tests; `Client::for_test` is only available to a crate that lists `sucrose-http` with `features = ["test-support"]` in `[dev-dependencies]`.

## Decisions Made

See key-decisions. No D-id was reserved or added by this plan (it applies D-40 and D-03).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] rustls errors arrive as io errors, so the first TLS mapping returned Io**
- **Found during:** Task 1, the ignored live negative tests
- **Issue:** the three certificate refusals were correct (no body was returned) but classified `Io` ("io: invalid peer certificate: Expired"), so callers could not tell a TLS failure from a broken connection
- **Fix:** the io branch of `classify` matches rustls's own error messages (documented in the code and unit tested); a direct rustls dependency would have been a new direct dependency on a transitive crate (T-05-SC)
- **Files modified:** crates/sucrose-http/src/lib.rs
- **Verification:** the four live tests, `rustls_certificate_messages_are_tls_errors`
- **Committed in:** 6e6c52aa

**2. [Rule 1 - Bug] The first test-support rule of the policy flagged the root manifest**
- **Found during:** Task 2 RED run
- **Issue:** the root `[workspace.dependencies]` turns on GPUI's own `test-support` feature, which is not this crate's
- **Fix:** the rule only counts entries about `sucrose-http`; a string test pins the GPUI line as allowed
- **Files modified:** crates/sucrose-http/tests/policy.rs
- **Committed in:** 68db1cb1

### Choices inside the plan's freedom

- Redirects are followed by the crate, not by ureq (see key-decisions); the test client's origin rule and the product's https rule are then the same code.
- Task 2 is two commits (RED test, GREEN feat) as TDD requires, instead of one.
- `disable_verification` is scanned for in `crates/sucrose-http/src` too (the plan scans outside it); stricter and the crate does not use it.
- `docs/PORTING.md` (the updater row said "on ureq") was corrected, which the plan's file list did not name (orchestrator note 13).
- The first progress report of a download comes with the first bytes, not 250 ms later (needed to test cancel from the callback; harmless to the Portal's progress bar).

**Total deviations:** 2 auto-fixed (2 bugs found by the plan's own tests). **Impact on plan:** none on scope.

## Issues Encountered

None open. The two load-sensitive WebView2 tests of apps/sucrose/tests/portal.rs passed in the `cargo xtask ci` run.

## Known Stubs

None.

## Threat Flags

None. The new surface is the client itself (T-05-06..T-05-10 mitigated as the plan says: PlatformVerifier, no disable_verification, https only with checked redirects, caps and timeouts, test seam limited to 127.0.0.1 and to dev-dependencies, UA pattern check, one new crate family). The system proxy of Windows is not read: the pinned ureq can read a static one through its cargo feature `win-system-proxy`, which the workspace does not turn on, so today a user behind a proxy sets `HTTPS_PROXY`; the legacy app used the system proxy, and the choice waits for the maintainer (recorded in docs/FEATURES.md; corrected after the review, RP-2).

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- SEC-01 is built and tested but not marked: 05-18 marks it from this plan's tests and its own re-run (`requirements-completed: []`, as the plan says).
- Every later HTTP user (store, update check, report upload) depends on `sucrose-http` and can test against `FakeServer`.

## Post-execution review

Independent reviewers read the commits of this plan (`adff09f0..340f673b`) and skeptics confirmed six findings against the code. Five are fixed in full and one in part, one commit each. No public name was renamed; `sucrose_http::MIN_BYTES_PER_SECOND` is new.

- **CO-1** (also reported as MH-1 and RP-1), "An unresolved host is classified ErrorKind::Io, not Unreachable, and is never retried", `f7f3de08`: an io error of the request phase that is neither TLS nor a connection kind now asks one lookup of the host (`std::net::ToSocketAddrs` on a thread, given up after `CONNECT_TIMEOUT`; decided by the pure `classify_request_io`) and is `Unreachable` when the name does not resolve, so `get_bytes` tries it again; the agent also sets `timeout_resolve` to `CONNECT_TIMEOUT`, because ureq's connect budget starts after the lookup.
- **CO-2** (also reported as MH-3), "The shared agent has a fixed 30 minute total timeout, which the engine fetch did not have before", `d0117f5f`: the total time is no longer set on the agent but on every request: `get_bytes` gets `TOTAL_TIMEOUT`, and `download_to` gets the time its cap needs at `MIN_BYTES_PER_SECOND`, at least `TOTAL_TIMEOUT` (the pure `download_total`). N-2 below put the 30 minutes back on the agent; the time each call gets is the same.
- **CO-3**, "The fixture-server tests go through a proxy when a proxy environment variable is set", `6d671db2`: a test client (`Client::for_test`) is built with no proxy, so `ALL_PROXY`, `HTTPS_PROXY` or `HTTP_PROXY` on the machine cannot send its 127.0.0.1 requests elsewhere; the product client still reads them.
- **MH-2**, "Artifact must-have fails its literal check: tests/policy.rs does not contain the text disable_verification", `92019c49`: the policy test holds the token as one literal instead of two joined halves, so the plan's `contains` entry matches and the file's own exclusion from the scan is now exercised.
- **RP-2**, "The proxy note records a parity loss on an unchecked assumption: ureq 3.5.2 can read the Windows system proxy", `3084eb8e`: docs/FEATURES.md, the crate doc and COVERAGE.md now say that the pinned ureq can read a static Windows system proxy through its cargo feature `win-system-proxy`, that the workspace does not turn it on, that the legacy app used the system proxy and that the choice waits for the maintainer; the same statement is corrected under "Threat Flags" above. Cargo.toml and Cargo.lock are unchanged.
- **RP-3**, "The crate lists that say what exists were not updated for sucrose-http", `94c329d2` (in part): the status paragraph of docs/ARCHITECTURE.md lists `sucrose-http`. The second list, the `exists:` list of the Workspace line in CLAUDE.md, was not edited: see "Left to the maintainer".

Second round: the checker of the first round raised two minor points on the fix of CO-2 (`d0117f5f`). Both are fixed, one commit each, in crates/sucrose-http/src/lib.rs only; no public name changed.

- **N-1**, "The per-request total time has no test that can fail", `a87c3109`: the new unit test `a_request_that_gets_no_answer_ends_when_its_total_time_is_over` sends a request with a total of 200 ms to a local port that takes the connection and never answers, and expects `Unreachable` after at least half the total and well under `READ_TIMEOUT`.
- **N-2**, "Every request now carries a request-level config, so ureq never caches the rustls client config (minor, efficiency only)", `970d62d2`: the agent carries `TOTAL_TIMEOUT` again and the new private `Client::request` sets a total on the request only when it differs, so every `get_bytes` and a download with a cap of 112 MiB or less are agent-level calls, after which ureq keeps the TLS setup of the agent; the crate doc says which calls are agent-level, and the first-round test that expected no total on the agent is replaced by `the_agent_carries_the_total_time_of_an_agent_level_call` and `only_a_request_with_another_total_carries_a_config_of_its_own`.

### A value the maintainer may change

`sucrose_http::MIN_BYTES_PER_SECOND` = 64 KiB/s (65536 bytes per second, about 0.5 Mbit/s): the slowest average rate a download is given time for (the choice of 05-RESEARCH T6 item 7, "global per call class"). With it the 128 MiB installer cap gets 2048 s (34 minutes, was 30), the largest pinned engine archive (175156160 bytes) 2672 s (44.5 minutes, was 30, which needed 97 kB/s on average) and a 1 GiB cap 16384 s (about 4.5 hours, would have been 30 minutes). A higher rate shortens these; from about 75 kB/s on, the installer cap is at exactly 30 minutes again. `TOTAL_TIMEOUT` (30 minutes) stays the least total of every call.

### What ran for the fixes

- CO-1, before the fix: the new ignored test `live_unresolved_host_is_unreachable` (a name under the reserved `.invalid` domain, which needs no internet) failed in 0.12 s with "kind Io" and os error 11001, so the finding, which the reviewers had only read from the sources, holds on a run. After the fix: "kind Unreachable: the host could not be reached" with the same os error, in 4.6 s (three tries, the waits of 1 s and 3 s). The resolver of this machine does not answer `.invalid` names.
- CO-3, before the fix: `cargo test -p sucrose-http --test client` with `HTTPS_PROXY=http://127.0.0.1:1` (a closed loopback port; `WSLENV` carries the variable to the Windows test binary): 7 passed, 12 failed, every test that expects an answer of the fixture server got `Unreachable`. After the fix, same variable: 19 passed, 0 failed (5 ignored), `a_closed_port_is_unreachable` among them; the whole crate under the variable: 34 passed, 0 failed.
- `cargo test -p sucrose-http`: 34 passed, 0 failed, 5 ignored (10 in the library, 19 in tests/client.rs, 5 in tests/policy.rs; 27 before, the 7 new ones are unit tests of the library). `cargo test -p sucrose-http --test client -- --ignored live_`: 5 passed (the three certificate refusals are still `Tls`, the release list still arrives over validated TLS, the unresolved host is `Unreachable`). `cargo test -p xtask`: 179 passed, 0 failed, 1 ignored.
- `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`: exit 0. `gsd-tools verify artifacts` on 05-05-PLAN.md: 3 of 3 (before MH-2 the file did not hold the text its `contains` entry names).
- Only read, not run: Linux and macOS. The fixes add no `cfg` arm except one more use of the existing `test-support` one, and no OS code; clippy was run with and without the test targets, so both sides of that `cfg` are warning-free on Windows.
- Second round, N-1: with the request-level total taken out of `open` (not committed) the new test failed after 30.0 s with "timeout: per read"; with it the test takes 0.21 s. It ran 20 times in a row before and after N-2: 20 of 20 passed. The listener of the test never accepts and no thread serves it: the operating system completes the connection in its queue, so nothing can outlive the test.
- Second round, N-2, read in the sources of the pinned ureq 3.5.2: `src/tls/rustls.rs`, `get_cached_config`: an agent-level call builds the rustls config and stores it in the connector's `OnceLock`, and a request-level call takes the stored value when its `config_hash` equals the hash of the request's TLS config, else it builds its own and stores nothing; `src/agent.rs`, `new_request_level_config`: the config of a request is a clone of the agent's; `src/tls/mod.rs`, `impl Hash for TlsConfig` and `hash_value`: the hash covers the TLS fields only and uses a hasher with fixed keys, so the clone has the same hash; `src/unversioned/transport/mod.rs`, `DefaultConnector`: one `RustlsConnector` per agent, held by the pool that the clones of an agent share. With every request made request-level again (not committed) `only_a_request_with_another_total_carries_a_config_of_its_own` failed, and with no request made request-level it and the test of N-1 failed.
- Second round: `cargo test -p sucrose-http`: 36 passed, 0 failed, 5 ignored (12 in the library, 19 in tests/client.rs, 5 in tests/policy.rs; the 2 new ones are unit tests of the library). `cargo test -p sucrose-http --test client -- --ignored live_`: 5 passed, so an agent-level call still gets the release list over validated TLS and the three certificate refusals are still `Tls`. `cargo test -p xtask`: 179 passed, 0 failed, 1 ignored. `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`: exit 0; clippy of the crate without its test targets: exit 0.
- Second round, only read, not run: Linux and macOS (no `cfg` arm and no OS code is new), and the number of TLS setups itself: the fixture server speaks plain http, so no test counts them.

### Limits of the fixes

- The lookup of CO-1 runs only after a request has already failed with an io error that has no class. Behind a proxy that resolves names itself, such an error is then reported `Unreachable` instead of `Io` when the name does not resolve locally.
- The total time of CO-2 is per request of a redirect chain, as it was before (ureq counts it per call and this crate follows the redirects).
- N-1 proves the total of a request-level call. That `download_to` hands `open` the time of `download_total` and `get_bytes` the 30 minutes is still only read: a total of 30 minutes or more cannot be waited for in a test, and the 30 minutes of the agent are checked on its config alone.
- N-2: a client that only makes downloads whose cap needs more than 30 minutes at 64 KiB/s (above about 112.5 MiB) still sets TLS up for each new connection: the installer download of the service (128 MiB cap) and the fetch of a CEF archive (`xtask fetch-engines` builds one client per download). That is a few setups per download. The test of the choice reads the extensions of the request, where ureq 3.5.2 keeps a request's config (`src/request.rs`, `request_level_config`); a ureq that keeps it elsewhere fails that test and asks for a new read.

### Left to the maintainer

- RP-2: whether to turn on ureq's `win-system-proxy` feature (root Cargo.toml) or to keep it off as a deliberate change from the legacy app. What the feature reads: a static `ProxyServer` with `ProxyEnable` = 1 from the user's Internet Settings, once per client build, with `ProxyOverride` as the exceptions; no PAC, no WPAD; the value is used as `http://<ProxyServer>`, so a per-protocol value has to be checked before it ships. It would make `winreg` a runtime dependency of the shipped binaries (it is in the lock file already, as a build dependency).
- RP-3: add `-http` to the `exists:` list of the Workspace line in CLAUDE.md. The fixer did not write it: CLAUDE.md is the project's instruction file, and a change to it needs the maintainer's own word, not a review finding.

## Self-Check: PASSED

Files found: crates/sucrose-http/src/lib.rs, tests/client.rs, tests/policy.rs, tests/support/fake_server.rs, Cargo.toml. Commits `6e6c52aa`, `68db1cb1`, `833e239a` are ancestors of HEAD; `commits: 3` is measured from the ledger. Acceptance criteria re-run: `platform-verifier` in Cargo.toml (2), `RootCerts::PlatformVerifier` in lib.rs (2), `ureq::` in install.rs (0), `ureq` in apps/sucrose/Cargo.toml (0), `ureq::` in fetch_engines.rs (0), `ureq` in xtask/Cargo.toml (0), `sucrose-http` in ARCHITECTURE.md (2), `D-40` in FEATURES.md (2), the two SEC-01 concurrency tests listed.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-03*

---
status: resolved
trigger: "05-27 gate (maintainer's choice 2026-12-07 'Şimdi düzelt' = fix now): the sucrose-sysinfo lib test binary crashes with STATUS_ACCESS_VIOLATION when the new identity tests run beside the other tests"
created: 2026-12-07T20:06:34.543Z
updated: 2026-12-07T20:34:25.515Z
goal: find_and_fix
symptoms_prefilled: true
---

## Current Focus

status_note: "resolved by machine verification (the orchestrator waived the human-verify checkpoint for this bug); fix c1e59651, SUMMARY review 33d44e00"
reasoning_checkpoint:
  hypothesis: "wmi_info::query::first_instance (and storage::drives::read) open a wmi::WMIConnection on a thread that never initialised COM. When another thread of the process holds the MTA, the wmi crate's CoCreateInstance succeeds as an implicit MTA member and it skips its own CoIncrementMTAUsage pin, so the read's WbemLocator/IWbemContext/IWbemServices objects live only as long as that other thread's apartment; its CoUninitialize (audio/media worker end, a per-call platform helper) tears the MTA down mid-read -> 0xc0000005, CO_E_NOTINITIALIZED or a hang"
  confirming_evidence:
    - "probe: implicit-MTA thread + holder's CoUninitialize between connect and query = 10/10 access violations; same read inside the thread's own CoInitializeEx(MTA) = 10/10 ok"
    - "baseline: every crashed/hung run had the identity WMI read in flight; 9/9 crashes happened after the audio capture test (CoInitializeEx MTA ... CoUninitialize) finished"
    - "regression test through the helper: 10/10 red before the fix"
  falsification_test: "with the helper entering COM on the reading thread, the regression test still crashes, or the full lib binary still crashes in 60 runs"
  fix_rationale: "the reading thread itself holds an MTA reference (CoInitializeEx MTA, paired CoUninitialize after every COM object of the read is released), so no other thread's CoUninitialize can end the apartment the WMI objects live in; an STA caller (RPC_E_CHANGED_MODE) keeps its own apartment, which lives as long as its thread"
  blind_spots: "COM users outside sucrose-sysinfo that rely on the implicit MTA (none found by grep); the removed side effect of the wmi crate's fallback (a process-wide permanent CoIncrementMTAUsage + CoInitializeSecurity) - values proven identical, and nothing else found that depends on the pin"
  candidate_causes:
    - "code: implicit-MTA use in the WMI helper (confirmed)"
    - "code: identity.rs sid_text/user_name buffer handling writing out of bounds (eliminated: identity tests alone 20/20 ok and the probe crashes with no identity code at all)"
    - "environment: COM state of the machine / WMI service (eliminated: deterministic in-process repro, and the explicit-MTA path is 10/10 ok on the same machine)"
  and_gate: "yes: needs (1) a WMI read on a thread without its own COM init AND (2) another thread leaving the MTA while the read runs AND (3) no earlier pin of the MTA in the process (the wmi crate pins it forever only when it found no apartment) - which is why 05-27 (first WMI read in the lib binary, run beside the audio/media workers) exposed it"
next_action: "none: archived"

## Symptoms

expected: "cargo test --workspace --no-fail-fast is green; the sucrose-sysinfo lib test binary exits 0 on every run (it did in the six gates before 05-27)"
actual: "After 05-27 (054b50f9) the sucrose-sysinfo lib test binary (101 tests) exits with 0xc0000005 STATUS_ACCESS_VIOLATION in 12 of 20 runs of the full binary; 1 of the 20 runs hung until it was killed. With --skip identity: 20 of 20 ok. With only the identity tests: 20 of 20 ok. The 05-27 executor's own cargo xtask ci run happened to pass."
errors: "process didn't exit successfully: target\\debug\\build\\sucrose-sysinfo/<hash>/out/sucrose_sysinfo-<hash>.exe (exit code: 0xc0000005, STATUS_ACCESS_VIOLATION); note: test exited abnormally"
reproduction: "cargo test -p sucrose-sysinfo --lib --no-run, then run the newest target/debug/build/sucrose-sysinfo/*/out/sucrose_sysinfo-*.exe 20 times (exit code 0 = ok). The orchestrator's gate log: /tmp/claude-1000/s/947243566569/scratchpad/gate-05-27.log"
started: "05-27 commit 054b50f9 (crates/sucrose-sysinfo/src/identity.rs: model() -> wmi_info::query::first_instance(\"Win32_ComputerSystem\", \"Model\"); test this_machine_has_three_inputs_and_the_sid_is_a_sid). wmi_info::query was used before only by the payload.rs integration tests (a separate binary) and by the service's snapshot reads."

## Eliminated

- hypothesis: "identity.rs memory handling (GetUserNameW buffer, TOKEN_USER buffer, LocalFree of the SID text) writes out of bounds"
  evidence: "the identity tests alone pass 20/20 (orchestrator); the probe reproduces 10/10 crashes with no identity code, only a WMIConnection on an implicit-MTA thread; with the apartment guard the identity code is unchanged and 100/100 runs pass"
  timestamp: 2026-12-07T20:34:25.514Z
- hypothesis: "machine-specific WMI/COM state (service, security level) rather than code"
  evidence: "deterministic in-process repro flips from 10/10 crash to 10/10 ok by the reading thread's own CoInitializeEx alone, on the same machine and build"
  timestamp: 2026-12-07T20:34:25.514Z

## Evidence

- timestamp: 2026-12-07T20:06:34.543Z
  checked: "full lib binary x20, --skip identity x20, identity only x20 (orchestrator)"
  found: "12/20 crash (0xc0000005), 1 hang; 0/20; 0/20"
  implication: "the crash needs the identity tests and at least one other test of the binary running at the same time"

- timestamp: 2026-12-07T20:08:40.765Z
  checked: "wmi 0.18.4 src/connection.rs (create_locator_or_init, init_security) and src/context.rs"
  found: "WMIConnection::new calls CoCreateInstance(WbemLocator) first; only when it fails with CO_E_NOTINITIALIZED does it call CoIncrementMTAUsage (cookie dropped, never decremented) and CoInitializeSecurity. The doc says COM is never uninitialised by the crate. WMIContext::new is another CoCreateInstance. No COM init is done when the calling thread already resolves to an apartment, including the implicit MTA."
  implication: "a thread with no COM init that calls WMI while some other thread holds the MTA becomes an implicit MTA member with nothing keeping the MTA alive except that other thread"
- timestamp: 2026-12-07T20:08:40.765Z
  checked: "COM users of the lib test binary and of the product: grep CoInitializeEx/CoIncrementMTAUsage over crates/ and apps/"
  found: "sysinfo audio.rs and media.rs: CoInitializeEx(MTA) at worker start, CoUninitialize at worker end (tests start and stop them). sucrose-platform audio_session.rs and os_wallpaper.rs: CoInitializeEx(MTA)/CoUninitialize per call. wmi_info::query::first_instance and storage::drives::read open WMIConnection with no COM init of their own. identity::model goes through first_instance on the caller's thread (the store worker in the service, the test thread in the tests). Before 05-27 the lib test binary had no WMI user."
  implication: "the product has the same shape: the store worker (and the snapshot reads) can sit on an implicit MTA that a per-call CoUninitialize elsewhere tears down"

- timestamp: 2026-12-07T20:14:31.853Z
  checked: "baseline: the built lib test binary run 20 times (bash timeout 120 s; WSL shows 0xc0000005 as exit 5)"
  found: "8 ok, 9 access violations (exit 5), 2 hangs (timeout), 1 test failure: media art test panicked with a PNG DecodingError NoMoreImageData on an image it had just encoded in memory (heap corruption). In all 11 crash/hang runs the identity test this_machine_has_three_inputs... had not finished; in the 9 crashes audio::tests::the_capture_of_the_default_device_starts_and_stops... had finished (its worker ran CoInitializeEx MTA ... CoUninitialize) while the identity test was still in its WMI read; in both hangs the identity test and the audio capture test were both unfinished and the harness stopped starting new tests at 42/101 (consistent with a thread stuck in CoUninitialize holding the loader lock, which every new test thread needs)"
  implication: "the crash pairs the in-flight WMI read with the end of another thread's explicit MTA; the corrupted PNG shows writes into freed heap, not only a bad read"

- timestamp: 2026-12-07T20:15:48.283Z
  checked: "temporary probe tests in wmi_info.rs (not committed), each run alone in a fresh process 10 times: holder thread CoInitializeEx(MTA) -> test thread WMIConnection::new -> holder CoUninitialize -> test thread runs raw_query 20 times"
  found: "test thread with no COM init (implicit MTA): 10/10 exit 0xc0000005 before any query result. Same with the test thread in its own CoInitializeEx(MTA) for the whole read: 10/10 ok. No other MTA in the process (wmi crate takes its CoIncrementMTAUsage path): 10/10 ok"
  implication: "CONFIRMED deterministic mechanism: a WMI connection made on an implicit-MTA thread dies with the MTA when the last explicit MTA thread calls CoUninitialize; holding an explicit MTA reference on the reading thread for the length of the read removes the crash"

- timestamp: 2026-12-07T20:17:58.703Z
  checked: "temporary probe: one fresh process per path dumps the rows of the five queries the crate runs (Win32_ComputerSystem Model, Win32_BIOS, Win32_BaseBoard, Win32_Processor, Win32_LogicalDisk without FreeSpace) to files under target/probe-tmp and cmp compares them (values never shown): (a) the wmi crate's own path (CoIncrementMTAUsage + CoInitializeSecurity IMPERSONATE), (b) the thread in its own CoInitializeEx(MTA), so the crate skips CoInitializeSecurity"
  found: "the files are byte-identical (10 rows each, one Model row each)"
  implication: "entering the MTA in the helper does not change any value read, the model of the identity GUID included (D-32 holds)"
- timestamp: 2026-12-07T20:17:58.703Z
  checked: "new regression test wmi_info::tests::a_wmi_read_survives_another_thread_leaving_the_multithreaded_apartment (another thread enters/leaves the MTA every 2 ms while first_instance runs 20 times) against the unfixed helper, alone in a fresh process 10 times"
  found: "10/10 fail: 7 x 0xc0000005, 3 x panic 'WMI connect ... 0x800401F0' (CO_E_NOTINITIALIZED: the apartment vanished between the locator and the context CoCreateInstance)"
  implication: "RED: the test reproduces the product mechanism through the helper itself"

- timestamp: 2026-12-07T20:21:33.913Z
  checked: "after the fix: regression test alone x10; full lib binary x60 (timeout 120 s each); cargo fmt --all; cargo clippy --workspace --all-targets -D warnings; cargo test -p sucrose-sysinfo; the 05-27 identity cross-check (ignored store_ops identity test -> GUID file under target/, cmp with target/identity/dotnet.txt and the pre-fix rust.txt, values never shown)"
  found: "regression 10/10 exit 0; full binary 60/60 exit 0 (no crash, no hang, 54 s total); fmt no change; clippy exit 0; sysinfo lib 101 passed 1 ignored, payload 22 passed, visualizer 4 passed; GUID after the fix == .NET GUID == pre-fix Rust GUID"
  implication: "fix removes the crash and keeps the legacy identity (D-32)"

- timestamp: 2026-12-07T20:34:25.514Z
  checked: "knowledge base (late Phase 0 check, done after the diagnosis): grep COM/MTA/WMI"
  found: "windows-ci-red-05-18-f2 Part 2: an i686 CI run where the data_hub BIOS/motherboard WMI read returned SysInfoError::Os, left 'not proven'; that probe covered another thread HOLDING the MTA and parallel readers, never another thread LEAVING the MTA during a read"
  implication: "the mechanism found here is a plausible, unproven explanation of that CI failure too; the fix covers the snapshot reads as well"
- timestamp: 2026-12-07T20:34:25.514Z
  checked: "mutation at the fix site (rows() without the Apartment guard), then git checkout restore"
  found: "mutant: regression test 5/5 fail (3 x 0xc0000005, 2 x panic); full lib binary 0/10 ok (4 hangs, 3 x 0xc0000005, 2 x test failures, 1 x exit 116 = 0xC0000374 STATUS_HEAP_CORRUPTION). Restored: regression test 5/5 ok"
  implication: "the guard is what fixes it; the regression test kills the mutant"
- timestamp: 2026-12-07T20:34:25.514Z
  checked: "cargo test --workspace --no-fail-fast > target/vlog/debug-wmi-workspace.log; 40 more lib-binary runs"
  found: "exit 0, 3330 passed, 0 failed; 40/40 exit 0 (100/100 with the first 60)"
  implication: "no regression elsewhere"

## Resolution

root_cause: "wmi_info::query::first_instance (used by identity::model since 05-27) and storage::drives::read open a wmi::WMIConnection on a thread without its own COM initialisation. If another thread holds the multithreaded apartment at that moment, the wmi crate's CoCreateInstance succeeds through the implicit MTA and skips its CoIncrementMTAUsage pin, so the WMI objects depend on that other thread; when it calls CoUninitialize (sysinfo audio/media worker end, platform per-call COM helpers) the MTA is torn down mid-read: access violation, CO_E_NOTINITIALIZED, heap corruption or a hang"
fix: "wmi_info::query gets an Apartment guard (CoInitializeEx MTA on the reading thread, CoUninitialize in Drop after the connection and every COM object of the read are released; an STA caller (RPC_E_CHANGED_MODE) keeps its own apartment) and one rows() entry point that every WMI read of the crate goes through: first_instance (identity model, BIOS, motherboard, processor, battery) and storage::drives::read (which no longer opens WMIConnection itself). Regression test a_wmi_read_survives_another_thread_leaving_the_multithreaded_apartment"
verification:
  target_test: { result: pass, test: "crates/sucrose-sysinfo/src/wmi_info.rs tests::a_wmi_read_survives_another_thread_leaving_the_multithreaded_apartment", red_before: "10/10 fail", green_after: "10/10 + 5/5 ok" }
  mutation_check: { result: pass, mutant: "Apartment guard removed from query::rows (manual mutant; no Stryker for Rust)", mutant_killed: true }
  no_op_deletion: { result: pass, deletion_justified_by_rca: "n/a: the diff adds the guard; storage.rs only moves its WMIConnection use behind query::rows" }
  adjacent_tests: { result: pass, suites_run: ["cargo test -p sucrose-sysinfo (lib 101 passed 1 ignored, payload 22, visualizer 4, process_trace 1 ignored)", "cargo test --workspace --no-fail-fast (3330 passed, 0 failed)", "cargo clippy --workspace --all-targets -D warnings (exit 0)", "cargo fmt --all (no change)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  stability: "full lib test binary 100/100 exit 0 (timeout 120 s each, no hang); before: 8/20 ok"
  identity_unchanged: "store_ops identity GUID after the fix == .NET GUID (target/identity/dotnet.txt) == pre-fix Rust GUID, compared with cmp, never shown; rows of all five WMI queries byte-identical between the wmi crate's own path and the guarded path"
  guardrail_verdict: accepted
oracle_type: derived (the COM apartment contract: a read must not fail or crash when another thread leaves the MTA) plus implicit (no crash)
prevention:
  five_whys:
    - "code: why did the read crash? its COM objects lived in an MTA it did not hold -> why? the helper never initialised COM and the wmi crate only pins the MTA when it finds none -> why unnoticed? every earlier WMI read ran in processes where the crate's fallback pinned the MTA first (payload.rs, the service start) or no other COM user left the MTA"
    - "environment/test-shape: why now? 05-27 put the first WMI read into the lib test binary, beside the audio/media tests that enter and leave the MTA on worker threads"
  why_not_caught: "no gate existed for this class: no test ran a WMI read while another thread left the MTA; the 05-27 cargo xtask ci run passed by chance (about 45% of runs pass)"
  recurrence_guard: "regression test crates/sucrose-sysinfo/src/wmi_info.rs tests::a_wmi_read_survives_another_thread_leaving_the_multithreaded_apartment; one WMI entry point (wmi_info::query::rows, the only WMIConnection::new in the crate outside the ignored spike test); .claude/rules/platform-ffi.md line: never lean on the implicit MTA"
files_changed: [crates/sucrose-sysinfo/src/wmi_info.rs, crates/sucrose-sysinfo/src/storage.rs]

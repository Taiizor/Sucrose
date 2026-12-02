---
status: resolved
trigger: "CI windows runners: data_hub::tests::the_graphic_group_opens_the_counters_on_the_first_reading_and_lets_them_go_on_release fails with \"assertion failed: matches!(state.graphic, Held::Ready(_))\" at apps/sucrose/src/data_hub.rs:1655 (CI run 46792367485); it passes locally. Maintainer's unverified guess (translated from Turkish): GitHub's Windows runners are GPU-less virtual machines, so the GPU counters may not open; the test may assume a machine with a GPU."
created: 2026-12-02T16:16:49.936Z
updated: 2026-12-02T16:46:21.211Z
goal: find_and_fix
symptoms_prefilled: true
---

## Current Focus

hypothesis: "CONFIRMED and fixed: data_hub (branch A, observed on CI) and the sysinfo graphics tests (predicted from the local PDH probe; not observed on a runner)."
test: "done: target tests, revert/mutation runs, full Windows gate, Linux Docker check of sucrose-sysinfo"
expecting: "Next CI run after the maintainer pushes: both Windows jobs get past the sucrose unit tests; the guarded tests take the no-adapter arm there."
next_action: "none (archived). End-to-end confirmation is the next CI run on windows-latest and windows-11-arm, which needs the maintainer's push."
bug_class: Bohrbug
maintainer_decision: "2026-12-02 ~16:28Z: Option A (data_hub test two-arm, no product change); extend scope to payload.rs graphic tests with the same honest two-arm approach; portal.rs stays out of scope."
scope_note: "graphic.rs graphic_a_sampler_reads_a_percentage_for_an_adapter_of_this_machine (lib unit test of the same crate) was added to the payload.rs fix: same exposure (load().expect on a GPU-less machine) and it silently skipped a failing GraphicSampler::new on GPU machines; same two-arm guard."

reasoning_checkpoint:
  hypothesis: "The test fails on the runners because they have no non-Microsoft DXGI adapter, so resolve_adapter returns None and the hub is Held::Failed, while the test asserts Held::Ready without checking what the machine has."
  confirming_evidence:
    - "Microsoft DXGI docs: the always-present Basic Render Driver has VendorId 0x1414; resolve_adapter skips VENDOR_MICROSOFT (graphic.rs:59)."
    - "GitHub docs: standard hosted runners have no GPU; third-party runner probes (bathyal #5, VIctory #1919) list only the Basic Render Driver (0x1414/0x8c)."
    - "Local: resolve_adapter(\"\", [Microsoft-only]) is None (unit test passes); with Intel/NVIDIA the same data_hub test passes."
    - "CI: the first read returned Some with the six keys (1646-1654 passed), which on Windows only the Ready or Failed arms produce; the 2026-11-27 green run shows the runner's adapter list is non-empty."
  falsification_test: "A runner job that printed a DXGI adapter with a vendor id other than 0x1414 would refute it (then the failure would be in GraphicSampler::new / PDH). Option A's guard makes this observable: on such a runner the test would take the hardware arm and fail at Ready, not at Failed."
  fix_rationale: "The product behaviour (Failed + legacy unavailable payload when no hardware adapter exists) is correct and parity-true (D-002, legacy Specification.cs:377). The defect is the test's unconditional assumption; the fix makes the test assert the arm the machine actually calls for, using the hub's own selection functions."
  blind_spots: "No runner-side print of the adapter list from this repo's CI (no push allowed). Whether the PDH 'GPU Engine' counter set exists on the runners is unknown (matters for Option B and for sucrose-sysinfo payload tests that will run there for the first time)."
  candidate_causes:
    - "code (test): unconditional Held::Ready assertion in a cfg(windows) test that depends on hardware"
    - "environment: GPU-less Azure runner VMs (Basic Render Driver only)"
    - "code (product): resolve_adapter skipping Microsoft adapters - rejected as a cause, it is the legacy auto-fill rule and correct"
    - "config: DataSettings default stored name is empty, so no stored Microsoft adapter is matched by name - contributes to the arm taken, not a defect"
  and_gate: "yes: the failure needs both the GPU-less environment and the unconditional assertion; removing either (a GPU runner, or an honest assertion) removes the failure. Only the assertion is a defect."

## Symptoms

expected: "The test passes on every CI runner, including GitHub-hosted windows-latest (x64) and windows-11-arm, as it does on the maintainer's machine."
actual: "On both GitHub-hosted Windows runners the first state.read(DataGroup::Graphic) returns the six-key object (the key assertion at line 1654 passes, so it is either a real sample or sucrose_sysinfo::graphic_unavailable()), but state.graphic is not Held::Ready afterwards; the assertion at line 1655 fails."
errors: "thread 'data_hub::tests::the_graphic_group_opens_the_counters_on_the_first_reading_and_lets_them_go_on_release' panicked at apps\\sucrose\\src\\data_hub.rs:1655:9: assertion failed: matches!(state.graphic, Held::Ready(_))"
timeline: "The test was added in c25b9366 (2026-11-29, feat(04-61): processor and graphics loads reach the governor through the signal worker). Every CI run checked since then (46576535643, 46736151756, 46761858841, 46792367485, 46910614456) has both Windows jobs red at 'cargo test --workspace' on this test. It has never passed on a GitHub-hosted runner. It passes locally on the maintainer's Windows 11 machine (real GPU)."
reproduction: "Push to develop-rust; the CI workflow (rust.yml) runs 'cargo test --workspace' on windows-latest and windows-11-arm. Not reproduced locally: the maintainer's machine has a hardware GPU."

## Eliminated

- hypothesis: "Branch B: the runner has a hardware (non-Microsoft) adapter and GraphicSampler::new fails on the PDH 'GPU Engine' counter"
  evidence: "Microsoft documents the always-present Basic Render Driver as vendor 0x1414; GitHub documents no GPU on standard hosted runners; third-party probes (bathyal #5, VIctory #1919) see only the Basic Render Driver (0x1414/0x8c) on the Windows runner. Without a non-Microsoft adapter resolve_adapter returns None before GraphicSampler::new is called."
  timestamp: 2026-12-02T16:25:25.464Z

- hypothesis: "Branch C: GraphicSampler::new returns Unsupported and the group is skipped"
  evidence: "Unsupported exists only in the cfg(not(windows)) GraphicSampler; on the runners the .expect(\"the group reads\") at data_hub.rs:1646 and the key assertion at 1654 passed, so read() returned Some."
  timestamp: 2026-12-02T16:25:25.464Z

- hypothesis: "Timing / load flakiness (like the known service.rs restart test)"
  evidence: "The first read has no timing dependency (no sleep before line 1655); the test failed on every Windows runner job since it was added (5+ runs, both architectures) and never locally. Deterministic, environment-driven (Bohrbug)."
  timestamp: 2026-12-02T16:25:25.464Z

## Evidence

- timestamp: 2026-12-02T16:16:49.936Z
  checked: "CI run 46792367485 (head a6b5b609) job logs via gh api repos/Taiizor/Sucrose/actions/jobs/<id>/logs"
  found: "check (windows-latest): 695 passed, 2 failed (this test, plus service::tests::a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused at service.rs:11270); check (windows-11-arm): 696 passed, 1 failed (this test only). Panic at data_hub.rs:1655:9 on both."
  implication: "Deterministic on both Windows architectures. The service test failure appeared only once (windows-latest of this run) and is OUT OF SCOPE for this session (maintainer choice 2026-12-02: graphic test only)."

- timestamp: 2026-12-02T16:16:49.936Z
  checked: "Latest completed CI run 46910614456 (head d5f92f0e) Windows job logs"
  found: "Both windows-latest and windows-11-arm: 696 passed, 1 failed, the failure is this test only."
  implication: "Still failing on current code; the service test is flaky, not consistent."

- timestamp: 2026-12-02T16:16:49.936Z
  checked: "apps/sucrose/src/data_hub.rs SystemState::graphic() (around lines 670-711) and the test (lines 1637-1668)"
  found: "graphic() lists sucrose_platform::current().gpu_adapters(), filters with graphic_targets, resolves the stored adapter with sucrose_sysinfo::resolve_adapter. No target -> self.failed(..) + Held::Failed. GraphicSampler::new Err(Unsupported) -> returns None (would make the test's .expect at line 1646 panic, so not this path). Other Err -> Held::Failed. Either Failed path still returns Some(graphic_unavailable()), which has the same six keys, so lines 1646-1654 pass and 1655 fails."
  implication: "On the runners the state is Held::Failed via 'no hardware adapter' or a GraphicSampler::new error; the debugger must find which (and why) before choosing a fix."

- timestamp: 2026-12-02T16:16:49.936Z
  checked: "CI context"
  found: "Linux and macOS jobs never reached 'cargo test' in these runs (clippy failed first); quick task 261202-p5l fixed that build, and run 46919840887 (head 6d8881eb) was in progress at session start."
  implication: "Check whether this test is cfg(windows)-gated; if not, Linux/macOS test steps may hit it too once their clippy is green (GraphicSampler::new may return Unsupported there, making line 1646's expect panic)."

- timestamp: 2026-12-02T16:22:50.539Z
  checked: "CI run 46919840887 (head 6d8881eb) jobs via gh api .../runs/46919840887/jobs and job logs 143597914611 (windows-latest), 143597914369 (windows-11-arm), 143597914518 (ubuntu-latest), 143597914417 (macos-latest)"
  found: "ubuntu-latest, ubuntu-24.04-arm and macos-latest: 'Run cargo test --workspace' success (sucrose unit tests 688 passed, 0 failed). windows-latest and windows-11-arm: 696 passed, 1 failed, the failure is this test at data_hub.rs:1655:9. The test is #[cfg(windows)] (data_hub.rs:1637), so Linux/macOS compile it out (688 vs 696+1 tests)."
  implication: "Only Windows runs this test; Linux/macOS are green and not affected. No Linux/macOS change is needed."

- timestamp: 2026-12-02T16:22:50.539Z
  checked: "Order of test binaries in the Windows job logs (only one 'test result' line in 143597914611)"
  found: "cargo test --workspace stops at the first failing binary: the sucrose unittests (src/main.rs) run first and fail, so no later binary (sucrose portal/manifest tests, sucrose-platform, sucrose-sysinfo, ...) has run on a GitHub-hosted Windows runner since this test was added on 2026-11-29. The last windows-latest run whose test step succeeded is 46026096455 (2026-11-27, job 140597767148)."
  implication: "Runner-side evidence of the adapter list cannot come from the recent logs. Fixing this test will let later binaries run on the runners for the first time since 2026-11-29, including sucrose-sysinfo tests/payload.rs::the_graphic_group_has_the_legacy_keys_and_value_types and a_graphic_sampler_can_be_created_twice_in_one_process (added 2026-11-29 in d92df3be), which expect GraphicSampler::new to open the PDH 'GPU Engine' counter. They have never run on a runner."

- timestamp: 2026-12-02T16:22:50.539Z
  checked: "Job 140597767148 (windows-latest, 2026-11-27, test step green) log"
  found: "os_windows::gpu::tests::gpu_adapter_list_names_at_least_one_adapter ... ok and gpu_default_adapter_is_one_of_the_listed_adapters_when_a_device_exists ... ok on windows-latest."
  implication: "The runner's DXGI list is not empty (so the 'no graphics adapter' arm is reached through resolve_adapter skipping every adapter, not through an empty list). gpu_default_adapter returns early without a hardware D3D11 device, so it says nothing about the vendor."

- timestamp: 2026-12-02T16:22:50.539Z
  checked: "Code path data_hub.rs SystemState::graphic() (673-711), sucrose_sysinfo::resolve_adapter (graphic.rs:52-61), graphic_targets (signals.rs:49), DataSettings::default (graphic_adapter empty)"
  found: "With the default settings the stored name is empty, so resolve_adapter returns the first adapter whose vendor_id != VENDOR_MICROSOFT (0x1414) or None. None -> self.failed(Os{call: gpu_adapters, 'no graphics adapter'}) + Held::Failed, and the read returns graphic_unavailable() (six legacy keys). GraphicSampler::new Err(Unsupported) is cfg(not(windows)) only, so on Windows the first read is always Some; only the Ready/Failed choice depends on the machine."
  implication: "Branch A (only Microsoft adapters) and branch B (hardware adapter + PDH failure) both give exactly the observed symptom; nothing in the hub depends on timing or load (Bohrbug)."

- timestamp: 2026-12-02T16:22:50.539Z
  checked: "Maintainer machine adapters (pwsh Get-CimInstance Win32_VideoController)"
  found: "Intel UHD Graphics (VEN_8086), NVIDIA GeForce RTX 3050 Laptop GPU (VEN_10DE), Virtual Display Driver (ROOT\\DISPLAY, MikeTheTech)."
  implication: "Locally resolve_adapter finds a hardware adapter (Intel or NVIDIA), so the test takes the Ready path; this is why it passes locally."

- timestamp: 2026-12-02T16:23:58.625Z
  checked: "Microsoft DXGI overview (learn.microsoft.com/windows/win32/direct3ddxgi/d3d10-graphics-programming-guide-dxgi) and GitHub runner documentation (docs.github.com 'Supported runners and hardware resources'; GitHub changelog 2024-07-08 'GPU hosted runners are now generally available')"
  found: "Microsoft: from Windows 8 an adapter called 'Microsoft Basic Render Driver' is always present, render-only, VendorId 0x1414, DeviceId 0x8c. GitHub: standard hosted runners (windows-latest on Azure Standard_D4ads_v5-class VMs, windows-11-arm on Azure Arm64 VMs) have no GPU; a GPU (NVIDIA T4) exists only on paid larger runners configured through runner groups."
  implication: "On windows-latest and windows-11-arm every DXGI adapter is a Microsoft one (vendor 0x1414), which is exactly what resolve_adapter skips (VENDOR_MICROSOFT, graphic.rs:16 and 59)."

- timestamp: 2026-12-02T16:23:58.625Z
  checked: "Third-party CI reports of the DXGI list on GitHub-hosted Windows runners: T-Crypt/bathyal PR #5 (2026-11-23) and search summaries of Marvisak/VIctory PR #1919"
  found: "bathyal #5: 'The runner has no GPU: DXGI offers the Microsoft Basic Render Driver' (recognised by vendor 0x1414 / device 0x008C). VIctory #1919 (summary; the repo was not reachable through gh): the runner lists the Basic Render Driver twice, vendor 0x1414 device 0x8c, flags 0x0 and 0x2."
  implication: "Independent observations agree: no adapter with a non-Microsoft vendor id exists on the runner, so branch B (a hardware adapter whose PDH counters fail) cannot be reached there; branch A is the path."

- timestamp: 2026-12-02T16:25:25.156Z
  checked: "Local run (maintainer machine, Windows toolchain): cargo test -p sucrose-sysinfo --lib graphic > target/debug-ci-graphic-sysinfo.log; cargo test -p sucrose --bins the_graphic_group_opens > target/debug-ci-graphic.log"
  found: "sysinfo: 10 passed, including graphic_an_empty_or_unknown_stored_adapter_is_replaced_by_the_first_hardware_adapter, which asserts resolve_adapter(\"\", &[Basic Render (0x1414)]).is_none() (graphic.rs:385). The same unit test also passed on ubuntu-latest in run 46919840887. sucrose: the data_hub test passes locally (1 passed)."
  implication: "Both arms of the decision are exercised with the existing seam: a Microsoft-only list gives None (the 'no graphics adapter' arm, Held::Failed); a machine with Intel/NVIDIA gives Ready. The failure is fully explained by which arm the machine takes; there is no seam in SystemState::graphic() to inject a list end to end without a production change (it calls sucrose_platform::current() directly at data_hub.rs:679)."

- timestamp: 2026-12-02T16:25:25.156Z
  checked: "Legacy src/Project/Sucrose.Backgroundog/Helper/Specification.cs:377-379 and 488-512"
  found: "The legacy app auto-fills GraphicAdapter only when GraphicInterfaces.Any(); otherwise GraphicData keeps its defaults (State false)."
  implication: "The hub's Failed + graphic_unavailable() on a machine without a hardware adapter is the honest, parity-correct behaviour (D-002). The product code is not at fault; the test's unconditional Ready assertion is."

- timestamp: 2026-12-02T16:35:12.004Z
  checked: "crates/sucrose-sysinfo/src/graphic.rs GraphicSampler::new / load / sample (cfg(windows), lines 156-225), processor.rs pdh::Query (add/collect/array, lines 177-273), tests/payload.rs graphic tests (320-349)"
  found: "new() opens a PDH query, adds the wildcard counter \\GPU Engine(*)\\Utilization Percentage with PdhAddEnglishCounterW and collects once; any non-zero PDH status is Err(SysInfoError::Os{call: PdhAddEnglishCounter | PdhCollectQueryData}). It never looks at a real adapter (the payload tests pass a made-up LUID 0x00000000_0x00000000). load() returns Err(Os{PdhGetFormattedCounterArray, 'no instance list'}) when PdhGetFormattedCounterArrayW returns anything but SUCCESS/PDH_MORE_DATA; sample() then keeps the Tracker's initial figures (State false, Now 0, Max 0, Min 100). payload.rs the_graphic_group_has_the_legacy_keys_and_value_types needs new() Ok AND a collected instance list (asserts State true); a_graphic_sampler_can_be_created_twice_in_one_process needs new() Ok twice (keys only). The lib unit test graphic.rs:405 graphic_a_sampler_reads_a_percentage_for_an_adapter_of_this_machine returns early on new() Err but then calls sampler.load().expect(\"a reading\"), so it has the same exposure as payload test 1."
  implication: "On a machine where the GPU Engine object is unknown, both payload tests panic at .expect(\"the GPU counters open\"); where it is known but has no instances and PDH reports that as an error, test 1 fails at State true and graphic.rs:405 panics at load().expect. All three ran on no GitHub-hosted runner yet (the sucrose unittests binary fails first)."

- timestamp: 2026-12-02T16:35:12.004Z
  checked: "Local registry, read only: reg.exe query HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Perflib\\_V2Providers /s /f \"GPU Engine\""
  found: "The GPU Engine counter set (and GPU Adapter Memory, GPU Local/Non Local Adapter Memory, GPU Process Memory) belongs to the V2 provider {5c3b2414-fd1d-44fb-8b00-e3194209dd1a} 'GPU Performance Counters', ProviderType 1 (kernel mode), InstallType 1 (OS), ApplicationIdentity %SystemRoot%\\system32\\drivers\\dxgmms2.sys."
  implication: "The counter set is registered by the OS image, but its instances come from dxgmms2.sys, the WDDM 2.x video memory manager/scheduler, at run time. Whether a GPU-less Azure VM (Hyper-V video + Basic Render Driver) publishes any instance, and what PDH returns for a wildcard with zero instances, is not settled by the registry."

- timestamp: 2026-12-02T16:35:12.004Z
  checked: "Web research: Task Manager / GPU Engine counter requirements; PDH behaviour of a wildcard counter with no instances; GitHub runner reports"
  found: "Several sources (not Microsoft Learn) say the GPU Engine data needs a WDDM 2.0+ driver and that the Basic Render Driver has no engines to show. Microsoft documents PDH_NO_DATA from PdhCollectQueryData when a single named instance is missing; no source states what PdhAddEnglishCounter/PdhCollectQueryData/PdhGetFormattedCounterArray return for a registered kernel counter set with zero instances. No report of the GPU Engine counter on GitHub-hosted runners was found."
  implication: "Uncertain: on the runners new() may succeed with instances (tests pass), succeed with no instance list (payload test 1 and graphic.rs:405 fail) or fail (both payload tests fail). Per the orchestrator's rule for an uncertain answer, guard with the product's own adapter choice and assert the documented contract in the no-hardware arm."

- timestamp: 2026-12-02T16:35:12.004Z
  checked: "Product call sites of GraphicSampler::new: data_hub.rs:680-681, signals.rs:462 (target from service.rs:1357-1361), service.rs:1399-1401"
  found: "Every product path calls resolve_adapter(stored, graphic_targets(gpu_adapters())) first and never opens the GPU counters when it returns None (data hub: Held::Failed + graphic_unavailable(); governor: 'no graphics adapter to measure: the Graphic rule sees no load')."
  implication: "On a machine without a hardware adapter the product never reaches GraphicSampler::new, so the only honest assertion there is the API contract: Ok with the legacy shape, or Err(SysInfoError::Os), never a panic, never Unsupported on Windows. On a machine with a hardware adapter the counters must open (today's assertions)."

- timestamp: 2026-12-02T16:42:00.187Z
  checked: "Scratch PDH probe (uncommitted unit test in sucrose-sysinfo, removed afterwards; target/debug-ci-graphic-probe.log) through the crate's own pdh::Query: add, collect, 300 ms, collect, array"
  found: "\\GPU Engine(*)\\Utilization Percentage: add ok, collect ok, array Some(646). Unknown object \\GPU EngineX(*): PdhAddEnglishCounter 0xC0000BB8 (PDH_CSTATUS_NO_OBJECT). A registered object with zero instances (\\RemoteFX Graphics(*)\\..., \\RemoteFX Network(*)\\..., both registered here with no RDP session) and the GPU Engine wildcard narrowed to no match (zz_no_such*): add ok, but PdhCollectQueryData returns 0x800007D5 (PDH_NO_DATA) on every collection, array None."
  implication: "Settles the PDH side: on a machine whose GPU Engine set is missing OR has no instance, GraphicSampler::new fails with SysInfoError::Os (PdhAddEnglishCounter or PdhCollectQueryData), so the unguarded payload tests would panic at .expect(\"the GPU counters open\") there. Only a runner whose Hyper-V video / Basic Render driver publishes GPU Engine instances (WDDM 2.x) would pass them. Which of the two the runners are is still not observed (honest limit), but the guarded tests pass in both."

- timestamp: 2026-12-02T16:42:00.187Z
  checked: "Revert and mutation runs (scratch edits restored byte-exact from the scratchpad copies; logs target/debug-ci-graphic-mut-{R1,M1,M4,R2,C,D,E}.log)"
  found: "R1 (HEAD data_hub test + hub seeded Held::Failed, the state the runner reaches): FAILED with 'assertion failed: matches!(state.graphic, Held::Ready(_))', the CI panic. M1 (fixed test, guard flipped): FAILED at 'no adapter to measure: the group failed' (the no-hardware arm bites on a Ready hub). M4 (fixed test, hub seeded Failed, measured None): ok. R2 (HEAD sysinfo tests + zero-instance counter path): payload tests 1 and 2 FAILED at 'the GPU counters open: Os { call: PdhCollectQueryData, PDH status 0x800007d5 }'; graphic.rs:405 passed silently (its let-else skipped). C (fixed tests, zero-instance path, real guard = this machine has an adapter): graphic.rs:405 FAILED 'the GPU counters open on a machine with an adapter to measure' (cargo stopped after the lib binary; C2, the payload binary alone with the same mutant: both graphic payload tests FAILED with 'the GPU counters open on a machine with an adapter to measure: PdhCollectQueryData failed: PDH status 0x800007d5', log target/debug-ci-graphic-mut-C2.log). D (fixed tests, zero-instance path, guard false): 10 + 3 ok. E (fixed tests, unknown object, guard false): 10 + 3 ok."
  implication: "The fix turns the runner states (hub Failed; PDH no object / no data) into passes only when the product's own adapter choice says there is nothing to measure, and still fails on this machine (adapter to measure) for the same PDH errors, which the old graphic.rs:405 hid."

## Resolution

root_cause: "AND-gate of two conditions: (1) environment: GitHub-hosted windows-latest and windows-11-arm runners have no GPU, so DXGI lists only Microsoft adapters (Basic Render Driver, vendor 0x1414); (2) test defect: data_hub::tests::the_graphic_group_opens_the_counters_on_the_first_reading_and_lets_them_go_on_release asserts Held::Ready unconditionally (data_hub.rs:1655), i.e. it assumes a hardware adapter. With (1), sucrose_sysinfo::resolve_adapter(\"\", graphic_targets(gpu_adapters())) returns None (it skips VENDOR_MICROSOFT by design, legacy auto-fill parity), SystemState::graphic() takes the 'no graphics adapter' arm, sets Held::Failed and returns graphic_unavailable() (six legacy keys, so lines 1646-1654 pass). The product behaviour is correct (D-002); the test is not honest about machines without a hardware adapter."
root_cause_payload: "Same AND-gate for the sysinfo graphics tests (scope extended by the maintainer): tests/payload.rs the_graphic_group_has_the_legacy_keys_and_value_types and a_graphic_sampler_can_be_created_twice_in_one_process, and the lib unit test graphic.rs graphic_a_sampler_reads_a_percentage_for_an_adapter_of_this_machine, assume the PDH GPU Engine counter set opens and lists instances on every Windows machine. Its instances come from dxgmms2.sys (WDDM 2.x); a GPU-less runner may not publish them, and the product never opens these counters there (resolve_adapter returns None first). Not proven on a runner (they never ran there: the sucrose unittests binary fails first); fixed with the product-driven guard because the outcome is uncertain."
fix: "Test-only changes, no product code. (1) apps/sucrose/src/data_hub.rs the_graphic_group_opens_the_counters_on_the_first_reading_and_lets_them_go_on_release: computes the hub's own choice, sucrose_sysinfo::resolve_adapter(&settings.graphic_adapter(), &graphic_targets(&sucrose_platform::current().gpu_adapters())); Some -> today's assertions unchanged (Ready, State true with a name, new sampler for an unknown stored name, Empty on release); None -> Held::Failed after the first reading, the reading equals graphic_unavailable(), a stored-name change and a second reading stay Failed with the default and make no sampler (graphic_for empty, no retry before RETRY_AFTER), Empty on release. (2) crates/sucrose-sysinfo: [target.'cfg(windows)'.dev-dependencies] sucrose-platform (workspace path crate, so the tests can ask the platform for the adapters as the service does); payload.rs and graphic.rs get measures_an_adapter() = resolve_adapter(\"\", adapters of sucrose_platform::current().gpu_adapters()).is_some(); with an adapter to measure every former assertion holds and GraphicSampler::new / load must succeed (graphic.rs:405 no longer skips a failing new() silently); without one GraphicSampler::new may only fail with SysInfoError::Os (never a panic, never Unsupported on Windows), a sampler that opens still has the legacy keys/types and either a consistent sampled group or the legacy initial figures (Now 0, Max 0, Min 100), and two samplers in a row open alike."
verification:
  target_test: { result: pass, detail: "cargo test -p sucrose --bins the_graphic_group_opens: 1 passed (target/debug-ci-graphic.log); cargo test -p sucrose-sysinfo graphic: 10 lib + 3 payload passed (target/debug-ci-graphic-sysinfo.log)" }
  mutation_check: { result: pass, reason_if_skipped: "Stryker does not apply to Rust; hand-seeded mutants instead", mutant_killed: "M1 guard flip in data_hub (killed: 'no adapter to measure: the group failed'); product mutant GPU Engine path narrowed to no instance, real guard (killed by graphic.rs:405 and both payload tests: 'the GPU counters open on a machine with an adapter to measure'); logs target/debug-ci-graphic-mut-{M1,C,C2}.log" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, detail: "Test-only diff; the removed .expect calls and the let-else skip are replaced by match arms that keep every former assertion when an adapter is measured. The no-adapter arms accept only the documented outcome (Held::Failed + legacy default; SysInfoError::Os), justified by the RCA: the product never opens the counters there." }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast: 2625 passed, 1 failed (apps/sucrose/tests/portal.rs a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once, the known load-sensitive WebView2 exit-bound test; passed alone, target/debug-ci-graphic-portal-rerun.log)", "cargo clippy --workspace --all-targets -- -D warnings clean", "cargo fmt --all no change", "Linux Docker (rust 1.99.0, --locked): clippy -p sucrose-sysinfo --all-targets -D warnings clean, cargo test -p sucrose-sysinfo 117 passed (target/linux-check/debug-ci-graphic.log)"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, detail: "Simulated, because this machine has a hardware GPU: R1 HEAD data_hub test with the hub seeded Held::Failed (the runner state) fails with the CI panic text, M4 fixed test in the same state with no adapter passes; R2 HEAD payload tests with the GPU Engine wildcard narrowed to no instance (PDH_NO_DATA, the predicted runner state) fail, D/E fixed tests with no adapter pass. Honest limit: the real no-adapter arm runs only on a GPU-less machine; first real confirmation is the next CI run." }
  guardrail_verdict: accepted
  commits: [bbc9bc20 (data_hub test), dd566d45 (sysinfo tests + Windows-only dev-dependency + Cargo.lock)]
files_changed: [apps/sucrose/src/data_hub.rs, crates/sucrose-sysinfo/Cargo.toml, Cargo.lock, crates/sucrose-sysinfo/tests/payload.rs, crates/sucrose-sysinfo/src/graphic.rs]

## Fix Options (decided 2026-12-02 ~16:28Z: Option A, plus the sysinfo graphics tests; kept for the record)

Context for all options: the test is #[cfg(windows)], so Linux/macOS are not affected (run 46919840887: ubuntu-latest, ubuntu-24.04-arm and macos-latest test steps green). File to edit: apps/sucrose/src/data_hub.rs (git ls-files --eol: i/lf w/crlf -> restore CRLF after cargo fmt).

### Option A (recommended): the test asks the machine with the hub's own rule and asserts the matching arm

- What changes: only the test in apps/sucrose/src/data_hub.rs. Before the first read it computes `let hardware = sucrose_sysinfo::resolve_adapter("", &graphic_targets(&sucrose_platform::current().gpu_adapters())).is_some();` (the same functions SystemState::graphic() uses; no copy of the rule).
  - hardware == true: every current assertion stays as it is (Ready after the first read, second reading State true with a non-empty Name, an unknown stored name makes a new sampler with graphic_for updated, release -> Empty).
  - hardware == false: assert Held::Failed after the first read, the first and second readings equal sucrose_sysinfo::graphic_unavailable() (State false, empty Name/Manufacturer, Min 100), the state stays Failed on the second reading (no re-open before RETRY_AFTER), and release -> Empty.
- Coverage kept: the full Ready path on the maintainer machine (and any GPU machine) is unchanged. New: the 'no graphics adapter' arm (Failed + legacy unavailable shape + no retry storm) is covered on the runners, where it was never tested on Windows.
- Risks: the guard trusts gpu_adapters/graphic_targets/resolve_adapter, which have their own unit tests (sucrose-platform gpu tests, sysinfo graphic tests). The runner cannot prove the Ready path (honest limit: no GPU). A GPU machine whose PDH 'GPU Engine' counter is missing would still fail the test, which is a real defect for that machine, not a false failure. No production code, no CI-only flag, no test-only app flag, nothing faked.

### Option B: add a seam to SystemState for the adapter list and test both arms with injected lists

- What changes: production code in data_hub.rs: SystemState gets its adapter list from an injectable source (for example a `gpu_adapters: fn() -> Vec<GpuAdapter>` field defaulting to the platform, or a `graphic_with(&[GraphicTarget])` helper), plus two or three tests: a Microsoft-only list -> Failed + unavailable (deterministic on every machine), an injected hardware target with a made-up LUID -> Ready (needs only the PDH 'GPU Engine' counter set, not a GPU), and the real-list test guarded as in Option A.
- Coverage kept: everything in Option A, plus a deterministic Ready-path check on the runners.
- Risks: a production change made for testability (larger diff, review of the hub's constructor and the service path that builds it). The injected-hardware test depends on the runner having the PDH 'GPU Engine' counter set, which has never been checked there (see the note below); if it is absent the test fails on the runners for a new reason. An injected fake adapter is test data, not a faked app capability, but it is closer to the line the maintainer drew.

### Option C: accept either state (not recommended)

- What changes: assert `matches!(state.graphic, Held::Ready(_) | Held::Failed(_))` and check the Ready-only parts when Ready.
- Coverage: weaker. On a GPU machine a regression that sends the hub to Failed would pass silently, because the test no longer checks that the state matches the machine.

### Option D: #[ignore] the test as needing a GPU (not recommended)

- What changes: `#[ignore = "needs a hardware GPU"]`, run by hand.
- Coverage: lost in every normal cargo test run, including the maintainer's; contradicts the 'keep real coverage on GPU machines' constraint.

### Note for every option (outside this session's scope, but the maintainer should know)

cargo test --workspace stops at the first failing binary, and the sucrose unit tests run first. Since 2026-11-29 no later test binary has run on a GitHub-hosted Windows runner. Once this test passes, these run there for the first time: sucrose-sysinfo tests/payload.rs::the_graphic_group_has_the_legacy_keys_and_value_types and a_graphic_sampler_can_be_created_twice_in_one_process (both .expect("the GPU counters open"), which needs the PDH 'GPU Engine' counter set on Windows Server 2025 / Windows 11 Arm runners), plus apps/sucrose/tests/portal.rs, which failed on windows-11-arm on 2026-11-27 (an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen, use_plays_a_web_theme). Windows CI can stay red for those other reasons after this fix; they would need their own sessions.

## Follow-up CI risks (not fixed here; separate sessions)

- apps/sucrose/tests/portal.rs on windows-11-arm: an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen and use_plays_a_web_theme failed there on 2026-11-27 (recorded in this session's Fix Options note). portal.rs has not run on a GitHub-hosted runner since 2026-11-29 (the sucrose unit tests failed first), so with this fix it runs there again and may turn Windows CI red for its own reasons. Out of scope by the maintainer's choice.
- service::tests::a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused (service.rs:11270): failed once on windows-latest (run 46792367485), passed in the other runs; load-sensitive, known flaky.
- The WebView2 exit-bound tests in apps/sucrose/tests/portal.rs are load-sensitive locally too (one failed in this session's full run and passed alone).
- Every other test binary after the sucrose unit tests (sucrose-platform, sucrose-sysinfo, engine crates, ...) runs on the Windows runners for the first time since 2026-11-29; other hardware-reading tests (battery, storage, audio, media) have not been reviewed for GPU-less/headless runners in this session.
- The no-adapter arms added here are proven locally only through simulated states (seeded Held::Failed, narrowed PDH path, guard forced false); the first real run is the next CI run after the maintainer pushes.

## Prevention (blameless)

5-Whys, branched:
- environment: why did the test fail only on CI? GitHub-hosted Windows runners are GPU-less Azure VMs (Basic Render Driver only, vendor 0x1414). Why did nobody see that before the test landed? All local gates run on the maintainer's machine (Intel + NVIDIA), the only Windows machine the tests ever ran on.
- code (test): why did the test assume a GPU? It was written as a 'reads the machine' test next to the hub (04-61) and asserted the arm the authoring machine takes; the hub's own 'no graphics adapter' arm had no Windows test. Same for the sysinfo payload tests: they assumed the PDH GPU Engine set opens everywhere, though its instances come from WDDM 2.x drivers.
- process: why was the red Windows job tolerated for 3 days? Linux and macOS jobs were red at clippy too (fixed in 261202-p5l), so CI as a whole was red for known reasons, and cargo test --workspace stops at the first failing binary, which hid every later binary (including the sysinfo payload tests) from the Windows runners.

Why not caught: the local gate (cargo test --workspace on a GPU machine) cannot see a GPU-less machine; CI did catch it (red since 2026-11-29) but was already red on other platforms, and the first failing binary hid the rest.

Recurrence guard:
- apps/sucrose/src/data_hub.rs data_hub::tests::the_graphic_group_opens_the_counters_on_the_first_reading_and_lets_them_go_on_release (two arms by the hub's own resolve_adapter choice).
- crates/sucrose-sysinfo/tests/payload.rs the_graphic_group_has_the_legacy_keys_and_value_types, a_graphic_sampler_can_be_created_twice_in_one_process, and crates/sucrose-sysinfo/src/graphic.rs graphic_a_sampler_reads_a_percentage_for_an_adapter_of_this_machine (two arms by measures_an_adapter()).
- KB pattern: a Windows test that reads hardware must branch on the same capability probe the product uses (here resolve_adapter over the platform's adapters) and assert the product's honest outcome in the other arm; never assume the authoring machine's hardware. GitHub-hosted runners have no GPU (DXGI: Basic Render Driver only); a PDH counter set without instances fails PdhCollectQueryData with PDH_NO_DATA (0x800007D5), an unknown one PdhAddEnglishCounter with 0xC0000BB8.

## Orchestrator notes (environment)

- Maintainer machine: Windows 11 with a real GPU; tests run there through WSL (cargo is the Windows toolchain behind a wrapper). Write cargo test output to a file under target/ and read it; do not stream huge output.
- apps/sucrose/src/data_hub.rs uses CRLF line endings: preserve them when editing.
- Linux checks run in Docker per the linux-docker-check harness (rust image, ro mount, named volumes sucrose-linux-target/-registry/-rustup); only needed if the fix touches cfg-gated code paths.
- Do not hide the failure by skipping the test on CI only (no CI-only env flags or test-only app flags); a fix must keep real coverage on machines with a GPU and be honest on machines without one (D-002: report capabilities, never fake them).
- Project rules: cargo fmt --all, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace before finishing. Code, comments and commit messages in English.
- .planning/debug is gitignored by [Dd]ebug/: commit the session file with git add -f.
- Pushing needs the maintainer; do not push.

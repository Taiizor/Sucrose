---
phase: 05-m4-product-features
plan: 93
subsystem: packaging
tags: [windows-sandbox, xtask, update-trial, fixture-server, cmd, powershell]
requires:
  - phase: 05-m4-product-features
    provides: "05-92 package stages and names, 05-80 update module and trusted_keys, 05-82 InstallerRunner, 05-78 update-sign --test-key, 05-86 files.json"
provides:
  - "cargo xtask sandbox --trial round-e --packages <dir>: the .wsb, the payload and the 13 step files, nothing opened or run"
  - "cargo xtask serve-update --root <dir> --port <n>: std-only loopback fixture server for the v8 release list and the files, with Range"
  - "cargo xtask package --trial-update: the service built with the update-trial feature into target/update-trial"
  - "Cargo feature update-trial of sucrose: release base 127.0.0.1:8787 and the committed test keys, in no default or release build"
affects: [05-98, 05-99]
status: complete
plan_head_before: 96132acaf46e47d42748a0760fda0ee128bd13bc
plan_head_after: a871ec5744c9f0a4a220816d41b48feb3ee17686
commits: 4
actuals:
  tokens: 26000
  tasks: 2
  commits: 4
tech-stack:
  added: []
  patterns:
    - "a verification feature that swaps two functions (release_base, trusted_keys) and nothing else, proven absent from the default binary by grepping it"
    - "generated cmd and PowerShell text proven by tests that read it, plus a parse-only PowerShell syntax check"
key-files:
  created:
    - xtask/src/sandbox.rs
    - xtask/src/serve_update.rs
  modified:
    - xtask/src/main.rs
    - xtask/src/package.rs
    - xtask/src/update_keys.rs
    - xtask/src/fetch_engines.rs
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/update.rs
    - docs/ARCHITECTURE.md
key-decisions:
  - "The trial packages are cached in target/sandbox/trial-build (not inside round-e), so regenerating the trial folder does not rebuild them; --rebuild forces it."
  - "package --trial-update writes to target/package-trial unless --out is given, because a trial package carries the same release number as the real x64 package."
  - "The C# package size is the one the live release list names for the .exe (357,392,312 bytes), not the 342,270,463 of the plan text, which is the .7z."
requirements-completed: []
coverage:
  - id: D1
    description: "serve-update answers the release list and the files with Range 206, refuses paths outside the root and several Range requests at once"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "xtask serve_update::tests (a_range_request_gets_206_and_the_right_bytes, several_range_requests_of_one_file_at_once_each_get_their_own_bytes, the_release_list_names_the_local_assets, paths_outside_the_root_are_refused)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The update-trial feature reads 127.0.0.1:8787 and verifies with the test keys; a default build holds neither"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "sucrose update::tests (the_update_trial_build_reads_the_local_server_and_the_test_keys and a_trial_check_against_serve_update_reaches_installing with --features update-trial; a_default_build_reads_soferity_and_the_release_keys, a_default_build_refuses_a_test_key_signature)"
        status: pass
      - kind: other
        ref: "grep -a -c 127.0.0.1:8787: 0 in the default sucrose.exe and the release sucrose.exe, 1 in the trial binaries; cargo tree shows no test-keys in a normal build"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Sandbox trial folder is generated from one command with the C# package, the Rust and trial packages and the step files"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "xtask sandbox::tests (14 tests, the eight named in the plan among them)"
        status: pass
      - kind: other
        ref: "cargo xtask sandbox --trial round-e --packages target/package/x86_64 ran to the end; the 33 PowerShell lines of the step files parse (parse-only check)"
        status: pass
    human_judgment: true
    rationale: "The cmd lines were read, never run (D-08): that the steps do what they say inside Windows Sandbox is shown only by the maintainer's run in 05-99."
duration: 48 min
completed: 2026-12-15
---

# Phase 5 Plan 93: The Windows Sandbox trials as generated files Summary

**`cargo xtask sandbox` writes the whole Round E Sandbox trial (the `.wsb`, the payload with the live C# package, the Rust and update trial packages, the loopback update server and 13 step files), and the `update-trial` build of `sucrose` lets the update module find, download, verify and hand over N+1 from that server, which no default or release build can.**

## Performance

- **Duration:** 48 min
- **Started:** 2026-12-15T10:04:23Z
- **Completed:** 2026-12-15T10:52:00Z
- **Tasks:** 2
- **Files modified:** 9

## Accomplishments

- `serve_update.rs`: a std `TcpListener` server (one thread for each connection) on `127.0.0.1` only; `GET /v8/Kernel/Release` answers `<root>/release.json`, `GET /Release/<tag>/<name>` answers the file with `Range` (200, 206 with `Content-Range`, 416); a name that is not two plain names is a 404 before the file system is asked; `release_json` writes the v8 list with the local addresses.
- `update-trial` feature: `update::release_base()` and `update::trusted_keys()` switch by `cfg` (05-80's `trusted_keys` kept); the module's client is `Client::for_test_with_user_agent` with the feature and `Client::new` without; `UpdateDeps::http(base, client, bundle_root)` is the one constructor of the real sink, source, publisher check and runner, used by `product()` and by the trial test.
- `package --trial-update`: `trial_build_args` (`-p sucrose --features update-trial --target-dir target/update-trial`) next to `release_build_args`, which still holds no feature; the Portal and the elevated helper come from the ordinary release build; `package::build_trial_package(version, out)` builds the x64 trial package.
- `sandbox.rs`: the C# package (live list read, 357,392,312 bytes downloaded once into `target/sandbox/cache` and checked), the Rust packages found in `--packages` and its subfolders, trial packages N `26.11.22.1` and N+1 `26.11.22.2` with a test-key `.sig` over the `.exe` and the `.7z` (verified with `update-verify --test-keys`), `tools\xtask.exe`, `logon.cmd`, `pin.cmd` and steps 1 to 11, the `.wsb` with the host paths of this machine (under `target/` only).

## Task Commits

1. **Task 1 (tracer): the update trial**: RED `e3399a71` (serve-update and trial arguments), RED `dffa1a9d` (update module feature), GREEN `57536f6f` (feat).
2. **Task 2: the Sandbox generator**: `a871ec57` (feat; tests and implementation were written together, see Deviations).

**Plan metadata:** the docs commit that carries this file.

## What was run and what was only read

- Run: the 8 plan tests of Task 1 and the 8 of Task 2 by name (each "... ok"), 5 serve_update and 14 sandbox tests in all; the sucrose `update::` tests in the default build (33 pass) and with `--features update-trial --target-dir target/update-trial` (32 pass, the two trial tests among them); the default and trial `sucrose.exe` grep (0 and 1); `cargo tree` (no `test-keys`); `cargo clippy` on xtask and sucrose (default and trial); `cargo xtask ci` (fmt, clippy workspace, 4181 passed, 0 failed, 141 ignored, 96 binaries); the xtask test binary 60 times (`serve_update::` and `sandbox::`, 0 failures); `cargo xtask sandbox --trial round-e --packages target/package/x86_64` end to end twice (the second time rebuilding nothing), with two real trial package builds; `update-verify --test-keys` on the generated `.sig`; a parse-only PowerShell syntax check (`[Parser]::ParseInput`, nothing executed) of the 33 PowerShell lines of the step files: 0 errors.
- Only read, never run (D-08): every generated `.cmd` file, the `.wsb`, any package or installer. The cmd lines (labels, `start /wait`, `tar` on a `.7z`, `schtasks /Create`, the redirections) are checked by reading and by the tests that read them; whether they work inside the Sandbox is what 05-99's run shows.
- Network: one read of the real release list and one download of the C# package (340 MiB, size checked), nothing else; no write to any service. No server was left running (the tests' servers live inside the test process). The maintainer's real data, install and machine state were not touched; the packages were not executed.

## Names later plans rely on

- xtask: `sandbox::run`, `serve_update::{run, release_json, Server}`, `update_keys::sign_with_test_key(release, assets)`, `package::{trial_build_args(triple), build_trial_package(version, out), package_names_of_trial(version)}`, `fetch_engines::download` (now `pub(crate)`), `package --trial-update`.
- Sucrose: Cargo feature `update-trial`; `update::release_base()` (new), `update::trusted_keys()` (05-80's, switched by the feature), `UpdateDeps::http` (private), tests `update::tests::{the_update_trial_build_reads_the_local_server_and_the_test_keys, a_default_build_reads_soferity_and_the_release_keys, a_default_build_refuses_a_test_key_signature, a_trial_check_against_serve_update_reaches_installing}`; `the_product_module_verifies_with_the_release_keys_only` keeps its name with `#[cfg(not(feature = "update-trial"))]`.
- Tests: `serve_update::tests::{a_range_request_gets_206_and_the_right_bytes, several_range_requests_of_one_file_at_once_each_get_their_own_bytes, the_release_list_names_the_local_assets, paths_outside_the_root_are_refused, a_range_header_is_read_as_one_byte_range_and_anything_else_is_ignored}`, `package::tests::{only_the_trial_build_enables_update_trial, a_trial_package_goes_to_its_own_folder_unless_told_otherwise}`, 14 `sandbox::tests::*`.
- Generated (target/, not committed): `target/sandbox/round-e/round-e.wsb`; `payload/{classic,rust,trial,tools,steps}` (`trial/from/<N exe>`, `trial/release.json`, `trial/Release/v26.11.22.2/{exe,7z,sig}`); `out/`; the caches `target/sandbox/cache/<C# exe>` and `target/sandbox/trial-build/<version>/x86_64/` (use `--rebuild` after a source change); `target/package-trial` is the default `--out` of `package --trial-update`.
- Step outputs 05-99 reads: `C:\Out\<n>\done.txt`, `C:\Out\<n>\Log\copied.txt` (3, 6, 7, 10), `C:\Out\5\consent-before.txt`, `C:\Out\5\magic.txt`, `C:\Out\7\files.json`, `C:\Out\{5,7}\measure.csv` (`time,pid,name,working_set,private_bytes,cpu_seconds`), `C:\Out\<n>\{folders,app-folder,task-csharp,task-rust,run,userinit,shortcuts,uninstall,consent,gpu,processes,sucrose-json}.txt` (record steps), `C:\Out\{1,2,4,7,9,11}\install-exitcode.txt` and `exitcode.txt`, `C:\Out\{8,9}\uninstall-exitcode.txt`, `C:\Out\11\x86.txt`, `C:\Out\logon.txt`.
- Decision ids: none taken (D-063..D-066 are other plans').

## Deviations from Plan

**1. [Rule 1 - Bug in the plan text] The C# package size.** The plan names 342,270,463 bytes for `Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.0.exe`; the live list (and the committed fixture) name 342,270,463 for the `.7z` and **357,392,312** for the `.exe`. The generator takes the size the list names for the asset it downloads (the `.exe`), and the test pins 357,392,312. Found during: Task 2. Commit: `a871ec57`.

**2. [Process] Task 2 has no separate RED commit.** Its tests and the generator were written together and committed once; the tests did pass on first full run after four test-text corrections (wrong needles, never a product text change). Task 1 has two RED commits whose tests failed on their assertions (Range/404, trial feature off).

**3. [Rule 3 - Blocking] `run_cargo` runs in the workspace root.** The trial build uses a relative `--target-dir target/update-trial`, so every `package` cargo call now sets its working directory to the workspace root (it was the caller's). Commit `57536f6f`.

**4. [Rule 2 - Missing critical] The trial output folder.** `package --trial-update` would have written `target/package/x86_64/...26.11.22.1.exe`, the name of the real x64 package built by 05-92. It writes to `target/package-trial` unless `--out` is given (test `a_trial_package_goes_to_its_own_folder_unless_told_otherwise`).

**5. [Layout] The trial package cache is `target/sandbox/trial-build`, not `round-e/build`**, so the plan's `rm -rf target/sandbox/round-e` in the verify does not force two release builds.

**Total deviations:** 5 (one plan-text correction, one process note, three small additions). **Impact:** none on scope; every plan test and verify line passes.

## Issues Encountered

- A first `release_json` dead-code warning between the two tasks (used by the generator of Task 2) was bridged with a `cfg_attr(not(test), expect(dead_code))` that Task 2 removed.

## Risks for the Sandbox run (05-99), not checkable here

- Step 7 installs the trial package N (`26.11.22.1`) over the real package of the same version that step 5 installed: whether the setup of 05-86 accepts a same-version install is not known; step 7 records `install-exitcode.txt`.
- `tools\xtask.exe` needs the Visual C++ runtime; step 7 starts it only after N's setup ran (the setup downloads the runtime, 05-89), which needs the Sandbox's network.
- `tar` reading a `.7z` (steps 2 and 5), the exact silent switch `/s` of the C# bundle, and the `schtasks /Create` line for the C# Scheduler startup follow the plan and the C# sources; none was run.
- The Sandbox's PowerShell is 5.1: the lines avoid its known pitfalls (no BOM, `[char]34` for quotes) but ran under no 5.1 here beyond the parse check.

## Known Stubs

None.

## Threat Flags

None. `serve-update` binds `127.0.0.1` only and serves two path shapes; the test keys exist in the `update-trial` build only (T-05-199 mitigations verified by the tests and the binary grep).

## Next Phase Readiness

05-94..05-97 (translations) are independent of this plan; 05-98 and 05-99 use `sandbox`, `serve-update` and the step outputs above. Requirements SVC-03 and SVC-04 are not marked by this plan (`requirements-completed: []`), as the plan says.

## Self-Check: PASSED

- FOUND: xtask/src/sandbox.rs
- FOUND: xtask/src/serve_update.rs
- FOUND: xtask/src/package.rs
- FOUND: xtask/src/update_keys.rs
- FOUND: apps/sucrose/src/update.rs
- FOUND: apps/sucrose/Cargo.toml
- FOUND: target/sandbox/round-e/round-e.wsb
- FOUND: e3399a71
- FOUND: dffa1a9d
- FOUND: 57536f6f
- FOUND: a871ec57
- default-string:0
- i/lf    w/lf    attr/text=auto eol=lf 	apps/sucrose/src/update.rs
- i/lf    w/lf    attr/text=auto eol=lf 	xtask/src/sandbox.rs
- i/lf    w/lf    attr/text=auto eol=lf 	xtask/src/serve_update.rs

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*

---
phase: 05-m4-product-features
plan: 92
subsystem: packaging
tags: [packaging, installer, signpath, github-actions, authenticode, xtask, 7z]
requires:
  - phase: 05-m4-product-features
    provides: "05-86 package format and REQUIRED_FILES, 05-76 pe_imports, 05-80 authenticode_publisher, 05-91 version resources and SUCROSE_BUILD_VERSION"
provides:
  - "cargo xtask package for x86_64, i686 and aarch64 (stages binaries, installer, archive; --version, --print-version, --sign-dev, --out)"
  - "cargo xtask verify-package and check-imports --no-vc-runtime"
  - ".github/workflows/release.yml: two SignPath requests, nothing published"
  - "docs/RELEASE.md with the two SignPath artifact configurations; D-064; README Code signing policy"
affects: [05-93, 05-98, 05-99]
status: complete
plan_head_before: 6cb8dfec01621d7e878f098b21d3367e660e2fa2
plan_head_after: fa0981739fb8e3851d53f28b1d3c21aa9e0ad501
commits: 5
actuals:
  tokens: 45000
  tasks: 3
  commits: 5
tech-stack:
  added: []
  patterns:
    - "packaging split in stages so the signed bytes feed the next stage (programs, then installer, then archive)"
    - "verify reads a package back through sucrose_update::package and a signer closure (a fake in tests, the platform in the task)"
key-files:
  created:
    - xtask/src/package.rs
    - xtask/licenses/libmpv-source-offer.txt
    - .github/workflows/release.yml
    - docs/RELEASE.md
  modified:
    - xtask/src/main.rs
    - xtask/src/pe_imports.rs
    - xtask/src/fetch_engines.rs
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
    - docs/FEATURES.md
    - docs/README.md
    - .github/README.md
    - CLAUDE.md
key-decisions:
  - "D-064: release signing through SignPath Foundation (inserted between D-063 and D-065)"
  - "One SignPath request per stage for all three architectures (two approvals per release)"
requirements-completed: []
coverage:
  - id: D1
    description: "cargo xtask package builds the x64 installer and .7z from source and verify-package reads it back (607 files, 374 PE files all x64, four programs ProductName Sucrose and ProductVersion 26.11.22.1, no VC++ runtime import in the stub)"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "xtask package::tests (11 tests) and pe_imports::tests (9 tests)"
        status: pass
      - kind: other
        ref: "cargo xtask package --arch x86_64; cargo xtask verify-package <installer> (last line package ok); cargo xtask check-imports --no-vc-runtime <setup stub> (ok)"
        status: pass
    human_judgment: false
  - id: D2
    description: "release.yml signs the three architectures in two SignPath requests and publishes nothing"
    requirement: SVC-04
    verification: []
    human_judgment: true
    rationale: "The workflow has not run: its first run is the 05-98 step after the maintainer's push approval; only the YAML structure and the forbidden strings were checked here"
  - id: D3
    description: "D-064, the README Code signing policy, docs/RELEASE.md and the packaging docs"
    verification: []
    human_judgment: true
    rationale: "Text a human reads; the Foundation's wording conditions are judged by the Foundation"
duration: 29 min
completed: 2026-12-15
---

# Phase 5 Plan 92: Packages and the SignPath release workflow Summary

**`cargo xtask package` builds the Windows x86, x64 and ARM64 installers and `.7z` files under the legacy names from a payload of four programs, the engines and the license texts, `verify-package` reads them back, and `release.yml` signs them through SignPath in two requests without publishing anything.**

## Performance

- **Duration:** 29 min (the x64 release build of the programs took 5 min 34 s and the crt-static setup 3 min 21 s)
- **Started:** 2026-12-15T09:26:00Z
- **Completed:** 2026-12-15T09:56:00Z
- **Tasks:** 3 (plus a fix commit and a README wording commit)
- **Files modified:** 13 (2504 insertions, 55 deletions between plan_head_before and plan_head_after)

## Accomplishments

- `xtask/src/package.rs`: `package` (stages `all`, `binaries`, `installer`, `archive`; `--arch`, `--binaries`, `--installer`, `--version`, `--print-version`, `--sign-dev`, `--out`) and `verify-package`. The programs are built with `release_build_args(triple)` (`build --release --target <triple> -p sucrose -p sucrose-portal -p sucrose-elevate`), the setup with `RUSTFLAGS=-C target-feature=+crt-static` and `--target-dir target/setup`.
- The payload root holds exactly `sucrose.exe`, `sucrose-portal.exe`, `sucrose-elevate.exe` and `sucrose-setup.exe` (the crt-static stub, no overlay), then `libmpv-2.dll`, the CEF runtime files and `locales/`, `vlc/` and `licenses/`. The installer is the stub (its signature cut off when it was signed) plus payload and trailer; the `.7z` holds it.
- Real x64 package built on this machine: installer 369,615,768 bytes, `.7z` 348,012,347 bytes, 607 payload files. `cargo xtask verify-package` printed `ok trailer`, `ok name`, `ok programs`, `ok files` (607 files), `ok machine` (374 PE files, all x64), `ok version` (ProductName Sucrose, ProductVersion 26.11.22.1), `ok imports`, one `signer` line per non-plugin PE file (VideoLAN for libvlc, Microsoft for d3dcompiler, `no signature Windows trusts` for the rest, 360 plugin files counted), `ok upstream`, and the last line `package ok Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.1.exe`. `check-imports --no-vc-runtime` on the setup stub ended with `ok` (none of its imports is a VC++ runtime library).
- `pe_imports.rs`: `--no-vc-runtime`, the COFF machine type, the resource section reader and `strip_signature`.
- `.github/workflows/release.yml`, `docs/RELEASE.md` (steps, one-time SignPath setup, the artifact configurations `binaries` and `installers`), D-064, the README section "Code signing policy", ARCHITECTURE and FEATURES rows, CLAUDE.md non-negotiable 3 (only the closing clause).

## Task Commits

1. **Task 1: package and verify-package (tracer)** - `8633f097` (feat)
2. **Task 2: release workflow and RELEASE.md** - `eebdbd29` (feat)
3. **Task 3: D-064, README policy and docs** - `2e8ed603` (docs)
4. **Fix: a Portal test scans xtask/src for the crash feature name** - `13e1fb9a` (fix)
5. **README policy line in the Foundation's exact words** - `fa098173` (docs)

## What was run and what was only read

Run: `cargo test -p xtask -- package:: pe_imports::` (20 tests passed, 20 of 20 loops of that binary passed), `cargo fmt --all`, `cargo clippy -p xtask --all-targets -- -D warnings`, `cargo xtask fetch-engines --arch x86_64` (everything up to date), `cargo xtask package --arch x86_64`, `cargo xtask verify-package`, `cargo xtask check-imports --no-vc-runtime`, and `cargo xtask ci` (fmt, clippy -D warnings and `cargo test --workspace`: 4161 passed, 0 failed, 139 ignored in 96 test binaries, then the helper's import check ok). The Task 2 and Task 3 verify counts were run (see below). The YAML of `release.yml` was parsed with PyYAML under `python3 -I` (6 jobs, every `needs` names a job, every step has exactly one of `uses` and `run`, permissions `contents: read, actions: read`, trigger `push` only); grep counts: `workflow_dispatch`, `self-hosted`, `gh release` and `softprops/action-gh-release` 0, `runs-on: windows-11-arm` 1.

Not run: the package was never executed, opened or extracted for running (verify-package extracts to a scratch folder under target/ and reads, then removes it); `--sign-dev` and signtool were not run and no certificate variable was read; no push, tag, workflow run or SignPath call; the workflow itself (first run at the 05-98 step); the i686 and aarch64 packages (CI builds them); Linux and macOS clippy (no Docker run here; the new code is std only and every `cfg` arm is the same on every OS, but it was only read); the real authenticode signer was exercised by `verify-package` on the real x64 package only (tests use a fake signer).

## Names later plans rely on

- `xtask/src/package.rs`: `release_build_args(triple) -> Vec<String>` (pub), `run`, `run_verify`; constants `PROGRAMS`, `SETUP_EXE`, `SIGN_CERT_ENV` (`SUCROSE_SIGN_CERT`), `SIGN_PASSWORD_ENV` (`SUCROSE_SIGN_PASSWORD`); `package_names(target, version) -> (installer, archive, signature)`; `verify_with(installer, scratch, signer)`, `build_installer_image`, `check_program`, `strip_signature` use.
- `xtask/src/pe_imports.rs`: `machine`, `machine_name`, `MACHINE_I386`, `MACHINE_AMD64`, `MACHINE_ARM64`, `resource_bytes`, `strip_signature`, `check_no_vc_runtime`; `run` accepts `--no-vc-runtime` (no registry, any OS).
- `xtask/src/fetch_engines.rs`: `EngineFolders { libmpv_dll, cef_dist, vlc_dist }`, `engine_folders(arch, target_dir)`, and `triple`, `dist_fetched` now `pub(crate)`.
- Tests: `package::tests::the_payload_holds_the_four_exes_the_engines_and_the_licenses`, `package::tests::the_installer_and_archive_names_are_the_legacy_ones_for_each_arch`, `package::tests::the_sign_variables_are_never_printed`, `package::tests::a_package_verifies_and_a_changed_or_foreign_one_does_not`, `package::tests::the_release_build_names_its_packages_and_never_a_feature`, `package::tests::the_four_programs_are_the_ones_the_setup_requires` (reads `layout.rs`), `pe_imports::tests::no_vc_runtime_refuses_vcruntime_and_msvcp`, `pe_imports::tests::the_machine_type_is_read`.
- Paths: `target/package/<x86_64|i686|aarch64>/binaries/` (the four programs), `target/package/<arch>/<installer>.exe` and `.7z`; `target/setup/` (the crt-static setup build). Packaging reads the engines from `target/engines/` (not from `target/<profile>/`).
- Workflow artifacts: `binaries-<arch>`, `binaries-unsigned`, `binaries-signed` (folders `x86_64/`, `i686/`, `aarch64/`), `installer-<arch>`, `installers-unsigned`, `installers-signed`, `release-<arch>`. SignPath slugs: project `Sucrose`, policies `test-signing` and `release-signing`, artifact configurations `binaries` and `installers`, parameter `version`.
- Decision id taken: D-064, inserted in its numeric place between the D-063 entry and the D-065 entry (D-065 and D-066 already existed; no history was rewritten).

## Decisions Made

- Both signing requests cover all three architectures at once (one archive with a folder per architecture), so a release needs the two approvals 05-CONTEXT D-01 item 8 names, not six.
- The installer stage cuts the Authenticode signature off the signed `sucrose-setup.exe` to get the unsigned stub (`pe_imports::strip_signature`), so the workflow needs no extra unsigned-stub artifact; the payload keeps the signed program.
- Engines are collected from `target/engines/` (the `fetch-engines` caches) and not from the build folder, so a package does not depend on the files a development build placed there. Not shipped from the CEF dist: `CMakeLists.txt`, `README.txt`, `archive.json`, `bootstrap.exe`, `bootstrapc.exe`, `*.lib` and the include, cmake and wrapper folders; its `LICENSE.txt` and `CREDITS.html` go to `licenses/`.

## Deviations from Plan

**1. [Process] Task 1 has no separate RED commit.** The tests and the implementation of Task 1 were written together and committed once (`8633f097`); there is no `test(05-92)` commit and no RED evidence record. The five named tests exist and pass, but the failing-first order was not kept.

**2. [Rule 1 - Bug] A Portal test scans xtask sources.** `crash::tests::crash_test_feature_is_off_in_a_default_build` failed in `cargo xtask ci` because a doc comment in `package.rs` named a verification feature. Reworded; `cargo xtask ci` then passed. Commit `13e1fb9a`.

**3. [Rule 3 - Blocking] `fetch_engines.rs` and `docs/README.md` were touched though the plan's file list omits them.** Packaging needs the engine folders (`EngineFolders`, `engine_folders`, two `pub(crate)` items) and docs/RELEASE.md did not exist, so the docs index got a row. `xtask/Cargo.toml` and `Cargo.lock` did not change (no new package).

**4. Workflow shape.** One `sign-binaries` and one `sign-installers` job (all architectures in one request) instead of a request per architecture; an extra `binaries-arm64` job so `runs-on: windows-11-arm` is literal (the plan's verify greps it); a `verify-package` step at the end of each `archives` leg (not in the plan's job list); rust-cache is not used (it prunes `target/engines` and `target/setup`; the release build runs rarely). The SignPath `parameters` input is written as `version: "<value>"` as the action's own description says; the artifact configuration syntax (directories per architecture, `product-name`, `product-version="${version}"`) follows the plan's description and was not run against SignPath.

**5. The payload also carries `licenses/CEF-CREDITS.html`** (the Chromium third-party notices, 5 MB) and `licenses/libVLC-COPYING.txt` next to the four license texts the plan names.

**6. [Process] The Task 3 verify first counted 0 for the Foundation attribution line** (the link sat inside the sentence); the README now has the line as plain words (`fa098173`).

**Total deviations:** 6 (two process, one bug, one blocking, two shape changes). **Impact:** none on the plan's goal; the x64 package builds and verifies.

## Issues Encountered

None beyond deviation 2. Disk: E: had 102 GB free at the start and 96 GB after the package (the x64 package and release build use about 6 GB). The package and the scratch folder of verify-package live under `target/` and are not committed.

## Authentication Gates

None.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model (T-05-195..198): the workflow reads `SIGNPATH_API_TOKEN` only in the gate step and the SignPath step, no step prints it, and the `--sign-dev` values are redacted from signtool output (`the_sign_variables_are_never_printed`).

## For /gsd-verify-work and the maintainer

- The first run of `release.yml` is the 05-98 step. Pushing this commit range to `develop-rust` changes the workflow file, so it starts a test-signing run (a real SignPath submission) as soon as the maintainer pushes; without the secret and the variable it builds the programs and stops before the first request.
- The two artifact configurations in `docs/RELEASE.md` must be pasted into SignPath by the maintainer; the README "Code signing policy" must reach `develop` before the release certificate is requested (its privacy policy link points at `develop`).
- Requirements: `requirements-completed: []` as the plan says; SVC-04 and SVC-03 are marked by 05-98 and 05-99.

## Next Phase Readiness

05-93 can test `package::release_build_args` and build the N+1 package with `--version`; 05-98 runs the workflow once and `verify-package` on the three CI packages.

## Self-Check: PASSED

- Created files exist: xtask/src/package.rs, xtask/licenses/libmpv-source-offer.txt, .github/workflows/release.yml, docs/RELEASE.md.
- Commits 8633f097, eebdbd29, 2e8ed603, 13e1fb9a, fa098173 are ancestors of HEAD.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*

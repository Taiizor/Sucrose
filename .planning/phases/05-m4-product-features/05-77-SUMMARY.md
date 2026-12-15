---
phase: 05-m4-product-features
plan: 77
subsystem: packaging
tags: [update, ed25519, ring, signature, trust-anchor, d-11, d-12]
requires:
  - phase: 05-m4-product-features
    provides: "05-76 (the elevated helper); ring 0.17.14 already locked through rustls"
provides:
  - "crates/sucrose-update: the update signature file (strict parse), the canonical signed text and verify against a trusted key set"
  - "keys::RELEASE_KEYS (empty until 05-98), keys::TEST_KEYS (cfg(test) or test-keys), the committed test key pair"
  - "signature::sign and UpdateSignature::to_json (cfg(test) or signing)"
affects: [05-78, 05-79, 05-80, 05-92, 05-93, 05-98, 05-99]
actuals:
  tokens: 8800
  tasks: 2
  commits: 2
plan_head_before: 3e6b3d71d27b305a6abe1fc88e8b178caabda57f
plan_head_after: ce43358b55cdca72157c8d24b9be74991bb2fdcb
commits: 2
tech-stack:
  added: ["ring 0.17.14 as a workspace dependency (already locked, no new package)"]
  patterns:
    - "feature-gated signing and test keys with cfg(any(test, feature)) so the unit tests need no feature"
    - "canonical signed text instead of signing the JSON"
key-files:
  created:
    - crates/sucrose-update/Cargo.toml
    - crates/sucrose-update/src/lib.rs
    - crates/sucrose-update/src/signature.rs
    - crates/sucrose-update/src/keys.rs
    - crates/sucrose-update/tests/fixtures/test-keys.txt
  modified:
    - Cargo.toml
    - Cargo.lock
    - docs/ARCHITECTURE.md
key-decisions:
  - "No decision entry: D-063 (the signature format) is written by 05-78; D-063 is still the next free id"
requirements-completed: []
status: complete
duration: 9 min
completed: 2026-12-15
coverage:
  - id: D1
    description: "A signed two-asset release verifies end to end: assets, canonical text, Ed25519 with a test key, .sig JSON, parse, verify against the key set (active and backup roles)"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-update signature::tests::a_signature_over_both_assets_verifies_with_the_active_key; signature::tests::a_signature_by_the_backup_key_verifies_and_names_the_backup_role"
        status: pass
    human_judgment: false
  - id: D2
    description: "Any change of name, size, digest, release or arch, an unknown key id, and an empty trusted set are refused with distinct errors"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "signature::tests::a_changed_name_size_digest_release_or_arch_fails; signature::tests::an_unknown_key_id_is_refused_before_any_check; signature::tests::an_empty_trusted_key_set_refuses_every_signature"
        status: pass
    human_judgment: false
  - id: D3
    description: "The strict file format: other format or version, bad sizes and digests (boundary 0 and 1 GiB), release, arch, key and name rules; JSON round trip with lower-case hex; canonical text in name order"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "signature::tests::a_file_of_another_format_or_version_is_refused; sizes_and_digests_outside_the_format_are_refused; a_release_arch_key_or_name_outside_the_format_is_refused; the_json_round_trips_with_lower_case_hex; the_signed_message_is_the_canonical_text_in_name_order"
        status: pass
    human_judgment: false
  - id: D4
    description: "The product's key set fails closed and never holds a test key; the key id is the first 8 bytes of the SHA-256 of the key; the fixture public keys match their seeds"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "keys::tests::the_release_keys_never_contain_a_test_key; the_key_id_is_the_first_eight_bytes_of_the_sha256_of_the_key; the_fixture_public_keys_match_their_seeds; the_fixture_says_it_is_a_test_key_pair"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 77: The update signature format Summary

**The sucrose-update crate: a strict Ed25519 update signature file over a canonical text of release, arch, key id and every asset's name, size and SHA-256, verified against a two-key trusted set that is empty (fail closed) until 05-98.**

## Performance

- **Duration:** 9 min
- **Started:** 2026-12-15T01:38:50Z
- **Completed:** 2026-12-15T01:47:00Z
- **Tasks:** 2
- **Files modified:** 8 (5 new in the crate, Cargo.toml, Cargo.lock, docs/ARCHITECTURE.md)

## Accomplishments

- `signature::parse` reads the confirmed format strictly (format and version first, known fields only, four-part release, x64/x86/ARM64, 16-hex key id, 128-hex signature, plain unique asset names, sizes up to 1 GiB, lower-case 64-hex digests, at most 64 KiB and 64 assets); `signed_message` builds the canonical text with the assets in byte order of the names; `verify` answers the role of the key (empty set, unknown id and bad signature are distinct errors).
- `keys`: `RELEASE_KEYS` is an empty const slice, `TEST_KEYS` is a `LazyLock` parsed from the committed fixture, `key_id` is the first 8 bytes of the SHA-256 of the key.
- `sign` and `to_json` exist only with `cfg(test)` or the `signing` feature; `TEST_KEYS` only with `cfg(test)` or `test-keys`.
- The committed test pair (two random seeds from `os.urandom`, public keys derived with ring by a throwaway test that was removed) is in `crates/sucrose-update/tests/fixtures/test-keys.txt`; its header says it is a TEST key pair that no release build trusts. No other key was created; no file of the maintainer was read.
- ARCHITECTURE names the crate in the status paragraph and the crate list.

## Task Commits

1. **Task 1: signed two-asset release verifies end to end (tracer)** - `f729cd32` (feat)
2. **Task 2: crate builds without features, ARCHITECTURE names it** - `ce43358b` (docs)

## What was run, what was only read

Run: `cargo test -p sucrose-update` (14 tests, no features) and with `--features signing,test-keys` (14 tests); the eleven named tests each print `... ok` (checked with the plan's grep loop); `cargo clippy -p sucrose-update --all-targets -D warnings` clean with no features, with each feature alone and with both; `cargo build -p sucrose-update`; `cargo xtask ci` (fmt, clippy, tests, import check) exit 0. Only read, not run: nothing is built for Linux or macOS here (the crate is pure Rust with ring, which rustls already builds there; no cfg arm exists, so no target-specific unused code is possible). No FFI or OS call exists in the crate, so the 20-run loop of note 4 was not needed.

Feature hygiene: `cargo tree -e features -i sucrose-update` shows no dependent at all (only itself with `default`), and a grep over every `Cargo.toml` outside `src/`, `exp/` and `target/` finds `test-keys` and `signing` only in the crate's own `[features]` table. No workspace member enables them. 05-78 (xtask) and 05-93 (update-trial) must keep that true.

`git diff Cargo.lock` adds only the `sucrose-update` package (dependencies ring, serde, serde_json, sha2 0.11.1, thiserror 2.0.21); `ring` stays one package at 0.17.14.

## Names later plans rely on

- Crate `sucrose-update`, workspace entry `sucrose-update` and `ring = "0.17.14"`; features `signing` and `test-keys`.
- `sucrose_update::signature`: `FORMAT`, `VERSION`, `MAX_PACKAGE_BYTES` (1 GiB), `Arch { X64, X86, Arm64 }` with `as_str` (`x64`, `x86`, `ARM64`) and `from_text`, `SignedAsset { name, size, sha256 }`, `UpdateSignature { release, arch, key, assets, signature: [u8; 64] }`, `SigError { Malformed(String), UnknownFormat, UnknownKey, NoTrustedKey, BadSignature }`, `parse(&[u8]) -> Result<UpdateSignature, SigError>` (takes bytes), `signed_message(release: &str, arch: Arch, key: &str, assets: &[SignedAsset]) -> Vec<u8>`, `verify(&UpdateSignature, &[TrustedKey]) -> Result<KeyRole, SigError>`, `sign(seed: &[u8; 32], release: &str, arch: Arch, assets: Vec<SignedAsset>) -> UpdateSignature` (not validated: a caller that writes the file reads it back through `parse`), `UpdateSignature::to_json() -> String`.
- `sucrose_update::keys`: `KeyRole { Active, Backup }`, `TrustedKey { pub role, pub public: [u8; 32] }`, `RELEASE_KEYS`, `key_id(&[u8; 32]) -> String`, `TEST_KEYS` (a `LazyLock<[TrustedKey; 2]>`, active first, use `TEST_KEYS.as_slice()`).
- Fixture `crates/sucrose-update/tests/fixtures/test-keys.txt`: comment lines, then four `name=<64 lower-case hex>` lines `active.seed`, `active.public`, `backup.seed`, `backup.public` (named keys, not positional); xtask reads the seeds from it at run time (05-78).
- Tests: the eleven named ones plus `signature::tests::a_release_arch_key_or_name_outside_the_format_is_refused`, `keys::tests::the_fixture_public_keys_match_their_seeds`, `keys::tests::the_fixture_says_it_is_a_test_key_pair`.

## Decisions Made

None - followed plan as specified (D-063 is written by 05-78).

## Deviations from Plan

None - plan executed exactly as written. Interface details the plan left open (an `Arch` enum rather than a string, `parse` taking bytes, `signature` held as 64 bytes, named fixture lines rather than positional ones, extra bounds of 64 KiB, 64 assets and 255-byte plain names) are recorded above.

## Issues Encountered

- Cargo prints `warning: workspace (manifest) generated 1 warning` (`unused_workspace_dependencies`) for the `sucrose-update` workspace entry until a member uses it; 05-78 (xtask) removes it. It is a cargo warning, not a rustc or clippy one, so `-D warnings` and `cargo xtask ci` pass.
- The plan's exact-name grep can miss one line when cargo's stderr line "Doc-tests" interleaves into the test list (note 4); a rerun passed every name. Nothing in the code is racy.

## Known Stubs

None. `RELEASE_KEYS` is empty on purpose (fail closed) until 05-98 fills it from the maintainer's own command.

## Threat Flags

None beyond the plan's threat model; no network, file or OS surface was added.

## Next Phase Readiness

05-78 can build the xtask signing command and write D-063. No blocker.

## Self-Check: PASSED

Files exist (crate sources, fixture, ARCHITECTURE edit); commits f729cd32 and ce43358b are in HEAD.

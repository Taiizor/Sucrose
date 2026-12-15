---
phase: 05-m4-product-features
plan: 78
subsystem: packaging
tags: [update, naming, release-list, xtask, ed25519, d-06, d-11, d-12, d-063]
requires:
  - phase: 05-m4-product-features
    provides: "05-77 (the update signature format, keys::RELEASE_KEYS, the committed test key pair)"
provides:
  - "sucrose_update::naming: legacy asset and tag names, the port of the C# updater's matching rule"
  - "sucrose_update::release: the v8 release list, channel choice, the installer and .sig of this build's architecture"
  - "xtask update-keys (--embed), update-sign (--test-key), update-verify (--test-keys)"
  - "docs/DECISIONS.md D-063 (the update signature format)"
affects: [05-79, 05-80, 05-92, 05-93, 05-98, 05-99]
actuals:
  tokens: 20100
  tasks: 2
  commits: 2
plan_head_before: 42e1a72bdc2191337de66cfaaf2ea8f4051c2c0c
plan_head_after: db4378ba019021f337af706d6167c327c4c2ff23
commits: 2
tech-stack:
  added: ["ring and sucrose-update as xtask dependencies (sucrose-update with feature signing only); sucrose-core as a dependency of sucrose-update; no new Cargo.lock package"]
  patterns:
    - "the C# Contains matching rule ported as a test oracle (csharp_pick) while the Rust updater picks exact names"
    - "private key material only from a file named by SUCROSE_UPDATE_KEY, outside the workspace, never named in a message"
    - "xtask reads the committed test pair at run time so the test-keys feature is never unified into a workspace build"
key-files:
  created:
    - crates/sucrose-update/src/naming.rs
    - crates/sucrose-update/src/release.rs
    - crates/sucrose-update/tests/fixtures/release.json
    - xtask/src/update_keys.rs
  modified:
    - crates/sucrose-update/src/lib.rs
    - crates/sucrose-update/Cargo.toml
    - xtask/src/main.rs
    - xtask/Cargo.toml
    - Cargo.lock
    - docs/DECISIONS.md
    - docs/ARCHITECTURE.md
key-decisions:
  - "D-063 is the entry taken (the planned number was the next free one): the update signature format"
requirements-completed: []
status: complete
duration: 12 min
completed: 2026-12-15
coverage:
  - id: D1
    description: "Asset and tag names are the D-06 legacy ones, and the C# matching rule (.NET_11.0 first, .NET_Framework_4.8 fallback, Contains) picks the Rust installer or archive of each architecture and never the .sig, in every order of the release's assets, and still picks the C# assets of the live list"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "sucrose-update naming::tests::the_csharp_rule_picks_the_rust_installer_and_never_the_sig; naming::tests::the_live_release_list_still_gives_the_csharp_assets_to_the_csharp_rule; naming::tests::the_names_are_the_legacy_ones"
        status: pass
    human_judgment: false
  - id: D2
    description: "Tags need four numeric parts; the version of this build has four parts"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "naming::tests::a_tag_needs_four_numeric_parts_and_no_digits_in_a_suffix; naming::tests::the_version_of_this_build_has_four_parts"
        status: pass
    human_judgment: false
  - id: D3
    description: "Release channel choice, greater-version rule, and the installer and signature asset of this architecture (or NoAssetForArch)"
    requirement: SVC-03
    verification:
      - kind: unit
        ref: "release::tests::the_release_channel_takes_the_first_non_prerelease; the_prerelease_channel_takes_the_first_entry; only_a_greater_version_is_an_update; the_installer_and_signature_of_this_architecture_are_found; a_release_without_this_architecture_says_so; the_live_list_is_read_and_unknown_fields_are_ignored"
        status: pass
    human_judgment: false
  - id: D4
    description: "update-keys refuses a folder inside the workspace and an existing key file and prints public keys only; update-sign and update-verify round-trip with the test key, fail without --test-keys and after one appended byte; --embed fills only an empty RELEASE_KEYS; no message names the key path"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "xtask update_keys::tests::keys_are_refused_inside_the_workspace; the_key_path_is_never_printed; sign_then_verify_round_trips_with_the_test_seed; embed_writes_two_public_keys_into_an_empty_release_set_only"
        status: pass
      - kind: other
        ref: "the plan's verify script: update-sign --test-key, update-verify --test-keys (verified Active), update-verify without it (fails), one appended byte (fails), update-keys --out target/78-keys (refused), cargo tree gate"
        status: pass
    human_judgment: false
  - id: D5
    description: "xtask depends on sucrose-update with signing only: cargo tree names no test-keys feature"
    requirement: SVC-03
    verification:
      - kind: other
        ref: "cargo tree --workspace -e normal,build,features -i sucrose-update --prefix none (output below)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The D-063 decision entry"
    verification: []
    human_judgment: true
    rationale: "A written decision; the maintainer reads it (the format itself is the one the maintainer confirmed on 2026-12-15)"
---

# Phase 5 Plan 78: Release names, release choice and the update key commands Summary

**The legacy Sucrose_Bundle asset names with the C# matching rule ported and proven over every asset order and the live list, the release list with Release/PreRelease choice and the exact installer and .sig of this build, and xtask update-keys, update-sign and update-verify (test key only here), with the signature format recorded as D-063.**

## Performance

- **Duration:** 12 min (2026-12-15T01:52Z to 02:04Z)
- **Tasks:** 2
- **Files:** 4 created, 7 modified (this plan's commits: 11 paths)

## Accomplishments

- `naming`: `installer_name`, `signature_name`, `tag_of`, `release_text`, `parse_tag`, `csharp_clear`, `csharp_pick`. The signature name has no framework token and no installer extension, so no order of a release's assets lets the C# rule pick a .sig; the same rule over the live list (trimmed fixture, 6 releases, 36 assets) still picks the C# assets.
- `release`: `parse_releases` (lenient, size-capped), `choose` (first non-prerelease for Release, first entry for PreRelease, greater-version rule, exact asset names), `Choice::{UpToDate, Update, NoAssetForArch}`.
- xtask `update-keys` (PKCS#8 plus .pub hex, refused inside the workspace or over an existing key; prints the public keys and key ids only; `--embed` fills the empty `RELEASE_KEYS` in rustfmt's own layout, checked before any key file is written), `update-sign` (key from `SUCROSE_UPDATE_KEY` or `--test-key`; the written file is read back through `parse` and verified with the key's own public key), `update-verify` (signature, then size and SHA-256 of every given asset, and every signed asset must be given).
- D-063 written; ARCHITECTURE updated (the sucrose-update row and the xtask list).

## Task Commits

1. **Task 1: names, release choice, key commands** - `cb235c47` (feat)
2. **Task 2: D-063 and ARCHITECTURE** - `db4378ba` (docs)

## Decisions Made

- D-063 is the decision number taken (D-062 was the last entry before it).
- `choose` answers `UpToDate` for an empty channel or a tag that is not four numeric parts (the three-variant `Choice` of the plan has no "no usable release" case); 05-80 may refine that if it wants to show an error for an unreadable tag.
- The Rust updater picks the exact D-06 name; `csharp_pick` (the `Contains` rule) exists as the test oracle, so a look-alike name cannot be picked.
- Keys: a PKCS#8 file is read with ring and its seed is taken from the fixed v2 layout, then cross-checked against the key ring parsed.

## Deviations from Plan

- **[Rule 1 - Bug] Lint and test-assertion fixes during the task:** clippy's `chunks_exact_to_as_chunks` rejected `chunks_exact(2)` (changed to `as_chunks`); my first `..` assertion in `keys_are_refused_inside_the_workspace` assumed an error on Windows, where `std::path::absolute` resolves `..` lexically, so the test now asserts the resolved placement. Both in `cb235c47`.
- **Interface difference:** `update_keys::test_pair` returns `Result<([u8; 32], Vec<TrustedKey>), String>` (a read or parse failure is an error, not a panic). `naming::ArchToken` is an alias of `signature::Arch`; `this_build_arch()` and `arch_of_target(&str)` give the token of a build (`None` for an architecture without a package).
- **TDD:** the plan's task 1 is marked tdd, but no separate RED commit was made (tests and code were written together and committed once); the failing-before state is not recorded.
- **Docs:** ARCHITECTURE.md was edited because two of its sentences ("the update check and the download are still planned", the xtask list) would have been incomplete. D-025 was not edited (decisions are append-only; D-063 states that it supersedes the sentence).

**Total deviations:** 2 auto-fixed, 1 interface note, 1 process note.

## Verification run (what ran, what was only read)

- Ran: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo xtask ci` (exit 0; the workspace test run: 3933 passed, 0 failed, 139 ignored, 90 binaries; 3918 before this plan, so 15 new); the plan's verify script (named tests, the sign and verify chain, the key refusals, the cargo tree gate) printed all-ok.
- The plan's exact-name grep is fragile: cargo's "Doc-tests" stderr line interleaved into the test list and a name was missing on 2 of 7 runs (a different test each time); a rerun passed, and a direct `cargo test -p sucrose-update` listed every test ok.
- Not run: nothing touched a real key, `SUCROSE_UPDATE_KEY`, the network beyond one read of `/v8/Kernel/Release` (to trim the fixture), SignPath, ../Certificate or any machine state. The loop-20x rule for FFI tests does not apply (no OS call).
- `git diff` of `crates/sucrose-update/src/keys.rs` for this plan is empty: `RELEASE_KEYS` is still empty.

`cargo tree --workspace -e normal,build,features -i sucrose-update --prefix none`:

```
sucrose-update v26.11.22+1 (crates/sucrose-update)
sucrose-update feature "default" (command-line)
xtask v26.11.22+1 (xtask)
xtask feature "default" (command-line)
sucrose-update feature "signing"
xtask v26.11.22+1 (xtask) (*)
```

No `test-keys` feature is present.

## Names later plans rely on

- `sucrose_update::naming::{ArchToken (= signature::Arch), Extension::{Executable, Compressed}, installer_name(arch, release: &str, extension), signature_name(arch, release), tag_of(LegacyVersion) -> Option<String>, release_text, parse_tag(&str) -> Option<LegacyVersion>, csharp_clear, csharp_pick, arch_of_target, this_build_arch() -> Option<ArchToken>, FRAMEWORK_NET_11, FRAMEWORK_NET_FRAMEWORK_48}`
- `sucrose_update::release::{Asset {name, size, url}, Release {tag, prerelease, assets}, Channel::{Release, PreRelease}, Choice::{UpToDate, Update {version, installer, signature}, NoAssetForArch}, ReleaseError, parse_releases(&[u8]), choose(list, channel, running: LegacyVersion, arch, extension)}`
- `crates/sucrose-update/tests/fixtures/release.json` (the trimmed live list)
- xtask `update-keys`, `update-sign`, `update-verify`; `update_keys::test_pair(root) -> Result<(seed, Vec<TrustedKey>), String>`; `SUCROSE_UPDATE_KEY`; key file names `sucrose-update-active.pk8`, `-backup.pk8`, `.pub`
- `docs/DECISIONS.md` D-063 (next free id is D-064)

## Issues Encountered

None beyond the fixed lint and the flaky exact-name grep above.

## Known Stubs

None.

## Threat Flags

None: the new surface is the three xtask commands (T-05-161, T-05-162, T-05-163, T-05-212 mitigated in the tests above).

## Next Phase Readiness

05-79 onward can name and choose a release and sign it with the test key; 05-98 runs `update-keys --embed` and `update-sign` for real.

## Self-Check: PASSED

- Files exist: naming.rs, release.rs, release.json, update_keys.rs (checked below by the commit listing); commits `cb235c47` and `db4378ba` are in HEAD.

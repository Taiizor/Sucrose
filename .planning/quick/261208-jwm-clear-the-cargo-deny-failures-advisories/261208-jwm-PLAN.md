---
phase: quick-261208-jwm
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - Cargo.lock
  - Cargo.toml
autonomous: true
requirements: [FND-01]  # marked Complete in Phase 1 (CI green incl. cargo-deny); this clears the advisories that turned the deny job red, the status does not change

estimate:
  tokens: 35000  # estimate-calibration 2026-12-08: factor 1, 0 samples, applied false
  raw_tokens: 35000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "Cargo.lock holds exactly one serde_json, at 1.0.157 with checksum debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc, and exactly one pin-project-lite, at 0.2.19 with checksum f120c8d5021b34abd2f2ffd7ee96687cbcd6c54a3e68d86b6169f4a5cd480ffe (the crates.io values read at planning time); no other package entry of the lock file changed"
    - "The serde_json line of [workspace.dependencies] in Cargo.toml requires 1.0.157 with the preserve_order feature kept, under a comment naming RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659, and cargo metadata --locked accepts the manifest and the lock file together"
    - "cargo deny --all-features check with cargo-deny 0.22.2 (the version the CI deny job's EmbarkStudios/cargo-deny-action@v2 installs) exits 0 in the Linux container on the committed tree and reports advisories ok, bans ok, licenses ok, sources ok, with no vulnerability error and no yanked-crate warning"
    - "deny.toml is byte-identical to HEAD: no [advisories] ignore entry was added and the yanked policy was not changed"
    - "On Windows cargo build --workspace, cargo clippy --workspace --all-targets -- -D warnings, cargo fmt --all --check and cargo test --workspace --no-fail-fast (output in a file) pass; in the Linux container cargo clippy --workspace --all-targets --locked -- -D warnings passes on Rust 1.100.1"
    - "One commit holds exactly Cargo.toml and Cargo.lock (LF); nothing is pushed"
  artifacts:
    - path: Cargo.lock
      provides: "serde_json 1.0.157 and pin-project-lite 0.2.19, the advisory-free and non-yanked releases"
      contains: "debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc"
    - path: Cargo.toml
      provides: "the serde_json workspace floor raised to the first release that fixes all three serde_json advisories"
      contains: "serde_json = { version = \"1.0.157\", features = [\"preserve_order\"] }"
  key_links:
    - from: Cargo.toml
      to: Cargo.lock
      via: "the caret requirement 1.0.157 in [workspace.dependencies] matches the locked serde_json, so cargo metadata --locked passes and no later cargo update can fall back below the patched release"
    - from: Cargo.lock
      to: deny.toml
      via: "cargo deny reads every locked package against the RustSec advisory database and the crates.io yank state under the [advisories] policy of deny.toml (version 2, yanked = warn), the same check the CI deny job runs"
---

<objective>
Clear the two cargo deny findings that make the deny job the only red job of CI run 47933974493 on develop-rust: the serde_json 1.0.154 vulnerabilities (RUSTSEC-2026-0649 and RUSTSEC-2026-0650 in that run, plus RUSTSEC-2026-0659, published after it, which the live database now reports too) and the yanked pin-project-lite 0.2.18. Do it with lock file updates to the fixed, non-yanked releases (serde_json 1.0.157, pin-project-lite 0.2.19) and a raised serde_json floor in [workspace.dependencies], never with an ignore entry.

Purpose: CI requirement FND-01 includes cargo-deny; the deny job has failed on every push since the advisories were published (05-21 and 05-33 recorded it and left it alone). RUSTSEC-2026-0650 is a stack overflow when a Value is parsed from untrusted input, and the product parses untrusted JSON (store index from the network, theme files from archives, web wallpaper messages), so the update matters beyond the red job.

Output: one commit with Cargo.toml and Cargo.lock; gitignored logs under target/quick-261208-jwm/ (deny before and after, build, clippy, tests, Linux clippy) that the SUMMARY quotes. STATE.md is left to the quick workflow's own docs commit.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.claude/rules/cargo.md
@deny.toml
@Cargo.toml
@rust-toolchain.toml
@.github/workflows/rust.yml

Planning-time observations (2026-12-08, live; they guide the work, the live runs in Task 1 decide it):

- CI run 47933974493, job deny (id 147029552430, read with gh api .../actions/jobs/147029552430/logs): cargo-deny 0.22.2 from EmbarkStudios/cargo-deny-action@v2, default arguments --all-features check. Result line: advisories FAILED, bans ok, licenses ok, sources ok. Errors: RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (serde_json); warning: yanked pin-project-lite. Two license-not-encountered warnings for deny.toml lines 22 and 28 (GPL-3.0-or-later and Unicode-DFS-2016 in the allow list) are warnings only and out of scope.
- RustSec advisory-db (raw files under crates/serde_json): RUSTSEC-2026-0649 patched >= 1.0.157; RUSTSEC-2026-0650 patched >= 1.0.157; RUSTSEC-2026-0659 (assigned 2026-12-07, after that CI run; bool map keys, undefined behaviour) patched >= 1.0.156. So 1.0.157 is the first release free of all three. No advisory file exists for pin-project-lite; 0.2.18 is yanked on crates.io, 0.2.19 (2026-12-02) is not, and the upstream CHANGELOG says 0.2.12 to 0.2.18 were yanked for a bug fixed in 0.2.19 (it now rejects some PinnedDrop/project_replace/Drop syntaxes that were wrongly accepted).
- Other advisory-db entries since 2026-11-20 were checked against Cargo.lock: the only other crate present is sevenz-rust2 0.25.0, and RUSTSEC-2026-0624 is patched >= 0.21.1, so it is not affected.
- crates.io: serde_json 1.0.157 published by dtolnay, rust_version 1.71, MIT OR Apache-2.0, checksum debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc, same dependency list as 1.0.154 (itoa ^1.0, memchr ^2, serde ^1.0.220, serde_core ^1.0.220, zmij ^1.0, optional indexmap ^2.2.3 and foldhash ^0.2); the lock already has serde 1.0.229, serde_core 1.0.229, indexmap 2.14.2. pin-project-lite 0.2.19: rust_version 1.37, Apache-2.0 OR MIT, no dependencies, checksum f120c8d5021b34abd2f2ffd7ee96687cbcd6c54a3e68d86b6169f4a5cd480ffe. Both MSRVs are far below the pinned 1.100.1 (D-056). serde_json 1.0.155 to 1.0.157 release notes: arbitrary_precision Number fix, buffered Display writes, the bool-map-key error message fix, the RawValue fixes; the workspace uses neither RawValue nor raw_value nor arbitrary_precision (grep over crates, apps, xtask: no hit).
- Cargo.lock at HEAD: one serde_json entry (1.0.154), one pin-project-lite entry (0.2.18); 50 packages depend on pin-project-lite (tokio, hyper, ureq, gpui-pre, the macOS-only gpui-pre-macos and gpui-fast-macos, ...). Cargo.toml line 73 is the only serde_json requirement; members use workspace = true. Cargo.toml and Cargo.lock are i/lf w/lf.
- cargo-deny is not installed on Windows. 05-21 ran it in the Linux harness (rust:latest, checkout mounted read-only, named volumes sucrose-linux-target, sucrose-linux-registry, sucrose-linux-rustup); the tool lived in the throwaway container layer, so this plan installs it under /target/cargo-tools inside the sucrose-linux-target volume, where it stays for later runs. Image rust:latest is present locally (2 weeks old); Docker 29.10.1.
- Package legitimacy (no RESEARCH.md for a quick task; checked at planning time through the crates.io API): serde_json 1.0.157 [VERIFIED: existing dependency, same publisher as 1.0.154], pin-project-lite 0.2.19 [VERIFIED: existing transitive dependency, upstream CHANGELOG documents the release], cargo-deny 0.22.2 [VERIFIED: published by embark-studios, the exact version the CI action runs]. No new crate name enters the graph, so no blocking legitimacy checkpoint is needed.

Planner contributions (orchestrator addendum): api-coverage, the detector (api-coverage.cjs --json over this plan body, run with bun) returned detected false, so no COVERAGE.md is needed (no external API is integrated; the task changes two lock entries); assumption-delta, not applicable (a quick task has no ROADMAP phase section, and no identity model changes); schema-gate, no ORM schema files, skipped; security, threat_model below at ASVS level 1, block on high.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Tracer, live deny baseline, lock update to serde_json 1.0.157 and pin-project-lite 0.2.19, deny green in the CI-equivalent container, commit</name>
  <files>Cargo.lock, Cargo.toml</files>
  <precondition>docker info exits 0 (Docker Desktop running) and git status --short -- Cargo.toml Cargo.lock deny.toml prints nothing; otherwise stop and ask the maintainer.</precondition>
  <reversibility rating="reversible">A lock file and a workspace floor change; git revert of one commit restores the old versions.</reversibility>
  <action>
1. Create the scratch folder target/quick-261208-jwm (gitignored). All logs of this plan go there.

2. Live baseline (the advisory database is mutable state, so the scope is decided here, not from the observations in context). Run the container from the repository root, checkout mounted read-only: docker run --rm --pull never, mount the current directory at /src read-only with -w /src, the three named volumes sucrose-linux-target at /target, sucrose-linux-registry at /usr/local/cargo/registry, sucrose-linux-rustup at /usr/local/rustup, env CARGO_TARGET_DIR=/target, CARGO_BUILD_JOBS=8, CARGO_TERM_COLOR=never, image rust:latest, and a bash -c script that runs rustup toolchain install (it honours rust-toolchain.toml, 1.100.1), then installs cargo-deny only when /target/cargo-tools/bin/cargo-deny --version does not print exactly cargo-deny 0.22.2 (cargo install cargo-deny --locked --version 0.22.2 --root /target/cargo-tools; 0.22.2 is the version the CI action uses), then runs cargo deny --all-features check with /target/cargo-tools/bin first on PATH. Redirect everything to target/quick-261208-jwm/deny-before.log and append a line deny-exit=N with the exit status. The Task 1 verify block holds the same command with deny-after.log; reuse it with the file name changed. The first run compiles cargo-deny (a few minutes); later runs reuse it from the volume.
   Expected baseline: non-zero exit, advisories FAILED with RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659 on serde_json 1.0.154, the yanked-crate warning for pin-project-lite 0.2.18, bans ok, licenses ok, sources ok. Record the exact list in the SUMMARY.
   If the baseline reports anything else: for each further advisory or yanked crate whose fixed release is semver-compatible with what the graph requires, apply the same treatment as step 3 (cargo update -p NAME --precise VERSION, only that package's lines change) and record it; if an advisory has no fixed release, needs a semver-incompatible upgrade, or bans, licenses or sources is not ok, stop and return a checkpoint to the orchestrator with the advisory id, crate, version, the dependency path from the log and the options. Never add an ignore entry or change deny.toml in this plan: an ignore needs a written reason and the maintainer's agreement.

3. Lock update with the Windows cargo from the repository root: cargo update -p serde_json --precise 1.0.157, then cargo update -p pin-project-lite --precise 0.2.19. If cargo refuses either (a dependent's requirement excludes the version), stop and return a checkpoint with cargo's message; do not edit dependents and do not use another version without asking.

4. Cargo.toml [workspace.dependencies]: change the serde_json requirement from 1.0.154 to 1.0.157 and keep features = ["preserve_order"] exactly. Keep the existing preserve_order comment line above it unchanged and add one new comment line between that comment and the serde_json line, in English: 1.0.157 is the floor because earlier releases carry RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659, which cargo deny rejects. This follows the workspace convention that the requirement names the locked version (serde 1.0.229 is required and locked) and keeps a later cargo update from falling back below the fixed release (Claude's discretion: the floor raise is optional for the deny job but cheap and documents why). Do not touch any other line. Then cargo metadata --locked --format-version 1 with stdout to /dev/null must exit 0 (the manifest and the lock agree without a lock rewrite).

5. Check the lock diff: git diff --numstat -- Cargo.lock shows 4 added and 4 removed lines (the version and checksum lines of the two packages; 2 more each for any package added under step 2's rule), and the checksums equal the crates.io values in context. Files stay LF.

6. cargo build --workspace on Windows with output to target/quick-261208-jwm/build.log must exit 0. Windows locks running executables: if the build fails with access denied on an exe under target, do not kill a process you did not start; stop and ask the maintainer.

7. Run the verify block's deny command (deny-after.log). It must exit 0 with all four sections ok and neither a vulnerability error nor a yanked-crate warning; the two license-not-encountered warnings may stay.

8. Commit exactly the two files by pathspec (git add Cargo.toml Cargo.lock, then git commit with only those paths; no add -A, no commit -a; another quick task may share the working tree), message in English: fix(deps): serde_json 1.0.157 and pin-project-lite 0.2.19 clear cargo deny, with a body naming RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659 and the yanked pin-project-lite 0.2.18. Never push.
  </action>
  <verify>
    <automated>mkdir -p target/quick-261208-jwm && docker run --rm --pull never -v "$(pwd)":/src:ro -w /src -v sucrose-linux-target:/target -v sucrose-linux-registry:/usr/local/cargo/registry -v sucrose-linux-rustup:/usr/local/rustup -e CARGO_TARGET_DIR=/target -e CARGO_BUILD_JOBS=8 -e CARGO_TERM_COLOR=never rust:latest bash -c 'rustup toolchain install >/dev/null && { /target/cargo-tools/bin/cargo-deny --version 2>/dev/null | grep -qx "cargo-deny 0.22.2" || cargo install cargo-deny --locked --version 0.22.2 --root /target/cargo-tools; } && PATH=/target/cargo-tools/bin:$PATH cargo deny --all-features check' > target/quick-261208-jwm/deny-after.log 2>&1; echo "deny-exit=$?" >> target/quick-261208-jwm/deny-after.log; grep -q '^deny-exit=0$' target/quick-261208-jwm/deny-after.log && grep -q 'advisories ok' target/quick-261208-jwm/deny-after.log && grep -q 'bans ok' target/quick-261208-jwm/deny-after.log && grep -q 'licenses ok' target/quick-261208-jwm/deny-after.log && grep -q 'sources ok' target/quick-261208-jwm/deny-after.log && test "$(grep -c 'error\[' target/quick-261208-jwm/deny-after.log)" -eq 0 && test "$(grep -c 'warning\[yanked\]' target/quick-261208-jwm/deny-after.log)" -eq 0 && grep -A3 '^name = "serde_json"$' Cargo.lock | grep -q 'debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc' && grep -A3 '^name = "pin-project-lite"$' Cargo.lock | grep -q 'f120c8d5021b34abd2f2ffd7ee96687cbcd6c54a3e68d86b6169f4a5cd480ffe' && test "$(grep -c '^name = "serde_json"$' Cargo.lock)" -eq 1 && test "$(grep -c '^name = "pin-project-lite"$' Cargo.lock)" -eq 1 && grep -q 'serde_json = { version = "1.0.157", features = \["preserve_order"\] }' Cargo.toml && test "$(grep -c 'RUSTSEC-2026-0649' Cargo.toml)" -eq 1 && git diff --quiet HEAD -- deny.toml && cargo metadata --locked --format-version 1 >/dev/null && CHANGED="$(git show --name-only --format= HEAD)" && test "$(printf '%s\n' "$CHANGED" | sort | tr '\n' ' ')" = "Cargo.lock Cargo.toml " && LOCKSTAT="$(git show --numstat --format= HEAD -- Cargo.lock)" && test "$(printf '%s\n' "$LOCKSTAT" | cut -f1)" -ge 4 && LOCKDIFF="$(git show --format= HEAD -- Cargo.lock)" && test "$(printf '%s\n' "$LOCKDIFF" | grep -E '^[-+][^-+]' | grep -c -v -E '^[-+](version|checksum) = ')" -eq 0</automated>
    Gate baselines measured at planning time (counts; the deny log does not exist at HEAD, so its HEAD values come from the CI run 47933974493 log, and the live baseline adds RUSTSEC-2026-0659):
    - serde_json checksum debc07d7... under the serde_json entry of Cargo.lock [HEAD=0 EXPECT==1 @ca121ca2]
    - pin-project-lite checksum f120c8d5... under the pin-project-lite entry [HEAD=0 EXPECT==1 @ca121ca2]
    - grep -c '^name = "serde_json"$' Cargo.lock [HEAD=1 EXPECT==1 @ca121ca2 GUARD MUTATION: a dependent pulls a second, semver-incompatible serde_json into the lock]
    - grep -c '^name = "pin-project-lite"$' Cargo.lock [HEAD=1 EXPECT==1 @ca121ca2 GUARD MUTATION: the update leaves the yanked 0.2.18 beside 0.2.19]
    - the serde_json 1.0.157 requirement line in Cargo.toml [HEAD=0 EXPECT==1 @ca121ca2]
    - grep -c 'RUSTSEC-2026-0649' Cargo.toml [HEAD=0 EXPECT==1 @ca121ca2]
    - vulnerability-error marker count in the deny log [HEAD=2 EXPECT==0 @410a4d4d]
    - yanked-warning marker count in the deny log [HEAD=1 EXPECT==0 @410a4d4d]
    - Cargo.toml and Cargo.lock among the files of the HEAD commit, and nothing else [HEAD=0 EXPECT==2 @ca121ca2]
    - added lines of Cargo.lock in the HEAD commit [HEAD=0 EXPECT>=4 @ca121ca2] (4 for the two planned packages, 2 more per package added under step 2)
    - changed Cargo.lock lines in the HEAD commit other than version and checksum lines [HEAD=0 EXPECT==0 @ca121ca2 GUARD MUTATION: a bare cargo update that moves other packages too]
    - lines of git diff HEAD -- deny.toml [HEAD=0 EXPECT==0 @ca121ca2 GUARD MUTATION: an ignore entry or a yanked policy change written into deny.toml]
    Also check that target/quick-261208-jwm/deny-before.log ends with a non-zero deny-exit line and names the serde_json advisories, and that target/quick-261208-jwm/build.log ends with a Finished line.
  </verify>
  <done>The live baseline is recorded (deny-before.log, expected advisories FAILED on serde_json 1.0.154 plus the yanked pin-project-lite); Cargo.lock has serde_json 1.0.157 and pin-project-lite 0.2.19 with the crates.io checksums and no other entry changed; Cargo.toml requires serde_json 1.0.157 with preserve_order under the new advisory comment; cargo build --workspace passes on Windows; cargo deny --all-features check (0.22.2) exits 0 in the container with advisories, bans, licenses and sources ok; deny.toml is unchanged; one commit with exactly Cargo.toml and Cargo.lock, not pushed. Or, when step 2 or 3 hit a finding without a compatible fix, a checkpoint with the evidence and no ignore entry.</done>
</task>

<task type="auto">
  <name>Task 2: Expansion, full Windows gates and Linux clippy on the new lock (pin-project-lite 0.2.19 rejects syntaxes the older releases accepted)</name>
  <files>target/quick-261208-jwm/clippy.log, target/quick-261208-jwm/test.log, target/quick-261208-jwm/linux-clippy.log (gitignored scratch logs, not committed)</files>
  <precondition>Task 1 committed Cargo.toml and Cargo.lock (git show --name-only --format= HEAD lists exactly those two files) and docker info exits 0.</precondition>
  <action>
1. Windows, from the repository root, each with output to its log in target/quick-261208-jwm/ and an appended exit line: cargo fmt --all --check; cargo clippy --workspace --all-targets -- -D warnings (clippy.log, clippy-exit=N); cargo test --workspace --no-fail-fast (test.log, test-exit=N). The tests take several minutes; give the command a long timeout and read the log rather than re-running it. The suite includes the real-desktop tests every plan runs (they place wallpapers briefly); close nothing you did not start. Sum the passed, failed and ignored counts of all test result lines for the SUMMARY.

2. Linux, the 261202-p5l harness with Rust 1.100.1 and clippy only (pin-project-lite and serde_json are platform-neutral, but pin-project-lite 0.2.19 now rejects some macro inputs and Linux-only dependents such as the gpui-pre-linux stack compile only there): docker run --rm --pull never with the same read-only mount, the three named volumes and env as Task 1 plus DEBIAN_FRONTEND=noninteractive, image rust:latest, bash -c running apt-get update -qq and apt-get install -y -qq of CI's list from .github/workflows/rust.yml (libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libfontconfig-dev libfreetype-dev libvulkan-dev libasound2-dev libssl-dev libzstd-dev) with output to /dev/null, rustup toolchain install, rustc --version, then cargo clippy --workspace --all-targets --locked -- -D warnings; redirect to target/quick-261208-jwm/linux-clippy.log and append linux-clippy-exit=N. serde_json invalidates most of the warm target volume, so this can pass 9 minutes: start it in the background and poll the log.

3. If any gate fails: decide from the log whether the new versions caused it (a dependent rejected by pin-project-lite 0.2.19, a serde_json behaviour change in a fixture test) or it is unrelated (for example a desktop-state test). A cause in the new versions stops the plan with a checkpoint to the orchestrator: the failing crate or test, the log lines, and the options (wait for a fixed dependent release, or the maintainer's choice); do not pin an older yanked or vulnerable release, do not patch third-party crates, do not add an ignore. An unrelated failure is re-run once on its own to rule out flakiness; if it still fails, report it with its log lines and any earlier SUMMARY or STATE record of the same test failing, and treat it as blocking unless that evidence shows it predates this plan.

4. Not run locally, record in the SUMMARY: macOS (gpui-pre-macos and gpui-fast-macos depend on pin-project-lite; CI checks it after the maintainer pushes), Windows i686 and ARM64 (CI legs), Linux tests (Windows tests exercise serde_json behaviour; Linux clippy covers compilation). Check gh run list --branch develop-rust only if the maintainer pushes; never push.
  </action>
  <verify>
    <automated>cargo fmt --all --check && grep -q '^clippy-exit=0$' target/quick-261208-jwm/clippy.log && grep -q '^test-exit=0$' target/quick-261208-jwm/test.log && test "$(grep -c 'test result: FAILED' target/quick-261208-jwm/test.log)" -eq 0 && test "$(grep -c 'test result: ok' target/quick-261208-jwm/test.log)" -gt 0 && grep -q '^linux-clippy-exit=0$' target/quick-261208-jwm/linux-clippy.log && grep -q 'rustc 1.100.1' target/quick-261208-jwm/linux-clippy.log && git diff --quiet HEAD -- Cargo.toml Cargo.lock deny.toml</automated>
    Gate baselines (the logs do not exist at HEAD; HEAD values are the last full runs, 05-33):
    - test result: FAILED count in test.log [HEAD=0 EXPECT==0 GUARD MUTATION: a fixture test that fails on serde_json 1.0.157 UNPINNED]
    - test result: ok count in test.log [HEAD=absent EXPECT>0 UNPINNED]
    - clippy-exit=0 and test-exit=0 lines [HEAD=absent EXPECT==1 UNPINNED]
    - linux-clippy-exit=0 and rustc 1.100.1 lines in linux-clippy.log [HEAD=absent EXPECT==1 UNPINNED] (D-056)
    - lines of git diff HEAD -- Cargo.toml Cargo.lock deny.toml after Task 1's commit [HEAD=0 EXPECT==0 @ca121ca2 GUARD MUTATION: a Task 2 workaround that edits the manifest, the lock or deny.toml]
  </verify>
  <done>fmt, clippy -D warnings and the full test suite (no-fail-fast, logged) pass on Windows with the new lock; Linux clippy -D warnings --locked passes on 1.100.1 in the container; the pass/fail/ignored totals and the not-run list (macOS, i686, ARM64, Linux tests) are ready for the SUMMARY; no file outside target/ changed after Task 1. Or a checkpoint naming the failing crate or test when the new versions caused a failure.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| crates.io registry to Cargo.lock | Two existing crates move to new patch releases; their source enters every build of the product |
| RustSec advisory database to the deny verdict | The live database decides which findings exist; it changes daily (RUSTSEC-2026-0659 appeared after the CI run) |
| untrusted JSON to serde_json | Store index from the network, theme JSON from archives and folders, web wallpaper messages are parsed with serde_json |
| Docker container on the maintainer machine | cargo-deny and clippy run with the checkout mounted read-only and the three named volumes |
| shared working tree | Another quick task (261208-jwh) may work in the same checkout |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261208-jwm-01 | Denial of service | serde_json 1.0.154 Value parsing of untrusted input (RUSTSEC-2026-0650 stack overflow; RUSTSEC-2026-0659 undefined behaviour on bool map keys; RUSTSEC-2026-0649 RawValue validation) | high | mitigate | Task 1 moves the lock to 1.0.157, the first release fixing all three, and raises the workspace floor to 1.0.157 so no later update falls back; the deny run in the container gates it |
| T-261208-jwm-02 | Tampering | the two new lock entries | medium | mitigate | Task 1 verify requires the crates.io checksums read at planning time (debc07d7... for serde_json, f120c8d5... for pin-project-lite), exactly one entry per crate and a 4/4 line lock diff; cargo verifies the checksum on download |
| T-261208-jwm-03 | Repudiation | deny.toml advisory policy | high | mitigate | No ignore entry and no yanked policy change: git diff --quiet HEAD -- deny.toml in both tasks; a finding without a compatible fix stops at a checkpoint with the evidence for the maintainer |
| T-261208-jwm-04 | Denial of service | dependents of pin-project-lite (0.2.19 rejects some macro inputs) | low | mitigate | Windows build, clippy and tests plus Linux clippy in Task 2; macOS left to CI and recorded; a failure caused by the new version stops at a checkpoint |
| T-261208-jwm-05 | Tampering | cargo-deny tool in the container | low | mitigate | cargo install --locked --version 0.22.2 from crates.io (published by embark-studios, the version CI runs), installed into the sucrose-linux-target volume only; the checkout is mounted read-only and --pull never uses the local rust:latest image |
| T-261208-jwm-06 | Tampering | shared working tree and index | low | mitigate | Pathspec commit of exactly Cargo.toml and Cargo.lock, no add -A or commit -a; Task 1 verify checks the commit's file list |
| T-261208-jwm-SC | Tampering | npm/pip/cargo installs | high | mitigate | No new crate name enters the graph: two existing crates move by patch release from the same registry (serde_json by the same publisher, dtolnay), checksums gated; the cargo-deny tool is pinned to the CI version and checked against crates.io at planning time; all three are [VERIFIED] in context, none [ASSUMED] or [SUS], so no blocking legitimacy checkpoint |
</threat_model>

<verification>
- target/quick-261208-jwm/deny-before.log: the live baseline (expected advisories FAILED on serde_json 1.0.154 and the yanked pin-project-lite 0.2.18).
- target/quick-261208-jwm/deny-after.log: deny-exit=0; advisories ok, bans ok, licenses ok, sources ok; no vulnerability error, no yanked warning (the two license-not-encountered warnings may stay).
- Cargo.lock: serde_json 1.0.157 and pin-project-lite 0.2.19 with the crates.io checksums; git diff of the commit touches 4 and 4 lock lines plus the Cargo.toml floor and comment.
- Windows: build, fmt, clippy -D warnings and the full test suite (no-fail-fast, test.log) green; Linux container: clippy -D warnings --locked green on 1.100.1.
- deny.toml unchanged; one commit with exactly Cargo.toml and Cargo.lock; nothing pushed. macOS, i686 and ARM64 are CI-only and recorded as not run locally.
</verification>

<success_criteria>
The cargo deny check that the CI deny job runs (cargo-deny 0.22.2, --all-features check) passes locally on the committed tree with all four sections ok, by lock updates to the fixed serde_json 1.0.157 and the non-yanked pin-project-lite 0.2.19 and a serde_json floor of 1.0.157, without any ignore entry or deny.toml change, and the workspace still builds, lints and tests green on Windows and lints green on Linux.
</success_criteria>

<output>
Create .planning/quick/261208-jwm-clear-the-cargo-deny-failures-advisories/261208-jwm-SUMMARY.md when done: the baseline findings (with RUSTSEC-2026-0659 noted as newer than CI run 47933974493), the commit hash, the deny result line before and after, the lock diff, the Windows test totals, the Linux clippy result, and the not-run list (macOS, i686, ARM64 and Linux tests: CI after the maintainer pushes).
</output>

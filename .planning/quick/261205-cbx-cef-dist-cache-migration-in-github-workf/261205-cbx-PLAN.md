---
phase: quick-261205-cbx
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - .github/workflows/rust.yml
  - docs/ARCHITECTURE.md
autonomous: true
requirements: [FND-01, FND-02]  # marked Complete in Phase 1; this only changes how the Windows CEF jobs cache the pinned dist (key, saved size, comments); the status does not change

estimate:
  tokens: 30000  # estimate-calibration 2026-12-05: factor 1, 0 samples, applied false
  raw_tokens: 30000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "The CEF steps of .github/workflows/rust.yml are the reviewed result byte for byte (git hash-object --no-filters cff0c873c8a2590270beca0b02415bc860732c4e): the uncommitted cef-dist-v1 key change is kept and the CEF part of the ci-cache-review patch is on top of it, without the patch's first hunk (the toolchain step stays for a later quick task)"
    - "A step named 'Drop the CEF archive before saving' runs bash 'rm -rf target/engines/cef/downloads' directly after 'Fetch the pinned CEF and place its runtime' and directly before 'Save the pinned CEF', under the Save step's exact condition matrix.cef && steps.cef-cache.outputs.cache-hit != 'true'"
    - "The key and restore-keys lines of 'Restore the pinned CEF' are byte-identical to the uncommitted change (sha256 of the three lines 01e3627897588ba92ff6dc10739f0ec8d3bc8c9d7c14d3f9954c8a8059369c00) and the path lines of the Restore and Save steps are unchanged, so restore and save keep one cache version"
    - "docs/ARCHITECTURE.md line 19 says the dist is cached under a key of the architecture, xtask/engines.toml and a layout version (cef-dist-vN, bumped by hand when what fetch-engines writes under target/engines/cef or how it decides the dist is up to date changes), without the archive because a step deletes downloads/ before the save (the cache action's exclusion pattern does not apply to a folder it archives whole), saved right after a successful fetch"
    - "One commit holds exactly .github/workflows/rust.yml and docs/ARCHITECTURE.md, both LF; nothing under xtask/ changed; nothing is pushed"
  artifacts:
    - path: .github/workflows/rust.yml
      provides: "the cef-dist-v1 key with the one-time restore-keys fallback, the corrected CEF cache comments and the step that drops downloads/ before the save"
      contains: "Drop the CEF archive before saving"
    - path: docs/ARCHITECTURE.md
      provides: "the Targets CI bullet describing the CEF dist cache as it now works"
      contains: "cef-dist-vN"
  key_links:
    - from: .github/workflows/rust.yml
      to: xtask/engines.toml
      via: "hashFiles('xtask/engines.toml') in the cef-dist-v1 key: a CEF pin bump makes a new key"
    - from: .github/workflows/rust.yml
      to: xtask/src/fetch_engines.rs
      via: "hashFiles('xtask/engines.toml', 'xtask/src/fetch_engines.rs') in restore-keys: the fallback finds the old entries only while fetch_engines.rs is byte-unchanged, so this plan must not touch xtask/"
    - from: docs/ARCHITECTURE.md
      to: .github/workflows/rust.yml
      via: "line 19 describes the key, the dropped archive and the save point of the Restore, Drop and Save steps"
---

<objective>
Commit the CEF dist cache migration of .github/workflows/rust.yml as the maintainer decided on 2026-12-05 after the read-only ci-cache-review: keep the uncommitted key change (cef-dist-v1-<os>-<arch>-<hash of xtask/engines.toml>, with a one-time restore-keys fallback to the old key that also hashed xtask/src/fetch_engines.rs), add the CEF part of the reviewed patch on top of it (the corrected comments and the new step that drops the CEF archive before the save), and make docs/ARCHITECTURE.md line 19 true. One atomic commit, no push.

Purpose: the old key changed with every edit of fetch_engines.rs (a full CEF download and extract per arch), and the saved entry held downloads/ (about half its size) because the path list's exclusion never applies. The new key changes only with the CEF pin or a hand-bumped layout version, and the saved entry holds only the extracted dist.

Output: .github/workflows/rust.yml and docs/ARCHITECTURE.md in one commit; a gitignored scratch copy of the hunks under target/quick-261205-cbx/.

Out of scope (maintainer decisions): the reviewed patch's first hunk (the rustup toolchain step) is a later, separate quick task after the migration is verified in CI; nothing under xtask/ changes (any change there breaks the fallback's hash match); no push (the maintainer pushes after reviewing).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.claude/rules/docs.md
@.github/workflows/rust.yml

docs/ARCHITECTURE.md is large: read only its line 19 (`sed -n 19p docs/ARCHITECTURE.md`), the Targets bullet that starts with "- CI (".

Planning-time observations (HEAD 816e8d7f, 2026-12-05):
- `git diff --name-only HEAD -- . ':(exclude).planning'` prints only .github/workflows/rust.yml: the uncommitted key change, working-tree blob `git hash-object --no-filters .github/workflows/rust.yml` = f0150100e4bb32e5a2519b676e0b0dfae90dee09 (HEAD blob 346e29f2). docs/ARCHITECTURE.md is unmodified (blob 9ee142c1661622a85ee439d4cbbf930df74e68c9). Both files are `i/lf w/lf` with `attr/text=auto eol=lf`.
- The reviewed patch has three git hunks. The first adds the toolchain step and is excluded. The other two are the CEF part (the maintainer's "hunks 2-4": the pre-clean comment, the path-list comment, the vN bump comment and the migration-fallback comment in one git hunk, and the new step in the other). They are copied verbatim into the cef_hunks section below (sha256 of the extracted file 91c7962eb16d907fbf4c38dbc9efdb2b5d43fe4c365f06aaf078632185128541). Their new-side line numbers count the excluded hunk, so `git apply` reports offset -15 for both; that is expected.
- `git apply --check` of the extracted hunks succeeds against the current working tree. Applied inside the repository (where .gitattributes gives eol=lf) the result stays LF and has blob cff0c873c8a2590270beca0b02415bc860732c4e. A copy patched outside the repository under the global core.autocrlf=true came out CRLF, so apply only from the checkout root.
- The edited docs/ARCHITECTURE.md of Task 2 has blob 961539ce57faf07d8da4fae6da56df13405a6e56 (computed from the exact old and new text in Task 2).
- actionlint (the local Docker image rhysd/actionlint:latest) passes on the current file and on the expected result. The CI job holding the CEF steps is `jobs.check`.
- Every gate of both tasks was run at planning time against a scratch copy of the expected result (both pass) and, for each guard, against a mutated copy (each fails). 816e8d7f is the anchor of the xtask/ scope gate: a planning-docs commit of the orchestrator between it and the executor's commit does not touch xtask/.
</context>

<cef_hunks>
Hunks 2-4 of the reviewed patch, verbatim; Task 1 extracts the lines between the two marker lines and drops the fence lines.

%% cef-hunks begin %%
```diff
diff --git a/.github/workflows/rust.yml b/.github/workflows/rust.yml
--- a/.github/workflows/rust.yml
+++ b/.github/workflows/rust.yml
@@ -118,18 +133,25 @@ jobs:
           }
           cmake --version
           ninja --version
-      # Restore below the rust-cache step: on a partial match rust-cache pre-cleans target/ and would delete a restored dist with old file times.
+      # Restore below the rust-cache step: on a partial match rust-cache pre-cleans target/ and deletes every file outside
+      # the profiles' build, deps and .fingerprint folders, whatever its age, so it would wipe a dist restored before it.
       - name: Restore the pinned CEF
         id: cef-cache
         if: matrix.cef
         uses: actions/cache/restore@v6
         with:
+          # actions/cache globs these paths without implicit descendants, so the exclusion never applies and the entry would
+          # hold downloads/ too; the step before the save deletes it instead. The list is part of the cache version (restore
+          # and save need the same one) and editing it orphans every entry, so change it only together with a CEF pin bump.
           path: |
             target/engines/cef
             !target/engines/cef/downloads
-          # Change the version when the extracted CEF layout changes. Runtime placement does not change the dist.
+          # Bump vN when what fetch-engines writes under target/engines/cef changes (the extracted tree, archive.json, the
+          # .verified marker) or how fetch_cef decides a dist is up to date: an exact hit skips the save and keys never change,
+          # so a missed bump reuses the old tree or re-extracts it on every run. Runtime placement does not change the dist.
           key: cef-dist-v1-${{ runner.os }}-${{ matrix.arch }}-${{ hashFiles('xtask/engines.toml') }}
-          # Reuse the previous key during the v1 migration. Drop this fallback on a layout change.
+          # One-time migration from the key that also hashed fetch_engines.rs: it matches only while that file is unchanged
+          # and the old entries exist. Remove it once a develop-rust run has saved cef-dist-v1 for all three arches.
           restore-keys: |
             cef-${{ runner.os }}-${{ matrix.arch }}-${{ hashFiles('xtask/engines.toml', 'xtask/src/fetch_engines.rs') }}
       # Runs on every CEF job, also after a cache hit, where it only finds the dist up to date and places its runtime files
@@ -139,6 +161,12 @@ jobs:
       - name: Fetch the pinned CEF and place its runtime
         if: matrix.cef
         run: cargo xtask fetch-engines --engine cef --arch ${{ matrix.arch }}
+      # Keeps the saved entry to the extracted dist (the archive was about half of it, see the path comment above); a dist
+      # that fetch-engines rejects under an existing key then downloads the archive again.
+      - name: Drop the CEF archive before saving
+        if: matrix.cef && steps.cef-cache.outputs.cache-hit != 'true'
+        shell: bash
+        run: rm -rf target/engines/cef/downloads
       # Saved right after a successful fetch (only a verified dist) and before clippy and the tests, so their failure does not lose it.
       - name: Save the pinned CEF
         if: matrix.cef && steps.cef-cache.outputs.cache-hit != 'true'
```
%% cef-hunks end %%
</cef_hunks>

<tasks>

<task type="tracer">
  <name>Task 1: Apply the CEF hunks of the reviewed patch on top of the uncommitted key change in rust.yml</name>
  <files>.github/workflows/rust.yml</files>
  <precondition>From the checkout root: `git hash-object --no-filters .github/workflows/rust.yml` prints f0150100e4bb32e5a2519b676e0b0dfae90dee09, `git diff --name-only HEAD -- . ':(exclude).planning'` prints only .github/workflows/rust.yml, and `git hash-object --no-filters docs/ARCHITECTURE.md` equals `git rev-parse HEAD:docs/ARCHITECTURE.md` (9ee142c1661622a85ee439d4cbbf930df74e68c9). The executor works on the main working tree (the uncommitted change exists only there); on any mismatch it edits nothing and reports the values.</precondition>
  <read_first>This plan's context and cef_hunks sections; .github/workflows/rust.yml from the "Check CMake and Ninja" step to the "Save the pinned CEF" step; `git --no-pager diff HEAD -- .github/workflows/rust.yml` (the uncommitted key change that must stay byte-identical).</read_first>
  <action>Per the maintainer's decisions of 2026-12-05: keep the uncommitted key change exactly as it is and add the CEF part of the reviewed ci-cache-review patch on top of it.

Step 1. Check the precondition. Extract the hunks into the gitignored scratch file with `mkdir -p target/quick-261205-cbx && awk '/^%% cef-hunks end %%$/{f=0} f; /^%% cef-hunks begin %%$/{f=1}' .planning/quick/261205-cbx-cef-dist-cache-migration-in-github-workf/261205-cbx-PLAN.md | sed '1d;$d' > target/quick-261205-cbx/cef-hunks.patch`, then confirm its sha256 is 91c7962eb16d907fbf4c38dbc9efdb2b5d43fe4c365f06aaf078632185128541. A different hash means the extraction is wrong: fix the extraction, never the hunks.

Step 2. From the checkout root run `git apply --check -v target/quick-261205-cbx/cef-hunks.patch` and then `git apply -v target/quick-261205-cbx/cef-hunks.patch` (both hunks report offset -15, which is expected). Apply only inside the repository so .gitattributes keeps the file LF. If the check fails, stop: edit nothing by hand and report the git apply output, because the working tree then differs from what the maintainer reviewed.

What the hunks do (for the SUMMARY, not to retype): they reword the pre-clean comment above "Restore the pinned CEF" (rust-cache's partial-match pre-clean deletes every file outside the profiles' build, deps and .fingerprint folders, whatever its age); add a comment above the Restore step's path list saying actions/cache globs these paths without implicit descendants, so the downloads exclusion never applies, and that the list is part of the cache version; widen the vN bump comment above the key; correct the comment above restore-keys to a one-time migration that matches only while fetch_engines.rs is unchanged and the old entries exist; and add the step "Drop the CEF archive before saving" (bash, rm -rf of target/engines/cef/downloads, the Save step's exact condition) between "Fetch the pinned CEF and place its runtime" and "Save the pinned CEF".

Do not apply the reviewed patch's first hunk (the rustup step that prunes toolchains): it is a later, separate quick task after the migration is verified in CI. Do not edit the path lines of the Restore or Save step, the key line, the restore-keys lines, or anything under xtask/ (the restore-keys fallback hashes xtask/engines.toml and xtask/src/fetch_engines.rs, so any byte change there breaks the migration). Do not stage or commit in this task: Task 2 commits rust.yml together with docs/ARCHITECTURE.md.</action>
  <verify>
    <automated>test "$(sha256sum < target/quick-261205-cbx/cef-hunks.patch | cut -d' ' -f1)" = 91c7962eb16d907fbf4c38dbc9efdb2b5d43fe4c365f06aaf078632185128541 && git apply --check -R target/quick-261205-cbx/cef-hunks.patch && test "$(git hash-object --no-filters .github/workflows/rust.yml)" = cff0c873c8a2590270beca0b02415bc860732c4e && python3 -c "import yaml; s=yaml.safe_load(open('.github/workflows/rust.yml',encoding='utf-8'))['jobs']['check']['steps']; n=[x.get('name') for x in s]; i=n.index('Fetch the pinned CEF and place its runtime'); d,v=s[i+1],s[i+2]; assert (d.get('name'),v.get('name'))==('Drop the CEF archive before saving','Save the pinned CEF'), n[i:i+3]; c=\"matrix.cef && steps.cef-cache.outputs.cache-hit != 'true'\"; assert d.get('if')==c and v.get('if')==c, (d.get('if'),v.get('if')); assert d.get('shell')=='bash' and d.get('run','').strip()=='rm -rf target/engines/cef/downloads', d; r=[x for x in s if x.get('name') in ('Restore the pinned CEF','Save the pinned CEF')]; assert len(r)==2 and all(x['with']['path']=='target/engines/cef\n!target/engines/cef/downloads\n' for x in r), r; assert not any('toolchain uninstall' in str(x.get('run','')) for x in s); print('cef steps ok')" && test "$(grep -E '^ +(key: cef-dist-v1-|restore-keys:|cef-[$][{][{] runner[.]os)' .github/workflows/rust.yml | sha256sum | cut -d' ' -f1)" = 01e3627897588ba92ff6dc10739f0ec8d3bc8c9d7c14d3f9954c8a8059369c00 && test "$(grep -v '^ *#' .github/workflows/rust.yml | grep -c 'Keep only the pinned toolchain')" -eq 0 && ! grep -q $'\r' .github/workflows/rust.yml && if docker info >/dev/null 2>&1; then docker run --rm --pull never --network none -v "$PWD:/repo:ro" --workdir /repo rhysd/actionlint:latest -color=false .github/workflows/rust.yml; else echo 'actionlint skipped: docker not reachable'; fi && echo 'task 1 gates passed'</automated>
  </verify>
  <acceptance_criteria>
    - Exit status of the sha256 comparison of target/quick-261205-cbx/cef-hunks.patch with 91c7962e… (the file does not exist yet): [HEAD=1 EXPECT==0]
    - Exit status of `git apply --check -R target/quick-261205-cbx/cef-hunks.patch` (the hunks are in the file): [HEAD=1 EXPECT==0]
    - Exit status of the comparison of `git hash-object --no-filters .github/workflows/rust.yml` with cff0c873… (the working-tree blob is f0150100… now): [HEAD=1 EXPECT==0]
    - Exit status of the python step check (jobs.check: Fetch, Drop, Save in a row; Drop and Save share the exact condition; Drop is bash with the one rm line; both path lists unchanged; no step removes a toolchain): [HEAD=1 EXPECT==0]
    - Exit status of the sha256 comparison of the key, restore-keys and old-key lines with 01e36278… (byte-identity guard on the uncommitted change): [HEAD=0 EXPECT==0 GUARD MUTATION: one extra space before the closing braces of the key line makes it exit 1, checked at planning time]
    - Non-comment lines in rust.yml with the step name of the reviewed patch's first hunk: [HEAD=0 EXPECT==0 GUARD MUTATION: the whole reviewed patch, first hunk included, applied to a copy makes it 1, checked at planning time]
    - Exit status of `! grep -q $'\r' .github/workflows/rust.yml` (LF guard): [HEAD=0 EXPECT==0 GUARD MUTATION: a CRLF copy makes it exit 1, checked at planning time]
    - actionlint exit status (prints "actionlint skipped" only when Docker Desktop is not reachable, which the SUMMARY then records): [HEAD=0 EXPECT==0 GUARD MUTATION: a misspelled step id in the Drop step's condition makes it exit 1, checked at planning time]
  </acceptance_criteria>
  <done>rust.yml is the reviewed result byte for byte (blob cff0c873), parses, passes actionlint, keeps the uncommitted key and restore-keys lines and both path lists byte-identical, has no toolchain step, and is uncommitted, waiting for Task 2.</done>
</task>

<task type="auto">
  <name>Task 2: Make docs/ARCHITECTURE.md line 19 true and commit both files in one commit</name>
  <files>docs/ARCHITECTURE.md, .github/workflows/rust.yml</files>
  <read_first>`sed -n 19p docs/ARCHITECTURE.md`; .claude/rules/docs.md; `git --no-pager log -3 --format=%B -- .github/workflows/rust.yml` (commit message style).</read_first>
  <action>Per the maintainer's decision of 2026-12-05 on line 19 (the Targets bullet that starts with "- CI ("): make one exact-string edit (the Edit tool or an equivalent byte-exact replacement, never a whole-file rewrite) in the middle of that line, changing nothing else in the file.

Old text, verbatim between the guillemets: «and cache it in `target/engines/cef` under a per-architecture key, without the downloaded archive, saved right after a successful fetch.»

New text, verbatim between the guillemets: «and cache it in `target/engines/cef` under a key of the architecture, `xtask/engines.toml` and a layout version (`cef-dist-vN`, bumped by hand when what `fetch-engines` writes under `target/engines/cef` or how it decides that the dist is up to date changes), without the downloaded archive, because a step deletes `downloads/` before the save (the cache action's exclusion pattern does not apply to a folder it archives whole), saved right after a successful fetch.»

The sentence that follows ("The fetch step runs on every CEF job, ...") stays as it is. The file is LF and stays LF; it keeps its single final newline.

Then stage exactly the two files by path (`git add .github/workflows/rust.yml docs/ARCHITECTURE.md`, never `git add -A` or `.`; the scratch patch under target/ is gitignored and the plan file is the orchestrator's) and make one commit with the subject "ci(quick-261205-cbx): cache the CEF dist under cef-dist-v1 without the archive". Body, wrapped at 72 columns, in the style of ecd0a6fc: the key is now cef-dist-v1 of the OS, arch and xtask/engines.toml (no longer fetch_engines.rs), with a one-time restore-keys fallback to the old key; a new step deletes target/engines/cef/downloads before the save, because the path list's exclusion never applies (actions/cache globs without implicit descendants) and the archive was about half of the entry; the comments say when to bump vN and when to remove the fallback; docs/ARCHITECTURE.md describes the key and why the archive is not saved. Close the body with: the toolchain step of the same review is a later quick task; xtask/ is unchanged so the fallback can match; not pushed. End the message with the attribution lines the conversation's system reminder gives, if any. Do not push.</action>
  <verify>
    <automated>test "$(git hash-object --no-filters docs/ARCHITECTURE.md)" = 961539ce57faf07d8da4fae6da56df13405a6e56 && test "$(grep -c 'cef-dist-vN' docs/ARCHITECTURE.md)" -ge 1 && test "$(grep -cF 'a step deletes `downloads/` before the save' docs/ARCHITECTURE.md)" -ge 1 && ! grep -q $'\r' docs/ARCHITECTURE.md && test "$(git rev-parse HEAD:.github/workflows/rust.yml)" = cff0c873c8a2590270beca0b02415bc860732c4e && test "$(git rev-parse HEAD:docs/ARCHITECTURE.md)" = 961539ce57faf07d8da4fae6da56df13405a6e56 && F=$(git diff-tree --no-commit-id --name-only -r HEAD) && test "$(printf '%s\n' "$F" | LC_ALL=C sort | tr '\n' ' ')" = '.github/workflows/rust.yml docs/ARCHITECTURE.md ' && D=$(git diff --name-only HEAD -- .github/workflows/rust.yml docs/ARCHITECTURE.md xtask) && test -z "$D" && X=$(git diff --name-only 816e8d7f HEAD -- xtask) && test -z "$X" && B=$(git branch -r --contains HEAD) && test -z "$B" && echo 'task 2 gates passed'</automated>
  </verify>
  <acceptance_criteria>
    - Exit status of the comparison of `git hash-object --no-filters docs/ARCHITECTURE.md` with 961539ce… (the file is the HEAD blob 9ee142c1… now): [HEAD=1 EXPECT==0]
    - Lines with `cef-dist-vN` in docs/ARCHITECTURE.md: [HEAD=0 EXPECT>=1]
    - Lines with "a step deletes `downloads/` before the save" in docs/ARCHITECTURE.md: [HEAD=0 EXPECT>=1]
    - Exit status of `! grep -q $'\r' docs/ARCHITECTURE.md` (LF guard): [HEAD=0 EXPECT==0 GUARD MUTATION: the same check on a CRLF copy of rust.yml exits 1, checked at planning time]
    - Exit status of the comparison of `git rev-parse HEAD:.github/workflows/rust.yml` with cff0c873… (the HEAD blob is 346e29f2… now): [HEAD=1 EXPECT==0]
    - Exit status of the comparison of `git rev-parse HEAD:docs/ARCHITECTURE.md` with 961539ce…: [HEAD=1 EXPECT==0]
    - Exit status of the comparison of the HEAD commit's sorted file list with ".github/workflows/rust.yml docs/ARCHITECTURE.md " (HEAD 816e8d7f changed two .planning files): [HEAD=1 EXPECT==0]
    - Lines printed by `git diff --name-only HEAD -- .github/workflows/rust.yml docs/ARCHITECTURE.md xtask` (uncommitted changes left): [HEAD=1 EXPECT==0]
    - Lines printed by `git diff --name-only 816e8d7f HEAD -- xtask`: [HEAD=0 EXPECT==0 GUARD MUTATION: a commit that touches xtask/engines.toml makes it 1, checked at planning time in a scratch repository]
    - Lines printed by `git branch -r --contains HEAD` (no push): [HEAD=1 EXPECT==0]
  </acceptance_criteria>
  <done>docs/ARCHITECTURE.md line 19 describes the cef-dist-vN key, the dropped archive and why; one new commit on develop-rust holds exactly rust.yml (blob cff0c873) and ARCHITECTURE.md (blob 961539ce); xtask/ is untouched; both files are LF; nothing is pushed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| GitHub Actions cache → CEF jobs | A restored CEF dist (exact key or the one-time restore-keys fallback) becomes the CEF the build links and the tests load |
| workflow file → Windows runners | The new step runs a shell command on every CEF job that saves the dist |
| planning patch → committed workflow | The hunks come from a review in a scratch folder, copied into this plan |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261205-cbx-01 | Tampering | Restore the pinned CEF (restore-keys fallback) | medium | mitigate | The fallback names only the previous key of the same OS, arch, engines.toml and fetch_engines.rs, so it matches only entries saved by this repository's own runs of the same fetch code; GitHub scopes cache writes to the run's ref; the fetch step still runs on every CEF job and decides from the dist's .verified marker and archive.json whether it is up to date before any build reads it; the workflow's permissions block (contents: read) is untouched (Task 1 byte-hash gate) |
| T-261205-cbx-02 | Tampering | Drop the CEF archive before saving | low | mitigate | The run line is a literal rm of target/engines/cef/downloads with no `${{ }}` expression (no script injection), under the Save step's exact condition so it runs only when a save follows; a dist that fetch-engines later rejects downloads the pinned, hash-verified archive again (Task 1 python gate checks name, order, condition, shell and run) |
| T-261205-cbx-03 | Tampering | hunks copied from the review into this plan | low | mitigate | The extracted file must hash to 91c7962e… and git apply --check must pass against the reviewed working tree (precondition blob f0150100); the result must hash to cff0c873, the blob computed from the reviewed patch at planning time |
| T-261205-cbx-04 | Denial of service | the migration fallback and xtask/ | low | mitigate | Scope gates: the commit holds exactly the two files and changes nothing under xtask/, so fetch_engines.rs keeps the hash the fallback needs; the key-lines sha256 guard keeps the key and restore-keys bytes |
| T-261205-cbx-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package is installed or updated; no Cargo.toml, Cargo.lock or xtask file is touched; actionlint runs from the image already on the machine with --pull never, --network none and a read-only mount |
</threat_model>

<verification>
Both automated commands pass from the checkout root, in order (Task 1 before the commit, Task 2 after it). No cargo command runs: the change is CI configuration and docs, and the local proof is the byte hashes, the YAML step check and actionlint.

After the maintainer pushes (not part of this plan; the executor lists it in the SUMMARY as the open check): in the first develop-rust run each of the three CEF jobs should show "Restore the pinned CEF" restoring from the old cef-Windows-<arch>-… key (cache-hit false), the Drop step running, and "Save the pinned CEF" saving cef-dist-v1-Windows-<arch>-… at about half the old entry's size; the next run should get an exact hit and skip both Drop and Save. Only after that is the reviewed toolchain step due, as its own quick task.
</verification>

<success_criteria>
- rust.yml holds the uncommitted cef-dist-v1 key change and the CEF hunks of the review, byte for byte, without the toolchain hunk
- The Drop step sits between Fetch and Save with the Save step's exact condition
- docs/ARCHITECTURE.md line 19 is true to the workflow
- One commit with exactly the two files, both LF; xtask/ untouched; no push
</success_criteria>

<output>
Create `.planning/quick/261205-cbx-cef-dist-cache-migration-in-github-workf/261205-cbx-SUMMARY.md` when done
</output>

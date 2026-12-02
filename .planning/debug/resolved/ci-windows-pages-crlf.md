---
status: resolved
trigger: "CI run 46933384474 (3c155dba): on windows-latest and windows-11-arm, crates/sucrose-engine-web/tests/pages.rs fails: the_youtube_page_hides_the_controls_next_to_the_player_not_only_inside_it (pages.rs:502, 'the pass also runs at once, not only after the next change') and a_playlist_makes_its_random_first_start_only_once_the_engine_said_it_shuffles (pages.rs:558:53, 'the end of the branch'). Passes on Linux, macOS and the maintainer's machine. Orchestrator hypothesis (unverified): the Windows runner checks the repo out with CRLF, so page_function cannot find '\\n}\\n' in the include_str! page."
created: 2026-12-02T18:16:21.096Z
updated: 2026-12-02T18:36:18.522Z
goal: find_and_fix
symptoms_prefilled: true
maintainer_choice: "2026-12-02 ~18:14Z, free-text answer to the fix question (Turkish, translated): 'make the project LF instead of CRLF, project-wide, permanently'. Scope answer (exact label): 'Tara ve düzelt' = scan the workspace tests for the same trap and fix those that would fail for the same reason."
---

## Current Focus

hypothesis: "CONFIRMED and fixed (c535b978): CRLF checkouts on the Windows runners broke the '\\n'-based searches of tests/pages.rs over the include_str! page."
bug_class: Bohrbug
test: "done: proof 53/2 (CRLF) vs 55/0 (LF); full workspace gate on the LF working copy 2627/0"
expecting: "the next Windows CI run passes tests/pages.rs and reaches the later test binaries"
next_action: "none in this session; the maintainer pushes and watches the next Windows CI run"

reasoning_checkpoint:
  hypothesis: "The two Windows CI failures in crates/sucrose-engine-web/tests/pages.rs are caused by the CRLF working copy of the include_str! page YouTubeContent.html: page_function ends a function at the first '\\n}\\n', which a CRLF file does not contain, so the slice runs to the end of the page and the end/branch asserts fail."
  confirming_evidence:
    - "A CRLF working copy of only YouTubeContent.html gives exactly 53 passed / 2 failed with the CI lines and messages (pages.rs:502:5, pages.rs:558:53)."
    - "Restoring the LF bytes of the same file gives 55 passed / 0 failed; Linux and macOS (LF checkouts) pass the same commit in CI."
  falsification_test: "If a CRLF copy had passed, or failed with other tests or messages, or if the LF copy had still failed, the line endings would not be the (whole) cause."
  fix_rationale: "The tests are right about the text in the repository (LF in the index); what differs is how a checkout writes it. eol=lf makes every checkout write the index's LF on every OS whatever core.autocrlf says, so the embedded pages and every include_str!/fixture are byte-identical everywhere; .editorconfig lf stops editors writing CRLF. This removes the cause for these two tests and for every other '\\n'-based search (scan: pages.rs:533/558/686) instead of patching one helper."
  blind_spots: "Windows-only tests have never run on an LF working copy on the maintainer's machine (CI never reached most of them on Windows); the full workspace test run after the refresh covers that. The real Windows CI confirmation needs a push only the maintainer does."
  candidate_causes:
    - "config: .gitattributes text=auto without eol + core.autocrlf=true on the Windows runners -> CRLF checkout (confirmed)"
    - "code: page_function in tests/pages.rs assumes '\\n' line ends (contributing; correct for the index text, made safe by the checkout policy)"
    - "environment: different rustc/toolchain on the Windows runners changing include_str! (eliminated: the local Windows toolchain reproduces it with CRLF only)"
  and_gate: "yes: it needs both the CRLF checkout (config) and a '\\n'-based search in the test (code). Removing either fixes it; the maintainer chose to remove the config condition repo-wide, which also covers the other '\\n' searches the scan found."

## Symptoms

expected: "crates/sucrose-engine-web/tests/pages.rs passes on every runner and every checkout."
actual: "On both GitHub-hosted Windows runners (run 46933384474) the pages test binary reports 53 passed, 2 failed: the two tests named in the trigger. Linux x64/ARM and macOS passed the same commit. The maintainer's machine passes."
errors: "pages.rs:502:5 'the pass also runs at once, not only after the next change'; pages.rs:558:53 'the end of the branch'"
timeline: "Windows CI had not reached this test binary since 2026-11-29 (earlier failures in the sucrose unit tests stopped cargo test first; fixed today in bbc9bc20/dd566d45/b8c3cfe9). 2026-12-02 run 46933384474 was the first to get here."
reproduction: "Windows CI cargo test --workspace; locally expected with a CRLF checkout of YouTubeContent.html."

## Eliminated

- hypothesis: "A difference of the Windows runners other than line endings (toolchain, include_str! handling, test order) makes the two pages tests fail"
  evidence: "The local Windows toolchain gives the same 53/2 with only YouTubeContent.html converted to CRLF and 55/0 with the LF bytes back; nothing else changed between the two runs."
  timestamp: 2026-12-02T18:36:23.621Z

## Evidence

- timestamp: 2026-12-02T18:16:21.096Z
  checked: "CI run 46933384474 Windows job logs (gh api repos/Taiizor/Sucrose/actions/jobs/<id>/logs)"
  found: "Both Windows jobs: the sucrose unit tests passed (including the three tests fixed earlier today), 36 test suites ran, then sucrose-engine-web --test pages failed with the two tests above; cargo test stopped there."
  implication: "Deterministic on Windows runners. Test binaries after sucrose-engine-web/pages (e.g. sucrose-sysinfo) still never ran on Windows CI."

- timestamp: 2026-12-02T18:16:21.096Z
  checked: "crates/sucrose-engine-web/tests/pages.rs page_function (line 529) and the two failing tests; crates/sucrose-engine-web/src/pages.rs GeneratedPage::html (include_str! of pages/*.html)"
  found: "page_function: end = html[start..].find(\"\\n}\\n\").map_or(html.len(), ...). With CRLF that find returns None, so the function slice runs to the end of the page. Both failure messages match that."
  implication: "Strongly supports the CRLF hypothesis; still to be proven by a local CRLF run."

- timestamp: 2026-12-02T18:16:21.096Z
  checked: "git ls-files --eol over the whole repo (orchestrator survey); .gitattributes; .editorconfig; rustfmt.toml; git config core.autocrlf"
  found: "4104 tracked files: index i/lf 3441, -text 605 (binary), none 58; NO file is i/crlf or i/mixed. Working copy: w/crlf 2835 (2243 under src/ legacy, the rest across .build .cargo .claude .github .images .localize .packages .planning apps crates docs exp xtask and root files), w/lf 606. .gitattributes is '* text=auto' (no eol). .editorconfig [*] has 'end_of_line = crlf' (line 38). rustfmt.toml has no newline_style. core.autocrlf=true in ~/.gitconfig (WSL). No .bat/.cmd files are tracked; .ps1 files exist (.build, .claude/skills/port-feature/capture.ps1, .packages/Chocolatey) and run fine with LF."
  implication: "Repo-wide LF needs no content change in the index: adding eol=lf only changes how working copies are written (eol=lf overrides core.autocrlf on every machine, including the Windows runners and the maintainer's native-Windows git). .editorconfig must switch to end_of_line = lf so editors stop writing CRLF."

- timestamp: 2026-12-02T18:20:44.708Z
  checked: "Proof run: crates/sucrose-engine-web/src/pages/YouTubeContent.html copied to the scratchpad, converted to CRLF in the working copy (sed 's/$/\\r/', 342 lines, git ls-files --eol showed i/lf w/crlf), cargo test -p sucrose-engine-web --test pages > target/crlf-proof.log"
  found: "test result: FAILED. 53 passed; 2 failed. a_playlist_makes_its_random_first_start_only_once_the_engine_said_it_shuffles panicked at crates\\sucrose-engine-web\\tests\\pages.rs:558:53 'the end of the branch'; the_youtube_page_hides_the_controls_next_to_the_player_not_only_inside_it panicked at pages.rs:502:5 'the pass also runs at once, not only after the next change'. Identical counts, lines and messages to CI run 46933384474."
  implication: "Hypothesis confirmed: the CRLF checkout of the include_str! page alone reproduces both Windows CI failures."

- timestamp: 2026-12-02T18:20:44.708Z
  checked: "Control run: the LF bytes restored from the scratchpad copy (cp, not git checkout-index, which would have written CRLF again under core.autocrlf=true); git ls-files --eol -> i/lf w/lf; git status --porcelain empty; cargo test -p sucrose-engine-web --test pages > target/lf-control.log"
  found: "test result: ok. 55 passed; 0 failed."
  implication: "Only the line endings of the checkout differ between the failing and the passing run (differential proof)."

- timestamp: 2026-12-02T18:20:44.708Z
  checked: "Nested line-ending config: git ls-files '*.gitattributes' / '*.editorconfig' and a find over the tree (target, node_modules, .git, bin, obj pruned); git grep for crlf / autocrlf / end_of_line / files.eol / newline_style outside src/ and .planning/"
  found: "Only the root .gitattributes and .editorconfig exist (tracked or not). The only setting that pins CRLF is .editorconfig line 38 'end_of_line = crlf'. rustfmt.toml has no newline_style. Every other CRLF mention is about output the code writes the C# way (Newtonsoft/CRLF theme and properties files, PropertyListener calls) or a test that forces CRLF itself."
  implication: "No nested rule contradicts the change; no tracked file has to stay CRLF."

- timestamp: 2026-12-02T18:21:55.909Z
  checked: "Scan of the workspace (crates, apps, xtask) for the same trap: every include_str!/include_bytes!, every test that reads a tracked fixture or source file (CARGO_MANIFEST_DIR, tests/fixtures, read_to_string/fs::read), every string or char '\\n' / '\\r\\n' pattern in find/contains/split/starts_with/ends_with/replace, and every hash or byte compare of tracked files"
  found: "Kind 1 ('\\n'-based pattern over checkout text, broken or weakened on a CRLF checkout, safe with eol=lf): crates/sucrose-engine-web/tests/pages.rs:533 page_function find('\\n}\\n') (fails: the two CI tests), pages.rs:558 find('\\n    }\\n') (fails), pages.rs:686 split('\\n  }\\n').next() over the PageVolume.js shim (silently weakened on CRLF: next() takes the whole rest, the assert still passes). Already CRLF-proof: apps/sucrose-portal/src/i18n.rs keys() (.lines()), crates/sucrose-engine-web/tests/args.rs legacy_block (.lines() over src/ Internal.cs), apps/sucrose/src/main.rs:132 include_str!(main.rs) (single-line substrings), crates/sucrose-core/tests/theme.rs:95 and crates/sucrose-config/tests/legacy.rs:77 (normalize CRLF/LF themselves), xtask/src/localize.rs:303 (normalizes). Kind 2 (assumes CRLF): none over checkout text; the CRLF asserts (apps/sucrose/src/service/properties.rs:1480, crates/sucrose-core/tests/{compatible,properties,theme}.rs, crates/sucrose-engine-web/tests/{js,pages}.rs:839) check what the code writes the C# way, independent of the checkout. Kind 3 (bytes/hash of tracked text): none; xtask media compares the committed GIF fixtures (-text, binary), fetch_engines hashes downloads, include_bytes! only reads .ico files, portal.rs byte compares compare a copy with its own source."
  implication: "No test or fixture depends on CRLF on purpose; with every checkout LF the three Kind 1 sites behave as they do on Linux/macOS CI. No test code change is needed; the fix is the checkout policy."

- timestamp: 2026-12-02T18:23:41.613Z
  checked: "Fix applied: .gitattributes '* text=auto' -> '* text=auto eol=lf' (comment names D-051), .editorconfig [*] 'end_of_line = crlf' -> 'end_of_line = lf', docs/DECISIONS.md D-051, CLAUDE.md Conventions line; the three w/crlf files among them were first rewritten as LF (sed 's/\\r$//', no content change). Staged them, then git add --renormalize . (31 s)"
  found: "git status --porcelain: exactly 'M  .editorconfig', 'M  .gitattributes', 'M  CLAUDE.md', 'M  docs/DECISIONS.md'; git diff --cached --stat 4 files, 12 insertions, 3 deletions. Renormalize staged no other file (the index held no CRLF)."
  implication: "eol=lf is in the index; the working-copy refresh can start."

- timestamp: 2026-12-02T18:32:27.074Z
  checked: "Working-copy refresh. First attempt: git checkout-index -f on the 2832 i/lf w/crlf files (xargs -0 -n 200) exited 0 but rewrote nothing: checkout_entry skips an entry whose stat still matches the index, even with -f. Tried one file with touch + checkout-index -f (.build/README.md -> w/lf, git diff empty). Then the whole list: touch -- files && git checkout-index -f -- files per batch of 200 (162 s, no errors), then git add -- on the 2831 entries git status showed as ' M' only because the cached size was the CRLF size (git diff --name-only was 0 lines before the add, so the add changed no blob, only the cached stat; 76 s)."
  found: "git ls-files --eol: 3441 i/lf w/lf, 605 -text, 58 none, 0 w/crlf (before: 2835 w/crlf). git status --porcelain: only the 4 staged files; git diff --cached --stat unchanged (4 files, 12+/3-). No file failed to rewrite; no untracked or ignored file was touched (only paths from git ls-files)."
  implication: "The maintainer's working copy is LF everywhere, as every future checkout will be."

- timestamp: 2026-12-02T18:36:18.391Z
  checked: "Gates on the refreshed LF working copy, from the repo root: cargo fmt --all --check > target/lf-fmt.log; cargo clippy --workspace --all-targets -- -D warnings > target/lf-clippy.log; cargo test --workspace --no-fail-fast > target/lf-test.log (97 s)"
  found: "fmt: exit 0, empty log. clippy: exit 0, no warning. test: exit 0; 70 'test result' lines, 2627 passed, 0 failed, 117 ignored, no FAILED test, no error line; tests/pages.rs 55 passed, 0 failed; the Windows-only suites (apps/sucrose unit 698/0, portal.rs 41/0, manifest.rs, sucrose-platform 193/0, sucrose-sysinfo 97/0, xtask 158/0) all pass on the LF working copy."
  implication: "No test depends on a CRLF checkout; the change breaks nothing on the maintainer's machine."

- timestamp: 2026-12-02T18:36:18.391Z
  checked: "Revert-and-reconfirm of the attribute itself, in a scratch repo on the Linux filesystem (scratchpad/eol-demo, deleted afterwards): commit 1 = the HEAD .gitattributes ('* text=auto') + YouTubeContent.html, commit 2 = the new .gitattributes ('* text=auto eol=lf'); fresh no-checkout clones checked out with core.autocrlf=true (the Windows runners' setting)"
  found: "Old attribute: i/lf w/crlf, sha256 3a25341f...f1d, byte-identical to the sed-made CRLF file of the proof run (53 passed / 2 failed). New attribute: i/lf w/lf, sha256 30042754...08c, byte-identical to the current working copy (55 passed / 0 failed)."
  implication: "Without the change git writes exactly the bytes that fail; with it git writes exactly the bytes that pass, under the runners' core.autocrlf=true."

- timestamp: 2026-12-02T18:36:18.391Z
  checked: "Commit"
  found: "c535b978 build: check out every text file with LF (.editorconfig, .gitattributes, CLAUDE.md, docs/DECISIONS.md; 12 insertions, 3 deletions). git status --porcelain empty afterwards."
  implication: "Fix committed; not pushed (the maintainer pushes; the next Windows CI run is the external confirmation)."

## Resolution

root_cause: "Config AND code: .gitattributes had '* text=auto' without eol, so the GitHub Windows runners (core.autocrlf=true) checked every text file out with CRLF, and crates/sucrose-engine-web/tests/pages.rs searches the include_str! page YouTubeContent.html for '\\n}\\n' (page_function) and '\\n    }\\n'; a CRLF page contains neither, so page_function returned the rest of the page and the asserts at pages.rs:502 and pages.rs:558 failed. The index always held LF (Linux/macOS checkouts and the maintainer's LF copy of that file passed). .editorconfig 'end_of_line = crlf' kept editors writing CRLF on the maintainer's side."
fix: "Maintainer's choice, repo-wide and permanent: .gitattributes '* text=auto eol=lf', .editorconfig [*] 'end_of_line = lf', docs/DECISIONS.md D-051, CLAUDE.md Conventions line ('Text files are LF everywhere ...; do not write CRLF'). git add --renormalize . changed no other file (no CRLF in the index). The maintainer's working copy was refreshed: 2832 tracked w/crlf files (about 2243 under legacy src/) rewritten as LF from the index (touch + git checkout-index -f, then git add on the stat-only entries; no content change, no untracked or ignored file touched); git ls-files --eol shows 0 w/crlf. No test code changed: the scan found no test or fixture that needs CRLF. Commit c535b978 (not pushed)."
verification:
  target_test: { result: pass, note: "cargo test -p sucrose-engine-web --test pages on the LF checkout 55 passed / 0 failed; the same file as CRLF 53 / 2 with the CI messages" }
  mutation_check: { result: skipped, reason_if_skipped: "config-only fix (a git attribute); no mutation tool for .gitattributes; replaced by the byte-level revert-and-reconfirm below" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "diff adds eol=lf and flips crlf->lf; nothing removed or short-circuited; no assertion weakened" }
  adjacent_tests: { result: pass, suites_run: ["cargo fmt --all --check", "cargo clippy --workspace --all-targets -- -D warnings", "cargo test --workspace --no-fail-fast: 70 result lines, 2627 passed, 0 failed, 117 ignored"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "scratch repo, core.autocrlf=true: old attribute -> CRLF bytes identical to the failing proof file; new attribute -> LF bytes identical to the passing working copy" }
  external: "the next Windows CI run after the maintainer's push (windows-latest, windows-11-arm) is the real-environment confirmation; test binaries after sucrose-engine-web/pages run there for the first time since 2026-11-29"
  guardrail_verdict: accepted
oracle_type: specified (the tests' own assertions over the committed LF page text)
files_changed: [".gitattributes", ".editorconfig", "docs/DECISIONS.md", "CLAUDE.md"]

## Orchestrator notes (environment)

- The maintainer explicitly asked for repo-wide permanent LF (overrides the usual 'preserve existing line endings' rule for this repo from now on).
- Next decision id in docs/DECISIONS.md is D-051 (last is D-050).
- .planning/debug is gitignored by [Dd]ebug/: commit the session file with git add -f. Do not push.

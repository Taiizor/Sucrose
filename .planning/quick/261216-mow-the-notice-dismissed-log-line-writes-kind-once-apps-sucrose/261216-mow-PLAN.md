---
phase: quick-261216-mow
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose/src/notices.rs
  - .planning/phases/05-m4-product-features/05-UI-SPEC.md
autonomous: true
requirements: [SVC-05]  # Complete since 2026-12-10 (05-UAT tests 6, 7 and 10); this corrects one log line and one UI-SPEC sentence, the status does not change
requirements-completed: []

must_haves:
  truths:
    - "When the user dismisses a notice the service writes the line notice dismissed kind=Service (or kind=Renderer) with the kind once, carried by the structured field kind (kind = ?kind) only, instead of notice dismissed kind=Service kind=Service (debug session tray-tooltip-notice-missing, follow-up; STATE.md 'Still open')"
    - "Every check text the planning records name for this line (notice dismissed kind=, notice dismissed kind=Service, the bare notice dismissed) still matches the new line, and a dismiss that clears nothing still logs nothing"
    - "The unit test notices::tests::dismissing_a_notice_logs_its_kind_once captures the line through a tracing_subscriber fmt subscriber (the formatter of sucrose-log's file layer) and failed on the doubled kind before the change (target/vlog/261216-mow-red.log) and passes after it"
    - "The Notice banners bullet of 05-UI-SPEC (Layout, Crash dialog and notices (Round D)) states the rule f5b184ca shipped: the rule line, else the status line, first, then the notice line after ' · ' within 127 UTF-16 units; beside a rule line the rule stays whole and the notice line is cut with '…'; beside a status line the status line is cut with '…' so the notice line is always whole; the bullet no longer says the notice line is dropped"
    - "cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings and cargo test -p sucrose -j 4 pass; Cargo.toml, Cargo.lock and apps/sucrose/Cargo.toml are unchanged; nothing is pushed; .planning/STATE.md is left to the coordinator"
  artifacts:
    - path: apps/sucrose/src/notices.rs
      provides: "the notice dismissed line with the kind as a structured field only, and the test that pins it"
      contains: 'tracing::info!(kind = ?kind, "notice dismissed");'
    - path: .planning/phases/05-m4-product-features/05-UI-SPEC.md
      provides: "the Notice banners bullet matching the shipped tooltip rule"
      contains: "so the notice line is always whole"
  key_links:
    - from: apps/sucrose/src/service.rs
      to: apps/sucrose/src/notices.rs
      via: "PortalRequest::DismissNotice(kind) reaches notices.dismiss(kind) (service.rs line ~3825), which writes the line"
    - from: crates/sucrose-log/src/lib.rs
      to: apps/sucrose/src/notices.rs
      via: "fmt::layer().with_ansi(false) writes the message, then each field as name=value (kind=Service); the test's fmt subscriber formats the same way"
---

<objective>
Make the service's "notice dismissed" log line name the kind once (apps/sucrose/src/notices.rs, Notices::dismiss), keeping the structured field `kind`, and correct the one sentence of 05-UI-SPEC's Layout section that still says the tray tooltip's notice line is dropped, although debug session tray-tooltip-notice-missing (fix f5b184ca) made the notice line give way only beside a rule line and made the status line give way otherwise.

Purpose: the two "Still open" items of STATE.md that 05-CONTEXT and STATE route to `/gsd-quick`: a log line that reads `notice dismissed kind=Service kind=Service` on the maintainer's machine, and a UI-SPEC sentence that contradicts the shipped code, docs/FEATURES.md and 05-UI-SPEC's own copywriting row 426.

Output: a one-line change of the log macro plus a unit test that pins the line (notices.rs), the corrected UI-SPEC sentence, two commits, no push.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@apps/sucrose/src/notices.rs
@.planning/debug/resolved/tray-tooltip-notice-missing.md

Findings made at planning time (2026-12-16, HEAD 269d1689), so the executor does not repeat the research:

- The line: apps/sucrose/src/notices.rs line 187, inside `Notices::dismiss` (only when something was cleared), is `tracing::info!` with the field `kind = ?kind` and a message string that repeats the kind through an inline `{kind:?}` placeholder. sucrose-log's file layer (crates/sucrose-log/src/lib.rs line 46, `fmt::layer().with_writer(writer).with_ansi(false)`) writes the message, then each field as `name=value`, which gave `notice dismissed kind=Service kind=Service` in the maintainer's log (debug session evidence, 2026-12-10T17:19:16Z). `NoticeKindView` (crates/sucrose-ipc/src/portal.rs line ~438) derives Debug, so the field reads `Service` or `Renderer`. After the change the file line is `notice dismissed kind=Service`.
- Who reads the text (rg over the repository without target/ and src/): no test, xtask check or committed script matches "notice dismissed"; the code has it only at notices.rs:187. The planning records name it as `notice dismissed kind=` (05-62-PLAN, 05-62-SUMMARY, 05-75-PLAN), `notice dismissed kind=Service` (05-75-SUMMARY R9) or the bare `notice dismissed` (05-UAT test 6, 05-75-SUMMARY, 261210-t6p-PLAN); the new line matches all of them. The scratch target/round-d-probe/checks.py line 295 looks for a row holding 'notice dismissed' and 'Service', also still true. The records that quote the doubled line as it was logged then (the debug session's evidence) are history and stay unchanged.
- How this crate captures log lines in tests: power_override.rs, telemetry.rs and data_hub.rs each keep a private `Collector` in their tests module; telemetry.rs's `lines_during` calls `tracing::callsite::rebuild_interest_cache()` inside `tracing::subscriber::with_default`, because a callsite first reached on another test thread with no collector caches "never" and its lines would go missing. `tracing-subscriber` is an unconditional dev-dependency of apps/sucrose (workspace features `env-filter`, `fmt`), so the test compiles on Windows, Linux and macOS; `mod notices` in main.rs has no cfg.
- Not part of this item: the renderer notice line at notices.rs line 171 (`renderer notice monitor=` with the fields `slot` and `monitor`) repeats the monitor the same way, but its check text `renderer notice monitor=` (05-62, 05-75) would stop matching if its message changed, so it stays exactly as it is.
- UI-SPEC: .planning/phases/05-m4-product-features/05-UI-SPEC.md line 615 is the Layout bullet "- **Notice banners**" under "### Crash dialog and notices (Round D)"; only its last sentence is wrong. The copywriting row 426 (maintainer, 2026-12-03: the notice "shown after the rule line, cut first when the tooltip would pass 127 UTF-16 units") describes the rule-line case the code keeps and stays as written; the overflow row at line 702 stays too. The shipped rule is `notices::tooltip_with_notice` (notices.rs lines ~272-300, enum `Lead` at line ~238) and the docs/FEATURES.md row "Crash dialog and crash reports" already describes it (updated by f5b184ca), so FEATURES needs no change. No user-visible text and no translation key changes in this plan.
</context>

<planner_contributions_record>
- ai-integration (API coverage): the detector ran over this plan's text and returned detected false; no external API is integrated (a log line and a design-spec sentence), so no COVERAGE.md is written.
- assumption-delta: skipped, a quick task has no ROADMAP phase section to scan (phase_unresolved); nothing becomes plural, optional or chosen.
- schema-gate: no ORM schema file in scope (Rust workspace); no push task.
- security: threat_model below at ASVS level 1, block on high.
- maintainer checks: none; the line is proven by the unit test and the UI-SPEC sentence by its gates, nothing needs an eye on screen.
</planner_contributions_record>

<executor_environment>
- cargo is the Windows toolchain behind a WSL wrapper (it builds Windows binaries); run it from the repository root under /mnt/e. Run every cargo test with `-j 4` (os error 1455 is the Windows commit limit) and write its output to a file under target/vlog/, then read the file; never `--watch`.
- Before the SUMMARY: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`; keep the code warning-free on Linux and macOS too (CI runs clippy there): the new test uses no cfg and no Windows-only item.
- Text files are LF (D-051); both files are i/lf in the index. No /mnt path in a committed file.
- Safety on the maintainer's machine: this plan starts no app (no sucrose.exe, no Portal, no tray), takes no screen capture, synthesizes no input and touches no window; it writes nothing under %APPDATA%\Sucrose, the library, the C# install, the registry or sucrose.soferity.com; no UAC, no install or uninstall. Executors never push; no remote git at all is needed.
</executor_environment>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Pin the dismissed-notice line with a test, see it fail on the doubled kind, log the kind once</name>
  <files>apps/sucrose/src/notices.rs</files>
  <behavior>
    - With a service notice and a renderer notice pending, dismissing Service, then Renderer, then Service again inside the capture returns true, true, false.
    - Exactly two captured lines contain "notice dismissed": the first contains "notice dismissed kind=Service", the second "notice dismissed kind=Renderer" (the text the planning records check for keeps matching).
    - Each of those two lines contains the text "kind=" exactly once; on HEAD this fails, because each line holds it twice.
    - The third dismiss clears nothing and adds no line.
  </behavior>
  <action>
First record the commit this task starts from: mkdir -p target/vlog and write the output of git rev-parse HEAD to target/vlog/261216-mow-base.txt (the manifest gate compares against it; sibling items of the batch run before or after this one on the same tree, so no fixed sha is used).

RED. In the existing #[cfg(test)] mod tests of apps/sucrose/src/notices.rs add one test, dismissing_a_notice_logs_its_kind_once, with a one-sentence doc comment: the service log names the dismissed kind once (the maintainer's log of debug session tray-tooltip-notice-missing had it twice in one line). Write it with the formatter the service's log file uses, so it proves the real line and not a hand-made format:
- In the tests module add a small private writer type: a cloneable newtype over Arc of Mutex of Vec of u8 that implements std::io::Write (write appends the bytes under the lock, taking a poisoned lock back with PoisonError::into_inner as the crate's Collectors do, and returns the length; flush returns Ok). Put its imports in the tests module only.
- Build the subscriber with tracing_subscriber::fmt(), with_writer given a move closure that returns a clone of the writer, with_ansi(false), without_time(), with_target(false), with_level(false), then finish().
- Before the capture build the notices with Notices::new(Some(ServiceNotice { report_saved: false })) and call add_renderer(1, "DISPLAY1"), so the renderer notice line stays out of the captured text.
- Inside tracing::subscriber::with_default(subscriber, closure) call tracing::callsite::rebuild_interest_cache() first (telemetry.rs's lines_during gives the reason), then dismiss(NoticeKindView::Service), dismiss(NoticeKindView::Renderer) and dismiss(NoticeKindView::Service) again, and return the three results; assert they equal [true, true, false].
- Read the buffer as a String (String::from_utf8 with expect("the fmt layer writes UTF-8")), keep the lines that contain "notice dismissed", and assert: there are exactly two (message prints the whole captured text); the first contains "notice dismissed kind=Service" and the second "notice dismissed kind=Renderer"; for each of the two, line.matches("kind=").count() equals 1, with a message that prints the line (so the RED output shows the doubled line).
Follow .claude/rules/rust.md (no println, expect only with a message that says why). Add no dependency and no feature.

Run it with the output kept: cargo test -p sucrose -j 4 --bin sucrose notices::tests::dismissing_a_notice_logs_its_kind_once, stdout and stderr through tee into target/vlog/261216-mow-red.log. It must FAIL on the kind count, with the printed line holding kind=Service twice. If it passes, captures no line, or fails for another reason, stop and report: the capture does not see the service's line and proves nothing.

GREEN. In Notices::dismiss keep the field kind = ?kind (the structured field, as the item asks and rust.md wants) and make the message the plain literal "notice dismissed", dropping the inline kind from the message string, so the line reads tracing::info!(kind = ?kind, "notice dismissed"); and the log file gets notice dismissed kind=Service. Leave the renderer notice line (line ~171) and every other line of the file's production code unchanged (see the context finding: its check text would break).

Run the test again with the output in target/vlog/261216-mow-green.log (it passes), then cargo fmt --all. Commit apps/sucrose/src/notices.rs alone (LF) as fix(quick-261216-mow): log the dismissed notice's kind once. No app run.
  </action>
  <verify>
    <automated>cargo test -p sucrose -j 4 --bin sucrose notices::tests::dismissing_a_notice_logs_its_kind_once</automated>
    <automated>grep -c 'kind=Service kind=Service' target/vlog/261216-mow-red.log  [HEAD=error:2 EXPECT>=1 @269d1689]</automated>
    <automated>grep -cF 'kind={kind:?}' apps/sucrose/src/notices.rs  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -cF 'tracing::info!(kind = ?kind, "notice dismissed");' apps/sucrose/src/notices.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'fn dismissing_a_notice_logs_its_kind_once' apps/sucrose/src/notices.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'rebuild_interest_cache' apps/sucrose/src/notices.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -cF 'renderer notice monitor={monitor}' apps/sucrose/src/notices.rs  [HEAD=1 EXPECT==1 @269d1689 GUARD MUTATION: rewriting the renderer notice message of line ~171 turns it to 0]</automated>
    <automated>git diff --quiet "$(cat target/vlog/261216-mow-base.txt)" -- Cargo.toml Cargo.lock apps/sucrose/Cargo.toml</automated>
  </verify>
  <done>261216-mow-red.log shows the new test failing on a line with kind=Service twice; after the message change the test passes (261216-mow-green.log); the log line carries the kind only as the structured field and the file line reads notice dismissed kind=Service; the renderer notice line is unchanged; one fix commit holds notices.rs alone; no manifest or lock file changed.</done>
</task>

<task type="auto">
  <name>Task 2: Correct 05-UI-SPEC's tooltip sentence and run the crate's gates</name>
  <files>.planning/phases/05-m4-product-features/05-UI-SPEC.md</files>
  <action>
In .planning/phases/05-m4-product-features/05-UI-SPEC.md, in the Layout bullet that begins "- **Notice banners**" (line 615, under "### Crash dialog and notices (Round D)"), replace only its last sentence, the one that starts "A rule line (Paused or Closed) always comes first in the tooltip" and runs to the end of the line, with this text (the characters " · " and "…" as written, UTF-8):

The tooltip starts with the rule line (Paused or Closed) while a rule holds the wallpaper, else with the status line (playing, no wallpaper, failed, renderer stopped), then the notice line separated by " · ", all within the 127 UTF-16 units the notification area keeps. When both do not fit whole, a rule line stays whole and the notice line is cut with "…" (it is left out only when not one character of it fits); a status line is cut with "…" instead, so the notice line is always whole (debug session tray-tooltip-notice-missing, fix f5b184ca; docs/FEATURES.md row "Crash dialog and crash reports").

Keep the rest of that bullet, the copywriting row 426 and the overflow row at line 702 as they are (context: row 426 is the maintainer's rule-line copy, which the code keeps). The edit stays on that one line, so the line count of the file does not change. Do not edit docs/FEATURES.md (it already states this rule), the debug session file or .planning/STATE.md (the coordinator records the task).

Then run the gates once, each with its output in a file under target/vlog/ that you read: cargo fmt --all -- --check; cargo clippy --workspace --all-targets -- -D warnings into target/vlog/261216-mow-clippy.log; cargo test -p sucrose -j 4 into target/vlog/261216-mow-test.log (the only crate this plan changes; its ignored desktop tests stay ignored). All three must pass. Commit the UI-SPEC alone (LF) as docs(quick-261216-mow): 05-UI-SPEC states the shipped tooltip rule for the notice line. No push.
  </action>
  <verify>
    <automated>grep -c 'is dropped before the rule' .planning/phases/05-m4-product-features/05-UI-SPEC.md  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -F -- '- **Notice banners**' .planning/phases/05-m4-product-features/05-UI-SPEC.md | grep -c dropped  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'so the notice line is always whole' .planning/phases/05-m4-product-features/05-UI-SPEC.md  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'tray-tooltip-notice-missing' .planning/phases/05-m4-product-features/05-UI-SPEC.md  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -cF -- '- **Notice banners**' .planning/phases/05-m4-product-features/05-UI-SPEC.md  [HEAD=1 EXPECT==1 @269d1689 GUARD MUTATION: replacing the whole bullet instead of its last sentence turns it to 0]</automated>
    <automated>git diff --numstat "$(cat target/vlog/261216-mow-base.txt)" -- .planning/phases/05-m4-product-features/05-UI-SPEC.md  [EXPECT: 1 added, 1 deleted]</automated>
    <automated>cargo fmt --all -- --check</automated>
    <automated>cargo clippy --workspace --all-targets -- -D warnings</automated>
    <automated>cargo test -p sucrose -j 4</automated>
  </verify>
  <done>The Notice banners bullet states the shipped tooltip rule (rule line whole with the notice cut, status line cut with the notice whole) and no longer says the notice line is dropped; only that line of the UI-SPEC changed; fmt, workspace clippy and the sucrose tests pass (outputs in target/vlog/261216-mow-clippy.log and 261216-mow-test.log); a docs commit holds the UI-SPEC alone; nothing is pushed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| service -> log file | The service writes the dismissed notice's kind, a two-value enum from the Portal's IPC request; no free text and no personal data crosses into the log |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-mow-01 | Repudiation | apps/sucrose/src/notices.rs (notice dismissed line) | low | mitigate | The line keeps its structured kind field and its check text notice dismissed kind=; dismissing_a_notice_logs_its_kind_once pins one line per cleared notice and none for an empty dismiss |
| T-mow-02 | Information disclosure | service log | low | accept | The field is the NoticeKindView variant name (Service or Renderer) only; no path, user name or installation ID is added |
| T-mow-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package install and no new crate, feature or dev-dependency (tracing-subscriber is already a dev-dependency of apps/sucrose); Task 1 checks that Cargo.toml, Cargo.lock and apps/sucrose/Cargo.toml are unchanged against the base commit |
</threat_model>

<verification>
- cargo test -p sucrose -j 4 --bin sucrose notices::tests::dismissing_a_notice_logs_its_kind_once failed before the message change (target/vlog/261216-mow-red.log, a line with kind=Service twice) and passes after it.
- cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings and cargo test -p sucrose -j 4 pass.
- The grep gates of both tasks hold; Cargo.toml, Cargo.lock and apps/sucrose/Cargo.toml are unchanged; only line 615 of 05-UI-SPEC changed.
- Two commits on develop-rust (fix, then docs), no push; .planning/STATE.md untouched by the executor.
</verification>

<success_criteria>
- The service log names a dismissed notice's kind once (notice dismissed kind=Service), and every check text the planning records name for the line still matches it.
- A unit test with the log file's own formatter guards the line, and its RED run proved it catches the doubled kind.
- 05-UI-SPEC's Layout text agrees with the shipped tooltip rule, its copywriting row 426 and docs/FEATURES.md.
</success_criteria>

<output>
Create `.planning/quick/261216-mow-the-notice-dismissed-log-line-writes-kind-once-apps-sucrose/261216-mow-SUMMARY.md` when done (the RED and GREEN outputs, commit hashes, the gates with their results, and a line that the renderer notice line at notices.rs ~171 repeats its monitor the same way and was left unchanged on purpose).
</output>

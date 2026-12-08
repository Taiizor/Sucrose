---
phase: quick-261208-jwh
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - apps/sucrose-portal/src/assets.rs
  - apps/sucrose-portal/src/theme.rs
  - docs/FEATURES.md
  - docs/GPUI.md
autonomous: true
requirements: [STOR-05]  # Report a theme is Complete since 05-29/05-33; this fixes the missing icon of its menu item, the status does not change

estimate:
  tokens: 35000  # estimate-calibration 2026-12-08: factor 1, 0 samples, applied false
  raw_tokens: 35000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "PortalAssets (the asset source main.rs registers with .with_assets) loads icons/flag.svg: Flag is in the icon_assets!(PageIcons, [...]) list of apps/sucrose-portal/src/assets.rs, so the store card's Report Theme menu item (IconName::Flag, store/card.rs) draws its icon and no longer logs could not find asset"
    - "The icon comes from the same pinned catalog as every other Portal icon (gpui-kit-assets 0.13.0, Lucide, ISC as LICENSE-LUCIDE in that crate says); no SVG file is copied into the repository and no crate, feature or dependency is added"
    - "The unit test every_icon_the_portal_names_is_embedded scans every Rust file under apps/sucrose-portal/src for IconName::<Name>, maps each name through gpui_kit::assets::IconName::ALL to its path and fails, naming file:line, name and path, when PortalAssets does not load it; before the Flag line it failed on exactly one entry, IconName::Flag -> icons/flag.svg (proof kept in target/quick-261208-jwh/red.txt), after it it passes"
    - "docs/FEATURES.md row 'Report a theme (Soferity API)' says the 05-33 defect is fixed in quick 261208-jwh and names the guarding test, and the assets bullet of docs/GPUI.md names the test; both say what was and was not checked (no running Portal in this task)"
    - "cargo fmt --all -- --check, cargo clippy -p sucrose-portal --all-targets -- -D warnings and cargo test -p sucrose-portal pass; nothing is pushed and STATE.md is left to the orchestrator"
  artifacts:
    - path: apps/sucrose-portal/src/assets.rs
      provides: "Flag in PageIcons and the test every_icon_the_portal_names_is_embedded"
      contains: "fn every_icon_the_portal_names_is_embedded"
    - path: apps/sucrose-portal/src/theme.rs
      provides: "the source walker rust_files shared with the new scan (visibility only)"
      contains: "pub(crate) fn rust_files"
    - path: docs/FEATURES.md
      provides: "the Report a theme row with the defect marked fixed"
      contains: "fixed in quick 261208-jwh"
    - path: docs/GPUI.md
      provides: "the assets bullet naming the guarding test"
      contains: "every_icon_the_portal_names_is_embedded"
  key_links:
    - from: apps/sucrose-portal/src/store/card.rs
      to: apps/sucrose-portal/src/assets.rs
      via: "IconName::Flag resolves to the path icons/flag.svg, which PortalAssets::load serves from PageIcons before falling back to gpui_kit::assets::Assets"
    - from: apps/sucrose-portal/src/main.rs
      to: apps/sucrose-portal/src/assets.rs
      via: ".with_assets(assets::PortalAssets) registers the source the test checks"
    - from: apps/sucrose-portal/src/assets.rs
      to: apps/sucrose-portal/src/theme.rs
      via: "the test walks the sources with crate::theme::tests::rust_files, the walker of the scans no_physical_edges_outside_the_allow_list and no_directional_icon_outside_flip_icon"
---

<objective>
Register the missing Lucide icon icons/flag.svg in the Portal's embedded assets so the store card's Report Theme menu item (IconName::Flag at apps/sucrose-portal/src/store/card.rs:119) draws its icon instead of logging `could not find asset at path "icons/flag.svg"` (207 ERROR lines in the 05-33 Portal log, 05-33-SUMMARY.md "Log findings" G1 and item 4), and add a unit test that fails whenever an icon the Portal names has no embedded asset, so the next missing icon is caught by `cargo test` instead of a maintainer run.

Purpose: a menu item without its icon and a log full of ERROR lines on every store page; the same gap would recur with the next icon a page adds (docs/GPUI.md already warns that an unregistered icon renders as nothing).

Output: one line in the PageIcons list plus the scan test (assets.rs), a visibility change of the shared source walker (theme.rs), the FEATURES row and GPUI bullet updated, two commits, no push.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@apps/sucrose-portal/src/assets.rs

Findings made at planning time (2026-12-08, HEAD ca121ca2), so the executor does not need to repeat the research:

- How the Portal embeds icons: apps/sucrose-portal/src/assets.rs declares `gpui_kit::assets::icon_assets!(PageIcons, [ArrowLeft, Baby, ... Zap])` (107 names, alphabetical) and `PortalAssets`, whose `AssetSource::load` asks PageIcons first and falls back to `gpui_kit::assets::Assets` (the default component bundle, the 106 paths of default-icons.txt). main.rs:157 registers it with `.with_assets(assets::PortalAssets)`. docs/GPUI.md line 29 documents this.
- Where the icons come from: the macro (gpui-kit-assets 0.13.0, src/lib.rs) embeds the SVG bytes of the named variants from the crate's bundled catalog (1,830 SVGs: all Lucide 1.43.0 icons plus 12 GPUI Kit ones). `assets/icons/flag.svg` exists there; Flag is not in default-icons.txt and not in PageIcons, which is the whole defect. License: the catalog's LICENSE-LUCIDE is ISC (Lucide) plus MIT for the Feather-derived icons it lists; flag is not on the Feather list, so it is ISC like most icons the Portal already embeds. No attribution file in the repository names Lucide (rg over the repo outside src/, exp/, target/), so adding one more icon of the same set changes no notice.
- What the test can use: gpui-kit-assets generates `IconName` with `#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, ...)]`, `IconName::ALL` (every variant) and `IconName::path(self) -> SharedString` (build.rs lines 54-63). `PortalAssets.load` of a path nobody embeds returns Err from the fallback (`Assets.load("icons/accessibility.svg").is_err()` in the crate's tests/icons.rs), of an embedded one `Ok(Some(bytes))`.
- Live check of the scope: `rg -o --no-filename "IconName::[A-Z][A-Za-z0-9]*" apps/sucrose-portal/src | sort -u` gives 113 distinct names; each maps to an existing SVG of the catalog, and Flag is the only one in neither default-icons.txt nor PageIcons. So the new test fails on Flag alone before the fix and passes after it.
- The walker: theme.rs line 1283 `fn rust_files(dir, found)` inside `#[cfg(test)] mod tests` (line 496-497) is used by the two source scans of that module; there is no shared test-support module in the Portal.
</context>

<planner_contributions_record>
- ai-integration (API coverage): the detector fired (detected true) only on the words "Soferity API" of the FEATURES row title this plan edits; no external API is integrated, so COVERAGE.md in this directory holds the reasoned "No external API integration" declaration instead of a matrix.
- assumption-delta: skipped, a quick task has no ROADMAP phase section to scan (phase_unresolved); nothing becomes plural, optional or chosen here.
- schema-gate: no ORM schema file in scope (Rust workspace, no Prisma/Drizzle/Payload/Supabase/TypeORM files); no push task.
- security: threat_model below at ASVS level 1, block on high.
</planner_contributions_record>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Test that every icon the Portal names is embedded, see it fail on Flag, register Flag</name>
  <files>apps/sucrose-portal/src/assets.rs, apps/sucrose-portal/src/theme.rs</files>
  <precondition>Cargo.toml pins gpui-kit = "=0.13.0" (the test relies on IconName::ALL, the Debug derive and IconName::path of gpui-kit-assets 0.13.0): grep -c 'gpui-kit = "=0.13.0"' Cargo.toml prints 1.</precondition>
  <behavior>
    - Before the fix: every_icon_the_portal_names_is_embedded fails, and its message holds exactly one offending entry, store/card.rs:119 with IconName::Flag and icons/flag.svg.
    - After Flag is added to PageIcons: the test passes.
    - The scan finds more than 50 distinct icon names (113 at planning time), so a scan that reads nothing cannot pass.
    - A token after IconName:: that is not a variant of IconName::ALL (it can only be in a comment or a string; code with one does not compile) is reported too, as not a variant.
  </behavior>
  <action>
First record the commit this task starts from: mkdir -p target/quick-261208-jwh and write the output of git rev-parse HEAD to target/quick-261208-jwh/base.txt (the manifest gate compares against it; another quick task, 261208-jwm, may change Cargo.lock before this one runs, so no fixed sha or relative anchor is used).

RED. In apps/sucrose-portal/src/theme.rs change only visibility so the new scan can reuse the existing walker: the test module declaration at line 497 becomes pub(crate) mod tests (the #[cfg(test)] above it stays) and fn rust_files at line 1283 becomes pub(crate) fn rust_files. No other edit in theme.rs.

In apps/sucrose-portal/src/assets.rs add a #[cfg(test)] mod tests at the end of the file (use super::*, and gpui_kit::assets::IconName) with one test, every_icon_the_portal_names_is_embedded, doc-commented in one or two sentences: an icon that no asset source of the Portal embeds draws nothing and logs could not find asset (the Report Theme item's Flag in 05-33), so every IconName the Portal's sources name is loaded through PortalAssets. Steps, written like the two scans in theme.rs:
- Build a map from the Debug name of each variant of IconName::ALL (format with {:?}) to its path().
- Collect the files with crate::theme::tests::rust_files over Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), assert more than 20 files as the theme scans do, compute each file's path relative to src with backslashes turned into slashes, skip assets.rs itself (its icon list has no IconName:: prefix and the test names the type), and read each file with expect("a source file reads").
- On each line (numbered from 1) find every occurrence of the text IconName:: (match_indices) and take the run of ASCII alphanumerics and underscores right after it; ignore an empty run and one whose first character is not an ASCII capital (a method call such as IconName::path).
- Assert that more than 50 distinct names were found.
- For each occurrence: a name missing from the map adds the entry "relative:line: IconName::Name is not a variant of gpui_kit::assets::IconName"; otherwise, when PortalAssets.load(&path) is not Ok(Some(_)) (both Err, which the fallback Assets returns for a path it lacks, and Ok(None) count as missing), it adds "relative:line: IconName::Name -> path has no embedded asset (add Name to PageIcons)".
- Assert the list is empty, with a message that starts "icons the Portal names but does not embed (each would draw nothing and log could not find asset):" followed by the entries, one per line.
Follow .claude/rules/rust.md (expect with a message that says why, no unwrap on I/O, no println).

Run it and keep the output (target/ is gitignored): cargo test -p sucrose-portal every_icon_the_portal_names_is_embedded with stdout and stderr through tee into target/quick-261208-jwh/red.txt. It must FAIL with exactly one entry, IconName::Flag -> icons/flag.svg at store/card.rs:119. If it passes, or names any other icon, stop and report: the planning-time scope check (Flag the only missing icon) no longer holds.

GREEN. Add Flag to the icon_assets!(PageIcons, [...]) list of assets.rs between Fish and FlaskConical (the list is alphabetical), on its own line with the same eight-space indent and trailing comma. Do not copy any SVG into the repository and do not touch Cargo.toml or Cargo.lock: the macro embeds the catalog's own flag.svg, the same set and license as the other 107 names. Do not prune the names of PageIcons that the default bundle also has; they are harmless and out of scope.

Run the test again (passes), then cargo fmt --all and cargo clippy -p sucrose-portal --all-targets -- -D warnings. Commit apps/sucrose-portal/src/assets.rs and apps/sucrose-portal/src/theme.rs only (LF, as both files are in the index) as fix(quick-261208-jwh): embed the Report Theme item's flag icon and test every icon the Portal names. No GUI run: the orchestrator does a visual check if it wants one.
  </action>
  <verify>
    <automated>cargo test -p sucrose-portal every_icon_the_portal_names_is_embedded</automated>
    <automated>cat target/quick-261208-jwh/red.txt 2>/dev/null | grep -c 'has no embedded asset'  [HEAD=0 EXPECT==1]</automated>
    <automated>cat target/quick-261208-jwh/red.txt 2>/dev/null | grep -c 'IconName::Flag -> icons/flag.svg'  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -cx '        Flag,' apps/sucrose-portal/src/assets.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'fn every_icon_the_portal_names_is_embedded' apps/sucrose-portal/src/assets.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'pub(crate) fn rust_files' apps/sucrose-portal/src/theme.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c '^pub(crate) mod tests {' apps/sucrose-portal/src/theme.rs  [HEAD=0 EXPECT==1]</automated>
    <automated>cargo fmt --all -- --check</automated>
    <automated>cargo clippy -p sucrose-portal --all-targets -- -D warnings</automated>
    <automated>git diff --quiet "$(cat target/quick-261208-jwh/base.txt)" -- Cargo.toml Cargo.lock apps/sucrose-portal/Cargo.toml</automated>
  </verify>
  <done>red.txt shows the test failing on IconName::Flag -> icons/flag.svg alone; with Flag in PageIcons the test passes; fmt and clippy are clean; one fix commit holds assets.rs and theme.rs, no manifest or lockfile changed against base.txt.</done>
</task>

<task type="auto">
  <name>Task 2: Mark the 05-33 defect fixed in FEATURES and GPUI docs, run the Portal tests</name>
  <files>docs/FEATURES.md, docs/GPUI.md</files>
  <action>
In docs/FEATURES.md, row "Report a theme (Soferity API)" (line 115), replace its last sentence, the one that starts with the bold label Defect found in 05-33: and ends with "draws without its icon).", by: **Defect found in 05-33, fixed in quick 261208-jwh:** the menu item's icon `icons/flag.svg` was missing from the Portal's embedded assets (207 `could not find asset` ERROR lines in the Portal log, the item drew without its icon). `Flag` is now registered in the Portal's `assets.rs`, the Lucide drawing of the same pinned gpui-kit-assets 0.13.0 catalog as the other icons, and the test `every_icon_the_portal_names_is_embedded` fails when an icon the Portal's sources name has no embedded asset. Not yet seen on a running Portal. Keep the rest of the row and its status cell unchanged.

In docs/GPUI.md, the assets bullet (line 29, starting "gpui_kit::assets::Assets embeds only the default component icons"), append: The test `every_icon_the_portal_names_is_embedded` (`assets.rs`) scans the Portal's sources for `IconName::<name>` and fails when `PortalAssets` has no asset for one; the Report Theme item's `Flag` was missing until quick 261208-jwh (207 `could not find asset` ERROR lines in the 05-33 Portal log).

Do not edit .planning/STATE.md (the quick workflow's orchestrator records the task) and add nothing to docs/MEASUREMENTS.md (one more embedded SVG of under 1 KiB is no notable number). Then run the whole Portal test suite once with its output kept: cargo test -p sucrose-portal with stdout and stderr through tee into target/quick-261208-jwh/portal-tests.txt; it must pass (the theme.rs visibility change touches the module the two existing scans live in). Commit the two docs (LF) as docs(quick-261208-jwh): mark the Report Theme flag icon fixed and name the icon scan test. No push.
  </action>
  <verify>
    <automated>grep -c 'fixed in quick 261208-jwh' docs/FEATURES.md  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'flag.svg. is not in the Portal' docs/FEATURES.md  [HEAD=1 EXPECT==0]</automated>
    <automated>grep -c 'every_icon_the_portal_names_is_embedded' docs/FEATURES.md  [HEAD=0 EXPECT==1]</automated>
    <automated>grep -c 'every_icon_the_portal_names_is_embedded' docs/GPUI.md  [HEAD=0 EXPECT==1]</automated>
    <automated>cargo test -p sucrose-portal</automated>
  </verify>
  <done>The FEATURES row says the defect is fixed, how and what is not yet seen; the GPUI bullet names the test; the full Portal test suite passes (output in target/quick-261208-jwh/portal-tests.txt); a docs commit holds exactly the two docs; nothing is pushed.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| crates.io package -> Portal binary | The SVG bytes are embedded at compile time from the gpui-kit-assets 0.13.0 package already in Cargo.lock (cargo checks its checksum); no runtime input crosses a boundary in this change |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-jwh-01 | Tampering | apps/sucrose-portal/src/assets.rs (embedded flag.svg) | low | accept | The drawing comes from the pinned, checksummed gpui-kit-assets 0.13.0 that already supplies the other 107 page icons; usvg parses it as it parses those; no file is copied into the repository |
| T-jwh-02 | Denial of service | Portal log (could not find asset per frame) | low | mitigate | Flag is registered, and every_icon_the_portal_names_is_embedded fails on the next icon a page names without registering it |
| T-jwh-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package install and no new crate, feature or dev-dependency (T-04-SC); Task 1 checks that Cargo.toml, Cargo.lock and the Portal manifest are unchanged |
</threat_model>

<verification>
- cargo test -p sucrose-portal every_icon_the_portal_names_is_embedded failed before the Flag line (target/quick-261208-jwh/red.txt, one entry: IconName::Flag -> icons/flag.svg) and passes after it.
- cargo fmt --all -- --check, cargo clippy -p sucrose-portal --all-targets -- -D warnings and cargo test -p sucrose-portal pass.
- The grep gates of both tasks hold; Cargo.toml, Cargo.lock and apps/sucrose-portal/Cargo.toml are unchanged.
- Two commits on develop-rust (fix, then docs), no push; .planning/STATE.md untouched by the executor.
</verification>

<success_criteria>
- The Report Theme item's icon path icons/flag.svg loads through PortalAssets, so the 207-per-run could not find asset ERROR lines have no source left in the Portal's code.
- A unit test guards every IconName the Portal's sources name, and its RED run proved it catches this defect.
- docs/FEATURES.md and docs/GPUI.md say what changed, which test guards it and that no running Portal was checked in this task.
</success_criteria>

<output>
Create `.planning/quick/261208-jwh-register-the-missing-icons-flag-svg-asse/261208-jwh-SUMMARY.md` when done (RED and GREEN outputs, commit hashes, the gates with their results, and that the visual check of the menu icon is left to the orchestrator).
</output>

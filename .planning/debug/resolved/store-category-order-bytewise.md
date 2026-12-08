---
status: resolved
trigger: "D1 kategori sırası: Mağaza kenar çubuğu kategorileri bayt sırasıyla diziliyor; Türkçede ç ve ş, z'den sonra geliyor. C# kültüre göre sıralıyordu (OrderBy, kültür karşılaştırıcısı). (Round B checkpoint 05-33, finding D1)"
created: 2026-12-07T23:34:47.316Z
updated: 2026-12-08T00:17:21.000Z
goal: find_and_fix
---

## Current Focus

hypothesis: "CONFIRMED, FIXED in 47a7c566 and CONFIRMED BY THE MAINTAINER - the Store sidebar and the Library Name sort compare with the CLDR collation of the UI language (sucrose-core collation module, icu_collator =2.4.1, D-057) instead of the lowercase code point key"
test: "done - unit tests, revert-and-reconfirm, language-ignored mutant, workspace suite, and the maintainer's look at the Turkish release Portal (Store sidebar order correct)"
expecting: "nothing pending; session resolved"
next_action: "none - session archived to .planning/debug/resolved/store-category-order-bytewise.md with a knowledge base entry; STOR-01..03 and UI-06 are re-checked by /gsd-verify-work (not marked here)"
bug_class: Bohrbug (deterministic ordering defect)
known_pattern_candidate: none (knowledge base has no sort/collation/culture entry)
reasoning_checkpoint:
  hypothesis: "Categories are sorted by lowercase code point order, so every letter above U+007A (Ç, Ş, Ö, Ü, accented, Greek tonos, Hebrew niqqud, CJK) lands in the wrong place; the legacy app compared with the CLDR collation of the UI language"
  confirming_evidence:
    - "sidebar.rs:193 rows.sort_by_cached_key(|row| row.plain.to_lowercase())"
    - "legacy FullStorePage.xaml.cs:86 OrderBy(Menu => Menu.Content) on object keys = CurrentCulture comparison; App.xaml.cs:194 sets the culture to the UI language; App.net11.0-windows.config shows the Portal runs on modern .NET, which uses ICU (CLDR) on Windows 10 1903+ (no UseNls/InvariantGlobalization switch in src)"
    - "bun comparison: Turkish code point order ends with Zaman, Çizgi..., Çocuklar..., Şehirler... exactly as the maintainer reported; 13 of 25 languages differ from CLDR order"
    - "scratch icu_collator 2.4.1 build orders the 66 names exactly like Intl.Collator for tr cs fr pl ro uk el he ar de pt ja zh en"
  falsification_test: "if the release Portal in Turkish, after the fix, still lists Ç/Ş names after Zaman, or a unit test with tr names sorted through the new comparator does not put Çizgi Romanlar between Cadılar Bayramı and Desenler ve Dokular, the hypothesis (or the fix) is wrong"
  fix_rationale: "replace the code point key with a CLDR collator for the active UI language - the same rules the legacy .NET culture comparison used - instead of patching single letters"
  blind_spots: "legacy may have run in NLS mode on older Windows builds (pre-1903), where hyphen/apostrophe handling differs slightly; RAM cost of the collator data not measured yet (binary delta measured: +1.15 MiB in a scratch build); exact behavior of rust_i18n::locale() codes (two-letter) as ICU locales assumed (zh -> pinyin default)"
  candidate_causes:
    - "code: code point sort key in sidebar.rs items() (confirmed)"
    - "data: translations with unusual leading characters (checked: names are ordinary words; the code point key, not the data, misplaces them)"
    - "environment: no collation implementation in the dependency graph (confirmed; Cargo.lock has no collator)"
  and_gate: "no - the code point key alone produces the wrong order for any data with non-ASCII letters; the missing collator only explains why the port fell back to it"
tdd_checkpoint: null

## Session Loop

goal: find_and_fix
tdd_mode: false
tdd_phase: none
resume_count: 0
awaiting: none
question: "Which collation route (A icu_collator / B OS collation / C hand-written tables) and scope (A1 sidebar + Library Name sort / A2 sidebar only)?"
last_next_action: gather initial evidence

## Symptoms

expected: The Store page sidebar lists the categories in the alphabetical order of the UI language, as the legacy store menu did (`OrderBy(Menu => Menu.Content)` in src/ FullStorePage.xaml.cs, which compares with the current culture). In a Turkish UI a name starting with ç sorts right after c, and one starting with ş right after s.
actual: Maintainer, 05-33 step B1 (verbatim): "kategori sıralamasında ç ve ş harfleri z'den sonra geliyor." (= "in the category order the letters ç and ş come after z"). The Rust sidebar sorts the lower-cased localized names by byte/code point: `rows.sort_by_cached_key(|row| row.plain.to_lowercase())` at apps/sucrose-portal/src/store/sidebar.rs:193.
errors: None (no log line; a pure ordering defect).
reproduction: Release Portal, UI language Turkish (scratch data target/round-b, Culture TR), open the Store tab, read the category list in the sidebar. Expected to show in every language with letters outside ASCII order (Turkish ç/ğ/ı/ö/ş/ü, German umlauts, etc.).
started: Never worked: the store page is new in Phase 5 Round B (plans 05-21..05-32); first seen on 2026-12-07 in the 05-33 maintainer run (release build of HEAD 410a4d4d). See .planning/phases/05-m4-product-features/05-33-SUMMARY.md, 'Findings for /gsd-debug' item 1.

## Eliminated

- hypothesis: "a locale-aware comparison already exists in the workspace or the dependency graph and was simply not used"
  evidence: "rg for collat/icu_collator/unicase/compare in apps and crates finds nothing; Cargo.lock has no collator crate; the only other name sort (library.rs sort) uses the same to_lowercase key"
  timestamp: 2026-12-07T23:41:35.466Z

## Evidence

- timestamp: 2026-12-07T23:38:22.429Z
  checked: knowledge base (.planning/debug/knowledge-base.md) for sort/collation/culture/alphabet patterns
  found: no matching entry
  implication: no known-pattern candidate; investigate from scratch

- timestamp: 2026-12-07T23:38:22.429Z
  checked: apps/sucrose-portal/src/store/sidebar.rs items() lines 177-205
  found: "rows.sort_by_cached_key(|row| row.plain.to_lowercase())" - String Ord = UTF-8 byte order = code point order; the doc comment says it mirrors the legacy menu sort "compared without regard to letter case"
  implication: any letter above U+007A (Ç U+00C7, Ş U+015E, Ö, Ü, É, Ś, Č, Greek tonos, Hebrew niqqud...) sorts after every ASCII letter

- timestamp: 2026-12-07T23:38:22.429Z
  checked: legacy src/Portal/Sucrose.Portal/Views/Pages/Store/FullStorePage.xaml.cs:86 and App.xaml.cs:194
  found: "Categories.OrderBy(Menu => Menu.Content)" - Content is object, so OrderBy uses Comparer<object>.Default, which calls string.CompareTo(object) = culture-sensitive comparison with CurrentCulture; the Portal sets SHC.All = new CultureInfo(SMMG.Culture, true) (Skylark Culture helper) i.e. the UI language culture
  implication: legacy order is the alphabetical order of the UI language (CLDR/NLS collation), not code point order

- timestamp: 2026-12-07T23:38:22.429Z
  checked: bun scratch script /tmp/claude-1000/s/246179290645/scratchpad/order.ts over the 25 apps/sucrose-portal/locales/legacy.<lang>.yml files (66 categories each, All excluded); Rust order (lowercase code point) vs Intl.Collator(lang)
  found: "misplaced rows: tr 56, cs 56, el 62, he 64, zh 65, ja 60, ar 54, fr 49, uk 46, pl 24, ro 22, pt 8, de 2; 0 for en, da, es, hi, id, it, ko, ms, nb, nl, ru, sv. Turkish code point tail: Zaman, Çizgi Film ve Çizgi Roman, Çizgi Romanlar, Çizgi Sanatı, Çocuklar ve Çizgi Film, Şehirler ve Yerler; with the tr collator these follow Cadılar Bayramı"
  implication: root cause confirmed and the defect is not Turkish-only - 13 of 25 UI languages show a wrong order

- timestamp: 2026-12-07T23:38:22.429Z
  checked: sibling sort sites - crates/sucrose-core/src/library.rs sort() and legacy src/Shared/Sucrose.Shared.Space/Helper/Sort.cs:28-51
  found: Rust library Name sort compares display_title(..).to_lowercase() by code point; legacy sorts Dictionary<string, object> by OrderBy(Theme => Theme.Value) -> Comparer<object>.Default -> culture comparison of TitleConvert(Info)
  implication: the Library Name sort has the same defect class (not reported yet); same comparator should serve both

- timestamp: 2026-12-07T23:38:22.429Z
  checked: Cargo.lock / cargo tree / cargo info for a collation implementation
  found: no collator in the lock. ICU4X 2.4.0 crates already present (icu_normalizer, icu_properties, icu_collections, icu_locale_core, icu_locale_fallback, icu_provider, zerovec; via url->idna and gpui-pre->icu_segmenter). icu_collator 2.4.1 (Unicode-3.0, rust-version 1.88) would add icu_collator + icu_collator_data only. windows 0.62 and core-foundation 0.10 / objc2-core-foundation are in the lock (OS collation route)
  implication: every real fix needs either a new crate (icu_collator) or new per-OS FFI in sucrose-platform (CompareStringEx / CFStringCompareWithOptionsAndLocale; Linux has no dependable locale collation) - a decision under rule 6

- timestamp: 2026-12-07T23:41:35.466Z
  checked: legacy target framework and globalization mode
  found: src/Portal/Sucrose.Portal/App.net11.0-windows.config (modern .NET, AppHostDotnetRoot runtime); no UseNls / InvariantGlobalization switch in any csproj/props/json under src
  implication: on Windows 10 1903+ the legacy culture comparison ran on ICU, i.e. CLDR collation - the same rules ICU4X ships

- timestamp: 2026-12-07T23:41:35.466Z
  checked: scratch cargo project target/scratch-collator (own [workspace], release, lto thin, strip; Windows toolchain 1.100.1) - base.exe (icu_locale_core only), nfd.exe (+ icu_normalizer NFD), coll.exe (+ icu_collator 2.4.1 compiled_data, Collator::try_new(locale.into(), Default::default()), sort_by compare)
  found: "sizes base 199,168 B, nfd 261,120 B, coll 1,466,368 B -> collator code+data adds 1,205,248 B (1.15 MiB); release sucrose-portal.exe today is 42,267,648 B (+2.9%). Build adds only icu_collator 2.4.1 and icu_collator_data 2.4.0; the rest of the ICU4X 2.4 family is already in Cargo.lock; license Unicode-3.0 already allowed in deny.toml"
  implication: option A is cheap in crates and license terms, moderate in binary size

- timestamp: 2026-12-07T23:41:35.466Z
  checked: coll.exe order of the 66 category names vs bun Intl.Collator for tr cs fr pl ro uk el he ar de pt ja zh en (/tmp/claude-1000/s/246179290645/scratchpad/in-<lang>.txt, js-<lang>.txt)
  found: 0 differing rows in all 14 languages; Turkish order now goes ... Büyülü Ormanlar, Cadılar Bayramı, Çizgi Film ve Çizgi Roman, Çizgi Romanlar, Çizgi Sanatı, Çocuklar ve Çizgi Film, Desenler ve Dokular ... Süper Kahramanlar, Şehirler ve Yerler, Tapınak ...
  implication: icu_collator with the two-letter UI language code reproduces the CLDR order the legacy app showed

- timestamp: 2026-12-07T23:41:35.466Z
  checked: OS route inputs - crates/sucrose-platform/Cargo.toml
  found: windows 0.62 with Win32_Globalization already enabled (CompareStringEx available, no new crate on Windows); no core-foundation dependency in sucrose-platform (macOS would need one from the lock); Linux has no dependable locale collation (glibc locales often not installed)
  implication: option B avoids the binary growth but needs new unsafe FFI and leaves Linux on code point order (capability false) with per-OS differences

- timestamp: 2026-12-07T23:47:29.431Z
  checked: maintainer decision (checkpoint response)
  found: "Q1 option A (icu_collator 2.4.1 pinned in [workspace.dependencies], new decision D-057); Q2 scope A1 (one sucrose-core helper keyed by the UI language for the Store sidebar and the Library Name sort). D-057 is free (highest id in docs/DECISIONS.md is D-056)"
  implication: proceed to fix_and_verify with icu_collator

- timestamp: 2026-12-08T00:10:42.247Z
  checked: implementation (commit 47a7c566)
  found: "crates/sucrose-core/src/collation.rs: Collation::new(code) parses the trimmed code as an icu_locale_core LanguageIdentifier (und on error), builds icu_collator::Collator::try_new(prefs, default options) and falls back to the root collator, else to a lowercase code point compare (never panics); compare(a, b) at default tertiary strength. sidebar.rs items(): Collation::new(&applied_locale()) once, rows.sort_by(compare) (stable: equal names keep index order). library.rs sort(themes, mode, kind, language): Collation built once per sort, folder-name tie-break unchanged; the three Portal callers pass applied_locale() (captured on the GPUI thread before the background scan)"
  implication: one helper keyed by the UI language serves both sort sites (scope A1)

- timestamp: 2026-12-08T00:10:42.247Z
  checked: gates - cargo fmt --all (clean), cargo clippy --workspace --all-targets -- -D warnings (clean), cargo test --workspace --no-fail-fast (target/store-category-order-bytewise-test.log)
  found: "3374 passed, 0 failed, no FAILED/panicked line; new tests ok: collation::tests (6: Turkish Ç/Ş, Turkish ı/İ, Czech ch/Č/Ž, French É/Œ, case tie-break, root fallback for empty/unknown/malformed codes), store_sidebar_sorts_by_the_alphabet_of_the_ui_language, sorting_by_name_follows_the_alphabet_of_the_ui_language"
  implication: target test green and adjacent suites green

- timestamp: 2026-12-08T00:10:42.247Z
  checked: revert-and-reconfirm and a manual mutant at both fix sites (cargo-mutants/Stryker not available for this Rust workspace)
  found: "with the old code point keys restored, store_sidebar_sorts_by_the_alphabet_of_the_ui_language and sorting_by_name_follows_the_alphabet_of_the_ui_language FAIL; with the collation kept but the language ignored (Collation::new(\"\") = root order) both FAIL too; with the fix re-applied both pass; files restored byte-identical (git diff unchanged)"
  implication: the tests pin the root cause (language-specific collation), not only the symptom

- timestamp: 2026-12-08T00:10:42.247Z
  checked: cargo deny check (cargo-deny 0.22.3 linux-musl release, sha256 verified, in the rust Docker image with the sucrose-linux-registry/rustup volumes, repo mounted read-only)
  found: "advisories FAILED only for RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (serde_json 1.0.154) plus the yanked pin-project-lite warning, all pre-existing; bans ok, licenses ok, sources ok; two pre-existing license-not-encountered warnings (GPL-3.0-or-later, Unicode-DFS-2016). Cargo.lock gained icu_collator 2.4.1, icu_collator_data 2.4.0 (Unicode-3.0), utf16_iter 1.1.0, write16 1.0.0 (Apache-2.0 OR MIT)"
  implication: no new dependency finding

- timestamp: 2026-12-08T00:10:42.247Z
  checked: release build (cargo build --release -p sucrose -p sucrose-portal) file sizes
  found: "sucrose-portal.exe 43,535,872 B (was 42,267,648 B: +1,268,224 B, +3.0 %); sucrose.exe 15,606,784 B (the service does not call the collation). RAM not sampled: the Portal has --no-focus but no start option that opens the Store page without input; the collation data are read-only image pages (working set cost at most the touched part of ~1.2 MiB, private bytes unchanged by them). A Store page sample is requested during the maintainer glance"
  implication: recorded in docs/MEASUREMENTS.md (2026-12-08 row); RAM figure to be added after the glance

- timestamp: 2026-12-08T00:10:42.247Z
  checked: target/round-b/Setting/Sucrose.json before preparing the glance
  found: "General.TelemetryData is TRUE in target/round-b (not false as the Round B notes say) and the selected theme is a CEF Web theme (uEWApsJjZw7YFByMuQcxwrvUY). Prepared target/collation-check/Setting/Sucrose.json = round-b settings with TelemetryData=false, Library.Selected and the DISPLAY1 assignment = gif-anim (light GIF fixture), Portal.LibrarySortMode=Name / Ascending; Library.Location still points at target/round-b/Library (read only use)"
  implication: the glance runs with telemetry off (no store posts) and no CEF cold start

- timestamp: 2026-12-08T00:17:21.000Z
  checked: maintainer look at the sidebar (CHECKPOINT human-verify), run by the orchestrator - release build (target/release, sucrose-portal.exe 43,535,872 B) on SUCROSE_DATA_DIR=target/collation-check (Culture TR, General.TelemetryData=false, gif-anim wallpaper, Library sort Name ascending), SUCROSE_LOG=info,sucrose_portal::store=debug, focused Portal started 00:12:27Z with no Sucrose process before
  found: "maintainer answer (verbatim option): \"Sıra doğru\" (= \"The order is correct\"): the Ç and Ş categories now follow C and S, not z. Portal log: language applied code=tr direction=Ltr source=os; library loaded themes=9 corrupt=2 ignored=1; store index loaded categories=65 wallpapers=3230 (twice); no ERROR and no panicked line in the Portal or Service log; Service log has 0 post sent lines (telemetry off). Stop: taskkill.exe /PID 21832 (Portal), /PID 18248 /T (service tree) sent close signals; the two sucrose.exe (18248 service, 21380 renderer) stayed and were closed with taskkill /F; no Sucrose process left"
  implication: "the original symptom (Ç/Ş after z in the Turkish Store sidebar) no longer occurs in the real app; human_verify pass"

- timestamp: 2026-12-08T00:17:21.000Z
  checked: "Portal RAM on the Store page in Turkish during the look: cargo xtask measure --side portal --seconds 60 --out target/measure/collation-store-tr.json (started 00:14:14.319Z, 120 samples at 500 ms, complete, Store page open)"
  found: "after the 20 s warm-up (80 samples): working set median 167.5 MB, peak 168.5 MB; private median 142.4 MB, peak 143.5 MB; one run. Comparable to the Round B M1 store series (2026-12-07, HEAD 410a4d4d: first page 220.6 MB, final 166.2 MB working set; private first page 186.6, final 131.3), not to the M3 library row (117 MB working set). A steady Store page sample, not a browsing series"
  implication: "one run, in the range of the Round B store series (167.5 MB working set against its final 166.2 MB); not a same-build before/after comparison, so it does not isolate the collator's own share; added to the 2026-12-08 row of docs/MEASUREMENTS.md"

## Resolution

root_cause: "apps/sucrose-portal/src/store/sidebar.rs items() sorts the localized category names by lowercase code point order (rows.sort_by_cached_key(|row| row.plain.to_lowercase())) instead of the UI language's collation that the legacy OrderBy(Menu => Menu.Content) used through CurrentCulture; letters outside ASCII (Turkish Ç/Ş, Czech Č, French É/Œ, Polish Ś, Romanian Ș, Greek tonos, Hebrew niqqud, CJK) sort after z. 13 of 25 UI languages are affected. The workspace has no collator, so the port fell back to the code point key. Same defect in crates/sucrose-core/src/library.rs sort() (Library Name sort)."
fix: "New sucrose-core module collation (Collation::new(language code) -> CLDR collator of icu_collator =2.4.1 compiled data, root fallback, built once per sort; compare(a, b)). apps/sucrose-portal/src/store/sidebar.rs items() sorts rows with Collation::new(&applied_locale()) (stable sort_by); crates/sucrose-core/src/library.rs sort() takes the language and compares Name titles with the collation (folder tie-break unchanged); Portal callers pass applied_locale(). Docs: D-057, FEATURES rows (Library sorting, Store categories), MEASUREMENTS size row, ARCHITECTURE sucrose-core list. Commit 47a7c566."
verification:
  target_test: { result: pass }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker/cargo-mutants; manual mutants instead", mutant_killed: "code point key restored -> both driving tests fail; language ignored (root collation) -> both driving tests fail" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a (the fix replaces the comparison, removes no behavior) }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast: 3374 passed, 0 failed"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  gates: "cargo fmt --all clean; cargo clippy --workspace --all-targets -D warnings clean; cargo deny check: only pre-existing findings"
  guardrail_verdict: accepted
  human_verify: pass (maintainer, 2026-12-08, "Sıra doğru" = "The order is correct": in the Turkish release Portal the Ç and Ş categories follow C and S, not z)
  ram_sample: "Store page in Turkish, one run, 60 s at 500 ms, after a 20 s warm-up: working set median 167.5 MB / peak 168.5 MB, private median 142.4 MB / peak 143.5 MB (target/measure/collation-store-tr.json; docs/MEASUREMENTS.md 2026-12-08 row)"
oracle_type: "derived (CLDR/ICU collation order, cross-checked against Intl.Collator for 14 languages; the Turkish expected order equals the legacy culture order the maintainer described: ç after c, ş after s)"
files_changed: [Cargo.toml, Cargo.lock, crates/sucrose-core/Cargo.toml, crates/sucrose-core/src/lib.rs, crates/sucrose-core/src/collation.rs, crates/sucrose-core/src/library.rs, crates/sucrose-core/tests/library.rs, apps/sucrose-portal/src/store/sidebar.rs, apps/sucrose-portal/src/library/mod.rs, docs/DECISIONS.md, docs/FEATURES.md, docs/MEASUREMENTS.md, docs/ARCHITECTURE.md]

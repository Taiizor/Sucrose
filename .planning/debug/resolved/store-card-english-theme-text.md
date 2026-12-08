---
status: resolved
trigger: "D2 İngilizce tema metni: Mağaza kartı temanın Localization verisini okumuyor; Türkçe arayüzde başlık ve açıklama İngilizce kalıyor. C# kartı LocalizationConverter ile çeviriyordu. (Round B checkpoint 05-33, finding D2)"
created: 2026-12-07T23:34:47.316Z
updated: 2026-12-08T00:50:13.692Z
goal: find_and_fix
---

## Current Focus

hypothesis: CONFIRMED - sucrose-core library::display_title/display_description select the theme's Localization entry for the hard-coded `CURRENT_LANGUAGE = "EN"`, so no card (store or library) ever sees the Portal's UI language
test: RED step - give the helpers a language parameter while the body still uses the constant, write core tests (title, description, Name sort in tr) and a store view test (card text in tr, then a live switch), run them and see them fail; GREEN step - use the parameter
expecting: RED: the tr assertions fail with the English/base text; GREEN: they pass and the rest of sucrose-core and sucrose-portal stays green
next_action: none - the maintainer confirmed the fix ("Türkçe görünüyor"); session archived to .planning/debug/resolved/
bug_class: Bohrbug (deterministic: a constant)
reasoning_checkpoint:
  hypothesis: "Store cards (and library cards) show the base/English title and description in a Turkish Portal because display_title/display_description in crates/sucrose-core/src/library.rs match Localization keys against the constant CURRENT_LANGUAGE = \"EN\" (a Phase 3 placeholder, 'the language setting arrives with UI-06') and no caller passes the UI language"
  confirming_evidence:
    - "library.rs:326-361: both helpers use .find(|(language, _)| language.eq_ignore_ascii_case(CURRENT_LANGUAGE)) with CURRENT_LANGUAGE = \"EN\""
    - "store/mod.rs:211-212 read_details and library/mod.rs:332, 416, 948 call the helpers with no language argument; sort (library.rs:431) too"
    - "49 of 630 cached store SucroseInfo.json files in the scratch caches (target/round-b, target/collation-check) have a TR entry with Turkish texts (Zen Garden -> Zen Bahcesi, Spirit Tree -> Ruh Agaci, Alpine Dawn -> Alp Safagi), so the data is there"
    - "legacy StoreCard and LibraryCard both call LocalizationConverter.Convert(Info), which matches Localization keys against SMMG.Culture ignoring case"
  falsification_test: "After the helpers use the UI language, a store view test with a tr locale and a card whose file has a TR entry still showing the base title would refute it; so would the release Portal in Turkish still showing 'Zen Garden' instead of 'Zen Bahcesi'"
  fix_rationale: "The helpers take the UI language (the Portal passes applied_locale(), the code the rest of the Portal and the collation use); the store keeps the texts of every UI language of a card and chooses at draw time, so the card text follows the language like every other text and a live language switch shows at once"
  blind_spots: "No release-build look yet; an OS language outside the 25 makes the Portal English and the card then reads an EN entry where legacy (SMMG.Culture = OS two-letter name) would read the base text - only one cached store theme has an EN entry; a Localization entry with an empty title falls back to the base title per field (Phase 3 behaviour; legacy showed the empty text)"
  candidate_causes:
    - "code: constant CURRENT_LANGUAGE = EN in sucrose-core (confirmed)"
    - "data: store themes carry no TR texts (refuted: 49/630 cached infos have TR entries; the 05-33 probe hit one with Localization null)"
    - "config: the scratch Culture is not TR (refuted: 05-33 B1 Portal UI and sidebar were Turkish, Culture TR in target/round-b and target/collation-check)"
  and_gate: "no - the constant alone forces EN for every card whatever the data or the setting; the data only decides which cards could show another language"
tdd_checkpoint:
  test_file: "crates/sucrose-core/tests/library.rs; apps/sucrose-portal/src/store/mod.rs"
  test_name: "the_title_is_the_one_of_the_ui_language_then_the_base_one_then_the_folder, the_description_is_the_one_of_the_ui_language_then_the_base_one_then_nothing, sorting_by_name_compares_the_titles_of_the_ui_language, store::tests::store_details_keep_the_texts_of_the_ui_languages_and_show_the_one_asked_for, store::tests::store_card_shows_the_theme_texts_of_the_ui_language_and_follows_a_switch"
  status: "green"
  failure_output: "core: left \"Base\" right \"Yerel\" (title tr); sort tr left [a, c, b] right [b, c, a]. portal: left Some((\"Zen Garden\", Some(\"Raked sand and mossy stones.\"))) right Some((\"Zen Bahçesi\", ...)) after apply_language(TR)"

## Session Loop

goal: find_and_fix
tdd_mode: false
tdd_phase: none
resume_count: 0
awaiting: none
question: none
last_next_action: gather initial evidence

## Symptoms

expected: A store card shows the theme's title and description in the UI language when the theme's localization data carries that language, as the legacy store card did (StoreCard.xaml.cs converts them with `LocalizationConverter` for the UI culture); the Rust library card already reads the theme's `Localization` data, so the store card should behave the same, falling back to the default texts when the language is missing.
actual: Maintainer, 05-33 step B1 (verbatim): "türkçe metinler hiç görünmüyor, yani arayüz türkçe olmasına rağmen mağazadaki hiç bir tema türkçe görünmüyor hepsi ingilizce." (= "Turkish texts do not show at all; although the UI is Turkish, no theme in the store shows in Turkish, they are all English.") The 05-33 executor's reading: the Rust store card reads only the English title and description; the library card reads `Localization`, the store card does not. Whether any store theme actually carries Turkish texts was NOT checked.
errors: None.
reproduction: Release Portal, UI language Turkish (scratch data target/round-b, Culture TR), Store tab, any category: card titles and descriptions are English. Legacy reference: the C# app with Turkish UI on the same store (read-only comparison through src/ code; do not change the real C# data).
started: Never worked: store page new in Phase 5 Round B (05-21..05-32); first seen 2026-12-07 in the 05-33 maintainer run (release build of HEAD 410a4d4d). See 05-33-SUMMARY.md 'Findings for /gsd-debug' item 2.

## Eliminated

- hypothesis: the store themes carry no Turkish texts (a data gap, not a code defect)
  evidence: 49 of 630 SucroseInfo.json files in the scratch store caches have a TR Localization entry with Turkish title and description (Kintsugi, Mycelium Veins, Spirit Tree, Static Wallpaper, Zen Garden, Alpine Dawn, ...); keys seen: the 24 non-English codes and EN once
  timestamp: 2026-12-08T00:27:51.902Z

- hypothesis: the store card does not read Localization at all while the library card does (the 05-33 reading)
  evidence: both call sucrose_core::library::display_title/display_description (store/mod.rs:211-212, library/mod.rs:948-949); both read Localization, both only for EN
  timestamp: 2026-12-08T00:27:51.902Z

## Evidence

- timestamp: 2026-12-08T00:21:01.177Z
  checked: legacy StoreCard.xaml.cs StoreCard_Loaded and Sucrose.Shared.Theme/Converter/LocalizationConverter.cs
  found: the card sets (ThemeTitle, ThemeDescription) = LocalizationConverter.Convert(Info); Convert picks the Localization entry whose key equals SMMG.Culture (StringComparer.OrdinalIgnoreCase) and returns its Title and Description, else Info.Title/Info.Description
  implication: legacy store card follows the UI culture setting

- timestamp: 2026-12-08T00:21:01.177Z
  checked: Rust store card text (apps/sucrose-portal/src/store/mod.rs:211-212) and sucrose-core/src/library.rs:326-361
  found: the store card DOES call library::display_title/display_description (same as the library card at library/mod.rs:332, 948); both helpers match Localization against `const CURRENT_LANGUAGE: &str = "EN"` with the comment "Language of the Portal in Phase 3; the language setting arrives with UI-06"
  implication: the 05-33 reading ("store card does not read Localization, the library card does") is wrong; both read it, but always for EN. The defect is a never-replaced placeholder in sucrose-core, and it affects the library card too

- timestamp: 2026-12-08T00:27:51.902Z
  checked: the scratch store caches target/round-b/Cache/Store and target/collation-check/Cache/Store (read-only), every SucroseInfo.json
  found: 630 files, 51 with a non-empty Localization, 49 with a TR entry (e.g. Zen Garden -> "Zen Bahçesi", Spirit Tree -> "Ruh Ağacı", Alpine Dawn -> "Alp Şafağı", Mycelium Veins -> "Misel Damarları"); keys AR, CS, DA, DE, EL, ES, FR, HE, HI, ID, IT, JA, KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH, and EN once
  implication: a Turkish Portal should show Turkish texts on those cards; the English seen in 05-33 is the code, not the data

- timestamp: 2026-12-08T00:27:51.902Z
  checked: legacy SMMG.Culture (Sucrose.Manager/Manage/General.cs:11), LibraryCard.xaml.cs:85, Sort.cs:30/84
  found: Culture = the General.Culture setting, else CurrentUITwoLetterISOLanguageName; LibraryCard and the name sort (TitleConvert) use the same LocalizationConverter
  implication: legacy shows and sorts both store and library titles in the UI language; the Rust fix belongs in the shared sucrose-core helpers, and sort should compare the localized titles

- timestamp: 2026-12-08T00:27:51.902Z
  checked: Portal language plumbing (apps/sucrose-portal/src/i18n.rs, app.rs:546-580, store/mod.rs:1389)
  found: i18n::applied_locale() is the lowercase code of the language the Portal shows (the collation fix uses it); texts drawn per frame follow a live switch; the store keeps a card's Details (title/description computed at read time on the background executor) until the page is rebuilt
  implication: passing the language into read_details alone would leave Ready store cards in the old language after a live switch; the card must keep the texts per language and choose at draw time

- timestamp: 2026-12-08T00:30:52.373Z
  checked: RED step - helpers given a language parameter but still matching the constant EN; new core tests and store tests run (cargo test -p sucrose-core --test library; cargo test -p sucrose-portal -- store::tests::store_details store::tests::store_card_shows_the_theme_texts)
  found: core 3 failed (title tr "Base" != "Yerel"; description; Name sort tr [a,c,b] != [b,c,a]); portal 2 failed (read_details title("tr") "Zen Garden" != "Zen Bahçesi"; the drawn card after apply_language(TR) still "Zen Garden"/"Raked sand and mossy stones."); the EN assertions and the old tests passed
  implication: the unit-level reproduction of the 05-33 symptom; the constant is the cause

- timestamp: 2026-12-08T00:32:44.651Z
  checked: GREEN step - localized() matches the language parameter; cargo test -p sucrose-core (all suites) and the four store details/card tests; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings
  found: sucrose-core all green (66 + 9 + 26 + 16 + 30); the 4 store tests green; clippy first failed on serde_json (a dev-dependency of the Portal) and clippy::large_enum_variant (SucroseInfo inside CardState::Ready), fixed with Default::default() and Box<SucroseInfo>; clippy then clean
  implication: the fix compiles in every target; next the workspace suite and the revert check

- timestamp: 2026-12-08T00:41:45.981Z
  checked: full workspace suite (cargo test --workspace --no-fail-fast > target/store-card-english-theme-text-test.log), parsed "(\d+) passed; (\d+) failed" and FAILED/panicked lines
  found: exit 0, 3377 passed, 0 failed, no FAILED or panicked line
  implication: no neighbour broke (adjacent tests signal pass)

- timestamp: 2026-12-08T00:41:45.981Z
  checked: revert-and-reconfirm and mutants. (1) localized() matching "EN" again: cargo test -p sucrose-core --test library and the 4 store details/card tests. (2) store card_data with a fixed language "en" instead of applied_locale(). Then both restored and rerun
  found: (1) core 3 failed (title, description, Name sort in tr), portal 2 failed (details title tr, drawn card after the switch); (2) the live-switch test failed at the Turkish assertion; restored: core 26 passed, store 4 passed
  implication: the bug returns on revert and goes on reapply; the draw-time choice in the store is held by the live-switch test

- timestamp: 2026-12-08T00:41:45.981Z
  checked: release build cargo build --release -p sucrose -p sucrose-portal (no Sucrose process before, tasklist.exe)
  found: built in 2m 00s; sucrose-portal.exe 43,525,120 B (43,535,872 B at 47a7c566: -10,752 B), sucrose.exe 15,606,784 B (unchanged); RAM not sampled (no start option opens the Store page without input)
  implication: size change not notable (no MEASUREMENTS row); ready for the maintainer glance; target/round-b/Library has no theme with a TR entry, so only the store shows the change in this data

- timestamp: 2026-12-08T00:42:28.894Z
  checked: commit of the fix after the gates (fmt, clippy, workspace suite)
  found: commit 4547b7eb "fix(store): show theme titles and descriptions in the Portal's language" (5 files, +305 -76); working tree clean
  implication: ready for the maintainer glance; the Store categories row of FEATURES says the look is pending

- timestamp: 2026-12-08T00:50:13.692Z
  checked: maintainer look at the Turkish Store page (CHECKPOINT human-verify), run by the orchestrator - release build of 4547b7eb on SUCROSE_DATA_DIR=target/collation-check (Culture TR, General.TelemetryData=false); the old Log folder moved to target/collation-check/Log.prev-collation first; no Sucrose process before the start; focused Portal started about 00:44:15Z (it started the service itself)
  found: "maintainer answer (verbatim option): \"Türkçe görünüyor\" (= \"It shows in Turkish\"): cards with a TR Localization entry, e.g. Batarya İzleyici and Zen Bahçesi, show the Turkish title and description. Portal log: language applied code=tr direction=Ltr source=os (00:44:19Z); store index loaded categories=65 wallpapers=3230; 4 page shown lines (store pages); 0 ERROR or panicked lines in the Portal and Service logs; Service log 0 post sent lines. Unplanned: at 00:45:54Z the maintainer clicked a store card: Portal store install asked for, Service store install started key=icExNxzzIKGhRoy23ZBJR9eKg, download post skipped telemetry=off (no real Download post), store install done folder=icExNxzzIKGhRoy23ZBJR9eKg, theme used kind=Some(Web) transition=Restart renderers=1; the theme went into the scratch library target/round-b/Library only, and the orchestrator restored Library.Selected in target/collation-check/Setting/Sucrose.json to gif-anim (scratch only). Stop: taskkill /IM sucrose-portal.exe (close signal), then taskkill /F /IM sucrose.exe ended the service and the five renderer/CEF processes of the Web theme; no Sucrose process left"
  implication: the fix holds in the real Portal (the falsification test is not met: a card with a TR entry reads Turkish, e.g. Zen Bahçesi); the unplanned install is legacy behaviour (a click on an idle card installs), not a defect of this session; session resolved


## Resolution

root_cause: crates/sucrose-core/src/library.rs display_title/display_description matched a theme's Localization keys against the constant CURRENT_LANGUAGE = "EN" (a Phase 3 placeholder, "the language setting arrives with UI-06", never replaced when UI-06 brought the live UI language in Round A). Every caller (the store card's read_details, the library card, Display Preferences, the editor heading, the Name sort) therefore showed or sorted the English entry or the base texts whatever the Portal's language, while the legacy cards and sort use LocalizationConverter with the UI culture.
fix: (commit 4547b7eb) the helpers take the UI language (a code or locale, matched ignoring ASCII case) and the constant is gone; library::sort passes its language to display_title (legacy Sort keyed by TitleConvert). The Portal passes i18n::applied_locale(): library card_data per frame, theme_brief, title_of; the store keeps per card a Box<SucroseInfo> reduced to the texts (title, description and the Localization entries of the 25 UI languages, each cut to TITLE_CHARS/DESCRIPTION_CHARS, the other fields emptied) and chooses the language when the card is drawn (card_data, report_handler, install_card, on_install), so a live language switch shows at once. FEATURES rows Store categories (D2 note), Library sorting and Library card updated.
verification:
  target_test: { result: pass, tests: "core the_title_is_the_one_of_the_ui_language_then_the_base_one_then_the_folder, the_description_is_the_one_of_the_ui_language_then_the_base_one_then_nothing, sorting_by_name_compares_the_titles_of_the_ui_language; portal store::tests::store_details_keep_the_texts_of_the_ui_languages_and_show_the_one_asked_for, store::tests::store_card_shows_the_theme_texts_of_the_ui_language_and_follows_a_switch" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; two hand-seeded mutants instead", mutant_killed: "localized() matching EN (5 driving tests fail); store card_data with a fixed en (live-switch test fails)" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: true, note: "the only removal is the CURRENT_LANGUAGE constant, the root cause; the fix adds a parameter and the per-language texts" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast: 3377 passed, 0 failed", "cargo clippy --workspace --all-targets -- -D warnings: clean", "cargo fmt --all"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  guardrail_verdict: accepted
  human_verify: pass (maintainer, 2026-12-08, release build of 4547b7eb, Turkish Portal on scratch data target/collation-check: "Türkçe görünüyor" = "It shows in Turkish"; cards with a TR Localization entry such as Batarya İzleyici and Zen Bahçesi show the Turkish title and description)
oracle_type: specified (legacy LocalizationConverter.Convert: the entry whose key equals the UI culture ignoring case, else the base texts; legacy Sort keys by TitleConvert)
files_changed: [crates/sucrose-core/src/library.rs, crates/sucrose-core/tests/library.rs, apps/sucrose-portal/src/store/mod.rs, apps/sucrose-portal/src/library/mod.rs, docs/FEATURES.md]

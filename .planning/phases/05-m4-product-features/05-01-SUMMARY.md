---
phase: 05-m4-product-features
plan: 01
subsystem: i18n
tags: [rust-i18n, xtask, localize, os-language, gpui-kit, rtl]

requires:
  - phase: 03-portal
    provides: the Portal locale files (legacy.en.yml, sucrose.en.yml), i18n helpers and REQUIRED_KEYS
provides:
  - "sucrose_core::language: the 25 languages, own names, direction, OS-locale mapping, effective(stored, os)"
  - "Platform::os_ui_language (Windows: GetUserPreferredUILanguages)"
  - "cargo xtask localize for all 25 legacy languages (legacy.<xx>.yml), --check, review list tooling and the language-file checks"
  - "Portal i18n::start_language and apply_language, run before the first window; the log line language applied"
  - "synth-library --set <Section>.<Key>=<JSON>"
affects: [05-02, 05-06, 05-14, 05-15, 05-16, 05-17, 05-18]

actuals:
  tokens: 251900
  tasks: 2
  commits: 2

tech-stack:
  added: []
  patterns:
    - "Target table in xtask localize (roots, out_dir, prefixes, exact, replaced, rust_only, review): a second target is one more table entry"
    - "Language::effective picks stored code, OS language or English; an unknown code is treated as unset"
    - "Review list outside locales/ (rust-i18n embeds every yml below it): per-language SHA-256 of machine-translated text plus same-as-english allowances"

key-files:
  created:
    - crates/sucrose-core/src/language.rs
    - crates/sucrose-platform/src/os_windows/language.rs
    - apps/sucrose-portal/locales/legacy.<xx>.yml (24 new files, en regenerated unchanged)
  modified:
    - crates/sucrose-core/src/lib.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/Cargo.toml
    - xtask/src/localize.rs
    - xtask/src/main.rs
    - xtask/src/synth_library.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/src/main.rs

key-decisions:
  - "apply_language takes (language, source, cx): the log line needs the source, which the plan's (language, cx) signature could not carry"
  - "A review entry whose text differs from its recorded hash is reported as 'reviewed' (a person changed it) and does not fail --check; only a listed key that no longer exists fails it"
  - "A translated text that is empty is dropped by the converter, so the key falls back to English (none existed in the 25 files: every file has 529 keys)"
  - "--set values are validated by round-trip through the settings model, because Settings::from_slice reads an invalid value as the default and would hide it"

requirements-completed: []

plan_head_before: e4da7c185a40e9d14b749871c933ec8188f13de5
plan_head_after: 74681f1837312a8e1a6636d5c75655e7cac4f13d

coverage:
  - id: D1
    description: "Language model: 25 languages in legacy order, own names equal to the legacy Locale.<XX> names, RTL for AR and HE, case-insensitive codes, OS mapping (no/nn to nb, iw to he, every zh-* to zh), effective() with an unknown stored code falling to OS then English"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "crates/sucrose-core/src/language.rs#tests (12 tests, cargo test -p sucrose-core language)"
        status: pass
    human_judgment: false
  - id: D2
    description: "cargo xtask localize converts all 25 legacy languages into lowercase legacy.<xx>.yml, never touches sucrose.*.yml, --check fails on a stale file"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#the_committed_legacy_files_are_the_generated_ones"
        status: pass
      - kind: other
        ref: "cargo xtask localize --check (25 files current, 529 keys each)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Every generated language file is a subset of English with no empty value and the same {n} and %{name} placeholders; a missing key resolves to English"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#every_generated_language_is_a_sound_subset_of_english"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/i18n.rs#every_language_resolves_the_required_keys"
        status: pass
    human_judgment: false
  - id: D4
    description: "English-left check, review list (--review-mark, --review-clear, --review-check), Rust-only completeness check and the locales-folder test"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#english_text_in_a_translation_fails_unless_allowed"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/i18n.rs#locales_folder_holds_only_locale_files"
        status: pass
    human_judgment: false
  - id: D5
    description: "The Portal starts in the OS UI language (English when it is none of the 25) before its first window opens, logged as language applied with source=os or source=default"
    requirement: UI-06
    verification:
      - kind: other
        ref: "scratch run target/lang-a (debug) and target/lang-m (release): Portal log line language applied code=\"tr\" direction=Ltr source=os"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/i18n.rs#start_language_takes_the_stored_code_then_the_os_then_english"
        status: pass
    human_judgment: true
    rationale: "The OS language of this machine is Turkish, so only the source=os path ran for real; source=default and the first frame being drawn in the right language were not observed (no capture was taken)"
  - id: D6
    description: "synth-library --set writes any Section.Key=JSON into the prepared Sucrose.json after every other option"
    verification:
      - kind: unit
        ref: "xtask/src/synth_library.rs#synth_set_changes_the_written_settings_and_a_value_the_model_drops_is_refused"
        status: pass
      - kind: other
        ref: "synth-library --set 'Portal.LibraryPreview=true' then grep '\"LibraryPreview\": true' target/lang-a/Setting/Sucrose.json"
        status: pass
    human_judgment: false

duration: 23 min
completed: 2026-12-03
status: complete
---

# Phase 5 Plan 01: Language model and 25 legacy locale sets Summary

**One language model (sucrose_core::language), all 25 legacy languages converted to legacy.<xx>.yml by cargo xtask localize with placeholder, English-left and review-list checks, and a Portal that starts in the OS UI language before its first window.**

## Performance

- **Duration:** 23 min
- **Started:** 2026-12-03T14:03:30Z
- **Completed:** 2026-12-03T14:26:30Z
- **Tasks:** 2
- **Files modified:** 11 hand-written files plus 24 new generated locale files (35 files in the two commits)

## Accomplishments

- `sucrose_core::language`: `Language`, `Direction`, `Source`, `ALL` (legacy order), `ENGLISH`, `from_code`, `from_os_locale`, `effective`, `code`, `locale`, `name`, `direction`; tests include the D-41 vectors (zh-TW, zh-HK, zh-Hant-TW all map to ZH) and a read-only check of the own names against the legacy `Locale.xaml`.
- `Platform::os_ui_language` (default `None` for macOS and Linux; Windows reads `GetUserPreferredUILanguages(MUI_LANGUAGE_NAME)` in `os_windows/language.rs`, two `// SAFETY:` comments). The Cargo feature `Win32_Globalization` was missing and was added to `crates/sucrose-platform/Cargo.toml`.
- `cargo xtask localize` now defaults to `--lang all`, writes lowercase `legacy.<xx>.yml` (529 keys in each of the 25 files; `legacy.en.yml` came out byte-identical), uses a `Target` table, and `--check` prints `stale: run cargo xtask localize` per stale file. The old "only --lang EN" refusal is gone.
- Checks run by `--check` and by unit tests over the committed files: legacy files against English (keys, empty text, placeholders), Rust-only files (key set, placeholders, English left in with the three allowances UNTRANSLATED_NAMES / legacy file keeps the text / `same-as-english` in the review list), and the review list (`--review-check`, `--review-mark <xx>`, `--review-clear <xx>`).
- Portal: `i18n::start_language` (pure) and `i18n::apply_language(language, source, cx)` run right after `gpui_kit::init(cx)`; the layout direction global is set from the language.
- `synth-library --set <Section>.<Key>=<JSON>` (repeatable); the marker includes the sets so a changed `--set` rewrites.

## The `language applied` line

Debug and release runs on a scratch data folder (`SUCROSE_DATA_DIR`, service `--no-portal`, Portal `--no-focus`):

```
2026-12-03T14:14:29.691702Z  INFO sucrose_portal::i18n: language applied code="tr" direction=Ltr source=os
2026-12-03T14:23:05.272335Z  INFO sucrose_portal::i18n: language applied code="tr" direction=Ltr source=os
```

## Legacy keys with `{n}` placeholders and their Rust call sites

| Legacy key | Placeholders | Call site |
|---|---|---|
| `Portal.OtherAbout.Update` | `{0}` | `apps/sucrose-portal/src/dialogs/about.rs:63` (`replace("{0}", version)`) |
| `Portal.OtherAbout.Update.Description` | `{0}` | none found by grep (the text is not used by a Rust call yet) |
| `Portal.OtherSettingPage.Developer.DeveloperHint` | `{0}` | `apps/sucrose-portal/src/settings/other.rs:102` (`replace("{0}", ...)`) |
| `Portal.PersonalSettingPage.Server.ServerHint` | `{0}`, `{1}`, `{2}` | none found by grep (store server hint, not used in Round A); the legacy call fills `{0}` with the GitHub server name, `{1}` with the Soferity server name and `{2}` with the Key label (`PersonalSettingViewModel.cs`) |

## Task Commits

1. **Task 1: The Portal starts in the OS language** - `92b06b23` (feat)
2. **Task 2: Language files checked for keys, placeholders and English left in, with a review list** - `74681f18` (feat)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

- `crates/sucrose-core/src/language.rs` - the language model and its tests
- `crates/sucrose-platform/src/os_windows/language.rs` - the Windows UI-language query
- `xtask/src/localize.rs` - Target table, 25-language conversion, parity / English-left / review-list logic and tests
- `xtask/src/synth_library.rs` - `--set`
- `apps/sucrose-portal/src/i18n.rs`, `main.rs` - start-up language and the new tests
- `apps/sucrose-portal/locales/legacy.<xx>.yml` - 24 new generated files

## Decisions Made

See `key-decisions` above. No D-id was reserved by this plan and none was added to `docs/DECISIONS.md`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Windows feature flag**
- **Found during:** Task 1 (step 2)
- **Issue:** `GetUserPreferredUILanguages` needs the `Win32_Globalization` feature, which was not enabled.
- **Fix:** Added it to `crates/sucrose-platform/Cargo.toml` (the plan allowed this "only if missing").
- **Commit:** 92b06b23

**2. [Rule 2 - Missing critical] `--set` values the settings model would silently drop**
- **Found during:** Task 1 (step 6)
- **Issue:** `Settings::from_slice` reads an invalid value as the default, so a mistyped `--set` would produce a prepared run that silently ignored it.
- **Fix:** `apply_sets` keeps the original key order (preserve_order) and refuses a value the model does not keep as written, naming the argument.
- **Files modified:** `xtask/src/synth_library.rs`
- **Commit:** 92b06b23

**3. [Interface choice] `apply_language` has a `source` parameter**
- The plan's interface lists `apply_language(language, cx)` and a log field `source`; the source cannot be derived from the language, so the signature is `apply_language(language, source, cx)`. Later plans (05-02 live switch) call it that way.

**4. [Interpretation] Review "reviewed" entries do not fail `--check`**
- The plan says `--check` "reports" a key whose text differs from its recorded hash as reviewed and reports a vanished key as stale. I made only the stale case a failure, because a person editing a machine translation (for example through POEditor) must not turn CI red; the reviewed key is printed. If the maintainer wants it to fail, it is one line in `problems` and `--review-check`.

---

**Total deviations:** 2 auto-fixed (1 Rule 2, 1 Rule 3), 2 interface/interpretation notes
**Impact on plan:** none on scope.

## Measurement (informational, release Portal, scratch library of 2 themes, service running, 30 s at 500 ms)

- Working set median 102.9 MB (max 103.2 MB); private bytes median 94.8 MB (max 95.2 MB).
- The 2026-11-29 Portal row in docs/MEASUREMENTS.md has a 109 MB working set. The two numbers come from different library sizes and a different day, so this is not a like-for-like comparison; it shows that embedding 25 legacy sets did not visibly raise the Portal's memory. A lazy rust-i18n backend is not needed on this evidence (05-18 writes the MEASUREMENTS row). Result file: `target/measure/lang-25.json` (not committed).

## What was run and what was only read

Run on this machine (Windows toolchain through WSL):
- `cargo test -p sucrose-core language` (12 passed), `cargo test -p xtask localize` (27 passed, includes `english_text_in_a_translation_fails_unless_allowed`), `cargo test -p sucrose-portal i18n` (10 passed, includes `every_language_resolves_the_required_keys` and `locales_folder_holds_only_locale_files`), `cargo test -p xtask synth_` (33 passed), `cargo test -p sucrose-platform language` (3 passed).
- `cargo xtask localize` and `cargo xtask localize --check` (25 files current), `--review-check` with no review list (passes).
- The Task 1 scratch run in debug and a release scratch run, both ending with no Rust Sucrose process left (`tasklist.exe` count 0).
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace --no-fail-fast` (2666 passed, 0 failed, output in `target/vlog/ci-*.log`), run instead of `cargo xtask ci` so the test step does not stop at the first failure.

Not run, only read or reasoned:
- No Linux or macOS build: `Platform::os_ui_language` is a trait default method (no `cfg` arm, so nothing can be unused there), and the Windows-only file is compiled only on Windows.
- `source=default` (an OS language outside the 25) and a right-to-left language on screen were not observed; this machine's OS language is Turkish. RTL mirroring of existing surfaces is a later Round A plan.
- `translation-review.yml` does not exist yet (05-14 creates it); the review commands are covered by unit tests on scratch folders, not by a real list.

## Issues Encountered

None that remain open. One unit test of mine wrongly used the word "and" in a text meant to hold only names; the test text was fixed, not the code.

## Known Stubs

None.

## Threat Flags

None. The only new OS read is the user's preferred UI language list; its result goes through `Language::from_os_locale`, which accepts only the 25 codes (T-05-02) and is never used as a path.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 05-02 can pass the stored `General.Culture` (through `PortalSettings.culture`) to `i18n::start_language` and call `apply_language` for the live switch.
- 05-06 adds the service target as one more `Target` entry; 05-14..05-17 create and fill `apps/sucrose-portal/translation-review.yml` with `--review-mark`.
- UI-06 is partial: this SUMMARY marks nothing complete (the plan says 05-18 completes it).

## Post-execution review

Independent reviewers read the plan's commits (`e4da7c18..8388e5aa`) and five confirmed findings were fixed, one commit each. The test counts under "What was run and what was only read" are those of the execution; after the fixes `cargo test -p xtask` reports 179 passed, 0 failed (1 ignored), `cargo xtask localize --check` still reports 25 current files, and `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean.

- **CO-4** (also reported as RP-2): `REPLACED_KEYS` no longer exists in localize.rs, but docs/GPUI.md, the sucrose.en.yml header and every later Round A plan still point to it. Commit `bb6a8811`. The Portal's key lists in `xtask/src/localize.rs` are the named constants `PREFIXES`, `EXACT_KEYS` and `REPLACED_KEYS` again and the `PORTAL` target table refers to them, so those pointers are true and the generated files are unchanged.
- **CO-1** (also reported as MH-2): synth-library `--set`: a value the settings model drops is refused only after the scratch folder was rewritten, not "before anything is written". Commit `4afb610d`. The settings bytes are built with every `--set` value applied before the first write, so a refused value leaves a prepared folder byte-identical and creates no new folder (test `synth_a_set_value_the_model_drops_is_refused_before_anything_is_written`).
- **CO-2**: The new xtask localize tests use fixed scratch folder names under target/ and never remove them. Commit `9459d9fd`. The tests take a `Scratch` folder under the OS temp folder that carries the process id in its name and is removed on drop (test `a_scratch_folder_belongs_to_this_process_and_is_removed_on_drop`).
- **RP-3**: docs/FEATURES.md row "Per-language texts" still says the editor's own strings stay English; they now follow the applied language and no later plan corrects that row. Commit `026653b0`. The row says that the editor's own strings follow the Portal's language since 05-01 and that the editor keys defined in `sucrose.en.yml` stay English until 05-14..05-17 translate them.
- **MH-3**: SUMMARY placeholder table lists `{0}`, `{2}` for ServerHint; the text also carries `{1}`. Commit `6d13aa44`. The table above lists `{0}`, `{1}`, `{2}` for `Portal.PersonalSettingPage.Server.ServerHint` and names what the legacy call fills each with.

## Self-Check: PASSED

Created files exist on disk and both task commits (`92b06b23`, `74681f18`) are ancestors of HEAD.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-03*

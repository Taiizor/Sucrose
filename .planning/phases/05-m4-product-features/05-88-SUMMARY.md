---
phase: 05-m4-product-features
plan: 88
subsystem: installer
tags: [gpui, setup-window, consent, privacy-policy, i18n, rtl, localize]
requires:
  - phase: 05-m4-product-features
    provides: "05-86 install engine and 05-87 migration and consent store (install::run_install, Stage, InstallError, consent::store)"
provides:
  - "sucrose_setup::ui window: start, consent (with the embedded privacy policy), progress, done and error pages in the OS language with RTL"
  - "setup i18n (Setup.* keys, Texts) and the third localize target (setup) with the Undo.* keys for 25 languages"
affects: [05-89, 05-90, 05-94, 05-98, 05-99]
requirements-completed: []
actuals:
  tokens: 38800
  tasks: 2
  commits: 5
plan_head_before: c3297a4f50641a66504721daae859eb1dd3b0123
plan_head_after: 7ecb8d2b19e6c544fa90bfa74eaa6b8c8f8e2abf
tech-stack:
  added: []
  patterns:
    - "Host trait: everything the window asks of the machine; a fake in the tests, RealHost in the product"
    - "StopGate: one atomic decides Stop Setup against the swap, so setup never stops after the swap began and never swaps after it was stopped"
key-files:
  created:
    - apps/sucrose-setup/src/ui/mod.rs
    - apps/sucrose-setup/src/ui/pages.rs
    - apps/sucrose-setup/src/ui/policy.rs
    - apps/sucrose-setup/src/ui/host.rs
    - apps/sucrose-setup/src/i18n.rs
    - apps/sucrose-setup/build.rs
    - apps/sucrose-setup/locales/setup.en.yml
    - apps/sucrose-setup/locales/legacy.xx.yml (25)
    - apps/sucrose-setup/translation-review.yml
    - apps/sucrose-setup/assets/Logo.png
  modified:
    - apps/sucrose-setup/src/main.rs
    - apps/sucrose-setup/src/lib.rs
    - apps/sucrose-setup/src/args.rs
    - apps/sucrose-setup/src/consent.rs
    - apps/sucrose-setup/Cargo.toml
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - Cargo.lock
key-decisions:
  - "The window holds its language itself (Texts), not a process-wide locale, so the tests run side by side"
  - "The consent answer is stored when the install enters its first swap stage (processes are stopped, swap not yet done), through the Stop gate"
duration: 28 min
completed: 2026-12-15
status: complete
---

# Phase 05 Plan 88: The setup window Summary

**A one-window GPUI installer (start, consent with the embedded privacy policy, progress, done, error) in the OS language with RTL, which checks its own package before touching the install folder, plus a third localize target for the legacy Undo texts.**

## Performance

- **Duration:** about 28 min (2026-12-15T07:23Z to 07:50Z)
- **Tasks:** 2
- **Files changed:** 42 (2902 insertions, 15 deletions; 25 of them generated legacy locale files)

## Accomplishments

- `sucrose_setup::ui`: `SetupWindow`, `Page`, `State`, `Host` (+ `RealHost`), `run_window`; 520 px wide, not resizable, centered on the monitor under the pointer when the OS reports it, 32 px title bar with the 16 px logo, the title and a close mark only (the mark and the OS close request go through `may_close`: before the swap they stop setup, after it they are ignored), opaque, theme from the OS (the Portal's Sucrose themes).
- First page is a function over the payload result and an injected host: no payload gives the error page before `installed`, `consent_answered`, `classic_priority` or `install` (so before the lock) is called; `--update` opens on the progress page ("Updating"); a first install opens on the consent page unless the settings hold an answer (or a migrated C# setting has both switches off); a classic or an older/equal Rust install opens on the start page with the three variants and the Priority permission notice.
- Consent page: the "The new app" section of `.github/PRIVACY_POLICY.md` (`include_str!`, Markdown marks removed) in a scrolling panel, the two switches (both off) and Continue. The choice is stored by `consent::store` when the install enters its first swap stage.
- Progress, done and error pages as specified; every `InstallError` variant has its own reason (`AlreadyRunning` and `StartupUnreadable` included); Try Again reruns the install, Copy Error Details copies version, architecture, the English reason and the technical text.
- Language: `Platform::os_ui_language` mapped by `sucrose_core::language`, else English; Arabic and Hebrew mirror (rows reversed, text aligned to the start edge); footer has the primary button last in reading order (first from the left in RTL).
- `setup` localize target: `legacy.<xx>.yml` (Undo.QuestionTitle/Message/Description) for 25 languages and the empty review file; `"Setup."` added to the test-only `AWAITING_TRANSLATION`.

## Task Commits

1. **Task 1** RED `02d83d8d` (test), GREEN `fe303905` (feat)
2. **Task 2** RED `2c0c6b57` (test), GREEN `dcd48976` (feat), format `7ecb8d2b` (style)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## What was run and what was only read

Run: `cargo test -p sucrose-setup` (lib 29 tests, integration 11 + 12 all pass), the 15 named Task 1 tests and the 3 named Task 2 tests ("... ok"), `cargo test -p xtask -- localize::tests` (35 pass), `cargo clippy -p sucrose-setup --all-targets -- -D warnings`, `cargo xtask ci` (exit 0: fmt, clippy -D warnings, workspace tests, import checks), the setup lib test binary 25 times (0 failures), `cargo xtask localize --check --target setup` (no problem line; 25 legacy files current). The OS-cfg gate over `apps/sucrose-setup/src` (no `std::os::windows`, no `cfg(target_os|windows)`) is clean.

Window check (twice, before and after the close-mark change): the payload-less dev build `target/debug/sucrose-setup.exe --no-focus` with a scratch `SUCROSE_DATA_DIR` under `target/round-e-88`, started through `Start-Process -PassThru`, pid recorded, captured with capture.ps1, stopped by pid and confirmed gone. Its tail holds no `SUCROSE-PAYLOAD` trailer. The log held `setup page=Error` only and no `setup stage=` line. The capture (looked at) shows the error page: logo, "Sucrose couldn't be installed.", the body, "Version 26.11.22+1, x86_64. The setup package is missing or damaged. Download Sucrose again." and Copy Error Details, Close Setup and Try Again (primary last), with the close mark only in the title bar. The OS language was Turkish, so the text is English only because no `setup.tr.yml` exists yet (05-94..05-97).

Only read, not run: a window with a real package (no packaged setup exists before 05-92/05-98), the real `RealHost` methods (`installed`, `classic_priority`, `consent_answered`, `install`, `store_consent`, `start_sucrose`), Stop Setup and the close mark by a real click (no input is synthesized), the monitor-under-pointer placement (only the default display was involved), Linux and macOS builds of the new code (CI runs them; the crate has no OS cfg and uses only `sucrose_platform` and GPUI).

## Names later plans rely on

- `sucrose_setup::ui::{SetupWindow, Page, State, Startup, PayloadFacts, Host, RealHost (ui::host), RunOptions, run_window, first_page, error_page, compare_versions, stage_percent, starts_swap, StopGate, Actions, WINDOW_WIDTH, window_height}`; `ui::pages::{StartPage, StartKind, ConsentPage, ProgressPage, DonePage, ErrorPage, ErrorKind, stage_key}`; `ui::policy::{POLICY, new_app_section}`.
- `sucrose_setup::i18n::{tr, tr_with, tr_in, tr_with_in, Texts, language_for, apply_os_language, apply_direction, REQUIRED_KEYS}`; `Args.no_focus`; `consent::already_answered(data_dir, legacy_data_dir)`.
- The `Setup.*` keys of `setup.en.yml` (flat, double-quoted); the two consent switch labels are `Setup.Consent.ReportData` ("Automatic Error Reporting") and `Setup.Consent.StatisticsData` ("Share Usage Statistics"); `Setup.Error.AlreadyRunning`, `Setup.Error.StartupUnreadable`. A new key goes into `REQUIRED_KEYS` too (test `the_required_keys_are_the_keys_of_the_english_file`).
- Log line `setup page=<Page>` in `<data>/Log/Setup.<date>.log`; `localize` target `setup`; the progress callback of the install is where the consent answer is stored (first stage for which `starts_swap` is true).
- 05-89/05-90 (uninstaller) can reuse `Texts`, `Host`'s pattern and the `Undo.*` keys now present in every language of the setup crate.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Extra files**
- The plan lists `ui/mod.rs`, `pages.rs`, `policy.rs`; the real host went into `ui/host.rs` and `anyhow` was added to the setup crate (it is locked already) because `gpui_kit::open_window` and `AssetSource` use `anyhow::Result`; `apps/sucrose-setup/assets/Logo.png` (a copy of the legacy updater logo, which is the app logo) is embedded for the 48 px and 16 px logo. Cargo.lock gained only dependency-list lines of the member package.

**2. [Rule 1 - Bug] Title bar showed minimize and maximize**
- Found during the window capture: gpui-component's title bar draws all three caption buttons. The bar now draws no controls and the window adds its own close mark, so closing goes through the stop gate. Commit `fe303905`.

**3. [TDD] RED scope of Task 1**
- The RED commit `02d83d8d` holds the tests of the pure logic (first page, error page mapping, stop gate, policy section, OS language mapping, i18n keys) with stub bodies that fail on assertions. The GPUI-drawn tests (first install flow, consent page, error page, done page, RTL mirror, stop/close, title bar) were written together with the implementation in `fe303905`. They were not run against a stub.

**Total deviations:** 3 (1 blocking, 1 bug, 1 process). Impact: none on the plan's truths.

## Issues Encountered / Known gaps

- The policy file still holds the two maintainer placeholders ("[TO BE FILLED BY THE MAINTAINER: retention period]" and the deletion procedure); the consent page shows the section verbatim, so the placeholders would be shown in a packaged installer. 05-98 needs those texts (STATE already lists this).
- RTL: values (versions) in sentences are embedded as left-to-right runs, but a whole sentence is not wrapped as a right-to-left run as the Portal does (`isolate_sentence`); the 24 translations do not exist yet, so mixed-direction rendering is unverified. No Arabic or Hebrew capture was taken (the OS language of the run was Turkish).
- Monitor under the pointer compares the pointer position (physical pixels) with GPUI's display bounds; on a display with a scale other than 100 percent the match can miss, in which case the primary display is used.
- The error page's version and architecture come from this setup's own build when the package cannot be read (`26.11.22+1, x86_64` in the dev check).
- Native shell checks (Start Sucrose really starting `App\sucrose.exe`, the clipboard) are behind `Host` and `Actions` and were only exercised through fakes.

## Known Stubs

None in the code. The policy placeholders above are in the repository's policy text.

## Threat Flags

None: no new endpoint, auth path or trust boundary. T-05-244 is covered by `a_missing_payload_opens_the_error_page_before_any_install_is_detected` and the dev window check.

## Self-Check: PASSED

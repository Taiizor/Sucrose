---
phase: 06-m5-macos
plan: 40
subsystem: ui
tags: [macos, portal, gpui, wkwebview, localization, developer-tools, restart-prompt]

requires:
  - phase: 06-m5-macos
    provides: "06-20: the page field `os` with `as_on` and the awaited-translation filter (removed by 06-28); 06-39: WKWebView's inspector rule, which the developer notes describe"
provides:
  - "The Portal's words for the web engines of a Mac: WKWebView label, status line and notes, no arguments editor, SmartScreen disabled, the missing-architecture alert with Open Release Page"
  - "Open DevTools and the restart prompt worded by OS"
  - "The 16 English keys of Round C, five of them for 06-43, and the test-only filter AWAITING_TRANSLATION"
affects: [06-41, 06-43, 06-49, 06-50, 06-51]

actuals:
  tokens: 39400
  tasks: 2
  commits: 4
commits: 4
plan_head_before: 1252e1aa49012e8da8dabdbbdc59e711d3a21fbd
plan_head_after: 5b497a5264d0634521c4d2375ee7df607bb09e67

tech-stack:
  added: []
  patterns:
    - "A Portal text that differs on a Mac is chosen by a function that takes the OS, so both wordings are tested on Windows"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/settings/arguments.rs
    - apps/sucrose-portal/src/settings/rows.rs
    - apps/sucrose-portal/src/dialogs/restart.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
    - docs/GPUI.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "On macOS a new debugging port is asked about without the WKWebView wallpapers: WKWebView has no port, and the note under the field says so"
  - "The Hardware Acceleration line is shown when a type set to WKWebView is offered WKWebView by the report, not merely when any type offers it"
  - "The inspector tooltip's reason is also the accessible description of a group around the disabled button, because a gpui-component Button takes none but its own tooltip"

requirements-completed: []

coverage:
  - id: D1
    description: "WebViewLive is labelled WKWebView on macOS in the select, row title, status line and alert; the WKWebView row has its notes and no arguments editor; SmartScreen is disabled with its line; Hardware Acceleration has its note; Windows keeps its words"
    requirement: "MAC-02"
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#wallpaper_the_os_web_view_is_named_by_its_os"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#wallpaper_the_wkwebview_row_explains_that_it_has_no_switches"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#wallpaper_smartscreen_is_shown_disabled_on_macos"
        status: pass
    human_judgment: false
  - id: D2
    description: "An engine without a build for this Mac shows the architecture alert with Open Release Page, which opens the releases address; Windows and Linux get neither text nor button"
    requirement: "MAC-02"
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#wallpaper_an_engine_without_a_build_for_this_mac_offers_the_release_page"
        status: pass
    human_judgment: false
  - id: D3
    description: "Open DevTools is off for WKWebView alone on macOS and targets a CEF wallpaper beside it; the two notes show on macOS only; the restart prompt names WKWebView and CEF"
    requirement: "MAC-02"
    verification:
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/other.rs#other_open_devtools_is_disabled_for_wkwebview_alone_on_macos"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/settings/other.rs#other_open_devtools_counts_both_web_engines_on_windows"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/restart.rs#restart_prompt_names_wkwebview_on_macos"
        status: pass
    human_judgment: false
  - id: D4
    description: "The 16 English keys exist, are required and are the only awaited translations; the codec toast body names the engine by placeholder"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#the_committed_locale_files_have_no_problem"
        status: pass
      - kind: other
        ref: "the python3 key-set check of Task 2's verify command (exit 0)"
        status: pass
    human_judgment: false
  - id: D5
    description: "How the rows look and read on a Mac, and what VoiceOver and Safari's menus show"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "No page was drawn on a Mac and no screen reader or Safari was used; the plan leaves the look to the picture of push 3 that the maintainer approves at the end of the round"

duration: 22min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 40: The Portal's words for the web engines of a Mac Summary

**On macOS the Portal now calls the stored WebViewLive engine WKWebView, says what it cannot do, offers the release page for an engine with no build for the Mac, and words Open DevTools and the restart prompt to match; 16 English keys, Windows and Linux unchanged**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-25T04:05:36Z
- **Completed:** 2026-12-25T04:27:43Z
- **Tasks:** 2
- **Files modified:** 11 code and doc files, plus deferred-items.md

## Accomplishments

- `engine_label_key(engine, os)` names the OS web view everywhere the Portal names an engine: selects, web engine row, status line, row alert, fallback toast, restart prompt.
- The WKWebView row shows the Safari note and the no-switches sentence instead of the arguments editor; SmartScreen is disabled with "Not available on macOS." and keeps its value; Hardware Acceleration says WKWebView manages it.
- An engine whose files are there without code for the processor gets the architecture sentence and Open Release Page.
- Open DevTools ignores WKWebView wallpapers on macOS (`DevToolsState::InspectorOnly` when nothing else runs), with the two Safari notes.
- The 16 English keys of the round, in REQUIRED_KEYS and in the awaited-translation filter.

The service still reports the OS web view and the built-in player of macOS as not in this build, so their rows appear with 06-41 and 06-43.

## Task Commits

1. **Task 1: the Wallpaper page** - `9180aa97` (test), `e50addcf` (feat)
2. **Task 2: developer tools and restart prompt** - `0c579b86` (test), `5b497a52` (feat)

Each RED commit holds the failing tests with the signature changes they need (behavior unchanged). Task 1's RED had 5 failing tests and Task 2's had 2, each on the planned assertion. The tracer gate after Task 1 reran Task 1's verify command: it passed.

## What was run and what was only read

Run on Windows:

- Both `<automated>` commands of the plan as written, exit 0 (Task 2's includes the Linux container: `cargo clippy --workspace --all-targets --locked -- -D warnings` on rustc 1.100.1).
- `cargo test -p sucrose-portal`: 989 passed before the plan, 996 after (7 new tests). `cargo test -p xtask localize`: 36 before, 37 after.
- `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check`.
- A one-time check for the macOS runners: the Portal's test suite with `"macos"` put in place of `std::env::consts::OS` at the places this plan words by OS (996 passed), then the files were restored.

Not run: anything on a Mac or for an Apple target (no code of this plan is cfg-gated), no app was started, and `cargo test --workspace` is left to the orchestrator's gate.

Only read: that an element without a role is not in the accessibility tree and that a gpui-component `Button` takes its description from its tooltip (pinned sources; now in docs/GPUI.md).

## Decisions Made

No entry in docs/DECISIONS.md: no decision id was taken. See `key-decisions` above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A new debugging port would have asked to restart WKWebView wallpapers on macOS**
- **Found during:** Task 2
- **Issue:** `RestartSetting::DeveloperPort` counts both web engines, so the prompt would say the port applies when the WKWebView wallpapers restart, against the new note under the field.
- **Fix:** `prompted_engines` in other.rs leaves WKWebView out for the port on macOS; Default Developer Tools still asks for both.
- **Files modified:** apps/sucrose-portal/src/settings/other.rs
- **Verification:** `other_open_devtools_is_disabled_for_wkwebview_alone_on_macos`
- **Committed in:** `5b497a52`

---

**Total deviations:** 1 auto-fixed (Rule 1).
**Impact on plan:** none on its scope; no Windows or Linux change.

## Issues Encountered

None.

## Threat Flags

None. The one new way to the browser opens the constant `dialogs::urls::RELEASES` (T-06-85); Cargo.lock is unchanged (T-06-SC).

## Known Stubs

None. Five keys have no page yet by the plan (06-43 shows them).

## Out of scope, recorded in deferred-items.md

- The reason of a disabled Open DevTools when no web wallpaper runs has no accessible description (every OS, older than this plan).
- macOS still shows "Developer tools no longer open by themselves. Use Open DevTools to inspect a running wallpaper.", which is true for CEF only; the note below the button explains WKWebView.

## Names later plans rely on

No planned name was renamed. New names:

- `engine_label_key(engine, os)`, `architecture_hint(engine, arch)`; `engine_choices`, `hint_text`, `alert_text`, `status_line` and `row_alert` take `os` as their last argument (`settings/wallpaper.rs`).
- `open_devtools_state(running, os)`, `DevToolsState::InspectorOnly`, `OtherPage::as_on` (test only) (`settings/other.rs`).
- `engines_text(engines, os)`, `prompt_text(setting, engines, os)` (`dialogs/restart.rs`).
- Test selectors: `wallpaper-release-page-<row>`, `wallpaper-webkit-note`, `wallpaper-webkit-no-arguments`, `wallpaper-webkit-acceleration`, `wallpaper-smartscreen`, `wallpaper-smartscreen-unsupported`, `open-devtools-box`.
- For 06-43: `Portal.WallpaperSettingPage.Engine.BuiltIn.Ready`, `.Engine.Hint.CodecBuiltIn`, `Portal.FallbackToast.Codec.Title`, `.Body` (placeholder `%{fallback}`), `.UseMpv`.
- For 06-50: `AWAITING_TRANSLATION` in `xtask/src/localize.rs` (16 keys) with `is_awaiting_translation`.

## User Setup Required

None - no external service configuration required.

## Next

Not proven by this plan:

- The GPUI tests of this plan have not run on the macOS runners; the step `cargo test --workspace --no-fail-fast` of push 3 (06-41) runs them there.
- The look of the rows on a Mac: the window capture of push 3 (evidence V5) for the maintainer. It can show WKWebView rows only once 06-41 reports the engine.
- The WKWebView status line with a real macOS version: the report of 06-41.
- Open Release Page opening a real browser on a Mac, VoiceOver reading the reason of the disabled button, and Safari's menu names in the note: no runner line proves these.
- The 24 translations of the 16 keys: 06-49 and 06-50.

MAC-02 is not marked: 06-51 decides it.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

The SUMMARY file exists and the four task commits (9180aa97, e50addcf, 0c579b86, 5b497a52) are ancestors of HEAD.

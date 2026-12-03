---
phase: 05-m4-product-features
plan: 02
subsystem: i18n
tags: [rust-i18n, gpui-kit, ipc, settings-host, live-switch]

requires:
  - phase: 05-m4-product-features
    provides: "sucrose_core::language, i18n::start_language and apply_language (05-01)"
provides:
  - "PortalSettings.culture and SettingChange::Culture (PORTAL_PROTOCOL_VERSION 14); the service validates, stores General.Culture in capitals and broadcasts it"
  - "The Portal starts in the stored language, and applies a Welcome or Changed language once through PortalApp::on_language_changed"
  - "The Application Language row on General (25 own names, scrolls after 8, machine-translation note except EN and TR)"
  - "rebuild_labels on every page, the header and the properties editor, and live_switch_relabels_every_page"
  - "i18n::test_log (cfg(test)): a per-thread locale and a log of every text tr produced"
affects: [05-03, 05-04, 05-06, 05-14, 05-15, 05-16, 05-17, 05-18]

actuals:
  tokens: 21900
  tasks: 2
  commits: 3

commits: 3
plan_head_before: b7f033fc093b81d9730cf5528041a81294e7d144
plan_head_after: 450253a11081717881ac9eef3d19a62a0651ac70

tech-stack:
  added: []
  patterns:
    - "A text a view keeps from its construction is rebuilt in that view's rebuild_labels, which PortalApp::rebuild_labels calls right after apply_language"
    - "settings::row::set_choices replaces the options of a Select and keeps the chosen value"
    - "Test builds keep the rust-i18n locale per thread (i18n::test_log), so a GPUI test that switches language cannot turn a parallel test German"

key-files:
  created:
    - apps/sucrose/tests/foundation.rs
  modified:
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose/src/settings_host.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/src/main.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/app/editor/controls.rs
    - apps/sucrose-portal/src/header.rs
    - apps/sucrose-portal/src/ipc.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/personal.rs
    - apps/sucrose-portal/src/settings/performance.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/settings/arguments.rs
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/settings/mod.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/GPUI.md

key-decisions:
  - "The service stores the language as the uppercase Language::code() (the legacy form) whatever case or surrounding blanks the Portal sent; anything outside the 25 codes is refused and changes nothing"
  - "The General select shows the language that is applied, not the stored code: a Changed language the Portal has no texts for leaves the previous one applied and the select shows it again, with Portal.Setting.SaveFailed"
  - "Test builds keep the rust-i18n locale per thread, because rust_i18n::set_locale is process-wide and the switch test would otherwise turn parallel tests German"

requirements-completed: []

coverage:
  - id: D1
    description: "Stored language at start: General.Culture reaches the Portal in the Welcome (PortalSettings.culture, protocol 14) and the Portal applies it before its first window"
    requirement: UI-06
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/foundation.rs#a_culture_change_is_saved_and_broadcast (the Welcome of a restarted service carries DE)"
        status: pass
      - kind: other
        ref: "scratch run with General.Culture=TR: log line language applied code=\"tr\" source=settings (quoted below)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The service accepts None or one of the 25 codes, stores it in capitals and refuses anything else (T-05-03)"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose/src/settings_host.rs#a_known_language_code_is_stored_in_capitals_and_shown_and_none_clears_it, an_unknown_language_code_is_refused_and_changes_nothing"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/foundation.rs#a_culture_change_is_saved_and_broadcast (de becomes DE; xx is Rejected and the file keeps DE)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Application Language row: 25 own-language names in legacy order, current one selected, sends Culture with no confirmation, nothing sent while disconnected, a refusal shows the applied language again, machine note except EN and TR"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#sound_tests (language_the_select_lists_the_25_languages_by_their_own_names, language_choosing_one_sends_the_culture_change_and_a_refusal_shows_the_applied_one, language_without_a_connection_nothing_is_sent, language_the_machine_note_is_for_every_language_but_english_and_turkish)"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app/editor.rs#language_refused_by_the_service_returns_the_select_and_raises_the_save_failed_toast, language_without_texts_leaves_the_portal_in_the_one_it_had (GPUI tests through PortalApp::on_link_event, added by the post-execution review)"
        status: pass
    human_judgment: true
  - id: D4
    description: "Live switch: after English to German no kept text stays English; the page, the General scroll offset, the focus, the typed text and the chosen values do not change"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/app/editor.rs#live_switch_relabels_every_page (GPUI test, looped 60 times without a failure)"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app/editor.rs#live_switch_keeps_the_scroll_position_of_the_shown_general_page (GPUI test: the scroll position of the page on screen, added by the post-execution review)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Wire compatibility: Culture is appended to SettingChange, culture to PortalSettings, one protocol bump 13 to 14"
    requirement: UI-06
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs#setting_change_variants_keep_their_wire_index, the_portal_protocol_is_at_version_fourteen_since_the_view_carries_the_culture, a_culture_change_round_trips_and_changes_only_the_culture_of_the_view"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 02: Stored language at start and the live language switch Summary

**General.Culture travels service to Portal as PortalSettings.culture (protocol 14), the Portal starts in it and switches live from the new Application Language row, and every page, the header and the properties editor build their kept texts again so nothing stays in the old language.**

## Performance

- **Duration:** about 26 min of execution after the reading phase (the session was cut once by a context reset, so the total is not timed)
- **Completed:** 2026-12-03T15:38:00Z
- **Tasks:** 2
- **Files modified:** 18 source and locale files, 1 new test file, docs/GPUI.md

## Accomplishments

- IPC: `SettingChange::Culture(Option<String>)` appended last, `PortalSettings.culture: Option<String>` appended last, `impl Default for PortalSettings` (the legacy defaults), `PORTAL_PROTOCOL_VERSION` 14, the version test renamed.
- Service: `validate` accepts `None` or a code that `Language::from_code` knows and normalizes it to the uppercase `Language::code()`; anything else is `Err` (the Portal gets Rejected). `write` sets `general.culture`, `view_of` fills `culture` with the stored code when it is one of the 25 (in capitals) and with `None` for any other text.
- Portal start: `main.rs` hands the early Welcome's culture to `i18n::start_language`; `PortalApp::on_language_changed` also applies a Welcome that arrives after the window opened, and a Changed(Culture), once, only when the language differs from the applied one. The open editor window gets the stored code on every such event, also when the language of the Portal stays (`editor::on_language_changed`).
- General page: the Application Language row is the first row of "Appearance & Behavior": a 200 px Select over `language::ALL` by own names (never translated), popup height of 8 options (the list scrolls to the chosen one on open), footer note for every language except EN and TR. Choosing sends `SettingChange::Culture(Some(code))` with no confirmation.
- A language the Portal has no texts for (`i18n::language_available`) leaves the previous one applied; the select shows it again and the save-failed toast appears.
- Kept texts: `rebuild_labels` on General, Personal, Performance, Wallpaper (with its two argument editors), Other, the header and the editor window; `set_choices` keeps the chosen value while the options are replaced.

## The `language applied` line

Scratch data folder (`cargo xtask synth-library --out target/lang-b --count 2 --force --set 'General.Culture="TR"'`), service `--no-portal`, Portal `--no-focus`, debug build. The Portal log of that run, quoted:

```
2026-12-03T15:20:03.765077Z  INFO sucrose_portal::i18n: language applied code="tr" direction=Ltr source=settings
```

Both processes were stopped with `taskkill.exe`; `tasklist.exe` showed no Rust Sucrose process afterwards.

## Task Commits

1. **Task 1: stored language starts the Portal, a picked language is saved and applied** - `e6f63bfa` (feat)
2. **Task 2: nothing stays in the old language** - `682326d2` (feat)
3. **docs/GPUI.md lessons of the switch** - `450253a1` (docs)

**Plan metadata:** the docs commits that carry this SUMMARY, STATE.md and ROADMAP.md.

## Names later plans rely on

- IPC: `PortalSettings.culture`, `PortalSettings::default()`, `SettingChange::Culture(Option<String>)`, `PORTAL_PROTOCOL_VERSION = 14` (the one Round A bump: later Round A plans must not bump it again).
- Service: `settings_host::CULTURE_UNKNOWN` (the Rejected reason text), `check_culture`.
- `i18n`: `applied_language(cx)`, `applied_locale()`, `language_available(language)`; `apply_language` now also stores the applied language as a global. In a test build `apply_language` sets a per-thread locale, not the process locale: tests that read texts after it must read them on the same thread (GPUI tests do). `i18n::test_log::{start, take, note, set_locale, locale, without, lacks}` (cfg(test)): `tr`, `tr_with`, `Choice::title`, `set_choices` and the tooltip of a select value write to it while it runs (keys `select-title`, `select-items` and `select-tooltip` are the select entries); `without(locale)` takes the texts of one locale away from the thread until its guard is dropped, which is how a test meets a language that cannot be applied.
- `PortalApp::on_language_changed(stored, window, cx) -> bool` (extend this one function for later surfaces: 05-03 adds the library page, banner, status bar and toasts there) and `PortalApp::rebuild_labels(window, cx)` (the pages and the header; the editor window is told by `on_language_changed` itself, on every path).
- Pages: `GeneralPage::{rebuild_labels, show_language, language_choices}`, `PersonalPage::rebuild_labels`, `PerformancePage::rebuild_labels`, `WallpaperPage::rebuild_labels`, `ArgumentsEditor::rebuild_labels`, `OtherPage::rebuild_labels(cx)` (no window), `Header::rebuild_labels`, `PropertiesEditor::rebuild_labels(culture, window, cx)`, `editor::on_language_changed(culture, cx)`, `editor::track(handle, view, cx)`. A select or text hint built in a page's `new` must be added to that page's `rebuild_labels`.
- Helpers: `settings::row::{set_choices, select_box_visible}`, `settings::column_tracked(id, &ScrollHandle, groups)`. `Choice::display_title` builds the value a select shows, with its whole text as the tooltip.
- Visibility: `theme_choices`, `notify_choices`, `backdrop_choices`, `stretch_choices` in general.rs are `pub(crate)` now.
- cfg(test) accessors: `selection_snapshot` (General, Personal, Performance, Wallpaper), `GeneralPage::{language_snapshot, language_select, scroll_handle}`, `OtherPage::port_state`, `Header::search_box`.
- The tests `live_switch_relabels_every_page`, `live_switch_keeps_the_scroll_position_of_the_shown_general_page` and `live_switch_to_the_code_of_the_shown_language_reaches_the_open_editor` live in `apps/sucrose-portal/src/app/editor.rs` (module `tests`, with the helpers `portal_window` and `draw`); filter `live_switch` finds them.
- The new key `Portal.GeneralSettingPage.ApplicationLanguage.MachineNote` is in `sucrose.en.yml` and `REQUIRED_KEYS`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] clippy::large_enum_variant on `LinkEvent`**
- **Found during:** Task 1 (clippy over the touched crates)
- **Issue:** the 24 bytes of `culture` moved `PortalEvent` (the `Event` variant) past the lint's 200 byte difference.
- **Fix:** `#[allow(clippy::large_enum_variant)]` with a reason on `LinkEvent`, as `ToRenderer` in `crates/sucrose-ipc/src/protocol.rs` already does. Boxing `PortalEvent` would touch every send and match site for no run-time gain.
- **Files modified:** apps/sucrose-portal/src/ipc.rs
- **Commit:** e6f63bfa

**2. [Rule 1 - Bug avoided] a process-wide locale would make the switch test disturb parallel tests**
- **Found during:** reading, before writing the test
- **Issue:** `rust_i18n::set_locale` is global; the test switches to German while other tests assume English.
- **Fix:** in a test build `apply_language` and `tr` use a per-thread locale (`i18n::test_log`); the production code path is unchanged (`#[cfg(not(test))]`).
- **Commit:** e6f63bfa (the hook is in Task 1's commit because `apply_language` changed there; Task 2 only uses it)

### Interpretation notes

- **Test literals.** The four `settings()` helpers (general, other, performance, wallpaper) now use `..PortalSettings::default()`. The first three keep their explicit differences from the default (`app_exit`, `background_opacity`, `library_pagination`, `library_move`, `hint_tray_icon` and the six engines at `EngineType::default()`) so the values their tests ran with are unchanged.
- **Where the switch test lives.** The plan says app.rs; the test is in the `tests` module of `app/editor.rs` because a descendant module reaches the private `PortalApp::on_language_changed` and the existing editor helpers (`rooted_editor`, `answer`, `ALL_CONTROLS`).
- **Scroll.** Only the General page keeps a readable `ScrollHandle` (`column_tracked`); the scroll offset of the others is GPUI element state with no handle, and `rebuild_labels` does not touch it. In `live_switch_relabels_every_page` the keyboard is on the Other page, so the General page is not drawn between the scroll and the comparison: that test compares the offset the page's handle holds. The scroll position of the page on screen is checked by `live_switch_keeps_the_scroll_position_of_the_shown_general_page` (a window 480 px high; the General page is drawn at -40 px before the switch and read again after the frame that follows it).
- **What the test can and cannot read.** A Select's options are not readable from outside the crate, so the test reads what `set_choices` was given (`select-items`) and the chosen value from the Select's own state. The hints of the argument editors' boxes are rebuilt by `ArgumentsEditor::rebuild_labels` but no test asserts them (the placeholder getter is not reachable; the editor has no rows in the test).
- **German texts.** The Rust-only keys have no German text until 05-14..05-17 (no `sucrose.de.yml` yet), so they fall back to English. The test asserts that every option list built after the switch equals the list the German locale gives, and that at least 3 of the 16 lists differ from English (the legacy-key lists do). The editor check uses the legacy key `Property.RestoreTip`; the fixture has no German table, so the labels of the file follow the culture in a second switch to Turkish (`label_of("go")` is "Başlat").
- **Performance first row.** The group title of the Performance page is the same key as the header tab, so the test checks `Portal.PerformanceSettingPage.Counter` (the first row's title) instead.

---

**Total deviations:** 2 auto-fixed (1 Rule 3, 1 Rule 1-style prevention), 5 interpretation notes
**Impact on plan:** none on scope.

## What was run and what was only read

Run on this machine (Windows toolchain through WSL):
- `cargo test -p sucrose-ipc` (87 + 1 + 9 passed), `cargo test -p sucrose settings_host` (45 passed), `cargo test -p sucrose --test foundation a_culture_change_is_saved_and_broadcast` (1 passed), `cargo test -p sucrose-portal` (458 passed, 0 failed), `cargo test -p sucrose-portal live_switch` (1 passed), and the compiled portal test binary run 60 times with the filter `live_switch` (0 failures).
- The RED step of Task 2: the switch test failed on "a select still lists ..." before `PortalApp::rebuild_labels` was wired, then passed after.
- The Task 1 scratch run (Turkish start, line quoted above) and the process check afterwards.
- `cargo fmt --all`, `cargo clippy -p sucrose-portal -p sucrose -p sucrose-ipc --all-targets -- -D warnings` and `cargo xtask ci` (fmt, clippy over the workspace, tests: 2679 passed, 0 failed; output in `target/vlog/02-ci.log`).

Not run, only read or reasoned:
- No Linux or macOS build; the new code has no `cfg(target_os)` arm (only `cfg(test)`).
- No capture of the General page: the popup height (8 options as 8 x 32 px + 8 px padding, the option height is an estimate of the list item's `py_1` plus one text line) and "opens with the current language in view" (the list's own scroll to the selected item) were not looked at on screen. The machine note and the select in a right-to-left language were not seen either (RTL is a later Round A plan). The post-execution review captured the General page once with Ukrainian stored: the closed select and the machine note are on that capture, the open list is not.
- This machine's OS language is Turkish, so the scratch run proves the stored language wins (`source=settings`), not the OS fallback.
- The hints of the argument editors' boxes after a switch are not asserted (see the interpretation notes).
- The tooltip of a select's value (truth 8, added by the post-execution review) was not seen on screen: no pointer input is synthesized on the desktop, so no pointer rests on a select in a real run. A GPUI test rests the pointer of the test platform on the value and reads the text of the tooltip. Whether the tooltip can come up next to an open list while the pointer stays on the box was not looked at either.

## Issues Encountered

None open. The first run of the switch test showed that the Welcome with no stored language applies the OS language (Turkish here); the test now stores English in its Welcome so it does not depend on the machine.

## Known Stubs

None. German texts of Rust-only keys are English until 05-14..05-17 translate them; that is the plan's order (D-22), not a stub of this plan.

## Threat Flags

None beyond the plan's register: the one new write path (`SettingChange::Culture`) is T-05-03 and is mitigated by `check_culture`, covered by the unit tests (including `"../../etc"`, `"zh-TW"`, `"ENG"` and the empty string) and the foundation test.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 05-03 extends `PortalApp::on_language_changed` with the library page, banner, status bar and toasts, and tests a dialog opened after a switch.
- 05-04 writes the FEATURES row for languages (untouched here) and the RTL part.
- 05-14..05-17 add the 24 translations of the Rust-only keys, including `MachineNote`; when a language gets them the German-list assertion of the switch test stays valid.
- UI-06 and UI-04 are partial: this SUMMARY marks nothing complete.

## Post-execution review

Independent reviewers read the commits of this plan after the run and six findings were confirmed; each is fixed in its own commit. The statements above that a finding touched are corrected in place (coverage D3 and D4, the Service and Portal start lines, the names list, the Scroll and German texts notes, the "not run" list).

- **MH-1: PerformancePage::rebuild_labels leaves the upload and download unit selects in the old language** (`292f673b`): `PerformancePage::rebuild_labels` gives both unit selects their options again, and `live_switch_relabels_every_page` now lists `performance::unit_choices()`, expects that list twice among the rebuilt selects and keeps both chosen units in its snapshot.
- **RP-4: An open properties editor keeps its old culture when the stored language changes but the applied language does not** (`69287a65`): `PortalApp::on_language_changed` hands the stored code to the editor window on every path (`PortalApp::rebuild_labels` lost its `stored` parameter), proven by `live_switch_to_the_code_of_the_shown_language_reaches_the_open_editor`.
- **CO-3: The Welcome carries General.Culture unbounded, the only settings text of the view that is not clipped** (`4d21bc16`): `view_of` sends the stored language only as one of the 25 codes in capitals and `None` for any other text, so the Welcome keeps its size bound whatever the file holds (`the_view_carries_the_language_as_one_of_the_25_codes_or_not_at_all`).
- **MH-2: The refusal half of the language-row test cannot fail, and the toast and the 'cannot be applied' path have no test** (`e49dad6b`): the row test now leaves the select on the picked language before the refusal, and two GPUI tests send a Rejected and a Changed for a language without texts through `PortalApp::on_link_event` and check the select, the applied language and the save-failed toast (`i18n::test_log::without` takes a locale away from the thread of the test).
- **MH-3: The scroll-position check of the live-switch test compares a handle value that no draw ever touches** (`f6212c97`): `live_switch_keeps_the_scroll_position_of_the_shown_general_page` scrolls the General page in a short window, draws it, switches the language and reads the offset from the page again after the next frame, and the first test reads the held offset from the page instead of an earlier clone and says what it proves.
- **MH-4: No tooltip on the language select's value (truth 8 clause without code), and the SUMMARY does not mention it** (`74d30088`): `Choice::display_title` builds the value a select shows with its whole text as the tooltip, for every select over `Choice` (the language select, `select_box`, the adapter selects, the editor's dropdowns), and a GPUI test rests the pointer of the test platform on a long value and reads that text.

Checks after the fixes:
- Each new or changed assertion was seen failing first: before its fix for MH-1, RP-4, CO-3 and MH-4, and for MH-2 and MH-3 with the guarded code taken out for one run (the `Culture` arm of `GeneralPage::on_setting`, the "no texts" branch answering success, the scroll handle replaced in `GeneralPage::rebuild_labels`, a window tall enough for the whole page).
- The new and changed GPUI tests ran 20 times each without a failure (filters `live_switch`, `language_`, `settings_select_value`).
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p sucrose-portal` (463 passed, 0 failed) and `cargo test -p sucrose` (749 passed, 0 failed).
- A debug run on scratch data with `General.Culture` "UK" (service `--no-portal`, Portal `--no-focus` on `GeneralSetting` and on `PerformanceSetting`, stopped afterwards) was captured with PrintWindow: the select values are one line with their chevron, as before the tooltip change.

Open after the fixes:
- The tooltip of a select value was not seen on screen (see the "not run" list).
- CO-3 and RP-4 together: a `General.Culture` edited by hand to a code outside the 25 reaches an editor that is already open as `None` with the next Welcome (a reconnect), so that editor reads the first table of the theme file until it is opened again. `PropertiesView.culture`, which an editor gets when it opens, is older than this plan and still carries the stored text as it is.

## Self-Check: PASSED

Created and changed files exist on disk (foundation.rs, portal.rs, general.rs, i18n.rs, editor.rs, docs/GPUI.md), all three commits (`e6f63bfa`, `682326d2`, `450253a1`) are ancestors of HEAD, every one of the seven files that needed `fn rebuild_labels` has it, and no Rust Sucrose process is running.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-03*

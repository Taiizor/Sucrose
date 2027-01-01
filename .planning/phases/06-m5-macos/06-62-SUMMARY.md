---
phase: 06-m5-macos
plan: 62
subsystem: ui
tags: [macos, rust, gpui, tcc, system-audio, permissions, banner, launch-agent, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-59's list of playing programs, 06-60's tap and volume tests, 06-61's Permission, AudioGate, PortalEvent::Permissions (protocol 21) and SettingsPane::SystemAudio; 06-54's d_preflight_live, d_tcc_client, d_tap_denied, d_tap_unasked, d_lproj"
provides:
  - "One permission note with two looks (NoteLook: Warning, Info), and its banner between the header and the content"
  - "The Portal asks for a new look at the permissions each time its window becomes active, once the service has told them"
  - "AssociatedBundleIdentifiers in the LaunchAgent file that stands in for the login item"
  - "Sucrose.app run with the Mac's sound refused and allowed on the three hosted Macs; the sound part of Round D has its recorded run (push 3)"
  - "D-090, What macOS asks: one route for every permission"
affects: [06-64, 06-66, 06-68, 06-69, 06-70, 06-72, 06-74, 06-75]

actuals:
  # chars/4 over the patches of this plan's fifteen commits; the files read and the output are not counted.
  tokens: 44600
  tasks: 3
  # This plan's own. plan_head_before..plan_head_after holds 31: also 06-58's record, 06-63, fixes of 06-48 and 06-60,
  # eight debug records and the quick task 261231-xbv, which came while this plan waited for push 3.
  commits: 15

tech-stack:
  added: []
  patterns:
    - "A test of the app with a permission row has _refused_ or _allowed_ in its name; the workflow writes the row, starts tccd anew and prints the rows before each"
    - "A timed look at two displays begins after the later first picture, never at a fixed time alone"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/banner.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/app/editor.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - xtask/src/localize.rs
    - crates/sucrose-platform/src/autostart.rs
    - apps/sucrose/src/data_hub.rs
    - apps/sucrose/tests/macos_app.rs
    - apps/sucrose/tests/macos_engines.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/readings.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose/tests/common/macos.rs
    - apps/sucrose/tests/common/readings.rs
    - apps/sucrose/tests/fixtures/web-themes/tone-frame/frame.html
    - .github/workflows/rust.yml
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - docs/GPUI.md
    - docs/MEASUREMENTS.md
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/06-61-SUMMARY.md

key-decisions:
  - "D-090: the service asks where a feature first needs it, the feature goes on without it, the Portal shows one note with a button to the pane; the Portal never asks"
  - "The note says that Sucrose may have to be opened again, because a running program is told nothing new (d_preflight_live stale on four images)"
  - "The banner is the live region, the note of the Sound group is plain text, so a screen reader says the sentence once"

requirements-completed: []

coverage:
  - id: D1
    description: "A refusal shows as a banner and as a note in the Sound group, with Dismiss Notice and a button to the pane; no cause, no container; never as the third notice; gone when the cause goes"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src: settings/row.rs the_note_has_an_info_and_a_warning_look, a_note_without_a_button_ends_with_its_text; banner.rs the_audio_banner_shows_while_refused_and_never_as_the_third; settings/general.rs the_sound_group_shows_the_audio_note_on_macos_while_refused, the_audio_note_opens_its_pane; app.rs a_dismissed_audio_banner_comes_back_with_the_next_theme"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/macos_app.rs#system_audio_refused_leaves_the_theme_silent_and_tells_the_portal (run 53074863886, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "The maintainer looks at the pictures at the end of the round (D-01)"
  - id: D2
    description: "The window's activation asks the service for a new look, once the service has told the permissions, and never by a timer"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs#coming_back_to_the_window_reads_the_permissions_once_the_service_told_them"
        status: pass
    human_judgment: true
    rationale: "What the switch in System Settings does to a running Sucrose is RM-126 and RM-127"
  - id: D3
    description: "With the sound allowed the bands move with a tone, rest without it and move again after a kill -9 and a new start"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_app.rs#system_audio_allowed_moves_the_page_with_the_sound_of_the_mac (run 53074863886, three hosted Macs)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The bundle says in 25 languages why it listens"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/macos_app.rs#the_bundle_says_why_it_listens_in_25_languages (run 53074863886, three hosted Macs)"
        status: pass
    human_judgment: true
    rationale: "The texts are English until the translation plans"
  - id: D5
    description: "The LaunchAgent file names the app it belongs to, and a file from before stays a valid entry"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/autostart.rs#the_login_file_names_the_app_it_belongs_to"
        status: pass
    human_judgment: true
    rationale: "What macOS makes of the key is RM-128"
  - id: D6
    description: "Other programs' sound, the tap, its cost and the volume of CEF, WKWebView and libVLC ran on the three hosted Macs"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "run 53074863886: macOS audio tests (Round D) 9 of 9, 9 of 9 and 7 of 7 service tests, 6 tap tests on each leg, none skipped"
        status: pass
    human_judgment: true
    rationale: "One reading of the run before it was silent and is not explained (see Open: the silent page)"
  - id: D7
    description: "macOS's own question, a person's answer, the switch in System Settings, a start at the login and VoiceOver"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Nobody answers a dialog on a hosted image: RM-123 to RM-129, RM-131 to RM-133"

completed: 2027-01-01
status: complete
plan_head_before: 3c5f7d1e784bf9acf9ae83844db6d76e2e43a495
plan_head_after: 8f9b2e7b2d627b03839482106919de0a300cc2c0
---

# Phase 6 Plan 62: The permission note and banner, and the sound of the Mac on the hosted Macs Summary

**A person whose Mac does not let Sucrose hear its sound now sees why an audio theme stays silent, with one button to the place where that changes, and everything about sound in Round D has a recorded run on the three hosted Macs (53074863886, all ten jobs green).**

## Performance

- **Started:** 2026-12-27, Tasks 1 and 2 on the maintainer's Windows machine; Task 3 went on from 2026-12-31 in a cloud container (Linux)
- **Completed:** 2027-01-01
- **Tasks:** 3 of 3
- **Files modified:** 26

## Accomplishments

- One note with two looks. The Warning stands as a banner between the header and the content and in the Sound group of the General page; Info waits for 06-69. Dismiss Notice hides the banner until the next theme, the note stays.
- The Portal asks for a new look whenever its window becomes active, so a changed permission shows when the person comes back, as far as macOS tells it.
- Sucrose.app itself was run with the sound refused (128 zeros, the cause in the Portal, no question, the cause gone with the theme) and allowed (the bands move, rest and move again after `kill -9`).
- D-090 writes down the one route every later permission of Round D takes.
- Push 3 proves what 06-59, 06-60 and 06-61 left open, and already the build and the signature of 06-63's now playing reader.

## Task Commits

1. **Task 1 (tracer, TDD): banner, note and button** - `9bbd56aa` (test), `c5fb552a` (feat)
2. **Task 2: the login file and the two answers of macOS** - `fdb10b5e` (test), `8a3623ad` (feat), `c807117f` (test), `758f1cdb` (docs)
3. **Task 3: push 3** - `a85114a5`, `37ad5cf5` (fix), `8f9b2e7b` (test); its record is the commit of this file

After the reviews of 06-61 and 06-62: `6f649956`, `d91fa858`, `0023a078`, `d3a36b82`, `b986a05f`, `31514f2b` (fix).

The commits carry the trailer of the model that wrote them: Claude Sonnet 5.6 for the two fixes of Task 3, Claude Opus 5.6 for `8f9b2e7b`.

## Push 3

Three runs, as many as the plan allows:

| Job | 52053885639 (`c95905f0`) | 53057872477 (`37ad5cf5`) | 53074863886 (`8f9b2e7b`) |
|---|---|---|---|
| check (macos-latest, aarch64) | failure, 106 min (runner lost) | success, 93 min | success, 82 min |
| check (macos-15-intel, x86_64) | failure, 131 min | success, 143 min | success, 100 min |
| check (macos-26-intel, x86_64) | failure, 102 min | failure, 84 min | success, 82 min |
| check (windows-latest, x86_64) | success, 13 min | success, 11 min | success, 14 min |
| check (windows-latest, i686) | success, 14 min | success, 11 min | success, 32 min |
| check (windows-11-arm, aarch64) | success, 13 min | success, 27 min | success, 12 min |
| check (ubuntu-latest, x86_64) | success, 15 min | success, 4 min | success, 8 min |
| check (ubuntu-24.04-arm, aarch64) | success, 4 min | success, 4 min | success, 7 min |
| deny | success, 1 min | failure, 1 min | success, 2 min |
| fmt | success | success | success |

- **52053885639:** `every_data_group_reaches_a_web_theme_on_cef` and `..._on_the_os_web_view` failed on both Intel images with "the service log never showed the sound permission being read", and `every_engine_shares_one_time_base_over_two_displays` with mpv on macos-15-intel. GitHub lost the connection to the macos-latest runner, so that leg said nothing.
- **53057872477:** both fixes held. One new failure on macos-26-intel, `a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level` (peak 0.0203 at 100 and 0.0000 at 30). `deny` was red for RUSTSEC-2026-0724, -0740 and -0741 in zbus and zvariant, which had been published meanwhile; cleared by the quick task 261231-xbv.
- **53074863886:** everything green. No leg lacked a sound output in any run, so no rerun was needed.

### What the last run said

| | macos-latest | macos-15-intel | macos-26-intel |
|---|---|---|---|
| Tap tests | 6 of 6 | 6 of 6 | 6 of 6 |
| `macos audio tests (Round D)` | 9 of 9 | 9 of 9 | 7 of 7 |
| `tap heard peak=` / `deaf_after=` | 0.499 / none | 0.556 / none | 0.496 / none |
| `measurement tap cpu=` / `silent_cpu=` | 25.7 / 2.3 | 8.6 / 1.0 | 9.2 / 1.1 |
| `after a kill the next capture heard=` | true | true | true |
| default output changed | built again after 1405 ms | one device only | one device only |
| `silent rule <engine> own=quiet other=muted back=yes` | cef, webkit, mpv, libvlc, avfoundation | the same five | cef, webkit, mpv |
| `libvlc volume 30 ratio=` | 0.31 | 0.31 | 0.31 |
| CEF and WKWebView at 30 of 100 (ratio) | 0.30 to 0.31 | 0.30 | 0.27 to 0.30 |
| `processes=... read in` | 13, 4 ms | 13, 9 ms | 13, 16 ms |
| `the installed Sucrose.app is the unchanged one` | yes | yes | yes |

On each of the three:

```
macos app: usage texts languages=25 keys=1
macos app: system audio refused state=denied page=silent cause=SystemAudioDenied cleared=yes
macos app: system audio allowed state=granted bands=move audio_cause=none after_kill=move
```

The flags `audio_tap` and `app_rows` are true on all three legs, so no part was left out for the probe's sake. The full record is `target/vlog/06-62-ci.txt` (the same as `06-62-ci-53074863886.txt`), not committed.

### Tests left out on a leg

- **macos-26-intel (the short set for its minutes):** `the_global_volume_reaches_a_theme_with_its_own_properties_on_cef` and `..._on_webview2`, the silent rule with libVLC and the built-in player, and the six two-display and 2x tests of Round C.
- **Both Intel images:** the change of the default output; the image has one device. Proven on macos-latest, with real devices in RM-109.

## Open: the silent page (not a failure of the last run)

In run 53057872477 on macos-26-intel one page with a looped one-second `<audio>` in a frame, on WKWebView, was heard at 100 and not at all at 30, for 17 s and in every new tap. The renderer had handed the page a level of 30. The seven other readings of that test in the three runs of push 3 heard it at about 0.3 of the peak, the last one on the same image.

**The cause is not known and nothing was fixed.** `8f9b2e7b` changes no limit and no product code; the test passed in the next run without a fix, so it can fail again. What it adds answers the open question when it does: whether the page's audio element stopped, whether its process still had a running output, and whether raising the volume brings the sound back (`macos audio: never at ...`, `silent at 30, at 100 again`, `service-pictures/silent-tone-frame.png`).

If it returns: `/gsd-debug` with those lines. RM-130 looks for it on a real Mac.

## What was run and what was only read

- **Run on the hosted Macs:** everything of "Push 3"; the eleven unit tests that Tasks 1 and 2 name passed there on each leg.
- **Run in the cloud container (Linux), for the three commits of Task 3:** `cargo fmt --all --check`, clippy of the workspace, clippy of `sucrose` with all targets for aarch64-apple-darwin, `cargo test -p sucrose`; for the zbus update also the workspace suite and `cargo deny`.
- **Task 3's verify command as the plan writes it:** exit 0.
- **Not seen by this session:** the local logs of Tasks 1 and 2 (`target/vlog/06-62-1.log` to `-5`), which lie on the maintainer's Windows machine.
- **Read, not run:** the record of run 53057872477 for the comparison in MEASUREMENTS.

## Deviations from Plan

**1. [Rule 1 - Bug] The two data group tests asked for a permission their pages never need (`a85114a5`)**
- The review of 06-61 took it that these pages listen (findings 1 and 4, `d91fa858`). They ask for the nine system groups and not for `Audio`, so the service rightly never reads the permission (D-008). The wait and the gate in rust.yml are gone; the two app tests prove the permission. 06-61-SUMMARY.md says so beside both findings.

**2. [Rule 1 - Bug] The two-display looks could begin before the later picture had settled (`37ad5cf5`, files of 06-47 and 06-48)**
- They now begin after the 8 s of before and no sooner than 3 s after the later first picture. No limit changed. The cause was likely and not proven then; in the last run mpv's first picture on macos-15-intel came at 7.39 s again and the looks began at 10.52 s, which the fixed 8 s would have put 0.6 s behind it.

**3. Diagnostics for the silent page (`8f9b2e7b`, files of 06-60 too)**
- Not in the plan. Written because the third run was the last one allowed and the second had not said enough.

**4. Three more rows than the plan names:** RM-131, RM-132 and RM-133 are what the review of 06-61 asked for (findings 6 to 8), RM-130 is the silent page.

**5. The push did not come from the maintainer's machine.** The orchestrator pushed from a cloud session with its own login; the plan's command with `gh auth git-credential` was not used.

**6. The record was written by the orchestrator** and not by an executor, which has no way to the job logs here.

## Issues Encountered

- `.git/gsd-plan-head-before-06-62` does not exist in this clone; `plan_head_before` is the parent of the plan's first commit.
- clippy for the Apple target found two `println!` in `show_the_silent_page` before the push, which Linux does not compile.

## Known Stubs

`NoteLook::Info` is used by tests only until 06-69, which removes the `expect(dead_code)`. The texts are English until the translation plans; `cargo xtask localize --check` lists them as awaited.

## Names later plans rely on

- `settings/row.rs`: `NoteLook { Info, Warning }`, `permission_note(id, look, text, button, window, cx)`, `permission_note_below_banner`; `banner.rs`: `permission_banner`; `general.rs`: `set_permissions`
- Keys `Portal.Permission.SystemAudio.Denied`, `Portal.Permission.Reopen`
- rust.yml: the flag `app_rows`, the steps "Refuse system audio to Sucrose.app (macOS, D-62)" and "macOS app and system audio (Round D)", `--skip _refused_ --skip _allowed_` in "macOS app tests (Round B)", and `SUCROSE_DESKTOP_EVIDENCE` in "macOS audio tests (Round D)"
- `tests/common/mod.rs`: `outputs_running`; `tests/common/macos.rs`: `picture_change`

## Pictures for the maintainer at the end of the round (D-01)

From the artifacts `macos-app-<image>` of run 53074863886, folder `system-audio/`, which GitHub keeps until 2027-04-01 (`gh api repos/Taiizor/Sucrose/actions/runs/53074863886/artifacts`). The orchestrator looked at five of the nine and found the texts whole, the icon and both buttons in place and no banner with the sound allowed.

- `target/macos-ci/53074863886/macos-app-macos-latest/system-audio/system-audio-refused-banner.png`: the Library with the banner
- `target/macos-ci/53074863886/macos-app-macos-latest/system-audio/system-audio-refused-note.png`: the General page with the banner and, in the Sound group, the note
- `target/macos-ci/53074863886/macos-app-macos-latest/system-audio/system-audio-allowed.png`: the Library without a banner
- The same three names under `macos-app-macos-15-intel` and `macos-app-macos-26-intel`

One thing to judge there: on the General page the same sentence stands twice, as the plan has it, once in the banner and once in the note.

## Next

Not proven by any runner:

| What | What would prove it |
|---|---|
| macOS's own question, its words and a person's answer | RM-123, RM-124, RM-128, RM-131, RM-133 |
| The button leads to the right list | RM-125 |
| The switch in System Settings while Sucrose runs | RM-126, RM-127 (then decide about the second look of 06-61) |
| A screen reader | RM-129 |
| macOS 14.2 and 14.3 | RM-132 |
| The silent page | RM-130, or the diagnostics when the test fails again |

Also proven by this run, for 06-63: the now playing reader was compiled for both processors and signed inside Sucrose.app on a hosted Mac; its summary expected that at push 4. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

The record files and the nine pictures exist, the fifteen commits are ancestors of HEAD, the plan's verify command of Task 3 exits 0 and the coverage block classifies without errors. `requirements-completed` stays empty and `REQUIREMENTS.md` is unchanged.

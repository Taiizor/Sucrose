---
phase: 06-m5-macos
plan: 64
subsystem: sysinfo
tags: [macos, rust, mediaremote-adapter, now-playing, perl, data-hub, web-wallpaper, ci]

requires:
  - phase: 06-m5-macos
    provides: "06-63's pinned reader (media-remote/ beside the programs and inside Sucrose.app, D-091), 06-59's own_sound_processes, 06-60's permission rows on the runners, 06-61's permission view for a listening theme, 06-54's d_media_test, d_media_stream, d_media_own, d_media_orphan"
provides:
  - "What plays on a Mac in the legacy media keys: MediaSession::start_following and MediaSession::closed (sucrose-sysinfo, media/adapter.rs)"
  - "Capabilities::media_session; in the data hub the trait Media, Held::Off, start_media and is_own_player"
  - "The commands player play|pause|clear of macos_fixture, tests/macos_media.rs and now_playing_reaches_a_web_theme (none run yet)"
  - "The matrix flag media_session, SUCROSE_TEST_MEDIA and the CI step macOS media session (Round D) (not run yet)"
affects: [06-66, 06-67, 06-69, 06-75]

actuals:
  # chars/4 over the diff of this plan's commits; the files read and the output are not counted.
  tokens: 55800
  tasks: 3
  commits: 6

plan_head_before: afdeed5c36d06db412cb699be94fff94a1390ccf
plan_head_after: 4cda6be54d7c74aeb36217acff35f7911e14063e
commits: 6

tech-stack:
  added: []
  patterns:
    - "A child process is followed over a trait (Way), so its worker is tested on every OS with a fake way and short waits"
    - "The child lies behind one lock with an ended flag: only the worker reaps it, under that lock, and the stopper signals under it"

key-files:
  created:
    - crates/sucrose-sysinfo/src/media/adapter.rs
    - crates/sucrose-sysinfo/tests/macos_media.rs
  modified:
    - crates/sucrose-sysinfo/src/media.rs
    - apps/sucrose/src/data_hub.rs
    - apps/sucrose/tests/portal.rs
    - crates/sucrose-platform/examples/macos_fixture.rs
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_macos.rs
    - crates/sucrose-platform/src/os_windows.rs
    - .github/workflows/rust.yml
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/WINDOWS.md

key-decisions:
  - "The adapter's test is asked a second time before the way counts as closed, as the Accepted D-091 says"
  - "The text of a cover is held without the backslashes of its escaped slashes, so the 16 MiB of a line are the cover's characters"
  - "A TIFF cover is encoded anew as JPEG or PNG, which CEF can draw"
  - "A bundle id dev.sucrose.Sucrose.<more> (the app's helpers) is Sucrose's own too"

requirements-completed: []

coverage:
  - id: D1
    description: "The reader's lines and differences become the legacy media fields: times in the ticks of Windows, the cover within its limits, a foreign line skipped, an endless one dropped"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "crates/sucrose-sysinfo/src/media/adapter.rs: a_stream_of_diffs_gives_the_record_of_the_last_state, the_times_of_a_mac_become_the_ticks_of_windows, a_cover_comes_in_a_later_line_and_fits_the_limit, a_cover_no_page_can_draw_is_made_a_png_or_a_jpeg, a_foreign_line_is_skipped_and_an_endless_one_dropped (Linux)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Nothing waits for perl; a failed test closes the way after a second ask; a reader that ends is started again five times; a player that is gone is nothing playing"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "adapter.rs: a_slow_test_holds_up_neither_a_reading_nor_the_end, a_closed_way_gives_its_reason_and_starts_nothing, a_test_that_fails_once_is_asked_a_second_time, a_reader_that_ends_is_started_again_five_times, a_player_that_is_gone_is_nothing_playing (Linux, fake way)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The hub asks Capabilities::media_session, leaves a closed or missing way until the Audio group is released, says so once, and the spectrum goes on"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose/src/data_hub.rs: a_closed_media_way_is_not_tried_again_until_a_page_asks_anew, the_spectrum_flows_while_the_media_way_is_closed (Linux, fake session)"
        status: pass
    human_judgment: false
  - id: D4
    description: "A wallpaper of Sucrose is never the player (D-64 (8))"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "adapter.rs: our_own_player_is_nothing_playing; data_hub.rs: a_song_of_sucrose_is_known_by_its_app_or_its_process (Linux)"
        status: pass
    human_judgment: true
    rationale: "Only the rule is tested. What macOS names for a page of Sucrose playing was seen by the probe alone (d_media_own); RM-136"
  - id: D5
    description: "The paths of the reader keep spaces and non-English letters, and only orphans of this adapter are chosen"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "adapter.rs: the_arguments_keep_the_spaces_and_letters_of_a_path, only_the_orphans_of_this_adapter_are_ended, the_arguments_of_a_process_are_read_from_what_the_kernel_hands_out (Linux)"
        status: pass
    human_judgment: true
    rationale: "No runner starts the reader from a folder with such letters, and Rosetta is not tried; RM-134 has the folder"
  - id: D6
    description: "perl runs the reader on a Mac: it starts with PATH alone, follows a player, ends with the session, and an orphan is ended at the next start"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "crates/sucrose-sysinfo/tests/macos_media.rs: the_reader_follows_a_player_and_ends_with_the_session, an_unusable_reader_is_reported_once_and_the_page_keeps_its_defaults"
        status: unknown
    human_judgment: true
    rationale: "Not run: this code is compiled by the lint alone until push 4 (06-66)"
  - id: D7
    description: "A web theme on macOS shows the song and its cover, also after the service was killed, and no reader stays after SIGTERM"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#now_playing_reaches_a_web_theme; rust.yml step macOS media session (Round D)"
        status: unknown
    human_judgment: true
    rationale: "Not run before push 4"
  - id: D8
    description: "Music, Spotify, Safari, the entry of the test command, a web wallpaper as the only player and a Force Quit on a person's Mac"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "A runner has none of these: RM-134 to RM-137"

duration: 40min
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 64: Now playing on macOS Summary

**A theme on macOS is now given the title, artist, album, times, state, player and cover of what plays, read through mediaremote-adapter by macOS's own perl, or the "nothing playing" values where that way is closed. No Mac has run any of it yet.**

## Performance

- **Duration:** about 40 min
- **Started:** about 2027-01-01T04:20Z
- **Completed:** 2027-01-01
- **Tasks:** 3 of 3
- **Files:** 14 (2 new)

## Accomplishments

- `media/adapter.rs`: the lines of the reader become the record Windows builds, so a page gets the same 23 keys. A worker of its own runs `test` and `stream`; nothing waits for it. Only those two commands are used.
- `PerlWay` (macOS): `/usr/bin/perl` with `PATH=/usr/bin:/bin` as its only variable, no input, errors to nowhere. SIGTERM first, SIGKILL 5 s later, the test client too; orphans of a killed service are ended before the next test.
- The hub leaves a closed way until the Audio group is released, and never reports a wallpaper of Sucrose as the player.
- For the runners: a player of the tests' own (`macos_fixture`, `MPNowPlayingInfoCenter`, no sound), two tests of the reader, one page test, one CI step and the flag `media_session` (true on the three legs, as `d_media_test` says).

## Task Commits

1. **Task 1** (tracer, TDD): `5c9d5692` (test), `7e737963` (feat)
2. **Task 2:** `fba994b0` (test)
3. **Task 3** (TDD): `a1f4b116` (test), `b0d8c4f1` (fix, the second ask of D-091), `4cda6be5` (feat)

Tracer: the plan's verify of Task 1 passed on the tree that was committed as `7e737963`, before Task 2 began.

Failing first: 12 of the new tests of Task 1 failed at their assertions against an empty skeleton. The slow-test one passed there, and also passed a mutation of the code, because it dropped the session before the worker had entered `test`; it now waits for that, and the same mutation fails it. The three hub tests of Task 3 and the two tests of the second ask failed at their assertions before the code. The tests of Task 2 are macOS only and were never run, so they have no failing run.

## What was run

- **Linux (this container):** `cargo test --workspace --locked` (4848 passed, 0 failed); the verify commands of the three tasks with exit 0, their Docker parts as native `cargo clippy` calls (3, 4 and 5 `Finished` lines, rustc 1.100.1).
- **Lint of all systems** (`checks/lint.sh`: rustfmt, clippy for Linux, both Apple targets and Windows): clean on the code of the last commit.
- **`bash -n`** over the script of the new CI step, and a YAML load of `rust.yml`.
- **Read, not run:** the pinned adapter's sources (archive downloaded from GitHub, SHA256 as in `engines.toml`); the log of run 53074863886 for where 06-63 places the reader.
- **Not run:** anything on a Mac or on Windows. Windows- and test-only code of the new module runs first in CI at the next push.

## Unproven until push 4 (06-66)

Compiled by the lint alone: `PerlWay`, the fixture's `player` commands, `tests/macos_media.rs`, the page test and the hub's closure over `own_sound_processes`. In particular:

- **The cleared environment.** The probe ran the reader with the shell's whole environment; the service gives it `PATH` alone, without `HOME`. The test client and the framework have never run so.
- **The fixture as a player.** That macOS reports it, takes its artwork and tells of pause and clear is expected from the probe's `title=Probe` and the adapter's sources, not seen. The string of `MediaType` is printed by the test.
- **Signals and reaping:** that `stream` and `test` end on SIGTERM, that the SIGKILL path reaps, that `KERN_PROCARGS2` gives the arguments as the parser reads them.
- **macos-26-intel:** `test` answered 4 once in the probe. It is asked twice now; two such answers in a row fail the leg's media tests.
- **A SIGTERM that comes within the first moments of perl** is taken by the adapter's own handler and does nothing; the worker kills perl 5 s later. Where the service itself ends in that window, the reader stays until the next song or the next start.
- **Other steps start perl now too:** every macOS test with a listening theme, as the audio tests and the app tests. `bundle_processes` counts only `Contents/MacOS`, so perl and the test client are not seen there as processes of the app.

## Decisions Made

See `key-decisions`. No new entry in docs/DECISIONS.md: D-091 already holds the second ask.

## Deviations from Plan

**1. [Decision D-091] `test` is asked twice.** The plan says "no second try until a page asks anew". The Accepted D-091 (06-63, from `d_media_test` on macos-26-intel) says it is asked a second time before the way counts as closed, and CLAUDE.md holds Accepted entries. Both stand now: two asks, then closed, and no further try until a page asks anew. `b0d8c4f1`.

**2. [Rule 1 - Bug] The line limit counted the escapes of a cover.** macOS writes each slash of the base64 text as `\/`, so a cover just over 8 MiB with many slashes dropped its whole line, and one below it could too. The text is held unescaped. `7e737963`.

**3. [Rule 2 - Missing critical step] A TIFF cover is encoded anew.** Some players give TIFF, which CEF cannot draw, and art that fits the limit goes out as it is. Windows is unchanged. `7e737963`.

**4. [Rule 2] The app's helpers are Sucrose's own.** The plan names `dev.sucrose.Sucrose`; the CEF helper is `dev.sucrose.Sucrose.helper`. An id with that prefix and a dot is own (D-64 (8)). `4cda6be5`.

**5. Small additions.** Tests for the TIFF cover, the second ask and the parser of a process's arguments; the fake of the slow test also returns success when asked to end; a player's process is looked for when a line is stored too, not only every 2 s; the closing session's empty cover is kept for the page (`last_cover`); the CI step also leaves the page test out, with a line, when the permission step did not succeed; RM-134 also tries a folder with a space and a letter such as `ü`.

**6. Files outside `files_modified`:** `docs/ARCHITECTURE.md` (a new child process of the service) and `.planning/WINDOWS.md` (one `unrun-verify` entry for the macOS tests).

## Issues Encountered

- Clippy's `type_complexity` on the closure type: named `IsOwn`.

## Known Stubs

None.

## User Setup Required

None.

## Names later plans rely on

- `sucrose-sysinfo`: `MediaSession::start_following(program, is_own)`, `MediaSession::closed`; `MediaSession::start` is Windows only now
- `sucrose-platform`: `Capabilities::media_session`
- rust.yml: the step "macOS media session (Round D)", the flag `media_session`, `SUCROSE_TEST_MEDIA`, `target/macos-app/media.log`; its last line is `macos media session (Round D): <n> of <n> passed, none skipped`
- Log lines: `media session followed` (on macOS from the worker, after `test`), `the media session is not available`
- The run prints `macos media: ...` lines: `orphan ended`, `own player`, `playing`, `cover format=`, `paused`, `cleared`, `killed`, `ended`, `unusable`, `closed`, `page playing`, `page restarted ... reader_of_the_killed_service_ended_by_itself=`, `page ended`
- For 06-67: `now_playing_reaches_a_web_theme` kills the service last, so a measurement of a running reader goes before that

## Next

06-65, then push 4 in 06-66. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: `media/adapter.rs`, `tests/macos_media.rs` and this summary found.
- Commits: `5c9d5692`, `7e737963`, `fba994b0`, `a1f4b116`, `b0d8c4f1`, `4cda6be5` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` gives no errors (8 deliverables).

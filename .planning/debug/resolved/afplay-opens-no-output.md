---
status: closed
trigger: "Two tests that play a tone with afplay failed in CI run 53119116036 (06-66-SUMMARY): the_sounding_processes_of_this_mac_are_read_without_a_permission on macos-26-intel and system_audio_allowed_moves_the_page_with_the_sound_of_the_mac on macos-latest"
created: 2027-01-01T11:30:00.000Z
updated: 2027-01-01T13:40:16.000Z
---

## Current Focus

bug_class: Heisenbug of the image (each test failed once in 14 readings)
hypothesis: LIKELY, not proven for the second test: afplay starts and never opens its output, so there is nothing to hear
test: each test now makes sure that Core Audio names the player with a running output before it asks Sucrose anything, and shows the player's threads when it does not
expecting: the tests pass; a line "opened no output within 10 s" with the threads of afplay when it happens again
next_action: "none; the line tells more when it comes back"

## Symptoms

expected: a tone of afplay is listed as running output within seconds, and the page's bands move with it
actual: no running output after 10 s (12 processes, 0 running), and a page with zeros for 120 s after the second start of Sucrose
reproduction: CI only
started: first seen in run 53119116036

## Eliminated

- hypothesis: Sucrose's tap was deaf (macos-latest)
  evidence: a tap that hears zeros while a program has a running output is built again after 2 s and then after 5, 10 and 20 s, and each build logs "the sound of the Mac is tapped"; the log has one such line for the second start. So Core Audio named no playing program in 120 s
- hypothesis: the aggregate device of the killed service kept the player from starting
  evidence: no Sucrose ran and none had run in the test on macos-26-intel, which shows the same

## Resolution

root_cause: not known; outside Sucrose. The tests took a started afplay for a playing one.
fix: 05685c2f. common::macos::Tone::heard starts up to three players and ends with the first that plays; the reader test does the same with the reader under test. The refused test uses it too, because a page that stays silent proves a refusal only while a tone plays.
verification: run 53134326449: the tests passed on the three macOS legs and every first player played, so what keeps afplay from playing was not seen again and stays unknown.
files_changed: [apps/sucrose/tests/common/macos.rs, apps/sucrose/tests/macos_app.rs, apps/sucrose/tests/portal.rs, crates/sucrose-platform/tests/macos_reads.rs]

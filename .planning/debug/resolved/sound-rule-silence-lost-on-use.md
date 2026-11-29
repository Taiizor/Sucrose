---
status: resolved
trigger: "ikinci hatayı da düzelt (fix the second sound bug found in debug session engine-volume-ignored-on-empty-start before the 04-71 maintainer run)"
created: 2026-11-29T18:44:51.256Z
updated: 2026-11-29T20:25:00Z
---

## Current Focus
<!-- OVERWRITE on each update - always reflects NOW -->

hypothesis: confirmed and fixed (e5753ca1): adopt_job, load_slot and load_source handed renderers and assignments job.settings (the saved volume) instead of heard()
test: regression unit test, four hand mutants, six ignored sound and volume tests, cargo xtask ci; the maintainer's 04-71 step V2b
expecting: nothing open
next_action: none; resolved
bug_class: Bohrbug (deterministic: the probe shows it on every run, no timing involved)
reasoning_checkpoint:
  hypothesis: "Fleet::adopt_job, Fleet::load_slot and Fleet::load_source copy job.settings (the saved Engine Volume) into assignments and LoadSource messages instead of heard(), so while a sound rule silences a Use hands renderers the saved volume and no later message corrects it"
  confirming_evidence:
    - "probe: heard()=0, LoadSource { volume: 50 } sent after SetVolume(0), assignment 50"
    - "regression test on HEAD 6c0e50ee: assignments [50, 50] instead of [0, 0] right after a silenced in-place Use"
    - "code read: spawn and elect already use heard(); only these three writers bypass it"
  falsification_test: "the regression test still seeing 50 in a LoadSource or an assignment while silenced after all three writers go through heard(); or a silenced wallpaper audible after a Use in the ignored runs"
  fix_rationale: "one Fleet helper gives the playback settings a renderer gets for a job (the job's, at heard()); every writer uses it, so no path can hand a renderer the unsilenced volume; the jobs keep the saved volume as 04-68 intends"
  blind_spots: "the real mpv in-place Use under the desktop rule is not run by any ignored test (no test turns VolumeDesktop on); the renderer side (render.rs) is unchanged and trusted to apply what it is sent"
  candidate_causes:
    - "code: the three writers bypass heard() (confirmed)"
    - "code, renderer side: render.rs keeping its own pre-silence volume (eliminated: it stores whatever SetVolume or LoadSource carries; the wrong value arrives from the service)"
    - "config/data: the jobs built by job_for carry Engine.WallpaperVolume, the saved value (by design, not a cause: they must keep it for when the rule lets go)"
  and_gate: "yes, two conditions: a rule silencing (heard()=0) AND a Use or restart through those writers; one code defect, the rule state is only the trigger"
tdd_checkpoint: null

## Symptoms
<!-- Written during gathering, then immutable -->

expected: while "Play sound only when focused on the desktop" or "Play sound only when all applications are silent" silences the wallpapers, a wallpaper started or loaded by a Use (or a restart) is silent too
actual: a throwaway probe (debug session engine-volume-ignored-on-empty-start, Evidence 2026-11-29T18:27:57Z): heard()=0, but the renderer was sent LoadSource { settings.volume: 50 } after SetVolume(0) and the assignment holds 50; nothing sends SetVolume(0) again until the rules' answer changes
errors: none logged; the wallpaper is audible although the rule says silent
reproduction: VolumeDesktop on, Use a video theme from the Portal (the Portal has focus): the video plays aloud
started: 04-68 (commit 3f52c2fc), the sound rules

## Eliminated

- hypothesis: the renderer (render.rs) keeps a volume of its own from before the rule silenced
  evidence: render.rs stores whatever SetVolume or LoadSource carries (sync.volume) and applies it; the probe shows the service itself sends LoadSource { volume: 50 }
  timestamp: 2026-11-29T18:46:00Z

## Evidence

- timestamp: 2026-11-29T18:46:00Z
  checked: every place in apps/sucrose/src/service.rs that writes PlaybackSettings into an assignment or a renderer message (rg "settings: job", "assignment.settings", "LoadSource {", ".assignment(")
  found: |
    - Fleet::adopt_job: assignment.settings = job.settings (the saved volume). Reached by load_source, restart_with, retarget (Per display Use, replace_theme), start_target, and handle_use's Start path.
    - Fleet::load_slot and Fleet::load_source: LoadSource { settings: job.settings } (the saved volume).
    - Fleet::spawn: job.assignment(..) then settings.volume = heard(): right.
    - Fleet::set_sound and elect (role_changes SetVolume(heard())): right.
    - accept-thread Hello catch-up: LoadSource { settings: current.settings } from the assignment: right once the assignment is.
    - apply_live/put_live: never touch the volume.
    - The jobs keep the saved volume by design (04-68: the rule never overwrites the user's volume).
  implication: three writers bypass heard(): adopt_job, load_slot, load_source. In place (mpv to mpv, D-26) the master hears the saved volume at once and nothing corrects it. On the Restart path the renderer comes back with the saved volume in its assignment and starts as a muted follower; the election at its first frame sends SetRole(Master) then SetVolume(heard()), so it is corrected, but a web page is unmuted at the assignment's volume between the two messages.


- timestamp: 2026-11-29T18:47:05Z
  checked: new test a_use_while_a_sound_rule_silences_hands_the_renderers_and_their_assignments_zero on HEAD 6c0e50ee (no fix)
  found: FAILED at the first check: assignments [50, 50] instead of [0, 0] after a silenced in-place Use
  implication: red at the root

- timestamp: 2026-11-29T18:47:38Z
  checked: fix (Fleet::playback_for = job.settings at heard(); used by adopt_job, load_slot, load_source and spawn); cargo test -p sucrose --bin sucrose
  found: 649 passed, 0 failed, 2 ignored. load_source_keeps_the_playback_settings_of_the_new_job_in_the_assignments was changed: it asserted that a job volume of 12 reaches the assignment past a Fleet volume of 100, which is the bypass this fix removes; it now checks looping and stretch reach the assignment with the volume heard() allows
  implication: green; the one changed assertion encoded the defect

- timestamp: 2026-11-29T18:48:14Z
  checked: hand mutation, one writer at a time put back to job.settings (adopt_job, load_slot, load_source) and playback_for using self.volume instead of heard()
  found: the regression test failed for each of the four mutants
  implication: every writer is guarded by the test, not just the first one it reaches

- timestamp: 2026-11-29T18:49:14Z
  checked: ignored tests alone with --ignored --exact --test-threads=1: the_global_volume_reaches_a_theme_with_its_own_properties_on_cef and _on_webview2, a_volume_change_reaches_the_running_wallpaper (CEF and mpv parts), the_silent_rule_mutes_while_another_application_plays, the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions_on_cef and _on_webview2
  found: all six passed. The silent-rule test took its full path this time (nothing else played on the desktop): "sound rules muted=true reason=silent volume=0" while the second service played, "sound rules muted=false volume=100" about 1 s after it stopped
  implication: no regression on the engines; the unmute after another application stops, unobserved in 04-68, was seen with a real source

- timestamp: 2026-11-29T18:51:36Z
  checked: cargo xtask ci, output written to a scratch file
  found: exit 0; fmt --check, clippy -D warnings and test --workspace all passed (59 test binaries ok)
  implication: no gate fails

- timestamp: 2026-11-29T18:52:00Z
  checked: docs/FEATURES.md rows "Global volume", "Sound only when the desktop is focused" and "Sound only when other apps are silent"; docs/ARCHITECTURE.md
  found: the desktop row says every wallpaper is silent (exactly 0) unless the desktop has the focus, and the Global volume row says renderers that start or restart begin with the volume the sound rules allow; both were false after a Use while a rule silenced and are true with the fix. The silent-apps row makes no claim the bug broke beyond the same "silences every wallpaper". ARCHITECTURE says nothing about the fleet's volume
  implication: no doc sentence needs to change

- timestamp: 2026-11-29T20:20:00Z
  checked: the maintainer's 04-71 run, step V2b (relayed by the coordinator): "Play sound only when focused on the desktop" on, Use of "Sucrose fixture: tone" from the Portal
  found: the wallpaper started silent and the sound came on a desktop click; the maintainer replied "v2 ok"
  implication: confirmed fixed end to end on the maintainer's desktop. The theme is a Web fixture, so the run covered the Use of a web theme under the desktop rule; the mpv in-place path (load_source / load_slot) is proven by the regression test and the hand mutants only

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: three Fleet writers in apps/sucrose/src/service.rs copied job.settings, whose volume is the saved Engine Volume, instead of the volume the sound rules allow (heard()): adopt_job into the assignments (reached by every Use, the Restart transition, engine changes and Per display retargets), and load_slot and load_source into LoadSource. While VolumeDesktop or VolumeSilent silenced the wallpapers, a Use that loads in place (mpv, D-26) made the master play at the saved volume and nothing sent SetVolume(0) again until the rules' answer changed; a restarted renderer came back with the saved volume in its assignment until the election's SetVolume(heard()).
fix: Fleet::playback_for(job) gives the job's playback settings at heard(); adopt_job, load_slot, load_source and spawn use it. The jobs keep the saved volume (04-68). Regression test service::tests::a_use_while_a_sound_rule_silences_hands_the_renderers_and_their_assignments_zero; load_source_keeps_the_playback_settings_of_the_new_job_in_the_assignments now checks looping and stretch instead of a job volume that bypassed the fleet.
verification:
  target_test:          { result: pass }
  mutation_check:       { result: pass, reason_if_skipped: "no Stryker for Rust; four hand mutants instead (adopt_job, load_slot, load_source, playback_for volume)", mutant_killed: true }
  no_op_deletion:       { result: pass, deletion_justified_by_rca: true }
  adjacent_tests:       { result: pass, suites_run: ["cargo test -p sucrose --bin sucrose", "six ignored sound and volume portal tests", "cargo xtask ci"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  oracle_type:          specified (PLAY-03, PLAY-04: every wallpaper is silent, volume exactly 0, while a sound rule holds)
  boundary_neighbors:   "silenced (0) and after the rule lets go (50); in place, Per display load_slot and Restart"
  guardrail_verdict:    accepted
files_changed: [apps/sucrose/src/service.rs]
human_verification: confirmed by the maintainer in the 04-71 run (V2b, "v2 ok", 2026-11-29)
docs: no FEATURES or ARCHITECTURE sentence changes (see the last Evidence entry)
blind_spot: no ignored test turns VolumeDesktop on and Uses an mpv theme in place; the maintainer's 04-71 listen is the end-to-end check
note: not fixed, not in scope: the accept thread's Hello catch-up sends a LoadSource whenever the assignment's settings differ from the Assign just sent; a volume change in that window (microseconds) reloads the source in place instead of sending only SetVolume. Pre-existing since 04-68, no symptom seen

## Prevention

whys:
  - branch: code
    why_1: "a Use while a rule silenced handed renderers the saved volume: adopt_job, load_slot and load_source copied job.settings whole"
    why_2: "PlaybackSettings carries the volume with loop, stretch, decoding and pause, so copying a job's settings copies its unsilenced volume too"
    why_3: "04-68 put the silence into the Fleet and changed the writers it added or touched (set_sound, spawn, elect) but not the older Use writers from 03-09, which were correct before a volume could differ from the job's"
    why_4: "the volume a renderer gets had two sources of the same type and field (the job's saved value, the fleet's heard()) and no single function a writer had to go through"
    actionable: "one helper, Fleet::playback_for, is what every assignment and LoadSource takes"
  - branch: test
    why_1: "04-68's unit test changed the volume and the silence through set_sound only, never a Use while silenced"
    why_2: "an older test (load_source_keeps_the_playback_settings_of_the_new_job_in_the_assignments) asserted that a job's volume reaches the assignment past the fleet, so the bypass looked like intended behavior"
    why_3: "no ignored desktop test Uses a theme while a sound rule holds; the silent-rule test Uses before the rule silences, which goes through spawn (already right)"
    actionable: "the regression test covers in-place, Per display load_slot, the rule letting go and Restart; the old test now checks the other settings"
why_not_caught: "review and the 04-68 unit tests checked set_sound but did not enumerate every writer of PlaybackSettings; one existing test encoded the bypass; no desktop test Uses a theme while a rule silences"
recurrence_guard: "apps/sucrose/src/service.rs service::tests::a_use_while_a_sound_rule_silences_hands_the_renderers_and_their_assignments_zero (passes; fails for each of four mutants: adopt_job, load_slot, load_source put back to job.settings, playback_for at self.volume); Fleet::playback_for as the one writer of a renderer's playback settings; KB pattern: when a fleet-wide modifier (silence, a pause level) changes what a renderer must get, grep every 'settings: job.settings', 'assignment.settings =' and 'LoadSource {' and route them through one helper"

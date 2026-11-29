---
status: awaiting_human_verify
trigger: "ses hatasını testten önce düzelt (fix the Engine Volume bug found by 04-71 U3 before the maintainer run)"
created: 2026-11-29T18:22:43.791Z
updated: 2026-11-29T18:37:00Z
---

## Current Focus
<!-- OVERWRITE on each update - always reflects NOW -->

hypothesis: confirmed: Fleet::new derived the Engine Volume from the starting job and fell back to 100 with no job
test: unit test red with the old fallback, green with the fix; both ignored global-volume tests pass; cargo xtask ci exit 0
expecting: the maintainer's 04-71 run hears the saved Engine Volume on the first Use after a start with nothing selected
next_action: maintainer confirms in the 04-71 run, then archive to resolved/ and append the knowledge base entry
bug_class: Bohrbug (deterministic: 3 of 3 CEF runs in 04-71 U3, 1 of 1 on HEAD here)
reasoning_checkpoint:
  hypothesis: "Fleet::new derives the Engine Volume from the starting job and falls back to 100 without one; spawn and elect then overwrite the used job's volume with that 100"
  confirming_evidence:
    - "ignored CEF test fails on HEAD with settings loaded volume=50 and no audio level applied on the master"
    - "unit test with Fleet::new(None, saved) and the old logic: assignment volume 100 instead of 0"
  falsification_test: "the unit test or the two ignored tests still showing 100 after Fleet.volume comes from the saved settings"
  fix_rationale: "the saved settings are the single source of the volume; Fleet::new takes it as a required argument, so a start without a job cannot invent one"
  blind_spots: "the run() wiring itself is only covered by the ignored desktop tests; a Use while a sound rule silences is a different path (see Evidence, follow-up bug)"
  candidate_causes:
    - "code: Fleet::new's fallback of 100 (confirmed)"
    - "data/config: Engine.WallpaperVolume not read from the settings (eliminated: the service log shows volume=50)"
    - "environment: Windows' remembered per-executable session volume or the CEF engine (eliminated: the unit test fails with no engine and no OS audio)"
  and_gate: "no: one code defect; 'no job at the start' and 'saved volume below 100' are only the trigger conditions"
tdd_checkpoint: null

## Symptoms
<!-- Written during gathering, then immutable -->

expected: the saved Engine Volume (Engine.WallpaperVolume) applies to every wallpaper, also when the service starts with nothing selected and a theme is used later
actual: after a start with no job the wallpaper plays at 100 until the Engine Volume slider is moved; the master is told SetVolume(100) while the saved volume is 50
errors: ignored tests the_global_volume_reaches_a_theme_with_its_own_properties_on_cef and _on_webview2 fail (reproduced three times on CEF by 04-71 U3)
reproduction: cargo test -p sucrose --test portal the_global_volume_reaches_a_theme_with_its_own_properties -- --ignored --test-threads=1
started: introduced by 04-68 (commit 3f52c2fc, "the Engine Volume and the two sound rules reach every wallpaper")

## Eliminated

- hypothesis: Engine.WallpaperVolume is not read from the scratch settings (data/config)
  evidence: the red run's Service log says "settings loaded outcome=Loaded volume=50"
  timestamp: 2026-11-29T18:26:33Z

- hypothesis: the CEF engine or Windows' remembered session volume (environment)
  evidence: the unit test fails on the Fleet alone, with no engine, no renderer process and no audio session
  timestamp: 2026-11-29T18:26:26Z

## Evidence

- timestamp: 2026-11-29T18:25:53Z
  checked: ignored test the_global_volume_reaches_a_theme_with_its_own_properties_on_cef on HEAD fa9c96c3, before any change
  found: FAILED after 30 s. Service log "settings loaded outcome=Loaded volume=50", then "theme used kind=Some(Web) started=2"; the master logs "role role=Master" and "page muted muted=false" with no "audio level applied" (a volume of 100 sets nothing).
  implication: reproduced. The saved value is read correctly, so the data/config path is not the cause.

- timestamp: 2026-11-29T18:26:26Z
  checked: new unit test a_fleet_started_without_a_job_gives_the_theme_used_later_the_saved_volume with the new Fleet::new parameter passed in but the old volume logic left in place
  found: FAILED at the assignment volume, left 100 right 0
  implication: red at the root: the assignment of the first used theme carries the Fleet's 100, not the job's or the saved volume.

- timestamp: 2026-11-29T18:24:00Z
  checked: apps/sucrose/src/service.rs Fleet::new, run, Fleet::spawn, Fleet::set_sound, Fleet::elect
  found: Fleet::new takes the volume from the starting job (`volume = job.settings.volume`) and falls back to 100 when there is no job. run passes plan.job (None when nothing is selected or the selected theme is refused). The only later writer of Fleet.volume is set_sound(Some(..)), reached only by SettingChange::WallpaperVolume. spawn overwrites the assignment volume with self.heard() and elect sends SetVolume(self.heard()).
  implication: after a start with no job the saved Engine Volume carried by the used job is overwritten with 100 for every new renderer and sent to the master; matches the symptom exactly. Same path when the selected theme is refused but other themes of the display assignments play.

- timestamp: 2026-11-29T18:26:53Z
  checked: fix applied (Fleet::new(job, volume, ..); run passes host.settings().engine.volume); cargo test -p sucrose --bin sucrose
  found: 648 passed, 0 failed, 2 ignored, including the new test (saved 0 and 50)
  implication: green at the root; no neighbour broke

- timestamp: 2026-11-29T18:27:28Z
  checked: the_global_volume_reaches_a_theme_with_its_own_properties_on_cef and _on_webview2, each alone with --ignored --exact --test-threads=1
  found: both ok (17.3 s and 5.3 s); each printed engine started engine="Cef" / engine="WebView2" twice per part, so neither was skipped
  implication: the end-to-end symptom is gone on both web engines; the run() wiring is right

- timestamp: 2026-11-29T18:32:14Z
  checked: cargo xtask ci (fmt --check, clippy -D warnings, test --workspace)
  found: exit 0 (log: scratchpad xtask-ci.log). A first run a few minutes earlier exited 1 with the tail of its output lost by the shell tool's capture limit; its output stopped at the start of sucrose-core tests/library.rs, after every sucrose test binary had passed. Not reproduced: the second full run, 4 of 4 runs of the portal tests and 3 of 3 runs of the library tests passed.
  implication: no gate fails on the fix; the first failure is an unexplained transient outside the changed crate (likely the freshly linked test binary, not confirmed)

- timestamp: 2026-11-29T18:27:57Z
  checked: throwaway probe test (removed again, not committed): recording_fleet, set_sound(Some(50), Some(Silence::Desktop)), then a Use that loads in place (put_everywhere + load_source, the D-26 mpv path)
  found: heard()=0, but the renderer was sent LoadSource { settings.volume: 50 } after SetVolume(0) and the assignment holds 50; nothing sends SetVolume(0) again until the rules' answer changes
  implication: a SEPARATE bug, not fixed here (outside the asked scope): while a sound rule silences, a Use (load_source, load_slot, adopt_job; also the Restart path's new assignment until a master election) hands renderers the saved volume instead of heard(), so the wallpaper is audible although VolumeDesktop or VolumeSilent says silent. Realistic in 04-71: with VolumeDesktop on, a Use from the Portal (the Portal has focus) plays the video aloud. FEATURES row "Sound only when the desktop is focused" is not true in that case.

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: Fleet::new (apps/sucrose/src/service.rs) took the Engine Volume from the job the service started with and fell back to 100 when there was none (nothing selected, or the selected theme refused). Fleet.volume is what spawn puts into every new assignment and what elect sends to a promoted master (SetVolume(heard())), and only a SettingChange::WallpaperVolume rewrote it, so the first used wallpaper played at 100 until the slider moved.
fix: Fleet::new takes the saved Engine Volume as a required argument and no longer reads it from the job; run passes host.settings().engine.volume. Regression test service::tests::a_fleet_started_without_a_job_gives_the_theme_used_later_the_saved_volume (saved 0 and 50).
verification:
  target_test:          { result: pass }
  mutation_check:       { result: skipped, reason_if_skipped: "Stryker is JavaScript only and no Rust mutation tool is set up; the hand mutant 'fallback 100' (the old logic with the new argument ignored) was killed by the driving test", mutant_killed: true }
  no_op_deletion:       { result: pass, deletion_justified_by_rca: true }
  adjacent_tests:       { result: pass, suites_run: ["cargo test -p sucrose --bin sucrose", "cargo test -p sucrose --test portal (4 runs)", "cargo xtask ci"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  ignored_tests:        { cef: pass, webview2: pass, before_fix_cef: fail }
  oracle_type:          specified (PLAY-02: the saved Engine Volume applies to every wallpaper)
  guardrail_verdict:    accepted
files_changed: [apps/sucrose/src/service.rs]
docs: no FEATURES or ARCHITECTURE sentence changes; the Global volume row ("renderers that start or restart begin with the volume the sound rules allow") is true again

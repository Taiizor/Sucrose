---
status: resolved
trigger: "ses hatasını testten önce düzelt (fix the Engine Volume bug found by 04-71 U3 before the maintainer run)"
created: 2026-11-29T18:22:43.791Z
updated: 2026-11-29T20:35:00Z
---

## Current Focus
<!-- OVERWRITE on each update - always reflects NOW -->

hypothesis: confirmed and fixed (844f02cc): Fleet::new derived the Engine Volume from the starting job and fell back to 100 with no job
test: regression unit test red with the old fallback and green with the fix; the ignored real-engine global-volume tests on CEF and WebView2; cargo xtask ci
expecting: nothing open
next_action: none; resolved on its automated evidence (the scenario was not checked by hand)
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
  implication: (fixed later in debug session sound-rule-silence-lost-on-use, commit e5753ca1) a SEPARATE bug, not fixed here (outside the asked scope): while a sound rule silences, a Use (load_source, load_slot, adopt_job; also the Restart path's new assignment until a master election) hands renderers the saved volume instead of heard(), so the wallpaper is audible although VolumeDesktop or VolumeSilent says silent. Realistic in 04-71: with VolumeDesktop on, a Use from the Portal (the Portal has focus) plays the video aloud. FEATURES row "Sound only when the desktop is focused" is not true in that case.

- timestamp: 2026-11-29T18:49:14Z
  checked: the two ignored global-volume tests again, after the second fix (e5753ca1, which also routes spawn's assignment through Fleet::playback_for)
  found: both ok (CEF 12.4 s, WebView2 5.3 s), each with engine started lines on both slots
  implication: the fix holds with the later change on top

- timestamp: 2026-11-29T20:33:29Z
  checked: the regression test alone on HEAD 195b5be1
  found: ok
  implication: the recurrence guard exists and passes

- timestamp: 2026-11-29T20:33:00Z
  checked: the maintainer's decision, relayed by the coordinator; the 04-71 run did not include this scenario (start with nothing selected, saved volume below 100)
  found: the maintainer replied verbatim "sen kanıtla kapatabiliyorsan kapat" ("if you can close it with the evidence, close it")
  implication: closed on automated evidence: the unit test (red with the old fallback, green with the fix), the CEF ignored test that failed before 844f02cc (1 of 1 here on fa9c96c3, 3 of 3 in 04-71 U3) and passes after, the WebView2 ignored test that the 04-71 report lists as failing before (not re-run here before the fix) and that passes after, and cargo xtask ci exit 0. The scenario was not checked by hand or by ear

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
human_verification: not checked by hand; closed on automated evidence at the maintainer's word, verbatim "sen kanıtla kapatabiliyorsan kapat" (2026-11-29)
files_changed: [apps/sucrose/src/service.rs]
docs: no FEATURES or ARCHITECTURE sentence changes; the Global volume row ("renderers that start or restart begin with the volume the sound rules allow") is true again

## Prevention

whys:
  - branch: code
    why_1: "after a start with no job the first used wallpaper played at 100: Fleet.volume was 100"
    why_2: "Fleet::new took the volume from the starting job and had no other source, so with no job it invented the legacy default"
    why_3: "04-68 added Fleet.volume next to the job's own copy and seeded it from the one value Fleet::new already had, the job; the settings host, which holds the saved value, was not passed in"
    actionable: "Fleet::new takes the saved Engine Volume as a required argument: a caller cannot build a fleet without saying where the volume comes from"
  - branch: test
    why_1: "the 04-68 unit tests built every fleet with a job (fleet_with_a_job), whose default volume is 100, so the fallback and the saved value always agreed"
    why_2: "the ignored global-volume tests start with nothing selected and do catch it, but they run only on purpose (plan 67 ran them before 04-68 changed Fleet::new)"
    actionable: "a unit test with no job and a saved volume of 0 and 50; the ignored tests are named in the 04-71 plan's U3"
why_not_caught: "the 04-68 unit tests only built fleets with a job at volume 100; the ignored desktop tests that start empty were not re-run after 04-68 (they first ran again in 04-71 U3); review did not ask where Fleet.volume comes from without a job"
recurrence_guard: "apps/sucrose/src/service.rs service::tests::a_fleet_started_without_a_job_gives_the_theme_used_later_the_saved_volume (fails with the 100 fallback); the required volume argument of Fleet::new (the compiler stops a caller that does not pass one); ignored tests the_global_volume_reaches_a_theme_with_its_own_properties_on_cef and _on_webview2; KB pattern: state seeded from an optional startup object needs its own source for the empty case, test the start with nothing selected"

## Post-resolution check (maintainer, 2026-11-29, after the session was closed)

- Scratch data target/vol-check (no theme selected, no display assignment, Engine.WallpaperVolume 60, every rule Resume), release build 9fffcc24, Portal with focus.
- Maintainer (verbatim): "ilk açılıştaki yani 60 seviyesindeki ses 100e çekip tekrar 60 yapıncaki sesden daha az geliyor" (EN: "the sound at the first start, at level 60, is quieter than after moving to 100 and back to 60"). A first try at 30 was inaudible ("temayı seçtiğim anda hiç ses çıkmadı. ses seviyesini 100 yapınca duyulmaya başladı"; the tone fixture is quiet and mpv's volume curve is cubic).
- Renderer log: "volume changed volume=60" at the master election, then 100 and 60 from the slider; the first Use does not get 100, so this session's fix holds.
- The quieter first start is the separate 04-71 defect V1/V4 (first-start level low until the slider moves), for its own /gsd-debug session; logs kept in target/vol-check-logs.

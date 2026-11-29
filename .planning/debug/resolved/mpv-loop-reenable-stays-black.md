---
status: resolved
trigger: "V5 (04-71): mpv'de video sonda durduktan sonra Loop Mode yeniden açılınca ekran siyah kalıyor, döngü başlamıyor — ayrıntılar 04-71-SUMMARY.md'de (translation: V5 (04-71): on mpv, after the video stopped at its end, turning Loop Mode back on leaves the screen black and the loop does not start; details in 04-71-SUMMARY.md)"
created: 2026-11-29T22:55:02.153Z
updated: 2026-11-29T23:34:34.517Z
---

## Current Focus
<!-- OVERWRITE on each update - always reflects NOW -->

bug_class: Bohrbug (deterministic: every end with Loop Mode off unloads the file; every later loop-on finds nothing to loop)
known_pattern_candidate: none
hypothesis: H1 CONFIRMED and FIXED - keep-open=no + idle=yes unload the file at its end with loop-file=no (black); Player::set_looping(true) only wrote loop-file=inf; it now reloads the source from its start when the player is idle and no Heavy pause released the file (legacy SetLoop parity).
test: done - maintainer desktop check on the fixed release build passed (tone-video on mpv, two cycles: Loop Mode on after the end started the video again from 0 and it kept looping)
expecting: n/a (resolved)
next_action: none - session resolved (fix 98d0495f); PLAY-01 stays partial for Round E, the 04-71 SUMMARY gets a V5 addendum
reasoning_checkpoint:
  hypothesis: "Turning Loop Mode on after the video ended leaves the wallpaper black because the mpv player has no file loaded (keep-open=no + idle=yes unloaded it at EOF) and Player::set_looping only writes loop-file=inf, which only affects a loaded file; no code loads the source again (the legacy SetLoop did, when Remaining <= 0)."
  confirming_evidence:
    - "Real libmpv (pinned v0.42 build) test on a 1 s lavfi stream with loop off: idle-active became yes and time-pos None at the end; after set_looping(true) no Started event came within 10 s (test failed at options.rs:212)."
    - "config.rs embedding_options sets idle=yes and keep-open=no; player.rs set_looping is a bare set_property(loop-file); renderer log shows 'loop changed looping=true' with no playback start afterwards while the same player later played a LoadSource normally."
    - "Legacy Helper/Video.cs SetLoop: if (State && Remaining <= 0) Load(Source, true) — the branch the port lacks; legacy keep-open=no and Background=Black mean the black end itself is parity."
  falsification_test: "If after the fix the red test still gets no Started event (mpv refuses to reload an idle player, or idle-active is not 'yes' after EOF), or if on the desktop the tone-video theme still stays black after loop-on, the hypothesis or the fix is wrong."
  fix_rationale: "Reloading the source when the loop is turned on and the player is idle (not released by a Heavy pause) gives mpv a file to loop again — exactly the missing legacy branch; the reload goes through the existing restore(None) path, so the source-switch bookkeeping (load generation, has_started, Started event) and the clock follow as for a Heavy resume."
  blind_spots: "The idle-active read races with mpv's own EOF handling only in the sub-millisecond window between mpv deciding EOF and entering idle (a loop-on exactly then would stay black until the next change; the legacy 1 s timer self-healed). Two-monitor groups (master + follower both reload) not checked on the desktop. A user mpv config keeps its own loop (D-10), so no reload there."
  candidate_causes:
    - "code: the mpv engine's live loop change does not reload an unloaded file (CONFIRMED)"
    - "config: keep-open=no / idle=yes make mpv unload at EOF (contributing, but parity with legacy, kept)"
    - "environment/IPC: the renderer never received SetLoop(true) — ELIMINATED by the renderer log 'loop changed looping=true'"
  and_gate: "yes, two conditions together: keep-open=no unloads the file at EOF AND set_loop does not reload it; keep-open=no is the legacy option and stays, so the fix is on the set_loop side."
tdd_checkpoint:
  test_file: "crates/sucrose-engine-mpv/tests/options.rs"
  test_name: "loop_turned_on_after_the_end_plays_the_stream_again"
  status: "green"
  failure_output: "panicked at crates\\sucrose-engine-mpv\\tests\\options.rs:212:5: the ended stream did not start again when the loop was turned on (2 guards passed)"
  green_output: "test loop_turned_on_after_the_end_plays_the_stream_again ... ok (all 14 ignored real-engine tests in options.rs pass)"

## Symptoms
<!-- Written during gathering, then immutable -->

expected: with the tone-video theme on mpv, after Loop Mode was turned off and the video stopped at its end, turning Loop Mode on again plays the video again and keeps looping (the 04-71 V5 step: "Loop Mode off: it must stop at the end; on: it must loop again")
actual: Loop Mode on loops and off stops at the end, but turning Loop Mode on again after the end leaves the wallpaper black and the loop never starts. The maintainer confirmed (2026-11-30) that the screen already turned black the moment the video ended with Loop Mode off (not a frozen last frame); it stayed black after Loop Mode was turned on.
errors: none. No ERROR or panicked line. Renderer log (target/round-d-logs/Renderer-0.2026-11-29.log) shows "loop changed looping=false" at 19:26:01.605Z and "loop changed looping=true" at 19:26:07.897Z and nothing after it for this renderer until the next Use at 19:33:53Z; the Service log shows "setting changed setting=WallpaperLoop(false|true)" and "a live setting was sent to the renderers renderers=1" at the same times. The tone-video renderer had started at 19:25:34Z ("playback started hwdec=no" 19:25:35.112Z).
reproduction: Use the "tone-video" theme (Media fixture, mpv engine, configured=MpvPlayerLive); Settings → Wallpaper → "Loop Mode" off; let the video reach its end (the screen turns black); turn "Loop Mode" on again: the screen stays black and nothing plays.
started: first seen in the 04-71 Round D maintainer run on 2026-11-29 (step V5, about 19:26Z UTC, release build on HEAD 2be13437); this scenario had not been checked by hand before, so whether it ever worked is unknown. Maintainer reply: "v5 loop mode true iken döngü çalışıyor. kapatınca duruyor. ama tekrar açınca siyah ekranda kalıp döngüyü başlatmıyor nedense".

## Eliminated

- hypothesis: the renderer never received or applied the live loop change (IPC/service problem)
  evidence: Renderer log has "loop changed looping=true" (engine.set_loop returned Ok) at 19:26:07.897Z, the same time the Service log sent WallpaperLoop(true) to 1 renderer
  timestamp: 2026-11-29T23:01:44.117Z

## Evidence

- timestamp: 2026-11-29T22:59:45.427Z
  checked: knowledge base (.planning/debug/knowledge-base.md) for mpv / loop / EOF / keep-open / black
  found: no entry about mpv end-of-file or the live loop change
  implication: no known-pattern candidate; investigate from scratch

- timestamp: 2026-11-29T22:59:45.427Z
  checked: crates/sucrose-engine-mpv/src/config.rs embedding_options, engine.rs set_loop, player.rs set_looping
  found: embedding_options sets idle=yes and keep-open=no (always, after any user config). MpvEngine::set_loop calls Player::set_looping, which only does set_property("loop-file", "inf"|"no") (and nothing at all when the user's mpv config is loaded, D-10). No code path reloads the source on a loop change; the event thread only logs END_FILE (start_failure only before the first frame or while loading).
  implication: after an EOF with loop off, mpv has no file loaded; writing loop-file=inf afterwards cannot restart anything. Matches the log: "loop changed looping=true" and nothing else.

- timestamp: 2026-11-29T22:59:45.427Z
  checked: target/round-d-logs/Renderer-0.2026-11-29.log lines ~370-380 and Service.2026-11-29.log ~440-447
  found: tone-video renderer "playback started hwdec=no" 19:25:35.112Z, "loop changed looping=false" 19:26:01.605Z, "loop changed looping=true" 19:26:07.897Z; no END_FILE error, no "playback started" afterwards; the service only sent WallpaperLoop(false|true) as live settings to 1 renderer. Next activity is the 19:33:53Z LoadSource of another theme, which played normally ("playback started on the new source").
  implication: the renderer received and applied both changes without error; the player itself was still alive (the later LoadSource worked), it simply had no file to loop. The black screen at the end = VO destroyed when the file was unloaded (keep-open=no).

- timestamp: 2026-11-29T22:59:45.427Z
  checked: legacy C# src/Shared/Engine/Sucrose.Shared.Engine.MpvPlayer/Helper/Video.cs SetLoop, View/Video.xaml(.cs), src/Shared/Engine/Sucrose.Shared.Engine/Manage/Internal.cs MpvConfig, src/Library/Sucrose.Mpv.NET/Player/MpvPlayer.cs (Remaining, IsMediaLoaded, MpvOnEndFile)
  found: legacy MpvConfig has keep-open=no too (docs/legacy/engines.md section 9), the view window Background=Black, and Mpv.NET sets IsMediaLoaded=false at END_FILE, so with loop off the legacy wallpaper also goes black at the end (no last-frame hold). Legacy SetLoop(State): "if (State && MediaEngine.Remaining <= TimeSpan.Zero) MediaEngine.Load(Source, true); MediaEngine.Loop = State;" — Remaining is Zero when no media is loaded, so turning the loop on after the end reloads the source and it plays (and loops) again. The legacy GeneralTimer re-applies SetLoop(GetLoop()) every second.
  implication: black at the end with loop off is parity (no change needed); restarting on loop-on after the end is a legacy behavior the port lost — the fix restores it.

- timestamp: 2026-11-29T23:01:44.117Z
  checked: red run of the new ignored real-engine tests (cargo test -p sucrose-engine-mpv --test options -- --ignored loop_turned_on, output target/debug-loop-red.txt)
  found: loop_turned_on_after_the_end_plays_the_stream_again FAILED at options.rs:212 "the ended stream did not start again when the loop was turned on" (the stream had ended: idle-active=yes and time-pos None were asserted before); the guards loop_turned_on_while_the_stream_plays_does_not_restart_it and loop_turned_on_after_a_heavy_release_leaves_the_file_to_the_resume passed
  implication: H1 confirmed on the real pinned libmpv: loop-file=inf on an idle player plays nothing

- timestamp: 2026-11-29T23:17:54.876Z
  checked: docs/legacy/engines.md section 4 (Playback controls, Loop)
  found: the legacy doc already records "mpv: Loop; reload if Remaining ≤ 0"; the web Video page (VideoContent.html SucroseLoopMode: play() if ended) and the built-in GIF engine (Command::Loop restarts a finished animation) already handle loop-on after the end
  implication: only the mpv port missed the reload; no other engine needs the same fix

- timestamp: 2026-11-29T23:17:54.876Z
  checked: fix in crates/sucrose-engine-mpv/src/player.rs, then cargo test -p sucrose-engine-mpv --test options -- --ignored (target/debug-loop-green.txt), five repeated runs of the three loop tests, revert-and-reconfirm (git stash of player.rs), two hand-seeded mutants, cargo xtask ci (target/debug-loop-ci.txt), cargo build --release --workspace (target/debug-loop-release-build.txt)
  found: 14/14 ignored real-engine tests pass; 5/5 repeated runs green; with the fix stashed the driving test fails again at options.rs:212 and passes once reapplied; mutant "ignore the released flag" is killed by loop_turned_on_after_a_heavy_release_leaves_the_file_to_the_resume (options.rs:273), mutant "has_ended always true" is killed by loop_turned_on_while_the_stream_plays_does_not_restart_it (options.rs:245); cargo xtask ci exit 0 (fmt, clippy -D warnings, workspace tests); release build exit 0. rustfmt rewrote options.rs as LF; CRLF was restored (558 CR / 558 lines) and cargo fmt --all --check still passes.
  implication: the fix is what makes the ended stream play again, and it does not reload a playing file or a Heavy-released one

- timestamp: 2026-11-29T23:34:34.517Z
  checked: maintainer desktop check on the fixed release build (orchestrator rebuilt target/release/sucrose.exe 2026-11-30 02:20:11 +03:00 after player.rs changed; portal with focus, SUCROSE_DATA_DIR=target/round-d, SUCROSE_LOG=info, started 2026-11-29T23:20:16Z; old logs moved to target/round-d/Log-before-v5-check), logs in target/round-d/Log (UTC)
  found: Service "playing Media fixture (tone-video)" 23:28:38.999Z. Cycle 1: WallpaperLoop(false) 23:28:51.372Z; WallpaperLoop(true) 23:29:07.636Z; Renderer "the file had played to its end, it starts again for the loop" and "loop changed looping=true" 23:29:07.637Z, "playback started on the new source position=0.0" 23:29:09.107Z (1.47 s). Cycle 2 (after several Use clicks 23:29:29Z-23:29:50Z): WallpaperLoop(false) 23:29:54.285Z; WallpaperLoop(true) 23:29:57.812Z; reload line 23:29:57.812Z; "playback started on the new source position=0.0" 23:29:59.075Z (1.26 s). 0 ERROR and 0 panicked lines in the Portal, Renderer-0 and Service logs. Maintainer, asked "Loop Mode'u tekrar açınca video baştan başlayıp dönmeye devam etti mi?": "Evet, düzeldi" (translation: yes, it is fixed). taskkill.exe stopped sucrose-portal.exe and sucrose.exe; tasklist.exe shows no Sucrose process.
  implication: the fix restores the loop on the real desktop twice in a row, also after Use switches; V5 of 04-71 passes on the fixed build

## Resolution

root_cause: "With keep-open=no and idle=yes (legacy options, kept) mpv unloads a file that reaches its end with loop-file=no and goes idle, so the surface turns black; Player::set_looping (crates/sucrose-engine-mpv/src/player.rs) only wrote loop-file=inf, which acts on a loaded file only, and nothing loaded the source again — the port dropped the legacy SetLoop branch that reloads the source when Remaining <= 0."
fix: "Player::set_looping (crates/sucrose-engine-mpv/src/player.rs): after writing loop-file=inf, when the player is idle (idle-active=yes) and the file was not released by a Heavy pause, the source is loaded again from its start through Player::restore(None), so the reload counts like a new source (has_started false until the first frame, Started event). A new Player.released flag is set by release() before its stop command (cleared on a refused stop) and cleared by every accepted loadfile. MpvEngine::set_loop is unchanged (it calls set_looping). A user mpv config keeps its own loop (D-10): no reload. docs/FEATURES.md Video row records the behavior (black at the end with loop off = legacy parity; loop on after the end replays and loops)."
verification:
  target_test: { result: pass, test: "crates/sucrose-engine-mpv/tests/options.rs:loop_turned_on_after_the_end_plays_the_stream_again" }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; two hand-seeded mutants at the fix site instead", mutant_killed: "released guard removed -> killed by loop_turned_on_after_a_heavy_release_leaves_the_file_to_the_resume; has_ended always true -> killed by loop_turned_on_while_the_stream_plays_does_not_restart_it; replay removed (= HEAD) -> killed by the driving test" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: false, note: "additive change: a reload branch and a released flag; no behavior removed" }
  adjacent_tests: { result: pass, suites_run: ["cargo xtask ci (fmt, clippy -D warnings, cargo test --workspace)", "all 14 ignored real-engine tests in crates/sucrose-engine-mpv/tests/options.rs"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true }
  oracle_type: specified (04-71 V5 step: "Loop Mode on again must loop again"; legacy SetLoop reload when Remaining <= 0)
  boundary_neighbors: "loop on while the file still plays (no reload), loop on while a Heavy pause released the file (no reload, the resume loads it)"
  guardrail_verdict: accepted
  desktop_check: { result: pass, build: "release, rebuilt 2026-11-30 02:20:11 +03:00 from the fix", theme: "tone-video on mpv", cycles: "WallpaperLoop(true) 23:29:07.636Z -> playback started on the new source position=0.0 23:29:09.107Z (1.47 s); WallpaperLoop(true) 23:29:57.812Z -> 23:29:59.075Z (1.26 s)", errors: "0 ERROR, 0 panicked (Portal, Renderer-0, Service)", maintainer: "Evet, düzeldi" }
files_changed: [crates/sucrose-engine-mpv/src/player.rs, crates/sucrose-engine-mpv/tests/options.rs, docs/FEATURES.md]
human_verification: passed - maintainer check on the fixed release build (2026-11-29T23:28Z-23:30Z, local 02:28-02:30 on 2026-11-30, tone-video on mpv, two cycles of Loop Mode off, end, Loop Mode on): "Evet, düzeldi"; the video started again from its start 1.47 s and 1.26 s after Loop Mode on and kept looping; no ERROR line
commit: 98d0495f (fix(04-05): Loop Mode turned on after the end plays the mpv video again)
docs: docs/FEATURES.md Video row: loop off ends black (legacy parity), loop on after the end replays and loops, loop on while playing changes nothing, a Heavy pause leaves the reload to the resume, a user mpv config keeps its loop (D-10); the maintainer's re-check of V5; status stays 🟨. No DECISIONS entry: the change restores the legacy SetLoop behavior (docs/legacy/engines.md §4)
v5_note: this check re-proves 04-71 step V5 on the fixed build (04-71 SUMMARY addendum); PLAY-01 stays partial for Round E, no requirement is marked
blind_spot: a loop-on in the sub-millisecond window between mpv deciding EOF and entering idle stays black until the next change; two-monitor groups (master and follower both reload) were not checked on the desktop

## Prevention

whys:
  - branch: code
    why_1: "turning Loop Mode on after the end left the wallpaper black: Player::set_looping only wrote loop-file=inf and mpv had no file loaded"
    why_2: "keep-open=no and idle=yes (the legacy options, kept for parity) make mpv unload a file that ends with loop-file=no and go idle"
    why_3: "04-05 ported the legacy SetLoop as a bare loop-file write and dropped its branch that reloads the source when Remaining <= 0, although docs/legacy/engines.md §4 records it"
    why_4: "the reload sat in a setter next to the property write and read like a side effect of the legacy 1 s timer, so the port treated SetLoop as a pure property mapping"
    actionable: "when porting a legacy setter, port every branch (or name the dropped one in FEATURES.md); set_looping now reloads an ended file (idle, not released by a Heavy pause)"
  - branch: test
    why_1: "no test called Player::set_looping on a live player: the only real-engine loop test (loop_file_inf_restarts_the_stream_at_its_end) set loop-file=inf at the start"
    why_2: "the sequence loop off, play to the end, loop on was first run by hand in 04-71 V5"
    actionable: "three ignored real-engine tests in tests/options.rs cover loop on after the end, while the stream plays and after a Heavy release"
why_not_caught: "no gate existed for this class: no test changed the loop of a live mpv player, review did not compare the port of SetLoop with docs/legacy/engines.md §4 (reload when Remaining <= 0), and 04-71 V5 was the first hand check of loop on after the end"
recurrence_guard: "crates/sucrose-engine-mpv/tests/options.rs loop_turned_on_after_the_end_plays_the_stream_again (fails without the reload at options.rs:212), loop_turned_on_while_the_stream_plays_does_not_restart_it and loop_turned_on_after_a_heavy_release_leaves_the_file_to_the_resume (kill the 'has_ended always true' and 'released guard removed' mutants); KB pattern: with mpv keep-open=no a file that ends is unloaded and the player goes idle (idle-active=yes, time-pos none), so a live property change such as loop-file has nothing to act on; a change that should restart playback must check idle-active and load the source again"
